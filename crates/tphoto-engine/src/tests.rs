// language: Rust, file: crates/tphoto-engine/src/tests.rs, target: macOS aarch64
use crate::analysis::{analyze_image, color_match_lab, compute_auto_enhance};
use crate::color::{build_curve_lut, hsl_to_rgb, lab_to_rgb, rgb_to_hsl, rgb_to_lab};
use crate::lut::{builtin_luts, resolve_lut, Lut3D};
use crate::params::{CurvePoint, DevelopParams, LocalMask, MaskShape};
use crate::pipeline::{process_image, upscale_2x_crisp};
use image::{Rgb, RgbImage};

fn gradient_test_image(w: u32, h: u32) -> RgbImage {
    RgbImage::from_fn(w, h, |x, y| {
        let r = ((x as f32 / w.max(1) as f32) * 255.0) as u8;
        let g = ((y as f32 / h.max(1) as f32) * 255.0) as u8;
        let b = (((x + y) as f32 / (w + h).max(1) as f32) * 255.0) as u8;
        Rgb([r, g, b])
    })
}

#[test]
fn identity_params_preserve_pixels() {
    let img = gradient_test_image(64, 48);
    let out = process_image(&img, &DevelopParams::default()).expect("identity process");
    assert_eq!(out.dimensions(), img.dimensions());
    for (p1, p2) in img.pixels().zip(out.pixels()) {
        for c in 0..3 {
            assert!((p1.0[c] as i32 - p2.0[c] as i32).abs() <= 1);
        }
    }
}

#[test]
fn rgb_hsl_and_lab_roundtrip() {
    let samples = [
        (0.85f32, 0.42, 0.21),
        (0.12, 0.68, 0.74),
        (0.50, 0.50, 0.50),
        (0.95, 0.10, 0.60),
    ];
    for (r, g, b) in samples {
        let (h, s, l) = rgb_to_hsl(r, g, b);
        let (rr, rg, rb) = hsl_to_rgb(h, s, l);
        assert!((r - rr).abs() < 1e-3 && (g - rg).abs() < 1e-3 && (b - rb).abs() < 1e-3);

        let (ls, a, b2) = rgb_to_lab(r, g, b);
        let (lr, lg, lb) = lab_to_rgb(ls, a, b2);
        assert!((r - lr).abs() < 1e-2 && (g - lg).abs() < 1e-2 && (b - lb).abs() < 1e-2);
    }
}

#[test]
fn tone_curve_monotone_bounds() {
    let pts = vec![
        CurvePoint::new(0.0, 18.0),
        CurvePoint::new(64.0, 52.0),
        CurvePoint::new(192.0, 212.0),
        CurvePoint::new(255.0, 240.0),
    ];
    let lut = build_curve_lut(&pts);
    assert!((lut[0] - 18.0 / 255.0).abs() < 0.01);
    assert!((lut[255] - 240.0 / 255.0).abs() < 0.01);
    for w in lut.windows(2) {
        assert!(w[1] >= w[0] - 1e-4, "curve must remain monotone");
    }
}

#[test]
fn lut_bake_export_parse_roundtrip() {
    let mut params = DevelopParams {
        temperature: 14.0,
        contrast: 20.0,
        ..DevelopParams::default()
    };
    params.calibration.blue_hue = -30.0;

    let baked = Lut3D::bake_from_params(&params, "Test Cinema", 9);
    let cube_txt = baked.to_cube_string();
    let parsed = Lut3D::from_cube_str(&cube_txt, "Fallback").expect("parse cube");
    assert_eq!(parsed.size, 9);
    assert_eq!(parsed.title, "Test Cinema");

    let (r1, g1, b1) = baked.sample(0.45, 0.62, 0.31);
    let (r2, g2, b2) = parsed.sample(0.45, 0.62, 0.31);
    assert!((r1 - r2).abs() < 1e-4 && (g1 - g2).abs() < 1e-4 && (b1 - b2).abs() < 1e-4);
}

#[test]
fn all_12_builtin_luts_resolve() {
    let list = builtin_luts();
    assert_eq!(list.len(), 12);
    for item in list {
        let lut = resolve_lut(&item.id).expect("resolve builtin lut");
        assert!(lut.size >= 9);
    }
}

#[test]
fn full_pipeline_with_masks_effects_crop_and_1x1_edge_case() {
    let img = gradient_test_image(96, 64);
    let mut params = DevelopParams {
        exposure: 0.45,
        contrast: 18.0,
        clarity: 22.0,
        texture: 18.0,
        dehaze: 16.0,
        ..DevelopParams::default()
    };
    params.detail.sharpen_amount = 40.0;
    params.detail.noise_luminance = 15.0;
    params.detail.skin_smooth = 25.0;
    params.effects.halation = 35.0;
    params.effects.orton_glow = 20.0;
    params.effects.vignette_amount = -24.0;
    params.effects.grain_amount = 18.0;
    params.lut_id = Some("lut:kodak-2383".to_string());
    params.lut_intensity = 65.0;
    params.crop.left = 0.1;
    params.crop.right = 0.9;
    params.crop.top = 0.1;
    params.crop.bottom = 0.9;
    params.crop.straighten = 2.5;
    params.masks.push(LocalMask {
        id: "m1".to_string(),
        name: "Sky".to_string(),
        enabled: true,
        inverted: false,
        opacity: 80.0,
        shape: MaskShape::LinearGradient {
            start_x: 0.5,
            start_y: 0.0,
            end_x: 0.5,
            end_y: 0.5,
        },
        exposure: -0.5,
        dehaze: 20.0,
        ..LocalMask::default()
    });

    let out = process_image(&img, &params).expect("full pipeline");
    assert!(out.width() > 60 && out.height() > 40);

    // Edge case: 1x1 tiny image must never panic
    let tiny = RgbImage::from_pixel(1, 1, Rgb([128, 64, 32]));
    let tiny_out = process_image(&tiny, &params).expect("tiny 1x1 image");
    assert_eq!(tiny_out.dimensions(), (1, 1));
}

#[test]
fn analysis_auto_enhance_color_match_and_upscale() {
    let dark = RgbImage::from_pixel(40, 30, Rgb([36, 42, 58]));
    let warm_ref = RgbImage::from_pixel(40, 30, Rgb([210, 145, 92]));

    let info = analyze_image(&dark);
    assert!(info.mean_luma < 0.25);
    let auto = compute_auto_enhance(&info);
    assert!(
        auto.exposure > 0.3,
        "dark image should get positive exposure boost"
    );

    let matched = color_match_lab(&dark, &warm_ref, 0.8).expect("color match");
    let p = matched.get_pixel(20, 15).0;
    assert!(
        p[0] > p[2],
        "warm reference should warm up cool dark target"
    );

    let up = upscale_2x_crisp(&dark).expect("upscale 2x");
    assert_eq!(up.dimensions(), (80, 60));
}

#[test]
fn preset_scaling_zero_returns_neutral() {
    let mut p = DevelopParams {
        exposure: 1.2,
        contrast: 35.0,
        ..DevelopParams::default()
    };
    p.hsl.saturation.orange = 40.0;
    p.black_and_white = true;
    let zero = p.scaled(0.0);
    assert!(zero.exposure.abs() < 1e-4);
    assert!(zero.contrast.abs() < 1e-4);
    assert!(zero.hsl.saturation.orange.abs() < 1e-4);
    assert!(!zero.black_and_white);
}

