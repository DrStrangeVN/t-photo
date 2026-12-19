// language: Rust, file: crates/tphoto-engine/src/merge.rs, target: macOS aarch64
//! Computational Photography Multi-Frame Merge Engine (Rust Rayon):
//! 1. HDR Exposure Fusion (Mertens Contrast × Saturation × Well-Exposedness — zero halo tone mapping).
//! 2. Horizontal Panorama Stitch (Normalized Cross-Correlation overlap alignment + cosine feather seam blend).
//! 3. Focus Stacking (Laplacian variance sharpness map fusion for macro & product photography).

use crate::error::{EngineError, Result};
use image::{imageops::FilterType, Rgb, RgbImage};
use rayon::prelude::*;

#[inline]
fn luma(px: [u8; 3]) -> f32 {
    (0.2126 * px[0] as f32 + 0.7152 * px[1] as f32 + 0.0722 * px[2] as f32) / 255.0
}

/// Fast separable box blur over a single-channel f32 weight map to eliminate halo seams.
fn box_blur_f32(src: &[f32], w: usize, h: usize, radius: usize) -> Vec<f32> {
    if radius == 0 || w == 0 || h == 0 {
        return src.to_vec();
    }
    let mut tmp = vec![0.0f32; w * h];
    tmp.par_chunks_mut(w).enumerate().for_each(|(y, out_row)| {
        let row = &src[y * w..(y + 1) * w];
        let mut sum = 0.0f32;
        let mut count = 0usize;
        let r = radius.min(w.saturating_sub(1));
        for &v in row.iter().take(r + 1) {
            sum += v;
            count += 1;
        }
        out_row[0] = sum / count.max(1) as f32;
        for x in 1..w {
            if x + r < w {
                sum += row[x + r];
                count += 1;
            }
            if x > r {
                sum -= row[x - r - 1];
                count -= 1;
            }
            out_row[x] = sum / count.max(1) as f32;
        }
    });

    let mut out = vec![0.0f32; w * h];
    out.par_chunks_mut(w).enumerate().for_each(|(y, out_row)| {
        let y0 = y.saturating_sub(radius);
        let y1 = (y + radius).min(h - 1);
        let inv = 1.0 / (y1 - y0 + 1) as f32;
        for (x, dst) in out_row.iter_mut().enumerate().take(w) {
            let mut sum = 0.0f32;
            for yy in y0..=y1 {
                sum += tmp[yy * w + x];
            }
            *dst = sum * inv;
        }
    });
    out
}

/// Normalize all frames to the first image's resolution so bracket/focus stacks align pixel-to-pixel.
fn align_dimensions(images: &[RgbImage]) -> Result<(u32, u32, Vec<RgbImage>)> {
    if images.len() < 2 {
        return Err(EngineError::UnsupportedFormat {
            path: "merge".to_string(),
            detail: "Cần ít nhất 2 ảnh để thực hiện Computational Merge.".to_string(),
        });
    }
    let w = images[0].width();
    let h = images[0].height();
    if w == 0 || h == 0 {
        return Err(EngineError::InvalidDimensions {
            width: w,
            height: h,
        });
    }
    let aligned: Vec<RgbImage> = images
        .par_iter()
        .map(|im| {
            if im.width() == w && im.height() == h {
                im.clone()
            } else {
                image::imageops::resize(im, w, h, FilterType::CatmullRom)
            }
        })
        .collect();
    Ok((w, h, aligned))
}

/// Compute Laplacian edge contrast map for a frame (shared by Mertens HDR & Focus Stacking).
fn laplacian_energy(img: &RgbImage) -> Vec<f32> {
    let w = img.width() as usize;
    let h = img.height() as usize;
    let raw = img.as_raw();
    let mut gray = vec![0.0f32; w * h];
    gray.par_iter_mut().enumerate().for_each(|(i, dst)| {
        let o = i * 3;
        *dst = luma([raw[o], raw[o + 1], raw[o + 2]]);
    });

    let mut energy = vec![0.0f32; w * h];
    energy
        .par_chunks_mut(w)
        .enumerate()
        .for_each(|(y, out_row)| {
            let ym = y.saturating_sub(1);
            let yp = (y + 1).min(h - 1);
            for (x, dst) in out_row.iter_mut().enumerate().take(w) {
                let xm = x.saturating_sub(1);
                let xp = (x + 1).min(w - 1);
                let c = gray[y * w + x];
                let lap =
                    (gray[ym * w + x] + gray[yp * w + x] + gray[y * w + xm] + gray[y * w + xp]
                        - 4.0 * c)
                        .abs();
                *dst = lap;
            }
        });
    energy
}

