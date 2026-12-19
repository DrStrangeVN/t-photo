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
            vision_enabled: false,
            two_pass_critique: false,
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

#[test]
fn phase3_tstyle_local_ridge_regression_adapts_exposure_and_preserves_crop() {
    use image::{Rgb, RgbImage};
    use tphoto_engine::analyze_image;

    let dark_img = RgbImage::from_fn(64, 48, |x, y| {
        Rgb([(25 + (x % 16)) as u8, (28 + (y % 16)) as u8, 32])
    });
    let mid_img = RgbImage::from_fn(64, 48, |x, y| {
        Rgb([(115 + (x % 16)) as u8, (118 + (y % 16)) as u8, 122])
    });
    let bright_img = RgbImage::from_fn(64, 48, |x, y| {
        Rgb([(210 + (x % 16)) as u8, (212 + (y % 16)) as u8, 215])
    });

    let p_dark = DevelopParams {
        exposure: 1.15,
        contrast: 18.0,
        temperature: 14.0,
        ..DevelopParams::default()
    };
    let p_mid = DevelopParams {
        exposure: 0.10,
        contrast: 16.0,
        temperature: 12.0,
        ..DevelopParams::default()
    };
    let p_bright = DevelopParams {
        exposure: -0.85,
        contrast: 14.0,
        temperature: 10.0,
        ..DevelopParams::default()
    };

    let samples = vec![
        (analyze_image(&dark_img), p_dark),
        (analyze_image(&mid_img), p_mid),
        (analyze_image(&bright_img), p_bright),
    ];

    let profile = crate::train_personal_style(
        "tstyle-test".to_string(),
        "Studio Editorial".to_string(),
        &samples,
        "2026-12-19T00:00:00Z".to_string(),
    )
    .expect("train personal style");
    assert_eq!(profile.sample_count, 3);

    let mut base = DevelopParams::default();
    base.crop.left = 0.1;
    base.crop.right = 0.9;

    let pred_dark = crate::apply_personal_style(&profile, &analyze_image(&dark_img), &base, 100.0);
    let pred_bright =
        crate::apply_personal_style(&profile, &analyze_image(&bright_img), &base, 100.0);

    assert!(
        pred_dark.exposure > pred_bright.exposure + 0.5,
        "T-Style Ridge Regression must adapt exposure to scene brightness (dark={}, bright={})",
        pred_dark.exposure,
        pred_bright.exposure
    );
    assert!((pred_dark.crop.left - 0.1).abs() < 1e-4);
    assert!((pred_dark.crop.right - 0.9).abs() < 1e-4);
}

#[test]
fn phase3_nondestructive_look_matcher_solves_reversible_develop_params() {
    use image::{Rgb, RgbImage};

    let src = RgbImage::from_fn(64, 48, |x, y| {
        let v = ((x * 3 + y * 2) % 180 + 40) as u8;
        Rgb([v, v, v])
    });
    // Warm matte reference with lifted blacks and rich golden bias
    let reference = RgbImage::from_fn(64, 48, |x, y| {
        let t = ((x + y) as f32 / 110.0).clamp(0.0, 1.0);
        let r = (70.0 + t * 175.0).min(255.0) as u8;
        let g = (52.0 + t * 145.0).min(255.0) as u8;
        let b = (38.0 + t * 95.0).min(255.0) as u8;
        Rgb([r, g, b])
    });

    let matched = crate::match_look_nondestructive(&src, &reference, 100.0);
    assert!(
        matched.temperature > 5.0,
        "Expected positive warm temperature shift, got {}",
        matched.temperature
    );
    assert!(
        matched.effects.fade > 0.0,
        "Expected lifted matte fade from high p02 reference, got {}",
        matched.effects.fade
    );
}

