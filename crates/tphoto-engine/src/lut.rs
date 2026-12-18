// language: Rust, file: crates/tphoto-engine/src/lut.rs, target: macOS aarch64
use crate::error::{EngineError, Result};
use crate::params::DevelopParams;
use crate::pipeline::evaluate_pixel_color_grade;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

/// Standard 3D Color Lookup Table (Cube format, size^3 RGB entries in 0.0..=1.0).
#[derive(Debug, Clone)]
pub struct Lut3D {
    pub title: String,
    pub size: usize,
    /// Flat array of length size * size * size, indexed as `b * size * size + g * size + r`.
    pub data: Vec<[f32; 3]>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuiltinLutInfo {
    pub id: String,
    pub name: String,
    pub category: String,
    pub description: String,
}

impl Lut3D {
    pub fn identity(size: usize, title: impl Into<String>) -> Self {
        let mut data = Vec::with_capacity(size * size * size);
        let denom = (size.saturating_sub(1)).max(1) as f32;
        for b in 0..size {
            for g in 0..size {
                for r in 0..size {
                    data.push([r as f32 / denom, g as f32 / denom, b as f32 / denom]);
                }
            }
        }
        Self {
            title: title.into(),
            size,
            data,
        }
    }

    /// Parse an Adobe/Resolve `.cube` 3D LUT from text.
    pub fn from_cube_str(content: &str, fallback_title: &str) -> Result<Self> {
        let mut title = fallback_title.to_string();
        let mut size: Option<usize> = None;
        let mut data: Vec<[f32; 3]> = Vec::new();
        let mut domain_min = [0.0f32; 3];
        let mut domain_max = [1.0f32; 3];

        for raw_line in content.lines() {
            let line = raw_line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            if let Some(rest) = line.strip_prefix("TITLE") {
                title = rest.trim().trim_matches('"').to_string();
                continue;
            }
            if let Some(rest) = line.strip_prefix("LUT_3D_SIZE") {
                let parsed = rest
                    .trim()
                    .parse::<usize>()
                    .map_err(|_| EngineError::InvalidLut(format!("Invalid LUT_3D_SIZE: {rest}")))?;
                if !(2..=129).contains(&parsed) {
                    return Err(EngineError::InvalidLut(format!(
                        "Unsupported LUT_3D_SIZE: {parsed}"
                    )));
                }
                size = Some(parsed);
                continue;
            }
            if let Some(rest) = line.strip_prefix("DOMAIN_MIN") {
                let nums: Vec<f32> = rest
                    .split_whitespace()
                    .filter_map(|t| t.parse::<f32>().ok())
                    .collect();
                if nums.len() == 3 {
                    domain_min = [nums[0], nums[1], nums[2]];
                }
                continue;
            }
            if let Some(rest) = line.strip_prefix("DOMAIN_MAX") {
                let nums: Vec<f32> = rest
                    .split_whitespace()
                    .filter_map(|t| t.parse::<f32>().ok())
                    .collect();
                if nums.len() == 3 {
                    domain_max = [nums[0], nums[1], nums[2]];
                }
                continue;
            }
            if line.starts_with("LUT_1D_SIZE") {
                return Err(EngineError::InvalidLut(
                    "1D LUTs are not supported as 3D LUTs; supply LUT_3D_SIZE".to_string(),
                ));
            }
            let mut parts = line.split_whitespace();
            if let (Some(rs), Some(gs), Some(bs)) = (parts.next(), parts.next(), parts.next()) {
                if let (Ok(r), Ok(g), Ok(b)) =
                    (rs.parse::<f32>(), gs.parse::<f32>(), bs.parse::<f32>())
                {
                    let norm = |v: f32, lo: f32, hi: f32| -> f32 {
                        let span = (hi - lo).max(1e-5);
                        ((v - lo) / span).clamp(0.0, 1.0)
                    };
                    data.push([
                        norm(r, domain_min[0], domain_max[0]),
                        norm(g, domain_min[1], domain_max[1]),
                        norm(b, domain_min[2], domain_max[2]),
                    ]);
                }
            }
        }

        let size = size.ok_or_else(|| {
            EngineError::InvalidLut("Missing LUT_3D_SIZE header in .cube file".to_string())
        })?;
        let expected = size * size * size;
        if data.len() != expected {
            return Err(EngineError::InvalidLut(format!(
                "Expected {expected} RGB entries for size {size}, found {}",
                data.len()
            )));
        }

        Ok(Self { title, size, data })
    }

