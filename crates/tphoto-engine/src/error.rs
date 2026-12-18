// language: Rust, file: crates/tphoto-engine/src/error.rs, target: macOS aarch64
use thiserror::Error;

#[derive(Debug, Error)]
pub enum EngineError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Image decode/encode error: {0}")]
    Image(#[from] image::ImageError),

    #[error("Invalid image dimensions: {width}x{height}")]
    InvalidDimensions { width: u32, height: u32 },

    #[error("Unsupported or unreadable RAW/image format for '{path}': {detail}")]
    UnsupportedFormat { path: String, detail: String },

    #[error("Invalid LUT file: {0}")]
    InvalidLut(String),

    #[error("Invalid crop/geometry parameters: {0}")]
    InvalidGeometry(String),

    #[error("Serialization error: {0}")]
    Json(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, EngineError>;