#[test]
fn local_mask_clarity_and_sharpness_affect_pixels() {
    let img = RgbImage::from_fn(48, 48, |x, y| {
        let v = if ((x / 4) + (y / 4)) % 2 == 0 {
            165u8
        } else {
            95u8
        };
        Rgb([v, v, v])
    });
    let base = process_image(&img, &DevelopParams::default()).expect("base");
    let mut params = DevelopParams::default();
    params.masks.push(LocalMask {
        id: "m-detail".to_string(),
        name: "Detail Mask".to_string(),
        enabled: true,
        inverted: false,
        opacity: 100.0,
        shape: MaskShape::RadialGradient {
            center_x: 0.5,
            center_y: 0.5,
            radius_x: 0.6,
            radius_y: 0.6,
            feather: 40.0,
        },
        clarity: 80.0,
        sharpness: 90.0,
        ..LocalMask::default()
    });
    let masked = process_image(&img, &params).expect("masked");
    let diff: i32 = base
        .pixels()
        .zip(masked.pixels())
        .map(|(a, b)| (a.0[0] as i32 - b.0[0] as i32).abs())
        .sum();
    assert!(
        diff > 500,
        "local mask clarity/sharpness must visibly modify textured pixels, diff={diff}"
    );
}

#[test]
fn local_photoshop_cube_and_3dl_luts_parse_cleanly() {
    let dir = std::path::Path::new("/Applications/Adobe Photoshop 2026/Presets/3DLUTs");
    if !dir.exists() {
        return;
    }
    let mut parsed = 0usize;
    for entry in std::fs::read_dir(dir).expect("read ps luts").flatten() {
        let path = entry.path();
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        if ext == "cube" || ext == "3dl" {
            let lut = Lut3D::from_file(&path)
                .unwrap_or_else(|e| panic!("Failed to parse {}: {e}", path.display()));
            assert!(lut.size >= 9);
            let (r, g, b) = lut.sample(0.5, 0.5, 0.5);
            assert!(r.is_finite() && g.is_finite() && b.is_finite());
            parsed += 1;
        }
    }
    assert!(parsed >= 15, "expected Photoshop .cube/.3dl LUTs");
}

#[cfg(target_os = "macos")]
#[test]
fn macos_heic_sips_decode_and_exif_orientation_work() {
    let src = RgbImage::from_fn(40, 24, |x, y| Rgb([(x * 6) as u8, (y * 10) as u8, 120]));
    let tmp_dir = std::env::temp_dir();
    let png_path = tmp_dir.join("tphoto_test_heic_src.png");
    let heic_path = tmp_dir.join("tphoto_test_heic_out.heic");
    src.save(&png_path).expect("save src png");

    let sips_out = std::process::Command::new("/usr/bin/sips")
        .args(["-s", "format", "heic"])
        .arg(&png_path)
        .args(["--out"])
        .arg(&heic_path)
        .output()
        .expect("run sips");
    if sips_out.status.success() && heic_path.exists() {
        let decoded = crate::io::load_image(&heic_path).expect("decode heic via sips");
        assert_eq!(decoded.dimensions(), (40, 24));
    }
    let _ = std::fs::remove_file(&png_path);
    let _ = std::fs::remove_file(&heic_path);
}

#[test]
fn look_xml_parser_roundtrips_synthetic_and_all_local_photoshop_look_and_on1_luts() {
    // 1. Synthetic 2x2x2 identity .look XML test (runs on every platform)
    let mut hex = String::new();
    for b in 0..2 {
        for g in 0..2 {
            for r in 0..2 {
                for v in [r as f32, g as f32, b as f32] {
                    for byte in v.to_le_bytes() {
                        hex.push_str(&format!("{byte:02X}"));
                    }
                }
            }
        }
    }
    let synthetic = format!("<look><LUT><size>\"2\"</size><data>\"\n{hex}\n\"</data></LUT></look>");
    let lut = Lut3D::from_look_str(&synthetic, "Synthetic").expect("parse synthetic .look");
    assert_eq!(lut.size, 2);
    let (sr, sg, sb) = lut.sample(0.25, 0.5, 0.75);
    assert!((sr - 0.25).abs() < 1e-4 && (sg - 0.5).abs() < 1e-4 && (sb - 0.75).abs() < 1e-4);

    // 1b. Synthetic out-of-range HDR/negative .look (mimicking Adobe Bleach Bypass / Crisp_Warm)
    // Vertices span -0.5 to 2.5; midpoint (0.5, 0.5, 0.5) MUST interpolate unclamped to 1.0 (not 0.5!)
    let mut hdr_hex = String::new();
    for b in 0..2 {
        for g in 0..2 {
            for r in 0..2 {
                let vals = [
                    if r == 0 { -0.5f32 } else { 2.5f32 },
                    if g == 0 { -0.5f32 } else { 2.5f32 },
                    if b == 0 { -0.5f32 } else { 2.5f32 },
                ];
                for v in vals {
                    for byte in v.to_le_bytes() {
                        hdr_hex.push_str(&format!("{byte:02X}"));
                    }
                }
            }
        }
    }
    let hdr_look = format!("<look><LUT><size>\"2\"</size><data>{hdr_hex}</data></LUT></look>");
    let hdr_lut = Lut3D::from_look_str(&hdr_look, "HdrLook").expect("parse hdr .look");
    assert_eq!(
        hdr_lut.size, 33,
        "out-of-range .look must resample unclamped onto 33^3 grid"
    );
    let (mr, mg, mb) = hdr_lut.sample(0.5, 0.5, 0.5);
    assert!(
        mr > 0.98 && mg > 0.98 && mb > 0.98,
        "unclamped midpoint between -0.5 and 2.5 must be 1.0 (not premature-clamped 0.5), got ({mr}, {mg}, {mb})"
    );
    let (lr, _, _) = hdr_lut.sample(0.25, 0.25, 0.25);
    assert!(
        (lr - 0.25).abs() < 0.03,
        "unclamped 0.25 between -0.5 and 2.5 must be 0.25, got {lr}"
    );

    // 2. All 7 Photoshop .look XML LUTs on this Mac
    let ps_dir = std::path::Path::new("/Applications/Adobe Photoshop 2026/Presets/3DLUTs");
    if ps_dir.exists() {
        let mut look_count = 0usize;
        for entry in std::fs::read_dir(ps_dir).expect("read ps dir").flatten() {
            let path = entry.path();
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();
            if ext == "look" {
                let parsed = Lut3D::from_file(&path)
                    .unwrap_or_else(|e| panic!("Failed to parse {}: {e}", path.display()));
                assert!(parsed.size >= 4, "invalid size in {}", path.display());
                let (r, g, b) = parsed.sample(0.5, 0.5, 0.5);
                assert!(r.is_finite() && g.is_finite() && b.is_finite());
                look_count += 1;
            }
        }
        assert!(
            look_count >= 7,
            "expected all 7 Photoshop .look LUTs to parse, got {look_count}"
        );
    }

    // 3. All 44 ON1 Extras .cube LUTs on this Mac (recursively across category subfolders)
    let on1_dir = std::path::Path::new("/Library/Application Support/ON1/Extras 2026/LUTs");
    if on1_dir.exists() {
        fn walk_luts(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            let Ok(rd) = std::fs::read_dir(dir) else {
                return;
            };
            for entry in rd.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    walk_luts(&p, out);
                } else if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
                    let low = ext.to_ascii_lowercase();
                    if low == "cube" || low == "3dl" || low == "look" {
                        out.push(p);
                    }
                }
            }
        }
        let mut on1_files = Vec::new();
        walk_luts(on1_dir, &mut on1_files);
        for path in &on1_files {
            let parsed = Lut3D::from_file(path)
                .unwrap_or_else(|e| panic!("Failed to parse ON1 LUT {}: {e}", path.display()));
            assert!(parsed.size >= 8);
            let (r, g, b) = parsed.sample(0.35, 0.55, 0.72);
            assert!(r.is_finite() && g.is_finite() && b.is_finite());
        }
        assert!(
            on1_files.len() >= 40,
            "expected 44 ON1 .cube LUTs, got {}",
            on1_files.len()
        );
    }
}

