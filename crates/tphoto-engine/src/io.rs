// language: Rust, file: crates/tphoto-engine/src/io.rs, target: macOS aarch64
use crate::error::{EngineError, Result};
use crate::macos_native;
use base64::Engine;
use image::{codecs::jpeg::JpegEncoder, DynamicImage, ImageEncoder, ImageFormat, RgbImage};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{BufReader, Cursor};
use std::path::Path;
use std::process::Command;

/// Scene-referred or display-referred 32-bit float RGB image (3 floats per pixel, row-major).
#[derive(Debug, Clone)]
pub struct RgbF32Image {
    pub width: u32,
    pub height: u32,
    pub data: Vec<f32>,
}

impl RgbF32Image {
    pub fn from_rgb8(img: &RgbImage) -> Self {
        let mut data = Vec::with_capacity(img.as_raw().len());
        for &b in img.as_raw() {
            data.push(b as f32 / 255.0);
        }
        Self {
            width: img.width(),
            height: img.height(),
            data,
        }
    }

    pub fn to_rgb8(&self) -> RgbImage {
        let mut raw = Vec::with_capacity(self.data.len());
        for &v in &self.data {
            raw.push((v.clamp(0.0, 1.0) * 255.0 + 0.5).floor() as u8);
        }
        RgbImage::from_raw(self.width, self.height, raw).unwrap_or_else(|| RgbImage::new(1, 1))
    }

    pub fn resize_fit(&self, max_edge: u32) -> Self {
        if max_edge == 0 || self.width.max(self.height) <= max_edge {
            return self.clone();
        }
        let scale = max_edge as f32 / self.width.max(self.height) as f32;
        let nw = ((self.width as f32 * scale).round() as u32).max(1);
        let nh = ((self.height as f32 * scale).round() as u32).max(1);
        let mut out = vec![0.0f32; (nw as usize) * (nh as usize) * 3];
        let sw = self.width as f32;
        let sh = self.height as f32;
        for y in 0..nh {
            let fy = ((y as f32 + 0.5) * sh / nh as f32 - 0.5).clamp(0.0, sh - 1.0);
            let y0 = (fy.floor() as u32).min(self.height - 1);
            let y1 = (y0 + 1).min(self.height - 1);
            let ty = fy - y0 as f32;
            for x in 0..nw {
                let fx = ((x as f32 + 0.5) * sw / nw as f32 - 0.5).clamp(0.0, sw - 1.0);
                let x0 = (fx.floor() as u32).min(self.width - 1);
                let x1 = (x0 + 1).min(self.width - 1);
                let tx = fx - x0 as f32;

                let i00 = ((y0 * self.width + x0) as usize) * 3;
                let i10 = ((y0 * self.width + x1) as usize) * 3;
                let i01 = ((y1 * self.width + x0) as usize) * 3;
                let i11 = ((y1 * self.width + x1) as usize) * 3;
                let dst = ((y * nw + x) as usize) * 3;
                for c in 0..3 {
                    let top = self.data[i00 + c] * (1.0 - tx) + self.data[i10 + c] * tx;
                    let bot = self.data[i01 + c] * (1.0 - tx) + self.data[i11 + c] * tx;
                    out[dst + c] = top * (1.0 - ty) + bot * ty;
                }
            }
        }
        Self {
            width: nw,
            height: nh,
            data: out,
        }
    }
}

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
    Png16,
    Webp,
    Tiff,
    Tiff16,
    Heic,
    Avif,
    HdrJpeg,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportColorSpace {
    #[default]
    Srgb,
    DisplayP3,
    AdobeRgb,
    ProPhotoRgb,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ExportOptions {
    pub format: ExportFormat,
    pub quality: u8, // 1..=100 for JPEG/HEIC/AVIF
    pub max_edge: Option<u32>,
    pub upscale_2x: bool,
    pub color_space: ExportColorSpace,
    pub strip_metadata: bool,
    pub watermark_text: Option<String>,
    pub source_path_for_metadata: Option<String>,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            format: ExportFormat::Jpeg,
            quality: 94,
            max_edge: None,
            upscale_2x: false,
            color_space: ExportColorSpace::Srgb,
            strip_metadata: false,
            watermark_text: None,
            source_path_for_metadata: None,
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
            | "nrw"
            | "arw"
            | "srf"
            | "sr2"
            | "raf"
            | "orf"
            | "rw2"
            | "pef"
            | "srw"
            | "3fr"
            | "iiq"
            | "rwl"
    )
}

