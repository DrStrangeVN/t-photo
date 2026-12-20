// language: Rust, file: crates/tphoto-engine/src/macos_native.rs, target: macOS aarch64
use crate::error::{EngineError, Result};
use crate::io::{ExportColorSpace, ExportFormat, ExportOptions, RgbF32Image};
use image::RgbImage;
use serde::{Deserialize, Serialize};
use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_void};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VisionFaceLandmarks {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub quality: f32,
    pub yaw: f32,
    pub roll: f32,
    pub left_eye: Vec<[f32; 2]>,
    pub right_eye: Vec<[f32; 2]>,
    pub left_pupil: Vec<[f32; 2]>,
    pub right_pupil: Vec<[f32; 2]>,
    pub left_eyebrow: Vec<[f32; 2]>,
    pub right_eyebrow: Vec<[f32; 2]>,
    pub outer_lips: Vec<[f32; 2]>,
    pub inner_lips: Vec<[f32; 2]>,
    pub face_contour: Vec<[f32; 2]>,
}

fn buffer_len<T>(w: u32, h: u32, channels: usize) -> Option<usize> {
    let len = (w as usize)
        .checked_mul(h as usize)?
        .checked_mul(channels)?;
    (len != 0 && len.checked_mul(std::mem::size_of::<T>())? <= isize::MAX as usize).then_some(len)
}

#[cfg(target_os = "macos")]
unsafe fn copy_native<T: Copy>(ptr: *mut T, len: Option<usize>) -> Option<Vec<T>> {
    if ptr.is_null() {
        return None;
    }
    let result = len.and_then(|n| {
        let mut out = Vec::new();
        out.try_reserve_exact(n).ok()?;
        // SAFETY: the caller supplies a successful bridge allocation of n initialized elements.
        out.extend_from_slice(unsafe { std::slice::from_raw_parts(ptr, n) });
        Some(out)
    });
    // SAFETY: this consumes the bridge allocation even on invalid lengths and allocation failures.
    unsafe { tphoto_free_buf(ptr.cast()) };
    result
}

#[cfg(target_os = "macos")]
extern "C" {
    fn tphoto_free_buf(ptr: *mut c_void);
    fn tphoto_probe_dimensions(path: *const c_char, out_w: *mut u32, out_h: *mut u32) -> i32;
    fn tphoto_decode_image_f32(
        path: *const c_char,
        max_edge: u32,
        linear_space: i32,
        out_w: *mut u32,
        out_h: *mut u32,
        out_rgb: *mut *mut f32,
    ) -> i32;
    fn tphoto_export_image_ex(
        rgb_f32: *const f32,
        width: u32,
        height: u32,
        out_path: *const c_char,
        src_path_for_metadata: *const c_char,
        format: i32,
        color_space: i32,
        quality: f32,
        strip_metadata: i32,
        watermark_text: *const c_char,
    ) -> i32;
    fn tphoto_vision_segment_mask(
        rgb8: *const u8,
        width: u32,
        height: u32,
        mode: i32,
        out_mask: *mut *mut u8,
    ) -> i32;
    fn tphoto_vision_detect_horizon(
        rgb8: *const u8,
        width: u32,
        height: u32,
        out_angle_deg: *mut f32,
        out_confidence: *mut f32,
    ) -> i32;
    fn tphoto_vision_saliency_rect(
        rgb8: *const u8,
        width: u32,
        height: u32,
        out_x: *mut f32,
        out_y: *mut f32,
        out_w: *mut f32,
        out_h: *mut f32,
    ) -> i32;
    fn tphoto_vision_detect_faces_json(
        rgb8: *const u8,
        width: u32,
        height: u32,
        out_json: *mut *mut c_char,
    ) -> i32;
    fn tphoto_render_text_rgba(
        text_utf8: *const c_char,
        font_size: f32,
        bold: i32,
        text_r: f32,
        text_g: f32,
        text_b: f32,
        text_a: f32,
        bg_r: f32,
        bg_g: f32,
        bg_b: f32,
        bg_a: f32,
        pad_x: f32,
        pad_y: f32,
        corner_radius: f32,
        out_w: *mut u32,
        out_h: *mut u32,
        out_rgba: *mut *mut u8,
    ) -> i32;
}

#[cfg(target_os = "macos")]
pub fn probe_dimensions_native(path: &Path) -> Option<(u32, u32)> {
    let c_path = CString::new(path.to_string_lossy().as_bytes()).ok()?;
    let mut w = 0u32;
    let mut h = 0u32;
    // SAFETY: valid C string and stack out pointers; FFI writes only on success.
    let rc = unsafe { tphoto_probe_dimensions(c_path.as_ptr(), &mut w, &mut h) };
    if rc == 0 && w > 0 && h > 0 {
        Some((w, h))
    } else {
        None
    }
}

