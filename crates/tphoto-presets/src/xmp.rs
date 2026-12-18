// language: Rust, file: crates/tphoto-presets/src/xmp.rs, target: macOS aarch64
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use thiserror::Error;
use tphoto_engine::params::{CurvePoint, DevelopParams};

#[derive(Debug, Error)]
pub enum PresetError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Invalid XMP or lrtemplate preset: {0}")]
    Parse(String),
}

pub type Result<T> = std::result::Result<T, PresetError>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhotoPreset {
    pub id: String,
    pub name: String,
    pub category: String,
    pub description: String,
    pub tags: Vec<String>,
    pub source: String, // "builtin" | "xmp" | "lrtemplate" | "user" | "adobe-local"
    pub favorite: bool,
    pub params: DevelopParams,
}

fn extract_xml_attr(content: &str, key: &str) -> Option<String> {
    let needle = format!("{key}=\"");
    let start = content.find(&needle)? + needle.len();
    let rest = &content[start..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

fn attr_f32(content: &str, key: &str) -> Option<f32> {
    let raw = extract_xml_attr(content, key)?;
    raw.trim().trim_start_matches('+').parse::<f32>().ok()
}

fn extract_tag_text(content: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let s = content.find(&open)? + open.len();
    let e = content[s..].find(&close)? + s;
    let inner = &content[s..e];
    // Often wrapped in <rdf:Alt><rdf:li xml:lang="x-default">NAME</rdf:li></rdf:Alt>
    if let Some(li_pos) = inner.find("<rdf:li") {
        let after_li = &inner[li_pos..];
        let gt = after_li.find('>')? + 1;
        let close_li = after_li.find("</rdf:li>")?;
        let val = after_li[gt..close_li].trim();
        if !val.is_empty() {
            return Some(val.to_string());
        }
    }
    let clean = inner.trim();
    if clean.is_empty() {
        None
    } else {
        Some(clean.to_string())
    }
}

fn extract_curve_points(content: &str, tag: &str) -> Option<Vec<CurvePoint>> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let s = content.find(&open)? + open.len();
    let e = content[s..].find(&close)? + s;
    let block = &content[s..e];

    let mut pts = Vec::new();
    let mut cursor = block;
    while let Some(pos) = cursor.find("<rdf:li>") {
        let after = &cursor[pos + 8..];
        if let Some(end) = after.find("</rdf:li>") {
            let pair = &after[..end];
            let mut nums = pair.split(',').filter_map(|t| t.trim().parse::<f32>().ok());
            if let (Some(x), Some(y)) = (nums.next(), nums.next()) {
                pts.push(CurvePoint::new(x, y));
            }
            cursor = &after[end + 9..];
        } else {
            break;
        }
    }
    if pts.len() >= 2 {
        Some(pts)
    } else {
        None
    }
}

/// Parse an Adobe Lightroom / Camera Raw `.xmp` preset file directly into `PhotoPreset`.
pub fn parse_xmp_preset(content: &str, fallback_name: &str, source: &str) -> Result<PhotoPreset> {
    if !content.contains("crs:") && !content.contains("camera-raw-settings") {
        return Err(PresetError::Parse(
            "File does not appear to contain Adobe Camera Raw Settings (crs:*)".to_string(),
        ));
    }

    let mut p = DevelopParams::default();

    // White balance (incremental or Kelvin)
    if let Some(v) = attr_f32(content, "crs:IncrementalTemperature") {
        p.temperature = v.clamp(-100.0, 100.0);
    } else if let Some(k) = attr_f32(content, "crs:Temperature") {
        p.temperature = ((k - 5500.0) / 55.0).clamp(-100.0, 100.0);
    }
    if let Some(v) = attr_f32(content, "crs:IncrementalTint") {
        p.tint = v.clamp(-100.0, 100.0);
    } else if let Some(v) = attr_f32(content, "crs:Tint") {
        p.tint = v.clamp(-100.0, 100.0);
    }

    // Basic Tone PV2012
    if let Some(v) = attr_f32(content, "crs:Exposure2012") {
        p.exposure = v.clamp(-5.0, 5.0);
    }
    if let Some(v) = attr_f32(content, "crs:Contrast2012") {
        p.contrast = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = attr_f32(content, "crs:Highlights2012") {
        p.highlights = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = attr_f32(content, "crs:Shadows2012") {
        p.shadows = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = attr_f32(content, "crs:Whites2012") {
        p.whites = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = attr_f32(content, "crs:Blacks2012") {
        p.blacks = v.clamp(-100.0, 100.0);
    }

    // Presence
    if let Some(v) = attr_f32(content, "crs:Texture") {
        p.texture = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = attr_f32(content, "crs:Clarity2012") {
        p.clarity = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = attr_f32(content, "crs:Dehaze") {
        p.dehaze = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = attr_f32(content, "crs:Vibrance") {
        p.vibrance = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = attr_f32(content, "crs:Saturation") {
        p.saturation = v.clamp(-100.0, 100.0);
    }

    // Black & White
    if let Some(bw) = extract_xml_attr(content, "crs:ConvertToGrayscale") {
        p.black_and_white = bw.eq_ignore_ascii_case("true");
    }
    if let Some(v) = attr_f32(content, "crs:GrayMixerRed") {
        p.bw_mix.red = v;
    }
    if let Some(v) = attr_f32(content, "crs:GrayMixerOrange") {
        p.bw_mix.orange = v;
    }
    if let Some(v) = attr_f32(content, "crs:GrayMixerYellow") {
        p.bw_mix.yellow = v;
    }
    if let Some(v) = attr_f32(content, "crs:GrayMixerGreen") {
        p.bw_mix.green = v;
    }
    if let Some(v) = attr_f32(content, "crs:GrayMixerAqua") {
        p.bw_mix.aqua = v;
    }
    if let Some(v) = attr_f32(content, "crs:GrayMixerBlue") {
        p.bw_mix.blue = v;
    }
    if let Some(v) = attr_f32(content, "crs:GrayMixerPurple") {
        p.bw_mix.purple = v;
    }
    if let Some(v) = attr_f32(content, "crs:GrayMixerMagenta") {
        p.bw_mix.magenta = v;
    }

    // Parametric + Point Tone Curves
    if let Some(v) = attr_f32(content, "crs:ParametricShadows") {
        p.tone_curve.shadows = v;
    }
    if let Some(v) = attr_f32(content, "crs:ParametricDarks") {
        p.tone_curve.darks = v;
    }
    if let Some(v) = attr_f32(content, "crs:ParametricLights") {
        p.tone_curve.lights = v;
    }
    if let Some(v) = attr_f32(content, "crs:ParametricHighlights") {
        p.tone_curve.highlights = v;
    }
    if let Some(pts) = extract_curve_points(content, "crs:ToneCurvePV2012") {
        p.tone_curve.rgb = pts;
    }
    if let Some(pts) = extract_curve_points(content, "crs:ToneCurvePV2012Red") {
        p.tone_curve.red = pts;
    }
    if let Some(pts) = extract_curve_points(content, "crs:ToneCurvePV2012Green") {
        p.tone_curve.green = pts;
    }
    if let Some(pts) = extract_curve_points(content, "crs:ToneCurvePV2012Blue") {
        p.tone_curve.blue = pts;
    }

    // 8-Channel HSL
    if let Some(v) = attr_f32(content, "crs:HueAdjustmentRed") {
        p.hsl.hue.red = v;
    }
    if let Some(v) = attr_f32(content, "crs:HueAdjustmentOrange") {
        p.hsl.hue.orange = v;
    }
    if let Some(v) = attr_f32(content, "crs:HueAdjustmentYellow") {
        p.hsl.hue.yellow = v;
    }
    if let Some(v) = attr_f32(content, "crs:HueAdjustmentGreen") {
        p.hsl.hue.green = v;
    }
    if let Some(v) = attr_f32(content, "crs:HueAdjustmentAqua") {
        p.hsl.hue.aqua = v;
    }
    if let Some(v) = attr_f32(content, "crs:HueAdjustmentBlue") {
        p.hsl.hue.blue = v;
    }
    if let Some(v) = attr_f32(content, "crs:HueAdjustmentPurple") {
        p.hsl.hue.purple = v;
    }
    if let Some(v) = attr_f32(content, "crs:HueAdjustmentMagenta") {
        p.hsl.hue.magenta = v;
    }

    if let Some(v) = attr_f32(content, "crs:SaturationAdjustmentRed") {
        p.hsl.saturation.red = v;
    }
    if let Some(v) = attr_f32(content, "crs:SaturationAdjustmentOrange") {
        p.hsl.saturation.orange = v;
    }
    if let Some(v) = attr_f32(content, "crs:SaturationAdjustmentYellow") {
        p.hsl.saturation.yellow = v;
    }
    if let Some(v) = attr_f32(content, "crs:SaturationAdjustmentGreen") {
        p.hsl.saturation.green = v;
    }
    if let Some(v) = attr_f32(content, "crs:SaturationAdjustmentAqua") {
        p.hsl.saturation.aqua = v;
    }
    if let Some(v) = attr_f32(content, "crs:SaturationAdjustmentBlue") {
        p.hsl.saturation.blue = v;
    }
    if let Some(v) = attr_f32(content, "crs:SaturationAdjustmentPurple") {
        p.hsl.saturation.purple = v;
    }
    if let Some(v) = attr_f32(content, "crs:SaturationAdjustmentMagenta") {
        p.hsl.saturation.magenta = v;
    }

    if let Some(v) = attr_f32(content, "crs:LuminanceAdjustmentRed") {
        p.hsl.luminance.red = v;
    }
    if let Some(v) = attr_f32(content, "crs:LuminanceAdjustmentOrange") {
        p.hsl.luminance.orange = v;
    }
    if let Some(v) = attr_f32(content, "crs:LuminanceAdjustmentYellow") {
        p.hsl.luminance.yellow = v;
    }
    if let Some(v) = attr_f32(content, "crs:LuminanceAdjustmentGreen") {
        p.hsl.luminance.green = v;
    }
    if let Some(v) = attr_f32(content, "crs:LuminanceAdjustmentAqua") {
        p.hsl.luminance.aqua = v;
    }
    if let Some(v) = attr_f32(content, "crs:LuminanceAdjustmentBlue") {
        p.hsl.luminance.blue = v;
    }
    if let Some(v) = attr_f32(content, "crs:LuminanceAdjustmentPurple") {
        p.hsl.luminance.purple = v;
    }
    if let Some(v) = attr_f32(content, "crs:LuminanceAdjustmentMagenta") {
        p.hsl.luminance.magenta = v;
    }

    // 3-Way Color Grading / Split Toning
    if let Some(v) = attr_f32(content, "crs:SplitToningShadowHue") {
        p.color_grading.shadows.hue = v;
    }
    if let Some(v) = attr_f32(content, "crs:SplitToningShadowSaturation") {
        p.color_grading.shadows.saturation = v;
    }
    if let Some(v) = attr_f32(content, "crs:SplitToningHighlightHue") {
        p.color_grading.highlights.hue = v;
    }
    if let Some(v) = attr_f32(content, "crs:SplitToningHighlightSaturation") {
        p.color_grading.highlights.saturation = v;
    }
    if let Some(v) = attr_f32(content, "crs:SplitToningBalance") {
        p.color_grading.balance = v;
    }
    if let Some(v) = attr_f32(content, "crs:ColorGradeMidtoneHue") {
        p.color_grading.midtones.hue = v;
    }
    if let Some(v) = attr_f32(content, "crs:ColorGradeMidtoneSat") {
        p.color_grading.midtones.saturation = v;
    }
    if let Some(v) = attr_f32(content, "crs:ColorGradeShadowLum") {
        p.color_grading.shadows.luminance = v;
    }
    if let Some(v) = attr_f32(content, "crs:ColorGradeMidtoneLum") {
        p.color_grading.midtones.luminance = v;
    }
    if let Some(v) = attr_f32(content, "crs:ColorGradeHighlightLum") {
        p.color_grading.highlights.luminance = v;
    }
    if let Some(v) = attr_f32(content, "crs:ColorGradeBlending") {
        p.color_grading.blending = v;
    }
    if let Some(v) = attr_f32(content, "crs:ColorGradeGlobalHue") {
        p.color_grading.global.hue = v;
    }
    if let Some(v) = attr_f32(content, "crs:ColorGradeGlobalSat") {
        p.color_grading.global.saturation = v;
    }
    if let Some(v) = attr_f32(content, "crs:ColorGradeGlobalLum") {
        p.color_grading.global.luminance = v;
    }

    // Calibration
    if let Some(v) = attr_f32(content, "crs:ShadowTint") {
        p.calibration.shadow_tint = v;
    }
    if let Some(v) = attr_f32(content, "crs:RedHue") {
        p.calibration.red_hue = v;
    }
    if let Some(v) = attr_f32(content, "crs:RedSaturation") {
        p.calibration.red_saturation = v;
    }
    if let Some(v) = attr_f32(content, "crs:GreenHue") {
        p.calibration.green_hue = v;
    }
    if let Some(v) = attr_f32(content, "crs:GreenSaturation") {
        p.calibration.green_saturation = v;
    }
    if let Some(v) = attr_f32(content, "crs:BlueHue") {
        p.calibration.blue_hue = v;
    }
    if let Some(v) = attr_f32(content, "crs:BlueSaturation") {
        p.calibration.blue_saturation = v;
    }

    // Detail & Effects
    if let Some(v) = attr_f32(content, "crs:Sharpness") {
        p.detail.sharpen_amount = v;
    }
    if let Some(v) = attr_f32(content, "crs:SharpenRadius") {
        p.detail.sharpen_radius = v;
    }
    if let Some(v) = attr_f32(content, "crs:SharpenDetail") {
        p.detail.sharpen_detail = v;
    }
    if let Some(v) = attr_f32(content, "crs:SharpenEdgeMasking") {
        p.detail.sharpen_masking = v;
    }
    if let Some(v) = attr_f32(content, "crs:LuminanceSmoothing") {
        p.detail.noise_luminance = v;
    }
    if let Some(v) = attr_f32(content, "crs:ColorNoiseReduction") {
        p.detail.noise_color = v;
    }
    if let Some(v) = attr_f32(content, "crs:PostCropVignetteAmount") {
        p.effects.vignette_amount = v;
    }
    if let Some(v) = attr_f32(content, "crs:PostCropVignetteMidpoint") {
        p.effects.vignette_midpoint = v;
    }
    if let Some(v) = attr_f32(content, "crs:PostCropVignetteRoundness") {
        p.effects.vignette_roundness = v;
    }
    if let Some(v) = attr_f32(content, "crs:PostCropVignetteFeather") {
        p.effects.vignette_feather = v;
    }
    if let Some(v) = attr_f32(content, "crs:GrainAmount") {
        p.effects.grain_amount = v;
    }
    if let Some(v) = attr_f32(content, "crs:GrainSize") {
        p.effects.grain_size = v;
    }
    if let Some(v) = attr_f32(content, "crs:GrainFrequency") {
        p.effects.grain_roughness = v;
    }

    let name = extract_tag_text(content, "crs:Name").unwrap_or_else(|| fallback_name.to_string());
    let category = extract_tag_text(content, "crs:Group")
        .unwrap_or_else(|| "Imported Lightroom XMP".to_string());
    let slug: String = name
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();

    Ok(PhotoPreset {
        id: format!("{source}:{slug}"),
        name,
        category,
        description: format!("Imported Adobe Lightroom / Camera Raw XMP preset ({source})."),
        tags: vec!["xmp".to_string(), "lightroom".to_string()],
        source: source.to_string(),
        favorite: false,
        params: p,
    })
}

pub fn load_xmp_file(path: &Path, source: &str) -> Result<PhotoPreset> {
    let content = fs::read_to_string(path)?;
    let fallback = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Imported XMP");
    parse_xmp_preset(&content, fallback, source)
}

/// Export any T-Photo `DevelopParams` as a 100% standards-compliant Adobe Lightroom `.xmp` preset!
pub fn export_xmp_preset(name: &str, category: &str, p: &DevelopParams) -> String {
    let fmt_curve = |tag: &str, pts: &[CurvePoint]| -> String {
        let mut s = format!("   <{tag}>\n    <rdf:Seq>\n");
        for pt in pts {
            s.push_str(&format!(
                "     <rdf:li>{}, {}</rdf:li>\n",
                pt.x.round() as i32,
                pt.y.round() as i32
            ));
        }
        s.push_str(&format!("    </rdf:Seq>\n   </{tag}>\n"));
        s
    };

    let mut out = String::with_capacity(2800);
    out.push_str("<x:xmpmeta xmlns:x=\"adobe:ns:meta/\" x:xmptk=\"T-Photo Pro Rust XMP 1.0\">\n");
    out.push_str(" <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n");
    out.push_str("  <rdf:Description rdf:about=\"\"\n");
    out.push_str("    xmlns:crs=\"http://ns.adobe.com/camera-raw-settings/1.0/\"\n");
    out.push_str("   crs:PresetType=\"Normal\"\n");
    out.push_str("   crs:SupportsAmount=\"True\"\n");
    out.push_str("   crs:SupportsColor=\"True\"\n");
    out.push_str("   crs:SupportsMonochrome=\"True\"\n");
    out.push_str("   crs:Version=\"16.0\"\n");
    out.push_str("   crs:ProcessVersion=\"11.0\"\n");
    out.push_str(&format!(
        "   crs:IncrementalTemperature=\"{:.0}\"\n",
        p.temperature
    ));
    out.push_str(&format!("   crs:IncrementalTint=\"{:.0}\"\n", p.tint));
    out.push_str(&format!("   crs:Exposure2012=\"{:+.2}\"\n", p.exposure));
    out.push_str(&format!("   crs:Contrast2012=\"{:+.0}\"\n", p.contrast));
    out.push_str(&format!("   crs:Highlights2012=\"{:+.0}\"\n", p.highlights));
    out.push_str(&format!("   crs:Shadows2012=\"{:+.0}\"\n", p.shadows));
    out.push_str(&format!("   crs:Whites2012=\"{:+.0}\"\n", p.whites));
    out.push_str(&format!("   crs:Blacks2012=\"{:+.0}\"\n", p.blacks));
    out.push_str(&format!("   crs:Texture=\"{:+.0}\"\n", p.texture));
    out.push_str(&format!("   crs:Clarity2012=\"{:+.0}\"\n", p.clarity));
    out.push_str(&format!("   crs:Dehaze=\"{:+.0}\"\n", p.dehaze));
    out.push_str(&format!("   crs:Vibrance=\"{:+.0}\"\n", p.vibrance));
    out.push_str(&format!("   crs:Saturation=\"{:+.0}\"\n", p.saturation));
    out.push_str(&format!(
        "   crs:ConvertToGrayscale=\"{}\"\n",
        if p.black_and_white { "True" } else { "False" }
    ));
    out.push_str(&format!(
        "   crs:HueAdjustmentRed=\"{:+.0}\"\n",
        p.hsl.hue.red
    ));
    out.push_str(&format!(
        "   crs:HueAdjustmentOrange=\"{:+.0}\"\n",
        p.hsl.hue.orange
    ));
    out.push_str(&format!(
        "   crs:HueAdjustmentYellow=\"{:+.0}\"\n",
        p.hsl.hue.yellow
    ));
    out.push_str(&format!(
        "   crs:HueAdjustmentGreen=\"{:+.0}\"\n",
        p.hsl.hue.green
    ));
    out.push_str(&format!(
        "   crs:HueAdjustmentAqua=\"{:+.0}\"\n",
        p.hsl.hue.aqua
    ));
    out.push_str(&format!(
        "   crs:HueAdjustmentBlue=\"{:+.0}\"\n",
        p.hsl.hue.blue
    ));
    out.push_str(&format!(
        "   crs:HueAdjustmentPurple=\"{:+.0}\"\n",
        p.hsl.hue.purple
    ));
    out.push_str(&format!(
        "   crs:HueAdjustmentMagenta=\"{:+.0}\"\n",
        p.hsl.hue.magenta
    ));
    out.push_str(&format!(
        "   crs:SaturationAdjustmentRed=\"{:+.0}\"\n",
        p.hsl.saturation.red
    ));
    out.push_str(&format!(
        "   crs:SaturationAdjustmentOrange=\"{:+.0}\"\n",
        p.hsl.saturation.orange
    ));
    out.push_str(&format!(
        "   crs:SaturationAdjustmentYellow=\"{:+.0}\"\n",
        p.hsl.saturation.yellow
    ));
    out.push_str(&format!(
        "   crs:SaturationAdjustmentGreen=\"{:+.0}\"\n",
        p.hsl.saturation.green
    ));
    out.push_str(&format!(
        "   crs:SaturationAdjustmentAqua=\"{:+.0}\"\n",
        p.hsl.saturation.aqua
    ));
    out.push_str(&format!(
        "   crs:SaturationAdjustmentBlue=\"{:+.0}\"\n",
        p.hsl.saturation.blue
    ));
    out.push_str(&format!(
        "   crs:SaturationAdjustmentPurple=\"{:+.0}\"\n",
        p.hsl.saturation.purple
    ));
    out.push_str(&format!(
        "   crs:SaturationAdjustmentMagenta=\"{:+.0}\"\n",
        p.hsl.saturation.magenta
    ));
    out.push_str(&format!(
        "   crs:LuminanceAdjustmentRed=\"{:+.0}\"\n",
        p.hsl.luminance.red
    ));
    out.push_str(&format!(
        "   crs:LuminanceAdjustmentOrange=\"{:+.0}\"\n",
        p.hsl.luminance.orange
    ));
    out.push_str(&format!(
        "   crs:LuminanceAdjustmentYellow=\"{:+.0}\"\n",
        p.hsl.luminance.yellow
    ));
    out.push_str(&format!(
        "   crs:LuminanceAdjustmentGreen=\"{:+.0}\"\n",
        p.hsl.luminance.green
    ));
    out.push_str(&format!(
        "   crs:LuminanceAdjustmentAqua=\"{:+.0}\"\n",
        p.hsl.luminance.aqua
    ));
    out.push_str(&format!(
        "   crs:LuminanceAdjustmentBlue=\"{:+.0}\"\n",
        p.hsl.luminance.blue
    ));
    out.push_str(&format!(
        "   crs:LuminanceAdjustmentPurple=\"{:+.0}\"\n",
        p.hsl.luminance.purple
    ));
    out.push_str(&format!(
        "   crs:LuminanceAdjustmentMagenta=\"{:+.0}\"\n",
        p.hsl.luminance.magenta
    ));
    out.push_str(&format!(
        "   crs:SplitToningShadowHue=\"{:.0}\"\n",
        p.color_grading.shadows.hue
    ));
    out.push_str(&format!(
        "   crs:SplitToningShadowSaturation=\"{:.0}\"\n",
        p.color_grading.shadows.saturation
    ));
    out.push_str(&format!(
        "   crs:SplitToningHighlightHue=\"{:.0}\"\n",
        p.color_grading.highlights.hue
    ));
    out.push_str(&format!(
        "   crs:SplitToningHighlightSaturation=\"{:.0}\"\n",
        p.color_grading.highlights.saturation
    ));
    out.push_str(&format!(
        "   crs:SplitToningBalance=\"{:.0}\"\n",
        p.color_grading.balance
    ));
    out.push_str(&format!(
        "   crs:ColorGradeMidtoneHue=\"{:.0}\"\n",
        p.color_grading.midtones.hue
    ));
    out.push_str(&format!(
        "   crs:ColorGradeMidtoneSat=\"{:.0}\"\n",
        p.color_grading.midtones.saturation
    ));
    out.push_str(&format!(
        "   crs:ColorGradeShadowLum=\"{:.0}\"\n",
        p.color_grading.shadows.luminance
    ));
    out.push_str(&format!(
        "   crs:ColorGradeMidtoneLum=\"{:.0}\"\n",
        p.color_grading.midtones.luminance
    ));
    out.push_str(&format!(
        "   crs:ColorGradeHighlightLum=\"{:.0}\"\n",
        p.color_grading.highlights.luminance
    ));
    out.push_str(&format!(
        "   crs:ColorGradeBlending=\"{:.0}\"\n",
        p.color_grading.blending
    ));
    out.push_str(&format!(
        "   crs:ColorGradeGlobalHue=\"{:.0}\"\n",
        p.color_grading.global.hue
    ));
    out.push_str(&format!(
        "   crs:ColorGradeGlobalSat=\"{:.0}\"\n",
        p.color_grading.global.saturation
    ));
    out.push_str(&format!(
        "   crs:ColorGradeGlobalLum=\"{:.0}\"\n",
        p.color_grading.global.luminance
    ));
    out.push_str(&format!(
        "   crs:ShadowTint=\"{:+.0}\"\n",
        p.calibration.shadow_tint
    ));
    out.push_str(&format!(
        "   crs:RedHue=\"{:+.0}\"\n",
        p.calibration.red_hue
    ));
    out.push_str(&format!(
        "   crs:RedSaturation=\"{:+.0}\"\n",
        p.calibration.red_saturation
    ));
    out.push_str(&format!(
        "   crs:GreenHue=\"{:+.0}\"\n",
        p.calibration.green_hue
    ));
    out.push_str(&format!(
        "   crs:GreenSaturation=\"{:+.0}\"\n",
        p.calibration.green_saturation
    ));
    out.push_str(&format!(
        "   crs:BlueHue=\"{:+.0}\"\n",
        p.calibration.blue_hue
    ));
    out.push_str(&format!(
        "   crs:BlueSaturation=\"{:+.0}\"\n",
        p.calibration.blue_saturation
    ));
    out.push_str(&format!(
        "   crs:Sharpness=\"{:.0}\"\n",
        p.detail.sharpen_amount
    ));
    out.push_str(&format!(
        "   crs:SharpenRadius=\"{:.1}\"\n",
        p.detail.sharpen_radius
    ));
    out.push_str(&format!(
        "   crs:LuminanceSmoothing=\"{:.0}\"\n",
        p.detail.noise_luminance
    ));
    out.push_str(&format!(
        "   crs:ColorNoiseReduction=\"{:.0}\"\n",
        p.detail.noise_color
    ));
    out.push_str(&format!(
        "   crs:PostCropVignetteAmount=\"{:+.0}\"\n",
        p.effects.vignette_amount
    ));
    out.push_str(&format!(
        "   crs:GrainAmount=\"{:.0}\"\n",
        p.effects.grain_amount
    ));
    out.push_str(&format!(
        "   crs:GrainSize=\"{:.0}\"\n",
        p.effects.grain_size
    ));
    out.push_str("   crs:HasSettings=\"True\">\n");
    out.push_str(&format!("   <crs:Name><rdf:Alt><rdf:li xml:lang=\"x-default\">{name}</rdf:li></rdf:Alt></crs:Name>\n"));
    out.push_str(&format!("   <crs:Group><rdf:Alt><rdf:li xml:lang=\"x-default\">{category}</rdf:li></rdf:Alt></crs:Group>\n"));
    out.push_str(&fmt_curve("crs:ToneCurvePV2012", &p.tone_curve.rgb));
    out.push_str(&fmt_curve("crs:ToneCurvePV2012Red", &p.tone_curve.red));
    out.push_str(&fmt_curve("crs:ToneCurvePV2012Green", &p.tone_curve.green));
    out.push_str(&fmt_curve("crs:ToneCurvePV2012Blue", &p.tone_curve.blue));
    out.push_str("  </rdf:Description>\n </rdf:RDF>\n</x:xmpmeta>\n");
    out
}
