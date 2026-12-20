// language: Rust, file: crates/tphoto-mcp/src/tools.rs, target: macOS aarch64
use rayon::prelude::*;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use tphoto_ai::direct_photo_edit;
use tphoto_engine::{
    analyze_image, color_match_lab, compute_auto_enhance, export_image, is_supported_photo_path,
    load_image, process_image, read_exif, DevelopParams, ExportFormat, ExportOptions, Lut3D,
};
use tphoto_plugins::{apply_any_plugin, list_all_plugins};
use tphoto_presets::{
    builtin_presets, export_xmp_preset, find_builtin_preset, load_lrtemplate_file, load_xmp_file,
};

pub(crate) fn resolve_tphoto_data_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(custom) = std::env::var("TPHOTO_DATA_DIR") {
        let p = PathBuf::from(custom);
        if !p.as_os_str().is_empty() {
            return vec![p];
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        dirs.push(PathBuf::from(home).join("Library/Application Support/T-Photo"));
    }
    if let Ok(user) = std::env::var("USER") {
        let real_mac = PathBuf::from("/Users")
            .join(user)
            .join("Library/Application Support/T-Photo");
        if !dirs.iter().any(|d| d == &real_mac) {
            dirs.push(real_mac);
        }
    }
    dirs
}

fn read_bridge_token() -> Option<String> {
    if let Ok(env_tok) = std::env::var("TPHOTO_BRIDGE_TOKEN") {
        let trimmed = env_tok.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    for dir in resolve_tphoto_data_dirs() {
        let tok_path = dir.join("bridge.token");
        if let Some(raw) = crate::remote_mcp::read_private_file(&tok_path) {
            let trimmed = raw.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

fn load_persisted_llm_config() -> Option<tphoto_ai::LlmConfig> {
    for dir in resolve_tphoto_data_dirs() {
        let db_path = dir.join("catalog.sqlite3");
        if !db_path.exists() {
            continue;
        }
        if let Ok(conn) = rusqlite::Connection::open_with_flags(
            &db_path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        ) {
            let val: Result<String, _> = conn.query_row(
                "SELECT value FROM app_meta WHERE key = 'llm_config'",
                [],
                |r| r.get(0),
            );
            if let Ok(json_str) = val {
                if let Ok(cfg) = serde_json::from_str::<tphoto_ai::LlmConfig>(&json_str) {
                    return Some(cfg);
                }
            }
        }
    }
    None
}

/// Fire-and-forget live studio sync notification (1.2s timeout, never blocks offline MCP calls).
pub(crate) fn notify_live_bridge_async(action: &str, payload: Value) {
    let Some(tok) = read_bridge_token() else {
        return;
    };
    let action_owned = action.to_string();
    std::thread::spawn(move || {
        let body = json!({ "action": action_owned, "payload": payload });
        let _ = ureq::post("http://127.0.0.1:37421/api/mcp/command")
            .timeout(std::time::Duration::from_millis(1200))
            .set("Authorization", &format!("Bearer {tok}"))
            .send_json(body);
    });
}

pub(crate) fn load_sqlite_user_presets() -> Vec<tphoto_presets::PhotoPreset> {
    for dir in resolve_tphoto_data_dirs() {
        let db_path = dir.join("catalog.sqlite3");
        if !db_path.exists() {
            continue;
        }
        if let Ok(conn) = rusqlite::Connection::open_with_flags(
            &db_path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        ) {
            if let Ok(mut stmt) = conn.prepare(
                "SELECT id, name, category, description, tags_json, source, favorite, params_json
                 FROM user_presets ORDER BY category ASC, name ASC",
            ) {
                if let Ok(rows) = stmt.query_map([], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, String>(5)?,
                        r.get::<_, i64>(6)?,
                        r.get::<_, String>(7)?,
                    ))
                }) {
                    let mut parsed = Vec::new();
                    for (id, name, category, description, tags_json, source, fav, params_json) in
                        rows.flatten()
                    {
                        if let Ok(params) = serde_json::from_str::<DevelopParams>(&params_json) {
                            let tags: Vec<String> =
                                serde_json::from_str(&tags_json).unwrap_or_default();
                            parsed.push(tphoto_presets::PhotoPreset {
                                id,
                                name,
                                category,
                                description,
                                tags,
                                source,
                                favorite: fav != 0,
                                params,
                            });
                        }
                    }
                    return parsed;
                }
            }
        }
    }
    Vec::new()
}

pub fn tool_definitions() -> Value {
    let mut base = match json!([
        {
            "name": "list_presets",
            "description": "List all T-Photo built-in handcrafted presets (152 across 19 categories) PLUS saved User presets and imported Adobe Lightroom/Camera Raw Mac presets from the local catalog. Optional filter by category, source ('builtin'|'user'|'adobe'), or keyword.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "category": { "type": "string", "description": "Optional category substring filter" },
                    "query": { "type": "string", "description": "Optional name/tag search filter" },
                    "source": { "type": "string", "description": "Optional filter: 'builtin', 'user', or 'adobe'" }
                }
            }
        },
        {
            "name": "list_plugins",
            "description": "List all 24 built-in One-Click Pro Plugins and any user-installed plugins.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "analyze_image",
            "description": "Analyze an image file: dimensions, EXIF camera data, RGB/Luma histogram stats, dynamic range, color cast, sharpness score, scene tags, and Vietnamese/English photographic diagnosis.",
            "inputSchema": {
                "type": "object",
                "required": ["input_path"],
                "properties": {
                    "input_path": { "type": "string", "description": "Absolute path to source photo (JPG/PNG/WebP/TIFF/HEIC/RAW)" }
                }
            }
        },
        {
            "name": "apply_preset",
            "description": "Apply any built-in T-Photo preset (or .xmp/.lrtemplate file path) with adjustable strength (0-200%) and save the processed image.",
            "inputSchema": {
                "type": "object",
                "required": ["input_path", "output_path", "preset"],
                "properties": {
                    "input_path": { "type": "string" },
                    "output_path": { "type": "string" },
                    "preset": { "type": "string", "description": "Preset id, name, or path to .xmp/.lrtemplate" },
                    "amount": { "type": "number", "description": "Preset strength 0..200 (default 100)" },
                    "quality": { "type": "integer", "description": "JPEG quality 1..100 (default 94)" }
                }
            }
        },
        {
            "name": "apply_plugin",
            "description": "Apply any of T-Photo's 24 One-Click Pro Plugins (ultra-crisp-hd, ai-auto-enhance, portrait-skin-glow, cinema-halation-35mm, hdr-fusion-boost, ai-denoise-pro, sky-drama-enhancer, golden-hour-relight, super-resolution-2x, chromatic-defringe-pro, wong-kar-wai-cinema, portrait-eyes-pop, aerial-drone-clarity, wedding-creamy-ivory, darkroom-silver-gelatin, etc.).",
            "inputSchema": {
                "type": "object",
                "required": ["input_path", "output_path", "plugin_id"],
                "properties": {
                    "input_path": { "type": "string" },
                    "output_path": { "type": "string" },
                    "plugin_id": { "type": "string" },
                    "intensity": { "type": "number", "description": "Plugin intensity 0..200 (default 100)" }
                }
            }
        },
        {
            "name": "develop_image",
            "description": "Render an image using explicit Lightroom-compatible DevelopParams JSON (Exposure, Contrast, Highlights, Shadows, Whites, Blacks, Temp, Tint, Texture, Clarity, Dehaze, Vibrance, Saturation, ToneCurve, 8-ch HSL, 3-way ColorGrading, PointColor, Calibration, Detail, Effects, FilmLab, EffectStack, HealSpots 64-spot, LocalMasks, Crop, 3D LUTs .cube/.3dl/.look, Visual Markup Annotations, and Brand PNG LogoOverlay).",
            "inputSchema": {
                "type": "object",
                "required": ["input_path", "output_path", "params"],
                "properties": {
                    "input_path": { "type": "string" },
                    "output_path": { "type": "string" },
                    "params": { "type": "object" },
                    "format": { "type": "string", "enum": ["jpeg", "png", "webp", "tiff"] },
                    "quality": { "type": "integer" },
                    "upscale_2x": { "type": "boolean" }
                }
            }
        },
        {
            "name": "ai_auto_enhance",
            "description": "Automatically analyze histogram, dynamic range, white balance, and sharpness, then render an optimally enhanced photo in one call.",
            "inputSchema": {
                "type": "object",
                "required": ["input_path", "output_path"],
                "properties": {
                    "input_path": { "type": "string" },
                    "output_path": { "type": "string" },
                    "intensity": { "type": "number", "description": "Strength 0..150 (default 100)" }
                }
            }
        },
        {
            "name": "ai_edit_by_prompt",
            "description": "Edit a photo using natural-language Vietnamese or English artistic instructions (e.g. 'màu phim Đà Lạt ấm nhẹ, làm ảnh nét căng, mịn da chân dung').",
            "inputSchema": {
                "type": "object",
                "required": ["input_path", "output_path", "prompt"],
                "properties": {
                    "input_path": { "type": "string" },
                    "output_path": { "type": "string" },
                    "prompt": { "type": "string" }
                }
            }
        },
        {
            "name": "import_xmp_preset",
            "description": "Parse an Adobe Lightroom .xmp or .lrtemplate file into T-Photo JSON DevelopParams.",
            "inputSchema": {
                "type": "object",
                "required": ["preset_path"],
                "properties": {
                    "preset_path": { "type": "string" }
                }
            }
        },
        {
            "name": "export_xmp_preset",
            "description": "Export a T-Photo preset or DevelopParams as a standard Adobe Lightroom .xmp file.",
            "inputSchema": {
                "type": "object",
                "required": ["output_path", "name"],
                "properties": {
                    "output_path": { "type": "string" },
                    "name": { "type": "string" },
                    "category": { "type": "string" },
                    "preset_id": { "type": "string" },
                    "params": { "type": "object" }
                }
            }
        },
        {
            "name": "export_cube_lut",
            "description": "Bake any T-Photo preset or DevelopParams into a standard 33x33x33 .cube 3D LUT file (compatible with Photoshop, Lightroom, Premiere, DaVinci Resolve, CapCut).",
            "inputSchema": {
                "type": "object",
                "required": ["output_path", "title"],
                "properties": {
                    "output_path": { "type": "string" },
                    "title": { "type": "string" },
                    "preset_id": { "type": "string" },
                    "params": { "type": "object" },
                    "size": { "type": "integer", "description": "LUT grid size (default 33, range 9..65)" }
                }
            }
        },
        {
            "name": "batch_process",
            "description": "Batch-apply a preset or plugin to an entire folder of photos in parallel using Rust Rayon.",
            "inputSchema": {
                "type": "object",
                "required": ["input_dir", "output_dir"],
                "properties": {
                    "input_dir": { "type": "string" },
                    "output_dir": { "type": "string" },
                    "preset": { "type": "string" },
                    "plugin_id": { "type": "string" },
                    "amount": { "type": "number" },
                    "quality": { "type": "integer" }
                }
            }
        },
        {
            "name": "color_match",
            "description": "Transfer the exact color grading & mood of a reference photo onto a target photo using CIE-LAB color transfer.",
            "inputSchema": {
                "type": "object",
                "required": ["input_path", "reference_path", "output_path"],
                "properties": {
                    "input_path": { "type": "string" },
                    "reference_path": { "type": "string" },
                    "output_path": { "type": "string" },
                    "strength": { "type": "number", "description": "0.0..1.0 (default 0.85)" }
                }
            }
        },
        {
            "name": "studio_live_command",
            "description": "Send a live command directly to a running T-Photo macOS desktop window via its local MCP bridge (127.0.0.1:37421). Supports full real-time studio control across 22 actions: get_state, apply_preset, apply_plugin, set_params (partial nested merge), ai_prompt, reset, open_photo, set_mode (library|develop|plugins|ai-mcp|batch_studio|export), import_photos, auto_enhance, auto_straighten_crop, ai_generate_mask, ai_remove_object_in_place, restore_original, add_markup, clear_markup, set_logo, save_preset, export_active, run_folder_batch, undo, redo.",
            "inputSchema": {
                "type": "object",
                "required": ["action"],
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": [
                            "get_state",
                            "apply_preset",
                            "apply_plugin",
                            "set_params",
                            "ai_prompt",
                            "reset",
                            "open_photo",
                            "set_mode",
                            "import_photos",
                            "auto_enhance",
                            "auto_straighten_crop",
                            "ai_generate_mask",
                            "ai_remove_object_in_place",
                            "restore_original",
                            "add_markup",
                            "clear_markup",
                            "set_logo",
                            "save_preset",
                            "export_active",
                            "run_folder_batch",
                            "undo",
                            "redo"
                        ]
                    },
                    "payload": { "type": "object" }
                }
            }
        }
    ]) {
        Value::Array(arr) => arr,
        _ => Vec::new(),
    };
    base.extend(crate::tools_v2::tool_definitions_v2());
    base.extend(crate::tools_v3::tool_definitions_v3());
    Value::Array(base)
}