#[test]
fn exif_orientation_6_jpeg_loads_upright() {
    // Encode a 20x10 landscape JPEG where the top-left 6x4 block is bright red and the rest is blue,
    // then splice a valid APP1 EXIF Orientation=6 (Rotate 90 CW) header immediately after SOI (FF D8).
    let raw_img = RgbImage::from_fn(20, 10, |x, y| {
        if x < 6 && y < 4 {
            Rgb([245, 20, 20])
        } else {
            Rgb([20, 40, 220])
        }
    });
    let mut jpeg_buf: Vec<u8> = Vec::new();
    {
        let mut cursor = std::io::Cursor::new(&mut jpeg_buf);
        let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut cursor, 98);
        enc.encode(
            raw_img.as_raw(),
            raw_img.width(),
            raw_img.height(),
            image::ExtendedColorType::Rgb8,
        )
        .expect("encode jpeg");
    }
    assert_eq!(&jpeg_buf[0..2], &[0xFF, 0xD8]);

    // Minimal valid big-endian TIFF/EXIF APP1 payload with 1 IFD0 entry: Tag 0x0112 (Orientation), SHORT=3, count=1, value=6
    let exif_payload: Vec<u8> = vec![
        b'E', b'x', b'i', b'f', 0x00, 0x00, // Exif\0\0
        b'M', b'M', 0x00, 0x2A, // Big-endian TIFF magic
        0x00, 0x00, 0x00, 0x08, // IFD0 offset = 8
        0x00, 0x01, // 1 IFD entry
        0x01, 0x12, // Tag: Orientation (0x0112)
        0x00, 0x03, // Type: SHORT
        0x00, 0x00, 0x00, 0x01, // Count: 1
        0x00, 0x06, 0x00, 0x00, // Value: 6 (Rotate 90 CW)
        0x00, 0x00, 0x00, 0x00, // Next IFD offset = 0
    ];
    let seg_len = (exif_payload.len() + 2) as u16;
    let mut with_exif = Vec::with_capacity(jpeg_buf.len() + exif_payload.len() + 4);
    with_exif.extend_from_slice(&[0xFF, 0xD8, 0xFF, 0xE1]);
    with_exif.extend_from_slice(&seg_len.to_be_bytes());
    with_exif.extend_from_slice(&exif_payload);
    with_exif.extend_from_slice(&jpeg_buf[2..]);

    let tmp_path = std::env::temp_dir().join(format!("tphoto_orient6_{}.jpg", std::process::id()));
    std::fs::write(&tmp_path, &with_exif).expect("write orient6 jpeg");

    let loaded = crate::io::load_image(&tmp_path).expect("load orient6 jpeg");
    let _ = std::fs::remove_file(&tmp_path);

    // 20x10 rotated 90 CW MUST become 10x20 upright portrait, with top-left red now at top-right (x=8, y=1)!
    assert_eq!(loaded.dimensions(), (10, 20));
    let top_right = loaded.get_pixel(8, 1).0;
    let bottom_left = loaded.get_pixel(1, 18).0;
    assert!(
        top_right[0] > 180 && top_right[2] < 80,
        "expected red block rotated to top-right, got {:?}",
        top_right
    );
    assert!(
        bottom_left[2] > 150 && bottom_left[0] < 80,
        "expected blue background at bottom-left, got {:?}",
        bottom_left
    );
}

#[test]
fn newly_wired_params_and_heal_spots_produce_visible_expected_changes() {
    // 1. Chromatic aberration defringe removes purple edge fringe
    let fringe_img = RgbImage::from_fn(48, 48, |x, _| {
        if x < 22 {
            Rgb([240, 240, 240])
        } else if x == 22 || x == 23 {
            Rgb([220, 20, 220]) // purple CA fringe right at high-contrast edge!
        } else {
            Rgb([20, 20, 20])
        }
    });
    let mut ca_params = DevelopParams::default();
    ca_params.effects.chromatic_fix = 100.0;
    let ca_out = process_image(&fringe_img, &ca_params).expect("ca defringe");
    let before_purple = fringe_img.get_pixel(22, 24).0;
    let after_purple = ca_out.get_pixel(22, 24).0;
    let before_excess = (before_purple[0].min(before_purple[2]) as i32) - (before_purple[1] as i32);
    let after_excess = (after_purple[0].min(after_purple[2]) as i32) - (after_purple[1] as i32);
    assert!(
        after_excess < before_excess - 40,
        "chromatic_fix should sharply reduce purple edge excess: before={before_excess}, after={after_excess}"
    );

    // 2. Vignette roundness (-100 boxy vs +100 circular) produces distinct corner falloff
    let gray = RgbImage::from_pixel(64, 64, Rgb([180, 180, 180]));
    let mut vig_box = DevelopParams::default();
    vig_box.effects.vignette_amount = -80.0;
    vig_box.effects.vignette_roundness = -100.0;
    let mut vig_round = vig_box.clone();
    vig_round.effects.vignette_roundness = 100.0;
    let out_box = process_image(&gray, &vig_box).expect("vig box");
    let out_round = process_image(&gray, &vig_round).expect("vig round");
    let corner_box = out_box.get_pixel(52, 52).0[0];
    let corner_round = out_round.get_pixel(52, 52).0[0];
    assert!(
        corner_box > corner_round + 20,
        "boxy vignette (-100) must keep diagonal corners brighter than round (+100): box={corner_box}, round={corner_round}"
    );

    // 3. Grain roughness & sharpen_detail / sharpen_radius alter pixel output cleanly
    let mut g_low = DevelopParams::default();
    g_low.effects.grain_amount = 65.0;
    g_low.effects.grain_roughness = 0.0;
    let mut g_high = g_low.clone();
    g_high.effects.grain_roughness = 100.0;
    let out_gl = process_image(&gray, &g_low).expect("grain low");
    let out_gh = process_image(&gray, &g_high).expect("grain high");
    let grain_diff: i32 = out_gl
        .pixels()
        .zip(out_gh.pixels())
        .map(|(a, b)| (a.0[0] as i32 - b.0[0] as i32).abs())
        .sum();
    assert!(
        grain_diff > 500,
        "grain_roughness must affect grain distribution"
    );

    let checker = RgbImage::from_fn(48, 48, |x, y| {
        let v = if ((x / 3) + (y / 3)) % 2 == 0 {
            160
        } else {
            90
        };
        Rgb([v, v, v])
    });
    let mut sh_a = DevelopParams::default();
    sh_a.detail.sharpen_amount = 80.0;
    sh_a.detail.sharpen_detail = 0.0;
    let mut sh_b = sh_a.clone();
    sh_b.detail.sharpen_detail = 100.0;
    let out_sha = process_image(&checker, &sh_a).expect("sh a");
    let out_shb = process_image(&checker, &sh_b).expect("sh b");
    let sh_diff: i32 = out_sha
        .pixels()
        .zip(out_shb.pixels())
        .map(|(a, b)| (a.0[0] as i32 - b.0[0] as i32).abs())
        .sum();
    assert!(
        sh_diff > 300,
        "sharpen_detail must scale sharpening strength"
    );

    // 4. Non-destructive Spot Healing removes a dark blemish from uniform skin background
    let blemish = RgbImage::from_fn(64, 64, |x, y| {
        let dx = x as i32 - 32;
        let dy = y as i32 - 32;
        if dx * dx + dy * dy <= 16 {
            Rgb([30, 20, 20]) // dark spot in center
        } else {
            Rgb([210, 170, 150]) // clean surrounding skin
        }
    });
    let mut heal_p = DevelopParams::default();
    heal_p.heal_spots.push(crate::params::HealSpot {
        id: "spot-1".into(),
        x: 0.5,
        y: 0.5,
        source_x: 0.25,
        source_y: 0.5,
        radius: 0.10,
        feather: 40.0,
        opacity: 100.0,
        heal_mode: true,
    });
    let healed = process_image(&blemish, &heal_p).expect("spot heal");
    let center = healed.get_pixel(32, 32).0;
    assert!(
        center[0] > 180 && center[1] > 140,
        "spot heal must seamlessly remove dark blemish at center, got {:?}",
        center
    );
}

