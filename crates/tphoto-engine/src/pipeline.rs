// language: Rust, file: crates/tphoto-engine/src/pipeline.rs, target: macOS aarch64
use crate::ai_ops::{apply_deband_buf, apply_optical_lens_blur_buf, apply_portrait_studio_buf};
use crate::color::{
    agx_highlight_shoulder, apply_calibration, apply_cat16_white_balance, apply_color_grading,
    apply_hsl, apply_point_colors, linear_to_srgb, luminance, rgb_to_hsl, srgb_to_linear,
    CompiledToneCurve,
};
use crate::error::{EngineError, Result};
use crate::io::RgbF32Image;
use crate::lut::{resolve_lut, Lut3D};
use crate::params::{
    CropTransform, DevelopParams, EffectBlendMode, EffectLayer, FilmLabParams, HealSpot, LocalMask,
    MaskCombineOp, MaskShape,
};
use crate::vision::{decode_alpha_rle_b64, rasterize_brush_strokes};
use image::{imageops::FilterType, Rgb, RgbImage};
use rayon::prelude::*;

/// Fast deterministic 32-bit hash for photographic film grain (matches GLSL ES 3.00 `grainNoise` bit-for-bit).
#[inline]
fn grain_noise(x: u32, y: u32, size: f32, res_scale: f32) -> f32 {
    let scale = ((0.35 + (size / 100.0) * 1.8) * res_scale).max(0.25);
    let gx = (x as f32 / scale).floor() as u32;
    let gy = (y as f32 / scale).floor() as u32;
    let mut n = gx.wrapping_mul(374_761_393u32) ^ gy.wrapping_mul(668_265_263u32);
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177u32);
    let u = ((n ^ (n >> 16)) & 0xFFFFu32) as f32 / 65535.0;
    (u - 0.5) * 2.0
}

/// Bilinear sample an `RgbImage` at normalized UV coordinates (0..=1) returning [r, g, b] in 0..=1.
#[inline]
fn sample_rgb_bilinear(img: &RgbImage, u: f32, v: f32) -> [f32; 3] {
    let w = img.width().max(1);
    let h = img.height().max(1);
    let fx = u.clamp(0.0, 1.0) * (w - 1) as f32;
    let fy = v.clamp(0.0, 1.0) * (h - 1) as f32;
    let x0 = fx.floor() as u32;
    let y0 = fy.floor() as u32;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let tx = fx - x0 as f32;
    let ty = fy - y0 as f32;

    let p00 = img.get_pixel(x0, y0).0;
    let p10 = img.get_pixel(x1, y0).0;
    let p01 = img.get_pixel(x0, y1).0;
    let p11 = img.get_pixel(x1, y1).0;
    let mut out = [0.0f32; 3];
    for c in 0..3 {
        let top = p00[c] as f32 + (p10[c] as f32 - p00[c] as f32) * tx;
        let bot = p01[c] as f32 + (p11[c] as f32 - p01[c] as f32) * tx;
        out[c] = (top + (bot - top) * ty) / 255.0;
    }
    out
}

/// Apply non-destructive Spot Healing / Clone patches in post-crop normalized UV space (matches WebGL2 PASS 1).
#[inline]
fn evaluate_heal_spots(
    img: &RgbImage,
    nx: f32,
    ny: f32,
    aspect: f32,
    spots: &[HealSpot],
    base_rgb: [f32; 3],
) -> [f32; 3] {
    let mut col = base_rgb;
    for spot in spots.iter().take(64) {
        let rad = spot.radius.clamp(0.004, 0.25);
        let dx = (nx - spot.x) * aspect;
        let dy = ny - spot.y;
        let dist = (dx * dx + dy * dy).sqrt() / rad;
        if dist >= 1.0 {
            continue;
        }
        let f = (spot.feather / 100.0).clamp(0.05, 1.0);
        let w_raw = (1.0 - (dist - (1.0 - f)) / f).clamp(0.0, 1.0);
        let w = w_raw * w_raw * (3.0 - 2.0 * w_raw) * (spot.opacity / 100.0).clamp(0.0, 1.0);
        if w <= 1e-4 {
            continue;
        }
        let du = (nx + (spot.source_x - spot.x)).clamp(0.0, 1.0);
        let dv = (ny + (spot.source_y - spot.y)).clamp(0.0, 1.0);
        let donor = sample_rgb_bilinear(img, du, dv);

        let patched = if spot.heal_mode {
            let rx = (rad * 1.12) / aspect.max(1e-4);
            let ry = rad * 1.12;
            let drx = rx * std::f32::consts::FRAC_1_SQRT_2;
            let dry = ry * std::f32::consts::FRAC_1_SQRT_2;
            // 8-tap circular perimeter ring color/luminance match (zero blotch on smooth gradients)
            let ring_avg = |cx: f32, cy: f32| -> [f32; 3] {
                let taps = [
                    sample_rgb_bilinear(img, cx - rx, cy),
                    sample_rgb_bilinear(img, cx + rx, cy),
                    sample_rgb_bilinear(img, cx, cy - ry),
                    sample_rgb_bilinear(img, cx, cy + ry),
                    sample_rgb_bilinear(img, cx - drx, cy - dry),
                    sample_rgb_bilinear(img, cx + drx, cy - dry),
                    sample_rgb_bilinear(img, cx - drx, cy + dry),
                    sample_rgb_bilinear(img, cx + drx, cy + dry),
                ];
                let mut acc = [0.0f32; 3];
                for t in taps {
                    acc[0] += t[0];
                    acc[1] += t[1];
                    acc[2] += t[2];
                }
                [acc[0] * 0.125, acc[1] * 0.125, acc[2] * 0.125]
            };
            let t_ring = ring_avg(spot.x, spot.y);
            let d_ring = ring_avg(spot.source_x, spot.source_y);
            [
                (donor[0] + (t_ring[0] - d_ring[0])).clamp(0.0, 1.0),
                (donor[1] + (t_ring[1] - d_ring[1])).clamp(0.0, 1.0),
                (donor[2] + (t_ring[2] - d_ring[2])).clamp(0.0, 1.0),
            ]
        } else {
            donor
        };

        col[0] += (patched[0] - col[0]) * w;
        col[1] += (patched[1] - col[1]) * w;
        col[2] += (patched[2] - col[2]) * w;
    }
    col
}