#[cfg(not(target_os = "macos"))]
pub fn probe_dimensions_native(_path: &Path) -> Option<(u32, u32)> {
    None
}

#[cfg(target_os = "macos")]
pub fn decode_image_f32_native(
    path: &Path,
    max_edge: u32,
    linear_space: bool,
) -> Result<RgbF32Image> {
    let c_path = CString::new(path.to_string_lossy().as_bytes()).map_err(|_| {
        EngineError::UnsupportedFormat {
            path: path.display().to_string(),
            detail: "Path contains interior NUL byte".to_string(),
        }
    })?;
    let mut w = 0u32;
    let mut h = 0u32;
    let mut ptr: *mut f32 = std::ptr::null_mut();

    // SAFETY: valid pointers; ptr is allocated by malloc inside macos_bridge.m and freed below.
    let rc = unsafe {
        tphoto_decode_image_f32(
            c_path.as_ptr(),
            max_edge,
            i32::from(linear_space),
            &mut w,
            &mut h,
            &mut ptr,
        )
    };
    if rc != 0 || ptr.is_null() || w == 0 || h == 0 {
        if !ptr.is_null() {
            // SAFETY: ptr came from malloc in C bridge.
            unsafe { tphoto_free_buf(ptr.cast()) };
        }
        return Err(EngineError::UnsupportedFormat {
            path: path.display().to_string(),
            detail: format!("macOS ImageIO/CIRAWFilter decode failed (code {rc})"),
        });
    }

    // SAFETY: successful decode owns an RGB float allocation.
    let data = unsafe { copy_native(ptr, buffer_len::<f32>(w, h, 3)) }.ok_or(
        EngineError::InvalidDimensions {
            width: w,
            height: h,
        },
    )?;

    Ok(RgbF32Image {
        width: w,
        height: h,
        data,
    })
}

#[cfg(not(target_os = "macos"))]
pub fn decode_image_f32_native(
    path: &Path,
    _max_edge: u32,
    _linear_space: bool,
) -> Result<RgbF32Image> {
    Err(EngineError::UnsupportedFormat {
        path: path.display().to_string(),
        detail: "Native macOS bridge unavailable on this OS".to_string(),
    })
}

#[cfg(target_os = "macos")]
pub fn export_image_native(
    img: &RgbF32Image,
    out_path: &Path,
    options: &ExportOptions,
) -> Result<()> {
    let format_code = match options.format {
        ExportFormat::Jpeg => 0,
        ExportFormat::Png => 1,
        ExportFormat::Png16 => 2,
        ExportFormat::Tiff => 3,
        ExportFormat::Tiff16 => 4,
        ExportFormat::Heic => 5,
        ExportFormat::Avif => 6,
        ExportFormat::HdrJpeg => 7,
        ExportFormat::Webp => {
            return Err(EngineError::UnsupportedFormat {
                path: out_path.display().to_string(),
                detail: "WebP uses Rust image encoder".to_string(),
            });
        }
    };
    let cs_code = match options.color_space {
        ExportColorSpace::Srgb => 0,
        ExportColorSpace::DisplayP3 => 1,
        ExportColorSpace::AdobeRgb => 2,
        ExportColorSpace::ProPhotoRgb => 3,
    };

    let c_out = CString::new(out_path.to_string_lossy().as_bytes()).map_err(|_| {
        EngineError::UnsupportedFormat {
            path: out_path.display().to_string(),
            detail: "Invalid output path".to_string(),
        }
    })?;
    let c_src = options
        .source_path_for_metadata
        .as_deref()
        .and_then(|s| CString::new(s.as_bytes()).ok());
    let c_wm = options
        .watermark_text
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .and_then(|s| CString::new(s.as_bytes()).ok());

    let expected_len =
        buffer_len::<f32>(img.width, img.height, 3).ok_or(EngineError::InvalidDimensions {
            width: img.width,
            height: img.height,
        })?;
    if img.data.len() < expected_len {
        return Err(EngineError::InvalidDimensions {
            width: img.width,
            height: img.height,
        });
    }

    // SAFETY: img.data contains at least width*height*3 floats; strings are valid NUL-terminated or null.
    let rc = unsafe {
        tphoto_export_image_ex(
            img.data.as_ptr(),
            img.width,
            img.height,
            c_out.as_ptr(),
            c_src.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()),
            format_code,
            cs_code,
            (options.quality.clamp(1, 100) as f32) / 100.0,
            i32::from(options.strip_metadata),
            c_wm.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()),
        )
    };
    if rc != 0 {
        return Err(EngineError::UnsupportedFormat {
            path: out_path.display().to_string(),
            detail: if rc == -9 {
                "ISO HDR JPEG requires macOS 15 or newer".into()
            } else {
                format!("macOS ImageIO export failed (code {rc})")
            },
        });
    }
    Ok(())
}

