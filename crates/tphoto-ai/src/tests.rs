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

#[test]
fn url_normalization_and_live_agy_forge_llm_bridge_completion() {
    assert_eq!(
        crate::derive_models_url("http://127.0.0.1:24180/v1/chat/completions"),
        "http://127.0.0.1:24180/v1/models"
    );
    assert_eq!(
        crate::derive_models_url("http://127.0.0.1:24180"),
        "http://127.0.0.1:24180/v1/models"
    );
    assert_eq!(
        crate::normalize_completions_url("http://127.0.0.1:24180"),
        "http://127.0.0.1:24180/v1/chat/completions"
    );

    // Live check against local agy-forge if running on this Mac
    let disc = crate::discover_llm_models("http://127.0.0.1:24180/v1/chat/completions", "");
    if disc.reachable && !disc.models.is_empty() {
        let selected = disc.selected_model.expect("selected model");
        let cfg = LlmConfig {
            endpoint_url: "http://127.0.0.1:24180/v1/chat/completions".to_string(),
            api_key: String::new(),
            model: "auto".to_string(),
            enabled: true,
        };
        let res = direct_photo_edit(
            "Màu phim điện ảnh ấm nhẹ, tăng nét căng và kéo mây",
            &DevelopParams::default(),
            None,
            Some(&cfg),
        );
        assert_eq!(
            res.provider, "llm-bridge",
            "expected live agy-forge ({selected}) to respond via llm-bridge"
        );
        assert_ne!(
            res.params,
            DevelopParams::default(),
            "live LLM bridge must produce concrete DevelopParams changes"
        );
    }
}

#[test]
fn llm_curated_preset_ids_all_exist_in_builtin_catalog() {
    assert!(!crate::CURATED_LLM_PRESET_IDS.is_empty());
    for id in crate::CURATED_LLM_PRESET_IDS {
        assert!(
            tphoto_presets::find_builtin_preset(id).is_some(),
            "Dead preset ID in CURATED_LLM_PRESET_IDS: {id}"
        );
    }
}

#[test]
fn sanitize_recommended_presets_strips_dead_and_duplicate_ids() {
    let cleaned = crate::sanitize_recommended_preset_ids(vec![
        "cinestill-800t-glow".into(),
        "cinestill-800t".into(),
        "cinestill-800t".into(),
        "nonexistent-preset-id".into(),
        "kodak-2383-print".into(),
    ]);
    assert_eq!(cleaned, vec!["cinestill-800t", "kodak-2383-print"]);
}

#[test]
fn phase2_local_ai_catalog_is_strictly_commercial_safe_and_enforces_ram_budget() {
    let tmp_dir = std::env::temp_dir().join(format!("tphoto_ai_mgr_{}", std::process::id()));
    let catalog = crate::commercial_safe_model_catalog(&tmp_dir);
    assert!(
        catalog.len() >= 7,
        "catalog must expose Apple Vision ANE + 6 commercial-safe ONNX/CoreML models"
    );
    for m in &catalog {
        assert!(m.commercial_safe, "model {} must be commercial-safe", m.id);
        assert!(
            crate::is_license_commercial_safe(&m.license),
            "model {} license {} must pass commercial check",
            m.id,
            m.license
        );
        assert!(
            !m.license.to_ascii_uppercase().contains("NC"),
            "non-commercial CC-BY-NC model must NEVER enter catalog: {}",
            m.id
        );
    }
    assert!(!crate::is_license_commercial_safe("CC-BY-NC-4.0"));
    assert!(crate::is_license_commercial_safe("Apache-2.0"));
    assert!(crate::is_license_commercial_safe("MIT"));
    assert!(crate::is_license_commercial_safe("BSD-3-Clause"));

    let mut mgr = crate::LocalAiModelManager::new(tmp_dir.clone());
    // Sequentially warm EVERY optional model — LRU eviction MUST keep RAM strictly <= 1400 MB (< 1.5 GB)
    for m in catalog.iter().filter(|m| !m.builtin) {
        let active_ram = mgr.acquire_model(&m.id).expect("acquire model");
        assert!(
            active_ram <= crate::MAX_AI_RAM_BUDGET_MB,
            "active RAM {} MB exceeded hard budget {} MB after acquiring {}",
            active_ram,
            crate::MAX_AI_RAM_BUDGET_MB,
            m.id
        );
    }
    mgr.unload_optional_models();
    let unloaded = mgr.status();
    assert_eq!(unloaded.active_ram_mb, 120);
    let _ = std::fs::remove_dir_all(&tmp_dir);
}