/// Evaluate single-pixel color grading chain (shared by pipeline and 3D LUT baker for exact parity).
#[inline]
pub fn evaluate_pixel_color_grade(
    r_in: f32,
    g_in: f32,
    b_in: f32,
    params: &DevelopParams,
    curve: &CompiledToneCurve,
    lut: Option<&Lut3D>,
) -> (f32, f32, f32) {
    let mut r = r_in;
    let mut g = g_in;
    let mut b = b_in;

    // 1 & 2. White Balance + Exposure (either Scene-Referred Linear CAT16 + AgX OR classic sRGB PV11)
    if params.linear_color_science {
        let mut lr = srgb_to_linear(r);
        let mut lg = srgb_to_linear(g);
        let mut lb = srgb_to_linear(b);
        if params.temperature.abs() > 1e-4 || params.tint.abs() > 1e-4 {
            (lr, lg, lb) = apply_cat16_white_balance(lr, lg, lb, params.temperature, params.tint);
        }
        if params.exposure.abs() > 1e-4 {
            let gain = 2.0f32.powf(params.exposure);
            lr *= gain;
            lg *= gain;
            lb *= gain;
        }
        (lr, lg, lb) = agx_highlight_shoulder(lr, lg, lb);
        r = linear_to_srgb(lr);
        g = linear_to_srgb(lg);
        b = linear_to_srgb(lb);
    } else {
        // 1. White Balance (Temperature & Tint in linear-ish gain multipliers)
        if params.temperature.abs() > 1e-4 || params.tint.abs() > 1e-4 {
            let temp = params.temperature / 100.0;
            let tint = params.tint / 100.0;
            let r_gain = 1.0 + temp * 0.28 + tint * 0.08;
            let g_gain = 1.0 - tint * 0.16;
            let b_gain = 1.0 - temp * 0.28 + tint * 0.08;
            r *= r_gain;
            g *= g_gain;
            b *= b_gain;
        }

        // 2. Exposure (-5..+5 EV) with smooth highlight roll-off (film-like shoulder, prevents harsh digital clip)
        if params.exposure.abs() > 1e-4 {
            let gain = 2.0f32.powf(params.exposure);
            r *= gain;
            g *= gain;
            b *= gain;
            let shoulder = |v: f32| -> f32 {
                if v <= 0.88 {
                    v
                } else {
                    0.88 + (v - 0.88) / (1.0 + (v - 0.88) * 1.45)
                }
            };
            if params.exposure > 0.0 {
                r = shoulder(r);
                g = shoulder(g);
                b = shoulder(b);
            }
        }
    }

    r = r.clamp(0.0, 1.0);
    g = g.clamp(0.0, 1.0);
    b = b.clamp(0.0, 1.0);

    // 3. Highlights / Shadows / Whites / Blacks (luminance-preserving tonal regions)
    if params.highlights.abs() > 1e-4
        || params.shadows.abs() > 1e-4
        || params.whites.abs() > 1e-4
        || params.blacks.abs() > 1e-4
    {
        let l = luminance(r, g, b);
        let w_shadow = (1.0 - l).powf(2.4);
        let w_highlight = l.powf(2.2);
        let w_black = (1.0 - l).powf(4.5);
        let w_white = l.powf(3.8);

        let delta = (params.shadows / 100.0) * 0.34 * w_shadow
            + (params.highlights / 100.0) * 0.34 * w_highlight
            + (params.blacks / 100.0) * 0.24 * w_black
            + (params.whites / 100.0) * 0.24 * w_white;

        r = (r + delta).clamp(0.0, 1.0);
        g = (g + delta).clamp(0.0, 1.0);
        b = (b + delta).clamp(0.0, 1.0);
    }

    // 4. Contrast (smooth S-curve around perceptual mid-gray 0.5)
    if params.contrast.abs() > 1e-4 {
        let c = params.contrast / 100.0;
        let factor = if c >= 0.0 {
            1.0 + c * 0.72
        } else {
            1.0 + c * 0.55
        };
        let apply_c = |v: f32| -> f32 {
            let centered = (v - 0.5) * factor + 0.5;
            // Subtle S-curve protection near extremes
            let s = v - (std::f32::consts::TAU * v).sin() / std::f32::consts::TAU;
            (centered * 0.8 + (v + (s - v) * c * 0.45) * 0.2).clamp(0.0, 1.0)
        };
        r = apply_c(r);
        g = apply_c(g);
        b = apply_c(b);
    }

    // 5. Dehaze (dark-channel inspired atmospheric transmission & contrast restore)
    if params.dehaze.abs() > 1e-4 {
        let d = params.dehaze / 100.0;
        let min_c = r.min(g).min(b);
        if d > 0.0 {
            let airlight = 0.92;
            let t = (1.0 - d * 0.52 * (min_c / airlight)).clamp(0.28, 1.0);
            r = ((r - airlight * (1.0 - t)) / t).clamp(0.0, 1.0);
            g = ((g - airlight * (1.0 - t)) / t).clamp(0.0, 1.0);
            b = ((b - airlight * (1.0 - t)) / t).clamp(0.0, 1.0);
            // Boost subtle local saturation lost to haze
            let l = luminance(r, g, b);
            let sat_boost = 1.0 + d * 0.24;
            r = (l + (r - l) * sat_boost).clamp(0.0, 1.0);
            g = (l + (g - l) * sat_boost).clamp(0.0, 1.0);
            b = (l + (b - l) * sat_boost).clamp(0.0, 1.0);
        } else {
            // Negative dehaze = atmospheric mist glow
            let mist = -d * 0.35;
            r = (r * (1.0 - mist) + 0.88 * mist).clamp(0.0, 1.0);
            g = (g * (1.0 - mist) + 0.90 * mist).clamp(0.0, 1.0);
            b = (b * (1.0 - mist) + 0.94 * mist).clamp(0.0, 1.0);
        }
    }

    // 6. Camera Calibration Primaries
    let (cr, cg, cb) = apply_calibration(r, g, b, &params.calibration);
    r = cr;
    g = cg;
    b = cb;

    // 7. Parametric + Point Tone Curve (RGB + R/G/B)
    let (tr, tg, tb) = curve.apply(r, g, b);
    r = tr;
    g = tg;
    b = tb;

    // 8. 8-Channel HSL / Color Mixer
    let (hr, hg, hb) = apply_hsl(r, g, b, &params.hsl);
    r = hr;
    g = hg;
    b = hb;

    // 8b. Point Color (3D HSL targeted swatches)
    if !params.point_colors.is_empty() {
        (r, g, b) = apply_point_colors(r, g, b, &params.point_colors);
    }

    // 9. Vibrance (skin-tone protected smart saturation) & Saturation
    if params.vibrance.abs() > 1e-4 {
        let vib = params.vibrance / 100.0;
        let max_c = r.max(g).max(b);
        let min_c = r.min(g).min(b);
        let sat = max_c - min_c;
        let l = luminance(r, g, b);
        // Protect warm orange skin tones from oversaturation
        let skin_guard = if r > g && g > b {
            1.0 - ((r - b).clamp(0.0, 0.6) * 0.65)
        } else {
            1.0
        };
        let amt = vib * (1.0 - sat).powf(1.2) * skin_guard * 0.85;
        r = (l + (r - l) * (1.0 + amt)).clamp(0.0, 1.0);
        g = (l + (g - l) * (1.0 + amt)).clamp(0.0, 1.0);
        b = (l + (b - l) * (1.0 + amt)).clamp(0.0, 1.0);
    }

    if params.saturation.abs() > 1e-4 {
        let l = luminance(r, g, b);
        let s = 1.0 + params.saturation / 100.0;
        r = (l + (r - l) * s).clamp(0.0, 1.0);
        g = (l + (g - l) * s).clamp(0.0, 1.0);
        b = (l + (b - l) * s).clamp(0.0, 1.0);
    }

    // 10. 3-Way + Global Color Grading Wheels
    let (gr, gg, gb) = apply_color_grading(r, g, b, &params.color_grading);
    r = gr;
    g = gg;
    b = gb;

    // 11. Film Matte Fade
    if params.effects.fade > 1e-4 {
        let lift = (params.effects.fade / 100.0) * 0.14;
        r = lift + r * (1.0 - lift * 0.75);
        g = lift + g * (1.0 - lift * 0.75);
        b = lift + b * (1.0 - lift * 0.75);
    }

    // 12. Black & White Mixer (if enabled)
    if params.black_and_white {
        let (h, s, _l) = rgb_to_hsl(r, g, b);
        let base_l = luminance(r, g, b);
        let mix = params.bw_mix.as_array();
        let centers = [0.0f32, 30.0, 60.0, 120.0, 180.0, 235.0, 280.0, 325.0];
        let mut bonus = 0.0f32;
        for i in 0..8 {
            let mut d = (h - centers[i]).abs().rem_euclid(360.0);
            if d > 180.0 {
                d = 360.0 - d;
            }
            let w = (1.0 - d / 55.0).max(0.0);
            bonus += (mix[i] / 100.0) * w * s * 0.35;
        }
        let bw = (base_l + bonus).clamp(0.0, 1.0);
        r = bw;
        g = bw;
        b = bw;
    }

    // 13. 3D LUT Blending
    if let Some(lut3d) = lut {
        let strength = (params.lut_intensity / 100.0).clamp(0.0, 1.0);
        if strength > 1e-4 {
            let (lr, lg, lb) = lut3d.sample(r, g, b);
            r = r + (lr - r) * strength;
            g = g + (lg - g) * strength;
            b = b + (lb - b) * strength;
        }
    }

    (r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0))
}

struct PreparedMask<'a> {
    mask: &'a LocalMask,
    raster: Option<(u32, u32, Vec<u8>)>,
}

fn prepare_masks<'a>(masks: &[&'a LocalMask], aspect: f32) -> Vec<PreparedMask<'a>> {
    masks
        .iter()
        .map(|&mask| {
            let raster = match &mask.shape {
                MaskShape::RasterMask {
                    width,
                    height,
                    alpha_rle_b64,
                    ..
                } => {
                    let expected = (*width as usize).saturating_mul(*height as usize);
                    if expected > 0 && !alpha_rle_b64.is_empty() {
                        decode_alpha_rle_b64(alpha_rle_b64, expected)
                            .map(|buf| (*width, *height, buf))
                    } else {
                        None
                    }
                }
                MaskShape::BrushStrokes { strokes } => {
                    let buf = rasterize_brush_strokes(strokes, 256, 256, aspect);
                    Some((256, 256, buf))
                }
                _ => None,
            };
            PreparedMask { mask, raster }
        })
        .collect()
}

#[inline]
fn sample_r8_bilinear(data: &[u8], w: u32, h: u32, u: f32, v: f32) -> f32 {
    let wi = w.max(1);
    let hi = h.max(1);
    let fx = (u.clamp(0.0, 1.0) * wi as f32 - 0.5).clamp(0.0, (wi - 1) as f32);
    let fy = (v.clamp(0.0, 1.0) * hi as f32 - 0.5).clamp(0.0, (hi - 1) as f32);
    let x0 = fx.floor() as u32;
    let y0 = fy.floor() as u32;
    let x1 = (x0 + 1).min(wi - 1);
    let y1 = (y0 + 1).min(hi - 1);
    let tx = fx - x0 as f32;
    let ty = fy - y0 as f32;
    let at = |x: u32, y: u32| -> f32 {
        data.get((y * wi + x) as usize).copied().unwrap_or(0) as f32 / 255.0
    };
    let top = at(x0, y0) + (at(x1, y0) - at(x0, y0)) * tx;
    let bot = at(x0, y1) + (at(x1, y1) - at(x0, y1)) * tx;
    top + (bot - top) * ty
}