#[cfg(not(target_os = "macos"))]
pub fn export_image_native(
    _img: &RgbF32Image,
    out_path: &Path,
    _options: &ExportOptions,
) -> Result<()> {
    Err(EngineError::UnsupportedFormat {
        path: out_path.display().to_string(),
        detail: "Native macOS export unavailable on this OS".to_string(),
    })
}

/// Segment Subject (`person_only = false`) or Person (`person_only = true`) via Apple Vision ANE.
#[cfg(target_os = "macos")]
pub fn vision_segment_mask(img: &RgbImage, person_only: bool) -> Option<Vec<u8>> {
    let w = img.width();
    let h = img.height();
    if w == 0 || h == 0 {
        return None;
    }
    let mut ptr: *mut u8 = std::ptr::null_mut();
    // SAFETY: img.as_raw() has w*h*3 bytes; bridge allocates w*h bytes on success.
    let rc = unsafe {
        tphoto_vision_segment_mask(
            img.as_raw().as_ptr(),
            w,
            h,
            i32::from(person_only),
            &mut ptr,
        )
    };
    if rc != 0 || ptr.is_null() {
        if !ptr.is_null() {
            // SAFETY: ptr came from malloc.
            unsafe { tphoto_free_buf(ptr.cast()) };
        }
        return None;
    }
    // SAFETY: successful segmentation owns one alpha byte per pixel.
    unsafe { copy_native(ptr, buffer_len::<u8>(w, h, 1)) }
}

#[cfg(not(target_os = "macos"))]
pub fn vision_segment_mask(_img: &RgbImage, _person_only: bool) -> Option<Vec<u8>> {
    None
}

/// Detect horizon tilt angle in degrees + confidence via Apple Vision.
#[cfg(target_os = "macos")]
pub fn vision_detect_horizon(img: &RgbImage) -> Option<(f32, f32)> {
    let mut angle = 0.0f32;
    let mut conf = 0.0f32;
    // SAFETY: valid buffer and stack out pointers.
    let rc = unsafe {
        tphoto_vision_detect_horizon(
            img.as_raw().as_ptr(),
            img.width(),
            img.height(),
            &mut angle,
            &mut conf,
        )
    };
    if rc == 0 && angle.is_finite() {
        Some((angle, conf))
    } else {
        None
    }
}

#[cfg(not(target_os = "macos"))]
pub fn vision_detect_horizon(_img: &RgbImage) -> Option<(f32, f32)> {
    None
}

/// Detect attention saliency bounding box `[x, y, w, h]` (top-left normalized 0..1).
#[cfg(target_os = "macos")]
pub fn vision_saliency_rect(img: &RgbImage) -> Option<[f32; 4]> {
    let mut x = 0.0f32;
    let mut y = 0.0f32;
    let mut w = 0.0f32;
    let mut h = 0.0f32;
    // SAFETY: valid buffer and stack out pointers.
    let rc = unsafe {
        tphoto_vision_saliency_rect(
            img.as_raw().as_ptr(),
            img.width(),
            img.height(),
            &mut x,
            &mut y,
            &mut w,
            &mut h,
        )
    };
    if rc == 0 && w > 0.01 && h > 0.01 {
        Some([
            x.clamp(0.0, 1.0),
            y.clamp(0.0, 1.0),
            w.clamp(0.01, 1.0),
            h.clamp(0.01, 1.0),
        ])
    } else {
        None
    }
}

#[cfg(not(target_os = "macos"))]
pub fn vision_saliency_rect(_img: &RgbImage) -> Option<[f32; 4]> {
    None
}

