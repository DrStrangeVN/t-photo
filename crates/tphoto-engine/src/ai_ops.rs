// language: Rust, file: crates/tphoto-engine/src/ai_ops.rs, target: macOS aarch64
//! Phase 2 Local Computational AI Studio Algorithms (zero cloud cost, 100% deterministic Rust/Rayon):
//! - Smart Deband / Deposterize (gradient banding suppression for skies & 8-bit images)
//! - Evoto-Class 2-Band Frequency Separation AI Portrait Studio (0đ/photo)
//! - Optical AI Lens Blur (5/7/9-blade polygonal bokeh, Cat's Eye, Specular Bloom, Subject Depth)
//! - Multi-Band Seamless PatchMatch Object Removal (randomized NNF + feathered seamless blend)

use crate::color::{hsl_to_rgb, rgb_to_hsl};
use crate::params::{OpticalLensBlurParams, PortraitParams};
use crate::vision::decode_alpha_rle_b64;
use image::{Rgb, RgbImage};
use rayon::prelude::*;

#[inline]
fn luma(rgb: [f32; 3]) -> f32 {
    0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]
}

#[inline]
fn hash_f32(x: usize, y: usize, seed: u32) -> f32 {
    let mut h = (x as u32)
        .wrapping_mul(374_761_393)
        .wrapping_add((y as u32).wrapping_mul(668_265_263))
        .wrapping_add(seed.wrapping_mul(1_442_695_041));
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^= h >> 16;
    (h as f32) / (u32::MAX as f32)
}

/// Edge-preserving Smart Deband / Deposterize: removes 8-bit sky/gradient banding while protecting edges.
pub fn apply_deband_buf(buf: &mut [[f32; 3]], w: usize, h: usize, amount: f32) {
    if amount <= 0.5 || w < 4 || h < 4 {
        return;
    }
    let strength = (amount / 100.0).clamp(0.0, 1.0);
    let threshold = 0.012 + strength * 0.032;
    let radius = (4.0 + strength * 10.0).round() as i32;
    let src = buf.to_vec();

    buf.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        let yi = y as i32;
        for (x, out) in row.iter_mut().enumerate() {
            let xi = x as i32;
            let c = src[y * w + x];
            let r1 = hash_f32(x, y, 17);
            let r2 = hash_f32(x, y, 53);
            let dx = ((r1 * 2.0 - 1.0) * radius as f32).round() as i32;
            let dy = ((r2 * 2.0 - 1.0) * radius as f32).round() as i32;
            let sx1 = (xi + dx).clamp(0, w as i32 - 1) as usize;
            let sy1 = (yi + dy).clamp(0, h as i32 - 1) as usize;
            let sx2 = (xi - dx).clamp(0, w as i32 - 1) as usize;
            let sy2 = (yi - dy).clamp(0, h as i32 - 1) as usize;
            let sx3 = (xi - dy).clamp(0, w as i32 - 1) as usize;
            let sy3 = (yi + dx).clamp(0, h as i32 - 1) as usize;
            let sx4 = (xi + dy).clamp(0, w as i32 - 1) as usize;
            let sy4 = (yi - dx).clamp(0, h as i32 - 1) as usize;

            let p1 = src[sy1 * w + sx1];
            let p2 = src[sy2 * w + sx2];
            let p3 = src[sy3 * w + sx3];
            let p4 = src[sy4 * w + sx4];
            let avg = [
                0.25 * (p1[0] + p2[0] + p3[0] + p4[0]),
                0.25 * (p1[1] + p2[1] + p3[1] + p4[1]),
                0.25 * (p1[2] + p2[2] + p3[2] + p4[2]),
            ];
            let max_diff = (c[0] - avg[0])
                .abs()
                .max((c[1] - avg[1]).abs())
                .max((c[2] - avg[2]).abs());
            if max_diff < threshold {
                let t = (1.0 - max_diff / threshold) * strength;
                // Add subtle TPDF micro-dither (+/- 0.7/255) to eliminate quantized steps
                let dither = (hash_f32(x, y, 97) - hash_f32(x, y, 131)) * (0.003 * strength);
                out[0] = (c[0] + (avg[0] - c[0]) * t + dither).clamp(0.0, 1.0);
                out[1] = (c[1] + (avg[1] - c[1]) * t + dither).clamp(0.0, 1.0);
                out[2] = (c[2] + (avg[2] - c[2]) * t + dither).clamp(0.0, 1.0);
            }
        }
    });
}

fn box_blur_rgb(src: &[[f32; 3]], w: usize, h: usize, radius: usize) -> Vec<[f32; 3]> {
    if radius == 0 || w == 0 || h == 0 {
        return src.to_vec();
    }
    let r = radius.min(24);
    let mut tmp = vec![[0.0f32; 3]; w * h];
    tmp.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        let base = y * w;
        for (x, out) in row.iter_mut().enumerate() {
            let x0 = x.saturating_sub(r);
            let x1 = (x + r).min(w - 1);
            let mut acc = [0.0f32; 3];
            for xx in x0..=x1 {
                let p = src[base + xx];
                acc[0] += p[0];
                acc[1] += p[1];
                acc[2] += p[2];
            }
            let inv = 1.0 / (x1 - x0 + 1) as f32;
            *out = [acc[0] * inv, acc[1] * inv, acc[2] * inv];
        }
    });

    let mut dst = vec![[0.0f32; 3]; w * h];
    dst.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        let y0 = y.saturating_sub(r);
        let y1 = (y + r).min(h - 1);
        let inv = 1.0 / (y1 - y0 + 1) as f32;
        for (x, out) in row.iter_mut().enumerate() {
            let mut acc = [0.0f32; 3];
            for yy in y0..=y1 {
                let p = tmp[yy * w + x];
                acc[0] += p[0];
                acc[1] += p[1];
                acc[2] += p[2];
            }
            *out = [acc[0] * inv, acc[1] * inv, acc[2] * inv];
        }
    });
    dst
}