#[inline]
fn combine_mask_alpha(op: MaskCombineOp, w: f32, prev_w: f32) -> f32 {
    match op {
        MaskCombineOp::Add => w,
        MaskCombineOp::Subtract => (w * (1.0 - prev_w)).clamp(0.0, 1.0),
        MaskCombineOp::Intersect => (w * prev_w).clamp(0.0, 1.0),
    }
}

/// Evaluate local mask alpha (0.0..=1.0) at normalized coordinate (nx, ny).
fn evaluate_mask_weight(pm: &PreparedMask<'_>, nx: f32, ny: f32, r: f32, g: f32, b: f32) -> f32 {
    let mask = pm.mask;
    let raw = match &mask.shape {
        MaskShape::LinearGradient {
            start_x,
            start_y,
            end_x,
            end_y,
        } => {
            let vx = end_x - start_x;
            let vy = end_y - start_y;
            let len_sq = (vx * vx + vy * vy).max(1e-5);
            let t = ((nx - start_x) * vx + (ny - start_y) * vy) / len_sq;
            let clamped = (1.0 - t).clamp(0.0, 1.0);
            clamped * clamped * (3.0 - 2.0 * clamped)
        }
        MaskShape::RadialGradient {
            center_x,
            center_y,
            radius_x,
            radius_y,
            feather,
        } => {
            let dx = (nx - center_x) / radius_x.max(0.01);
            let dy = (ny - center_y) / radius_y.max(0.01);
            let dist = (dx * dx + dy * dy).sqrt();
            let f = (feather / 100.0).clamp(0.02, 1.0);
            let inner = 1.0 - f;
            let w = (1.0 - (dist - inner) / f.max(0.01)).clamp(0.0, 1.0);
            w * w * (3.0 - 2.0 * w)
        }
        MaskShape::LuminanceRange {
            min_luma,
            max_luma,
            smoothness,
        } => {
            let l = luminance(r, g, b);
            let sm = smoothness.clamp(0.02, 0.5);
            let lo = ((l - (min_luma - sm)) / sm).clamp(0.0, 1.0);
            let hi = (((max_luma + sm) - l) / sm).clamp(0.0, 1.0);
            lo * hi
        }
        MaskShape::ColorRange {
            target_hue,
            hue_range,
            min_sat,
        } => {
            let (h, s, _) = rgb_to_hsl(r, g, b);
            let mut d = (h - target_hue).abs().rem_euclid(360.0);
            if d > 180.0 {
                d = 360.0 - d;
            }
            let hw = (1.0 - d / hue_range.max(5.0)).clamp(0.0, 1.0);
            let sw = ((s - min_sat) / 0.15 + 1.0).clamp(0.0, 1.0);
            hw * sw
        }
        MaskShape::SkyAuto { horizon_y, feather } => {
            let l = luminance(r, g, b);
            let f = (feather / 100.0).clamp(0.05, 0.6);
            let vert = ((horizon_y + f - ny) / (2.0 * f)).clamp(0.0, 1.0);
            let sky_tone = ((b - r * 0.55) * 1.4 + l * 0.65).clamp(0.0, 1.0);
            (vert * sky_tone).clamp(0.0, 1.0)
        }
        MaskShape::SubjectRadial {
            center_x,
            center_y,
            radius,
            feather,
        } => {
            let dx = (nx - center_x) / radius.max(0.05);
            let dy = (ny - center_y) / (radius * 1.2).max(0.05);
            let dist = (dx * dx + dy * dy).sqrt();
            let f = (feather / 100.0).clamp(0.05, 1.0);
            let w = (1.0 - (dist - (1.0 - f)) / f).clamp(0.0, 1.0);
            w * w * (3.0 - 2.0 * w)
        }
        MaskShape::RasterMask { .. } | MaskShape::BrushStrokes { .. } => {
            if let Some((rw, rh, ref buf)) = pm.raster {
                sample_r8_bilinear(buf, rw, rh, nx, ny)
            } else {
                0.0
            }
        }
    };

    let directed = if mask.inverted { 1.0 - raw } else { raw };
    directed * (mask.opacity / 100.0).clamp(0.0, 1.0)
}

/// Exact 9-tap separable Gaussian blur with linear tap interpolation matching GLSL `BLUR_FRAG_SRC`
/// bit-for-bit in O(W * H * passes) constant time regardless of radius!
fn separable_gaussian_blur(
    buf: &[[f32; 3]],
    width: usize,
    height: usize,
    radius_px: f32,
    passes: usize,
) -> Vec<[f32; 3]> {
    if radius_px <= 1e-4 || passes == 0 || width == 0 || height == 0 {
        return buf.to_vec();
    }
    const W: [f32; 5] = [0.22702703, 0.19459459, 0.12162162, 0.05405405, 0.01621622];
    let step_scale = (radius_px / 4.0).max(0.5);
    let max_x = (width - 1) as f32;
    let max_y = (height - 1) as f32;

    let mut cur = buf.to_vec();
    let mut tmp = vec![[0.0f32; 3]; width * height];

    for _ in 0..passes {
        // Horizontal 9-tap pass with linear sampling + CLAMP_TO_EDGE (exact WebGL2 texel center parity)
        tmp.par_chunks_mut(width)
            .enumerate()
            .for_each(|(y, out_row)| {
                let row = &cur[y * width..(y + 1) * width];
                for (x, dst) in out_row.iter_mut().enumerate().take(width) {
                    let xf = x as f32;
                    let c0 = row[x];
                    let mut r = c0[0] * W[0];
                    let mut g = c0[1] * W[0];
                    let mut b = c0[2] * W[0];
                    for (tap, &wt) in W.iter().enumerate().skip(1) {
                        let off = tap as f32 * step_scale;
                        for sx in [(xf + off).clamp(0.0, max_x), (xf - off).clamp(0.0, max_x)] {
                            let i0 = sx.floor() as usize;
                            let i1 = (i0 + 1).min(width - 1);
                            let frac = sx - i0 as f32;
                            let p0 = row[i0];
                            let p1 = row[i1];
                            r += (p0[0] + (p1[0] - p0[0]) * frac) * wt;
                            g += (p0[1] + (p1[1] - p0[1]) * frac) * wt;
                            b += (p0[2] + (p1[2] - p0[2]) * frac) * wt;
                        }
                    }
                    *dst = [r, g, b];
                }
            });

        // Vertical 9-tap pass with linear sampling + CLAMP_TO_EDGE
        let src = &tmp;
        cur.par_chunks_mut(width)
            .enumerate()
            .for_each(|(y, out_row)| {
                let yf = y as f32;
                let mut tap_y: [(usize, usize, f32, f32); 8] = [(0, 0, 0.0, 0.0); 8];
                let mut k = 0usize;
                for (tap, &wt) in W.iter().enumerate().skip(1) {
                    let off = tap as f32 * step_scale;
                    for sy in [(yf + off).clamp(0.0, max_y), (yf - off).clamp(0.0, max_y)] {
                        let y0 = sy.floor() as usize;
                        let y1 = (y0 + 1).min(height - 1);
                        let frac = sy - y0 as f32;
                        tap_y[k] = (y0 * width, y1 * width, frac, wt);
                        k += 1;
                    }
                }
                let center_row = &src[y * width..(y + 1) * width];
                for (x, dst) in out_row.iter_mut().enumerate().take(width) {
                    let c0 = center_row[x];
                    let mut r = c0[0] * W[0];
                    let mut g = c0[1] * W[0];
                    let mut b = c0[2] * W[0];
                    for &(row0, row1, frac, wt) in &tap_y {
                        let p0 = src[row0 + x];
                        let p1 = src[row1 + x];
                        r += (p0[0] + (p1[0] - p0[0]) * frac) * wt;
                        g += (p0[1] + (p1[1] - p0[1]) * frac) * wt;
                        b += (p0[2] + (p1[2] - p0[2]) * frac) * wt;
                    }
                    *dst = [r, g, b];
                }
            });
    }

    cur
}

/// Apply Crop, Straighten, 90° Rotation, Flip & Perspective Geometry cleanly.
pub fn apply_geometry(img: &RgbImage, crop: &CropTransform) -> Result<RgbImage> {
    apply_geometry_with_lens(img, crop, 0.0)
}