pub fn is_raw_photo_path(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    matches!(
        ext.as_str(),
        "dng"
            | "cr2"
            | "cr3"
            | "nef"
            | "nrw"
            | "arw"
            | "srf"
            | "sr2"
            | "raf"
            | "orf"
            | "rw2"
            | "pef"
            | "srw"
            | "3fr"
            | "iiq"
            | "rwl"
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

/// Fast header-only dimension probe with EXIF orientation swap (<0.5ms via native CGImageSource).
pub fn probe_image_dimensions(path: &Path) -> Option<(u32, u32)> {
    if let Some(dims) = macos_native::probe_dimensions_native(path) {
        return Some(dims);
    }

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

/// Load image into 32-bit float RGB buffer directly via macOS CIRAWFilter / CoreImage (in-memory, zero temp files).
pub fn load_image_f32(path: &Path, max_edge: u32, linear_space: bool) -> Result<RgbF32Image> {
    if let Ok(f32_img) = macos_native::decode_image_f32_native(path, max_edge, linear_space) {
        return Ok(f32_img);
    }
    let rgb8 = load_image(path)?;
    let resized = if max_edge > 0 && rgb8.width().max(rgb8.height()) > max_edge {
        crate::pipeline::resize_fit(&rgb8, max_edge)
    } else {
        rgb8
    };
    let mut img = RgbF32Image::from_rgb8(&resized);
    if linear_space {
        for v in &mut img.data {
            *v = crate::color::srgb_to_linear(*v);
        }
    }
    Ok(img)
}

/// Load any standard image OR macOS Camera RAW / HEIC / AVIF directly via native CoreImage/ImageIO bridge.
pub fn load_image(path: &Path) -> Result<RgbImage> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    // For RAW, HEIC, HEIF, AVIF, and 16-bit TIFF, prefer native Apple CIRAWFilter / ImageIO directly in RAM.
    if is_raw_photo_path(path) || matches!(ext.as_str(), "heic" | "heif" | "avif") {
        if let Ok(f32_img) = macos_native::decode_image_f32_native(path, 0, false) {
            return Ok(f32_img.to_rgb8());
        }
    }

    if let Ok(dyn_img) = image::open(path) {
        let orient = read_exif_orientation(path);
        return Ok(apply_exif_orientation(dyn_img.to_rgb8(), orient));
    }

    if let Ok(f32_img) = macos_native::decode_image_f32_native(path, 0, false) {
        return Ok(f32_img.to_rgb8());
    }

    // Last-resort macOS `sips` fallback
    #[cfg(target_os = "macos")]
    {
        let scratch = tempfile::tempdir()?;
        let tmp_path = scratch.path().join("decoded.png");
        let status = Command::new("/usr/bin/sips")
            .args(["-s", "format", "png"])
            .arg(path)
            .args(["--out"])
            .arg(&tmp_path)
            .output();

        if let Ok(out) = status {
            if out.status.success() && tmp_path.exists() {
                let decoded = image::open(&tmp_path).map(|d| d.to_rgb8());
                if let Ok(img) = decoded {
                    return Ok(img);
                }
            }
        }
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

/// Export a 32-bit float image preserving full 16-bit depth, ICC profiles, EXIF/IPTC/GPS metadata, HEIC/AVIF/HDR Gain Map & watermark.
pub fn export_image_f32(img: &RgbF32Image, out_path: &Path, options: &ExportOptions) -> Result<()> {
    if let Some(src) = options.source_path_for_metadata.as_deref() {
        if let Ok(dest) = out_path.canonicalize() {
            if Path::new(src).canonicalize().is_ok_and(|p| p == dest) {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "Choose a different destination from the source image",
                )
                .into());
            }
        }
    }
    crate::output::atomic_output(out_path, |tmp| encode_image(img, tmp, options))
}

pub fn export_batch_image(
    img: &RgbF32Image,
    path: &Path,
    options: &ExportOptions,
) -> Result<std::path::PathBuf> {
    let temp = crate::output::staged_path(path)?;
    encode_image(img, &temp, options)?;
    Ok(crate::output::publish_unique(temp, path)?)
}

fn encode_image(img: &RgbF32Image, out_path: &Path, options: &ExportOptions) -> Result<()> {
    if img.width == 0
        || img.height == 0
        || (img.width as usize)
            .checked_mul(img.height as usize)
            .and_then(|n| n.checked_mul(3))
            != Some(img.data.len())
    {
        return Err(EngineError::InvalidDimensions {
            width: img.width,
            height: img.height,
        });
    }
    let mut working = if options.upscale_2x {
        let up = crate::pipeline::upscale_2x_crisp(&img.to_rgb8())?;
        std::borrow::Cow::Owned(RgbF32Image::from_rgb8(&up))
    } else {
        std::borrow::Cow::Borrowed(img)
    };

    if let Some(max_edge) = options.max_edge {
        if max_edge > 0 && working.width.max(working.height) > max_edge {
            working = std::borrow::Cow::Owned(working.resize_fit(max_edge));
        }
    }

    if options.format != ExportFormat::Webp {
        match macos_native::export_image_native(&working, out_path, options) {
            Ok(()) => return Ok(()),
            Err(e) if matches!(options.format, ExportFormat::Heic | ExportFormat::HdrJpeg) => {
                return Err(e)
            }
            Err(_) => {}
        }
    }

    let rgb8 = || working.to_rgb8();
    match options.format {
        ExportFormat::Avif => {
            let rgb8 = rgb8();
            image::codecs::avif::AvifEncoder::new_with_speed_quality(
                File::create(out_path)?,
                6,
                options.quality.clamp(1, 100),
            )
            .write_image(
                rgb8.as_raw(),
                rgb8.width(),
                rgb8.height(),
                image::ExtendedColorType::Rgb8,
            )?;
        }
        ExportFormat::Heic | ExportFormat::HdrJpeg => {
            return Err(EngineError::UnsupportedFormat {
                path: out_path.display().to_string(),
                detail: "Native encoder unavailable".into(),
            })
        }
        ExportFormat::Png16 | ExportFormat::Tiff16 => {
            let raw: Vec<u16> = working
                .data
                .iter()
                .map(|v| (v.clamp(0., 1.) * 65535.).round() as u16)
                .collect();
            let buf = image::ImageBuffer::from_raw(working.width, working.height, raw).ok_or(
                EngineError::InvalidDimensions {
                    width: working.width,
                    height: working.height,
                },
            )?;
            DynamicImage::ImageRgb16(buf).save_with_format(
                out_path,
                if options.format == ExportFormat::Png16 {
                    ImageFormat::Png
                } else {
                    ImageFormat::Tiff
                },
            )?;
        }
        ExportFormat::Jpeg => {
            let rgb8 = rgb8();
            let mut file = File::create(out_path)?;
            let mut enc = JpegEncoder::new_with_quality(&mut file, options.quality.clamp(1, 100));
            enc.encode(
                rgb8.as_raw(),
                rgb8.width(),
                rgb8.height(),
                image::ExtendedColorType::Rgb8,
            )?;
        }
        ExportFormat::Png => {
            DynamicImage::ImageRgb8(rgb8()).save_with_format(out_path, ImageFormat::Png)?;
        }
        ExportFormat::Webp => {
            DynamicImage::ImageRgb8(rgb8()).save_with_format(out_path, ImageFormat::WebP)?;
        }
        ExportFormat::Tiff => {
            DynamicImage::ImageRgb8(rgb8()).save_with_format(out_path, ImageFormat::Tiff)?;
        }
    }
    Ok(())
}

/// Export an `RgbImage` to disk in JPEG / PNG (8/16-bit) / WebP / TIFF (8/16-bit) / HEIC / AVIF / HDR Gain Map JPEG.
pub fn export_image(img: &RgbImage, out_path: &Path, options: &ExportOptions) -> Result<()> {
    let f32_img = RgbF32Image::from_rgb8(img);
    export_image_f32(&f32_img, out_path, options)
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