/// 1. Mertens HDR Exposure Fusion: fuses bracketed exposures (`-2EV / 0EV / +2EV`) into natural high-dynamic-range output.
pub fn merge_hdr_exposure_fusion(images: &[RgbImage]) -> Result<RgbImage> {
    let (w_u32, h_u32, frames) = align_dimensions(images)?;
    let w = w_u32 as usize;
    let h = h_u32 as usize;
    let n = w * h;
    let blur_rad = ((w.min(h) as f32 * 0.015).round() as usize).clamp(2, 18);

    // Compute per-frame Mertens weight maps: W = Contrast^1 * Saturation^1 * WellExposedness^1
    let weight_maps: Vec<Vec<f32>> = frames
        .par_iter()
        .map(|im| {
            let raw = im.as_raw();
            let contrast = laplacian_energy(im);
            let mut weights = vec![0.0f32; n];
            weights.par_iter_mut().enumerate().for_each(|(i, dst)| {
                let o = i * 3;
                let r = raw[o] as f32 / 255.0;
                let g = raw[o + 1] as f32 / 255.0;
                let b = raw[o + 2] as f32 / 255.0;
                let mean = (r + g + b) / 3.0;
                let sat =
                    (((r - mean).powi(2) + (g - mean).powi(2) + (b - mean).powi(2)) / 3.0).sqrt();
                // Gaussian well-exposedness centered at 0.5 with sigma = 0.22
                let inv_2sig2 = 1.0 / (2.0 * 0.22 * 0.22);
                let wr = (-((r - 0.5).powi(2)) * inv_2sig2).exp();
                let wg = (-((g - 0.5).powi(2)) * inv_2sig2).exp();
                let wb = (-((b - 0.5).powi(2)) * inv_2sig2).exp();
                let exposed = wr * wg * wb;
                *dst = (contrast[i] + 0.02) * (sat + 0.05) * (exposed + 1e-4) + 1e-5;
            });
            box_blur_f32(&weights, w, h, blur_rad)
        })
        .collect();

    let mut out_raw = vec![0u8; n * 3];
    out_raw
        .par_chunks_mut(w * 3)
        .enumerate()
        .for_each(|(y, out_row)| {
            for x in 0..w {
                let idx = y * w + x;
                let mut sum_w = 0.0f32;
                let mut acc = [0.0f32; 3];
                for (f_idx, frame) in frames.iter().enumerate() {
                    let wt = weight_maps[f_idx][idx];
                    let o = idx * 3;
                    let raw = frame.as_raw();
                    acc[0] += raw[o] as f32 * wt;
                    acc[1] += raw[o + 1] as f32 * wt;
                    acc[2] += raw[o + 2] as f32 * wt;
                    sum_w += wt;
                }
                let inv = if sum_w > 1e-8 { 1.0 / sum_w } else { 1.0 };
                let o = x * 3;
                out_row[o] = (acc[0] * inv).round().clamp(0.0, 255.0) as u8;
                out_row[o + 1] = (acc[1] * inv).round().clamp(0.0, 255.0) as u8;
                out_row[o + 2] = (acc[2] * inv).round().clamp(0.0, 255.0) as u8;
            }
        });

    RgbImage::from_raw(w_u32, h_u32, out_raw).ok_or(EngineError::InvalidDimensions {
        width: w_u32,
        height: h_u32,
    })
}

