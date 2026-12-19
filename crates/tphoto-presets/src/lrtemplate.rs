// language: Rust, file: crates/tphoto-presets/src/lrtemplate.rs, target: macOS aarch64
use crate::xmp::{PhotoPreset, PresetError, Result};
use std::fs;
use std::path::Path;
use tphoto_engine::params::{CurvePoint, DevelopParams};

fn parse_lua_num(content: &str, key: &str) -> Option<f32> {
    for line in content.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix(key) {
            if let Some(after_eq) = rest.trim_start().strip_prefix('=') {
                let val_str = after_eq.trim().trim_end_matches(',').trim();
                if let Ok(v) = val_str.parse::<f32>() {
                    return Some(v);
                }
            }
        }
    }
    None
}

fn parse_lua_bool(content: &str, key: &str) -> Option<bool> {
    for line in content.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix(key) {
            if let Some(after_eq) = rest.trim_start().strip_prefix('=') {
                let val = after_eq.trim().trim_end_matches(',').trim();
                if val.eq_ignore_ascii_case("true") {
                    return Some(true);
                }
                if val.eq_ignore_ascii_case("false") {
                    return Some(false);
                }
            }
        }
    }
    None
}

fn parse_lua_str(content: &str, key: &str) -> Option<String> {
    for line in content.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix(key) {
            if let Some(after_eq) = rest.trim_start().strip_prefix('=') {
                let val = after_eq
                    .trim()
                    .trim_end_matches(',')
                    .trim()
                    .trim_matches('"');
                if !val.is_empty() {
                    return Some(val.to_string());
                }
            }
        }
    }
    None
}

/// Parse a Lua numeric array such as `ToneCurvePV2012 = { 0, 12, 64, 58, 255, 250, }`.
fn parse_lua_curve(content: &str, key: &str) -> Option<Vec<CurvePoint>> {
    let mut search_from = 0usize;
    while let Some(rel) = content[search_from..].find(key) {
        let pos = search_from + rel;
        search_from = pos + key.len();
        // Ensure exact key boundary before `=`
        let after_key = content[search_from..].trim_start();
        let Some(after_eq) = after_key.strip_prefix('=') else {
            continue;
        };
        let after_eq = after_eq.trim_start();
        let Some(after_brace) = after_eq.strip_prefix('{') else {
            continue;
        };
        let Some(end_brace) = after_brace.find('}') else {
            continue;
        };
        let nums: Vec<f32> = after_brace[..end_brace]
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter_map(|tok| tok.trim().parse::<f32>().ok())
            .collect();
        if nums.len() >= 4 && nums.len().is_multiple_of(2) {
            let mut pts = Vec::with_capacity(nums.len() / 2);
            for pair in nums.as_chunks::<2>().0 {
                pts.push(CurvePoint::new(
                    pair[0].clamp(0.0, 255.0),
                    pair[1].clamp(0.0, 255.0),
                ));
            }
            return Some(pts);
        }
    }
    None
}