#[inline]
fn skin_likelihood(rgb: [f32; 3]) -> f32 {
    let (h, s, l) = rgb_to_hsl(rgb[0], rgb[1], rgb[2]);
    let hue_dist = (h - 24.0).abs().min(360.0 - (h - 24.0).abs());
    let hw = (1.0 - (hue_dist / 36.0)).clamp(0.0, 1.0);
    let sw = if (0.08..=0.78).contains(&s) { 1.0 } else { 0.0 };
    let lw = if (0.14..=0.92).contains(&l) { 1.0 } else { 0.0 };
    hw * hw * sw * lw
}

/// Evoto-Class 2-Band Frequency Separation AI Portrait Studio (0đ/photo).
/// Uses detected Vision face boxes when available, plus anatomical skin-hue protection.
pub fn apply_portrait_studio_buf(buf: &mut [[f32; 3]], w: usize, h: usize, p: &PortraitParams) {
    if p.is_identity() || w < 4 || h < 4 {
        return;
    }
    let src = buf.to_vec();
    let short_edge = w.min(h) as f32;
    let low_rad = ((short_edge * 0.012).round() as usize).clamp(2, 16);
    let fine_rad = (low_rad / 3).max(1);

    // 2-Band Frequency Separation: Low band carries tone/blotchiness, High band carries micro-pores!
    let low_band = box_blur_rgb(&src, w, h, low_rad);
    let mid_band = if p.blemish_remove > 0.5 || p.eye_enhance > 0.5 {
        box_blur_rgb(&src, w, h, fine_rad)
    } else {
        low_band.clone()
    };

    // Estimate median skin color for Skin Tone Uniformity
    let (mut sr, mut sg, mut sb, mut sw_sum) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for (idx, px) in src.iter().enumerate().step_by(4) {
        let sk = skin_likelihood(*px);
        if sk > 0.25 {
            let y = idx / w;
            let x = idx % w;
            let nx = x as f32 / w as f32;
            let ny = y as f32 / h as f32;
            let in_face = p.face_boxes.is_empty()
                || p.face_boxes.iter().any(|fb| {
                    nx >= fb[0] - fb[2] * 0.2
                        && nx <= fb[0] + fb[2] * 1.2
                        && ny >= fb[1] - fb[3] * 0.2
                        && ny <= fb[1] + fb[3] * 1.35
                });
            if in_face {
                let wt = sk as f64;
                sr += px[0] as f64 * wt;
                sg += px[1] as f64 * wt;
                sb += px[2] as f64 * wt;
                sw_sum += wt;
            }
        }
    }
    let target_skin = if sw_sum > 10.0 {
        [
            (sr / sw_sum) as f32,
            (sg / sw_sum) as f32,
            (sb / sw_sum) as f32,
        ]
    } else {
        [0.76, 0.58, 0.48]
    };
    let (target_skin_h, target_skin_s, _) =
        rgb_to_hsl(target_skin[0], target_skin[1], target_skin[2]);

    let smooth_k = (p.skin_smooth_low / 100.0).clamp(0.0, 1.0);
    let tex_keep = (p.skin_texture_keep / 100.0).clamp(0.0, 1.0);
    let blemish_k = (p.blemish_remove / 100.0).clamp(0.0, 1.0);
    let dark_k = (p.dark_circle_remove / 100.0).clamp(0.0, 1.0);
    let even_k = (p.skin_tone_even / 100.0).clamp(0.0, 1.0);
    let shine_k = (p.shine_remove / 100.0).clamp(0.0, 1.0);
    let teeth_k = (p.teeth_whiten / 100.0).clamp(0.0, 1.0);
    let eye_k = (p.eye_enhance / 100.0).clamp(0.0, 1.0);

    buf.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        let ny = (y as f32 + 0.5) / h as f32;
        for (x, out) in row.iter_mut().enumerate() {
            let nx = (x as f32 + 0.5) / w as f32;
            let idx = y * w + x;
            let orig = src[idx];
            let lo = low_band[idx];
            let mid = mid_band[idx];
            let sk = skin_likelihood(orig);

            // Determine anatomical face sub-zones if Vision detected faces
            let mut face_weight = if p.face_boxes.is_empty() {
                1.0f32
            } else {
                0.0f32
            };
            let mut eye_zone = 0.0f32;
            let mut under_eye_zone = 0.0f32;
            let mut mouth_zone = 0.0f32;

            for fb in &p.face_boxes {
                let fx = (nx - fb[0]) / fb[2].max(0.01);
                let fy = (ny - fb[1]) / fb[3].max(0.01);
                if (-0.18..=1.18).contains(&fx) && (-0.18..=1.25).contains(&fy) {
                    let dx = (fx - 0.5) / 0.62;
                    let dy = (fy - 0.52) / 0.68;
                    let d = (dx * dx + dy * dy).sqrt();
                    let w_f = (1.0 - ((d - 0.65) / 0.45).clamp(0.0, 1.0)).max(0.0);
                    face_weight = face_weight.max(w_f);

                    // Left & Right Eye anatomical bands (approx fy 0.30..0.46)
                    for ecx in [0.32f32, 0.68f32] {
                        let edx = (fx - ecx) / 0.14;
                        let edy = (fy - 0.38) / 0.08;
                        let ed = (edx * edx + edy * edy).sqrt();
                        eye_zone = eye_zone.max((1.0 - ed).clamp(0.0, 1.0));

                        // Under-eye dark circle crescent immediately below eyes (fy 0.45..0.56)
                        let udx = (fx - ecx) / 0.16;
                        let udy = (fy - 0.49) / 0.07;
                        let ud = (udx * udx + udy * udy).sqrt();
                        under_eye_zone = under_eye_zone.max((1.0 - ud).clamp(0.0, 1.0));
                    }

                    // Mouth / Teeth anatomical band (fx 0.32..0.68, fy 0.68..0.85)
                    let mdx = (fx - 0.50) / 0.19;
                    let mdy = (fy - 0.76) / 0.09;
                    let md = (mdx * mdx + mdy * mdy).sqrt();
                    mouth_zone = mouth_zone.max((1.0 - md).clamp(0.0, 1.0));
                }
            }

            let mut cur = orig;

            // 1. Auto Blemish Removal (suppress sharp dark/red isolated outliers on skin)
            if blemish_k > 0.0 && sk * face_weight > 0.15 {
                let d_luma = luma(lo) - luma(orig);
                let redness = (orig[0] - orig[1]) - (lo[0] - lo[1]);
                if d_luma > 0.025 || redness > 0.035 {
                    let b_wt = ((d_luma * 10.0 + redness * 8.0).clamp(0.0, 1.0))
                        * blemish_k
                        * sk
                        * face_weight
                        * (1.0 - eye_zone);
                    cur[0] += (lo[0] - cur[0]) * b_wt;
                    cur[1] += (lo[1] - cur[1]) * b_wt;
                    cur[2] += (lo[2] - cur[2]) * b_wt;
                }
            }

            // 2. 2-Band Frequency Separation Skin Retouching (low-freq tone + preserved high-freq pores!)
            if smooth_k > 0.0 && sk * face_weight > 0.08 {
                let high_freq = [cur[0] - mid[0], cur[1] - mid[1], cur[2] - mid[2]];
                let edge_mag =
                    (cur[0] - lo[0]).abs() + (cur[1] - lo[1]).abs() + (cur[2] - lo[2]).abs();
                let edge_protect = (1.0 - (edge_mag * 3.8)).clamp(0.0, 1.0);
                let mask_w = smooth_k
                    * sk
                    * face_weight
                    * edge_protect
                    * (1.0 - eye_zone)
                    * (1.0 - mouth_zone * 0.7);
                for c in 0..3 {
                    let smoothed_base = cur[c] + (lo[c] - cur[c]) * mask_w;
                    cur[c] =
                        (smoothed_base + high_freq[c] * (tex_keep * mask_w * 0.85)).clamp(0.0, 1.0);
                }
            }

            // 3. Under-Eye Dark Circle Removal (lift shadow & neutralize cool/purple tint)
            if dark_k > 0.0 && under_eye_zone > 0.05 {
                let w_dc = dark_k * under_eye_zone * sk.max(0.25);
                let lift = (luma(lo) - luma(cur)).max(0.0) * 1.4 + 0.045;
                cur[0] = (cur[0] + lift * w_dc * 0.95).clamp(0.0, 1.0);
                cur[1] = (cur[1] + lift * w_dc * 0.85).clamp(0.0, 1.0);
                cur[2] = (cur[2] + lift * w_dc * 0.62).clamp(0.0, 1.0);
            }

            // 4. Skin Tone Uniformity (pull reddish/yellowish blotches smoothly toward target skin hue)
            if even_k > 0.0 && sk * face_weight > 0.12 {
                let (h0, s0, l0) = rgb_to_hsl(cur[0], cur[1], cur[2]);
                let mut dh = target_skin_h - h0;
                if dh > 180.0 {
                    dh -= 360.0;
                } else if dh < -180.0 {
                    dh += 360.0;
                }
                let ew = even_k * sk * face_weight * 0.45 * (1.0 - mouth_zone);
                let h1 = (h0 + dh * ew).rem_euclid(360.0);
                let s1 = s0 + (target_skin_s - s0) * (ew * 0.6);
                let (r1, g1, b1) = hsl_to_rgb(h1, s1, l0);
                cur = [r1, g1, b1];
            }

            // 5. Forehead / Nose Specular Shine Removal
            if shine_k > 0.0 && sk * face_weight > 0.08 {
                let lum = luma(cur);
                if lum > 0.72 {
                    let sh = ((lum - 0.72) / 0.28).clamp(0.0, 1.0) * shine_k * sk * face_weight;
                    let atten = 1.0 - sh * 0.22;
                    cur[0] = (cur[0] * atten + target_skin[0] * sh * 0.14).clamp(0.0, 1.0);
                    cur[1] = (cur[1] * atten + target_skin[1] * sh * 0.14).clamp(0.0, 1.0);
                    cur[2] = (cur[2] * atten + target_skin[2] * sh * 0.12).clamp(0.0, 1.0);
                }
            }

            // 6. Teeth Whitening (desaturate warm yellow bright teeth pixels in mouth zone)
            if teeth_k > 0.0 && (mouth_zone > 0.08 || p.face_boxes.is_empty()) {
                let (h0, s0, l0) = rgb_to_hsl(cur[0], cur[1], cur[2]);
                let is_tooth = l0 > 0.48 && s0 < 0.46 && (18.0..=72.0).contains(&h0);
                if is_tooth {
                    let tw = teeth_k
                        * if p.face_boxes.is_empty() {
                            0.4
                        } else {
                            mouth_zone
                        };
                    let (r1, g1, b1) =
                        hsl_to_rgb(h0, s0 * (1.0 - 0.72 * tw), (l0 + 0.09 * tw).min(0.98));
                    cur = [r1, g1, b1];
                }
            }

            // 7. Iris Clarity & Catchlight Sparkle Enhance
            if eye_k > 0.0 && eye_zone > 0.08 {
                let ew = eye_k * eye_zone;
                for c in 0..3 {
                    let detail = cur[c] - mid[c];
                    cur[c] = (cur[c] + detail * (0.95 * ew)).clamp(0.0, 1.0);
                }
                let lum = luma(cur);
                if lum > 0.65 {
                    let boost = 1.0 + 0.14 * ew;
                    cur = [
                        (cur[0] * boost).clamp(0.0, 1.0),
                        (cur[1] * boost).clamp(0.0, 1.0),
                        (cur[2] * boost).clamp(0.0, 1.0),
                    ];
                }
            }

            *out = cur;
        }
    });
}