/// Detect faces and landmarks (eyes, pupils, eyebrows, lips, contour, quality) via Apple Vision.
#[cfg(target_os = "macos")]
pub fn vision_detect_faces(img: &RgbImage) -> Vec<VisionFaceLandmarks> {
    let mut ptr: *mut c_char = std::ptr::null_mut();
    // SAFETY: valid rgb8 buffer; bridge allocates NUL-terminated JSON string.
    let rc = unsafe {
        tphoto_vision_detect_faces_json(img.as_raw().as_ptr(), img.width(), img.height(), &mut ptr)
    };
    if rc != 0 || ptr.is_null() {
        if !ptr.is_null() {
            // SAFETY: ptr came from malloc.
            unsafe { tphoto_free_buf(ptr.cast()) };
        }
        return Vec::new();
    }
    // SAFETY: valid NUL-terminated UTF-8 JSON allocated by C bridge.
    let json_str = unsafe { CStr::from_ptr(ptr) }
        .to_string_lossy()
        .into_owned();
    // SAFETY: free malloc buffer.
    unsafe { tphoto_free_buf(ptr.cast()) };
    serde_json::from_str(&json_str).unwrap_or_default()
}

#[cfg(not(target_os = "macos"))]
pub fn vision_detect_faces(_img: &RgbImage) -> Vec<VisionFaceLandmarks> {
    Vec::new()
}

/// Rasterize UTF-8 text (including Vietnamese diacritics) via macOS CoreText into premultiplied RGBA8 pixels.
#[cfg(target_os = "macos")]
#[allow(clippy::too_many_arguments)]
pub fn rasterize_text_rgba_native(
    text: &str,
    font_size: f32,
    bold: bool,
    text_rgba: [f32; 4],
    bg_rgba: [f32; 4],
    pad_x: f32,
    pad_y: f32,
    corner_radius: f32,
) -> Option<(u32, u32, Vec<u8>)> {
    if text.trim().is_empty() {
        return None;
    }
    let c_text = CString::new(text.as_bytes()).ok()?;
    let mut w = 0u32;
    let mut h = 0u32;
    let mut ptr: *mut u8 = std::ptr::null_mut();
    // SAFETY: valid C string and stack out pointers; bridge allocates w*h*4 bytes via malloc.
    let rc = unsafe {
        tphoto_render_text_rgba(
            c_text.as_ptr(),
            font_size,
            i32::from(bold),
            text_rgba[0],
            text_rgba[1],
            text_rgba[2],
            text_rgba[3],
            bg_rgba[0],
            bg_rgba[1],
            bg_rgba[2],
            bg_rgba[3],
            pad_x,
            pad_y,
            corner_radius,
            &mut w,
            &mut h,
            &mut ptr,
        )
    };
    if rc != 0 || ptr.is_null() || w == 0 || h == 0 {
        if !ptr.is_null() {
            // SAFETY: ptr came from malloc in C bridge.
            unsafe { tphoto_free_buf(ptr.cast()) };
        }
        return None;
    }
    // SAFETY: successful rasterization owns four bytes per pixel.
    let rgba = unsafe { copy_native(ptr, buffer_len::<u8>(w, h, 4)) }?;
    Some((w, h, rgba))
}

#[cfg(not(target_os = "macos"))]
#[allow(clippy::too_many_arguments)]
pub fn rasterize_text_rgba_native(
    _text: &str,
    _font_size: f32,
    _bold: bool,
    _text_rgba: [f32; 4],
    _bg_rgba: [f32; 4],
    _pad_x: f32,
    _pad_y: f32,
    _corner_radius: f32,
) -> Option<(u32, u32, Vec<u8>)> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bridge_lengths_reject_empty_overflow_and_oversized_slices() {
        assert_eq!(buffer_len::<u8>(10, 12, 4), Some(480));
        assert_eq!(buffer_len::<u8>(0, 42, 1), None);
        assert_eq!(buffer_len::<f32>(u32::MAX, u32::MAX, 3), None);
        assert_eq!(buffer_len::<u8>(u32::MAX, u32::MAX, 1), None);
    }
    #[test]
    #[cfg(target_os = "macos")]
    fn native_export_rejects_truncated_rgb_and_vision_rejects_empty() {
        let img = RgbF32Image {
            width: u32::MAX,
            height: u32::MAX,
            data: Vec::new(),
        };
        assert!(matches!(
            export_image_native(&img, Path::new("invalid.jpg"), &ExportOptions::default()),
            Err(EngineError::InvalidDimensions { .. })
        ));
        assert!(vision_segment_mask(&RgbImage::new(0, 0), false).is_none());
        let (w, h, pixels) =
            rasterize_text_rgba_native("Ảnh", 22., true, [1.; 4], [0.2; 4], 3., 3., 2.)
                .expect("CoreText");
        assert_eq!(pixels.len(), w as usize * h as usize * 4);
    }
}
