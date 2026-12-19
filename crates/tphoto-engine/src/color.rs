// language: Rust, file: crates/tphoto-engine/src/color.rs, target: macOS aarch64
use crate::params::{
    CameraCalibration, ColorGrading, ColorWheel, CurvePoint, HslAdjustments, PointColorSwatch,
    ToneCurve,
};

#[inline]
pub fn srgb_to_linear(c: f32) -> f32 {
    let x = c.clamp(0.0, 1.0);
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

#[inline]
pub fn linear_to_srgb(c: f32) -> f32 {
    let x = c.clamp(0.0, 1.0);
    if x <= 0.0031308 {
        x * 12.92
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    }
}

/// CAT16 / Bradford chromatic adaptation white balance in scene-referred Linear sRGB.
/// Avoids magenta/cyan clipping of naive gamma RGB gain shifts.
#[inline]
pub fn apply_cat16_white_balance(
    lr: f32,
    lg: f32,
    lb: f32,
    temp_pct: f32,
    tint_pct: f32,
) -> (f32, f32, f32) {
    if temp_pct.abs() <= 1e-4 && tint_pct.abs() <= 1e-4 {
        return (lr, lg, lb);
    }
    let t = temp_pct / 100.0;
    let g = tint_pct / 100.0;
    // Linear sRGB -> Bradford LMS cone response
    let l = 0.313_990_2 * lr + 0.639_512_9 * lg + 0.046_497_5 * lb;
    let m = 0.155_372_4 * lr + 0.757_894_5 * lg + 0.086_701_4 * lb;
    let s = 0.017_752_4 * lr + 0.109_442_1 * lg + 0.872_569_2 * lb;

    // Von Kries cone gains calibrated to photographic Kelvin/Tint stops
    let l_gain = 2.0f32.powf(t * 0.42 + g * 0.16);
    let m_gain = 2.0f32.powf(-g * 0.24);
    let s_gain = 2.0f32.powf(-t * 0.68 + g * 0.14);

    let l2 = l * l_gain;
    let m2 = m * m_gain;
    let s2 = s * s_gain;

    // Bradford LMS -> Linear sRGB
    let out_r = (5.472_212 * l2 - 4.641_96 * m2 + 0.169_637_1 * s2).max(0.0);
    let out_g = (-1.125_241_9 * l2 + 2.293_171 * m2 - 0.167_895_2 * s2).max(0.0);
    let out_b = (0.029_801_6 * l2 - 0.193_180_7 * m2 + 1.163_647_9 * s2).max(0.0);
    (out_r, out_g, out_b)
}

/// Filmic AgX-inspired highlight compression shoulder in scene-referred Linear RGB.
/// Smoothly rolls bright speculars above 0.78 while naturally desaturating clipped highlights toward white.
#[inline]
pub fn agx_highlight_shoulder(lr: f32, lg: f32, lb: f32) -> (f32, f32, f32) {
    let peak = lr.max(lg).max(lb);
    if peak <= 0.78 {
        return (lr.max(0.0), lg.max(0.0), lb.max(0.0));
    }
    let over = peak - 0.78;
    let compressed_peak = 0.78 + over / (1.0 + over * 4.545_454_5);
    let scale = compressed_peak / peak.max(1e-6);
    let r1 = (lr * scale).max(0.0);
    let g1 = (lg * scale).max(0.0);
    let b1 = (lb * scale).max(0.0);
    // Gentle highlight path-to-white desaturation matching optical film stock
    let desat = (over / (over + 1.35)).clamp(0.0, 0.55);
    let luma = 0.2126 * r1 + 0.7152 * g1 + 0.0722 * b1;
    (
        r1 + (luma - r1) * desat,
        g1 + (luma - g1) * desat,
        b1 + (luma - b1) * desat,
    )
}

/// Targeted 3D HSL Point Color swatches (Lightroom Point Color / Capture One Color Editor).
/// Matches GLSL `applyPointColors` bit-for-bit.
pub fn apply_point_colors(
    r_in: f32,
    g_in: f32,
    b_in: f32,
    swatches: &[PointColorSwatch],
) -> (f32, f32, f32) {
    if swatches.is_empty() {
        return (r_in, g_in, b_in);
    }
    let (mut r, mut g, mut b) = (r_in, g_in, b_in);
    for sw in swatches {
        if !sw.enabled
            || (sw.hue_shift.abs() < 1e-4 && sw.sat_shift.abs() < 1e-4 && sw.lum_shift.abs() < 1e-4)
        {
            continue;
        }
        let (h, s, l) = rgb_to_hsl(r, g, b);
        let master = (sw.range / 50.0).clamp(0.15, 2.5);
        let h_rad = (12.0 + (sw.hue_range / 100.0) * 58.0) * master;
        let s_rad = (0.10 + (sw.sat_range / 100.0) * 0.55) * master;
        let l_rad = (0.12 + (sw.lum_range / 100.0) * 0.60) * master;

        let dh = circular_hue_dist(h, sw.src_hue) / h_rad.max(4.0);
        let ds = (s - sw.src_sat).abs() / s_rad.max(0.05);
        let dl = (l - sw.src_lum).abs() / l_rad.max(0.05);

        let d3 = (dh * dh + ds * ds * 0.75 + dl * dl * 0.55).sqrt();
        if d3 >= 1.0 {
            continue;
        }
        let w_raw = (1.0 - d3).clamp(0.0, 1.0);
        let w = w_raw * w_raw * (3.0 - 2.0 * w_raw);
        let chroma_guard = (s / 0.06).clamp(0.0, 1.0);
        let eff = w * chroma_guard;

        let nh = (h + (sw.hue_shift / 100.0) * 60.0 * eff).rem_euclid(360.0);
        let ns = if sw.sat_shift >= 0.0 {
            s + (1.0 - s) * s.sqrt() * (sw.sat_shift / 100.0) * 0.9 * eff
        } else {
            s * (1.0 + (sw.sat_shift / 100.0) * eff)
        }
        .clamp(0.0, 1.0);
        let nl = (l + (sw.lum_shift / 100.0) * 0.34 * eff * (1.0 - (2.0 * l - 1.0).abs().powi(2)))
            .clamp(0.0, 1.0);
        (r, g, b) = hsl_to_rgb(nh, ns, nl);
    }
    (r, g, b)
}

#[inline]
pub fn luminance(r: f32, g: f32, b: f32) -> f32 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

#[inline]
pub fn rgb_to_hsl(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = 0.5 * (max + min);
    let d = max - min;
    if d < 1e-6 {
        return (0.0, 0.0, l);
    }
    let s = if l > 0.5 {
        d / (2.0 - max - min).max(1e-6)
    } else {
        d / (max + min).max(1e-6)
    };
    let mut h = if (max - r).abs() < 1e-6 {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if (max - g).abs() < 1e-6 {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    h *= 60.0;
    (h.rem_euclid(360.0), s.clamp(0.0, 1.0), l.clamp(0.0, 1.0))
}

#[inline]
pub fn hsl_to_rgb(h: f32, s: f32, l: f32) -> (f32, f32, f32) {
    if s <= 1e-6 {
        return (l, l, l);
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let hk = h.rem_euclid(360.0) / 360.0;
    let hue2rgb = |mut t: f32| -> f32 {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    (
        hue2rgb(hk + 1.0 / 3.0).clamp(0.0, 1.0),
        hue2rgb(hk).clamp(0.0, 1.0),
        hue2rgb(hk - 1.0 / 3.0).clamp(0.0, 1.0),
    )
}

/// Convert sRGB (0..1) to CIE L*a*b* (D65) for Reinhard LAB Color Transfer & perceptual metrics.
pub fn rgb_to_lab(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let lr = srgb_to_linear(r);
    let lg = srgb_to_linear(g);
    let lb = srgb_to_linear(b);

    let x = (lr * 0.412_456_4 + lg * 0.357_576_1 + lb * 0.180_437_5) / 0.95047;
    let y = lr * 0.212_672_9 + lg * 0.715_152_2 + lb * 0.072_175;
    let z = (lr * 0.019_333_9 + lg * 0.119_192 + lb * 0.950_304_1) / 1.08883;

    let f = |t: f32| -> f32 {
        if t > 0.008856 {
            t.cbrt()
        } else {
            7.787 * t + 16.0 / 116.0
        }
    };
    let fx = f(x);
    let fy = f(y);
    let fz = f(z);
    let l_star = (116.0 * fy - 16.0).clamp(0.0, 100.0);
    let a_star = 500.0 * (fx - fy);
    let b_star = 200.0 * (fy - fz);
    (l_star, a_star, b_star)
}

/// Convert CIE L*a*b* (D65) back to sRGB (0..1).
pub fn lab_to_rgb(l_star: f32, a_star: f32, b_star: f32) -> (f32, f32, f32) {
    let fy = (l_star + 16.0) / 116.0;
    let fx = a_star / 500.0 + fy;
    let fz = fy - b_star / 200.0;

    let inv = |t: f32| -> f32 {
        let t3 = t * t * t;
        if t3 > 0.008856 {
            t3
        } else {
            (t - 16.0 / 116.0) / 7.787
        }
    };
    let x = inv(fx) * 0.95047;
    let y = inv(fy);
    let z = inv(fz) * 1.08883;

    let lr = x * 3.240_454_2 - y * 1.537_138_5 - z * 0.498_531_4;
    let lg = -x * 0.969_266 + y * 1.876_010_8 + z * 0.041_556;
    let lb = x * 0.055_643_4 - y * 0.204_025_9 + z * 1.057_225_2;

    (linear_to_srgb(lr), linear_to_srgb(lg), linear_to_srgb(lb))
}

/// Build a 256-entry monotone cubic Hermite spline LUT from Lightroom curve points (0..=255).
pub fn build_curve_lut(points: &[CurvePoint]) -> [f32; 256] {
    let mut lut = [0.0f32; 256];
    if points.len() < 2 {
        for (i, slot) in lut.iter_mut().enumerate() {
            *slot = i as f32 / 255.0;
        }
        return lut;
    }

    let mut pts: Vec<(f32, f32)> = points
        .iter()
        .map(|p| ((p.x / 255.0).clamp(0.0, 1.0), (p.y / 255.0).clamp(0.0, 1.0)))
        .collect();
    pts.sort_by(|a, b| a.0.total_cmp(&b.0));
    pts.dedup_by(|a, b| (a.0 - b.0).abs() < 1e-4);

    if pts.len() < 2 {
        for (i, slot) in lut.iter_mut().enumerate() {
            *slot = i as f32 / 255.0;
        }
        return lut;
    }

    let n = pts.len();
    let mut d = vec![0.0f32; n - 1];
    let mut dx = vec![0.0f32; n - 1];
    for i in 0..(n - 1) {
        dx[i] = (pts[i + 1].0 - pts[i].0).max(1e-5);
        d[i] = (pts[i + 1].1 - pts[i].1) / dx[i];
    }

    // Fritsch-Carlson monotone tangents (no ringing/overshoot, identical to Lightroom curves!)
    let mut m = vec![0.0f32; n];
    m[0] = d[0];
    m[n - 1] = d[n - 2];
    for i in 1..(n - 1) {
        if d[i - 1] * d[i] <= 0.0 {
            m[i] = 0.0;
        } else {
            let w1 = 2.0 * dx[i] + dx[i - 1];
            let w2 = dx[i] + 2.0 * dx[i - 1];
            m[i] = (w1 + w2) / (w1 / d[i - 1] + w2 / d[i]);
        }
    }

    for (i, slot) in lut.iter_mut().enumerate() {
        let x = i as f32 / 255.0;
        if x <= pts[0].0 {
            *slot = pts[0].1;
            continue;
        }
        if x >= pts[n - 1].0 {
            *slot = pts[n - 1].1;
            continue;
        }
        let mut seg = 0usize;
        for k in 0..(n - 1) {
            if x >= pts[k].0 && x <= pts[k + 1].0 {
                seg = k;
                break;
            }
        }
        let h = dx[seg];
        let t = ((x - pts[seg].0) / h).clamp(0.0, 1.0);
        let t2 = t * t;
        let t3 = t2 * t;
        let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
        let h10 = t3 - 2.0 * t2 + t;
        let h01 = -2.0 * t3 + 3.0 * t2;
        let h11 = t3 - t2;
        let y = h00 * pts[seg].1 + h10 * h * m[seg] + h01 * pts[seg + 1].1 + h11 * h * m[seg + 1];
        *slot = y.clamp(0.0, 1.0);
    }

    lut
}

/// Precomputed 4-channel Tone Curve LUT (parametric + RGB + R/G/B point curves).
pub struct CompiledToneCurve {
    pub rgb: [f32; 256],
    pub red: [f32; 256],
    pub green: [f32; 256],
    pub blue: [f32; 256],
}

impl CompiledToneCurve {
    pub fn compile(curve: &ToneCurve) -> Self {
        let mut rgb = build_curve_lut(&curve.rgb);
        // Apply parametric region adjustments smoothly onto master RGB curve
        let sh = curve.shadows / 100.0;
        let dk = curve.darks / 100.0;
        let lt = curve.lights / 100.0;
        let hi = curve.highlights / 100.0;
        if sh.abs() > 1e-4 || dk.abs() > 1e-4 || lt.abs() > 1e-4 || hi.abs() > 1e-4 {
            for (i, val) in rgb.iter_mut().enumerate() {
                let x = i as f32 / 255.0;
                let w_sh = (-(x - 0.12).powi(2) / 0.025).exp();
                let w_dk = (-(x - 0.35).powi(2) / 0.035).exp();
                let w_lt = (-(x - 0.65).powi(2) / 0.035).exp();
                let w_hi = (-(x - 0.88).powi(2) / 0.025).exp();
                let delta = (sh * w_sh + dk * w_dk + lt * w_lt + hi * w_hi) * 0.22;
                *val = (*val + delta).clamp(0.0, 1.0);
            }
        }
        Self {
            rgb,
            red: build_curve_lut(&curve.red),
            green: build_curve_lut(&curve.green),
            blue: build_curve_lut(&curve.blue),
        }
    }

    #[inline]
    fn sample(lut: &[f32; 256], v: f32) -> f32 {
        let pos = v.clamp(0.0, 1.0) * 255.0;
        let idx = (pos as usize).min(254);
        let frac = pos - idx as f32;
        lut[idx] + (lut[idx + 1] - lut[idx]) * frac
    }

    #[inline]
    pub fn apply(&self, r: f32, g: f32, b: f32) -> (f32, f32, f32) {
        let r1 = Self::sample(&self.rgb, r);
        let g1 = Self::sample(&self.rgb, g);
        let b1 = Self::sample(&self.rgb, b);
        (
            Self::sample(&self.red, r1),
            Self::sample(&self.green, g1),
            Self::sample(&self.blue, b1),
        )
    }
}

/// Smooth circular hue weight across Lightroom's 8 canonical hue centers.
const HSL_CENTERS: [f32; 8] = [0.0, 30.0, 60.0, 120.0, 180.0, 235.0, 280.0, 325.0];
const HSL_WIDTHS: [f32; 8] = [32.0, 30.0, 42.0, 58.0, 52.0, 50.0, 45.0, 40.0];

#[inline]
fn circular_hue_dist(a: f32, b: f32) -> f32 {
    let d = (a - b).abs().rem_euclid(360.0);
    if d > 180.0 {
        360.0 - d
    } else {
        d
    }
}

pub fn apply_hsl(r: f32, g: f32, b: f32, hsl: &HslAdjustments) -> (f32, f32, f32) {
    if hsl.is_neutral() {
        return (r, g, b);
    }
    let (h, s, l) = rgb_to_hsl(r, g, b);
    if s < 0.01 {
        return (r, g, b);
    }

    let hue_adj = hsl.hue.as_array();
    let sat_adj = hsl.saturation.as_array();
    let lum_adj = hsl.luminance.as_array();

    let mut dh = 0.0f32;
    let mut ds = 0.0f32;
    let mut dl = 0.0f32;
    let mut w_sum = 0.0f32;

    for i in 0..8 {
        let dist = circular_hue_dist(h, HSL_CENTERS[i]);
        let w = (1.0 - dist / HSL_WIDTHS[i]).max(0.0);
        let w_smooth = w * w * (3.0 - 2.0 * w);
        if w_smooth > 0.0 {
            dh += hue_adj[i] * w_smooth;
            ds += sat_adj[i] * w_smooth;
            dl += lum_adj[i] * w_smooth;
            w_sum += w_smooth;
        }
    }

    if w_sum > 1.0 {
        dh /= w_sum;
        ds /= w_sum;
        dl /= w_sum;
    }

    // Smooth saturation roll-off near neutrals to avoid color fringing
    let chroma_mask = (s / 0.12).clamp(0.0, 1.0);
    let new_h = (h + (dh / 100.0) * 32.0 * chroma_mask).rem_euclid(360.0);
    let new_s = if ds >= 0.0 {
        s + (1.0 - s) * s.sqrt() * (ds / 100.0) * 0.85
    } else {
        s * (1.0 + ds / 100.0)
    }
    .clamp(0.0, 1.0);
    let new_l = (l + (dl / 100.0) * 0.28 * chroma_mask * (1.0 - (2.0 * l - 1.0).abs().powi(2)))
        .clamp(0.0, 1.0);

    hsl_to_rgb(new_h, new_s, new_l)
}

#[inline]
fn wheel_tint_rgb(wheel: &ColorWheel) -> (f32, f32, f32) {
    if wheel.saturation <= 1e-4 {
        return (0.0, 0.0, 0.0);
    }
    let (wr, wg, wb) = hsl_to_rgb(wheel.hue, 1.0, 0.5);
    let strength = (wheel.saturation / 100.0) * 0.32;
    (
        (wr - 0.5) * strength,
        (wg - 0.5) * strength,
        (wb - 0.5) * strength,
    )
}

pub fn apply_color_grading(r: f32, g: f32, b: f32, cg: &ColorGrading) -> (f32, f32, f32) {
    let l = luminance(r, g, b);
    let balance = (cg.balance / 100.0) * 0.25;
    let pivot = (0.5 - balance).clamp(0.15, 0.85);
    let blend = (cg.blending / 100.0).clamp(0.05, 1.0);
    let width = 0.18 + blend * 0.42;

    let w_sh = ((pivot - l) / width + 0.5).clamp(0.0, 1.0);
    let w_hi = ((l - pivot) / width + 0.5).clamp(0.0, 1.0);
    let w_mid = (1.0 - (2.0 * (l - pivot)).abs().clamp(0.0, 1.0)).powf(1.3);

    let (sr, sg, sb) = wheel_tint_rgb(&cg.shadows);
    let (mr, mg, mb) = wheel_tint_rgb(&cg.midtones);
    let (hr, hg, hb) = wheel_tint_rgb(&cg.highlights);
    let (gr, gg, gb) = wheel_tint_rgb(&cg.global);

    let lum_shift = (cg.shadows.luminance / 100.0) * 0.16 * w_sh
        + (cg.midtones.luminance / 100.0) * 0.14 * w_mid
        + (cg.highlights.luminance / 100.0) * 0.16 * w_hi
        + (cg.global.luminance / 100.0) * 0.18;

    let nr = r + sr * w_sh + mr * w_mid + hr * w_hi + gr + lum_shift;
    let ng = g + sg * w_sh + mg * w_mid + hg * w_hi + gg + lum_shift;
    let nb = b + sb * w_sh + mb * w_mid + hb * w_hi + gb + lum_shift;

    (nr.clamp(0.0, 1.0), ng.clamp(0.0, 1.0), nb.clamp(0.0, 1.0))
}

/// Apply Camera Calibration primary hue/sat shifts + shadow tint in RGB space.
pub fn apply_calibration(r: f32, g: f32, b: f32, cal: &CameraCalibration) -> (f32, f32, f32) {
    if cal.is_neutral() {
        return (r, g, b);
    }
    let rh = cal.red_hue / 100.0 * 0.22;
    let gh = cal.green_hue / 100.0 * 0.22;
    let bh = cal.blue_hue / 100.0 * 0.24;

    // Rotate primary vectors subtly just like Adobe Camera Calibration
    let mut nr = r + g * (-gh * 0.55) + b * (bh * 0.65);
    let mut ng = g + r * (rh * 0.72) + b * (-bh * 0.48);
    let mut nb = b + r * (-rh * 0.35) + g * (gh * 0.65);

    // Primary saturation boost/cut
    let l = luminance(nr, ng, nb);
    let rs = 1.0 + (cal.red_saturation / 100.0) * 0.45;
    let gs = 1.0 + (cal.green_saturation / 100.0) * 0.45;
    let bs = 1.0 + (cal.blue_saturation / 100.0) * 0.45;

    let r_w = (r - l).max(0.0);
    let g_w = (g - l).max(0.0);
    let b_w = (b - l).max(0.0);
    let total_w = (r_w + g_w + b_w).max(1e-5);
    let sat_mul = (r_w * rs + g_w * gs + b_w * bs) / total_w;

    nr = l + (nr - l) * sat_mul;
    ng = l + (ng - l) * sat_mul;
    nb = l + (nb - l) * sat_mul;

    // Shadow tint (green <-> magenta in deep shadows)
    if cal.shadow_tint.abs() > 1e-4 {
        let sh_w = (1.0 - l * 2.0).clamp(0.0, 1.0);
        let st = (cal.shadow_tint / 100.0) * 0.08 * sh_w;
        nr += st * 0.5;
        ng -= st;
        nb += st * 0.5;
    }

    (nr.clamp(0.0, 1.0), ng.clamp(0.0, 1.0), nb.clamp(0.0, 1.0))
}