/// 2. Focus Stacking: fuses multi-focus frames by picking/blending highest local Laplacian sharpness per pixel.
pub fn merge_focus_stack(images: &[RgbImage]) -> Result<RgbImage> {
    let (w_u32, h_u32, frames) = align_dimensions(images)?;
    let w = w_u32 as usize;
    let h = h_u32 as usize;
    let n = w * h;
    let smooth_rad = ((w.min(h) as f32 * 0.008).round() as usize).clamp(2, 10);

    // Local focus energy = smoothed Laplacian squared
    let sharpness_maps: Vec<Vec<f32>> = frames
        .par_iter()
        .map(|im| {
            let lap = laplacian_energy(im);
            let sq: Vec<f32> = lap.into_iter().map(|v| v * v).collect();
            box_blur_f32(&sq, w, h, smooth_rad)
        })
        .collect();

    let mut out_raw = vec![0u8; n * 3];
    out_raw
        .par_chunks_mut(w * 3)
        .enumerate()
        .for_each(|(y, out_row)| {
            for x in 0..w {
                let idx = y * w + x;
                let mut max_s = 0.0f32;
                for sm in &sharpness_maps {
                    if sm[idx] > max_s {
                        max_s = sm[idx];
                    }
                }
                // Soft-winner weighting (power 4 over relative sharpness) avoids harsh transitions while keeping razor focus
                let mut sum_w = 0.0f32;
                let mut acc = [0.0f32; 3];
                for (f_idx, frame) in frames.iter().enumerate() {
                    let rel = if max_s > 1e-8 {
                        (sharpness_maps[f_idx][idx] / max_s).clamp(0.0, 1.0)
                    } else {
                        1.0
                    };
                    let wt = rel.powi(4) + 1e-5;
                    let raw = frame.as_raw();
                    let o = idx * 3;
                    acc[0] += raw[o] as f32 * wt;
                    acc[1] += raw[o + 1] as f32 * wt;
                    acc[2] += raw[o + 2] as f32 * wt;
                    sum_w += wt;
                }
                let inv = 1.0 / sum_w.max(1e-8);
                let o = x * 3;
                out_row[o] = (acc[0] * inv).round().clamp(0.0, 255.0) as u8;
                out_row[o + 1] = (acc[1] * inv).round().clamp(0.0, 255.0) as u8;
                out_row[o + 2] = (acc[2] * inv).round().clamp(0.0, 255.0) as u8;
            }
        });

    RgbImage::from_raw(w_u32, h_u32, out_raw).ok_or(EngineError::InvalidDimensions {
        width: w_u32,
        height: h_u32,
    })
}

/// Find best horizontal overlap `ov_x` (in pixels of `right`) and vertical offset `dy` between `left` and `right` via normalized cross-correlation.
fn estimate_horizontal_overlap(left: &RgbImage, right: &RgbImage) -> (u32, i32) {
    let target_h = 96u32.min(left.height()).max(16);
    let scale = left.height() as f32 / target_h as f32;
    let lw_s = ((left.width() as f32 / scale).round() as u32).max(16);
    let rw_s = ((right.width() as f32 / scale).round() as u32).max(16);
    let l_small = image::imageops::resize(left, lw_s, target_h, FilterType::Triangle);
    let r_small = image::imageops::resize(right, rw_s, target_h, FilterType::Triangle);

    let min_ov = ((lw_s.min(rw_s) as f32 * 0.12).round() as u32).max(4);
    let max_ov = ((lw_s.min(rw_s) as f32 * 0.65).round() as u32).max(min_ov + 1);
    let max_dy = ((target_h as f32 * 0.08).round() as i32).max(2);

    let mut best_score = f32::NEG_INFINITY;
    let mut best_ov = (min_ov + max_ov) / 2;
    let mut best_dy = 0i32;

    let step_x = ((max_ov - min_ov) / 28).max(1);
    let mut ov = min_ov;
    while ov <= max_ov {
        for dy in -max_dy..=max_dy {
            let mut sum_l = 0.0f32;
            let mut sum_r = 0.0f32;
            let mut sum_ll = 0.0f32;
            let mut sum_rr = 0.0f32;
            let mut sum_lr = 0.0f32;
            let mut count = 0.0f32;

            let y_start = 0i32.max(-dy) as u32;
            let y_end = (target_h as i32).min(target_h as i32 - dy) as u32;
            let y_step = 2u32;
            let x_step = (ov / 18).max(1);

            let mut y = y_start;
            while y < y_end {
                let ry = (y as i32 + dy) as u32;
                let mut x = 0u32;
                while x < ov {
                    let lx = lw_s - ov + x;
                    let lv = luma(l_small.get_pixel(lx, y).0);
                    let rv = luma(r_small.get_pixel(x, ry).0);
                    sum_l += lv;
                    sum_r += rv;
                    sum_ll += lv * lv;
                    sum_rr += rv * rv;
                    sum_lr += lv * rv;
                    count += 1.0;
                    x += x_step;
                }
                y += y_step;
            }
            if count > 8.0 {
                let ml = sum_l / count;
                let mr = sum_r / count;
                let var_l = (sum_ll / count - ml * ml).max(1e-6);
                let var_r = (sum_rr / count - mr * mr).max(1e-6);
                let cov = sum_lr / count - ml * mr;
                let ncc = cov / (var_l.sqrt() * var_r.sqrt());
                if ncc > best_score {
                    best_score = ncc;
                    best_ov = ov;
                    best_dy = dy;
                }
            }
        }
        ov += step_x;
    }

    let full_ov = ((best_ov as f32 * scale).round() as u32)
        .clamp(8, left.width().min(right.width()).saturating_sub(4));
    let full_dy = (best_dy as f32 * scale).round() as i32;
    (full_ov, full_dy)
}