#[test]
fn phase3_ai_culling_burst_duplicate_grouping_picks_sharper_frame() {
    use image::{Rgb, RgbImage};

    let dir = std::env::temp_dir().join(format!("tphoto_cull_test_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("mkdir");

    // Two burst frames with identical macro gradient (low dHash distance), one crisp and one soft
    let sharp = RgbImage::from_fn(96, 64, |x, y| {
        let base = ((x as f32 / 96.0) * 160.0 + 40.0) as i32;
        let fine = if (x + y).is_multiple_of(2) { 26 } else { -26 };
        let v = (base + fine).clamp(0, 255) as u8;
        Rgb([v, v, v])
    });
    let soft = RgbImage::from_fn(96, 64, |x, _y| {
        let v = ((x as f32 / 96.0) * 160.0 + 40.0).clamp(0.0, 255.0) as u8;
        Rgb([v, v, v])
    });
    // Distinct inverted vertical gradient frame (high dHash distance)
    let distinct = RgbImage::from_fn(96, 64, |_x, y| {
        let v = (230.0 - (y as f32 / 64.0) * 200.0).clamp(0.0, 255.0) as u8;
        Rgb([v, (255 - v) / 2, 40])
    });

    let p_sharp = dir.join("burst_sharp.png");
    let p_soft = dir.join("burst_soft.png");
    let p_other = dir.join("other.png");
    sharp.save(&p_sharp).expect("save sharp");
    soft.save(&p_soft).expect("save soft");
    distinct.save(&p_other).expect("save distinct");

    let report = crate::cull_photo_paths(&[
        (Some("id_sharp".into()), p_sharp),
        (Some("id_soft".into()), p_soft),
        (Some("id_other".into()), p_other),
    ]);
    assert_eq!(report.total, 3);
    assert_eq!(report.burst_groups, 1, "expected 1 burst duplicate group");

    let sharp_item = report
        .items
        .iter()
        .find(|i| i.photo_id.as_deref() == Some("id_sharp"))
        .expect("sharp item");
    let soft_item = report
        .items
        .iter()
        .find(|i| i.photo_id.as_deref() == Some("id_soft"))
        .expect("soft item");
    assert_eq!(sharp_item.burst_group_id, soft_item.burst_group_id);
    assert!(sharp_item.burst_group_id.is_some());
    assert!(sharp_item.is_burst_winner);
    assert!(!soft_item.is_burst_winner);
    assert!(sharp_item.sharpness_score > soft_item.sharpness_score);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn phase3_lrcat_sqlite_importer_reads_ratings_flags_and_develop_lua() {
    use rusqlite::Connection;

    let dir = std::env::temp_dir().join(format!("tphoto_lrcat_test_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("mkdir");
    let photo_file = dir.join("IMG_8899.jpg");
    std::fs::write(&photo_file, b"stub-jpg").expect("write photo");

    let lrcat = dir.join("Lightroom.lrcat");
    let conn = Connection::open(&lrcat).expect("open lrcat");
    conn.execute_batch(
        "
        CREATE TABLE AgLibraryRootFolder (id_local INTEGER PRIMARY KEY, absolutePath TEXT);
        CREATE TABLE AgLibraryFolder (id_local INTEGER PRIMARY KEY, rootFolder INTEGER, pathFromRoot TEXT);
        CREATE TABLE AgLibraryFile (id_local INTEGER PRIMARY KEY, folder INTEGER, baseName TEXT, extension TEXT);
        CREATE TABLE Adobe_images (id_local INTEGER PRIMARY KEY, rootFile INTEGER, rating REAL, pick REAL, colorLabels TEXT);
        CREATE TABLE Adobe_imageDevelopSettings (id_local INTEGER PRIMARY KEY, image INTEGER, text TEXT);
        ",
    )
    .expect("create schema");

    conn.execute(
        "INSERT INTO AgLibraryRootFolder VALUES (1, ?1)",
        [dir.display().to_string()],
    )
    .expect("ins root");
    conn.execute("INSERT INTO AgLibraryFolder VALUES (10, 1, '')", [])
        .expect("ins folder");
    conn.execute(
        "INSERT INTO AgLibraryFile VALUES (100, 10, 'IMG_8899', 'jpg')",
        [],
    )
    .expect("ins file");
    conn.execute(
        "INSERT INTO Adobe_images VALUES (1000, 100, 5.0, 1.0, 'Red')",
        [],
    )
    .expect("ins image");
    conn.execute(
        "INSERT INTO Adobe_imageDevelopSettings VALUES (5000, 1000, 's = {\nExposure2012 = 1.25,\nContrast2012 = 22,\n}')",
        [],
    )
    .expect("ins dev");
    drop(conn);

    let summary = crate::parse_lrcat_catalog(&lrcat).expect("parse lrcat");
    assert_eq!(summary.total_rows, 1);
    assert_eq!(summary.existing_files, 1);
    assert_eq!(summary.missing_files, 0);
    let entry = &summary.entries[0];
    assert_eq!(entry.rating, 5);
    assert_eq!(entry.flag, "pick");
    assert_eq!(entry.color_label, "red");
    assert!(entry.edited);
    assert!((entry.develop.exposure - 1.25).abs() < 1e-4);
    assert!((entry.develop.contrast - 22.0).abs() < 1e-4);

    let _ = std::fs::remove_dir_all(&dir);
}
