// language: Rust, file: crates/tphoto-engine/src/lib.rs, target: macOS aarch64
#![cfg_attr(test, allow(clippy::panic, clippy::expect_used, clippy::unwrap_used))]

pub mod ai_ops;
pub mod analysis;
pub mod annotations;
pub mod color;
pub mod error;
pub mod io;
pub mod lut;
pub mod macos_native;
pub mod merge;
pub mod output;
pub mod params;
pub mod pipeline;
pub mod vision;

#[cfg(test)]
mod tests;

pub use ai_ops::{
    apply_deband_buf, apply_optical_lens_blur_buf, apply_portrait_studio_buf,
    inpaint_object_removal,
};
pub use analysis::{
    analyze_image, color_match_lab, compute_auto_enhance, HistogramData, ImageAnalysis,
};
pub use annotations::{apply_annotations_buf, apply_logo_overlay_buf};
pub use error::{EngineError, Result};
pub use io::{
    encode_jpeg_data_url, export_image, export_image_f32, is_raw_photo_path,
    is_supported_photo_path, load_image, load_image_f32, probe_image_dimensions, read_exif,
    ExifMetadata, ExportColorSpace, ExportFormat, ExportOptions, RgbF32Image,
};
pub use lut::{builtin_luts, generate_builtin_lut, resolve_lut, BuiltinLutInfo, Lut3D};
pub use macos_native::VisionFaceLandmarks;
pub use merge::{merge_focus_stack, merge_hdr_exposure_fusion, stitch_panorama_horizontal};
pub use params::{
    AnnotationItem, AnnotationKind, BrushStroke, CameraCalibration, ColorGrading, ColorWheel,
    CropTransform, CurvePoint, DetailParams, DevelopParams, EffectBlendMode, EffectLayer,
    EffectsParams, FilmLabParams, HealSpot, HslAdjustments, HslChannels, LocalMask,
    LogoOverlayParams, MaskCombineOp, MaskShape, OpticalLensBlurParams, PointColorSwatch,
    PortraitParams, ToneCurve,
};
pub use pipeline::{
    apply_geometry, process_image, process_image_f32, resize_fit, upscale_2x_crisp,
};
pub use vision::{
    analyze_faces_and_parts, decode_alpha_rle_b64, detect_horizon_and_smart_crop,
    encode_alpha_rle_b64, generate_vision_raster_mask, rasterize_brush_strokes,
    refine_alpha_guided_filter, AutoGeometrySuggestion, FaceStudioAnalysis,
};
