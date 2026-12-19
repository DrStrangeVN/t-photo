// language: Rust, file: crates/tphoto-engine/src/io.rs, target: macOS aarch64
use crate::error::{EngineError, Result};
use base64::Engine;
use image::{codecs::jpeg::JpegEncoder, DynamicImage, ImageFormat, RgbImage};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{BufReader, Cursor};
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ExifMetadata {
    pub camera_make: Option<String>,
    pub camera_model: Option<String>,
    pub lens_model: Option<String>,
    pub focal_length: Option<String>,
    pub aperture: Option<String>,
    pub shutter_speed: Option<String>,
    pub iso: Option<String>,
    pub date_taken: Option<String>,
    pub width: u32,
    pub height: u32,
    pub file_size_bytes: u64,
    pub format_label: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExportFormat {
    Jpeg,
    Png,
    Webp,
    Tiff,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportOptions {
    pub format: ExportFormat,
    pub quality: u8, // 1..=100 for JPEG
    pub max_edge: Option<u32>,
    pub upscale_2x: bool,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            format: ExportFormat::Jpeg,
            quality: 94,
            max_edge: None,
            upscale_2x: false,
        }
    }
}

/// Supported image & camera RAW file extensions.
pub fn is_supported_photo_path(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    matches!(
        ext.as_str(),
        "jpg"
            | "jpeg"
            | "png"
            | "webp"
            | "tif"
            | "tiff"
            | "bmp"
            | "gif"
            | "heic"
            | "heif"
            | "avif"
            | "dng"
            | "cr2"
            | "cr3"
            | "nef"
            | "arw"
            | "raf"
            | "orf"
            | "rw2"
            | "pef"
            | "srw"
    )
}

/// Read EXIF Orientation tag (1..=8), returning 1 if absent or unreadable.
fn read_exif_orientation(path: &Path) -> u32 {
    let Ok(file) = File::open(path) else {
        return 1;
    };
    let mut reader = BufReader::new(file);
    let Ok(exif) = exif::Reader::new().read_from_container(&mut reader) else {
        return 1;
    };
    exif.get_field(exif::Tag::Orientation, exif::In::PRIMARY)
        .and_then(|f| f.value.get_uint(0))
        .unwrap_or(1)
}

/// Apply standard EXIF Orientation (1..=8) so portrait camera/phone photos load upright.
fn apply_exif_orientation(img: RgbImage, orientation: u32) -> RgbImage {
    match orientation {
        2 => image::imageops::flip_horizontal(&img),
        3 => image::imageops::rotate180(&img),
        4 => image::imageops::flip_vertical(&img),
        5 => image::imageops::flip_horizontal(&image::imageops::rotate270(&img)),
        6 => image::imageops::rotate90(&img),
        7 => image::imageops::flip_horizontal(&image::imageops::rotate90(&img)),
        8 => image::imageops::rotate270(&img),
        _ => img,
    }
}

/// Fast header-only dimension probe with EXIF orientation swap (zero full-pixel decode).
pub fn probe_image_dimensions(path: &Path) -> Option<(u32, u32)> {
    if let Ok((w, h)) = image::image_dimensions(path) {
        let orient = read_exif_orientation(path);
        return if matches!(orient, 5..=8) {
            Some((h, w))
        } else {
            Some((w, h))
        };
    }

    #[cfg(target_os = "macos")]
    {
        if let Ok(out) = Command::new("/usr/bin/sips")
            .args(["-g", "pixelWidth", "-g", "pixelHeight"])
            .arg(path)
            .output()
        {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout);
                let mut w = None;
                let mut h = None;
                for line in text.lines() {
                    let trimmed = line.trim();
                    if let Some(val) = trimmed.strip_prefix("pixelWidth:") {
                        w = val.trim().parse::<u32>().ok();
                    } else if let Some(val) = trimmed.strip_prefix("pixelHeight:") {
                        h = val.trim().parse::<u32>().ok();
                    }
                }
                if let (Some(width), Some(height)) = (w, h) {
                    if width > 0 && height > 0 {
                        return Some((width, height));
                    }
                }
            }
        }
    }

    None
}