#[test]
fn phase1_linear_cat16_agx_and_point_color_and_lens_work() {
    // 1. CAT16 Linear WB + AgX highlight shoulder protects highlights without clipping channels abruptly
    let bright = RgbImage::from_fn(32, 32, |x, _| {
        let v = (140 + (x * 3).min(115)) as u8;
        Rgb([v, (v as f32 * 0.92) as u8, (v as f32 * 0.80) as u8])
    });
    let linear_p = DevelopParams {
        linear_color_science: true,
        temperature: 26.0,
        tint: -10.0,
        exposure: 1.1,
        ..DevelopParams::default()
    };
    let out_lin = process_image(&bright, &linear_p).expect("linear cat16");
    let px_hi = out_lin.get_pixel(30, 16).0;
    assert!(
        px_hi[0] >= px_hi[1] && px_hi[1] >= px_hi[2],
        "AgX linear highlight rolloff should preserve warm hue order, got {:?}",
        px_hi
    );

    // 2. Point Color selectively shifts warm orange patch while leaving cool blue patch untouched
    let split = RgbImage::from_fn(32, 16, |x, _| {
        if x < 16 {
            Rgb([220, 128, 64]) // warm orange ~25 deg
        } else {
            Rgb([42, 118, 224]) // cool blue ~215 deg
        }
    });
    let mut pc_p = DevelopParams::default();
    pc_p.point_colors.push(crate::params::PointColorSwatch {
        src_hue: 25.0,
        src_sat: 0.70,
        src_lum: 0.56,
        hue_shift: 45.0,
        sat_shift: 20.0,
        lum_shift: 10.0,
        range: 35.0,
        ..crate::params::PointColorSwatch::default()
    });
    let out_pc = process_image(&split, &pc_p).expect("point color");
    let orig_orange = split.get_pixel(4, 8).0;
    let new_orange = out_pc.get_pixel(4, 8).0;
    let orig_blue = split.get_pixel(24, 8).0;
    let new_blue = out_pc.get_pixel(24, 8).0;
    let orange_delta: i32 = (0..3)
        .map(|c| (orig_orange[c] as i32 - new_orange[c] as i32).abs())
        .sum();
    let blue_delta: i32 = (0..3)
        .map(|c| (orig_blue[c] as i32 - new_blue[c] as i32).abs())
        .sum();
    assert!(
        orange_delta > 25,
        "Point Color must visibly shift targeted orange swatch, delta={orange_delta}"
    );
    assert!(
        blue_delta <= 2,
        "Point Color must not leak into untargeted blue swatch, delta={blue_delta}"
    );

    // 3. Lens distortion & optical vignette modify image cleanly without NaNs or out-of-bounds
    let mut lens_p = DevelopParams::default();
    lens_p.effects.lens_distortion = 48.0;
    lens_p.effects.lens_vignette = 65.0;
    let out_lens = process_image(&gradient_test_image(48, 36), &lens_p).expect("lens");
    assert_eq!(out_lens.dimensions(), (48, 36));
    let corner_base = gradient_test_image(48, 36).get_pixel(0, 0).0[0];
    let corner_corr = out_lens.get_pixel(0, 0).0[0];
    assert!(corner_corr >= corner_base);
}

#[test]
fn phase1_adobe_xmp_rgbtable_and_looktable_decode_real_files() {
    let artistic = std::path::Path::new(
        "/Library/Application Support/Adobe/CameraRaw/Settings/Artistic 01.xmp",
    );
    if artistic.exists() {
        let xml = std::fs::read_to_string(artistic).expect("read Artistic 01.xmp");
        let lut = Lut3D::from_adobe_xmp_table(&xml, "Artistic 01")
            .expect("decode Adobe RGBTable from Artistic 01.xmp");
        assert_eq!(lut.size, 32);
        let (r, g, b) = lut.sample(0.5, 0.5, 0.5);
        assert!(r.is_finite() && g.is_finite() && b.is_finite());
        assert!((0.0..=1.0).contains(&r) && (0.0..=1.0).contains(&g) && (0.0..=1.0).contains(&b));
        // Also verify resolve_lut("xmp-table:<path>") works end-to-end
        let resolved =
            resolve_lut(&format!("xmp-table:{}", artistic.display())).expect("resolve xmp-table");
        assert_eq!(resolved.size, 32);
    }

    let adaptive = std::path::Path::new(
        "/Library/Application Support/Adobe/CameraRaw/Settings/Adaptive Color.xmp",
    );
    if adaptive.exists() {
        let xml = std::fs::read_to_string(adaptive).expect("read Adaptive Color.xmp");
        let lut = Lut3D::from_adobe_xmp_table(&xml, "Adaptive Color")
            .expect("decode Adobe LookTable from Adaptive Color.xmp");
        assert!(lut.size >= 17);
        let (r, g, b) = lut.sample(0.65, 0.42, 0.28);
        assert!(r.is_finite() && g.is_finite() && b.is_finite());
    }
}