    /// Parse an Autodesk/Photoshop `.3dl` 3D LUT file.
    pub fn from_3dl_str(content: &str, fallback_title: &str) -> Result<Self> {
        let mut raw_triplets: Vec<[f32; 3]> = Vec::new();
        let mut max_val = 4095.0f32;

        for raw_line in content.lines() {
            let line = raw_line.split('#').next().unwrap_or("").trim();
            if line.is_empty() || line.starts_with("3DMESH") || line.starts_with("Mesh") {
                continue;
            }
            let nums: Vec<f32> = line
                .split_whitespace()
                .filter_map(|t| t.parse::<f32>().ok())
                .collect();
            if nums.len() > 3 {
                // Shaper header row (e.g. 0 64 128 ... 1023)
                if let Some(&last) = nums.last() {
                    if last > 1024.0 {
                        max_val = 4095.0;
                    } else if last > 256.0 {
                        max_val = 1023.0;
                    }
                }
                continue;
            }
            if nums.len() == 3 {
                raw_triplets.push([nums[0], nums[1], nums[2]]);
            }
        }

        let count = raw_triplets.len();
        let size = (count as f64).cbrt().round() as usize;
        if size < 2 || size * size * size != count {
            return Err(EngineError::InvalidLut(format!(
                "Invalid .3dl triplet count: {count}"
            )));
        }

        let observed_max = raw_triplets
            .iter()
            .flat_map(|t| t.iter().copied())
            .fold(0.0f32, f32::max);
        let scale = if observed_max > 4096.0 {
            65535.0
        } else if observed_max > 1024.0 {
            4095.0
        } else if observed_max > 1.5 {
            max_val.max(1023.0)
        } else {
            1.0
        };

        // .3dl ordering has blue fastest (r outer, g middle, b inner) -> transpose to .cube order (r fastest)
        let mut data = vec![[0.0f32; 3]; count];
        for r in 0..size {
            for g in 0..size {
                for b in 0..size {
                    let src = r * size * size + g * size + b;
                    let dst = b * size * size + g * size + r;
                    let t = raw_triplets[src];
                    data[dst] = [
                        (t[0] / scale).clamp(0.0, 1.0),
                        (t[1] / scale).clamp(0.0, 1.0),
                        (t[2] / scale).clamp(0.0, 1.0),
                    ];
                }
            }
        }

        Ok(Self {
            title: fallback_title.to_string(),
            size,
            data,
        })
    }

    /// Parse an Adobe Photoshop / SpeedGrade `.look` XML 3D LUT file (`<LUT><size>` + little-endian hex `f32` `<data>`).
    pub fn from_look_str(content: &str, fallback_title: &str) -> Result<Self> {
        fn extract_xml_body<'a>(haystack: &'a str, tag: &str) -> Option<&'a str> {
            let open = format!("<{tag}>");
            let close = format!("</{tag}>");
            let s = haystack.find(&open)? + open.len();
            let e = haystack[s..].find(&close)? + s;
            Some(&haystack[s..e])
        }

        fn hex_nibble(b: u8) -> Option<u8> {
            match b {
                b'0'..=b'9' => Some(b - b'0'),
                b'a'..=b'f' => Some(b - b'a' + 10),
                b'A'..=b'F' => Some(b - b'A' + 10),
                _ => None,
            }
        }

        let mut cursor = content;
        let mut last_err: Option<String> = None;

