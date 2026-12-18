// language: Rust, file: crates/tphoto-presets/src/lib.rs, target: macOS aarch64
#![cfg_attr(test, allow(clippy::expect_used, clippy::unwrap_used))]

pub mod catalog;
pub mod lrtemplate;
pub mod scanner;
pub mod xmp;

#[cfg(test)]
mod tests;

pub use catalog::{builtin_presets, find_builtin_preset};
pub use lrtemplate::{load_lrtemplate_file, parse_lrtemplate};
pub use scanner::{
    scan_local_adobe_assets, scan_local_luts_only, LocalAdobeScanResult, LocalLutFile,
};
pub use xmp::{export_xmp_preset, load_xmp_file, parse_xmp_preset, PhotoPreset, PresetError};
