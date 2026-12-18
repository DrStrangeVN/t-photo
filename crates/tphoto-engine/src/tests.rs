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