        while let Some(lut_pos) = cursor.find("<LUT>") {
            let after = &cursor[lut_pos + 5..];
            let Some(end_pos) = after.find("</LUT>") else {
                break;
            };
            let block = &after[..end_pos];
            cursor = &after[end_pos + 6..];

            let Some(raw_size) = extract_xml_body(block, "size") else {
                last_err = Some("Missing <size> inside <LUT> block".to_string());
                continue;
            };
            let size_clean = raw_size.trim().trim_matches('"').trim_matches('\'');
            let Ok(size) = size_clean.parse::<usize>() else {
                last_err = Some(format!("Invalid .look <size>: {size_clean}"));
                continue;
            };
            if !(2..=129).contains(&size) {
                last_err = Some(format!("Unsupported .look LUT size: {size}"));
                continue;
            }

            let Some(raw_data) = extract_xml_body(block, "data") else {
                last_err = Some("Missing <data> inside <LUT> block".to_string());
                continue;
            };

            let hex_bytes: Vec<u8> = raw_data.bytes().filter(|b| b.is_ascii_hexdigit()).collect();
            let expected_floats = size * size * size * 3;
            let expected_hex = expected_floats * 8;

            if hex_bytes.len() < expected_hex || !hex_bytes.len().is_multiple_of(8) {
                last_err = Some(format!(
                    "Unexpected .look hex length: {} bytes (expected {} for size {})",
                    hex_bytes.len(),
                    expected_hex,
                    size
                ));
                continue;
            }

            let mut floats = Vec::with_capacity(expected_floats);
            let mut valid = true;
            for chunk in hex_bytes[..expected_hex].as_chunks::<8>().0 {
                let mut le = [0u8; 4];
                for i in 0..4 {
                    let Some(hi) = hex_nibble(chunk[i * 2]) else {
                        valid = false;
                        break;
                    };
                    let Some(lo) = hex_nibble(chunk[i * 2 + 1]) else {
                        valid = false;
                        break;
                    };
                    le[i] = (hi << 4) | lo;
                }
                if !valid {
                    break;
                }
                let val = f32::from_le_bytes(le);
                floats.push(if val.is_finite() { val } else { 0.0 });
            }

            if !valid || floats.len() != expected_floats {
                last_err = Some("Failed decoding little-endian f32 values from .look".to_string());
                continue;
            }

            let mut raw_data = Vec::with_capacity(size * size * size);
            let mut has_out_of_range = false;
            for rgb in floats.as_chunks::<3>().0 {
                if rgb.iter().any(|&v| !(0.0..=1.0).contains(&v)) {
                    has_out_of_range = true;
                }
                raw_data.push(*rgb);
            }

            // Adobe SpeedGrade/Photoshop .look LUTs (e.g. Bleach Bypass up to 3.74, Crisp_Warm down to -0.17)
            // store coarse 8x8x8/16x16x16 unclamped scene-referred vertices. Resampling via unclamped f32
            // trilinear interpolation onto a 33x33x33 grid before clamping to 0..=1 prevents 50+/255 highlight/shadow
            // slope distortion in both Rust CPU and WebGL2 RGB8 3D textures.
            if has_out_of_range {
                let raw_lut = Self {
                    title: fallback_title.to_string(),
                    size,
                    data: raw_data,
                };
                let target_size = 33usize;
                let denom = (target_size - 1) as f32;
                let mut resampled = Vec::with_capacity(target_size * target_size * target_size);
                for b in 0..target_size {
                    for g in 0..target_size {
                        for r in 0..target_size {
                            let (sr, sg, sb) = raw_lut.sample(
                                r as f32 / denom,
                                g as f32 / denom,
                                b as f32 / denom,
                            );
                            resampled.push([
                                sr.clamp(0.0, 1.0),
                                sg.clamp(0.0, 1.0),
                                sb.clamp(0.0, 1.0),
                            ]);
                        }
                    }
                }
                return Ok(Self {
                    title: fallback_title.to_string(),
                    size: target_size,
                    data: resampled,
                });
            }

            return Ok(Self {
                title: fallback_title.to_string(),
                size,
                data: raw_data,
            });
        }

