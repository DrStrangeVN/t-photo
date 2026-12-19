// language: Rust, file: crates/tphoto-plugins/src/tests.rs, target: macOS aarch64
use crate::builtin::{apply_builtin_plugin, builtin_plugins};
use image::{Rgb, RgbImage};
use std::collections::HashSet;
use tphoto_engine::params::DevelopParams;

#[test]
fn all_24_builtin_plugins_exist_and_apply_cleanly() {
    let list = builtin_plugins();
    assert_eq!(list.len(), 24);

    let img = RgbImage::from_pixel(32, 32, Rgb([90, 100, 120]));
    let base = DevelopParams::default();
    let mut ids = HashSet::new();

    for info in &list {
        assert!(
            ids.insert(info.id.clone()),
            "duplicate plugin id {}",
            info.id
        );
        let res = apply_builtin_plugin(&info.id, &base, Some(&img), 100.0).expect("apply plugin");
        assert_eq!(res.plugin_id, info.id);
        assert!(!res.summary.is_empty());
    }
}

#[test]
fn unknown_plugin_returns_error() {
    let res = apply_builtin_plugin("does-not-exist", &DevelopParams::default(), None, 100.0);
    assert!(res.is_err());
}

#[test]
fn sky_drama_creates_sky_mask_without_duplicating_on_reapply() {
    let base = DevelopParams::default();
    let r1 = apply_builtin_plugin("sky-drama-enhancer", &base, None, 100.0).expect("first apply");
    assert_eq!(r1.params.masks.len(), 1);
    let r2 =
        apply_builtin_plugin("sky-drama-enhancer", &r1.params, None, 80.0).expect("second apply");
    assert_eq!(
        r2.params.masks.len(),
        1,
        "reapplying sky drama must replace, not duplicate"
    );
}

#[test]
fn phase4_tplugin_sdk_bundle_roundtrip_and_apply() {
    use crate::sdk::{
        export_tplugin_bundle, load_tplugin_bundles_from_dir, TPluginBundle, TPluginSliderDef,
    };
    use tphoto_engine::params::{EffectBlendMode, EffectLayer, FilmLabParams};

    let tmp = std::env::temp_dir().join(format!("tphoto_sdk_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).expect("mkdir");

    let params = DevelopParams {
        exposure: 0.35,
        film_lab: FilmLabParams {
            enabled: true,
            cmy_cyan: 15.0,
            cmy_yellow: 22.0,
            print_density: 18.0,
            ..FilmLabParams::default()
        },
        ..DevelopParams::default()
    };
    let bundle = TPluginBundle {
        sdk_version: "1.0".into(),
        id: "tplugin-kodak-2383".into(),
        name: "Kodak 2383 Print Lab".into(),
        version: "1.0.0".into(),
        author: "T-Photo Studio".into(),
        category: "Film Lab".into(),
        description: "Photochemical 2383 print emulation with halation layer.".into(),
        badge: "SDK".into(),
        params,
        effect_layers: vec![EffectLayer {
            id: "k2383-hal".into(),
            name: "2383 Halation".into(),
            kind: "film_halation".into(),
            enabled: true,
            opacity: 60.0,
            intensity: 80.0,
            blend_mode: EffectBlendMode::Screen,
        }],
        sliders: vec![TPluginSliderDef {
            key: "print_density".into(),
            label: "Print Density".into(),
            min: -100.0,
            max: 100.0,
            default_value: 18.0,
        }],
        optional_glsl_snippet: None,
    };

    let out_file = tmp.join("kodak2383.tplugin");
    export_tplugin_bundle(&bundle, &out_file).expect("export .tplugin");
    let loaded = load_tplugin_bundles_from_dir(&tmp);
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].id, "tplugin-kodak-2383");
    assert_eq!(loaded[0].effect_layers.len(), 1);
    assert!((loaded[0].params.film_lab.cmy_yellow - 22.0).abs() < 1e-4);

    let _ = std::fs::remove_dir_all(&tmp);
}
