// language: Rust, file: crates/tphoto-presets/src/xmp.rs, target: macOS aarch64
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use thiserror::Error;
use tphoto_engine::params::{CurvePoint, DevelopParams, LocalMask, MaskShape, PointColorSwatch};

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

fn unescape_xml(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        if let Some(semi) = after.find(';') {
            let entity = &after[..semi];
            let decoded = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                    u32::from_str_radix(&entity[2..], 16)
                        .ok()
                        .and_then(char::from_u32)
                }
                _ if entity.starts_with('#') => {
                    entity[1..].parse::<u32>().ok().and_then(char::from_u32)
                }
                _ => None,
            };
            if let Some(ch) = decoded {
                out.push(ch);
                rest = &after[semi + 1..];
                continue;
            }
        }
        out.push('&');
        rest = after;
    }
    out.push_str(rest);
    out
}

fn escape_xml(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 8);
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn short_fnv1a_hex(input: &str) -> String {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in input.as_bytes() {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    format!("{hash:08x}")
}

fn extract_xml_attr(content: &str, key: &str) -> Option<String> {
    let needle_dq = format!("{key}=\"");
    if let Some(pos) = content.find(&needle_dq) {
        let rest = &content[pos + needle_dq.len()..];
        if let Some(end) = rest.find('"') {
            return Some(unescape_xml(&rest[..end]));
        }
    }
    let needle_sq = format!("{key}='");
    if let Some(pos) = content.find(&needle_sq) {
        let rest = &content[pos + needle_sq.len()..];
        if let Some(end) = rest.find('\'') {
            return Some(unescape_xml(&rest[..end]));
        }
    }
    None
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
        // Guard against self-closing <rdf:li xml:lang="x-default"/>
        let gt = after_li.find('>')?;
        if gt > 0 && after_li.as_bytes()[gt - 1] == b'/' {
            return None;
        }
        let body = &after_li[gt + 1..];
        let close_li = body.find("</rdf:li>")?;
        let val = unescape_xml(body[..close_li].trim());
        if !val.is_empty() {
            return Some(val);
        }
    }
    let clean = unescape_xml(inner.trim());
    if clean.is_empty() {
        None
    } else {
        Some(clean)
    }
}