        Err(EngineError::InvalidLut(last_err.unwrap_or_else(|| {
            "No valid <LUT> block found in .look file".to_string()
        })))
    }

    pub fn from_file(path: &Path) -> Result<Self> {
        let content = fs::read_to_string(path)?;
        let title = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Imported LUT");
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        if ext == "3dl" {
            Self::from_3dl_str(&content, title)
        } else if ext == "look" {
            Self::from_look_str(&content, title)
        } else {
            Self::from_cube_str(&content, title)
        }
    }

    /// Export this 3D LUT to standard `.cube` format (compatible with Photoshop, Lightroom, Premiere, DaVinci, CapCut).
    pub fn to_cube_string(&self) -> String {
        let mut out = String::with_capacity(self.data.len() * 28 + 128);
        out.push_str("# Created by T-Photo Pro Rust Engine\n");
        out.push_str(&format!("TITLE \"{}\"\n", self.title.replace('"', "")));
        out.push_str(&format!("LUT_3D_SIZE {}\n", self.size));
        out.push_str("DOMAIN_MIN 0.0 0.0 0.0\n");
        out.push_str("DOMAIN_MAX 1.0 1.0 1.0\n");
        for rgb in &self.data {
            out.push_str(&format!("{:.6} {:.6} {:.6}\n", rgb[0], rgb[1], rgb[2]));
        }
        out
    }

    /// Bake ANY T-Photo `DevelopParams` color grade into a standard 33×33×33 `.cube` 3D LUT!
    pub fn bake_from_params(params: &DevelopParams, title: impl Into<String>, size: usize) -> Self {
        let size = size.clamp(9, 65);
        let denom = (size - 1) as f32;
        let compiled_curve = crate::color::CompiledToneCurve::compile(&params.tone_curve);
        let mut data = Vec::with_capacity(size * size * size);
        for b in 0..size {
            for g in 0..size {
                for r in 0..size {
                    let (or, og, ob) = evaluate_pixel_color_grade(
                        r as f32 / denom,
                        g as f32 / denom,
                        b as f32 / denom,
                        params,
                        &compiled_curve,
                        None,
                    );
                    data.push([or, og, ob]);
                }
            }
        }
        Self {
            title: title.into(),
            size,
            data,
        }
    }

    /// High-precision trilinear sample.
    #[inline]
    pub fn sample(&self, r: f32, g: f32, b: f32) -> (f32, f32, f32) {
        let max_idx = (self.size - 1) as f32;
        let rx = r.clamp(0.0, 1.0) * max_idx;
        let gx = g.clamp(0.0, 1.0) * max_idx;
        let bx = b.clamp(0.0, 1.0) * max_idx;

        let r0 = (rx.floor() as usize).min(self.size - 1);
        let g0 = (gx.floor() as usize).min(self.size - 1);
        let b0 = (bx.floor() as usize).min(self.size - 1);
        let r1 = (r0 + 1).min(self.size - 1);
        let g1 = (g0 + 1).min(self.size - 1);
        let b1 = (b0 + 1).min(self.size - 1);

        let fr = rx - r0 as f32;
        let fg = gx - g0 as f32;
        let fb = bx - b0 as f32;

        let at = |ri: usize, gi: usize, bi: usize| -> [f32; 3] {
            self.data[bi * self.size * self.size + gi * self.size + ri]
        };

        let c000 = at(r0, g0, b0);
        let c100 = at(r1, g0, b0);
        let c010 = at(r0, g1, b0);
        let c110 = at(r1, g1, b0);
        let c001 = at(r0, g0, b1);
        let c101 = at(r1, g0, b1);
        let c011 = at(r0, g1, b1);
        let c111 = at(r1, g1, b1);

        let lerp = |a: [f32; 3], b: [f32; 3], t: f32| -> [f32; 3] {
            [
                a[0] + (b[0] - a[0]) * t,
                a[1] + (b[1] - a[1]) * t,
                a[2] + (b[2] - a[2]) * t,
            ]
        };

        let c00 = lerp(c000, c100, fr);
        let c10 = lerp(c010, c110, fr);
        let c01 = lerp(c001, c101, fr);
        let c11 = lerp(c011, c111, fr);
        let c0 = lerp(c00, c10, fg);
        let c1 = lerp(c01, c11, fg);
        let out = lerp(c0, c1, fb);
        (out[0], out[1], out[2])
    }
}

