// language: Rust, file: crates/tphoto-engine/src/lib.rs, target: macOS aarch64
#![cfg_attr(test, allow(clippy::expect_used, clippy::unwrap_used))]

pub mod analysis;
pub mod color;
pub mod error;
pub mod io;
pub mod lut;
pub mod macos_native;
pub mod params;
pub mod pipeline;

#[cfg(test)]
mod tests;

pub use analysis::{
    analyze_image, color_match_lab, compute_auto_enhance, HistogramData, ImageAnalysis,
};
pub use error::{EngineError, Result};
pub use io::{
    encode_jpeg_data_url, export_image, export_image_f32, is_raw_photo_path,
    is_supported_photo_path, load_image, load_image_f32, probe_image_dimensions, read_exif,
    ExifMetadata, ExportColorSpace, ExportFormat, ExportOptions, RgbF32Image,
};
pub use lut::{builtin_luts, generate_builtin_lut, resolve_lut, BuiltinLutInfo, Lut3D};
pub use macos_native::VisionFaceLandmarks;
pub use params::{
    CameraCalibration, ColorGrading, ColorWheel, CropTransform, CurvePoint, DetailParams,
    DevelopParams, EffectsParams, HealSpot, HslAdjustments, HslChannels, LocalMask, MaskShape,
    PointColorSwatch, ToneCurve,
};
pub use pipeline::{
    apply_geometry, process_image, process_image_f32, resize_fit, upscale_2x_crisp,
};
