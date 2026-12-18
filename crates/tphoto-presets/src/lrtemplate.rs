// language: Rust, file: crates/tphoto-presets/src/lrtemplate.rs, target: macOS aarch64
use crate::xmp::{PhotoPreset, PresetError, Result};
use std::fs;
use std::path::Path;
use tphoto_engine::params::DevelopParams;

fn parse_lua_num(content: &str, key: &str) -> Option<f32> {
    for line in content.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix(key) {
            let after_eq = rest.trim_start().strip_prefix('=')?;
            let val_str = after_eq.trim().trim_end_matches(',').trim();
            if let Ok(v) = val_str.parse::<f32>() {
                return Some(v);
            }
        }
    }
    None
}

fn parse_lua_str(content: &str, key: &str) -> Option<String> {
    for line in content.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix(key) {
            let after_eq = rest.trim_start().strip_prefix('=')?;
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
    None
}

/// Parse legacy Lightroom Classic `.lrtemplate` Lua table preset files.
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
    }
    if let Some(v) = parse_lua_num(content, "IncrementalTint") {
        p.tint = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = parse_lua_num(content, "Sharpness") {
        p.detail.sharpen_amount = v;
    }
    if let Some(v) = parse_lua_num(content, "LuminanceSmoothing") {
        p.detail.noise_luminance = v;
    }
    if let Some(v) = parse_lua_num(content, "PostCropVignetteAmount") {
        p.effects.vignette_amount = v;
    }
    if let Some(v) = parse_lua_num(content, "GrainAmount") {
        p.effects.grain_amount = v;
    }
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
    if let Some(v) = parse_lua_num(content, "HueAdjustmentBlue") {
        p.hsl.hue.blue = v;
    }
    if let Some(v) = parse_lua_num(content, "SaturationAdjustmentGreen") {
        p.hsl.saturation.green = v;
    }
    if let Some(v) = parse_lua_num(content, "SaturationAdjustmentBlue") {
        p.hsl.saturation.blue = v;
    }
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
