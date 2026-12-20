// language: Rust, file: crates/tphoto-engine/tests/gpu_cpu_parity.rs, target: macOS aarch64
#![allow(clippy::panic, clippy::expect_used, clippy::unwrap_used)]
//! Automated numeric pixel-parity verification comparing the real WebGL2 multi-pass FBO shader engine
//! (`src/engine/webglPipeline.ts` running on Apple Metal / ANGLE via headless Chrome) against
//! the authoritative Rust CPU pipeline (`tphoto_engine::process_image`).

use base64::Engine;
use image::{Rgb, RgbImage};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};
use tphoto_engine::{
    encode_jpeg_data_url, process_image, resolve_lut, ColorWheel, CurvePoint, DevelopParams,
    HealSpot, LocalMask, MaskShape,
};

fn build_synthetic_test_image(w: u32, h: u32) -> RgbImage {
    RgbImage::from_fn(w, h, |x, y| {
        let nx = x as f32 / w as f32;
        let ny = y as f32 / h as f32;
        // Dark blemish spot near (0.5, 0.5) for HealSpot verification
        let dx = (nx - 0.5) * (w as f32 / h as f32);
        let dy = ny - 0.5;
        if (dx * dx + dy * dy).sqrt() < 0.04 {
            return Rgb([26, 22, 24]);
        }
        // Upper sky band (cool blue gradient)
        if ny < 0.35 {
            let r = (75.0 + nx * 55.0) as u8;
            let g = (135.0 + (0.35 - ny) * 90.0) as u8;
            let b = (205.0 + (0.35 - ny) * 80.0).min(250.0) as u8;
            return Rgb([r, g, b]);
        }
        // Warm skin patch on right half
        if nx > 0.55 && (0.40..0.75).contains(&ny) {
            return Rgb([208, 158, 132]);
        }
        // Rich color gradient covering full RGB/HSL cube
        let r = (32.0 + nx * 200.0).clamp(0.0, 255.0) as u8;
        let g = (38.0 + ny * 185.0).clamp(0.0, 255.0) as u8;
        let b = (190.0 - nx * 130.0 + (1.0 - ny) * 45.0).clamp(0.0, 255.0) as u8;
        Rgb([r, g, b])
    })
}

fn encode_png_data_url(img: &RgbImage) -> String {
    let mut buf = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut buf);
    image::DynamicImage::ImageRgb8(img.clone())
        .write_to(&mut cursor, image::ImageFormat::Png)
        .expect("encode png");
    let b64 = base64::engine::general_purpose::STANDARD.encode(&buf);
    format!("data:image/png;base64,{b64}")
}

#[derive(serde::Deserialize)]
struct GpuCaseOut {
    name: String,
    width: u32,
    height: u32,
    rgb_b64: String,
}

fn find_esbuild(repo_root: &std::path::Path) -> Option<PathBuf> {
    let direct = repo_root.join("node_modules/.bin/esbuild");
    if direct.exists() {
        return Some(direct);
    }
    let pnpm_dir = repo_root.join("node_modules/.pnpm");
    if let Ok(entries) = std::fs::read_dir(pnpm_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            if name_str.starts_with("esbuild@") {
                let candidate = entry.path().join("node_modules/esbuild/bin/esbuild");
                if candidate.exists() {
                    return Some(candidate);
                }
            }
        }
    }
    None
}

