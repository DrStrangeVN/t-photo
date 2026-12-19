// language: Rust, file: crates/tphoto-ai/src/lib.rs, target: macOS aarch64
#![cfg_attr(test, allow(clippy::expect_used, clippy::unwrap_used))]

pub mod director;
pub mod llm_bridge;

#[cfg(test)]
mod tests;

pub use director::{interpret_prompt_locally, AiEditSuggestion};
pub use llm_bridge::{
    derive_models_url, direct_photo_edit, discover_llm_models, normalize_completions_url,
    sanitize_recommended_preset_ids, test_llm_bridge, LlmConfig, LlmDiscoveryResult, LlmTestResult,
    CURATED_LLM_PRESET_IDS,
};