/// Optical AI Lens Blur (Bokeh): 5/7/9-blade aperture, Cat's Eye corner vignette, Specular Bloom, Subject Depth.
pub fn apply_optical_lens_blur_buf(
    buf: &mut [[f32; 3]],
    w: usize,
    h: usize,
    p: &OpticalLensBlurParams,
) {
    if !p.enabled || p.blur_amount <= 0.5 || w < 8 || h < 8 {
        return;
    }
    let src = buf.to_vec();
    let max_rad =
        ((p.blur_amount / 100.0).clamp(0.0, 1.0) * (w.min(h) as f32 * 0.022)).clamp(1.5, 18.0);
    let blades = match p.blade_count {
        5 => 5.0f32,
        7 => 7.0,
        _ => 9.0,
    };
    let cats_eye = (p.cats_eye / 100.0).clamp(0.0, 1.0);
    let spec_bloom = (p.specular_bloom / 100.0).clamp(0.0, 1.0);
    let focal = p.focal_distance.clamp(0.0, 1.0);

    // Optional Apple Vision subject/depth map
    let depth_map = if !p.depth_mask_rle_b64.is_empty() && p.depth_mask_w > 0 && p.depth_mask_h > 0
    {
        decode_alpha_rle_b64(
            &p.depth_mask_rle_b64,
            (p.depth_mask_w as usize) * (p.depth_mask_h as usize),
        )
    } else {
        None
    };

    // Precompute 24-tap Fibonacci golden-angle bokeh disc with polygonal aperture shaping
    let mut taps = Vec::with_capacity(24);
    for i in 0..24 {
        let r_norm = ((i as f32 + 0.5) / 24.0).sqrt();
        let theta = i as f32 * 2.399_963_2; // golden angle
                                            // Polygonal aperture radius shaping for 5/7/9 blades
        let sector = std::f32::consts::TAU / blades;
        let half_sec = sector * 0.5;
        let local_a = (theta % sector) - half_sec;
        let poly_scale = (half_sec.cos() / local_a.cos().max(0.25)).clamp(0.72, 1.0);
        let r_shaped = r_norm * (0.4 + 0.6 * poly_scale);
        taps.push((r_shaped * theta.cos(), r_shaped * theta.sin()));
    }

    let sample_depth = |nx: f32, ny: f32| -> f32 {
        if let Some(ref dm) = depth_map {
            let dw = p.depth_mask_w as usize;
            let dh = p.depth_mask_h as usize;
            let fx = (nx * (dw.saturating_sub(1)) as f32).clamp(0.0, (dw - 1) as f32);
            let fy = (ny * (dh.saturating_sub(1)) as f32).clamp(0.0, (dh - 1) as f32);
            let x0 = fx.floor() as usize;
            let y0 = fy.floor() as usize;
            let x1 = (x0 + 1).min(dw - 1);
            let y1 = (y0 + 1).min(dh - 1);
            let tx = fx - x0 as f32;
            let ty = fy - y0 as f32;
            let v00 = dm[y0 * dw + x0] as f32 / 255.0;
            let v10 = dm[y0 * dw + x1] as f32 / 255.0;
            let v01 = dm[y1 * dw + x0] as f32 / 255.0;
            let v11 = dm[y1 * dw + x1] as f32 / 255.0;
            let top = v00 + (v10 - v00) * tx;
            let bot = v01 + (v11 - v01) * tx;
            // Subject mask high = foreground (depth 0.15), background low = far (depth 0.88)
            1.0 - (top + (bot - top) * ty) * 0.85
        } else {
            // Smooth radial center-subject fallback depth
            let dx = (nx - 0.5) * 1.45;
            let dy = (ny - 0.48) * 1.45;
            (dx * dx + dy * dy).sqrt().clamp(0.0, 1.0)
        }
    };

    buf.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        let ny = (y as f32 + 0.5) / h as f32;
        for (x, out) in row.iter_mut().enumerate() {
            let nx = (x as f32 + 0.5) / w as f32;
            let depth = sample_depth(nx, ny);
            let coc = ((depth - focal).abs() - 0.10).max(0.0) / 0.72;
            let rad = (coc.clamp(0.0, 1.0) * max_rad).min(max_rad);
            if rad < 0.65 {
                continue;
            }

            // Cat's eye radial compression near frame edges
            let rx_n = nx - 0.5;
            let ry_n = ny - 0.5;
            let r_corner = (rx_n * rx_n + ry_n * ry_n).sqrt().min(0.75);
            let squeeze = 1.0 - cats_eye * r_corner * 0.75;
            let angle_c = ry_n.atan2(rx_n);
            let ca = angle_c.cos();
            let sa = angle_c.sin();

            let mut acc = [0.0f32; 3];
            let mut w_sum = 0.0f32;
            for &(tx, ty) in &taps {
                // Squeeze tap along radial vector for authentic Cat's Eye mechanical vignetting
                let proj_r = tx * ca + ty * sa;
                let proj_t = -tx * sa + ty * ca;
                let sr = proj_r * squeeze;
                let ox = (sr * ca - proj_t * sa) * rad;
                let oy = (sr * sa + proj_t * ca) * rad;
                let sx = (x as f32 + ox).round().clamp(0.0, (w - 1) as f32) as usize;
                let sy = (y as f32 + oy).round().clamp(0.0, (h - 1) as f32) as usize;
                let sp = src[sy * w + sx];
                let sl = luma(sp);
                // Specular Bokeh Bloom: bright highlights carry exponentially higher aperture weight
                let wt = 1.0
                    + if sl > 0.72 {
                        (sl - 0.72) * 14.0 * spec_bloom
                    } else {
                        0.0
                    };
                acc[0] += sp[0] * wt;
                acc[1] += sp[1] * wt;
                acc[2] += sp[2] * wt;
                w_sum += wt;
            }
            if w_sum > 1e-5 {
                *out = [
                    (acc[0] / w_sum).clamp(0.0, 1.0),
                    (acc[1] / w_sum).clamp(0.0, 1.0),
                    (acc[2] / w_sum).clamp(0.0, 1.0),
                ];
            }
        }
    });
}