fn extract_adaptive_masks(content: &str) -> Vec<LocalMask> {
    let Some(start) = content.find("<crs:MaskGroupBasedCorrections>") else {
        return Vec::new();
    };
    let rest = &content[start..];
    let end = rest
        .find("</crs:MaskGroupBasedCorrections>")
        .unwrap_or(rest.len());
    let section = &rest[..end];

    let mut masks = Vec::new();
    let mut cursor = section;
    let mut idx = 0usize;

    while let Some(desc_pos) = cursor.find("crs:What=\"Correction\"") {
        // Back up slightly to include tag start, advance to next Correction or end
        let block_start = cursor[..desc_pos]
            .rfind("<rdf:Description")
            .unwrap_or(desc_pos);
        let after_marker = &cursor[desc_pos + 21..];
        let next_off = after_marker
            .find("crs:What=\"Correction\"")
            .map(|p| desc_pos + 21 + p)
            .unwrap_or(cursor.len());
        let block = &cursor[block_start..next_off];
        cursor = &cursor[next_off..];

        if let Some(active) = extract_xml_attr(block, "crs:CorrectionActive") {
            if active.eq_ignore_ascii_case("false") {
                continue;
            }
        }

        let name = extract_xml_attr(block, "crs:CorrectionName")
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("Adobe Mask {}", idx + 1));
        let opacity =
            (attr_f32(block, "crs:CorrectionAmount").unwrap_or(1.0) * 100.0).clamp(0.0, 100.0);
        let inverted = extract_xml_attr(block, "crs:MaskInverted")
            .map(|v| v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);

        let mask_name_low = extract_xml_attr(block, "crs:MaskName")
            .unwrap_or_else(|| name.clone())
            .to_ascii_lowercase();
        let mask_what = extract_xml_attr(block, "crs:What")
            .and_then(|_| {
                block
                    .find("<crs:CorrectionMasks>")
                    .and_then(|mp| extract_xml_attr(&block[mp..], "crs:What"))
            })
            .unwrap_or_default();
        let sub_type = attr_f32(block, "crs:MaskSubType").unwrap_or(0.0) as i32;

        let shape = if mask_what == "Mask/Gradient" {
            let sx = attr_f32(block, "crs:FullX").unwrap_or(0.5);
            let sy = attr_f32(block, "crs:FullY").unwrap_or(0.0);
            let ex = attr_f32(block, "crs:ZeroX").unwrap_or(0.5);
            let ey = attr_f32(block, "crs:ZeroY").unwrap_or(0.55);
            MaskShape::LinearGradient {
                start_x: sx.clamp(0.0, 1.0),
                start_y: sy.clamp(0.0, 1.0),
                end_x: ex.clamp(0.0, 1.0),
                end_y: ey.clamp(0.0, 1.0),
            }
        } else if mask_what == "Mask/CircularGradient" {
            let left = attr_f32(block, "crs:Left").unwrap_or(0.2);
            let right = attr_f32(block, "crs:Right").unwrap_or(0.8);
            let top = attr_f32(block, "crs:Top").unwrap_or(0.2);
            let bottom = attr_f32(block, "crs:Bottom").unwrap_or(0.8);
            let feather = attr_f32(block, "crs:Feather")
                .unwrap_or(50.0)
                .clamp(5.0, 100.0);
            MaskShape::RadialGradient {
                center_x: ((left + right) * 0.5).clamp(0.0, 1.0),
                center_y: ((top + bottom) * 0.5).clamp(0.0, 1.0),
                radius_x: ((right - left).abs() * 0.5).clamp(0.05, 1.0),
                radius_y: ((bottom - top).abs() * 0.5).clamp(0.05, 1.0),
                feather,
            }
        } else if sub_type == 2 || mask_name_low.contains("sky") {
            MaskShape::SkyAuto {
                horizon_y: 0.58,
                feather: 38.0,
            }
        } else if sub_type == 1
            || sub_type == 3
            || mask_name_low.contains("subject")
            || mask_name_low.contains("person")
            || mask_name_low.contains("portrait")
            || mask_name_low.contains("face")
            || mask_name_low.contains("skin")
            || mask_name_low.contains("hair")
            || mask_name_low.contains("eye")
        {
            MaskShape::SubjectRadial {
                center_x: 0.5,
                center_y: 0.46,
                radius: 0.38,
                feather: 58.0,
            }
        } else {
            MaskShape::RadialGradient {
                center_x: 0.5,
                center_y: 0.5,
                radius_x: 0.42,
                radius_y: 0.42,
                feather: 60.0,
            }
        };

        // Adobe PV2012 stores LocalExposure2012 in [-1..1] mapped to [-4..+4 EV] and other Local* in [-1..1] -> [-100..+100]
        let exposure =
            (attr_f32(block, "crs:LocalExposure2012").unwrap_or(0.0) * 4.0).clamp(-4.0, 4.0);
        let contrast =
            (attr_f32(block, "crs:LocalContrast2012").unwrap_or(0.0) * 100.0).clamp(-100.0, 100.0);
        let highlights = (attr_f32(block, "crs:LocalHighlights2012").unwrap_or(0.0) * 100.0)
            .clamp(-100.0, 100.0);
        let shadows =
            (attr_f32(block, "crs:LocalShadows2012").unwrap_or(0.0) * 100.0).clamp(-100.0, 100.0);
        let temp =
            (attr_f32(block, "crs:LocalTemperature").unwrap_or(0.0) * 100.0).clamp(-100.0, 100.0);
        let tint = (attr_f32(block, "crs:LocalTint").unwrap_or(0.0) * 100.0).clamp(-100.0, 100.0);
        let saturation =
            (attr_f32(block, "crs:LocalSaturation").unwrap_or(0.0) * 100.0).clamp(-100.0, 100.0);
        let clarity =
            (attr_f32(block, "crs:LocalClarity2012").unwrap_or(0.0) * 100.0).clamp(-100.0, 100.0);
        let dehaze =
            (attr_f32(block, "crs:LocalDehaze").unwrap_or(0.0) * 100.0).clamp(-100.0, 100.0);
        let sharpness =
            (attr_f32(block, "crs:LocalSharpness").unwrap_or(0.0) * 100.0).clamp(-100.0, 100.0);

        let has_effect = exposure.abs() > 1e-3
            || contrast.abs() > 1e-3
            || highlights.abs() > 1e-3
            || shadows.abs() > 1e-3
            || temp.abs() > 1e-3
            || tint.abs() > 1e-3
            || saturation.abs() > 1e-3
            || clarity.abs() > 1e-3
            || dehaze.abs() > 1e-3
            || sharpness.abs() > 1e-3;

        if has_effect {
            masks.push(LocalMask {
                id: format!("xmp-mask-{}", idx + 1),
                name,
                enabled: true,
                inverted,
                opacity,
                combine_op: Default::default(),
                shape,
                exposure,
                contrast,
                highlights,
                shadows,
                temp,
                tint,
                saturation,
                clarity,
                dehaze,
                sharpness,
            });
            idx += 1;
        }
    }

    masks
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

    // Scope global attributes outside <crs:MaskGroupBasedCorrections> so local mask attrs never collide
    let global_content = content
        .find("<crs:MaskGroupBasedCorrections>")
        .map(|pos| &content[..pos])
        .unwrap_or(content);

    // White balance (incremental or Kelvin)
    if let Some(v) = attr_f32(global_content, "crs:IncrementalTemperature") {
        p.temperature = v.clamp(-100.0, 100.0);
    } else if let Some(k) = attr_f32(global_content, "crs:Temperature") {
        p.temperature = ((k - 5500.0) / 55.0).clamp(-100.0, 100.0);
    }
    if let Some(v) = attr_f32(global_content, "crs:IncrementalTint") {
        p.tint = v.clamp(-100.0, 100.0);
    } else if let Some(v) = attr_f32(global_content, "crs:Tint") {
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
    if let Some(v) = attr_f32(global_content, "crs:Distortion") {
        p.effects.lens_distortion = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = attr_f32(global_content, "crs:VignetteAmount") {
        p.effects.lens_vignette = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = attr_f32(global_content, "crs:AutoLateralCA") {
        if v > 0.5 && p.effects.chromatic_fix < 1.0 {
            p.effects.chromatic_fix = 65.0;
        }
    }

    // Adobe Lightroom Classic Point Color (<crs:PointColors>)
    if let Some(pc_start) = content.find("<crs:PointColors>") {
        let rest = &content[pc_start + 17..];
        let pc_end = rest.find("</crs:PointColors>").unwrap_or(rest.len());
        let mut pc_cursor = &rest[..pc_end];
        let mut pc_idx = 0usize;
        while let Some(li) = pc_cursor.find("<rdf:li>") {
            let after = &pc_cursor[li + 8..];
            let Some(end) = after.find("</rdf:li>") else {
                break;
            };
            let nums: Vec<f32> = after[..end]
                .split(',')
                .filter_map(|t| t.trim().parse::<f32>().ok())
                .collect();
            if nums.len() >= 7 {
                // Adobe stores srcHue (0..1 or 0..360), srcSat (0..1), srcLum (0..1), shiftH (-1..1), shiftS (-1..1), shiftL (-1..1), range (0..1)
                let src_h = if nums[0] <= 1.0 {
                    nums[0] * 360.0
                } else {
                    nums[0]
                };
                let scale_shift = |v: f32| -> f32 {
                    if v.abs() <= 1.0 {
                        (v * 100.0).clamp(-100.0, 100.0)
                    } else {
                        v.clamp(-100.0, 100.0)
                    }
                };
                let scale_range = |v: f32| -> f32 {
                    if v <= 1.0 {
                        (v * 100.0).clamp(0.0, 100.0)
                    } else {
                        v.clamp(0.0, 100.0)
                    }
                };
                p.point_colors.push(PointColorSwatch {
                    id: format!("xmp-pc-{}", pc_idx + 1),
                    enabled: true,
                    src_hue: src_h.rem_euclid(360.0),
                    src_sat: nums[1].clamp(0.0, 1.0),
                    src_lum: nums[2].clamp(0.0, 1.0),
                    hue_shift: scale_shift(nums[3]),
                    sat_shift: scale_shift(nums[4]),
                    lum_shift: scale_shift(nums[5]),
                    range: scale_range(nums[6]),
                    hue_range: nums.get(7).copied().map(scale_range).unwrap_or(50.0),
                    sat_range: nums.get(8).copied().map(scale_range).unwrap_or(50.0),
                    lum_range: nums.get(9).copied().map(scale_range).unwrap_or(50.0),
                });
                pc_idx += 1;
            }
            pc_cursor = &after[end + 9..];
        }
    }

    // Adaptive / Local Masks (Lightroom PV15+ MaskGroupBasedCorrections)
    p.masks = extract_adaptive_masks(content);

    let name = extract_tag_text(global_content, "crs:Name")
        .or_else(|| extract_tag_text(content, "crs:Name"))
        .unwrap_or_else(|| fallback_name.to_string());
    let category = extract_tag_text(global_content, "crs:Group")
        .or_else(|| extract_tag_text(content, "crs:Group"))
        .unwrap_or_else(|| "Imported Lightroom XMP".to_string());
    let slug: String = name
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let unique_suffix = extract_xml_attr(global_content, "crs:UUID")
        .filter(|u| u.len() >= 8)
        .map(|u| u[..8].to_ascii_lowercase())
        .unwrap_or_else(|| short_fnv1a_hex(&format!("{category}/{name}/{fallback_name}")));

    Ok(PhotoPreset {
        id: format!("{source}:{slug}-{unique_suffix}"),
        name,
        category,
        description: if p.masks.is_empty() {
            format!("Imported Adobe Lightroom / Camera Raw XMP preset ({source}).")
        } else {
            format!(
                "Imported Adobe Lightroom Adaptive XMP preset ({} local mask(s)).",
                p.masks.len()
            )
        },
        tags: if p.masks.is_empty() {
            vec!["xmp".to_string(), "lightroom".to_string()]
        } else {
            vec![
                "xmp".to_string(),
                "lightroom".to_string(),
                "adaptive-mask".to_string(),
            ]
        },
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
    let mut preset = parse_xmp_preset(&content, fallback, source)?;
    // Wire embedded Adobe Camera Raw 3D RGBTable / HSV LookTable directly into T-Photo's 3D LUT engine!
    if (content.contains("crs:RGBTable=\"") || content.contains("crs:LookTable=\""))
        && content.contains("crs:Table_")
    {
        preset.params.lut_id = Some(format!("xmp-table:{}", path.display()));
        let amount = attr_f32(&content, "crs:LookAmount").unwrap_or(1.0);
        preset.params.lut_intensity = (amount * 100.0).clamp(0.0, 100.0);
        if !preset.tags.iter().any(|t| t == "adobe-3dlut") {
            preset.tags.push("adobe-3dlut".to_string());
        }
    }
    Ok(preset)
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
    if p.black_and_white {
        out.push_str(&format!("   crs:GrayMixerRed=\"{:+.0}\"\n", p.bw_mix.red));
        out.push_str(&format!(
            "   crs:GrayMixerOrange=\"{:+.0}\"\n",
            p.bw_mix.orange
        ));
        out.push_str(&format!(
            "   crs:GrayMixerYellow=\"{:+.0}\"\n",
            p.bw_mix.yellow
        ));
        out.push_str(&format!(
            "   crs:GrayMixerGreen=\"{:+.0}\"\n",
            p.bw_mix.green
        ));
        out.push_str(&format!("   crs:GrayMixerAqua=\"{:+.0}\"\n", p.bw_mix.aqua));
        out.push_str(&format!("   crs:GrayMixerBlue=\"{:+.0}\"\n", p.bw_mix.blue));
        out.push_str(&format!(
            "   crs:GrayMixerPurple=\"{:+.0}\"\n",
            p.bw_mix.purple
        ));
        out.push_str(&format!(
            "   crs:GrayMixerMagenta=\"{:+.0}\"\n",
            p.bw_mix.magenta
        ));
    }
    out.push_str(&format!(
        "   crs:ParametricShadows=\"{:+.0}\"\n",
        p.tone_curve.shadows
    ));
    out.push_str(&format!(
        "   crs:ParametricDarks=\"{:+.0}\"\n",
        p.tone_curve.darks
    ));
    out.push_str(&format!(
        "   crs:ParametricLights=\"{:+.0}\"\n",
        p.tone_curve.lights
    ));
    out.push_str(&format!(
        "   crs:ParametricHighlights=\"{:+.0}\"\n",
        p.tone_curve.highlights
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
        "   crs:SharpenDetail=\"{:.0}\"\n",
        p.detail.sharpen_detail
    ));
    out.push_str(&format!(
        "   crs:SharpenEdgeMasking=\"{:.0}\"\n",
        p.detail.sharpen_masking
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
        "   crs:PostCropVignetteMidpoint=\"{:.0}\"\n",
        p.effects.vignette_midpoint
    ));
    out.push_str(&format!(
        "   crs:PostCropVignetteRoundness=\"{:+.0}\"\n",
        p.effects.vignette_roundness
    ));
    out.push_str(&format!(
        "   crs:PostCropVignetteFeather=\"{:.0}\"\n",
        p.effects.vignette_feather
    ));
    out.push_str(&format!(
        "   crs:GrainAmount=\"{:.0}\"\n",
        p.effects.grain_amount
    ));
    out.push_str(&format!(
        "   crs:GrainSize=\"{:.0}\"\n",
        p.effects.grain_size
    ));
    out.push_str(&format!(
        "   crs:GrainFrequency=\"{:.0}\"\n",
        p.effects.grain_roughness
    ));
    if p.effects.lens_distortion.abs() > 1e-3 {
        out.push_str(&format!(
            "   crs:Distortion=\"{:+.0}\"\n",
            p.effects.lens_distortion
        ));
    }
    if p.effects.lens_vignette.abs() > 1e-3 {
        out.push_str(&format!(
            "   crs:VignetteAmount=\"{:+.0}\"\n",
            p.effects.lens_vignette
        ));
    }
    let safe_name = escape_xml(name);
    let safe_category = escape_xml(category);
    out.push_str("   crs:HasSettings=\"True\">\n");
    out.push_str(&format!("   <crs:Name><rdf:Alt><rdf:li xml:lang=\"x-default\">{safe_name}</rdf:li></rdf:Alt></crs:Name>\n"));
    out.push_str(&format!("   <crs:Group><rdf:Alt><rdf:li xml:lang=\"x-default\">{safe_category}</rdf:li></rdf:Alt></crs:Group>\n"));
    out.push_str(&fmt_curve("crs:ToneCurvePV2012", &p.tone_curve.rgb));
    out.push_str(&fmt_curve("crs:ToneCurvePV2012Red", &p.tone_curve.red));
    out.push_str(&fmt_curve("crs:ToneCurvePV2012Green", &p.tone_curve.green));
    out.push_str(&fmt_curve("crs:ToneCurvePV2012Blue", &p.tone_curve.blue));
    if !p.point_colors.is_empty() {
        out.push_str("   <crs:PointColors>\n    <rdf:Seq>\n");
        for sw in p.point_colors.iter().filter(|s| s.enabled) {
            out.push_str(&format!(
                "     <rdf:li>{:.4}, {:.4}, {:.4}, {:.4}, {:.4}, {:.4}, {:.4}, {:.4}, {:.4}, {:.4}</rdf:li>\n",
                sw.src_hue / 360.0,
                sw.src_sat,
                sw.src_lum,
                sw.hue_shift / 100.0,
                sw.sat_shift / 100.0,
                sw.lum_shift / 100.0,
                sw.range / 100.0,
                sw.hue_range / 100.0,
                sw.sat_range / 100.0,
                sw.lum_range / 100.0
            ));
        }
        out.push_str("    </rdf:Seq>\n   </crs:PointColors>\n");
    }
    if !p.masks.is_empty() {
        out.push_str("   <crs:MaskGroupBasedCorrections>\n    <rdf:Seq>\n");
        for (idx, m) in p.masks.iter().enumerate() {
            let safe_mname = escape_xml(&m.name);
            out.push_str("     <rdf:li>\n      <rdf:Description\n");
            out.push_str("       crs:What=\"Correction\"\n");
            out.push_str(&format!(
                "       crs:CorrectionAmount=\"{:.4}\"\n",
                (m.opacity / 100.0).clamp(0.0, 1.0)
            ));
            out.push_str(&format!(
                "       crs:CorrectionActive=\"{}\"\n",
                if m.enabled { "true" } else { "false" }
            ));
            out.push_str(&format!("       crs:CorrectionName=\"{safe_mname}\"\n"));
            out.push_str(&format!(
                "       crs:LocalExposure2012=\"{:.4}\"\n",
                (m.exposure / 4.0).clamp(-1.0, 1.0)
            ));
            out.push_str(&format!(
                "       crs:LocalContrast2012=\"{:.4}\"\n",
                (m.contrast / 100.0).clamp(-1.0, 1.0)
            ));
            out.push_str(&format!(
                "       crs:LocalHighlights2012=\"{:.4}\"\n",
                (m.highlights / 100.0).clamp(-1.0, 1.0)
            ));
            out.push_str(&format!(
                "       crs:LocalShadows2012=\"{:.4}\"\n",
                (m.shadows / 100.0).clamp(-1.0, 1.0)
            ));
            out.push_str(&format!(
                "       crs:LocalTemperature=\"{:.4}\"\n",
                (m.temp / 100.0).clamp(-1.0, 1.0)
            ));
            out.push_str(&format!(
                "       crs:LocalTint=\"{:.4}\"\n",
                (m.tint / 100.0).clamp(-1.0, 1.0)
            ));
            out.push_str(&format!(
                "       crs:LocalSaturation=\"{:.4}\"\n",
                (m.saturation / 100.0).clamp(-1.0, 1.0)
            ));
            out.push_str(&format!(
                "       crs:LocalClarity2012=\"{:.4}\"\n",
                (m.clarity / 100.0).clamp(-1.0, 1.0)
            ));
            out.push_str(&format!(
                "       crs:LocalDehaze=\"{:.4}\"\n",
                (m.dehaze / 100.0).clamp(-1.0, 1.0)
            ));
            out.push_str(&format!(
                "       crs:LocalSharpness=\"{:.4}\">\n",
                (m.sharpness / 100.0).clamp(-1.0, 1.0)
            ));
            out.push_str("       <crs:CorrectionMasks>\n        <rdf:Seq>\n         <rdf:li\n");
            let inv = if m.inverted { "true" } else { "false" };
            match m.shape {
                MaskShape::LinearGradient {
                    start_x,
                    start_y,
                    end_x,
                    end_y,
                } => {
                    out.push_str("          crs:What=\"Mask/Gradient\"\n");
                    out.push_str(&format!(
                        "          crs:MaskActive=\"true\" crs:MaskName=\"Linear {}\" crs:MaskInverted=\"{inv}\"\n",
                        idx + 1
                    ));
                    out.push_str(&format!(
                        "          crs:FullX=\"{start_x:.4}\" crs:FullY=\"{start_y:.4}\" crs:ZeroX=\"{end_x:.4}\" crs:ZeroY=\"{end_y:.4}\"/>\n"
                    ));
                }
                MaskShape::RadialGradient {
                    center_x,
                    center_y,
                    radius_x,
                    radius_y,
                    feather,
                } => {
                    let left = (center_x - radius_x).clamp(0.0, 1.0);
                    let right = (center_x + radius_x).clamp(0.0, 1.0);
                    let top = (center_y - radius_y).clamp(0.0, 1.0);
                    let bottom = (center_y + radius_y).clamp(0.0, 1.0);
                    out.push_str("          crs:What=\"Mask/CircularGradient\"\n");
                    out.push_str(&format!(
                        "          crs:MaskActive=\"true\" crs:MaskName=\"Radial {}\" crs:MaskInverted=\"{inv}\"\n",
                        idx + 1
                    ));
                    out.push_str(&format!(
                        "          crs:Left=\"{left:.4}\" crs:Right=\"{right:.4}\" crs:Top=\"{top:.4}\" crs:Bottom=\"{bottom:.4}\" crs:Feather=\"{feather:.1}\"/>\n"
                    ));
                }
                MaskShape::SkyAuto { .. } => {
                    out.push_str("          crs:What=\"Mask/Image\"\n");
                    out.push_str(&format!(
                        "          crs:MaskActive=\"true\" crs:MaskName=\"Sky\" crs:MaskSubType=\"2\" crs:MaskInverted=\"{inv}\"/>\n"
                    ));
                }
                MaskShape::SubjectRadial { .. } => {
                    out.push_str("          crs:What=\"Mask/Image\"\n");
                    out.push_str(&format!(
                        "          crs:MaskActive=\"true\" crs:MaskName=\"Subject\" crs:MaskSubType=\"1\" crs:MaskInverted=\"{inv}\"/>\n"
                    ));
                }
                MaskShape::LuminanceRange { .. } | MaskShape::ColorRange { .. } => {
                    out.push_str("          crs:What=\"Mask/RangeMask\"\n");
                    out.push_str(&format!(
                        "          crs:MaskActive=\"true\" crs:MaskName=\"Range {}\" crs:MaskInverted=\"{inv}\"/>\n",
                        idx + 1
                    ));
                }
                MaskShape::RasterMask { .. } => {
                    out.push_str("          crs:What=\"Mask/Image\"\n");
                    out.push_str(&format!(
                        "          crs:MaskActive=\"true\" crs:MaskName=\"AI Raster {}\" crs:MaskSubType=\"1\" crs:MaskInverted=\"{inv}\"/>\n",
                        idx + 1
                    ));
                }
                MaskShape::BrushStrokes { .. } => {
                    out.push_str("          crs:What=\"Mask/Paint\"\n");
                    out.push_str(&format!(
                        "          crs:MaskActive=\"true\" crs:MaskName=\"Brush {}\" crs:MaskInverted=\"{inv}\"/>\n",
                        idx + 1
                    ));
                }
            }
            out.push_str("        </rdf:Seq>\n       </crs:CorrectionMasks>\n      </rdf:Description>\n     </rdf:li>\n");
        }
        out.push_str("    </rdf:Seq>\n   </crs:MaskGroupBasedCorrections>\n");
    }
    out.push_str("  </rdf:Description>\n </rdf:RDF>\n</x:xmpmeta>\n");
    out
}
