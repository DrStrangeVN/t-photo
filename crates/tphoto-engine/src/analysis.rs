// language: Rust, file: crates/tphoto-engine/src/analysis.rs, target: macOS aarch64
use crate::color::{lab_to_rgb, luminance, rgb_to_lab};
use crate::error::{EngineError, Result};
use crate::params::DevelopParams;
use image::RgbImage;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistogramData {
    pub r: Vec<u32>,
    pub g: Vec<u32>,
    pub b: Vec<u32>,
    pub luma: Vec<u32>,
    pub shadow_clip_pct: f32,
    pub highlight_clip_pct: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageAnalysis {
    pub width: u32,
    pub height: u32,
    pub mean_luma: f32,
    pub contrast_std: f32,
    pub p02_luma: f32,
    pub p98_luma: f32,
    pub dynamic_range: f32,
    pub avg_saturation: f32,
    pub color_cast_rb: f32, // >0 warm/reddish, <0 cool/bluish
    pub color_cast_gm: f32, // >0 green, <0 magenta
    pub sharpness_score: f32,
    pub scene_tags: Vec<String>,
    pub diagnosis: Vec<String>,
    pub histogram: HistogramData,
}

pub fn analyze_image(img: &RgbImage) -> ImageAnalysis {
    let w = img.width();
    let h = img.height();
    let total = (w as usize * h as usize).max(1);
    let mut hr = vec![0u32; 256];
    let mut hg = vec![0u32; 256];
    let mut hb = vec![0u32; 256];
    let mut hl = vec![0u32; 256];

    let mut sum_l = 0.0f64;
    let mut sum_l2 = 0.0f64;
    let mut sum_r = 0.0f64;
    let mut sum_g = 0.0f64;
    let mut sum_b = 0.0f64;
    let mut sum_sat = 0.0f64;
    let mut shadow_clipped = 0usize;
    let mut highlight_clipped = 0usize;
    let mut skin_pixels = 0usize;
    let mut upper_blue_pixels = 0usize;

    let raw = img.as_raw();
    for y in 0..h as usize {
        for x in 0..w as usize {
            let idx = (y * w as usize + x) * 3;
            let r_u8 = raw[idx];
            let g_u8 = raw[idx + 1];
            let b_u8 = raw[idx + 2];

            hr[r_u8 as usize] += 1;
            hg[g_u8 as usize] += 1;
            hb[b_u8 as usize] += 1;

            let r = r_u8 as f32 / 255.0;
            let g = g_u8 as f32 / 255.0;
            let b = b_u8 as f32 / 255.0;
            let l = luminance(r, g, b);
            let l_u8 = (l * 255.0).round().clamp(0.0, 255.0) as usize;
            hl[l_u8] += 1;

            if l_u8 <= 3 {
                shadow_clipped += 1;
            }
            if l_u8 >= 252 {
                highlight_clipped += 1;
            }

            let max_c = r.max(g).max(b);
            let min_c = r.min(g).min(b);
            let sat = if max_c > 1e-4 {
                (max_c - min_c) / max_c
            } else {
                0.0
            };

            sum_l += l as f64;
            sum_l2 += (l * l) as f64;
            sum_r += r as f64;
            sum_g += g as f64;
            sum_b += b as f64;
            sum_sat += sat as f64;

            if r > 0.35 && g > 0.22 && b > 0.14 && r > g && g > b && (r - b) > 0.10 {
                skin_pixels += 1;
            }
            if y < (h as usize) / 2 && b > r + 0.04 && l > 0.32 {
                upper_blue_pixels += 1;
            }
        }
    }

    let mean_luma = (sum_l / total as f64) as f32;
    let var = (sum_l2 / total as f64 - (mean_luma as f64).powi(2)).max(0.0);
    let contrast_std = var.sqrt() as f32;
    let avg_r = (sum_r / total as f64) as f32;
    let avg_g = (sum_g / total as f64) as f32;
    let avg_b = (sum_b / total as f64) as f32;
    let avg_saturation = (sum_sat / total as f64) as f32;

    // Percentiles p02 and p98 for dynamic range & auto tone
    let p02_target = (total as f64 * 0.02) as u64;
    let p98_target = (total as f64 * 0.98) as u64;
    let mut acc = 0u64;
    let mut p02_luma = 0.0f32;
    let mut p98_luma = 1.0f32;
    let mut found_p02 = false;
    for (bin, &cnt) in hl.iter().enumerate() {
        acc += cnt as u64;
        if !found_p02 && acc >= p02_target {
            p02_luma = bin as f32 / 255.0;
            found_p02 = true;
        }
        if acc >= p98_target {
            p98_luma = bin as f32 / 255.0;
            break;
        }
    }

    // Fast Laplacian sharpness metric on strided grid
    let step = ((w.max(h) / 256).max(1)) as usize;
    let mut lap_sum = 0.0f64;
    let mut lap_count = 0usize;
    if w > 2 && h > 2 {
        let mut y = 1usize;
        while y + 1 < h as usize {
            let mut x = 1usize;
            while x + 1 < w as usize {
                let l_at = |px: usize, py: usize| -> f32 {
                    let i = (py * w as usize + px) * 3;
                    luminance(
                        raw[i] as f32 / 255.0,
                        raw[i + 1] as f32 / 255.0,
                        raw[i + 2] as f32 / 255.0,
                    )
                };
                let lap = (4.0 * l_at(x, y)
                    - l_at(x - 1, y)
                    - l_at(x + 1, y)
                    - l_at(x, y - 1)
                    - l_at(x, y + 1))
                .abs();
                lap_sum += lap as f64;
                lap_count += 1;
                x += step;
            }
            y += step;
        }
    }
    let sharpness_score = if lap_count > 0 {
        ((lap_sum / lap_count as f64) * 1800.0).clamp(0.0, 100.0) as f32
    } else {
        50.0
    };

    let color_cast_rb = avg_r - avg_b;
    let color_cast_gm = avg_g - 0.5 * (avg_r + avg_b);
    let dynamic_range = (p98_luma - p02_luma).clamp(0.0, 1.0);
    let shadow_clip_pct = (shadow_clipped as f32 / total as f32) * 100.0;
    let highlight_clip_pct = (highlight_clipped as f32 / total as f32) * 100.0;

    let mut scene_tags = Vec::new();
    if mean_luma < 0.28 {
        scene_tags.push("low-light / night".to_string());
    } else if mean_luma > 0.68 {
        scene_tags.push("high-key / bright".to_string());
    } else {
        scene_tags.push("balanced-light".to_string());
    }
    if (skin_pixels as f32 / total as f32) > 0.14 {
        scene_tags.push("portrait / warm-tones".to_string());
    }
    if (upper_blue_pixels as f32 / (total as f32 * 0.5).max(1.0)) > 0.18 {
        scene_tags.push("landscape / sky".to_string());
    }
    if contrast_std < 0.16 {
        scene_tags.push("flat / hazy".to_string());
    }

    let mut diagnosis = Vec::new();
    if mean_luma < 0.36 {
        diagnosis.push("Ảnh hơi thiếu sáng — nên nâng Exposure và Shadows.".to_string());
    } else if mean_luma > 0.66 {
        diagnosis.push("Ảnh hơi dư sáng — nên kéo Highlights xuống để giữ chi tiết.".to_string());
    }
    if dynamic_range < 0.65 || p02_luma > 0.08 {
        diagnosis.push(
            "Ảnh thiếu độ sâu vùng tối (flat/mờ sương) — tăng Blacks & Dehaze sẽ trong nét ngay."
                .to_string(),
        );
    }
    if highlight_clip_pct > 2.5 {
        diagnosis.push(format!(
            "Vùng sáng bị cháy {:.1}% — nên giảm Highlights / Whites.",
            highlight_clip_pct
        ));
    }
    if sharpness_score < 28.0 {
        diagnosis
            .push("Độ sắc nét chi tiết thấp — bật Ultra Crisp / Sharpening + Texture.".to_string());
    }
    if color_cast_rb > 0.09 {
        diagnosis.push(
            "Ám vàng/ấm nhẹ — cân bằng trắng (Temperature) về hướng mát sẽ tự nhiên hơn."
                .to_string(),
        );
    } else if color_cast_rb < -0.09 {
        diagnosis.push("Ám xanh/lạnh — tăng nhẹ Temperature giúp ảnh có sức sống.".to_string());
    }
    if diagnosis.is_empty() {
        diagnosis.push(
            "Phơi sáng và cân bằng màu gốc khá tốt — sẵn sàng áp Preset hoặc tăng nét studio."
                .to_string(),
        );
    }

    ImageAnalysis {
        width: w,
        height: h,
        mean_luma,
        contrast_std,
        p02_luma,
        p98_luma,
        dynamic_range,
        avg_saturation,
        color_cast_rb,
        color_cast_gm,
        sharpness_score,
        scene_tags,
        diagnosis,
        histogram: HistogramData {
            r: hr,
            g: hg,
            b: hb,
            luma: hl,
            shadow_clip_pct,
            highlight_clip_pct,
        },
    }
}

/// Intelligent AI Auto Enhance solver (computes balanced Lightroom Develop settings from histogram + scene stats).
pub fn compute_auto_enhance(analysis: &ImageAnalysis) -> DevelopParams {
    let mut p = DevelopParams::default();

    // 1. Target healthy midtone luminance ~0.48
    let luma_err = 0.48 - analysis.mean_luma;
    p.exposure = (luma_err * 1.45).clamp(-1.1, 1.35);

    // 2. Dynamic range expansion & highlight recovery
    if analysis.histogram.highlight_clip_pct > 1.2 || analysis.p98_luma > 0.92 {
        p.highlights = -28.0;
        p.whites = -8.0;
    } else if analysis.p98_luma < 0.80 {
        p.whites = ((0.88 - analysis.p98_luma) * 95.0).clamp(5.0, 32.0);
        p.highlights = -10.0;
    }

    if analysis.histogram.shadow_clip_pct > 2.5 || analysis.mean_luma < 0.35 {
        p.shadows = 28.0;
    } else {
        p.shadows = 14.0;
    }

    if analysis.p02_luma > 0.06 {
        p.blacks = (-(analysis.p02_luma - 0.03) * 180.0).clamp(-34.0, -6.0);
    } else {
        p.blacks = -6.0;
    }

    // 3. Contrast & Atmospheric Dehaze
    if analysis.contrast_std < 0.19 {
        p.contrast = ((0.22 - analysis.contrast_std) * 180.0).clamp(10.0, 28.0);
        p.dehaze = 14.0;
        p.clarity = 12.0;
    } else {
        p.contrast = 10.0;
        p.clarity = 8.0;
    }

    // 4. Gentle Auto White Balance correction (partial correction keeps natural mood)
    p.temperature = (-analysis.color_cast_rb * 75.0).clamp(-18.0, 18.0);
    p.tint = (analysis.color_cast_gm * 65.0).clamp(-12.0, 12.0);

    // 5. Skin-safe Vibrance & Crisp Detail
    p.vibrance = ((0.36 - analysis.avg_saturation) * 70.0).clamp(8.0, 26.0);
    p.texture = if analysis.sharpness_score < 32.0 {
        18.0
    } else {
        10.0
    };
    p.detail.sharpen_amount = if analysis.sharpness_score < 32.0 {
        42.0
    } else {
        26.0
    };
    p.detail.sharpen_radius = 1.0;
    p.detail.sharpen_masking = 20.0;

    if analysis.mean_luma < 0.25 {
        p.detail.noise_luminance = 18.0;
        p.detail.noise_color = 22.0;
    }

    p
}

/// Compute mean & standard deviation in CIE L*a*b* space for Reinhard Color Match.
fn lab_stats(img: &RgbImage) -> ([f64; 3], [f64; 3]) {
    let raw = img.as_raw();
    let count = (img.width() as usize * img.height() as usize).max(1);
    let step = (count / 65_536).max(1);
    let mut sum = [0.0f64; 3];
    let mut sum2 = [0.0f64; 3];
    let mut n = 0usize;

    let mut i = 0usize;
    while i < count {
        let base = i * 3;
        let (l, a, b) = rgb_to_lab(
            raw[base] as f32 / 255.0,
            raw[base + 1] as f32 / 255.0,
            raw[base + 2] as f32 / 255.0,
        );
        let vals = [l as f64, a as f64, b as f64];
        for c in 0..3 {
            sum[c] += vals[c];
            sum2[c] += vals[c] * vals[c];
        }
        n += 1;
        i += step;
    }

    let mut mean = [0.0f64; 3];
    let mut std = [1.0f64; 3];
    let nf = (n.max(1)) as f64;
    for c in 0..3 {
        mean[c] = sum[c] / nf;
        std[c] = (sum2[c] / nf - mean[c] * mean[c]).max(1e-4).sqrt();
    }
    (mean, std)
}

/// Reinhard CIE-LAB Color Match / Style Transfer — matches target photo's palette to any reference photo!
pub fn color_match_lab(target: &RgbImage, reference: &RgbImage, strength: f32) -> Result<RgbImage> {
    let w = target.width();
    let h = target.height();
    if w == 0 || h == 0 {
        return Err(EngineError::InvalidDimensions {
            width: w,
            height: h,
        });
    }
    let s = strength.clamp(0.0, 1.0);
    if s <= 1e-4 {
        return Ok(target.clone());
    }

    let (t_mean, t_std) = lab_stats(target);
    let (r_mean, r_std) = lab_stats(reference);
    let scale = [
        (r_std[0] / t_std[0]).clamp(0.55, 1.65) as f32,
        (r_std[1] / t_std[1]).clamp(0.50, 1.80) as f32,
        (r_std[2] / t_std[2]).clamp(0.50, 1.80) as f32,
    ];

    let src = target.as_raw();
    let mut out = vec![0u8; src.len()];
    out.par_chunks_mut(3).enumerate().for_each(|(i, dst)| {
        let base = i * 3;
        let or = src[base] as f32 / 255.0;
        let og = src[base + 1] as f32 / 255.0;
        let ob = src[base + 2] as f32 / 255.0;
        let (l, a, b) = rgb_to_lab(or, og, ob);
        let nl = ((l - t_mean[0] as f32) * scale[0] + r_mean[0] as f32).clamp(0.0, 100.0);
        let na = (a - t_mean[1] as f32) * scale[1] + r_mean[1] as f32;
        let nb = (b - t_mean[2] as f32) * scale[2] + r_mean[2] as f32;
        let (mr, mg, mb) = lab_to_rgb(nl, na, nb);
        dst[0] = ((or + (mr - or) * s).clamp(0.0, 1.0) * 255.0).round() as u8;
        dst[1] = ((og + (mg - og) * s).clamp(0.0, 1.0) * 255.0).round() as u8;
        dst[2] = ((ob + (mb - ob) * s).clamp(0.0, 1.0) * 255.0).round() as u8;
    });

    RgbImage::from_raw(w, h, out).ok_or(EngineError::InvalidDimensions {
        width: w,
        height: h,
    })
}