fn downsample_rgb_half(src: &[[f32; 3]], w: usize, h: usize) -> (Vec<[f32; 3]>, usize, usize) {
    let nw = (w / 2).max(1);
    let nh = (h / 2).max(1);
    let mut dst = vec![[0.0f32; 3]; nw * nh];
    for y in 0..nh {
        let sy0 = (y * 2).min(h - 1);
        let sy1 = (sy0 + 1).min(h - 1);
        for x in 0..nw {
            let sx0 = (x * 2).min(w - 1);
            let sx1 = (sx0 + 1).min(w - 1);
            let a = src[sy0 * w + sx0];
            let b = src[sy0 * w + sx1];
            let c = src[sy1 * w + sx0];
            let d = src[sy1 * w + sx1];
            dst[y * nw + x] = [
                0.25 * (a[0] + b[0] + c[0] + d[0]),
                0.25 * (a[1] + b[1] + c[1] + d[1]),
                0.25 * (a[2] + b[2] + c[2] + d[2]),
            ];
        }
    }
    (dst, nw, nh)
}

fn downsample_hole_half(hole: &[bool], w: usize, h: usize) -> (Vec<bool>, usize, usize) {
    let nw = (w / 2).max(1);
    let nh = (h / 2).max(1);
    let mut dst = vec![false; nw * nh];
    for y in 0..nh {
        let sy0 = (y * 2).min(h - 1);
        let sy1 = (sy0 + 1).min(h - 1);
        for x in 0..nw {
            let sx0 = (x * 2).min(w - 1);
            let sx1 = (sx0 + 1).min(w - 1);
            dst[y * nw + x] = hole[sy0 * w + sx0]
                || hole[sy0 * w + sx1]
                || hole[sy1 * w + sx0]
                || hole[sy1 * w + sx1];
        }
    }
    (dst, nw, nh)
}

