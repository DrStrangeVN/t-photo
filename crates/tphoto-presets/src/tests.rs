// language: Rust, file: crates/tphoto-presets/src/tests.rs, target: macOS aarch64
use crate::catalog::{builtin_presets, find_builtin_preset};
use crate::lrtemplate::parse_lrtemplate;
use crate::xmp::{export_xmp_preset, parse_xmp_preset};
use std::collections::HashSet;

#[test]
fn catalog_has_152_unique_presets_across_19_categories() {
    let all = builtin_presets();
    assert_eq!(all.len(), 152);

    let mut ids = HashSet::new();
    let mut cats = HashSet::new();
    let neutral = tphoto_engine::params::DevelopParams::default();
    for p in &all {
        assert!(!p.id.is_empty());
        assert!(!p.name.is_empty());
        assert!(ids.insert(p.id.clone()), "duplicate preset id: {}", p.id);
        assert_ne!(p.params, neutral, "neutral built-in preset: {}", p.id);
        cats.insert(p.category.clone());
    }
    assert_eq!(cats.len(), 19);
}

#[test]
fn xmp_export_and_parse_roundtrip_matches_lightroom_schema() {
    let preset = find_builtin_preset("cine-teal-orange").expect("preset exists");
    let mut params = preset.params.clone();
    params.detail.sharpen_detail = 62.0;
    params.detail.sharpen_masking = 34.0;
    params.effects.vignette_midpoint = 42.0;
    params.effects.vignette_roundness = -55.0;
    params.effects.vignette_feather = 68.0;
    params.effects.grain_roughness = 77.0;
    params.tone_curve.shadows = 14.0;
    params.tone_curve.highlights = -18.0;

    let xmp = export_xmp_preset(&preset.name, &preset.category, &params);
    assert!(xmp.contains("crs:ProcessVersion=\"11.0\""));
    assert!(xmp.contains("crs:BlueHue=\"-48\""));
    assert!(xmp.contains("crs:PostCropVignetteRoundness=\"-55\""));
    assert!(xmp.contains("crs:GrainFrequency=\"77\""));

    let parsed = parse_xmp_preset(&xmp, "Fallback", "xmp").expect("parse exported xmp");
    assert_eq!(parsed.name, preset.name);
    assert_eq!(parsed.category, preset.category);
    assert!((parsed.params.contrast - params.contrast).abs() < 1.0);
    assert!((parsed.params.calibration.blue_hue - params.calibration.blue_hue).abs() < 1.0);
    assert!(
        (parsed.params.color_grading.shadows.hue - params.color_grading.shadows.hue).abs() < 1.0
    );
    assert!((parsed.params.detail.sharpen_detail - 62.0).abs() < 1.0);
    assert!((parsed.params.detail.sharpen_masking - 34.0).abs() < 1.0);
    assert!((parsed.params.effects.vignette_roundness - (-55.0)).abs() < 1.0);
    assert!((parsed.params.effects.grain_roughness - 77.0).abs() < 1.0);
    assert!((parsed.params.tone_curve.shadows - 14.0).abs() < 1.0);
    assert!((parsed.params.tone_curve.highlights - (-18.0)).abs() < 1.0);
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

#[test]
fn xmp_xml_entities_escape_and_unescape_cleanly() {
    let params = find_builtin_preset("cine-teal-orange")
        .expect("preset exists")
        .params;
    let xmp = export_xmp_preset("Black & White <Leica>", "B&W \"Fine\" Art", &params);
    assert!(xmp.contains("Black &amp; White &lt;Leica&gt;"));
    assert!(xmp.contains("B&amp;W &quot;Fine&quot; Art"));
    let parsed = parse_xmp_preset(&xmp, "Fallback", "xmp").expect("parse escaped xmp");
    assert_eq!(parsed.name, "Black & White <Leica>");
    assert_eq!(parsed.category, "B&W \"Fine\" Art");
}

#[test]
fn xmp_parses_adobe_adaptive_sky_mask_corrections() {
    let adaptive_xmp = r#"
<x:xmpmeta xmlns:x="adobe:ns:meta/">
 <rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about=""
    xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"
   crs:UUID="C42FE0EA1021496BA6665AD97FB4CFF0"
   crs:ProcessVersion="15.4"
   crs:HasSettings="True">
   <crs:Name><rdf:Alt><rdf:li xml:lang="x-default">Adaptive Sky &amp; Gold</rdf:li></rdf:Alt></crs:Name>
   <crs:Group><rdf:Alt><rdf:li xml:lang="x-default">Adaptive: Sky</rdf:li></rdf:Alt></crs:Group>
   <crs:MaskGroupBasedCorrections>
    <rdf:Seq>
     <rdf:li>
      <rdf:Description
       crs:What="Correction"
       crs:CorrectionAmount="1"
       crs:CorrectionActive="true"
       crs:CorrectionName="Golden Hour"
       crs:LocalExposure2012="-0.15"
       crs:LocalSaturation="0.22"
       crs:LocalClarity2012="0.18"
       crs:LocalTemperature="0.26">
      <crs:CorrectionMasks>
       <rdf:Seq>
        <rdf:li crs:What="Mask/Image" crs:MaskName="Sky 1" crs:MaskInverted="false" crs:MaskSubType="2"/>
       </rdf:Seq>
      </crs:CorrectionMasks>
      </rdf:Description>
     </rdf:li>
    </rdf:Seq>
   </crs:MaskGroupBasedCorrections>
  </rdf:Description>
 </rdf:RDF>
</x:xmpmeta>
"#;
    let parsed = parse_xmp_preset(adaptive_xmp, "Fallback", "xmp").expect("parse adaptive xmp");
    assert_eq!(parsed.name, "Adaptive Sky & Gold");
    assert_eq!(parsed.params.masks.len(), 1);
    let m = &parsed.params.masks[0];
    assert_eq!(m.name, "Golden Hour");
    assert!(matches!(
        m.shape,
        tphoto_engine::params::MaskShape::SkyAuto { .. }
    ));
    assert!((m.temp - 26.0).abs() < 0.2);
    assert!((m.saturation - 22.0).abs() < 0.2);
    assert!((m.clarity - 18.0).abs() < 0.2);
    assert!((m.exposure - (-0.6)).abs() < 0.05);
}

#[test]
fn local_adobe_scanner_produces_unique_non_empty_presets_without_xml_entities() {
    let scan = crate::scanner::scan_local_adobe_assets(1000);
    let mut ids = HashSet::new();
    let neutral = tphoto_engine::params::DevelopParams::default();
    for p in &scan.presets {
        assert!(ids.insert(p.id.clone()), "duplicate scanned id: {}", p.id);
        assert!(
            !p.name.contains("&amp;"),
            "unescaped &amp; in preset name: {}",
            p.name
        );
        assert!(
            !p.category.contains("&amp;"),
            "unescaped &amp; in category: {}",
            p.category
        );
        assert_ne!(
            p.params, neutral,
            "no-op preset slipped through: {}",
            p.name
        );
    }
    // Verify Photoshop .look and ON1 .cube LUTs are discovered when installed on this Mac
    if std::path::Path::new("/Applications/Adobe Photoshop 2026/Presets/3DLUTs").exists() {
        assert!(
            scan.luts.iter().any(|l| l.path.ends_with(".look")),
            "scanner must discover Photoshop .look LUTs"
        );
    }
    if std::path::Path::new("/Library/Application Support/ON1/Extras 2026/LUTs").exists() {
        let on1_count = scan.luts.iter().filter(|l| l.source == "local-on1").count();
        assert!(
            on1_count >= 40,
            "scanner must discover 44 ON1 LUTs, found {on1_count}"
        );
    }
}