#[test]
fn webgl2_gpu_matches_rust_cpu_numerically_across_develop_pipeline() {
    let chrome = PathBuf::from("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome");
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates dir")
        .parent()
        .expect("repo root")
        .to_path_buf();
    let esbuild = find_esbuild(&repo_root);
    let pipeline_ts = repo_root.join("src/engine/webglPipeline.ts");

    if !chrome.exists() || esbuild.is_none() || !pipeline_ts.exists() {
        eprintln!(
            "Skipping WebGL2 GPU parity check (chrome={}, esbuild={})",
            chrome.exists(),
            esbuild.is_some()
        );
        return;
    }
    let esbuild = esbuild.expect("esbuild path");

    // 1. Bundle real src/engine/webglPipeline.ts into a standalone browser ESM/IIFE script
    let tmp_dir = std::env::temp_dir().join(format!("tphoto_parity_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&tmp_dir);
    let bundle_js = tmp_dir.join("webglPipeline.bundle.js");
    let build_status = Command::new(&esbuild)
        .arg(&pipeline_ts)
        .args([
            "--bundle",
            "--format=iife",
            "--global-name=TPhotoGpu",
            "--target=es2022",
        ])
        .arg(format!("--outfile={}", bundle_js.display()))
        .status()
        .expect("run esbuild");
    assert!(
        build_status.success(),
        "esbuild failed to bundle webglPipeline.ts"
    );
    let bundle_code = std::fs::read_to_string(&bundle_js).expect("read bundle");

    // 2. Build test image & 7 comprehensive DevelopParams cases
    let src_img = build_synthetic_test_image(128, 96);
    let src_data_url = encode_png_data_url(&src_img);
    let _ = encode_jpeg_data_url(&src_img, 95); // keep unused warning clean

    let mut cases: Vec<(&str, DevelopParams, f64)> = Vec::new();

    // Case 1: Basic Tone + WB + Contrast + Dehaze + Vibrance/Saturation
    cases.push((
        "basic_tone_wb_dehaze",
        DevelopParams {
            temperature: 22.0,
            tint: -12.0,
            exposure: 0.45,
            contrast: 24.0,
            highlights: -30.0,
            shadows: 28.0,
            whites: 12.0,
            blacks: -10.0,
            dehaze: 18.0,
            vibrance: 24.0,
            saturation: -8.0,
            ..DevelopParams::default()
        },
        3.0,
    ));

    // Case 2: Tone Curve + 8-Channel HSL + 3-Way Color Grading + Camera Calibration
    let mut p_color = DevelopParams::default();
    p_color.tone_curve.lights = 18.0;
    p_color.tone_curve.darks = -14.0;
    p_color.tone_curve.rgb = vec![
        CurvePoint::new(0.0, 12.0),
        CurvePoint::new(64.0, 56.0),
        CurvePoint::new(192.0, 206.0),
        CurvePoint::new(255.0, 246.0),
    ];
    p_color.hsl.hue.orange = 14.0;
    p_color.hsl.saturation.blue = 26.0;
    p_color.hsl.luminance.green = -18.0;
    p_color.color_grading.shadows = ColorWheel::new(204.0, 24.0, -4.0);
    p_color.color_grading.highlights = ColorWheel::new(38.0, 22.0, 3.0);
    p_color.calibration.blue_hue = -36.0;
    p_color.calibration.red_hue = 14.0;
    cases.push(("curve_hsl_grading_calibration", p_color, 3.5));

    // Case 3: 3D LUT (Kodak 2383 @ 78%)
    let p_lut = DevelopParams {
        lut_id: Some("lut:kodak-2383".to_string()),
        lut_intensity: 78.0,
        ..DevelopParams::default()
    };
    cases.push(("lut_kodak_2383", p_lut, 3.0));

    // Case 4: Crop + Rotate 90 + Flip H + Straighten
    let mut p_geom = DevelopParams::default();
    p_geom.crop.left = 0.1;
    p_geom.crop.top = 0.12;
    p_geom.crop.right = 0.88;
    p_geom.crop.bottom = 0.9;
    p_geom.crop.rotate_90 = 1;
    p_geom.crop.flip_horizontal = true;
    p_geom.crop.straighten = 5.0;
    cases.push(("geometry_crop_rotate_straighten", p_geom, 2.0));

    // Case 5: Local Adjustment Masks (Linear + Radial + Sky)
    let mut p_masks = DevelopParams::default();
    p_masks.masks.push(LocalMask {
        id: "m-lin".into(),
        name: "Lin".into(),
        enabled: true,
        inverted: false,
        opacity: 85.0,
        shape: MaskShape::LinearGradient {
            start_x: 0.5,
            start_y: 0.0,
            end_x: 0.5,
            end_y: 0.55,
        },
        exposure: -0.45,
        temp: -18.0,
        dehaze: 22.0,
        ..LocalMask::default()
    });
    p_masks.masks.push(LocalMask {
        id: "m-rad".into(),
        name: "Rad".into(),
        enabled: true,
        inverted: false,
        opacity: 90.0,
        shape: MaskShape::RadialGradient {
            center_x: 0.5,
            center_y: 0.55,
            radius_x: 0.32,
            radius_y: 0.28,
            feather: 55.0,
        },
        exposure: 0.35,
        saturation: 24.0,
        ..LocalMask::default()
    });
    cases.push(("local_masks_linear_radial", p_masks, 3.5));

    // Case 6: Non-Destructive Spot Healing (Heal + Clone)
    let mut p_heal = DevelopParams::default();
    p_heal.heal_spots.push(HealSpot {
        id: "h1".into(),
        x: 0.5,
        y: 0.5,
        source_x: 0.72,
        source_y: 0.55,
        radius: 0.08,
        feather: 45.0,
        opacity: 100.0,
        heal_mode: true,
    });
    cases.push(("spot_healing_seamless", p_heal, 4.0));

    // Case 7: Vignette Roundness + Matte Fade + B&W Mixer
    let mut p_bw = DevelopParams {
        black_and_white: true,
        ..DevelopParams::default()
    };
    p_bw.bw_mix.red = 22.0;
    p_bw.bw_mix.blue = -35.0;
    p_bw.effects.fade = 16.0;
    p_bw.effects.vignette_amount = -65.0;
    p_bw.effects.vignette_roundness = 75.0;
    cases.push(("vignette_roundness_fade_bw", p_bw, 3.0));

    // Case 8: Adobe Photoshop .look XML 3D LUT (Bleach Bypass.look with HDR >1.0 resampled vertices!)
    let ps_bleach = std::path::Path::new(
        "/Applications/Adobe Photoshop 2026/Presets/3DLUTs/Bleach Bypass.look",
    );
    let ps_lut_json = if ps_bleach.exists() {
        let bleach_id = ps_bleach.display().to_string();
        let bleach_lut = resolve_lut(&bleach_id).expect("resolve Bleach Bypass.look");
        let mut bleach_u8 = Vec::with_capacity(bleach_lut.data.len() * 3);
        let mut bleach_f32 = Vec::with_capacity(bleach_lut.data.len() * 3);
        for px in &bleach_lut.data {
            let r = px[0].clamp(0.0, 1.0);
            let g = px[1].clamp(0.0, 1.0);
            let b = px[2].clamp(0.0, 1.0);
            bleach_u8.push((r * 255.0).round() as u8);
            bleach_u8.push((g * 255.0).round() as u8);
            bleach_u8.push((b * 255.0).round() as u8);
            bleach_f32.push(r);
            bleach_f32.push(g);
            bleach_f32.push(b);
        }
        cases.push((
            "photoshop_look_bleach_bypass",
            DevelopParams {
                lut_id: Some(bleach_id.clone()),
                lut_intensity: 82.0,
                ..DevelopParams::default()
            },
            2.5,
        ));
        serde_json::json!({
            "id": bleach_id,
            "title": bleach_lut.title,
            "size": bleach_lut.size,
            "rgb_u8": bleach_u8,
            "rgb_f32": bleach_f32,
        })
    } else {
        serde_json::Value::Null
    };

    // Case 9: Stage 2 — Bilateral Denoise (Luma + Color) + Portrait Skin Smooth + Chromatic Aberration Defringe
    let mut p_stage2 = DevelopParams::default();
    p_stage2.detail.noise_luminance = 52.0;
    p_stage2.detail.noise_color = 44.0;
    p_stage2.detail.skin_smooth = 60.0;
    p_stage2.effects.chromatic_fix = 70.0;
    cases.push(("stage2_denoise_skin_defringe", p_stage2, 2.5));

    // Case 10: Stage 3 — Multi-Scale Clarity + Texture + Edge-Masked Unsharp Mask Sharpening
    let mut p_stage3 = DevelopParams {
        clarity: 42.0,
        texture: 34.0,
        ..DevelopParams::default()
    };
    p_stage3.detail.sharpen_amount = 78.0;
    p_stage3.detail.sharpen_radius = 1.6;
    p_stage3.detail.sharpen_detail = 65.0;
    p_stage3.detail.sharpen_masking = 30.0;
    cases.push(("stage3_clarity_texture_sharpen", p_stage3, 2.5));

    // Case 11: Stage 4 — 35mm Optical Halation + Orton Dream Glow
    let mut p_stage4 = DevelopParams::default();
    p_stage4.effects.halation = 68.0;
    p_stage4.effects.orton_glow = 46.0;
    cases.push(("stage4_halation_orton_glow", p_stage4, 2.5));

    // Case 12: Stage 5b — Bit-Exact Resolution-Normalized Photographic Film Grain + Roughness
    let mut p_grain = DevelopParams::default();
    p_grain.effects.grain_amount = 42.0;
    p_grain.effects.grain_size = 36.0;
    p_grain.effects.grain_roughness = 68.0;
    cases.push(("stage5_film_grain_roughness", p_grain, 2.0));

    // Case 13: Unlimited Masks (>6 cap removed!) — 9 sequential masks including Clarity & Sharpness
    let mut p_many_masks = DevelopParams::default();
    for i in 0..9 {
        let cx = 0.14 + (i % 3) as f32 * 0.36;
        let cy = 0.16 + (i / 3) as f32 * 0.34;
        p_many_masks.masks.push(LocalMask {
            id: format!("m-{i}"),
            name: format!("Mask {i}"),
            enabled: true,
            inverted: false,
            opacity: 80.0,
            shape: MaskShape::RadialGradient {
                center_x: cx,
                center_y: cy,
                radius_x: 0.22,
                radius_y: 0.20,
                feather: 60.0,
            },
            exposure: if i % 2 == 0 { 0.18 } else { -0.14 },
            temp: if i >= 6 { 24.0 } else { -8.0 },
            clarity: if i >= 6 { 35.0 } else { 15.0 },
            sharpness: if i >= 7 { 40.0 } else { 0.0 },
            ..LocalMask::default()
        });
    }
    cases.push(("unlimited_9_local_masks", p_many_masks, 3.0));

    // Case 14: Combined End-to-End Full Stages 1 -> 2 -> 3a -> 3b -> 4a -> 4b -> 5
    let mut p_full = DevelopParams {
        temperature: 14.0,
        exposure: 0.25,
        contrast: 18.0,
        clarity: 28.0,
        texture: 22.0,
        lut_id: Some("lut:kodak-2383".to_string()),
        lut_intensity: 55.0,
        ..DevelopParams::default()
    };
    p_full.detail.noise_luminance = 28.0;
    p_full.detail.skin_smooth = 32.0;
    p_full.detail.sharpen_amount = 54.0;
    p_full.effects.halation = 40.0;
    p_full.effects.orton_glow = 24.0;
    p_full.effects.vignette_amount = -32.0;
    p_full.effects.grain_amount = 22.0;
    cases.push(("full_pipeline_stages_1_to_5", p_full, 3.0));

    // Case 15: Phase 1 — Linear CAT16 White Balance + AgX Filmic Highlight Shoulder
    let p_linear = DevelopParams {
        linear_color_science: true,
        temperature: 28.0,
        tint: -14.0,
        exposure: 0.75,
        contrast: 18.0,
        highlights: -25.0,
        shadows: 24.0,
        ..DevelopParams::default()
    };
    cases.push(("phase1_linear_cat16_agx", p_linear, 2.5));

    // Case 16: Phase 1 — Point Color Targeted Swatches
    let mut p_point = DevelopParams::default();
    p_point.point_colors.push(tphoto_engine::PointColorSwatch {
        src_hue: 22.0,
        src_sat: 0.45,
        src_lum: 0.65,
        hue_shift: 28.0,
        sat_shift: 24.0,
        lum_shift: -12.0,
        range: 45.0,
        ..tphoto_engine::PointColorSwatch::default()
    });
    p_point.point_colors.push(tphoto_engine::PointColorSwatch {
        src_hue: 210.0,
        src_sat: 0.65,
        src_lum: 0.60,
        hue_shift: -18.0,
        sat_shift: 20.0,
        lum_shift: -16.0,
        range: 55.0,
        ..tphoto_engine::PointColorSwatch::default()
    });
    cases.push(("phase1_point_color_swatches", p_point, 2.5));

    // Case 17: Phase 1 — Optical Brown-Conrady Lens Distortion + Lens Vignette
    let mut p_lens = DevelopParams::default();
    p_lens.effects.lens_distortion = 36.0;
    p_lens.effects.lens_vignette = 52.0;
    cases.push(("phase1_lens_distortion_vignette", p_lens, 2.5));

    // Case 18: Phase 2 — RasterMask (PackBits RLE R8) + Smart Deband
    let mut alpha_r8 = vec![0u8; 32 * 24];
    for y in 4..20usize {
        for x in 6..26usize {
            alpha_r8[y * 32 + x] = 255;
        }
    }
    let alpha_b64 = tphoto_engine::encode_alpha_rle_b64(&alpha_r8);
    let mut p_p2_raster = DevelopParams::default();
    p_p2_raster.detail.deband = 54.0;
    p_p2_raster.masks.push(LocalMask {
        id: "m-raster".into(),
        name: "AI Subject Raster".into(),
        enabled: true,
        inverted: false,
        opacity: 85.0,
        combine_op: tphoto_engine::MaskCombineOp::Add,
        shape: MaskShape::RasterMask {
            width: 32,
            height: 24,
            alpha_rle_b64: alpha_b64.clone(),
            feather: 20.0,
        },
        exposure: 0.42,
        contrast: 16.0,
        temp: 18.0,
        clarity: 20.0,
        ..LocalMask::default()
    });
    cases.push(("phase2_raster_mask_and_deband", p_p2_raster, 3.0));

    // Case 19: Phase 2 — BrushStrokes + MaskCombineOp (Subtract & Intersect)
    let mut p_p2_brush = DevelopParams::default();
    p_p2_brush.masks.push(LocalMask {
        id: "m-base".into(),
        name: "Base Radial".into(),
        enabled: true,
        inverted: false,
        opacity: 90.0,
        combine_op: tphoto_engine::MaskCombineOp::Add,
        shape: MaskShape::RadialGradient {
            center_x: 0.5,
            center_y: 0.5,
            radius_x: 0.42,
            radius_y: 0.42,
            feather: 45.0,
        },
        exposure: 0.35,
        ..LocalMask::default()
    });
    p_p2_brush.masks.push(LocalMask {
        id: "m-sub".into(),
        name: "Subtract Brush".into(),
        enabled: true,
        inverted: false,
        opacity: 100.0,
        combine_op: tphoto_engine::MaskCombineOp::Subtract,
        shape: MaskShape::BrushStrokes {
            strokes: vec![tphoto_engine::BrushStroke {
                points: vec![[0.35, 0.5], [0.65, 0.5]],
                radius: 0.14,
                feather: 35.0,
                flow: 95.0,
                erase: false,
                auto_mask: false,
            }],
        },
        exposure: -0.30,
        saturation: 20.0,
        ..LocalMask::default()
    });
    cases.push(("phase2_brush_combine_op", p_p2_brush, 3.5));

    // Case 20: Phase 2 — 2-Band AI Portrait Studio + Optical AI Lens Blur (Bokeh)
    let p_p2_portrait = DevelopParams {
        portrait: tphoto_engine::PortraitParams {
            skin_smooth_low: 55.0,
            skin_texture_keep: 65.0,
            blemish_remove: 45.0,
            dark_circle_remove: 30.0,
            skin_tone_even: 40.0,
            shine_remove: 35.0,
            teeth_whiten: 30.0,
            eye_enhance: 40.0,
            face_boxes: vec![[0.52, 0.38, 0.44, 0.40]],
        },
        lens_blur: tphoto_engine::OpticalLensBlurParams {
            enabled: true,
            blur_amount: 42.0,
            focal_distance: 0.85,
            blade_count: 7,
            cats_eye: 25.0,
            specular_bloom: 35.0,
            depth_mask_rle_b64: alpha_b64,
            depth_mask_w: 32,
            depth_mask_h: 24,
        },
        ..DevelopParams::default()
    };
    cases.push(("phase2_portrait_studio_and_lens_blur", p_p2_portrait, 4.0));

    // Case 21: Phase 4 — True Linear Film Lab (CMY Printer Lights + Print Density + Highlight Roll-Off + RGB Silver Grain) + Modular Effect Stack
    let p_p4_film_fx = DevelopParams {
        film_lab: tphoto_engine::FilmLabParams {
            enabled: true,
            cmy_cyan: 18.0,
            cmy_magenta: -10.0,
            cmy_yellow: 24.0,
            print_density: 22.0,
            film_compression: 48.0,
            optical_bloom: 36.0,
            rgb_silver_grain: 28.0,
        },
        effect_stack: vec![
            tphoto_engine::EffectLayer {
                id: "fx-split".into(),
                name: "Split Warmth".into(),
                kind: "split_warmth".into(),
                enabled: true,
                opacity: 72.0,
                intensity: 80.0,
                blend_mode: tphoto_engine::EffectBlendMode::SoftLight,
            },
            tphoto_engine::EffectLayer {
                id: "fx-bleach".into(),
                name: "Bleach Bypass".into(),
                kind: "bleach_bypass".into(),
                enabled: true,
                opacity: 35.0,
                intensity: 65.0,
                blend_mode: tphoto_engine::EffectBlendMode::Overlay,
            },
        ],
        ..DevelopParams::default()
    };
    cases.push(("phase4_film_lab_and_effect_stack", p_p4_film_fx, 2.0));

    // Prepare Kodak 2383 LUT payload matching load_lut_texture command (including RGB16F float data)
    let kodak = resolve_lut("lut:kodak-2383").expect("resolve kodak lut");
    let mut kodak_u8 = Vec::with_capacity(kodak.data.len() * 3);
    let mut kodak_f32 = Vec::with_capacity(kodak.data.len() * 3);
    for px in &kodak.data {
        let r = px[0].clamp(0.0, 1.0);
        let g = px[1].clamp(0.0, 1.0);
        let b = px[2].clamp(0.0, 1.0);
        kodak_u8.push((r * 255.0).round() as u8);
        kodak_u8.push((g * 255.0).round() as u8);
        kodak_u8.push((b * 255.0).round() as u8);
        kodak_f32.push(r);
        kodak_f32.push(g);
        kodak_f32.push(b);
    }
    let lut_json = serde_json::json!({
        "id": "lut:kodak-2383",
        "title": kodak.title,
        "size": kodak.size,
        "rgb_u8": kodak_u8,
        "rgb_f32": kodak_f32,
    });

    let cases_json: Vec<serde_json::Value> = cases
        .iter()
        .map(|(name, params, _)| serde_json::json!({ "name": name, "params": params }))
        .collect();

    let html = format!(
        r#"<!doctype html><html><body><canvas id="c"></canvas><script>{bundle_code}</script><script>
(async () => {{
  const srcUrl = {src_url};
  const lutPayload = {lut_json};
  const psLutPayload = {ps_lut_json};
  const cases = {cases_json};
  const img = new Image();
  await new Promise((res, rej) => {{ img.onload = res; img.onerror = rej; img.src = srcUrl; }});
  const canvas = document.getElementById("c");
  let engine;
  let initError;
  const unbind = TPhotoGpu.bindPhotoEngine(canvas, (next, err) => {{
    engine = next;
    initError = err;
    if (engine) engine.setImage(img);
  }});
  if (!engine) throw new Error(initError);
  const gl = canvas.getContext("webgl2");
  const results = [];
  for (const tc of cases) {{
    const activeLut = tc.params.lut_id
      ? (psLutPayload && tc.params.lut_id === psLutPayload.id ? psLutPayload : lutPayload)
      : null;
    engine.setLut3D(activeLut);
    engine.render(tc.params, "off", 0.5, false, false);
    const w = canvas.width;
    const h = canvas.height;
    const rgba = new Uint8Array(w * h * 4);
    gl.readPixels(0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, rgba);
    // Flip Y from WebGL bottom-left to top-left RGB matching Rust RgbImage
    const rgb = new Uint8Array(w * h * 3);
    for (let y = 0; y < h; y++) {{
      const srcY = h - 1 - y;
      for (let x = 0; x < w; x++) {{
        const si = (srcY * w + x) * 4;
        const di = (y * w + x) * 3;
        rgb[di] = rgba[si];
        rgb[di + 1] = rgba[si + 1];
        rgb[di + 2] = rgba[si + 2];
      }}
    }}
    let bin = "";
    for (let i = 0; i < rgb.length; i++) bin += String.fromCharCode(rgb[i]);
    results.push({{ name: tc.name, width: w, height: h, rgb_b64: btoa(bin) }});
  }}
  const ext = gl.getExtension("WEBGL_lose_context");
  if (!ext) throw new Error("Missing context loss extension");
  const current = cases.find(tc => tc.name === "lut_kodak_2383");
  const frame = () => {{
    engine.setLut3D(lutPayload);
    engine.render(current.params, "off", 0.5, false, false);
    const bytes = new Uint8Array(canvas.width * canvas.height * 4);
    gl.readPixels(0, 0, canvas.width, canvas.height, gl.RGBA, gl.UNSIGNED_BYTE, bytes);
    return bytes;
  }};
  const before = frame();
  const once = name => new Promise(resolve => canvas.addEventListener(name,resolve,{{once:true}}));
  const lost = once("webglcontextlost");
  ext.loseContext();
  if (!(await lost).defaultPrevented || engine) throw new Error("Context loss not handled");
  const restored = once("webglcontextrestored");
  setTimeout(() => ext.restoreContext(), 50);
  await restored;
  if (!engine) throw new Error(initError);
  const after = frame();
  if (before.length !== after.length || before.some((v,i) => v !== after[i])) throw new Error("Restored frame differs");
  unbind();
  await fetch("/results", {{
    method: "POST",
    headers: {{ "Content-Type": "application/json" }},
    body: JSON.stringify(results),
  }});
  document.title = "PARITY_DONE";
}})().catch(async (err) => {{
  await fetch("/error", {{ method: "POST", body: String(err && err.stack || err) }});
}});
</script></body></html>"#,
        bundle_code = bundle_code,
        src_url = serde_json::to_string(&src_data_url).expect("json url"),
        lut_json = lut_json,
        ps_lut_json = ps_lut_json,
        cases_json = serde_json::to_string(&cases_json).expect("json cases"),
    );

    // 3. Tiny ephemeral local HTTP server on 127.0.0.1:0 to serve harness & receive GPU readback
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let port = listener.local_addr().expect("local addr").port();
    let received: Arc<Mutex<Option<Result<String, String>>>> = Arc::new(Mutex::new(None));
    let recv_clone = received.clone();

    let server_handle = std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let mut raw = Vec::new();
            let mut chunk = [0u8; 8192];
            let mut header_end = None;
            let mut content_len = 0usize;
            loop {
                match stream.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => {
                        raw.extend_from_slice(&chunk[..n]);
                        if header_end.is_none() {
                            if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                                header_end = Some(pos + 4);
                                let hdr = String::from_utf8_lossy(&raw[..pos]);
                                for line in hdr.lines() {
                                    if let Some(v) =
                                        line.to_ascii_lowercase().strip_prefix("content-length:")
                                    {
                                        content_len = v.trim().parse().unwrap_or(0);
                                    }
                                }
                            }
                        }
                        if let Some(he) = header_end {
                            if raw.len() >= he + content_len {
                                break;
                            }
                        }
                    }
                    Err(_) => break,
                }
            }
            let req_head = String::from_utf8_lossy(&raw[..header_end.unwrap_or(raw.len())]);
            if req_head.starts_with("GET / ") {
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    html.len(),
                    html
                );
                let _ = stream.write_all(resp.as_bytes());
            } else if req_head.starts_with("POST /results") {
                let body =
                    String::from_utf8_lossy(&raw[header_end.unwrap_or(raw.len())..]).to_string();
                *recv_clone.lock().expect("lock") = Some(Ok(body));
                let _ = stream.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nOK",
                );
                break;
            } else if req_head.starts_with("POST /error") {
                let body =
                    String::from_utf8_lossy(&raw[header_end.unwrap_or(raw.len())..]).to_string();
                *recv_clone.lock().expect("lock") = Some(Err(body));
                let _ = stream.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 3\r\nConnection: close\r\n\r\nERR",
                );
                break;
            } else {
                let _ = stream.write_all(
                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                );
            }
        }
    });

    // 4. Execute headless Chrome with Apple Metal ANGLE WebGL2
    let user_data = tmp_dir.join("chrome_profile");
    let mut child = Command::new(&chrome)
        .args([
            "--headless=new",
            "--no-first-run",
            "--no-default-browser-check",
            "--use-gl=angle",
            "--use-angle=metal",
            "--enable-webgl",
            "--ignore-gpu-blocklist",
            "--window-size=400,300",
        ])
        .arg(format!("--user-data-dir={}", user_data.display()))
        .arg(format!("http://127.0.0.1:{port}/"))
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("spawn headless chrome");

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while std::time::Instant::now() < deadline {
        if received.lock().expect("lock").is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(80));
    }
    let _ = child.kill();
    let _ = child.wait();
    // Wake accept on early browser failure so CI cannot block indefinitely.
    if received.lock().expect("lock").is_none() {
        if let Ok(mut socket) = std::net::TcpStream::connect(("127.0.0.1", port)) {
            let _ = socket.write_all(b"POST /error HTTP/1.1\r\nContent-Length: 7\r\n\r\ntimeout");
        }
    }
    let _ = server_handle.join();
    let _ = std::fs::remove_dir_all(&tmp_dir);

    let payload = received
        .lock()
        .expect("lock")
        .take()
        .expect("Timed out waiting for headless Chrome WebGL2 GPU readback")
        .unwrap_or_else(|err| panic!("WebGL2 harness threw JS/GL error: {err}"));

    let gpu_outputs: Vec<GpuCaseOut> =
        serde_json::from_str(&payload).expect("parse GPU readback JSON");
    assert_eq!(gpu_outputs.len(), cases.len());

    // 5. Numeric pixel-by-pixel comparison: WebGL2 GPU vs Rust CPU!
    for ((name, params, max_mae), gpu) in cases.iter().zip(gpu_outputs.iter()) {
        assert_eq!(*name, gpu.name);
        let cpu = process_image(&src_img, params).expect("rust cpu process");
        assert_eq!(
            (gpu.width, gpu.height),
            cpu.dimensions(),
            "Dimension mismatch for case {name}: gpu={}x{}, cpu={}x{}",
            gpu.width,
            gpu.height,
            cpu.width(),
            cpu.height()
        );
        let gpu_bytes = base64::engine::general_purpose::STANDARD
            .decode(&gpu.rgb_b64)
            .expect("decode gpu rgb");
        let cpu_bytes = cpu.as_raw();
        assert_eq!(gpu_bytes.len(), cpu_bytes.len());

        let mut total_abs = 0u64;
        let mut max_diff = 0u8;
        for (&g, &c) in gpu_bytes.iter().zip(cpu_bytes.iter()) {
            let d = g.abs_diff(c);
            total_abs += u64::from(d);
            if d > max_diff {
                max_diff = d;
            }
        }
        let mae = total_abs as f64 / cpu_bytes.len() as f64;
        eprintln!(
            "[GPU vs CPU Parity] {name:<32} {}x{}  MAE = {mae:.2}/255  maxDiff = {max_diff}/255",
            cpu.width(),
            cpu.height()
        );
        assert!(
            mae <= *max_mae,
            "GPU/CPU parity drift too high for {name}: MAE={mae:.2} > limit={max_mae:.2} (maxDiff={max_diff})"
        );
    }
}