fn dilate_hole(hole: &[bool], w: usize, h: usize, radius: i32) -> Vec<bool> {
    if radius <= 0 {
        return hole.to_vec();
    }
    let mut out = hole.to_vec();
    for y in 0..h {
        for x in 0..w {
            if !hole[y * w + x] {
                continue;
            }
            for dy in -radius..=radius {
                let ny = y as i32 + dy;
                if ny < 0 || ny >= h as i32 {
                    continue;
                }
                for dx in -radius..=radius {
                    let nx = x as i32 + dx;
                    if nx >= 0 && nx < w as i32 {
                        out[ny as usize * w + nx as usize] = true;
                    }
                }
            }
        }
    }
    out
}

type NnfGrid = (Vec<(usize, usize)>, usize, usize);
type NnfGridRef<'a> = (&'a [(usize, usize)], usize, usize);

/// Single pyramid level of Multi-Scale PatchMatch + Sharp Coherence Voting.
#[allow(clippy::too_many_arguments)]
fn patchmatch_level(
    work: &mut [[f32; 3]],
    is_hole: &[bool],
    w: usize,
    h: usize,
    half: i32,
    iters: usize,
    init_nnf: Option<NnfGridRef<'_>>,
) -> Vec<(usize, usize)> {
    // Valid donors must keep a clean margin (`half + 1`) outside the hole so zero object halo leaks in
    let margin = half + 1;
    let mut valid_source = vec![false; w * h];
    let mut donor_coords: Vec<(usize, usize)> = Vec::new();
    for y in (margin as usize)..h.saturating_sub(margin as usize) {
        for x in (margin as usize)..w.saturating_sub(margin as usize) {
            let mut clean = true;
            'chk: for dy in -margin..=margin {
                let row = ((y as i32 + dy) as usize) * w;
                for dx in -margin..=margin {
                    if is_hole[row + ((x as i32 + dx) as usize)] {
                        clean = false;
                        break 'chk;
                    }
                }
            }
            if clean {
                valid_source[y * w + x] = true;
                donor_coords.push((x, y));
            }
        }
    }
    if donor_coords.is_empty() {
        // Fallback: allow any non-hole pixel with smaller margin
        for y in (half as usize)..h.saturating_sub(half as usize) {
            for x in (half as usize)..w.saturating_sub(half as usize) {
                if !is_hole[y * w + x] {
                    valid_source[y * w + x] = true;
                    donor_coords.push((x, y));
                }
            }
        }
    }
    if donor_coords.is_empty() {
        return vec![(0, 0); w * h];
    }

    let hole_pixels: Vec<(usize, usize)> = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .filter(|&(x, y)| is_hole[y * w + x])
        .collect();
    if hole_pixels.is_empty() {
        return vec![(0, 0); w * h];
    }

    // Initialize hole pixels either from coarse-level upsampled NNF (macro structure!) or structure-guided directional boundary fill
    let mut nnf: Vec<(usize, usize)> = vec![donor_coords[0]; w * h];
    if let Some((prev_nnf, pw, ph)) = init_nnf {
        for &(x, y) in &hole_pixels {
            let px = (x / 2).min(pw - 1);
            let py = (y / 2).min(ph - 1);
            let (psx, psy) = prev_nnf[py * pw + px];
            let sx =
                ((psx * 2) + (x & 1)).clamp(half as usize, w.saturating_sub(half as usize + 1));
            let sy =
                ((psy * 2) + (y & 1)).clamp(half as usize, h.saturating_sub(half as usize + 1));
            if valid_source[sy * w + sx] {
                nnf[y * w + x] = (sx, sy);
                work[y * w + x] = work[sy * w + sx];
            } else {
                let pick = ((hash_f32(x, y, 19) * donor_coords.len() as f32) as usize)
                    .min(donor_coords.len() - 1);
                let (dx, dy) = donor_coords[pick];
                nnf[y * w + x] = (dx, dy);
                work[y * w + x] = work[dy * w + dx];
            }
        }
    } else {
        // Coarsest level: directional boundary-inward onion fill weighted by distance so gradients continue cleanly
        let mut filled: Vec<bool> = is_hole.iter().map(|&b| !b).collect();
        let max_passes = ((w.max(h)) / 2).min(160);
        for _ in 0..max_passes {
            let mut updates: Vec<(usize, [f32; 3])> = Vec::new();
            for &(x, y) in &hole_pixels {
                let idx = y * w + x;
                if filled[idx] {
                    continue;
                }
                let mut acc = [0.0f32; 3];
                let mut wsum = 0.0f32;
                for (dx, dy, wt) in [
                    (-1i32, 0i32, 1.4f32),
                    (1, 0, 1.4),
                    (0, -1, 1.4),
                    (0, 1, 1.4),
                    (-1, -1, 0.8),
                    (1, 1, 0.8),
                    (-1, 1, 0.8),
                    (1, -1, 0.8),
                ] {
                    let nx = x as i32 + dx;
                    let ny = y as i32 + dy;
                    if nx >= 0 && nx < w as i32 && ny >= 0 && ny < h as i32 {
                        let nidx = ny as usize * w + nx as usize;
                        if filled[nidx] {
                            let p = work[nidx];
                            acc[0] += p[0] * wt;
                            acc[1] += p[1] * wt;
                            acc[2] += p[2] * wt;
                            wsum += wt;
                        }
                    }
                }
                if wsum > 0.0 {
                    updates.push((idx, [acc[0] / wsum, acc[1] / wsum, acc[2] / wsum]));
                }
            }
            if updates.is_empty() {
                break;
            }
            for (idx, val) in updates {
                work[idx] = val;
                filled[idx] = true;
            }
        }
        // Assign spatially-near valid donors initially so PatchMatch starts from coherent local texture
        for (k, &(x, y)) in hole_pixels.iter().enumerate() {
            let pick = ((hash_f32(x, y, 13 + k as u32) * donor_coords.len() as f32) as usize)
                .min(donor_coords.len() - 1);
            nnf[y * w + x] = donor_coords[pick];
        }
    }

    let patch_cost = |tx: usize, ty: usize, sx: usize, sy: usize, img_buf: &[[f32; 3]]| -> f32 {
        let mut err = 0.0f32;
        for dy in -half..=half {
            let y1 = (ty as i32 + dy).clamp(0, h as i32 - 1) as usize;
            let y2 = (sy as i32 + dy).clamp(0, h as i32 - 1) as usize;
            let r1 = y1 * w;
            let r2 = y2 * w;
            for dx in -half..=half {
                let x1 = (tx as i32 + dx).clamp(0, w as i32 - 1) as usize;
                let x2 = (sx as i32 + dx).clamp(0, w as i32 - 1) as usize;
                let a = img_buf[r1 + x1];
                let b = img_buf[r2 + x2];
                let dr = a[0] - b[0];
                let dg = a[1] - b[1];
                let db = a[2] - b[2];
                // Known boundary pixels carry 4.0x weight so lines/edges lock cleanly across hole contour
                let wt = if is_hole[r1 + x1] { 1.0 } else { 4.0 };
                err += (dr * dr + dg * dg + db * db) * wt;
            }
        }
        // Mild spatial proximity preference prevents jumping to distant unrelated textures on equal cost
        let dist_pen = ((tx as f32 - sx as f32).powi(2) + (ty as f32 - sy as f32).powi(2))
            / ((w.max(h) as f32).powi(2).max(1.0));
        err + dist_pen * 0.018
    };

    let mut nnf_dist: Vec<f32> = vec![f32::MAX; w * h];
    for &(x, y) in &hole_pixels {
        let (sx, sy) = nnf[y * w + x];
        nnf_dist[y * w + x] = patch_cost(x, y, sx, sy, work);
    }

    let search_rad_init = (w.max(h) / 2).max(12) as i32;
    for iter in 0..iters {
        let forward = iter.is_multiple_of(2);
        let iter_order: Box<dyn Iterator<Item = &(usize, usize)>> = if forward {
            Box::new(hole_pixels.iter())
        } else {
            Box::new(hole_pixels.iter().rev())
        };

        for &(x, y) in iter_order {
            let idx = y * w + x;
            let mut best = nnf[idx];
            let mut best_d = nnf_dist[idx];

            // Bidirectional neighbor propagation (+ 2-step leap for faster coherence across large holes)
            let neighbors = if forward {
                [
                    (x.wrapping_sub(1), y, 1i32, 0i32),
                    (x, y.wrapping_sub(1), 0, 1),
                    (x.wrapping_sub(2), y, 2, 0),
                    (x, y.wrapping_sub(2), 0, 2),
                ]
            } else {
                [
                    (x + 1, y, -1, 0),
                    (x, y + 1, 0, -1),
                    (x + 2, y, -2, 0),
                    (x, y + 2, 0, -2),
                ]
            };
            for (nx, ny, ox, oy) in neighbors {
                if nx < w && ny < h && is_hole[ny * w + nx] {
                    let (nsx, nsy) = nnf[ny * w + nx];
                    let cx = nsx as i32 + ox;
                    let cy = nsy as i32 + oy;
                    if cx >= half && cx < w as i32 - half && cy >= half && cy < h as i32 - half {
                        let (cxu, cyu) = (cx as usize, cy as usize);
                        if valid_source[cyu * w + cxu] {
                            let d = patch_cost(x, y, cxu, cyu, work);
                            if d < best_d {
                                best_d = d;
                                best = (cxu, cyu);
                            }
                        }
                    }
                }
            }

            // Exponentially shrinking random search around current best match
            let mut rad = search_rad_init;
            let mut step = 0u32;
            while rad >= 2 {
                let rx = best.0 as i32
                    + ((hash_f32(x, y, (iter as u32) * 37 + step * 11 + 1) * 2.0 - 1.0)
                        * rad as f32)
                        .round() as i32;
                let ry = best.1 as i32
                    + ((hash_f32(x, y, (iter as u32) * 37 + step * 11 + 5) * 2.0 - 1.0)
                        * rad as f32)
                        .round() as i32;
                if rx >= half && rx < w as i32 - half && ry >= half && ry < h as i32 - half {
                    let (rxu, ryu) = (rx as usize, ry as usize);
                    if valid_source[ryu * w + rxu] {
                        let d = patch_cost(x, y, rxu, ryu, work);
                        if d < best_d {
                            best_d = d;
                            best = (rxu, ryu);
                        }
                    }
                }
                rad /= 2;
                step += 1;
            }

            nnf[idx] = best;
            nnf_dist[idx] = best_d;
        }

        // Sharp coherence voting: strongly prefer lowest-error patch (prevents blurry mush!)
        let prev = work.to_vec();
        let is_final = iter + 1 == iters;
        for &(x, y) in &hole_pixels {
            let (sx, sy) = nnf[y * w + x];
            if is_final {
                // Final pass takes sharp center + minimal 4-neighbor inverse-error blend to preserve crisp grain/texture
                let c0 = prev[sy * w + sx];
                let mut acc = [c0[0] * 4.0, c0[1] * 4.0, c0[2] * 4.0];
                let mut wsum = 4.0f32;
                for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                    let nx = (x as i32 + dx).clamp(0, w as i32 - 1) as usize;
                    let ny = (y as i32 + dy).clamp(0, h as i32 - 1) as usize;
                    if is_hole[ny * w + nx] {
                        let (bx, by) = nnf[ny * w + nx];
                        let psx = (bx as i32 - dx).clamp(0, w as i32 - 1) as usize;
                        let psy = (by as i32 - dy).clamp(0, h as i32 - 1) as usize;
                        let wt = 1.0 / (1.0 + nnf_dist[ny * w + nx] * 4.0);
                        let p = prev[psy * w + psx];
                        acc[0] += p[0] * wt;
                        acc[1] += p[1] * wt;
                        acc[2] += p[2] * wt;
                        wsum += wt;
                    }
                }
                work[y * w + x] = [acc[0] / wsum, acc[1] / wsum, acc[2] / wsum];
            } else {
                let mut acc = [0.0f32; 3];
                let mut wt_sum = 0.0f32;
                for dy in -1i32..=1 {
                    for dx in -1i32..=1 {
                        let nx = (x as i32 + dx).clamp(0, w as i32 - 1) as usize;
                        let ny = (y as i32 + dy).clamp(0, h as i32 - 1) as usize;
                        let (psx, psy, wt) = if is_hole[ny * w + nx] {
                            let (bx, by) = nnf[ny * w + nx];
                            (
                                (bx as i32 - dx).clamp(0, w as i32 - 1) as usize,
                                (by as i32 - dy).clamp(0, h as i32 - 1) as usize,
                                if dx == 0 && dy == 0 {
                                    3.0
                                } else {
                                    1.0 / (1.0 + nnf_dist[ny * w + nx] * 3.0)
                                },
                            )
                        } else {
                            (sx, sy, 2.0)
                        };
                        let p = prev[psy * w + psx];
                        acc[0] += p[0] * wt;
                        acc[1] += p[1] * wt;
                        acc[2] += p[2] * wt;
                        wt_sum += wt;
                    }
                }
                work[y * w + x] = [acc[0] / wt_sum, acc[1] / wt_sum, acc[2] / wt_sum];
            }
        }
    }

    nnf
}

