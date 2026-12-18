// language: Rust, file: crates/tphoto-ai/src/lib.rs, target: macOS aarch64
#![cfg_attr(test, allow(clippy::expect_used, clippy::unwrap_used))]

pub mod director;
pub mod llm_bridge;

#[cfg(test)]
mod tests;

pub use director::{interpret_prompt_locally, AiEditSuggestion};
pub use llm_bridge::{direct_photo_edit, LlmConfig};