#[cfg(target_os = "macos")]
#[test]
fn phase1_native_macos_f32_decode_and_16bit_icc_export() {
    use crate::io::{
        export_image_f32, load_image_f32, probe_image_dimensions, ExportColorSpace, ExportFormat,
        ExportOptions,
    };
    use crate::pipeline::process_image_f32;

    let tmp_dir = std::env::temp_dir().join(format!("tphoto_p1_io_{}", std::process::id()));
    std::fs::create_dir_all(&tmp_dir).expect("mkdir");
    let src_path = tmp_dir.join("src.png");
    gradient_test_image(64, 48)
        .save(&src_path)
        .expect("save src");

    // 1. Zero-decode dimension probe via CGImageSource
    let (pw, ph) = probe_image_dimensions(&src_path).expect("probe dims");
    assert_eq!((pw, ph), (64, 48));

    // 2. Native CoreImage float32 decode -> float32 pipeline
    let f32_img = load_image_f32(&src_path, 0, false).expect("load f32");
    assert_eq!((f32_img.width, f32_img.height), (64, 48));
    let params = DevelopParams {
        linear_color_science: true,
        exposure: 0.25,
        ..DevelopParams::default()
    };
    let out_f32 = process_image_f32(&f32_img, &params).expect("process f32");

    // 3. Export 16-bit PNG with Display P3 ICC + Watermark
    let png16_path = tmp_dir.join("out_16bit_p3.png");
    export_image_f32(
        &out_f32,
        &png16_path,
        &ExportOptions {
            format: ExportFormat::Png16,
            color_space: ExportColorSpace::DisplayP3,
            watermark_text: Some("T-Photo 16b".into()),
            ..ExportOptions::default()
        },
    )
    .expect("export png16");
    let png_bytes = std::fs::read(&png16_path).expect("read png16");
    assert!(png_bytes.len() > 100);
    // PNG IHDR bit depth byte is at offset 24 (8-byte sig + 4 len + 4 "IHDR" + 4 w + 4 h = 24)
    assert_eq!(png_bytes[24], 16, "PNG16 must encode true 16-bit depth");

    // 4. Export 16-bit TIFF with AdobeRGB + HEIC + ISO HDR Gain Map JPEG
    let tiff16_path = tmp_dir.join("out_16bit.tiff");
    export_image_f32(
        &out_f32,
        &tiff16_path,
        &ExportOptions {
            format: ExportFormat::Tiff16,
            color_space: ExportColorSpace::AdobeRgb,
            ..ExportOptions::default()
        },
    )
    .expect("export tiff16");
    assert!(std::fs::metadata(&tiff16_path).expect("tiff meta").len() > 100);

    let heic_path = tmp_dir.join("out.heic");
    export_image_f32(
        &out_f32,
        &heic_path,
        &ExportOptions {
            format: ExportFormat::Heic,
            color_space: ExportColorSpace::DisplayP3,
            ..ExportOptions::default()
        },
    )
    .expect("export heic");
    assert!(std::fs::metadata(&heic_path).expect("heic meta").len() > 100);

    let hdr_path = tmp_dir.join("out_hdr.jpg");
    let hdr_result = export_image_f32(
        &out_f32,
        &hdr_path,
        &ExportOptions {
            format: ExportFormat::HdrJpeg,
            color_space: ExportColorSpace::DisplayP3,
            ..ExportOptions::default()
        },
    );
    if hdr_result
        .as_ref()
        .is_err_and(|e| e.to_string().contains("requires macOS 15"))
    {
        assert!(!hdr_path.exists());
    } else {
        hdr_result.expect("export hdr jpeg");
        let jpeg = std::fs::read(&hdr_path).expect("read hdr jpeg");
        let iso = b"urn:iso:std:iso:ts:21496:-1";
        assert!(
            jpeg.windows(iso.len()).any(|w| w == iso),
            "ISO gain map missing"
        );
    }

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn phase2_rle_codec_guided_filter_brush_and_horizon_detection() {
    use crate::params::BrushStroke;
    use crate::vision::{
        decode_alpha_rle_b64, detect_horizon_and_smart_crop, encode_alpha_rle_b64,
        rasterize_brush_strokes, refine_alpha_guided_filter,
    };

    // 1. PackBits RLE + Base64 lossless roundtrip across runs & literals
    let mut alpha = vec![0u8; 32 * 24];
    for y in 0..24usize {
        for x in 0..32usize {
            alpha[y * 32 + x] = if (6..26).contains(&x) && (4..20).contains(&y) {
                255
            } else if x == 5 {
                ((y * 11) % 255) as u8
            } else {
                0
            };
        }
    }
    let encoded = encode_alpha_rle_b64(&alpha);
    assert!(
        encoded.len() < alpha.len(),
        "RLE should compress constant matte regions"
    );
    let decoded = decode_alpha_rle_b64(&encoded, alpha.len());
    assert_eq!(decoded, Some(alpha));

    // 2. Guided-Filter edge-aware alpha matting preserves sharp contrast boundary
    let guide = RgbImage::from_fn(32, 24, |x, _| {
        if x < 16 {
            Rgb([220, 220, 220])
        } else {
            Rgb([24, 24, 24])
        }
    });
    let rough: Vec<u8> = (0..24)
        .flat_map(|_| (0..32).map(|x| if x < 16 { 245u8 } else { 10u8 }))
        .collect();
    let refined = refine_alpha_guided_filter(&guide, &rough, 2);
    assert_eq!(refined.len(), 32 * 24);
    assert!(refined[12 * 32 + 4] > 210);
    assert!(refined[12 * 32 + 28] < 45);

    // 3. Brush stroke rasterization (paint + erase)
    let strokes = vec![
        BrushStroke {
            points: vec![[0.2, 0.5], [0.8, 0.5]],
            radius: 0.15,
            feather: 30.0,
            flow: 100.0,
            erase: false,
            auto_mask: false,
        },
        BrushStroke {
            points: vec![[0.5, 0.5]],
            radius: 0.08,
            feather: 10.0,
            flow: 100.0,
            erase: true,
            auto_mask: false,
        },
    ];
    let matte = rasterize_brush_strokes(&strokes, 64, 64, 1.0);
    assert!(
        matte[32 * 64 + 16] > 200,
        "painted region must be near-opaque"
    );
    assert!(
        matte[32 * 64 + 32] < 40,
        "erased center hole must be cleared"
    );
    assert_eq!(matte[4 * 64 + 4], 0, "unpainted corner must remain 0");

    // 4. Horizon & smart crop detection runs cleanly on tilted synthetic horizon
    let tilted = RgbImage::from_fn(120, 90, |x, y| {
        let horizon = 45.0 + (x as f32 - 60.0) * 0.07; // ~4 deg tilt
        if (y as f32) < horizon {
            Rgb([140, 185, 235])
        } else {
            Rgb([42, 68, 48])
        }
    });
    let sug = detect_horizon_and_smart_crop(&tilted);
    assert!(sug.straighten_deg.is_finite());
    assert!(sug.crop_right > sug.crop_left && sug.crop_bottom > sug.crop_top);
}

#[test]
fn phase2_deband_portrait_lens_blur_and_patchmatch_object_removal() {
    use crate::ai_ops::inpaint_object_removal;
    use crate::params::{BrushStroke, MaskCombineOp, OpticalLensBlurParams, PortraitParams};
    use crate::vision::encode_alpha_rle_b64;

    // 1. PatchMatch Object Removal seamlessly removes a black occluder block from a smooth sky gradient
    let occluded = RgbImage::from_fn(96, 64, |x, y| {
        if (40..56).contains(&x) && (24..40).contains(&y) {
            Rgb([8, 8, 8])
        } else {
            let r = (120.0 + (x as f32 / 96.0) * 40.0) as u8;
            let g = (160.0 + (y as f32 / 64.0) * 30.0) as u8;
            Rgb([r, g, 215])
        }
    });
    let mut hole_mask = vec![0u8; 96 * 64];
    for y in 23..41usize {
        for x in 39..57usize {
            hole_mask[y * 96 + x] = 255;
        }
    }
    let clean = inpaint_object_removal(&occluded, &hole_mask);
    let center_px = clean.get_pixel(48, 32).0;
    assert!(
        center_px[0] > 90 && center_px[1] > 125 && center_px[2] > 175,
        "PatchMatch must fill the dark occluder with surrounding sky gradient, got {center_px:?}"
    );

    // 2. Full Stage 1b/2b/2c/3c pipeline with RasterMask, Subtract combine_op, Deband, Portrait & Lens Blur
    let portrait_img = RgbImage::from_fn(80, 80, |x, y| {
        // Warm skin patch with a dark blemish dot + cool background with specular highlight
        if (20..60).contains(&x) && (16..64).contains(&y) {
            if (x as i32 - 40).abs() <= 1 && (y as i32 - 40).abs() <= 1 {
                Rgb([120, 72, 60])
            } else {
                Rgb([214, 162, 134])
            }
        } else if x == 8 && y == 8 {
            Rgb([255, 252, 240])
        } else {
            Rgb([36, 74, 128])
        }
    });
    let mut alpha = vec![0u8; 40 * 40];
    for y in 8..32usize {
        for x in 10..30usize {
            alpha[y * 40 + x] = 255;
        }
    }
    let rle = encode_alpha_rle_b64(&alpha);
    let mut params = DevelopParams::default();
    params.detail.deband = 48.0;
    params.portrait = PortraitParams {
        skin_smooth_low: 65.0,
        skin_texture_keep: 60.0,
        blemish_remove: 75.0,
        dark_circle_remove: 40.0,
        skin_tone_even: 50.0,
        shine_remove: 45.0,
        teeth_whiten: 35.0,
        eye_enhance: 45.0,
        face_boxes: vec![[0.2, 0.18, 0.6, 0.62]],
    };
    params.lens_blur = OpticalLensBlurParams {
        enabled: true,
        blur_amount: 55.0,
        focal_distance: 0.88,
        blade_count: 7,
        cats_eye: 30.0,
        specular_bloom: 45.0,
        depth_mask_rle_b64: rle.clone(),
        depth_mask_w: 40,
        depth_mask_h: 40,
    };
    params.masks.push(LocalMask {
        id: "r1".into(),
        name: "Subject Raster".into(),
        enabled: true,
        inverted: false,
        opacity: 90.0,
        combine_op: MaskCombineOp::Add,
        shape: MaskShape::RasterMask {
            width: 40,
            height: 40,
            alpha_rle_b64: rle,
            feather: 12.0,
        },
        exposure: 0.35,
        ..LocalMask::default()
    });
    params.masks.push(LocalMask {
        id: "b1".into(),
        name: "Subtract Brush".into(),
        enabled: true,
        inverted: false,
        opacity: 100.0,
        combine_op: MaskCombineOp::Subtract,
        shape: MaskShape::BrushStrokes {
            strokes: vec![BrushStroke {
                points: vec![[0.5, 0.5]],
                radius: 0.12,
                feather: 30.0,
                flow: 100.0,
                erase: false,
                auto_mask: false,
            }],
        },
        exposure: -0.25,
        ..LocalMask::default()
    });

    let out = process_image(&portrait_img, &params).expect("phase 2 pipeline");
    assert_eq!(out.dimensions(), (80, 80));
    let blemish_before = portrait_img.get_pixel(40, 40).0[0];
    let blemish_after = out.get_pixel(40, 40).0[0];
    assert!(
        blemish_after > blemish_before + 15,
        "2-band portrait retouch must lift/blend dark skin blemish: before={blemish_before}, after={blemish_after}"
    );
}

#[test]
fn phase4_film_lab_cmy_subtractive_and_effect_stack_blending() {
    use crate::params::{EffectBlendMode, EffectLayer, FilmLabParams};

    let neutral = RgbImage::from_pixel(32, 32, Rgb([145, 145, 145]));

    // 1. Subtractive CMY printer lights: Cyan absorbs Red, Magenta absorbs Green, Yellow absorbs Blue
    let cyan_p = DevelopParams {
        film_lab: FilmLabParams {
            enabled: true,
            cmy_cyan: 60.0,
            cmy_magenta: 0.0,
            cmy_yellow: 0.0,
            print_density: 0.0,
            film_compression: 0.0,
            optical_bloom: 0.0,
            rgb_silver_grain: 0.0,
        },
        ..DevelopParams::default()
    };
    let cyan_out = process_image(&neutral, &cyan_p).expect("cyan printer light");
    let cp = cyan_out.get_pixel(16, 16).0;
    assert!(
        cp[0] < cp[1] && cp[0] < cp[2],
        "positive Cyan printer light must subtract Red channel: got {cp:?}"
    );

    let mag_p = DevelopParams {
        film_lab: FilmLabParams {
            enabled: true,
            cmy_magenta: 60.0,
            ..FilmLabParams::default()
        },
        ..DevelopParams::default()
    };
    let mag_out = process_image(&neutral, &mag_p).expect("magenta printer light");
    let mp = mag_out.get_pixel(16, 16).0;
    assert!(
        mp[1] < mp[0] && mp[1] < mp[2],
        "positive Magenta printer light must subtract Green channel: got {mp:?}"
    );

    let yel_p = DevelopParams {
        film_lab: FilmLabParams {
            enabled: true,
            cmy_yellow: 60.0,
            ..FilmLabParams::default()
        },
        ..DevelopParams::default()
    };
    let yel_out = process_image(&neutral, &yel_p).expect("yellow printer light");
    let yp = yel_out.get_pixel(16, 16).0;
    assert!(
        yp[2] < yp[0] && yp[2] < yp[1],
        "positive Yellow printer light must subtract Blue channel: got {yp:?}"
    );

    // 2. Print Density + Highlight Compression + Optical Bloom + RGB Silver Grain
    let grad = gradient_test_image(48, 36);
    let stock_p = DevelopParams {
        film_lab: FilmLabParams {
            enabled: true,
            cmy_cyan: 12.0,
            cmy_magenta: -8.0,
            cmy_yellow: 18.0,
            print_density: 28.0,
            film_compression: 55.0,
            optical_bloom: 40.0,
            rgb_silver_grain: 35.0,
        },
        ..DevelopParams::default()
    };
    let stock_out = process_image(&grad, &stock_p).expect("film stock");
    assert_eq!(stock_out.dimensions(), (48, 36));
    assert_ne!(stock_out.as_raw(), grad.as_raw());

    // 3. Modular Effect Stack respects enabled/opacity & blends all 6 creative effects
    let fx_p = DevelopParams {
        effect_stack: vec![
            EffectLayer {
                id: "fx-1".into(),
                name: "Bleach Bypass".into(),
                kind: "bleach_bypass".into(),
                enabled: true,
                opacity: 80.0,
                intensity: 75.0,
                blend_mode: EffectBlendMode::Overlay,
            },
            EffectLayer {
                id: "fx-2".into(),
                name: "Disabled Matte".into(),
                kind: "matte_lift".into(),
                enabled: false,
                opacity: 100.0,
                intensity: 100.0,
                blend_mode: EffectBlendMode::Normal,
            },
            EffectLayer {
                id: "fx-3".into(),
                name: "Split Warmth".into(),
                kind: "split_warmth".into(),
                enabled: true,
                opacity: 65.0,
                intensity: 80.0,
                blend_mode: EffectBlendMode::SoftLight,
            },
            EffectLayer {
                id: "fx-4".into(),
                name: "Orton Dream".into(),
                kind: "orton_dream".into(),
                enabled: true,
                opacity: 50.0,
                intensity: 60.0,
                blend_mode: EffectBlendMode::Screen,
            },
            EffectLayer {
                id: "fx-5".into(),
                name: "Film Halation".into(),
                kind: "film_halation".into(),
                enabled: true,
                opacity: 45.0,
                intensity: 70.0,
                blend_mode: EffectBlendMode::Normal,
            },
            EffectLayer {
                id: "fx-6".into(),
                name: "Clarity Punch".into(),
                kind: "clarity_punch".into(),
                enabled: true,
                opacity: 40.0,
                intensity: 85.0,
                blend_mode: EffectBlendMode::Multiply,
            },
        ],
        ..DevelopParams::default()
    };
    let fx_out = process_image(&grad, &fx_p).expect("effect stack");
    assert_eq!(fx_out.dimensions(), (48, 36));
    assert_ne!(fx_out.as_raw(), grad.as_raw());

    // Disabled / zero-opacity layers must produce bit-identical identity output
    let noop_p = DevelopParams {
        effect_stack: vec![EffectLayer {
            id: "off".into(),
            name: "Off".into(),
            kind: "matte_lift".into(),
            enabled: false,
            opacity: 100.0,
            intensity: 100.0,
            blend_mode: EffectBlendMode::Normal,
        }],
        ..DevelopParams::default()
    };
    let noop_out = process_image(&neutral, &noop_p).expect("noop stack");
    assert_eq!(noop_out.as_raw(), neutral.as_raw());
}

#[test]
fn phase4_computational_merge_hdr_focus_stack_and_panorama() {
    use crate::merge::{merge_focus_stack, merge_hdr_exposure_fusion, stitch_panorama_horizontal};

    // 1. HDR Exposure Fusion combines underexposed highlight frame + overexposed shadow frame
    let dark = RgbImage::from_fn(48, 32, |x, _| {
        if x < 24 {
            Rgb([8, 10, 12]) // shadows crushed
        } else {
            Rgb([140, 155, 175]) // highlights well-exposed!
        }
    });
    let mid = RgbImage::from_pixel(48, 32, Rgb([110, 118, 126]));
    let bright = RgbImage::from_fn(48, 32, |x, _| {
        if x < 24 {
            Rgb([130, 138, 146]) // shadows well-exposed!
        } else {
            Rgb([254, 254, 255]) // highlights clipped
        }
    });
    let hdr = merge_hdr_exposure_fusion(&[dark, mid, bright]).expect("hdr merge");
    assert_eq!(hdr.dimensions(), (48, 32));
    let left_px = hdr.get_pixel(8, 16).0;
    let right_px = hdr.get_pixel(40, 16).0;
    assert!(
        left_px[0] > 75 && right_px[0] < 225,
        "HDR fusion must preserve well-exposed shadows & highlights: left={left_px:?}, right={right_px:?}"
    );

    // 2. Focus Stack merges left-sharp + right-sharp frames into all-sharp composite
    let left_sharp = RgbImage::from_fn(48, 32, |x, y| {
        if x < 24 {
            if ((x / 2) + (y / 2)) % 2 == 0 {
                Rgb([230, 230, 230])
            } else {
                Rgb([25, 25, 25])
            }
        } else {
            Rgb([128, 128, 128]) // blurry flat right
        }
    });
    let right_sharp = RgbImage::from_fn(48, 32, |x, y| {
        if x >= 24 {
            if ((x / 2) + (y / 2)) % 2 == 0 {
                Rgb([235, 235, 235])
            } else {
                Rgb([20, 20, 20])
            }
        } else {
            Rgb([128, 128, 128]) // blurry flat left
        }
    });
    let stacked = merge_focus_stack(&[left_sharp, right_sharp]).expect("focus stack");
    assert_eq!(stacked.dimensions(), (48, 32));
    let left_diff =
        (stacked.get_pixel(6, 10).0[0] as i32 - stacked.get_pixel(8, 10).0[0] as i32).abs();
    let right_diff =
        (stacked.get_pixel(32, 10).0[0] as i32 - stacked.get_pixel(34, 10).0[0] as i32).abs();
    assert!(
        left_diff > 100 && right_diff > 100,
        "Focus stack must keep crisp contrast on both halves: left_diff={left_diff}, right_diff={right_diff}"
    );

    // 3. Horizontal Panorama stitches two overlapping crops from a wide synthetic scene
    let wide = RgbImage::from_fn(140, 48, |x, y| {
        let wave = (((x as f32 * 0.22).sin() * 0.5 + 0.5) * 160.0) as u8;
        let stripe = if (x % 14) < 4 { 40u8 } else { 0u8 };
        let r = wave.saturating_add(stripe);
        let g = ((y as f32 / 48.0) * 190.0) as u8;
        let b = ((x as f32 / 140.0) * 210.0) as u8;
        Rgb([r, g, b])
    });
    let f1 = image::imageops::crop_imm(&wide, 0, 0, 90, 48).to_image();
    let f2 = image::imageops::crop_imm(&wide, 50, 0, 90, 48).to_image();
    let pano = stitch_panorama_horizontal(&[f1, f2]).expect("panorama stitch");
    assert!(
        pano.width() > 110 && pano.width() <= 160,
        "Panorama width should exceed single frame (90px) and approximate 140px, got {}",
        pano.width()
    );
    assert_eq!(pano.height(), 48);
}

#[test]
fn phase5_annotations_arrow_badge_blur_mosaic_text_and_logo_overlay() {
    use crate::params::{AnnotationItem, AnnotationKind, LogoOverlayParams};
    use image::{Rgba, RgbaImage};

    // High-frequency checkerboard background so BlurBox and MosaicBox effects are sharply measurable
    let checker = RgbImage::from_fn(240, 180, |x, y| {
        if ((x / 3) + (y / 3)) % 2 == 0 {
            Rgb([220, 224, 230])
        } else {
            Rgb([32, 36, 44])
        }
    });

    // Build a temporary RGBA PNG brand logo (opaque crimson square with white cross)
    let tmp_logo = std::env::temp_dir().join(format!("tphoto_p5_logo_{}.png", std::process::id()));
    let logo_img = RgbaImage::from_fn(48, 48, |x, y| {
        if (x as i32 - 24).abs() <= 4 || (y as i32 - 24).abs() <= 4 {
            Rgba([255, 255, 255, 255])
        } else {
            Rgba([244, 63, 94, 235])
        }
    });
    logo_img.save(&tmp_logo).expect("save temp brand logo png");

    let params = DevelopParams {
        annotations: vec![
            // BlurBox in top-left quadrant
            AnnotationItem {
                id: "a-blur".into(),
                kind: AnnotationKind::BlurBox,
                visible: true,
                x1: 0.05,
                y1: 0.05,
                x2: 0.42,
                y2: 0.42,
                strength: 85.0,
                ..AnnotationItem::default()
            },
            // MosaicBox in top-right quadrant
            AnnotationItem {
                id: "a-mosaic".into(),
                kind: AnnotationKind::MosaicBox,
                visible: true,
                x1: 0.55,
                y1: 0.05,
                x2: 0.92,
                y2: 0.42,
                strength: 70.0,
                ..AnnotationItem::default()
            },
            // Crimson Arrow across middle
            AnnotationItem {
                id: "a-arrow".into(),
                kind: AnnotationKind::Arrow,
                visible: true,
                x1: 0.12,
                y1: 0.58,
                x2: 0.52,
                y2: 0.58,
                color: "#F43F5E".into(),
                stroke_width: 6.0,
                double_arrow: true,
                ..AnnotationItem::default()
            },
            // Numbered Step Badge
            AnnotationItem {
                id: "a-step".into(),
                kind: AnnotationKind::StepBadge,
                visible: true,
                x1: 0.25,
                y1: 0.80,
                x2: 0.25,
                y2: 0.80,
                color: "#10B981".into(),
                number: 3,
                font_size: 7.0,
                ..AnnotationItem::default()
            },
            // Highlight Rect & Ellipse & Line
            AnnotationItem {
                id: "a-rect".into(),
                kind: AnnotationKind::Rect,
                visible: true,
                x1: 0.45,
                y1: 0.65,
                x2: 0.65,
                y2: 0.88,
                color: "#38BDF8".into(),
                fill_opacity: 35.0,
                stroke_width: 4.5,
                ..AnnotationItem::default()
            },
            AnnotationItem {
                id: "a-ellipse".into(),
                kind: AnnotationKind::Ellipse,
                visible: true,
                x1: 0.68,
                y1: 0.64,
                x2: 0.86,
                y2: 0.88,
                color: "#F59E0B".into(),
                stroke_width: 4.0,
                ..AnnotationItem::default()
            },
            // UTF-8 Vietnamese Text Callout
            AnnotationItem {
                id: "a-text".into(),
                kind: AnnotationKind::Text,
                visible: true,
                x1: 0.50,
                y1: 0.52,
                x2: 0.50,
                y2: 0.52,
                color: "#FFFFFF".into(),
                bg_color: "#0F1116".into(),
                text: "Điểm nhấn 1".into(),
                font_size: 5.5,
                ..AnnotationItem::default()
            },
        ],
        logo_overlay: LogoOverlayParams {
            enabled: true,
            logo_path: tmp_logo.to_string_lossy().to_string(),
            anchor: "bottom_right".into(),
            scale: 22.0,
            opacity: 95.0,
            rotation: 0.0,
            margin: 3.0,
            blend_mode: "normal".into(),
            ..LogoOverlayParams::default()
        },
        ..DevelopParams::default()
    };

    let out = process_image(&checker, &params).expect("phase 5 annotations + logo");
    assert_eq!(out.dimensions(), (240, 180));

    // Verify BlurBox drastically reduced local checkerboard variance inside (20..90, 16..68)
    let region_std = |img: &RgbImage, x0: u32, y0: u32, x1: u32, y1: u32| -> f32 {
        let mut sum = 0.0f64;
        let mut sum2 = 0.0f64;
        let mut n = 0.0f64;
        for y in y0..y1 {
            for x in x0..x1 {
                let v = img.get_pixel(x, y).0[0] as f64;
                sum += v;
                sum2 += v * v;
                n += 1.0;
            }
        }
        let mean = sum / n.max(1.0);
        ((sum2 / n.max(1.0)) - mean * mean).max(0.0).sqrt() as f32
    };
    let before_std = region_std(&checker, 22, 16, 88, 66);
    let after_blur_std = region_std(&out, 22, 16, 88, 66);
    assert!(
        after_blur_std < before_std * 0.35,
        "BlurBox must strongly blur checkerboard: before_std={before_std:.1}, after={after_blur_std:.1}"
    );

    // Verify MosaicBox flattened adjacent pixels within a block
    let mosaic_changed = (140..210).any(|x| out.get_pixel(x, 36).0 != checker.get_pixel(x, 36).0);
    assert!(
        mosaic_changed,
        "MosaicBox must pixelate top-right target box"
    );

    // Verify Crimson Arrow shaft drew red-dominant pixels along y=104
    let arrow_px = out.get_pixel(72, 104).0;
    assert!(
        arrow_px[0] > 180 && arrow_px[0] > arrow_px[1].saturating_add(80),
        "Arrow shaft must render crimson stroke, got {arrow_px:?}"
    );

    // Verify StepBadge center rendered green circle or white numeral
    let badge_edge = out.get_pixel(54, 144).0;
    assert!(
        badge_edge[1] > 120,
        "StepBadge must render green fill/badge pixels, got {badge_edge:?}"
    );

    // Verify Brand Logo composited near bottom-right corner
    let mut logo_red_hits = 0usize;
    for y in 132..176 {
        for x in 190..236 {
            let p = out.get_pixel(x, y).0;
            if p[0] > 190 && p[0] > p[1].saturating_add(90) {
                logo_red_hits += 1;
            }
        }
    }
    assert!(
        logo_red_hits > 120,
        "Brand PNG logo must composite visibly at bottom_right, hits={logo_red_hits}"
    );

    // Verify Tile + Multiply watermark mode runs cleanly across full canvas
    let tile_params = DevelopParams {
        logo_overlay: LogoOverlayParams {
            enabled: true,
            logo_path: tmp_logo.to_string_lossy().to_string(),
            anchor: "tile".into(),
            scale: 18.0,
            opacity: 60.0,
            rotation: -20.0,
            margin: 4.0,
            blend_mode: "multiply".into(),
            ..LogoOverlayParams::default()
        },
        ..DevelopParams::default()
    };
    let white_bg = RgbImage::from_pixel(160, 120, Rgb([245, 245, 245]));
    let tiled = process_image(&white_bg, &tile_params).expect("tiled multiply logo");
    assert_ne!(tiled.as_raw(), white_bg.as_raw());

    let _ = std::fs::remove_file(&tmp_logo);
}

#[test]
fn phase5_multiscale_pyramid_inpaint_removes_bright_object_seamlessly() {
    use crate::ai_ops::inpaint_object_removal;

    // Textured blue-teal ocean gradient with a stark bright red buoy right in the center
    let scene = RgbImage::from_fn(140, 100, |x, y| {
        let base_r = (32.0 + (x as f32 / 140.0) * 28.0) as u8;
        let base_g = (96.0 + (y as f32 / 100.0) * 44.0) as u8;
        let base_b = (158.0 + ((x as f32 * 0.25).sin() * 6.0)) as u8;
        let dx = x as i32 - 70;
        let dy = y as i32 - 50;
        if dx * dx + dy * dy <= 11 * 11 {
            Rgb([245, 24, 24])
        } else {
            Rgb([base_r, base_g, base_b])
        }
    });
    let mut mask = vec![0u8; 140 * 100];
    for y in 38..=62usize {
        for x in 58..=82usize {
            let dx = x as i32 - 70;
            let dy = y as i32 - 50;
            if dx * dx + dy * dy <= 12 * 12 {
                mask[y * 140 + x] = 255;
            }
        }
    }

    let cleaned = inpaint_object_removal(&scene, &mask);
    let center = cleaned.get_pixel(70, 50).0;
    assert!(
        center[0] < 95 && center[2] > 125,
        "3-level Pyramid PatchMatch + Harmonic blend must erase bright red buoy into ocean gradient, got {center:?}"
    );
}

#[test]
fn export_avif_has_correct_container_and_protects_source() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let path = tmp.path().join("test.avif");
    let image = image::RgbImage::from_pixel(32, 32, image::Rgb([100, 45, 11]));
    let mut options = crate::ExportOptions {
        format: crate::ExportFormat::Avif,
        ..Default::default()
    };
    crate::export_image(&image, &path, &options).expect("AVIF export");
    let bytes = std::fs::read(&path).expect("AVIF bytes");
    assert_eq!(&bytes[4..12], b"ftypavif");
    options.source_path_for_metadata = Some(path.display().to_string());
    assert!(crate::export_image(&image, &path, &options).is_err());
    assert_eq!(std::fs::read(path).expect("preserved"), bytes);
}

#[test]
fn compressed_masks_cannot_reserve_unbounded_memory() {
    assert!(crate::vision::decode_alpha_rle_b64("AA==", usize::MAX).is_none());
}

#[test]
fn concurrent_batch_exports_preserve_previous_files() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let path = tmp.path().join("shot.jpg");
    std::fs::write(&path, b"original").expect("seed");
    let image = crate::io::RgbF32Image::from_rgb8(&image::RgbImage::new(12, 12));
    let run = || {
        crate::io::export_batch_image(&image, &path, &crate::ExportOptions::default())
            .expect("export")
    };
    let (a, b) = rayon::join(run, run);
    assert_ne!(a, b);
    assert!(a.exists() && b.exists());
    assert_eq!(std::fs::read(&path).expect("read"), b"original");
    assert_eq!(tmp.path().read_dir().expect("list").count(), 3);
}
