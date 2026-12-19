// language: Rust, file: crates/tphoto-ai/src/tstyle.rs, target: macOS aarch64
//! 100% Local T-Style Personal Color Learning Engine (Ridge Regression + Style Signature)
//! & Non-Destructive Look Matcher (analytic CIE-LAB / luminance quantiles -> reversible DevelopParams).

use image::RgbImage;
use serde::{Deserialize, Serialize};
use tphoto_engine::analysis::{analyze_image, ImageAnalysis};
use tphoto_engine::color::{rgb_to_hsl, rgb_to_lab};
use tphoto_engine::params::{ColorWheel, DevelopParams, HslChannels};

pub const FEATURE_DIM: usize = 12;
pub const TARGET_DIM: usize = 22;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersonalStyleProfile {
    pub id: String,
    pub name: String,
    pub sample_count: usize,
    pub ridge_lambda: f32,
    /// `weights[t][f]` predicts target `t` from feature `f` (`f == 0` is intercept).
    pub weights: Vec<Vec<f32>>,
    pub feature_mean: Vec<f32>,
    pub feature_std: Vec<f32>,
    pub bw_ratio: f32,
    pub preferred_lut_id: Option<String>,
    pub preferred_lut_intensity: f32,
    pub median_shadow_hue: f32,
    pub median_highlight_hue: f32,
    pub median_hsl_hue: HslChannels,
    pub median_hsl_sat: HslChannels,
    pub median_hsl_lum: HslChannels,
    pub created_at: String,
}

/// Extract a compact 12-D normalized photographic feature vector from `ImageAnalysis`.
pub fn extract_style_features(a: &ImageAnalysis) -> [f32; FEATURE_DIM] {
    [
        1.0, // bias term
        a.mean_luma.clamp(0.0, 1.0),
        a.contrast_std.clamp(0.0, 0.5),
        a.p02_luma.clamp(0.0, 1.0),
        a.p98_luma.clamp(0.0, 1.0),
        a.dynamic_range.clamp(0.0, 1.0),
        a.avg_saturation.clamp(0.0, 1.0),
        a.color_cast_rb.clamp(-1.0, 1.0),
        a.color_cast_gm.clamp(-1.0, 1.0),
        (a.sharpness_score / 100.0).clamp(0.0, 1.0),
        (a.histogram.shadow_clip_pct / 100.0).clamp(0.0, 1.0),
        (a.histogram.highlight_clip_pct / 100.0).clamp(0.0, 1.0),
    ]
}

fn extract_targets(p: &DevelopParams) -> [f32; TARGET_DIM] {
    [
        p.temperature,
        p.tint,
        p.exposure,
        p.contrast,
        p.highlights,
        p.shadows,
        p.whites,
        p.blacks,
        p.texture,
        p.clarity,
        p.dehaze,
        p.vibrance,
        p.saturation,
        p.detail.sharpen_amount,
        p.detail.skin_smooth,
        p.effects.halation,
        p.effects.fade,
        p.effects.vignette_amount,
        p.effects.grain_amount,
        p.color_grading.shadows.saturation,
        p.color_grading.highlights.saturation,
        p.tone_curve.lights,
    ]
}