pub(crate) fn infer_export_format(path: &Path, explicit: Option<&str>) -> ExportFormat {
    if let Some(fmt) = explicit {
        return match fmt.to_ascii_lowercase().as_str() {
            "png" => ExportFormat::Png,
            "png16" => ExportFormat::Png16,
            "webp" => ExportFormat::Webp,
            "tiff" | "tif" => ExportFormat::Tiff,
            "tiff16" => ExportFormat::Tiff16,
            "heic" | "heif" => ExportFormat::Heic,
            "avif" => ExportFormat::Avif,
            "hdrjpeg" | "hdr_jpeg" | "hdr" => ExportFormat::HdrJpeg,
            _ => ExportFormat::Jpeg,
        };
    }
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => ExportFormat::Png,
        Some("png16") => ExportFormat::Png16,
        Some("webp") => ExportFormat::Webp,
        Some("tif" | "tiff") => ExportFormat::Tiff,
        Some("tiff16") => ExportFormat::Tiff16,
        Some("heic" | "heif") => ExportFormat::Heic,
        Some("avif") => ExportFormat::Avif,
        Some("hdr_jpeg" | "hdr") => ExportFormat::HdrJpeg,
        _ => ExportFormat::Jpeg,
    }
}

pub(crate) fn resolve_preset_params(preset_ref: &str) -> Result<(String, DevelopParams), String> {
    let p = Path::new(preset_ref);
    if p.exists() {
        let ext = p
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        let loaded = if ext == "lrtemplate" {
            load_lrtemplate_file(p)
        } else {
            load_xmp_file(p, "xmp")
        }
        .map_err(|e| e.to_string())?;
        return Ok((loaded.name, loaded.params));
    }
    if let Some(pr) = find_builtin_preset(preset_ref) {
        return Ok((pr.name, pr.params));
    }
    let low = preset_ref.trim().to_ascii_lowercase();
    if let Some(found) = load_sqlite_user_presets()
        .into_iter()
        .find(|pr| pr.id.to_ascii_lowercase() == low || pr.name.to_ascii_lowercase().contains(&low))
    {
        return Ok((found.name, found.params));
    }
    Err(format!("Preset not found: {preset_ref}"))
}