/// Metadata list of all 12 built-in procedural studio 3D LUTs.
pub fn builtin_luts() -> Vec<BuiltinLutInfo> {
    vec![
        BuiltinLutInfo {
            id: "lut:kodak-2383".into(),
            name: "Kodak 2383 Cinema Print".into(),
            category: "Cinema Film".into(),
            description: "Classic theatrical film print curve with cool cyan-teal shadows and golden skin highlights.".into(),
        },
        BuiltinLutInfo {
            id: "lut:fuji-eterna-250d".into(),
            name: "Fuji Eterna 250D".into(),
            category: "Cinema Film".into(),
            description: "Soft cinema film highlight roll-off, muted botanical greens, creamy midtones.".into(),
        },
        BuiltinLutInfo {
            id: "lut:cinestill-800t".into(),
            name: "CineStill 800T Night".into(),
            category: "Cinema Film".into(),
            description: "Tungsten-balanced cinema stock with cool shadows and warm neon highlights.".into(),
        },
        BuiltinLutInfo {
            id: "lut:bleach-bypass".into(),
            name: "Silver Bleach Bypass".into(),
            category: "Editorial".into(),
            description: "High-contrast desaturated silver-retention cinema look with crisp metallic micro-tones.".into(),
        },
        BuiltinLutInfo {
            id: "lut:teal-orange-pro".into(),
            name: "Blockbuster Teal & Orange".into(),
            category: "Cinema Film".into(),
            description: "Clean skin-preserving teal shadow separation with punchy warm amber highlights.".into(),
        },
        BuiltinLutInfo {
            id: "lut:golden-hour".into(),
            name: "Golden Hour Glow".into(),
            category: "Warm & Travel".into(),
            description: "Sunset amber wash with velvety rolled highlights and gentle warm shadow lift.".into(),
        },
        BuiltinLutInfo {
            id: "lut:nordic-mist".into(),
            name: "Nordic Cold Matte".into(),
            category: "Moody".into(),
            description: "Cool slate blues, desaturated olive foliage, soft matte lifted blacks.".into(),
        },
        BuiltinLutInfo {
            id: "lut:leica-mono".into(),
            name: "Leica Monochrom Deep".into(),
            category: "Black & White".into(),
            description: "Rich tonal range silver monochrome with luminous skin and dramatic deep blacks.".into(),
        },
        BuiltinLutInfo {
            id: "lut:tokyo-pastel".into(),
            name: "Tokyo Airy Pastel".into(),
            category: "Asian Film".into(),
            description: "Clean Japanese film look with airy cyan skies, pastel peach skin, soft shadow lift.".into(),
        },
        BuiltinLutInfo {
            id: "lut:vintage-70s".into(),
            name: "Vintage 1974 Kodak".into(),
            category: "Vintage".into(),
            description: "Nostalgic warm ochre highlights, gentle green-tinted shadows, soft analog fade.".into(),
        },
        BuiltinLutInfo {
            id: "lut:cyber-neon".into(),
            name: "Saigon Cyber Neon".into(),
            category: "Night Street".into(),
            description: "Deep indigo night shadows with vivid electric cyan and coral-magenta street highlights.".into(),
        },
        BuiltinLutInfo {
            id: "lut:commercial-crisp".into(),
            name: "Studio Commercial Crisp".into(),
            category: "Commercial".into(),
            description: "Color-accurate crisp S-curve contrast with pure whites and rich controlled primaries.".into(),
        },
    ]
}

/// Resolve a built-in LUT id (`lut:...`) or filesystem path to `.cube` / `.3dl`.
pub fn resolve_lut(lut_id: &str) -> Result<Lut3D> {
    if let Some(builtin) = generate_builtin_lut(lut_id, 17) {
        return Ok(builtin);
    }
    Lut3D::from_file(Path::new(lut_id))
}