/// 3. Horizontal Panorama Stitch: aligns left-to-right overlapping shots with NCC & smooth cosine feather seam blending.
pub fn stitch_panorama_horizontal(images: &[RgbImage]) -> Result<RgbImage> {
    if images.len() < 2 {
        return Err(EngineError::UnsupportedFormat {
            path: "panorama".to_string(),
            detail: "Cần ít nhất 2 ảnh để ghép Panorama.".to_string(),
        });
    }
    let ref_h = images[0].height();
    if ref_h == 0 || images[0].width() == 0 {
        return Err(EngineError::InvalidDimensions {
            width: images[0].width(),
            height: ref_h,
        });
    }

    // Match heights across all panorama frames
    let frames: Vec<RgbImage> = images
        .iter()
        .map(|im| {
            if im.height() == ref_h {
                im.clone()
            } else {
                let nw = ((im.width() as f32 * ref_h as f32 / im.height().max(1) as f32).round()
                    as u32)
                    .max(1);
                image::imageops::resize(im, nw, ref_h, FilterType::CatmullRom)
            }
        })
        .collect();

    let mut canvas = frames[0].clone();
    for next in frames.iter().skip(1) {
        let (overlap, dy) = estimate_horizontal_overlap(&canvas, next);
        let cw = canvas.width();
        let nw = next.width();
        let out_w = cw + nw - overlap;
        let out_h = ref_h;
        let mut merged = RgbImage::new(out_w, out_h);

        let blend_start = cw - overlap;
        for y in 0..out_h {
            for x in 0..out_w {
                if x < blend_start {
                    merged.put_pixel(x, y, *canvas.get_pixel(x, y));
                } else if x >= cw {
                    let nx = x - blend_start;
                    let ny = ((y as i32 + dy).clamp(0, out_h as i32 - 1)) as u32;
                    merged.put_pixel(x, y, *next.get_pixel(nx.min(nw - 1), ny));
                } else {
                    // Smooth cosine feather across the overlap band
                    let t = (x - blend_start) as f32 / overlap.max(1) as f32;
                    let w_next = 0.5 - 0.5 * (t * std::f32::consts::PI).cos();
                    let w_prev = 1.0 - w_next;
                    let a = canvas.get_pixel(x, y).0;
                    let nx = (x - blend_start).min(nw - 1);
                    let ny = ((y as i32 + dy).clamp(0, out_h as i32 - 1)) as u32;
                    let b = next.get_pixel(nx, ny).0;
                    merged.put_pixel(
                        x,
                        y,
                        Rgb([
                            (a[0] as f32 * w_prev + b[0] as f32 * w_next)
                                .round()
                                .clamp(0.0, 255.0) as u8,
                            (a[1] as f32 * w_prev + b[1] as f32 * w_next)
                                .round()
                                .clamp(0.0, 255.0) as u8,
                            (a[2] as f32 * w_prev + b[2] as f32 * w_next)
                                .round()
                                .clamp(0.0, 255.0) as u8,
                        ]),
                    );
                }
            }
        }
        canvas = merged;
    }

    Ok(canvas)
}