/// Load any standard image OR macOS Camera RAW / HEIC / AVIF via Apple ImageIO (`sips`) fallback.
pub fn load_image(path: &Path) -> Result<RgbImage> {
    if let Ok(dyn_img) = image::open(path) {
        let orient = read_exif_orientation(path);
        return Ok(apply_exif_orientation(dyn_img.to_rgb8(), orient));
    }

    // macOS native ImageIO / CoreGraphics RAW & HEIC fallback via `sips`
    #[cfg(target_os = "macos")]
    {
        let tmp_name = format!(
            "tphoto_decode_{}_{}.png",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        let tmp_path = std::env::temp_dir().join(tmp_name);
        let status = Command::new("/usr/bin/sips")
            .args(["-s", "format", "png"])
            .arg(path)
            .args(["--out"])
            .arg(&tmp_path)
            .output();

        if let Ok(out) = status {
            if out.status.success() && tmp_path.exists() {
                let decoded = image::open(&tmp_path).map(|d| d.to_rgb8());
                let _ = std::fs::remove_file(&tmp_path);
                if let Ok(img) = decoded {
                    return Ok(img);
                }
            }
        }
        let _ = std::fs::remove_file(&tmp_path);
    }

    Err(EngineError::UnsupportedFormat {
        path: path.display().to_string(),
        detail: "Failed to decode with native Rust image decoder and macOS ImageIO".to_string(),
    })
}

/// Read EXIF camera metadata without decoding full pixel buffers.
pub fn read_exif(path: &Path, width: u32, height: u32) -> ExifMetadata {
    let file_size_bytes = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let format_label = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_uppercase())
        .unwrap_or_else(|| "IMG".to_string());

    let mut meta = ExifMetadata {
        width,
        height,
        file_size_bytes,
        format_label,
        ..ExifMetadata::default()
    };

    if let Ok(file) = File::open(path) {
        let mut reader = BufReader::new(file);
        if let Ok(exif) = exif::Reader::new().read_from_container(&mut reader) {
            let get = |tag: exif::Tag| -> Option<String> {
                exif.get_field(tag, exif::In::PRIMARY).map(|f| {
                    f.display_value()
                        .with_unit(&exif)
                        .to_string()
                        .trim_matches('"')
                        .to_string()
                })
            };
            meta.camera_make = get(exif::Tag::Make);
            meta.camera_model = get(exif::Tag::Model);
            meta.lens_model = get(exif::Tag::LensModel);
            meta.focal_length = get(exif::Tag::FocalLength);
            meta.aperture = get(exif::Tag::FNumber);
            meta.shutter_speed = get(exif::Tag::ExposureTime);
            meta.iso = get(exif::Tag::PhotographicSensitivity);
            meta.date_taken = get(exif::Tag::DateTimeOriginal);
        }
    }

    meta
}

/// Export an `RgbImage` to disk in JPEG / PNG / WebP / TIFF.
pub fn export_image(img: &RgbImage, out_path: &Path, options: &ExportOptions) -> Result<()> {
    let mut working = if options.upscale_2x {
        crate::pipeline::upscale_2x_crisp(img)?
    } else {
        img.clone()
    };

    if let Some(max_edge) = options.max_edge {
        if max_edge > 0 && working.width().max(working.height()) > max_edge {
            working = crate::pipeline::resize_fit(&working, max_edge);
        }
    }

    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }

    match options.format {
        ExportFormat::Jpeg => {
            let mut file = File::create(out_path)?;
            let mut enc = JpegEncoder::new_with_quality(&mut file, options.quality.clamp(1, 100));
            enc.encode(
                working.as_raw(),
                working.width(),
                working.height(),
                image::ExtendedColorType::Rgb8,
            )?;
        }
        ExportFormat::Png => {
            DynamicImage::ImageRgb8(working).save_with_format(out_path, ImageFormat::Png)?;
        }
        ExportFormat::Webp => {
            DynamicImage::ImageRgb8(working).save_with_format(out_path, ImageFormat::WebP)?;
        }
        ExportFormat::Tiff => {
            DynamicImage::ImageRgb8(working).save_with_format(out_path, ImageFormat::Tiff)?;
        }
    }
    Ok(())
}

/// Encode an `RgbImage` to a JPEG data URL (`data:image/jpeg;base64,...`) for instant preview transport.
pub fn encode_jpeg_data_url(img: &RgbImage, quality: u8) -> Result<String> {
    let mut bytes: Vec<u8> = Vec::new();
    {
        let mut cursor = Cursor::new(&mut bytes);
        let mut enc = JpegEncoder::new_with_quality(&mut cursor, quality.clamp(1, 100));
        enc.encode(
            img.as_raw(),
            img.width(),
            img.height(),
            image::ExtendedColorType::Rgb8,
        )?;
    }
    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
    Ok(format!("data:image/jpeg;base64,{b64}"))
}
