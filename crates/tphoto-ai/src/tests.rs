// language: Rust, file: crates/tphoto-ai/src/tests.rs, target: macOS aarch64
use crate::director::interpret_prompt_locally;
use crate::llm_bridge::{direct_photo_edit, LlmConfig};
use tphoto_engine::params::DevelopParams;

#[test]
fn vietnamese_compound_prompt_parses_style_crisp_and_skin() {
    let base = DevelopParams::default();
    let res = interpret_prompt_locally(
        "chỉnh màu phim Đà Lạt ấm nhẹ, làm ảnh nét căng và mịn da chân dung",
        &base,
        None,
    );
    assert_eq!(res.provider, "local-director");
    assert!(res.params.detail.sharpen_amount >= 40.0);
    assert!(res.params.detail.skin_smooth >= 30.0);
    assert!(res.params.temperature > 0.0);
    assert!(res.matched_intents.len() >= 3);
}

#[test]
fn english_bw_and_moody_prompt() {
    let base = DevelopParams::default();
    let res =
        interpret_prompt_locally("leica monochrome dramatic moody high contrast", &base, None);
    assert!(res.params.black_and_white);
    assert!(res.params.contrast > 15.0);
}

#[test]
fn disabled_llm_config_falls_back_cleanly_to_local_director() {
    let cfg = LlmConfig::default();
    assert!(!cfg.enabled);
    let res = direct_photo_edit(
        "cinematic teal orange crisp",
        &DevelopParams::default(),
        None,
        Some(&cfg),
    );
    assert_eq!(res.provider, "local-director");
    assert!(res.params.detail.sharpen_amount > 30.0);
}