/// Apply Geometry plus optional Brown-Conrady optical lens distortion (-100..=100).
pub fn apply_geometry_with_lens(
    img: &RgbImage,
    crop: &CropTransform,
    lens_distortion: f32,
) -> Result<RgbImage> {
    if crop.is_identity() && lens_distortion.abs() <= 1e-3 {
        return Ok(img.clone());
    }

    // 1. Quarter-turn rotations
    let mut working = match crop.rotate_90.rem_euclid(4) {
        1 => image::imageops::rotate90(img),
        2 => image::imageops::rotate180(img),
        3 => image::imageops::rotate270(img),
        _ => img.clone(),
    };

    // 2. Flips
    if crop.flip_horizontal {
        working = image::imageops::flip_horizontal(&working);
    }
    if crop.flip_vertical {
        working = image::imageops::flip_vertical(&working);
    }

    let w = working.width();
    let h = working.height();
    if w == 0 || h == 0 {
        return Err(EngineError::InvalidDimensions {
            width: w,
            height: h,
        });
    }

    // 3. Straighten + Perspective + Optical Lens Distortion warp (bilinear) if requested
    if crop.straighten.abs() > 1e-3
        || crop.perspective_v.abs() > 1e-3
        || crop.perspective_h.abs() > 1e-3
        || lens_distortion.abs() > 1e-3
    {
        let rad = -crop.straighten.to_radians();
        let cos_a = rad.cos();
        let sin_a = rad.sin();
        let zoom = 1.0 + rad.abs().sin() * 0.45;
        let pv = crop.perspective_v / 100.0 * 0.25;
        let ph = crop.perspective_h / 100.0 * 0.25;
        let k_dist = (lens_distortion / 100.0) * 0.28;
        let dist_zoom = if k_dist < 0.0 {
            1.0 + k_dist.abs() * 0.45
        } else {
            1.0
        };

        let rot_aspect = w as f32 / h.max(1) as f32;
        let src = &working;
        let mut out_bytes = vec![0u8; (w * h * 3) as usize];

        out_bytes
            .par_chunks_mut((w * 3) as usize)
            .enumerate()
            .for_each(|(y, row)| {
                let ny = ((y as f32 + 0.5) / h.max(1) as f32) * 2.0 - 1.0;
                for x in 0..w {
                    let nx = ((x as f32 + 0.5) / w.max(1) as f32) * 2.0 - 1.0;
                    // Perspective keystone adjustment (exact match to GLSL mapUvShared)
                    let mut ux = nx / (1.0 + ny * pv).max(0.35);
                    let mut uy = ny / (1.0 + ux * ph).max(0.35);

                    if rad.abs() > 1e-4 {
                        let px = (ux * rot_aspect) / zoom;
                        let py = uy / zoom;
                        let prx = px * cos_a - py * sin_a;
                        let pry = px * sin_a + py * cos_a;
                        ux = prx / rot_aspect.max(1e-4);
                        uy = pry;
                    }

                    if k_dist.abs() > 1e-4 {
                        let r2 = ux * ux + uy * uy;
                        let scale = 1.0 + k_dist * r2 + k_dist * 0.25 * r2 * r2;
                        ux = (ux / dist_zoom) * scale;
                        uy = (uy / dist_zoom) * scale;
                    }

                    let u = ux * 0.5 + 0.5;
                    let v = uy * 0.5 + 0.5;
                    let dst = (x * 3) as usize;
                    if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
                        row[dst] = 15;
                        row[dst + 1] = 18;
                        row[dst + 2] = 23;
                        continue;
                    }

                    let rx = (u * w as f32 - 0.5).clamp(0.0, (w - 1) as f32);
                    let ry = (v * h as f32 - 0.5).clamp(0.0, (h - 1) as f32);

                    let x0 = rx.floor() as u32;
                    let y0 = ry.floor() as u32;
                    let x1 = (x0 + 1).min(w - 1);
                    let y1 = (y0 + 1).min(h - 1);
                    let fx = (rx - x0 as f32).clamp(0.0, 1.0);
                    let fy = (ry - y0 as f32).clamp(0.0, 1.0);

                    let p00 = src.get_pixel(x0, y0).0;
                    let p10 = src.get_pixel(x1, y0).0;
                    let p01 = src.get_pixel(x0, y1).0;
                    let p11 = src.get_pixel(x1, y1).0;

                    for c in 0..3 {
                        let top = p00[c] as f32 + (p10[c] as f32 - p00[c] as f32) * fx;
                        let bot = p01[c] as f32 + (p11[c] as f32 - p01[c] as f32) * fx;
                        let val = top + (bot - top) * fy;
                        row[dst + c] = val.round().clamp(0.0, 255.0) as u8;
                    }
                }
            });

        working = RgbImage::from_raw(w, h, out_bytes).ok_or(EngineError::InvalidDimensions {
            width: w,
            height: h,
        })?;
    }

    // 4. Normalized Crop Rectangle
    let l = crop.left.clamp(0.0, 0.98);
    let t = crop.top.clamp(0.0, 0.98);
    let r = crop.right.clamp(l + 0.02, 1.0);
    let b = crop.bottom.clamp(t + 0.02, 1.0);

    let x0 = (l * w as f32).round() as u32;
    let y0 = (t * h as f32).round() as u32;
    let cw = (((r - l) * w as f32).round() as u32).clamp(1, w - x0);
    let ch = (((b - t) * h as f32).round() as u32).clamp(1, h - y0);

    Ok(image::imageops::crop_imm(&working, x0, y0, cw, ch).to_image())
}

fn apply_geometry_f32(
    img: &RgbF32Image,
    crop: &CropTransform,
    lens_distortion: f32,
) -> Result<RgbF32Image> {
    if crop.is_identity() && lens_distortion.abs() <= 1e-3 {
        return Ok(img.clone());
    }
    let src_w = img.width;
    let src_h = img.height;
    if src_w == 0 || src_h == 0 {
        return Err(EngineError::InvalidDimensions {
            width: src_w,
            height: src_h,
        });
    }
    let r90 = crop.rotate_90.rem_euclid(4);
    let (rot_w, rot_h) = if r90 == 1 || r90 == 3 {
        (src_h, src_w)
    } else {
        (src_w, src_h)
    };
    let l = crop.left.clamp(0.0, 0.98);
    let t = crop.top.clamp(0.0, 0.98);
    let r = crop.right.clamp(l + 0.02, 1.0);
    let b = crop.bottom.clamp(t + 0.02, 1.0);
    let out_w = (((r - l) * rot_w as f32).round() as u32).max(1);
    let out_h = (((b - t) * rot_h as f32).round() as u32).max(1);

    let rad = -crop.straighten.to_radians();
    let cos_a = rad.cos();
    let sin_a = rad.sin();
    let zoom = 1.0 + rad.abs().sin() * 0.45;
    let pv = crop.perspective_v / 100.0 * 0.25;
    let ph = crop.perspective_h / 100.0 * 0.25;
    let k_dist = (lens_distortion / 100.0) * 0.28;
    let dist_zoom = if k_dist < 0.0 {
        1.0 + k_dist.abs() * 0.45
    } else {
        1.0
    };
    let rot_aspect = rot_w as f32 / rot_h.max(1) as f32;

    let mut out = vec![0.0f32; (out_w as usize) * (out_h as usize) * 3];
    out.par_chunks_mut((out_w as usize) * 3)
        .enumerate()
        .for_each(|(y, row)| {
            let v_crop = (y as f32 + 0.5) / out_h as f32;
            let cy = t + (b - t) * v_crop;
            let ny = cy * 2.0 - 1.0;
            for x in 0..out_w {
                let u_crop = (x as f32 + 0.5) / out_w as f32;
                let cx = l + (r - l) * u_crop;
                let nx = cx * 2.0 - 1.0;

                let mut ux = nx / (1.0 + ny * pv).max(0.35);
                let mut uy = ny / (1.0 + ux * ph).max(0.35);
                if rad.abs() > 1e-4 {
                    let px = (ux * rot_aspect) / zoom;
                    let py = uy / zoom;
                    let prx = px * cos_a - py * sin_a;
                    let pry = px * sin_a + py * cos_a;
                    ux = prx / rot_aspect.max(1e-4);
                    uy = pry;
                }
                if k_dist.abs() > 1e-4 {
                    let r2 = ux * ux + uy * uy;
                    let scale = 1.0 + k_dist * r2 + k_dist * 0.25 * r2 * r2;
                    ux = (ux / dist_zoom) * scale;
                    uy = (uy / dist_zoom) * scale;
                }
                let mut mu = ux * 0.5 + 0.5;
                let mut mv = uy * 0.5 + 0.5;
                if crop.flip_horizontal {
                    mu = 1.0 - mu;
                }
                if crop.flip_vertical {
                    mv = 1.0 - mv;
                }
                let (su, sv) = match r90 {
                    1 => (mv, 1.0 - mu),
                    2 => (1.0 - mu, 1.0 - mv),
                    3 => (1.0 - mv, mu),
                    _ => (mu, mv),
                };
                let dst = (x as usize) * 3;
                if !(0.0..=1.0).contains(&su) || !(0.0..=1.0).contains(&sv) {
                    row[dst] = 0.06;
                    row[dst + 1] = 0.07;
                    row[dst + 2] = 0.09;
                    continue;
                }
                let rx = (su * src_w as f32 - 0.5).clamp(0.0, (src_w - 1) as f32);
                let ry = (sv * src_h as f32 - 0.5).clamp(0.0, (src_h - 1) as f32);
                let x0 = rx.floor() as u32;
                let y0 = ry.floor() as u32;
                let x1 = (x0 + 1).min(src_w - 1);
                let y1 = (y0 + 1).min(src_h - 1);
                let fx = (rx - x0 as f32).clamp(0.0, 1.0);
                let fy = (ry - y0 as f32).clamp(0.0, 1.0);
                let i00 = ((y0 * src_w + x0) as usize) * 3;
                let i10 = ((y0 * src_w + x1) as usize) * 3;
                let i01 = ((y1 * src_w + x0) as usize) * 3;
                let i11 = ((y1 * src_w + x1) as usize) * 3;
                for c in 0..3 {
                    let top = img.data[i00 + c] + (img.data[i10 + c] - img.data[i00 + c]) * fx;
                    let bot = img.data[i01 + c] + (img.data[i11 + c] - img.data[i01 + c]) * fx;
                    row[dst + c] = top + (bot - top) * fy;
                }
            }
        });
    Ok(RgbF32Image {
        width: out_w,
        height: out_h,
        data: out,
    })
}