/// Parse legacy Lightroom Classic `.lrtemplate` Lua table preset files with full PV11+ fidelity.
pub fn parse_lrtemplate(content: &str, fallback_name: &str) -> Result<PhotoPreset> {
    if !content.contains("settings")
        && !content.contains("Exposure2012")
        && !content.contains("Contrast2012")
    {
        return Err(PresetError::Parse(
            "Not a valid Lightroom .lrtemplate file".to_string(),
        ));
    }

    let mut p = DevelopParams::default();

    // Basic & WB
    if let Some(v) = parse_lua_num(content, "Exposure2012") {
        p.exposure = v.clamp(-5.0, 5.0);
    }
    if let Some(v) = parse_lua_num(content, "Contrast2012") {
        p.contrast = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = parse_lua_num(content, "Highlights2012") {
        p.highlights = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = parse_lua_num(content, "Shadows2012") {
        p.shadows = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = parse_lua_num(content, "Whites2012") {
        p.whites = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = parse_lua_num(content, "Blacks2012") {
        p.blacks = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = parse_lua_num(content, "Clarity2012") {
        p.clarity = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = parse_lua_num(content, "Texture") {
        p.texture = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = parse_lua_num(content, "Dehaze") {
        p.dehaze = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = parse_lua_num(content, "Vibrance") {
        p.vibrance = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = parse_lua_num(content, "Saturation") {
        p.saturation = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = parse_lua_num(content, "IncrementalTemperature") {
        p.temperature = v.clamp(-100.0, 100.0);
    } else if let Some(kelvin) = parse_lua_num(content, "Temperature") {
        if kelvin > 1000.0 {
            p.temperature = ((kelvin - 5500.0) / 45.0).clamp(-100.0, 100.0);
        }
    }
    if let Some(v) =
        parse_lua_num(content, "IncrementalTint").or_else(|| parse_lua_num(content, "Tint"))
    {
        p.tint = v.clamp(-100.0, 100.0);
    }

    // Black & White Mixer
    if let Some(bw) = parse_lua_bool(content, "ConvertToGrayscale") {
        p.black_and_white = bw;
    }
    if let Some(v) = parse_lua_num(content, "GrayMixerRed") {
        p.bw_mix.red = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = parse_lua_num(content, "GrayMixerOrange") {
        p.bw_mix.orange = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = parse_lua_num(content, "GrayMixerYellow") {
        p.bw_mix.yellow = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = parse_lua_num(content, "GrayMixerGreen") {
        p.bw_mix.green = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = parse_lua_num(content, "GrayMixerAqua") {
        p.bw_mix.aqua = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = parse_lua_num(content, "GrayMixerBlue") {
        p.bw_mix.blue = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = parse_lua_num(content, "GrayMixerPurple") {
        p.bw_mix.purple = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = parse_lua_num(content, "GrayMixerMagenta") {
        p.bw_mix.magenta = v.clamp(-100.0, 100.0);
    }

    // Parametric & Point Tone Curves
    if let Some(v) = parse_lua_num(content, "ParametricShadows") {
        p.tone_curve.shadows = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = parse_lua_num(content, "ParametricDarks") {
        p.tone_curve.darks = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = parse_lua_num(content, "ParametricLights") {
        p.tone_curve.lights = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = parse_lua_num(content, "ParametricHighlights") {
        p.tone_curve.highlights = v.clamp(-100.0, 100.0);
    }
    if let Some(pts) = parse_lua_curve(content, "ToneCurvePV2012") {
        p.tone_curve.rgb = pts;
    }
    if let Some(pts) = parse_lua_curve(content, "ToneCurvePV2012Red") {
        p.tone_curve.red = pts;
    }
    if let Some(pts) = parse_lua_curve(content, "ToneCurvePV2012Green") {
        p.tone_curve.green = pts;
    }
    if let Some(pts) = parse_lua_curve(content, "ToneCurvePV2012Blue") {
        p.tone_curve.blue = pts;
    }

    // Complete 8-Channel HSL (Hue, Saturation, Luminance)
    if let Some(v) = parse_lua_num(content, "HueAdjustmentRed") {
        p.hsl.hue.red = v;
    }
    if let Some(v) = parse_lua_num(content, "HueAdjustmentOrange") {
        p.hsl.hue.orange = v;
    }
    if let Some(v) = parse_lua_num(content, "HueAdjustmentYellow") {
        p.hsl.hue.yellow = v;
    }
    if let Some(v) = parse_lua_num(content, "HueAdjustmentGreen") {
        p.hsl.hue.green = v;
    }
    if let Some(v) = parse_lua_num(content, "HueAdjustmentAqua") {
        p.hsl.hue.aqua = v;
    }
    if let Some(v) = parse_lua_num(content, "HueAdjustmentBlue") {
        p.hsl.hue.blue = v;
    }
    if let Some(v) = parse_lua_num(content, "HueAdjustmentPurple") {
        p.hsl.hue.purple = v;
    }
    if let Some(v) = parse_lua_num(content, "HueAdjustmentMagenta") {
        p.hsl.hue.magenta = v;
    }
    if let Some(v) = parse_lua_num(content, "SaturationAdjustmentRed") {
        p.hsl.saturation.red = v;
    }
    if let Some(v) = parse_lua_num(content, "SaturationAdjustmentOrange") {
        p.hsl.saturation.orange = v;
    }
    if let Some(v) = parse_lua_num(content, "SaturationAdjustmentYellow") {
        p.hsl.saturation.yellow = v;
    }
    if let Some(v) = parse_lua_num(content, "SaturationAdjustmentGreen") {
        p.hsl.saturation.green = v;
    }
    if let Some(v) = parse_lua_num(content, "SaturationAdjustmentAqua") {
        p.hsl.saturation.aqua = v;
    }
    if let Some(v) = parse_lua_num(content, "SaturationAdjustmentBlue") {
        p.hsl.saturation.blue = v;
    }
    if let Some(v) = parse_lua_num(content, "SaturationAdjustmentPurple") {
        p.hsl.saturation.purple = v;
    }
    if let Some(v) = parse_lua_num(content, "SaturationAdjustmentMagenta") {
        p.hsl.saturation.magenta = v;
    }
    if let Some(v) = parse_lua_num(content, "LuminanceAdjustmentRed") {
        p.hsl.luminance.red = v;
    }
    if let Some(v) = parse_lua_num(content, "LuminanceAdjustmentOrange") {
        p.hsl.luminance.orange = v;
    }
    if let Some(v) = parse_lua_num(content, "LuminanceAdjustmentYellow") {
        p.hsl.luminance.yellow = v;
    }
    if let Some(v) = parse_lua_num(content, "LuminanceAdjustmentGreen") {
        p.hsl.luminance.green = v;
    }
    if let Some(v) = parse_lua_num(content, "LuminanceAdjustmentAqua") {
        p.hsl.luminance.aqua = v;
    }
    if let Some(v) = parse_lua_num(content, "LuminanceAdjustmentBlue") {
        p.hsl.luminance.blue = v;
    }
    if let Some(v) = parse_lua_num(content, "LuminanceAdjustmentPurple") {
        p.hsl.luminance.purple = v;
    }
    if let Some(v) = parse_lua_num(content, "LuminanceAdjustmentMagenta") {
        p.hsl.luminance.magenta = v;
    }

    // Color Grading & Split Toning
    if let Some(v) = parse_lua_num(content, "SplitToningShadowHue") {
        p.color_grading.shadows.hue = v;
    }
    if let Some(v) = parse_lua_num(content, "SplitToningShadowSaturation") {
        p.color_grading.shadows.saturation = v;
    }
    if let Some(v) = parse_lua_num(content, "SplitToningHighlightHue") {
        p.color_grading.highlights.hue = v;
    }
    if let Some(v) = parse_lua_num(content, "SplitToningHighlightSaturation") {
        p.color_grading.highlights.saturation = v;
    }
    if let Some(v) = parse_lua_num(content, "SplitToningBalance") {
        p.color_grading.balance = v;
    }
    if let Some(v) = parse_lua_num(content, "ColorGradeMidtoneHue") {
        p.color_grading.midtones.hue = v;
    }
    if let Some(v) = parse_lua_num(content, "ColorGradeMidtoneSat") {
        p.color_grading.midtones.saturation = v;
    }
    if let Some(v) = parse_lua_num(content, "ColorGradeShadowLum") {
        p.color_grading.shadows.luminance = v;
    }
    if let Some(v) = parse_lua_num(content, "ColorGradeMidtoneLum") {
        p.color_grading.midtones.luminance = v;
    }
    if let Some(v) = parse_lua_num(content, "ColorGradeHighlightLum") {
        p.color_grading.highlights.luminance = v;
    }
    if let Some(v) = parse_lua_num(content, "ColorGradeBlending") {
        p.color_grading.blending = v;
    }
    if let Some(v) = parse_lua_num(content, "ColorGradeGlobalHue") {
        p.color_grading.global.hue = v;
    }
    if let Some(v) = parse_lua_num(content, "ColorGradeGlobalSat") {
        p.color_grading.global.saturation = v;
    }
    if let Some(v) = parse_lua_num(content, "ColorGradeGlobalLum") {
        p.color_grading.global.luminance = v;
    }

    // Camera Calibration Primaries
    if let Some(v) = parse_lua_num(content, "ShadowTint") {
        p.calibration.shadow_tint = v;
    }
    if let Some(v) = parse_lua_num(content, "RedHue") {
        p.calibration.red_hue = v;
    }
    if let Some(v) = parse_lua_num(content, "RedSaturation") {
        p.calibration.red_saturation = v;
    }
    if let Some(v) = parse_lua_num(content, "GreenHue") {
        p.calibration.green_hue = v;
    }
    if let Some(v) = parse_lua_num(content, "GreenSaturation") {
        p.calibration.green_saturation = v;
    }
    if let Some(v) = parse_lua_num(content, "BlueHue") {
        p.calibration.blue_hue = v;
    }
    if let Some(v) = parse_lua_num(content, "BlueSaturation") {
        p.calibration.blue_saturation = v;
    }

    // Detail & Denoise
    if let Some(v) = parse_lua_num(content, "Sharpness") {
        p.detail.sharpen_amount = v;
    }
    if let Some(v) = parse_lua_num(content, "SharpenRadius") {
        p.detail.sharpen_radius = v;
    }
    if let Some(v) = parse_lua_num(content, "SharpenDetail") {
        p.detail.sharpen_detail = v;
    }
    if let Some(v) = parse_lua_num(content, "SharpenEdgeMasking") {
        p.detail.sharpen_masking = v;
    }
    if let Some(v) = parse_lua_num(content, "LuminanceSmoothing") {
        p.detail.noise_luminance = v;
    }
    if let Some(v) = parse_lua_num(content, "ColorNoiseReduction") {
        p.detail.noise_color = v;
    }

    // Effects & Optical Lens
    if let Some(v) = parse_lua_num(content, "PostCropVignetteAmount") {
        p.effects.vignette_amount = v;
    }
    if let Some(v) = parse_lua_num(content, "PostCropVignetteMidpoint") {
        p.effects.vignette_midpoint = v;
    }
    if let Some(v) = parse_lua_num(content, "PostCropVignetteRoundness") {
        p.effects.vignette_roundness = v;
    }
    if let Some(v) = parse_lua_num(content, "PostCropVignetteFeather") {
        p.effects.vignette_feather = v;
    }
    if let Some(v) = parse_lua_num(content, "GrainAmount") {
        p.effects.grain_amount = v;
    }
    if let Some(v) = parse_lua_num(content, "GrainSize") {
        p.effects.grain_size = v;
    }
    if let Some(v) = parse_lua_num(content, "GrainFrequency") {
        p.effects.grain_roughness = v;
    }
    if let Some(v) = parse_lua_num(content, "Distortion") {
        p.effects.lens_distortion = v;
    }
    if let Some(v) = parse_lua_num(content, "VignetteAmount") {
        p.effects.lens_vignette = v;
    }

    let name = parse_lua_str(content, "title").unwrap_or_else(|| fallback_name.to_string());
    let slug: String = name
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();

    Ok(PhotoPreset {
        id: format!("lrtemplate:{slug}"),
        name,
        category: "Imported Lightroom Classic".to_string(),
        description: "Imported legacy Adobe Lightroom .lrtemplate preset.".to_string(),
        tags: vec!["lrtemplate".to_string(), "lightroom".to_string()],
        source: "lrtemplate".to_string(),
        favorite: false,
        params: p,
    })
}

pub fn load_lrtemplate_file(path: &Path) -> Result<PhotoPreset> {
    let content = fs::read_to_string(path)?;
    let fallback = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Imported LR Preset");
    parse_lrtemplate(&content, fallback)
}