fn solve_linear_system(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Vec<f64> {
    let n = b.len();
    for i in 0..n {
        let mut pivot_row = i;
        let mut max_val = a[i][i].abs();
        for (r, row) in a.iter().enumerate().skip(i + 1) {
            if row[i].abs() > max_val {
                max_val = row[i].abs();
                pivot_row = r;
            }
        }
        if max_val < 1e-12 {
            continue;
        }
        if pivot_row != i {
            a.swap(i, pivot_row);
            b.swap(i, pivot_row);
        }
        let diag = a[i][i];
        for r in (i + 1)..n {
            let factor = a[r][i] / diag;
            b[r] -= factor * b[i];
            for c in i..n {
                a[r][c] -= factor * a[i][c];
            }
        }
    }
    let mut x = vec![0.0; n];
    for i in (0..n).rev() {
        let mut sum = b[i];
        for c in (i + 1)..n {
            sum -= a[i][c] * x[c];
        }
        if a[i][i].abs() > 1e-12 {
            x[i] = sum / a[i][i];
        }
    }
    x
}

fn median_f32(vals: &mut [f32]) -> f32 {
    if vals.is_empty() {
        return 0.0;
    }
    vals.sort_by(|a, b| a.total_cmp(b));
    let mid = vals.len() / 2;
    if vals.len().is_multiple_of(2) {
        0.5 * (vals[mid - 1] + vals[mid])
    } else {
        vals[mid]
    }
}

fn median_hsl(samples: &[&HslChannels]) -> HslChannels {
    let mut red: Vec<f32> = samples.iter().map(|c| c.red).collect();
    let mut orange: Vec<f32> = samples.iter().map(|c| c.orange).collect();
    let mut yellow: Vec<f32> = samples.iter().map(|c| c.yellow).collect();
    let mut green: Vec<f32> = samples.iter().map(|c| c.green).collect();
    let mut aqua: Vec<f32> = samples.iter().map(|c| c.aqua).collect();
    let mut blue: Vec<f32> = samples.iter().map(|c| c.blue).collect();
    let mut purple: Vec<f32> = samples.iter().map(|c| c.purple).collect();
    let mut magenta: Vec<f32> = samples.iter().map(|c| c.magenta).collect();
    HslChannels {
        red: median_f32(&mut red),
        orange: median_f32(&mut orange),
        yellow: median_f32(&mut yellow),
        green: median_f32(&mut green),
        aqua: median_f32(&mut aqua),
        blue: median_f32(&mut blue),
        purple: median_f32(&mut purple),
        magenta: median_f32(&mut magenta),
    }
}

/// Train a 100% local Ridge-Regression Personal Style Profile from `(ImageAnalysis, DevelopParams)` samples.
pub fn train_personal_style(
    id: String,
    name: String,
    samples: &[(ImageAnalysis, DevelopParams)],
    created_at: String,
) -> Result<PersonalStyleProfile, String> {
    if samples.is_empty() {
        return Err("Cần ít nhất 1 ảnh đã chỉnh để huấn luyện T-Style.".to_string());
    }
    let n = samples.len();
    let raw_x: Vec<[f32; FEATURE_DIM]> = samples
        .iter()
        .map(|(a, _)| extract_style_features(a))
        .collect();
    let raw_y: Vec<[f32; TARGET_DIM]> = samples.iter().map(|(_, p)| extract_targets(p)).collect();

    // Standardize non-bias features for stable ridge conditioning
    let mut f_mean = vec![0.0f32; FEATURE_DIM];
    let mut f_std = vec![1.0f32; FEATURE_DIM];
    for f in 1..FEATURE_DIM {
        let m = raw_x.iter().map(|row| row[f]).sum::<f32>() / n as f32;
        let var = raw_x
            .iter()
            .map(|row| {
                let d = row[f] - m;
                d * d
            })
            .sum::<f32>()
            / n as f32;
        f_mean[f] = m;
        f_std[f] = var.sqrt().max(0.05);
    }

    let norm_x: Vec<[f64; FEATURE_DIM]> = raw_x
        .iter()
        .map(|row| {
            let mut out = [0.0f64; FEATURE_DIM];
            out[0] = 1.0;
            for f in 1..FEATURE_DIM {
                out[f] = ((row[f] - f_mean[f]) / f_std[f]) as f64;
            }
            out
        })
        .collect();

    // Adaptive regularization: stronger ridge when few samples so profile never overfits
    let lambda = if n < 5 {
        6.0f64
    } else if n < 15 {
        2.5f64
    } else {
        1.0f64
    };

    // Build X^T X + lambda * I (do not regularize intercept term [0][0])
    let mut xtx = vec![vec![0.0f64; FEATURE_DIM]; FEATURE_DIM];
    for row in &norm_x {
        for i in 0..FEATURE_DIM {
            for j in 0..FEATURE_DIM {
                xtx[i][j] += row[i] * row[j];
            }
        }
    }
    for (i, row) in xtx.iter_mut().enumerate().skip(1) {
        row[i] += lambda;
    }

    let mut weights = Vec::with_capacity(TARGET_DIM);
    for t in 0..TARGET_DIM {
        let mut xty = vec![0.0f64; FEATURE_DIM];
        for (row, target_vec) in norm_x.iter().zip(raw_y.iter()) {
            let y_val = target_vec[t] as f64;
            for (slot, &rx) in xty.iter_mut().zip(row.iter()) {
                *slot += rx * y_val;
            }
        }
        let sol = solve_linear_system(xtx.clone(), xty);
        weights.push(sol.into_iter().map(|v| v as f32).collect());
    }

    let bw_count = samples.iter().filter(|(_, p)| p.black_and_white).count();
    let bw_ratio = bw_count as f32 / n as f32;

    // Most common non-empty LUT ID
    let mut lut_counts: std::collections::HashMap<String, (usize, f32)> =
        std::collections::HashMap::new();
    for (_, p) in samples {
        if let Some(ref lid) = p.lut_id {
            let e = lut_counts.entry(lid.clone()).or_insert((0, 0.0));
            e.0 += 1;
            e.1 += p.lut_intensity;
        }
    }
    let (preferred_lut_id, preferred_lut_intensity) = lut_counts
        .into_iter()
        .max_by_key(|(_, (cnt, _))| *cnt)
        .filter(|(_, (cnt, _))| *cnt * 2 >= n)
        .map(|(id, (cnt, sum_i))| (Some(id), (sum_i / cnt as f32).clamp(0.0, 100.0)))
        .unwrap_or((None, 80.0));

    let mut sh_hues: Vec<f32> = samples
        .iter()
        .filter(|(_, p)| p.color_grading.shadows.saturation > 1.0)
        .map(|(_, p)| p.color_grading.shadows.hue)
        .collect();
    let mut hi_hues: Vec<f32> = samples
        .iter()
        .filter(|(_, p)| p.color_grading.highlights.saturation > 1.0)
        .map(|(_, p)| p.color_grading.highlights.hue)
        .collect();

    let hsl_hues: Vec<&HslChannels> = samples.iter().map(|(_, p)| &p.hsl.hue).collect();
    let hsl_sats: Vec<&HslChannels> = samples.iter().map(|(_, p)| &p.hsl.saturation).collect();
    let hsl_lums: Vec<&HslChannels> = samples.iter().map(|(_, p)| &p.hsl.luminance).collect();

    Ok(PersonalStyleProfile {
        id,
        name,
        sample_count: n,
        ridge_lambda: lambda as f32,
        weights,
        feature_mean: f_mean,
        feature_std: f_std,
        bw_ratio,
        preferred_lut_id,
        preferred_lut_intensity,
        median_shadow_hue: median_f32(&mut sh_hues),
        median_highlight_hue: median_f32(&mut hi_hues),
        median_hsl_hue: median_hsl(&hsl_hues),
        median_hsl_sat: median_hsl(&hsl_sats),
        median_hsl_lum: median_hsl(&hsl_lums),
        created_at,
    })
}

/// Apply a trained T-Style profile adaptively to a new target photo's `ImageAnalysis`.
pub fn apply_personal_style(
    profile: &PersonalStyleProfile,
    target: &ImageAnalysis,
    base: &DevelopParams,
    strength_pct: f32,
) -> DevelopParams {
    let raw_f = extract_style_features(target);
    let mut x = [0.0f32; FEATURE_DIM];
    x[0] = 1.0;
    for f in 1..FEATURE_DIM {
        let m = profile.feature_mean.get(f).copied().unwrap_or(0.0);
        let s = profile.feature_std.get(f).copied().unwrap_or(1.0).max(0.05);
        x[f] = ((raw_f[f] - m) / s).clamp(-3.0, 3.0);
    }

    let predict = |t: usize| -> f32 {
        profile
            .weights
            .get(t)
            .map(|w| w.iter().zip(x.iter()).map(|(wi, xi)| wi * xi).sum::<f32>())
            .unwrap_or(0.0)
    };

    let mut styled = DevelopParams {
        temperature: predict(0).clamp(-100.0, 100.0),
        tint: predict(1).clamp(-100.0, 100.0),
        exposure: predict(2).clamp(-3.0, 3.0),
        contrast: predict(3).clamp(-100.0, 100.0),
        highlights: predict(4).clamp(-100.0, 100.0),
        shadows: predict(5).clamp(-100.0, 100.0),
        whites: predict(6).clamp(-100.0, 100.0),
        blacks: predict(7).clamp(-100.0, 100.0),
        texture: predict(8).clamp(-100.0, 100.0),
        clarity: predict(9).clamp(-100.0, 100.0),
        dehaze: predict(10).clamp(-100.0, 100.0),
        vibrance: predict(11).clamp(-100.0, 100.0),
        saturation: predict(12).clamp(-100.0, 100.0),
        black_and_white: profile.bw_ratio >= 0.5,
        lut_id: profile.preferred_lut_id.clone(),
        lut_intensity: profile.preferred_lut_intensity,
        ..DevelopParams::default()
    };

    styled.detail.sharpen_amount = predict(13).clamp(0.0, 140.0);
    styled.detail.skin_smooth = predict(14).clamp(0.0, 90.0);
    styled.effects.halation = predict(15).clamp(0.0, 85.0);
    styled.effects.fade = predict(16).clamp(0.0, 65.0);
    styled.effects.vignette_amount = predict(17).clamp(-80.0, 50.0);
    styled.effects.grain_amount = predict(18).clamp(0.0, 65.0);

    let sh_sat = predict(19).clamp(0.0, 70.0);
    if sh_sat > 1.0 {
        styled.color_grading.shadows = ColorWheel::new(profile.median_shadow_hue, sh_sat, 0.0);
    }
    let hi_sat = predict(20).clamp(0.0, 70.0);
    if hi_sat > 1.0 {
        styled.color_grading.highlights =
            ColorWheel::new(profile.median_highlight_hue, hi_sat, 0.0);
    }
    styled.tone_curve.lights = predict(21).clamp(-60.0, 60.0);
    styled.hsl.hue = profile.median_hsl_hue;
    styled.hsl.saturation = profile.median_hsl_sat;
    styled.hsl.luminance = profile.median_hsl_lum;

    base.apply_look_preserving_crop(&styled, strength_pct.clamp(0.0, 200.0))
}

/// Non-Destructive Look Matcher: analytically solves reversible Lightroom `DevelopParams`
/// matching the reference photo's luminance quantiles, contrast, saturation, black-point lift (matte fade),
/// white balance, and shadow/highlight split-toning hues — without modifying source pixels!
pub fn match_look_nondestructive(
    source_img: &RgbImage,
    reference_img: &RgbImage,
    strength_pct: f32,
) -> DevelopParams {
    let src_a = analyze_image(source_img);
    let ref_a = analyze_image(reference_img);

    // Shadow & Highlight mean chromaticity in reference vs source
    let region_tint = |img: &RgbImage| -> (f32, f32, f32, f32, f32, f32) {
        let (mut s_a, mut s_b, mut s_cnt) = (0.0f64, 0.0f64, 0usize);
        let (mut h_a, mut h_b, mut h_cnt) = (0.0f64, 0.0f64, 0usize);
        let (mut m_a, mut m_b, mut m_cnt) = (0.0f64, 0.0f64, 0usize);
        let step = ((img.width() * img.height()) / 12_000).max(1) as usize;
        for (idx, px) in img.pixels().enumerate() {
            if idx % step != 0 {
                continue;
            }
            let r = px.0[0] as f32 / 255.0;
            let g = px.0[1] as f32 / 255.0;
            let b = px.0[2] as f32 / 255.0;
            let (l, a, bb) = rgb_to_lab(r, g, b);
            if l < 32.0 {
                s_a += a as f64;
                s_b += bb as f64;
                s_cnt += 1;
            } else if l > 68.0 {
                h_a += a as f64;
                h_b += bb as f64;
                h_cnt += 1;
            } else {
                m_a += a as f64;
                m_b += bb as f64;
                m_cnt += 1;
            }
        }
        (
            (s_a / s_cnt.max(1) as f64) as f32,
            (s_b / s_cnt.max(1) as f64) as f32,
            (h_a / h_cnt.max(1) as f64) as f32,
            (h_b / h_cnt.max(1) as f64) as f32,
            (m_a / m_cnt.max(1) as f64) as f32,
            (m_b / m_cnt.max(1) as f64) as f32,
        )
    };

    let (ss_a, ss_b, sh_a, sh_b, sm_a, sm_b) = region_tint(source_img);
    let (rs_a, rs_b, rh_a, rh_b, rm_a, rm_b) = region_tint(reference_img);

    let exposure = ((ref_a.mean_luma - src_a.mean_luma) * 2.2).clamp(-1.8, 1.8);
    let contrast = ((ref_a.contrast_std - src_a.contrast_std) * 180.0).clamp(-55.0, 65.0);
    let shadows = ((ref_a.p02_luma - src_a.p02_luma) * 140.0).clamp(-60.0, 75.0);
    let highlights = ((ref_a.p98_luma - src_a.p98_luma) * 120.0).clamp(-75.0, 60.0);

    // Midtone LAB a*/b* shift -> Temp / Tint
    let db = rm_b - sm_b;
    let da = rm_a - sm_a;
    let temperature = (db * 2.1).clamp(-75.0, 75.0);
    let tint = (da * 1.8).clamp(-65.0, 65.0);

    let sat_delta = ref_a.avg_saturation - src_a.avg_saturation;
    let black_and_white = ref_a.avg_saturation < 0.045;
    let saturation = if black_and_white {
        0.0
    } else {
        (sat_delta * 135.0).clamp(-65.0, 65.0)
    };
    let vibrance = if black_and_white {
        0.0
    } else {
        (sat_delta * 80.0).clamp(-45.0, 55.0)
    };

    let fade = if ref_a.p02_luma > 0.055 {
        ((ref_a.p02_luma - 0.04) * 240.0).clamp(0.0, 42.0)
    } else {
        0.0
    };

    let mut out = DevelopParams {
        linear_color_science: true,
        temperature,
        tint,
        exposure,
        contrast,
        highlights,
        shadows,
        vibrance,
        saturation,
        black_and_white,
        ..DevelopParams::default()
    };
    out.effects.fade = fade;

    // Residual split-tone after midtone WB alignment -> 3-way color grading wheels
    let lab_delta_to_wheel = |da_v: f32, db_v: f32| -> ColorWheel {
        let mag = (da_v * da_v + db_v * db_v).sqrt();
        if mag < 2.2 {
            return ColorWheel::default();
        }
        // Convert small (a*, b*) vector to approximate RGB hue via neutral gray L=50
        let r = (0.5 + da_v * 0.015 + db_v * 0.008).clamp(0.0, 1.0);
        let g = (0.5 - da_v * 0.012 + db_v * 0.004).clamp(0.0, 1.0);
        let b = (0.5 - db_v * 0.018).clamp(0.0, 1.0);
        let (h, _, _) = rgb_to_hsl(r, g, b);
        ColorWheel::new(h, (mag * 2.2).clamp(0.0, 48.0), 0.0)
    };

    if !black_and_white {
        out.color_grading.shadows = lab_delta_to_wheel((rs_a - ss_a) - da, (rs_b - ss_b) - db);
        out.color_grading.highlights = lab_delta_to_wheel((rh_a - sh_a) - da, (rh_b - sh_b) - db);
    }

    out.scaled(strength_pct.clamp(0.0, 200.0))
}