#[inline]
fn apply_film_lab_pixel(p: [f32; 3], fl: &FilmLabParams, x: u32, y: u32) -> [f32; 3] {
    if !fl.enabled {
        return p;
    }
    let mut r = p[0].clamp(0.0, 1.0).powf(2.2);
    let mut g = p[1].clamp(0.0, 1.0).powf(2.2);
    let mut b = p[2].clamp(0.0, 1.0).powf(2.2);

    // Subtractive CMY printer lights (Cyan absorbs Red, Magenta absorbs Green, Yellow absorbs Blue)
    let c_gain = (1.0 - (fl.cmy_cyan / 100.0) * 0.45).clamp(0.35, 1.85);
    let m_gain = (1.0 - (fl.cmy_magenta / 100.0) * 0.45).clamp(0.35, 1.85);
    let y_gain = (1.0 - (fl.cmy_yellow / 100.0) * 0.45).clamp(0.35, 1.85);
    r *= c_gain;
    g *= m_gain;
    b *= y_gain;

    // Photochemical Print Density & D-Max paper shoulder
    if fl.print_density.abs() > 1e-4 {
        let dens_gain = 2.0f32.powf((fl.print_density / 100.0) * 0.72);
        let dmax_gamma = 1.0 + (fl.print_density.max(0.0) / 100.0) * 0.28;
        r = (r * dens_gain).max(0.0).powf(dmax_gamma);
        g = (g * dens_gain).max(0.0).powf(dmax_gamma);
        b = (b * dens_gain).max(0.0).powf(dmax_gamma);
    }

    // Film Highlight Compression (smooth linear-light shoulder roll-off)
    if fl.film_compression > 1e-4 {
        let k = (fl.film_compression / 100.0) * 1.45;
        let roll = |v: f32| (v * (1.0 + k * 0.32)) / (1.0 + v * k);
        r = roll(r);
        g = roll(g);
        b = roll(b);
    }

    // Optical specular bloom lift in linear highlights
    if fl.optical_bloom > 1e-4 {
        let bl = fl.optical_bloom / 100.0;
        let lum = (0.2126 * r + 0.7152 * g + 0.0722 * b).clamp(0.0, 2.0);
        let hi = ((lum - 0.35) / 0.65).clamp(0.0, 1.0);
        let glow = hi * hi * bl * 0.22;
        r += glow * 1.08;
        g += glow * 0.96;
        b += glow * 0.84;
    }

    let mut sr = r.clamp(0.0, 1.0).powf(1.0 / 2.2);
    let mut sg = g.clamp(0.0, 1.0).powf(1.0 / 2.2);
    let mut sb = b.clamp(0.0, 1.0).powf(1.0 / 2.2);

    // Photochemical RGB dye-cloud silver grain (channel-independent midtone clusters)
    if fl.rgb_silver_grain > 1e-4 {
        let amt = (fl.rgb_silver_grain / 100.0) * 0.095;
        let lum = luminance(sr, sg, sb);
        let mid_w = 0.35 + 0.65 * (1.0 - (2.0 * lum - 1.0).powi(2));
        let nr = grain_noise(x, y, 22.0, 1.0);
        let ng = grain_noise(x.wrapping_add(19), y.wrapping_add(37), 22.0, 1.0);
        let nb = grain_noise(x.wrapping_add(53), y.wrapping_add(11), 22.0, 1.0);
        sr = (sr + nr * amt * mid_w).clamp(0.0, 1.0);
        sg = (sg + ng * amt * mid_w).clamp(0.0, 1.0);
        sb = (sb + nb * amt * mid_w).clamp(0.0, 1.0);
    }

    [sr, sg, sb]
}

#[inline]
fn blend_channel(base: f32, over: f32, mode: EffectBlendMode) -> f32 {
    match mode {
        EffectBlendMode::Normal => over,
        EffectBlendMode::Multiply => base * over,
        EffectBlendMode::Screen => 1.0 - (1.0 - base) * (1.0 - over),
        EffectBlendMode::Overlay => {
            if base < 0.5 {
                2.0 * base * over
            } else {
                1.0 - 2.0 * (1.0 - base) * (1.0 - over)
            }
        }
        EffectBlendMode::SoftLight => (1.0 - 2.0 * over) * base * base + 2.0 * over * base,
    }
}

#[inline]
fn apply_effect_layer_pixel(p: [f32; 3], layer: &EffectLayer) -> [f32; 3] {
    if !layer.enabled || layer.opacity <= 0.1 || layer.intensity <= 0.1 {
        return p;
    }
    let alpha = ((layer.opacity / 100.0) * (layer.intensity / 100.0)).clamp(0.0, 1.0);
    let lum = luminance(p[0], p[1], p[2]);
    let effect_rgb: [f32; 3] = match layer.kind.as_str() {
        "bleach_bypass" => {
            let c = |v: f32| ((v - 0.5) * 1.38 + 0.5).clamp(0.0, 1.0);
            [
                c(p[0] * 0.38 + lum * 0.62),
                c(p[1] * 0.38 + lum * 0.62),
                c(p[2] * 0.38 + lum * 0.62),
            ]
        }
        "split_warmth" => {
            let hi = lum.powf(1.2);
            let sh = (1.0 - lum).powf(1.2);
            [
                (p[0] + hi * 0.14 - sh * 0.06).clamp(0.0, 1.0),
                (p[1] + hi * 0.05 + sh * 0.01).clamp(0.0, 1.0),
                (p[2] - hi * 0.10 + sh * 0.11).clamp(0.0, 1.0),
            ]
        }
        "matte_lift" => [
            (0.07 + p[0] * 0.87).clamp(0.0, 1.0),
            (0.065 + p[1] * 0.87).clamp(0.0, 1.0),
            (0.075 + p[2] * 0.86).clamp(0.0, 1.0),
        ],
        "orton_dream" => {
            let lift = |v: f32| (1.0 - (1.0 - v) * (1.0 - v * 0.65)).clamp(0.0, 1.0);
            [lift(p[0]), lift(p[1]), lift(p[2])]
        }
        "film_halation" => {
            let hi = ((lum - 0.62) / 0.38).clamp(0.0, 1.0);
            [
                (p[0] + hi * 0.28).clamp(0.0, 1.0),
                (p[1] + hi * 0.11).clamp(0.0, 1.0),
                (p[2] + hi * 0.03).clamp(0.0, 1.0),
            ]
        }
        _ => {
            let scurve = |v: f32| {
                let s = v * v * (3.0 - 2.0 * v);
                (v * 0.55 + s * 0.45).clamp(0.0, 1.0)
            };
            let sr = scurve(p[0]);
            let sg = scurve(p[1]);
            let sb = scurve(p[2]);
            let sl = luminance(sr, sg, sb);
            [
                (sl + (sr - sl) * 1.15).clamp(0.0, 1.0),
                (sl + (sg - sl) * 1.15).clamp(0.0, 1.0),
                (sl + (sb - sl) * 1.15).clamp(0.0, 1.0),
            ]
        }
    };

    let br = blend_channel(p[0], effect_rgb[0], layer.blend_mode);
    let bg = blend_channel(p[1], effect_rgb[1], layer.blend_mode);
    let bb = blend_channel(p[2], effect_rgb[2], layer.blend_mode);
    [
        (p[0] * (1.0 - alpha) + br * alpha).clamp(0.0, 1.0),
        (p[1] * (1.0 - alpha) + bg * alpha).clamp(0.0, 1.0),
        (p[2] * (1.0 - alpha) + bb * alpha).clamp(0.0, 1.0),
    ]
}

