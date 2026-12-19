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

#[test]
fn phase1_xmp_roundtrips_point_colors_lens_and_masks() {
    use tphoto_engine::params::{DevelopParams, LocalMask, MaskShape, PointColorSwatch};

    let mut p = DevelopParams {
        exposure: 0.35,
        ..DevelopParams::default()
    };
    p.effects.lens_distortion = -24.0;
    p.effects.lens_vignette = 38.0;
    p.point_colors.push(PointColorSwatch {
        src_hue: 32.0,
        src_sat: 0.52,
        src_lum: 0.61,
        hue_shift: 18.0,
        sat_shift: -14.0,
        lum_shift: 12.0,
        range: 44.0,
        ..PointColorSwatch::default()
    });
    p.masks.push(LocalMask {
        id: "m-sky".into(),
        name: "Dramatic Sky".into(),
        enabled: true,
        inverted: false,
        opacity: 100.0,
        shape: MaskShape::SkyAuto {
            horizon_y: 0.55,
            feather: 40.0,
        },
        exposure: -0.4,
        temp: -18.0,
        saturation: 22.0,
        clarity: 16.0,
        ..LocalMask::default()
    });

    let xml = export_xmp_preset("Phase1 Roundtrip", "Studio", &p);
    assert!(xml.contains("<crs:PointColors>"));
    assert!(xml.contains("crs:Distortion=\"-24\""));
    assert!(xml.contains("crs:VignetteAmount=\"+38\""));
    assert!(xml.contains("<crs:MaskGroupBasedCorrections>"));

    let parsed = parse_xmp_preset(&xml, "Fallback", "xmp").expect("parse phase1 xmp");
    assert!((parsed.params.effects.lens_distortion - (-24.0)).abs() < 1.0);
    assert!((parsed.params.effects.lens_vignette - 38.0).abs() < 1.0);
    assert_eq!(parsed.params.point_colors.len(), 1);
    let sw = &parsed.params.point_colors[0];
    assert!((sw.src_hue - 32.0).abs() < 2.0);
    assert!((sw.hue_shift - 18.0).abs() < 2.0);
    assert_eq!(parsed.params.masks.len(), 1);
    assert_eq!(parsed.params.masks[0].name, "Dramatic Sky");
    assert!((parsed.params.masks[0].temp - (-18.0)).abs() < 1.0);

    // Extended .lrtemplate parser test (Tone Curve + Calibration + B&W + Lens)
    let lr = r#"
s = {
    title = "Complete Classic LR",
    value = {
        settings = {
            Exposure2012 = 0.5,
            ParametricDarks = -15,
            ParametricLights = 22,
            BlueHue = -32,
            RedSaturation = 18,
            GrayMixerOrange = 25,
            ConvertToGrayscale = true,
            Distortion = -18,
            VignetteAmount = 40,
            ToneCurvePV2012 = {
                0, 14,
                128, 134,
                255, 248,
            },
        },
    },
}
"#;
    let parsed_lr = parse_lrtemplate(lr, "Fallback").expect("parse full lrtemplate");
    assert!(parsed_lr.params.black_and_white);
    assert!((parsed_lr.params.tone_curve.darks - (-15.0)).abs() < 0.5);
    assert!((parsed_lr.params.tone_curve.lights - 22.0).abs() < 0.5);
    assert!((parsed_lr.params.calibration.blue_hue - (-32.0)).abs() < 0.5);
    assert!((parsed_lr.params.bw_mix.orange - 25.0).abs() < 0.5);
    assert!((parsed_lr.params.effects.lens_distortion - (-18.0)).abs() < 0.5);
    assert!((parsed_lr.params.effects.lens_vignette - 40.0).abs() < 0.5);
    assert_eq!(parsed_lr.params.tone_curve.rgb.len(), 3);
}
