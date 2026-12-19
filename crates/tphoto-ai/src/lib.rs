// language: Rust, file: crates/tphoto-ai/src/lib.rs, target: macOS aarch64
#![cfg_attr(test, allow(clippy::expect_used, clippy::unwrap_used))]

pub mod cull;
pub mod director;
pub mod llm_bridge;
pub mod lrcat;
pub mod models;
pub mod tstyle;

#[cfg(test)]
mod tests;

pub use cull::{
    compute_dhash64, cull_photo_paths, hamming_distance_u64, score_image_for_culling,
    CullBatchReport, CullPhotoScore,
};
pub use director::{interpret_prompt_locally, AiEditSuggestion};
pub use llm_bridge::{
    derive_models_url, direct_photo_edit, direct_photo_edit_with_vision, discover_llm_models,
    normalize_completions_url, sanitize_recommended_preset_ids, test_llm_bridge, LlmConfig,
    LlmDiscoveryResult, LlmTestResult, CURATED_LLM_PRESET_IDS,
};
pub use lrcat::{parse_lrcat_catalog, LrcatParseSummary, LrcatPhotoEntry};
pub use models::{
    commercial_safe_model_catalog, is_license_commercial_safe, LocalAiMemoryStatus,
    LocalAiModelManager, LocalAiModelSpec, MAX_AI_RAM_BUDGET_MB,
};
pub use tstyle::{
    apply_personal_style, extract_style_features, match_look_nondestructive, train_personal_style,
    PersonalStyleProfile,
};