pub fn call_tool(name: &str, args: &Value) -> Result<Value, String> {
    if let Some(out) = args["output_path"].as_str() {
        let path = Path::new(out);
        tphoto_engine::output::validate_destination(path).map_err(|e| e.to_string())?;
        let ext = path
            .extension()
            .and_then(|v| v.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let valid = match name {
            "export_xmp_preset" => ext == "xmp",
            "export_cube_lut" => ext == "cube",
            _ => matches!(
                ext.as_str(),
                "jpg" | "jpeg" | "png" | "heic" | "heif" | "avif" | "webp" | "tif" | "tiff"
            ),
        };
        if !valid {
            return Err("Unsupported output extension".into());
        }
    }
    match name {
        "list_presets" => {
            let cat_filter = args["category"].as_str().map(|s| s.to_ascii_lowercase());
            let query = args["query"].as_str().map(|s| s.to_ascii_lowercase());
            let source_filter = args["source"].as_str().map(|s| s.to_ascii_lowercase());
            let mut all = builtin_presets();
            all.extend(load_sqlite_user_presets());
            let items: Vec<Value> = all
                .into_iter()
                .filter(|p| {
                    let cat_ok = cat_filter
                        .as_ref()
                        .map(|c| p.category.to_ascii_lowercase().contains(c))
                        .unwrap_or(true);
                    let src_ok = source_filter
                        .as_ref()
                        .map(|sf| p.source.to_ascii_lowercase().contains(sf))
                        .unwrap_or(true);
                    let q_ok = query
                        .as_ref()
                        .map(|q| {
                            p.name.to_ascii_lowercase().contains(q)
                                || p.id.to_ascii_lowercase().contains(q)
                                || p.description.to_ascii_lowercase().contains(q)
                                || p.tags.iter().any(|t| t.to_ascii_lowercase().contains(q))
                        })
                        .unwrap_or(true);
                    cat_ok && src_ok && q_ok
                })
                .map(|p| {
                    json!({
                        "id": p.id,
                        "name": p.name,
                        "category": p.category,
                        "source": p.source,
                        "description": p.description,
                        "tags": p.tags,
                    })
                })
                .collect();
            Ok(json!({ "count": items.len(), "presets": items }))
        }
        "list_plugins" => {
            let plugins = list_all_plugins();
            Ok(json!({ "count": plugins.len(), "plugins": plugins }))
        }
        "analyze_image" => {
            let input_path = args["input_path"]
                .as_str()
                .ok_or_else(|| "Missing input_path".to_string())?;
            let path = Path::new(input_path);
            let img = load_image(path).map_err(|e| e.to_string())?;
            let analysis = analyze_image(&img);
            let exif = read_exif(path, img.width(), img.height());
            Ok(json!({
                "exif": exif,
                "mean_luma": analysis.mean_luma,
                "contrast_std": analysis.contrast_std,
                "dynamic_range": analysis.dynamic_range,
                "avg_saturation": analysis.avg_saturation,
                "color_cast_rb": analysis.color_cast_rb,
                "sharpness_score": analysis.sharpness_score,
                "shadow_clip_pct": analysis.histogram.shadow_clip_pct,
                "highlight_clip_pct": analysis.histogram.highlight_clip_pct,
                "scene_tags": analysis.scene_tags,
                "diagnosis": analysis.diagnosis
            }))
        }
        "apply_preset" => {
            let input_path = args["input_path"].as_str().ok_or("Missing input_path")?;
            let output_path = args["output_path"].as_str().ok_or("Missing output_path")?;
            let preset_ref = args["preset"].as_str().ok_or("Missing preset")?;
            let amount = args["amount"].as_f64().unwrap_or(100.0) as f32;
            let quality = args["quality"].as_u64().unwrap_or(94).clamp(1, 100) as u8;

            let (preset_name, raw_params) = resolve_preset_params(preset_ref)?;
            let params = raw_params.scaled(amount);
            let img = load_image(Path::new(input_path)).map_err(|e| e.to_string())?;
            let out_img = process_image(&img, &params).map_err(|e| e.to_string())?;
            let out_p = Path::new(output_path);
            let opts = ExportOptions {
                format: infer_export_format(out_p, None),
                quality,
                max_edge: None,
                upscale_2x: false,
                source_path_for_metadata: Some(input_path.to_string()),
                ..ExportOptions::default()
            };
            export_image(&out_img, out_p, &opts).map_err(|e| e.to_string())?;
            Ok(json!({
                "status": "ok",
                "preset": preset_name,
                "amount": amount,
                "output_path": output_path,
                "dimensions": [out_img.width(), out_img.height()]
            }))
        }
        "apply_plugin" => {
            let input_path = args["input_path"].as_str().ok_or("Missing input_path")?;
            let output_path = args["output_path"].as_str().ok_or("Missing output_path")?;
            let plugin_id = args["plugin_id"].as_str().ok_or("Missing plugin_id")?;
            let intensity = args["intensity"].as_f64().unwrap_or(100.0) as f32;

            let img = load_image(Path::new(input_path)).map_err(|e| e.to_string())?;
            let res = apply_any_plugin(plugin_id, &DevelopParams::default(), Some(&img), intensity)
                .map_err(|e| e.to_string())?;
            let processed = process_image(&img, &res.params).map_err(|e| e.to_string())?;
            let out_p = Path::new(output_path);
            let opts = ExportOptions {
                format: infer_export_format(out_p, None),
                quality: 94,
                max_edge: None,
                upscale_2x: res.upscale_2x_requested,
                source_path_for_metadata: Some(input_path.to_string()),
                ..ExportOptions::default()
            };
            export_image(&processed, out_p, &opts).map_err(|e| e.to_string())?;
            Ok(json!({
                "status": "ok",
                "plugin": res.plugin_name,
                "summary": res.summary,
                "upscale_2x": res.upscale_2x_requested,
                "output_path": output_path
            }))
        }
        "develop_image" => {
            let input_path = args["input_path"].as_str().ok_or("Missing input_path")?;
            let output_path = args["output_path"].as_str().ok_or("Missing output_path")?;
            let params: DevelopParams = serde_json::from_value(args["params"].clone())
                .map_err(|e| format!("Invalid DevelopParams: {e}"))?;
            let quality = args["quality"].as_u64().unwrap_or(94).clamp(1, 100) as u8;
            let upscale_2x = args["upscale_2x"].as_bool().unwrap_or(false);

            let img = load_image(Path::new(input_path)).map_err(|e| e.to_string())?;
            let out_img = process_image(&img, &params).map_err(|e| e.to_string())?;
            let out_p = Path::new(output_path);
            let opts = ExportOptions {
                format: infer_export_format(out_p, args["format"].as_str()),
                quality,
                max_edge: None,
                upscale_2x,
                source_path_for_metadata: Some(input_path.to_string()),
                ..ExportOptions::default()
            };
            export_image(&out_img, out_p, &opts).map_err(|e| e.to_string())?;
            Ok(json!({
                "status": "ok",
                "output_path": output_path,
                "dimensions": [out_img.width(), out_img.height()]
            }))
        }
        "ai_auto_enhance" => {
            let input_path = args["input_path"].as_str().ok_or("Missing input_path")?;
            let output_path = args["output_path"].as_str().ok_or("Missing output_path")?;
            let intensity = args["intensity"].as_f64().unwrap_or(100.0) as f32;

            let img = load_image(Path::new(input_path)).map_err(|e| e.to_string())?;
            let analysis = analyze_image(&img);
            let params = compute_auto_enhance(&analysis).scaled(intensity);
            let out_img = process_image(&img, &params).map_err(|e| e.to_string())?;
            let out_p = Path::new(output_path);
            export_image(
                &out_img,
                out_p,
                &ExportOptions {
                    format: infer_export_format(out_p, None),
                    quality: 94,
                    max_edge: None,
                    upscale_2x: false,
                    source_path_for_metadata: Some(input_path.to_string()),
                    ..ExportOptions::default()
                },
            )
            .map_err(|e| e.to_string())?;
            Ok(json!({
                "status": "ok",
                "output_path": output_path,
                "diagnosis": analysis.diagnosis,
                "applied_params": params
            }))
        }
        "ai_edit_by_prompt" => {
            let input_path = args["input_path"].as_str().ok_or("Missing input_path")?;
            let output_path = args["output_path"].as_str().ok_or("Missing output_path")?;
            let prompt = args["prompt"].as_str().ok_or("Missing prompt")?;

            let img = load_image(Path::new(input_path)).map_err(|e| e.to_string())?;
            let analysis = analyze_image(&img);
            let persisted_cfg = load_persisted_llm_config();
            let llm_cfg = if let Some(explicit) = args.get("use_llm").and_then(|v| v.as_bool()) {
                if explicit {
                    Some(persisted_cfg.map_or_else(
                        || tphoto_ai::LlmConfig {
                            enabled: true,
                            ..tphoto_ai::LlmConfig::default()
                        },
                        |mut c| {
                            c.enabled = true;
                            c
                        },
                    ))
                } else {
                    None
                }
            } else {
                persisted_cfg.filter(|c| c.enabled)
            };
            let suggestion = direct_photo_edit(
                prompt,
                &DevelopParams::default(),
                Some(&analysis),
                llm_cfg.as_ref(),
            );
            let out_img = process_image(&img, &suggestion.params).map_err(|e| e.to_string())?;
            let out_p = Path::new(output_path);
            export_image(
                &out_img,
                out_p,
                &ExportOptions {
                    format: infer_export_format(out_p, None),
                    quality: 94,
                    max_edge: None,
                    upscale_2x: false,
                    source_path_for_metadata: Some(input_path.to_string()),
                    ..ExportOptions::default()
                },
            )
            .map_err(|e| e.to_string())?;
            Ok(json!({
                "status": "ok",
                "output_path": output_path,
                "explanation": suggestion.explanation,
                "matched_intents": suggestion.matched_intents,
                "recommended_presets": suggestion.recommended_preset_ids
            }))
        }
        "import_xmp_preset" => {
            let path_str = args["preset_path"].as_str().ok_or("Missing preset_path")?;
            let p = Path::new(path_str);
            let ext = p
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();
            let preset = if ext == "lrtemplate" {
                load_lrtemplate_file(p)
            } else {
                load_xmp_file(p, "xmp")
            }
            .map_err(|e| e.to_string())?;
            serde_json::to_value(preset).map_err(|e| e.to_string())
        }
        "export_xmp_preset" => {
            let output_path = args["output_path"].as_str().ok_or("Missing output_path")?;
            let name = args["name"].as_str().ok_or("Missing name")?;
            let category = args["category"].as_str().unwrap_or("T-Photo Custom");
            let params = if let Some(pid) = args["preset_id"].as_str() {
                resolve_preset_params(pid)?.1
            } else if args["params"].is_object() {
                serde_json::from_value(args["params"].clone()).map_err(|e| e.to_string())?
            } else {
                DevelopParams::default()
            };
            let xmp = export_xmp_preset(name, category, &params);
            tphoto_engine::output::write_sidecar(Path::new(output_path), &xmp, "xmp")
                .map_err(|e| e.to_string())?;
            Ok(json!({ "status": "ok", "output_path": output_path, "name": name }))
        }
        "export_cube_lut" => {
            let output_path = args["output_path"].as_str().ok_or("Missing output_path")?;
            let title = args["title"].as_str().ok_or("Missing title")?;
            let size = args["size"].as_u64().unwrap_or(33).clamp(9, 65) as usize;
            let params = if let Some(pid) = args["preset_id"].as_str() {
                resolve_preset_params(pid)?.1
            } else if args["params"].is_object() {
                serde_json::from_value(args["params"].clone()).map_err(|e| e.to_string())?
            } else {
                DevelopParams::default()
            };
            let lut = Lut3D::bake_from_params(&params, title, size);
            let content = lut.to_cube_string();
            tphoto_engine::output::write_sidecar(Path::new(output_path), &content, "cube")
                .map_err(|e| e.to_string())?;
            Ok(json!({ "status": "ok", "output_path": output_path, "size": size, "title": title }))
        }
        "batch_process" => {
            let input_dir = Path::new(args["input_dir"].as_str().ok_or("Missing input_dir")?);
            let output_dir = Path::new(args["output_dir"].as_str().ok_or("Missing output_dir")?);
            let amount = args["amount"].as_f64().unwrap_or(100.0) as f32;
            let quality = args["quality"].as_u64().unwrap_or(92).clamp(1, 100) as u8;
            let preset_opt = args["preset"].as_str().map(ToString::to_string);
            let plugin_opt = args["plugin_id"].as_str().map(ToString::to_string);

            tphoto_engine::output::validate_destination(&Path::new(output_dir).join("export"))
                .map_err(|e| e.to_string())?;
            let files: Vec<PathBuf> = fs::read_dir(input_dir)
                .map_err(|e| e.to_string())?
                .flatten()
                .map(|e| e.path())
                .filter(|p| !p.is_symlink() && p.is_file() && is_supported_photo_path(p))
                .collect();

            let base_params = if let Some(ref pr) = preset_opt {
                resolve_preset_params(pr)?.1.scaled(amount)
            } else {
                DevelopParams::default()
            };

            let results: Vec<Result<String, String>> = files
                .par_iter()
                .map(|src| {
                    let img = load_image(src).map_err(|e| format!("{}: {e}", src.display()))?;
                    let params = if let Some(ref pid) = plugin_opt {
                        apply_any_plugin(pid, &base_params, Some(&img), amount)
                            .map_err(|e| e.to_string())?
                            .params
                    } else {
                        base_params.clone()
                    };
                    let out_img = process_image(&img, &params).map_err(|e| e.to_string())?;
                    let fname = src.file_stem().and_then(|s| s.to_str()).unwrap_or("photo");
                    let dst = output_dir.join(format!("{fname}_tphoto.jpg"));
                    let dst = tphoto_engine::io::export_batch_image(
                        &tphoto_engine::io::RgbF32Image::from_rgb8(&out_img),
                        &dst,
                        &ExportOptions {
                            format: ExportFormat::Jpeg,
                            quality,
                            max_edge: None,
                            upscale_2x: false,
                            source_path_for_metadata: Some(src.display().to_string()),
                            ..ExportOptions::default()
                        },
                    )
                    .map_err(|e| e.to_string())?;
                    Ok(dst.display().to_string())
                })
                .collect();

            let succeeded: Vec<String> = results
                .iter()
                .filter_map(|r| r.as_ref().ok().cloned())
                .collect();
            let failed: Vec<String> = results
                .iter()
                .filter_map(|r| r.as_ref().err().cloned())
                .collect();
            Ok(json!({
                "total": files.len(),
                "succeeded": succeeded.len(),
                "failed": failed.len(),
                "outputs": succeeded,
                "errors": failed
            }))
        }
        "color_match" => {
            let input_path = args["input_path"].as_str().ok_or("Missing input_path")?;
            let reference_path = args["reference_path"]
                .as_str()
                .ok_or("Missing reference_path")?;
            let output_path = args["output_path"].as_str().ok_or("Missing output_path")?;
            let strength = args["strength"].as_f64().unwrap_or(0.85) as f32;

            let target = load_image(Path::new(input_path)).map_err(|e| e.to_string())?;
            let reference = load_image(Path::new(reference_path)).map_err(|e| e.to_string())?;
            let matched =
                color_match_lab(&target, &reference, strength).map_err(|e| e.to_string())?;
            let out_p = Path::new(output_path);
            export_image(
                &matched,
                out_p,
                &ExportOptions {
                    format: infer_export_format(out_p, None),
                    quality: 94,
                    max_edge: None,
                    upscale_2x: false,
                    source_path_for_metadata: Some(input_path.to_string()),
                    ..ExportOptions::default()
                },
            )
            .map_err(|e| e.to_string())?;
            Ok(json!({
                "status": "ok",
                "output_path": output_path,
                "strength": strength
            }))
        }
        "studio_live_command" => {
            let action = args["action"].as_str().ok_or("Missing action")?;
            let payload = args.get("payload").cloned().unwrap_or_else(|| json!({}));
            let body = json!({ "action": action, "payload": payload });
            let mut req = ureq::post("http://127.0.0.1:37421/api/mcp/command")
                .timeout(std::time::Duration::from_secs(120));
            if let Some(tok) = read_bridge_token() {
                req = req.set("Authorization", &format!("Bearer {tok}"));
            }
            let resp = req.send_json(body).map_err(|e| {
                format!(
                    "T-Photo Studio live bridge unreachable or unauthorized on 127.0.0.1:37421 (launch T-Photo.app first): {e}"
                )
            })?;
            resp.into_json::<Value>().map_err(|e| e.to_string())
        }
        _ => {
            if let Some(res) = crate::tools_v2::call_tool_v2(name, args) {
                return res;
            }
            if let Some(res) = crate::tools_v3::call_tool_v3(name, args) {
                return res;
            }
            Err(format!("Unknown MCP tool: {name}"))
        }
    }
}