/// Process a full `RgbImage` through T-Photo's multi-threaded f32 Lightroom Develop pipeline.
pub fn process_image(img: &RgbImage, params: &DevelopParams) -> Result<RgbImage> {
    let cropped = apply_geometry_with_lens(img, &params.crop, params.effects.lens_distortion)?;
    let width = cropped.width() as usize;
    let height = cropped.height() as usize;
    if width == 0 || height == 0 {
        return Err(EngineError::InvalidDimensions {
            width: cropped.width(),
            height: cropped.height(),
        });
    }

    let raw = cropped.as_raw();
    let pixel_count = width * height;
    let has_heals = !params.heal_spots.is_empty();
    let aspect = width as f32 / height.max(1) as f32;
    let mut initial: Vec<[f32; 3]> = vec![[0.0; 3]; pixel_count];
    initial.par_iter_mut().enumerate().for_each(|(idx, dst)| {
        let base = idx * 3;
        let x = idx % width;
        let y = idx / width;
        let nx = (x as f32 + 0.5) / (width.max(1) as f32);
        let ny = (y as f32 + 0.5) / (height.max(1) as f32);
        let src_rgb = [
            raw[base] as f32 / 255.0,
            raw[base + 1] as f32 / 255.0,
            raw[base + 2] as f32 / 255.0,
        ];
        *dst = if has_heals {
            evaluate_heal_spots(&cropped, nx, ny, aspect, &params.heal_spots, src_rgb)
        } else {
            src_rgb
        };
    });

    let work = run_develop_stages_f32(initial, width, height, params);
    let mut out_raw = vec![0u8; pixel_count * 3];
    out_raw
        .par_chunks_mut(width * 3)
        .enumerate()
        .for_each(|(y, out_row)| {
            for x in 0..width {
                let p = work[y * width + x];
                let off = x * 3;
                out_row[off] = (p[0].clamp(0.0, 1.0) * 255.0).round() as u8;
                out_row[off + 1] = (p[1].clamp(0.0, 1.0) * 255.0).round() as u8;
                out_row[off + 2] = (p[2].clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        });

    RgbImage::from_raw(width as u32, height as u32, out_raw).ok_or(EngineError::InvalidDimensions {
        width: width as u32,
        height: height as u32,
    })
}

/// Process a 32-bit float image end-to-end in full floating-point precision (16-bit PNG/TIFF & HDR export).
pub fn process_image_f32(img: &RgbF32Image, params: &DevelopParams) -> Result<RgbF32Image> {
    let cropped = apply_geometry_f32(img, &params.crop, params.effects.lens_distortion)?;
    let width = cropped.width as usize;
    let height = cropped.height as usize;
    if width == 0 || height == 0 {
        return Err(EngineError::InvalidDimensions {
            width: cropped.width,
            height: cropped.height,
        });
    }
    let pixel_count = width * height;
    let has_heals = !params.heal_spots.is_empty();
    let heal_proxy = if has_heals {
        Some(cropped.to_rgb8())
    } else {
        None
    };
    let aspect = width as f32 / height.max(1) as f32;
    let mut initial: Vec<[f32; 3]> = vec![[0.0; 3]; pixel_count];
    initial.par_iter_mut().enumerate().for_each(|(idx, dst)| {
        let base = idx * 3;
        let src_rgb = [
            cropped.data[base],
            cropped.data[base + 1],
            cropped.data[base + 2],
        ];
        if let Some(ref proxy) = heal_proxy {
            let x = idx % width;
            let y = idx / width;
            let nx = (x as f32 + 0.5) / (width.max(1) as f32);
            let ny = (y as f32 + 0.5) / (height.max(1) as f32);
            *dst = evaluate_heal_spots(proxy, nx, ny, aspect, &params.heal_spots, src_rgb);
        } else {
            *dst = src_rgb;
        }
    });

    let work = run_develop_stages_f32(initial, width, height, params);
    let mut flat = Vec::with_capacity(pixel_count * 3);
    for p in work {
        flat.push(p[0].clamp(0.0, 1.0));
        flat.push(p[1].clamp(0.0, 1.0));
        flat.push(p[2].clamp(0.0, 1.0));
    }
    Ok(RgbF32Image {
        width: cropped.width,
        height: cropped.height,
        data: flat,
    })
}

fn run_develop_stages_f32(
    mut work: Vec<[f32; 3]>,
    width: usize,
    height: usize,
    params: &DevelopParams,
) -> Vec<[f32; 3]> {
    let curve = CompiledToneCurve::compile(&params.tone_curve);
    let loaded_lut: Option<Lut3D> = params
        .lut_id
        .as_deref()
        .filter(|s| !s.is_empty())
        .and_then(|id| resolve_lut(id).ok());

    // Stage 1: Optical Lens Vignette + Pixel-wise Global Color Grade + Unlimited Local Masks
    let active_mask_refs: Vec<&LocalMask> = params.masks.iter().filter(|m| m.enabled).collect();
    let aspect = width as f32 / height.max(1) as f32;
    let active_masks = prepare_masks(&active_mask_refs, aspect);
    let lens_vig = params.effects.lens_vignette;
    work.par_iter_mut().enumerate().for_each(|(idx, dst)| {
        let x = idx % width;
        let y = idx / width;
        let nx = (x as f32 + 0.5) / (width.max(1) as f32);
        let ny = (y as f32 + 0.5) / (height.max(1) as f32);

        let mut healed = *dst;
        if lens_vig.abs() > 1e-4 {
            let vnx = nx * 2.0 - 1.0;
            let vny = ny * 2.0 - 1.0;
            let r2 = ((vnx * vnx + vny * vny) * 0.5).clamp(0.0, 1.0);
            let lv = (1.0 + (lens_vig / 100.0) * 0.55 * r2).max(0.15);
            healed[0] = (healed[0] * lv).clamp(0.0, 1.0);
            healed[1] = (healed[1] * lv).clamp(0.0, 1.0);
            healed[2] = (healed[2] * lv).clamp(0.0, 1.0);
        }

        let (mut r, mut g, mut b) = evaluate_pixel_color_grade(
            healed[0],
            healed[1],
            healed[2],
            params,
            &curve,
            loaded_lut.as_ref(),
        );

        // Apply active local adjustment masks (including AI Raster, Freehand Brush & Add/Sub/Intersect)
        if !active_masks.is_empty() {
            let mut prev_w = 0.0f32;
            for pm in &active_masks {
                let mask = pm.mask;
                let raw_w = evaluate_mask_weight(pm, nx, ny, r, g, b);
                let w = combine_mask_alpha(mask.combine_op, raw_w, prev_w);
                prev_w = w;
                if w <= 1e-4 {
                    continue;
                }
                let mut mr = r;
                let mut mg = g;
                let mut mb = b;

                if mask.temp.abs() > 1e-4 || mask.tint.abs() > 1e-4 {
                    let t = mask.temp / 100.0;
                    let ti = mask.tint / 100.0;
                    mr *= 1.0 + t * 0.25 + ti * 0.06;
                    mg *= 1.0 - ti * 0.14;
                    mb *= 1.0 - t * 0.25 + ti * 0.06;
                }
                if mask.exposure.abs() > 1e-4 {
                    let gain = 2.0f32.powf(mask.exposure);
                    mr *= gain;
                    mg *= gain;
                    mb *= gain;
                }
                mr = mr.clamp(0.0, 1.0);
                mg = mg.clamp(0.0, 1.0);
                mb = mb.clamp(0.0, 1.0);

                if mask.highlights.abs() > 1e-4 || mask.shadows.abs() > 1e-4 {
                    let ml = luminance(mr, mg, mb);
                    let delta = (mask.shadows / 100.0) * 0.32 * (1.0 - ml).powf(2.2)
                        + (mask.highlights / 100.0) * 0.32 * ml.powf(2.0);
                    mr = (mr + delta).clamp(0.0, 1.0);
                    mg = (mg + delta).clamp(0.0, 1.0);
                    mb = (mb + delta).clamp(0.0, 1.0);
                }
                if mask.contrast.abs() > 1e-4 {
                    let f = 1.0 + (mask.contrast / 100.0) * 0.65;
                    mr = ((mr - 0.5) * f + 0.5).clamp(0.0, 1.0);
                    mg = ((mg - 0.5) * f + 0.5).clamp(0.0, 1.0);
                    mb = ((mb - 0.5) * f + 0.5).clamp(0.0, 1.0);
                }
                if mask.dehaze.abs() > 1e-4 {
                    let d = mask.dehaze / 100.0;
                    let min_c = mr.min(mg).min(mb);
                    let t = (1.0 - d * 0.45 * min_c).clamp(0.35, 1.0);
                    mr = ((mr - 0.9 * (1.0 - t)) / t).clamp(0.0, 1.0);
                    mg = ((mg - 0.9 * (1.0 - t)) / t).clamp(0.0, 1.0);
                    mb = ((mb - 0.9 * (1.0 - t)) / t).clamp(0.0, 1.0);
                }
                if mask.saturation.abs() > 1e-4 {
                    let ml = luminance(mr, mg, mb);
                    let s = 1.0 + mask.saturation / 100.0;
                    mr = (ml + (mr - ml) * s).clamp(0.0, 1.0);
                    mg = (ml + (mg - ml) * s).clamp(0.0, 1.0);
                    mb = (ml + (mb - ml) * s).clamp(0.0, 1.0);
                }

                r = r + (mr - r) * w;
                g = g + (mg - g) * w;
                b = b + (mb - b) * w;
            }
        }

        *dst = [r, g, b];
    });

    let min_dim = width.min(height) as f32;

    // Stage 2: Edge-Preserving Noise Reduction, Portrait Skin Smooth & Chromatic Aberration Defringe
    if params.detail.noise_luminance > 1e-3
        || params.detail.noise_color > 1e-3
        || params.detail.skin_smooth > 1e-3
        || params.effects.chromatic_fix > 1e-3
    {
        let smooth_r = (min_dim * 0.004).clamp(1.0, 12.0);
        let blurred = separable_gaussian_blur(&work, width, height, smooth_r, 1);
        let nl = (params.detail.noise_luminance / 100.0).clamp(0.0, 1.0);
        let nc = (params.detail.noise_color / 100.0).clamp(0.0, 1.0);
        let sk = (params.detail.skin_smooth / 100.0).clamp(0.0, 1.0);
        let cf = (params.effects.chromatic_fix / 100.0).clamp(0.0, 1.0);

        work.par_iter_mut().enumerate().for_each(|(i, p)| {
            let bp = blurred[i];
            let mut l_orig = luminance(p[0], p[1], p[2]);
            let l_blur = luminance(bp[0], bp[1], bp[2]);
            let edge = (l_orig - l_blur).abs();
            // Edge-preserving bilateral weight (keeps sharp edges intact!)
            let edge_preserve = (-edge * edge / 0.008).exp();

            // Chromatic aberration purple/green fringe suppression on high-contrast edges
            if cf > 1e-4 {
                let edge_gate = ((edge - 0.025) / 0.06).clamp(0.0, 1.0);
                let purple = (p[0].min(p[2]) - p[1]).max(0.0);
                let green = (p[1] - p[0].max(p[2])).max(0.0);
                let fringe = ((purple + green) * 4.0).clamp(0.0, 1.0) * edge_gate * cf;
                if fringe > 1e-4 {
                    let w = fringe * 0.92;
                    let tr = (l_orig + (bp[0] - l_blur) * 0.45).clamp(0.0, 1.0);
                    let tg = (l_orig + (bp[1] - l_blur) * 0.45).clamp(0.0, 1.0);
                    let tb = (l_orig + (bp[2] - l_blur) * 0.45).clamp(0.0, 1.0);
                    p[0] += (tr - p[0]) * w;
                    p[1] += (tg - p[1]) * w;
                    p[2] += (tb - p[2]) * w;
                    l_orig = luminance(p[0], p[1], p[2]);
                }
            }

            // Color noise smoothing (replace chroma difference while keeping sharp luma)
            if nc > 1e-4 {
                let w = nc * 0.85;
                let dr = (bp[0] - l_blur) - (p[0] - l_orig);
                let dg = (bp[1] - l_blur) - (p[1] - l_orig);
                let db = (bp[2] - l_blur) - (p[2] - l_orig);
                p[0] = (p[0] + dr * w).clamp(0.0, 1.0);
                p[1] = (p[1] + dg * w).clamp(0.0, 1.0);
                p[2] = (p[2] + db * w).clamp(0.0, 1.0);
            }

            // Luminance noise smoothing
            if nl > 1e-4 {
                let w = nl * 0.72 * edge_preserve;
                p[0] += (bp[0] - p[0]) * w;
                p[1] += (bp[1] - p[1]) * w;
                p[2] += (bp[2] - p[2]) * w;
            }

            // Portrait skin smooth (targets warm skin hues + preserves eyes/hair edges)
            if sk > 1e-4 {
                let (h, s, l) = rgb_to_hsl(p[0], p[1], p[2]);
                let is_skin = (h <= 46.0 || h >= 345.0)
                    && (0.12..=0.72).contains(&s)
                    && (0.25..=0.90).contains(&l);
                if is_skin {
                    let w = sk * 0.65 * edge_preserve;
                    p[0] += (bp[0] - p[0]) * w;
                    p[1] += (bp[1] - p[1]) * w;
                    p[2] += (bp[2] - p[2]) * w;
                }
            }
        });
    }

    // Stage 2b: Edge-Preserving Smart Deband / Deposterize (kills 8-bit sky & gradient banding)
    if params.detail.deband > 0.5 {
        apply_deband_buf(&mut work, width, height, params.detail.deband);
    }

    // Stage 2c: Evoto-Class 2-Band Frequency Separation AI Portrait Studio (0đ/photo)
    if !params.portrait.is_identity() {
        apply_portrait_studio_buf(&mut work, width, height, &params.portrait);
    }

    // Stage 3: Multi-Scale Presence (Clarity + Texture) & Unsharp Mask Sharpening (Global + Local Masks)
    let has_mask_clarity = active_masks.iter().any(|pm| pm.mask.clarity.abs() > 1e-3);
    let has_mask_sharpness = active_masks.iter().any(|pm| pm.mask.sharpness.abs() > 1e-3);
    let need_clarity = params.clarity.abs() > 1e-3 || has_mask_clarity;
    let need_texture = params.texture.abs() > 1e-3;
    let need_sharpen = params.detail.sharpen_amount > 1e-3 || has_mask_sharpness;

    if need_clarity || need_texture || need_sharpen {
        if need_clarity {
            let rad = (min_dim * 0.014).clamp(2.5, 48.0);
            let low = separable_gaussian_blur(&work, width, height, rad, 2);
            let global_amt = (params.clarity / 100.0) * 0.62;
            work.par_iter_mut().enumerate().for_each(|(i, p)| {
                let mut total_clarity = global_amt;
                if has_mask_clarity {
                    let x = i % width;
                    let y = i / width;
                    let nx = (x as f32 + 0.5) / (width.max(1) as f32);
                    let ny = (y as f32 + 0.5) / (height.max(1) as f32);
                    let mut prev_w = 0.0f32;
                    for pm in &active_masks {
                        let raw_w = evaluate_mask_weight(pm, nx, ny, p[0], p[1], p[2]);
                        let mw = combine_mask_alpha(pm.mask.combine_op, raw_w, prev_w);
                        prev_w = mw;
                        if pm.mask.clarity.abs() > 1e-3 {
                            total_clarity += (pm.mask.clarity / 100.0) * 0.55 * mw;
                        }
                    }
                }
                if total_clarity.abs() > 1e-4 {
                    let l = luminance(p[0], p[1], p[2]);
                    let mid_mask = 1.0 - (2.0 * l - 1.0).powi(2);
                    let gain = total_clarity * (0.35 + 0.65 * mid_mask);
                    for c in 0..3 {
                        p[c] = (p[c] + (p[c] - low[i][c]) * gain).clamp(0.0, 1.0);
                    }
                }
            });
        }

        if need_texture || need_sharpen {
            let rad = (params.detail.sharpen_radius.clamp(0.5, 3.0)
                * 1.6
                * (min_dim / 900.0).clamp(0.75, 4.0))
            .clamp(0.8, 14.0);
            let fine_blur = separable_gaussian_blur(&work, width, height, rad, 1);
            let tex_amt = (params.texture / 100.0) * 0.45;
            let detail_factor =
                0.65 + (params.detail.sharpen_detail / 100.0).clamp(0.0, 1.0) * 0.70;
            let sh_amt = (params.detail.sharpen_amount / 100.0) * detail_factor;
            let mask_thresh = (params.detail.sharpen_masking / 100.0) * 0.08;
            work.par_iter_mut().enumerate().for_each(|(i, p)| {
                let l_diff = (luminance(p[0], p[1], p[2])
                    - luminance(fine_blur[i][0], fine_blur[i][1], fine_blur[i][2]))
                .abs();
                let edge_gate = if l_diff > mask_thresh { 1.0 } else { 0.0 };
                let mut total = tex_amt + sh_amt * edge_gate;
                if has_mask_sharpness {
                    let x = i % width;
                    let y = i / width;
                    let nx = (x as f32 + 0.5) / (width.max(1) as f32);
                    let ny = (y as f32 + 0.5) / (height.max(1) as f32);
                    let mut prev_w = 0.0f32;
                    for pm in &active_masks {
                        let raw_w = evaluate_mask_weight(pm, nx, ny, p[0], p[1], p[2]);
                        let mw = combine_mask_alpha(pm.mask.combine_op, raw_w, prev_w);
                        prev_w = mw;
                        if pm.mask.sharpness.abs() > 1e-3 {
                            total += (pm.mask.sharpness / 100.0) * 0.65 * mw;
                        }
                    }
                }
                if total.abs() > 1e-4 {
                    for c in 0..3 {
                        p[c] = (p[c] + (p[c] - fine_blur[i][c]) * total).clamp(0.0, 1.0);
                    }
                }
            });
        }
    }

    // Stage 3c: Optical AI Lens Blur (5/7/9-blade polygonal Bokeh + Cat's Eye + Specular Bloom)
    if params.lens_blur.enabled && params.lens_blur.blur_amount > 0.5 {
        apply_optical_lens_blur_buf(&mut work, width, height, &params.lens_blur);
    }

    // Stage 4: 35mm Optical Halation & Orton Dream Glow (Beats Lightroom!)
    if params.effects.halation > 1e-3 || params.effects.orton_glow > 1e-3 {
        let glow_rad = (min_dim * 0.016).clamp(3.0, 56.0);
        let hal = params.effects.halation / 100.0;
        let ort = params.effects.orton_glow / 100.0;

        if hal > 1e-4 {
            // Isolate bright highlights (>0.72), blur, and add warm crimson/orange optical film scatter
            let highlights: Vec<[f32; 3]> = work
                .par_iter()
                .map(|p| {
                    let l = luminance(p[0], p[1], p[2]);
                    let k = ((l - 0.72) / 0.28).clamp(0.0, 1.0);
                    [p[0] * k, p[1] * k * 0.42, p[2] * k * 0.12]
                })
                .collect();
            let bloom = separable_gaussian_blur(&highlights, width, height, glow_rad, 2);
            work.par_iter_mut().enumerate().for_each(|(i, p)| {
                // Screen-blend halation scatter
                let s = hal * 0.75;
                p[0] = (1.0 - (1.0 - p[0]) * (1.0 - (bloom[i][0] * s).clamp(0.0, 0.9)))
                    .clamp(0.0, 1.0);
                p[1] = (1.0 - (1.0 - p[1]) * (1.0 - (bloom[i][1] * s).clamp(0.0, 0.9)))
                    .clamp(0.0, 1.0);
                p[2] = (1.0 - (1.0 - p[2]) * (1.0 - (bloom[i][2] * s).clamp(0.0, 0.9)))
                    .clamp(0.0, 1.0);
            });
        }

        if ort > 1e-4 {
            let bloom = separable_gaussian_blur(&work, width, height, glow_rad, 2);
            let s = ort * 0.55;
            work.par_iter_mut().enumerate().for_each(|(i, p)| {
                let bp = bloom[i];
                // Screen + soft-light dreamy Orton blend
                for c in 0..3 {
                    let screen = 1.0 - (1.0 - p[c]) * (1.0 - bp[c]);
                    let soft = p[c] * (1.0 - s * 0.35) + screen * s * 0.55;
                    p[c] = soft.clamp(0.0, 1.0);
                }
            });
        }
    }

    // Stage 4.5: True Linear Film Lab (CMY Printer Lights + Print Density + Highlight Compression + RGB Silver Grain)
    // and Modular Non-Destructive Effect Stack
    let has_film_lab = params.film_lab.enabled;
    let active_effects: Vec<&EffectLayer> = params
        .effect_stack
        .iter()
        .filter(|e| e.enabled && e.opacity > 0.1 && e.intensity > 0.1)
        .collect();
    if has_film_lab || !active_effects.is_empty() {
        work.par_chunks_mut(width).enumerate().for_each(|(y, row)| {
            for (x, slot) in row.iter_mut().enumerate().take(width) {
                let mut p = *slot;
                if has_film_lab {
                    p = apply_film_lab_pixel(p, &params.film_lab, x as u32, y as u32);
                }
                for layer in &active_effects {
                    p = apply_effect_layer_pixel(p, layer);
                }
                *slot = p;
            }
        });
    }

    // Stage 5: Post-Crop Vignette (with Roundness) + Resolution-Normalized Film Grain (with Roughness) + Encode u8 RGB
    let vig_amt = params.effects.vignette_amount / 100.0;
    let vig_mid = (params.effects.vignette_midpoint / 100.0).clamp(0.05, 1.0);
    let vig_round = (params.effects.vignette_roundness / 100.0).clamp(-1.0, 1.0);
    let vig_feather = (params.effects.vignette_feather / 100.0).clamp(0.05, 1.0);
    let grain_amt = params.effects.grain_amount / 100.0;
    let grain_size = params.effects.grain_size;
    let grain_rough = (params.effects.grain_roughness / 100.0).clamp(0.0, 1.0);
    let grain_res_scale = (min_dim / 1200.0).clamp(0.25, 8.0);

    work.par_chunks_mut(width).enumerate().for_each(|(y, row)| {
        let ny = ((y as f32 + 0.5) / (height.max(1) as f32)) * 2.0 - 1.0;
        for (x, slot) in row.iter_mut().enumerate().take(width) {
            let mut p = *slot;

            if vig_amt.abs() > 1e-4 {
                let nx = ((x as f32 + 0.5) / (width.max(1) as f32)) * 2.0 - 1.0;
                let dist = if vig_round.abs() <= 1e-4 {
                    (nx * nx + ny * ny).sqrt() / std::f32::consts::SQRT_2
                } else {
                    let p_exp = if vig_round < 0.0 {
                        2.0 + (-vig_round) * 4.0
                    } else {
                        2.0 - vig_round * 0.75
                    };
                    let lp = (nx.abs().max(1e-5).powf(p_exp) + ny.abs().max(1e-5).powf(p_exp))
                        .powf(1.0 / p_exp);
                    lp / std::f32::consts::SQRT_2
                };
                let start = vig_mid * 0.72;
                let t = ((dist - start) / vig_feather.max(0.1)).clamp(0.0, 1.0);
                let falloff = t * t * (3.0 - 2.0 * t);
                if vig_amt < 0.0 {
                    let darken = 1.0 + vig_amt * 0.85 * falloff;
                    p[0] *= darken;
                    p[1] *= darken;
                    p[2] *= darken;
                } else {
                    let lift = vig_amt * 0.65 * falloff;
                    p[0] += (1.0 - p[0]) * lift;
                    p[1] += (1.0 - p[1]) * lift;
                    p[2] += (1.0 - p[2]) * lift;
                }
            }

            if grain_amt > 1e-4 {
                let l = luminance(p[0], p[1], p[2]);
                // Real silver halide grain peaks in midtones and tapers in pure blacks/whites
                let mid_w = 1.0 - (2.0 * l - 1.0).powi(2);
                let fine_n = grain_noise(x as u32, y as u32, grain_size, grain_res_scale);
                let coarse_n = grain_noise(x as u32, y as u32, grain_size * 2.35, grain_res_scale);
                let shaped_n = (fine_n * (1.0 - grain_rough * 0.55)
                    + coarse_n * (grain_rough * 0.75))
                    * (0.75 + grain_rough * 0.50);
                let n = shaped_n * grain_amt * 0.14 * (0.35 + 0.65 * mid_w);
                p[0] += n;
                p[1] += n;
                p[2] += n;
            }

            *slot = [
                p[0].clamp(0.0, 1.0),
                p[1].clamp(0.0, 1.0),
                p[2].clamp(0.0, 1.0),
            ];
        }
    });

    // Stage 6: Post-Grade Visual Markup Annotations (Arrows, Steps, Blur/Mosaic, Boxes, Text) & Brand Logo Overlay
    if !params.annotations.is_empty() {
        crate::annotations::apply_annotations_buf(&mut work, width, height, &params.annotations);
    }
    if params.logo_overlay.enabled && !params.logo_overlay.logo_path.is_empty() {
        crate::annotations::apply_logo_overlay_buf(&mut work, width, height, &params.logo_overlay);
    }

    work
}

/// Super-Resolution 2x Upscale (Lanczos3 + edge-guided detail crispness — rivals Pixelmator Pro Super Resolution).
pub fn upscale_2x_crisp(img: &RgbImage) -> Result<RgbImage> {
    let nw = img.width().saturating_mul(2);
    let nh = img.height().saturating_mul(2);
    if nw == 0 || nh == 0 {
        return Err(EngineError::InvalidDimensions {
            width: img.width(),
            height: img.height(),
        });
    }
    let resized = image::imageops::resize(img, nw, nh, FilterType::Lanczos3);
    let mut sharpen_params = DevelopParams::default();
    sharpen_params.detail.sharpen_amount = 52.0;
    sharpen_params.detail.sharpen_radius = 1.1;
    sharpen_params.detail.sharpen_masking = 18.0;
    sharpen_params.texture = 14.0;
    process_image(&resized, &sharpen_params)
}

/// Helper to create a fast thumbnail for gallery / live preview rendering.
pub fn resize_fit(img: &RgbImage, max_edge: u32) -> RgbImage {
    let w = img.width();
    let h = img.height();
    let longest = w.max(h);
    if longest <= max_edge || max_edge == 0 {
        return img.clone();
    }
    let scale = max_edge as f32 / longest as f32;
    let nw = ((w as f32 * scale).round() as u32).max(1);
    let nh = ((h as f32 * scale).round() as u32).max(1);
    image::imageops::resize(img, nw, nh, FilterType::Triangle)
}

/// Convert pixel RGB tuple safely to `Rgb<u8>` (utility for tests & tools).
pub fn to_rgb_u8(r: f32, g: f32, b: f32) -> Rgb<u8> {
    Rgb([
        (r.clamp(0.0, 1.0) * 255.0).round() as u8,
        (g.clamp(0.0, 1.0) * 255.0).round() as u8,
        (b.clamp(0.0, 1.0) * 255.0).round() as u8,
    ])
}
