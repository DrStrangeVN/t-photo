// language: Rust, file: crates/tphoto-presets/src/tests.rs, target: macOS aarch64
use crate::catalog::{builtin_presets, find_builtin_preset};
use crate::lrtemplate::parse_lrtemplate;
use crate::xmp::{export_xmp_preset, parse_xmp_preset};
use std::collections::HashSet;

#[test]
fn catalog_has_96_unique_presets_across_12_categories() {
    let all = builtin_presets();
    assert_eq!(all.len(), 96);

    let mut ids = HashSet::new();
    let mut cats = HashSet::new();
    for p in &all {
        assert!(!p.id.is_empty());
        assert!(!p.name.is_empty());
        assert!(ids.insert(p.id.clone()), "duplicate preset id: {}", p.id);
        cats.insert(p.category.clone());
    }
    assert_eq!(cats.len(), 12);
}

#[test]
fn xmp_export_and_parse_roundtrip_matches_lightroom_schema() {
    let preset = find_builtin_preset("cine-teal-orange").expect("preset exists");
    let xmp = export_xmp_preset(&preset.name, &preset.category, &preset.params);
    assert!(xmp.contains("crs:ProcessVersion=\"11.0\""));
    assert!(xmp.contains("crs:BlueHue=\"-48\""));

    let parsed = parse_xmp_preset(&xmp, "Fallback", "xmp").expect("parse exported xmp");
    assert_eq!(parsed.name, preset.name);
    assert_eq!(parsed.category, preset.category);
    assert!((parsed.params.contrast - preset.params.contrast).abs() < 1.0);
    assert!((parsed.params.calibration.blue_hue - preset.params.calibration.blue_hue).abs() < 1.0);
    assert!(
        (parsed.params.color_grading.shadows.hue - preset.params.color_grading.shadows.hue).abs()
            < 1.0
    );
}

#[test]
fn lrtemplate_parser_extracts_classic_lightroom_values() {
    let sample = r#"
s = {
    id = "ABC",
    title = "Classic Film Test",
    value = {
        settings = {
            Exposure2012 = 0.35,
            Contrast2012 = 18,
            Shadows2012 = 24,
            Clarity2012 = 15,
            HueAdjustmentGreen = 22,
            SplitToningShadowHue = 210,
            SplitToningShadowSaturation = 16,
        },
    },
}
"#;
    let parsed = parse_lrtemplate(sample, "Fallback").expect("parse lrtemplate");
    assert_eq!(parsed.name, "Classic Film Test");
    assert!((parsed.params.exposure - 0.35).abs() < 1e-3);
    assert!((parsed.params.contrast - 18.0).abs() < 1e-3);
    assert!((parsed.params.hsl.hue.green - 22.0).abs() < 1e-3);
    assert!((parsed.params.color_grading.shadows.hue - 210.0).abs() < 1e-3);
}

#[test]
fn invalid_xmp_returns_parse_error() {
    let err = parse_xmp_preset("<xml>not a preset</xml>", "Bad", "xmp");
    assert!(err.is_err());
}