/// 3-Level Multi-Scale Pyramid PatchMatch + Harmonic Poisson Seamless Blending Object Removal.
/// Eliminates blurry mush & ghost outlines by solving macro structure at coarse scale, refining crisp
/// donor textures at full scale, and smoothly matching illumination across the hole boundary.
pub fn inpaint_object_removal(img: &RgbImage, mask_r8: &[u8]) -> RgbImage {
    let w = img.width() as usize;
    let h = img.height() as usize;
    if w < 12 || h < 12 || mask_r8.len() != w * h {
        return img.clone();
    }

    // Dilate painted mask by 2px so semi-transparent object edges never survive as ghost halos
    let raw_hole: Vec<bool> = mask_r8.iter().map(|&v| v > 24).collect();
    if !raw_hole.iter().any(|&b| b) {
        return img.clone();
    }
    let is_hole = dilate_hole(&raw_hole, w, h, 2);

    let orig_f32: Vec<[f32; 3]> = img
        .pixels()
        .map(|p| {
            [
                p.0[0] as f32 / 255.0,
                p.0[1] as f32 / 255.0,
                p.0[2] as f32 / 255.0,
            ]
        })
        .collect();

    // Build up to 3 pyramid levels (full -> 1/2 -> 1/4) when ROI is large enough
    let mut pyr_img: Vec<(Vec<[f32; 3]>, usize, usize)> = vec![(orig_f32.clone(), w, h)];
    let mut pyr_hole: Vec<Vec<bool>> = vec![is_hole.clone()];
    while pyr_img.len() < 3 {
        let (ref cur_img, cw, ch) = pyr_img[pyr_img.len() - 1];
        if cw.min(ch) < 64 {
            break;
        }
        let (ni, nw, nh) = downsample_rgb_half(cur_img, cw, ch);
        let (nhole, _, _) = downsample_hole_half(&pyr_hole[pyr_hole.len() - 1], cw, ch);
        if !nhole.iter().any(|&b| b) {
            break;
        }
        pyr_img.push((ni, nw, nh));
        pyr_hole.push(nhole);
    }

    // Solve coarse-to-fine, propagating macro structure NNF downward to full resolution
    let pyr_len = pyr_img.len();
    let mut prev_nnf: Option<NnfGrid> = None;
    for lvl in (0..pyr_len).rev() {
        let (ref mut lvl_buf, lw, lh) = pyr_img[lvl];
        let lvl_hole = &pyr_hole[lvl];
        let half = if lvl == pyr_len - 1 { 4 } else { 3 };
        let iters = if lvl == 0 { 4 } else { 5 };
        let init_ref = prev_nnf
            .as_ref()
            .map(|(n, pw, ph)| (n.as_slice(), *pw, *ph));
        let nnf = patchmatch_level(lvl_buf, lvl_hole, lw, lh, half, iters, init_ref);
        prev_nnf = Some((nnf, lw, lh));
    }

    let mut work = pyr_img.remove(0).0;

    // Harmonic Boundary Illumination Correction (Poisson-like seamless gradient matching):
    // Compute color difference along the 1px outer rim of the hole and diffuse smoothly inward!
    let mut residual = vec![[0.0f32; 3]; w * h];
    let mut is_rim = vec![false; w * h];
    let hole_pixels: Vec<(usize, usize)> = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .filter(|&(x, y)| is_hole[y * w + x])
        .collect();

    for &(x, y) in &hole_pixels {
        let mut rim_acc = [0.0f32; 3];
        let mut rim_cnt = 0.0f32;
        for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
            let nx = x as i32 + dx;
            let ny = y as i32 + dy;
            if nx >= 0 && nx < w as i32 && ny >= 0 && ny < h as i32 {
                let nidx = ny as usize * w + nx as usize;
                if !is_hole[nidx] {
                    let o = orig_f32[nidx];
                    let f = work[y * w + x];
                    rim_acc[0] += o[0] - f[0];
                    rim_acc[1] += o[1] - f[1];
                    rim_acc[2] += o[2] - f[2];
                    rim_cnt += 1.0;
                }
            }
        }
        if rim_cnt > 0.0 {
            is_rim[y * w + x] = true;
            residual[y * w + x] = [
                (rim_acc[0] / rim_cnt).clamp(-0.22, 0.22),
                (rim_acc[1] / rim_cnt).clamp(-0.22, 0.22),
                (rim_acc[2] / rim_cnt).clamp(-0.22, 0.22),
            ];
        }
    }

    // 24 Jacobi iterations spread boundary tone smoothly across the interior without softening texture!
    let mut res_tmp = residual.clone();
    for _ in 0..24 {
        for &(x, y) in &hole_pixels {
            let idx = y * w + x;
            if is_rim[idx] {
                res_tmp[idx] = residual[idx];
                continue;
            }
            let l = if x > 0 { residual[idx - 1] } else { [0.0; 3] };
            let r = if x + 1 < w {
                residual[idx + 1]
            } else {
                [0.0; 3]
            };
            let u = if y > 0 { residual[idx - w] } else { [0.0; 3] };
            let d = if y + 1 < h {
                residual[idx + w]
            } else {
                [0.0; 3]
            };
            res_tmp[idx] = [
                0.25 * (l[0] + r[0] + u[0] + d[0]),
                0.25 * (l[1] + r[1] + u[1] + d[1]),
                0.25 * (l[2] + r[2] + u[2] + d[2]),
            ];
        }
        std::mem::swap(&mut residual, &mut res_tmp);
    }

    for &(x, y) in &hole_pixels {
        let idx = y * w + x;
        let f = work[idx];
        let d = residual[idx];
        work[idx] = [
            (f[0] + d[0] * 0.78).clamp(0.0, 1.0),
            (f[1] + d[1] * 0.78).clamp(0.0, 1.0),
            (f[2] + d[2] * 0.78).clamp(0.0, 1.0),
        ];
    }

    // Build smooth 2px outer feather alpha mask from dilated hole so boundary transition is invisible
    let mut alpha = vec![0.0f32; w * h];
    for i in 0..(w * h) {
        if is_hole[i] {
            alpha[i] = 1.0;
        }
    }
    let mut alpha_smooth = alpha.clone();
    for _ in 0..2 {
        for y in 1..h.saturating_sub(1) {
            for x in 1..w.saturating_sub(1) {
                let idx = y * w + x;
                if is_hole[idx] {
                    let avg = 0.2
                        * (alpha[idx]
                            + alpha[idx - 1]
                            + alpha[idx + 1]
                            + alpha[idx - w]
                            + alpha[idx + w]);
                    alpha_smooth[idx] = avg.max(if raw_hole[idx] { 1.0 } else { 0.0 });
                }
            }
        }
        std::mem::swap(&mut alpha, &mut alpha_smooth);
    }

    let mut out = img.clone();
    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            let a = alpha[idx].clamp(0.0, 1.0);
            if a <= 0.01 {
                continue;
            }
            let orig = img.get_pixel(x as u32, y as u32).0;
            let fill = work[idx];
            let r = (orig[0] as f32 * (1.0 - a) + fill[0] * 255.0 * a)
                .round()
                .clamp(0.0, 255.0) as u8;
            let g = (orig[1] as f32 * (1.0 - a) + fill[1] * 255.0 * a)
                .round()
                .clamp(0.0, 255.0) as u8;
            let b = (orig[2] as f32 * (1.0 - a) + fill[2] * 255.0 * a)
                .round()
                .clamp(0.0, 255.0) as u8;
            out.put_pixel(x as u32, y as u32, Rgb([r, g, b]));
        }
    }
    out
}