/// Procedurally synthesize one of the 12 studio 3D LUTs with crisp color science.
pub fn generate_builtin_lut(id: &str, size: usize) -> Option<Lut3D> {
    let mut params = DevelopParams::default();
    let title = match id {
        "lut:kodak-2383" => {
            params.contrast = 20.0;
            params.highlights = -18.0;
            params.shadows = 10.0;
            params.blacks = -10.0;
            params.vibrance = 14.0;
            params.color_grading.shadows = crate::params::ColorWheel::new(202.0, 22.0, -4.0);
            params.color_grading.highlights = crate::params::ColorWheel::new(40.0, 18.0, 2.0);
            params.calibration.blue_hue = -28.0;
            params.calibration.blue_saturation = 18.0;
            params.calibration.red_hue = 12.0;
            "Kodak 2383 Cinema Print"
        }
        "lut:fuji-eterna-250d" => {
            params.contrast = -8.0;
            params.highlights = -25.0;
            params.shadows = 18.0;
            params.saturation = -14.0;
            params.vibrance = 10.0;
            params.hsl.hue.green = 16.0;
            params.hsl.saturation.green = -28.0;
            params.color_grading.shadows = crate::params::ColorWheel::new(178.0, 14.0, 4.0);
            params.color_grading.highlights = crate::params::ColorWheel::new(48.0, 10.0, 0.0);
            "Fuji Eterna 250D"
        }
        "lut:cinestill-800t" => {
            params.temperature = -18.0;
            params.tint = 6.0;
            params.contrast = 16.0;
            params.highlights = -12.0;
            params.shadows = 14.0;
            params.color_grading.shadows = crate::params::ColorWheel::new(196.0, 26.0, 0.0);
            params.color_grading.highlights = crate::params::ColorWheel::new(22.0, 22.0, 4.0);
            params.calibration.blue_hue = -22.0;
            "CineStill 800T Night"
        }
        "lut:bleach-bypass" => {
            params.contrast = 38.0;
            params.saturation = -48.0;
            params.highlights = -14.0;
            params.blacks = -18.0;
            params.color_grading.shadows = crate::params::ColorWheel::new(210.0, 12.0, -6.0);
            "Silver Bleach Bypass"
        }
        "lut:teal-orange-pro" => {
            params.contrast = 22.0;
            params.vibrance = 16.0;
            params.hsl.hue.yellow = -24.0;
            params.hsl.hue.green = -35.0;
            params.hsl.hue.blue = -18.0;
            params.hsl.saturation.green = -35.0;
            params.calibration.blue_hue = -48.0;
            params.calibration.blue_saturation = 24.0;
            params.calibration.red_hue = 18.0;
            params.color_grading.shadows = crate::params::ColorWheel::new(198.0, 20.0, 0.0);
            params.color_grading.highlights = crate::params::ColorWheel::new(34.0, 16.0, 0.0);
            "Blockbuster Teal & Orange"
        }
        "lut:golden-hour" => {
            params.temperature = 22.0;
            params.tint = 6.0;
            params.highlights = -22.0;
            params.shadows = 18.0;
            params.vibrance = 18.0;
            params.color_grading.highlights = crate::params::ColorWheel::new(38.0, 26.0, 4.0);
            params.color_grading.shadows = crate::params::ColorWheel::new(28.0, 10.0, 4.0);
            "Golden Hour Glow"
        }
        "lut:nordic-mist" => {
            params.temperature = -14.0;
            params.contrast = 8.0;
            params.saturation = -24.0;
            params.blacks = 14.0;
            params.hsl.saturation.green = -42.0;
            params.hsl.saturation.yellow = -36.0;
            params.color_grading.shadows = crate::params::ColorWheel::new(215.0, 18.0, 6.0);
            "Nordic Cold Matte"
        }
        "lut:leica-mono" => {
            params.black_and_white = true;
            params.contrast = 28.0;
            params.whites = 14.0;
            params.blacks = -16.0;
            params.bw_mix.red = 18.0;
            params.bw_mix.orange = 24.0;
            params.bw_mix.blue = -26.0;
            "Leica Monochrom Deep"
        }
        "lut:tokyo-pastel" => {
            params.exposure = 0.25;
            params.temperature = -6.0;
            params.contrast = -10.0;
            params.highlights = -20.0;
            params.shadows = 26.0;
            params.vibrance = 14.0;
            params.hsl.hue.blue = -16.0;
            params.hsl.luminance.orange = 14.0;
            params.hsl.luminance.blue = 18.0;
            params.color_grading.shadows = crate::params::ColorWheel::new(195.0, 12.0, 6.0);
            "Tokyo Airy Pastel"
        }
        "lut:vintage-70s" => {
            params.temperature = 16.0;
            params.contrast = -6.0;
            params.blacks = 16.0;
            params.saturation = -12.0;
            params.color_grading.shadows = crate::params::ColorWheel::new(145.0, 16.0, 6.0);
            params.color_grading.highlights = crate::params::ColorWheel::new(45.0, 22.0, -2.0);
            "Vintage 1974 Kodak"
        }
        "lut:cyber-neon" => {
            params.temperature = -12.0;
            params.tint = 16.0;
            params.contrast = 24.0;
            params.vibrance = 28.0;
            params.hsl.hue.blue = -18.0;
            params.hsl.saturation.aqua = 32.0;
            params.hsl.saturation.magenta = 30.0;
            params.color_grading.shadows = crate::params::ColorWheel::new(235.0, 28.0, -6.0);
            params.color_grading.highlights = crate::params::ColorWheel::new(330.0, 18.0, 4.0);
            "Saigon Cyber Neon"
        }
        "lut:commercial-crisp" => {
            params.contrast = 18.0;
            params.highlights = -10.0;
            params.shadows = 12.0;
            params.whites = 10.0;
            params.blacks = -8.0;
            params.vibrance = 14.0;
            "Studio Commercial Crisp"
        }
        _ => return None,
    };

    Some(Lut3D::bake_from_params(&params, title, size))
}
