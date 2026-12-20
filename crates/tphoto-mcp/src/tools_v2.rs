// language: Rust, file: crates/tphoto-mcp/src/tools_v2.rs, target: macOS aarch64
//! MCP 2.0 Agentic Tools (Tools 15..30): Vision preview rendering, quantitative before/after metrics,
//! SQLite catalog query/metadata/semantic search/`.lrcat` import, Apple Vision ANE masks/culling/horizon,
//! PatchMatch object removal, non-destructive look matching, T-Style personal learning, LUTs, and 16-bit smart export.

use rayon::prelude::*;
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use tphoto_ai::{
    apply_personal_style, cull_photo_paths, match_look_nondestructive, parse_lrcat_catalog,
    train_personal_style, PersonalStyleProfile,
};
use tphoto_engine::{
    analyze_faces_and_parts, analyze_image, builtin_luts, detect_horizon_and_smart_crop,
    encode_jpeg_data_url, export_image, generate_vision_raster_mask, inpaint_object_removal,
    is_supported_photo_path, load_image, load_image_f32, probe_image_dimensions, process_image,
    process_image_f32, rasterize_brush_strokes, read_exif, resize_fit, BrushStroke, DevelopParams,
    ExportColorSpace, ExportFormat, ExportOptions, MaskShape,
};
use tphoto_presets::scan_local_luts_only;

use crate::tools::{infer_export_format, resolve_preset_params, resolve_tphoto_data_dirs};

fn resolve_catalog_db_path() -> Result<PathBuf, String> {
    let dirs = resolve_tphoto_data_dirs();
    for d in &dirs {
        let candidate = d.join("catalog.sqlite3");
        if candidate.exists() {
            return Ok(candidate);
        }
    }
    let first = dirs
        .into_iter()
        .next()
        .ok_or_else(|| "Unable to resolve T-Photo data directory".to_string())?;
    fs::create_dir_all(&first).map_err(|e| e.to_string())?;
    Ok(first.join("catalog.sqlite3"))
}

pub(crate) fn open_catalog_rw_pub() -> Result<Connection, String> {
    open_catalog_rw()
}

pub(crate) fn resolve_disk_path_pub(stored_path: &str) -> &str {
    resolve_disk_path(stored_path)
}

pub(crate) fn resolve_source_path_and_develop_pub(
    args: &Value,
) -> Result<(PathBuf, Option<DevelopParams>), String> {
    resolve_source_path_and_develop(args)
}

fn open_catalog_rw() -> Result<Connection, String> {
    let db_path = resolve_catalog_db_path()?;
    let conn = Connection::open(&db_path).map_err(|e| format!("Open catalog DB failed: {e}"))?;
    conn.execute_batch(
        "
        PRAGMA journal_mode = WAL;
        CREATE TABLE IF NOT EXISTS photos (
            id TEXT PRIMARY KEY,
            path TEXT UNIQUE NOT NULL,
            filename TEXT NOT NULL,
            width INTEGER NOT NULL,
            height INTEGER NOT NULL,
            file_size INTEGER NOT NULL,
            format_label TEXT NOT NULL,
            rating INTEGER NOT NULL DEFAULT 0,
            flag TEXT NOT NULL DEFAULT 'none',
            color_label TEXT NOT NULL DEFAULT 'none',
            edited INTEGER NOT NULL DEFAULT 0,
            develop_json TEXT NOT NULL,
            exif_json TEXT NOT NULL,
            imported_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS style_profiles (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            sample_count INTEGER NOT NULL,
            profile_json TEXT NOT NULL,
            created_at TEXT NOT NULL
        );
        ",
    )
    .map_err(|e| e.to_string())?;
    Ok(conn)
}

fn resolve_disk_path(stored_path: &str) -> &str {
    stored_path.split("#vc=").next().unwrap_or(stored_path)
}

fn resolve_source_path_and_develop(
    args: &Value,
) -> Result<(PathBuf, Option<DevelopParams>), String> {
    if let Some(p) = args["input_path"].as_str() {
        return Ok((PathBuf::from(p), None));
    }
    if let Some(pid) = args["photo_id"].as_str() {
        let conn = open_catalog_rw()?;
        let row: (String, String) = conn
            .query_row(
                "SELECT path, develop_json FROM photos WHERE id = ?1 LIMIT 1",
                params![pid],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(|_| format!("Photo ID not found in catalog: {pid}"))?;
        let dev: DevelopParams = serde_json::from_str(&row.1).unwrap_or_default();
        return Ok((PathBuf::from(resolve_disk_path(&row.0)), Some(dev)));
    }
    Err("Missing input_path or photo_id".to_string())
}

fn parse_color_space(raw: Option<&str>) -> ExportColorSpace {
    match raw.unwrap_or("srgb").trim().to_ascii_lowercase().as_str() {
        "display_p3" | "p3" | "displayp3" => ExportColorSpace::DisplayP3,
        "adobe_rgb" | "adobergb" => ExportColorSpace::AdobeRgb,
        "pro_photo_rgb" | "prophoto" | "prophotorgb" => ExportColorSpace::ProPhotoRgb,
        _ => ExportColorSpace::Srgb,
    }
}

fn unix_timestamp_string() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{secs}")
}

pub fn tool_definitions_v2() -> Vec<Value> {
    vec![
        json!({
            "name": "render_preview_image",
            "description": "Render an image (or catalog photo_id) with optional DevelopParams or preset into a resized JPEG preview and return a native MCP image content block so Vision AI agents can visually inspect edits.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input_path": { "type": "string" },
                    "photo_id": { "type": "string" },
                    "params": { "type": "object" },
                    "preset": { "type": "string" },
                    "max_edge": { "type": "integer", "description": "Max output edge in px (default 768)" },
                    "quality": { "type": "integer", "description": "JPEG quality 50..98 (default 84)" }
                }
            }
        }),
        json!({
            "name": "compare_before_after_metrics",
            "description": "Quantitatively compare a photo before and after applying DevelopParams or a preset: delta luminance, contrast, sharpness, shadow/highlight clipping %, and mean absolute RGB delta.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input_path": { "type": "string" },
                    "photo_id": { "type": "string" },
                    "params": { "type": "object" },
                    "preset": { "type": "string" }
                }
            }
        }),
        json!({
            "name": "catalog_query",
            "description": "Query T-Photo's local SQLite catalog with filters (filename search, min_rating 0..5, flag pick/reject/none, color_label, edited_only, collection_id, limit).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "min_rating": { "type": "integer" },
                    "flag": { "type": "string", "enum": ["none", "pick", "reject"] },
                    "color_label": { "type": "string" },
                    "edited_only": { "type": "boolean" },
                    "collection_id": { "type": "string" },
                    "limit": { "type": "integer", "description": "Max rows to return (default 50)" }
                }
            }
        }),
        json!({
            "name": "catalog_update_metadata",
            "description": "Update rating (0..5), flag (none/pick/reject), color_label, or DevelopParams directly on a photo inside T-Photo's SQLite catalog.",
            "inputSchema": {
                "type": "object",
                "required": ["photo_id"],
                "properties": {
                    "photo_id": { "type": "string" },
                    "rating": { "type": "integer" },
                    "flag": { "type": "string", "enum": ["none", "pick", "reject"] },
                    "color_label": { "type": "string" },
                    "develop": { "type": "object" }
                }
            }
        }),
        json!({
            "name": "catalog_semantic_search",
            "description": "Search T-Photo's SQLite catalog using natural-language photographic descriptors (e.g. 'night portrait warm sony 50mm', 'ảnh đêm sáng nét cao RAW').",
            "inputSchema": {
                "type": "object",
                "required": ["query"],
                "properties": {
                    "query": { "type": "string" },
                    "limit": { "type": "integer", "description": "Max results (default 20)" }
                }
            }
        }),
        json!({
            "name": "catalog_import_lrcat",
            "description": "Import an Adobe Lightroom Classic (.lrcat) SQLite catalog into T-Photo, preserving file paths, star ratings, Pick/Reject flags, color labels, and Develop settings.",
            "inputSchema": {
                "type": "object",
                "required": ["lrcat_path"],
                "properties": {
                    "lrcat_path": { "type": "string", "description": "Absolute path to Lightroom Classic .lrcat file" }
                }
            }
        }),
        json!({
            "name": "ai_cull_folder",
            "description": "Run local Apple Vision ANE + Rayon AI Smart Culling on a folder or T-Photo catalog: Eye Sharpness, Blink Warning, dHash Burst Duplicate Grouping, Quality Score (0..100), and Pick/Reject recommendations.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input_dir": { "type": "string" },
                    "use_catalog": { "type": "boolean", "description": "Cull photos already in T-Photo SQLite catalog" },
                    "apply_to_catalog": { "type": "boolean", "description": "Write recommended Pick/Reject flags and star ratings back to catalog" }
                }
            }
        }),
        json!({
            "name": "ai_create_mask",
            "description": "Generate an Apple Vision ANE pixel-accurate LocalMask (subject, person, background, face_skin, face_eyes, face_lips, face_teeth) with PackBits RLE alpha matte.",
            "inputSchema": {
                "type": "object",
                "required": ["kind"],
                "properties": {
                    "input_path": { "type": "string" },
                    "photo_id": { "type": "string" },
                    "kind": { "type": "string", "enum": ["subject", "person", "background", "face_skin", "face_eyes", "face_lips", "face_teeth"] }
                }
            }
        }),
        json!({
            "name": "ai_remove_object",
            "description": "Remove unwanted objects/distractions at full resolution using local Multi-Band PatchMatch inpainting given normalized brush strokes or bounding boxes [[x,y,w,h]].",
            "inputSchema": {
                "type": "object",
                "required": ["input_path", "output_path"],
                "properties": {
                    "input_path": { "type": "string" },
                    "output_path": { "type": "string" },
                    "strokes": { "type": "array" },
                    "boxes": { "type": "array", "description": "Optional normalized [x, y, w, h] rectangles in 0..1" }
                }
            }
        }),
        json!({
            "name": "ai_match_look_nondestructive",
            "description": "Analytically solve reversible Lightroom DevelopParams (exposure, contrast, WB, 3-way color grading, matte fade) matching a reference photo's look without destructive pixel baking.",
            "inputSchema": {
                "type": "object",
                "required": ["input_path", "reference_path"],
                "properties": {
                    "input_path": { "type": "string" },
                    "reference_path": { "type": "string" },
                    "output_path": { "type": "string", "description": "Optional path to render the matched output" },
                    "strength": { "type": "number", "description": "0..200 (default 100)" }
                }
            }
        }),
        json!({
            "name": "train_personal_style",
            "description": "Train a 100% local T-Style Ridge Regression Personal Color Profile from edited photos in T-Photo's catalog (or explicit sample paths) and persist it in SQLite.",
            "inputSchema": {
                "type": "object",
                "required": ["name"],
                "properties": {
                    "name": { "type": "string" },
                    "photo_ids": { "type": "array", "items": { "type": "string" } },
                    "samples": { "type": "array", "description": "Optional explicit [{input_path, params}] pairs" }
                }
            }
        }),
        json!({
            "name": "apply_personal_style",
            "description": "Apply a saved local T-Style Personal Color Profile adaptively onto a target photo (by input_path or photo_id) and optionally render to output_path.",
            "inputSchema": {
                "type": "object",
                "required": ["profile"],
                "properties": {
                    "profile": { "type": "string", "description": "Saved T-Style profile id or name" },
                    "input_path": { "type": "string" },
                    "photo_id": { "type": "string" },
                    "output_path": { "type": "string" },
                    "strength": { "type": "number", "description": "0..200 (default 100)" }
                }
            }
        }),
        json!({
            "name": "batch_smart_export",
            "description": "Batch-export catalog photos in parallel with 16-bit PNG/TIFF, HEIC, AVIF, ISO HDR JPEG, ICC color space (srgb/display_p3/adobe_rgb/pro_photo_rgb), EXIF control, and watermark.",
            "inputSchema": {
                "type": "object",
                "required": ["output_dir"],
                "properties": {
                    "output_dir": { "type": "string" },
                    "photo_ids": { "type": "array", "items": { "type": "string" } },
                    "flag": { "type": "string" },
                    "min_rating": { "type": "integer" },
                    "format": { "type": "string", "enum": ["jpeg", "png", "png16", "webp", "tiff", "tiff16", "heic", "avif", "hdrjpeg"] },
                    "color_space": { "type": "string", "enum": ["srgb", "display_p3", "adobe_rgb", "pro_photo_rgb"] },
                    "quality": { "type": "integer" },
                    "max_edge": { "type": "integer" },
                    "upscale_2x": { "type": "boolean" },
                    "strip_metadata": { "type": "boolean" },
                    "watermark_text": { "type": "string" }
                }
            }
        }),
        json!({
            "name": "list_luts",
            "description": "List all 12 built-in T-Photo studio 3D LUTs plus discovered local Photoshop/ON1 .cube, .3dl, and .look 3D LUT files.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "apply_lut",
            "description": "Apply any built-in studio LUT (e.g. lut:kodak-2383) or local .cube/.3dl/.look 3D LUT file using tetrahedral interpolation.",
            "inputSchema": {
                "type": "object",
                "required": ["input_path", "output_path", "lut_id"],
                "properties": {
                    "input_path": { "type": "string" },
                    "output_path": { "type": "string" },
                    "lut_id": { "type": "string" },
                    "intensity": { "type": "number", "description": "0..100 (default 85)" }
                }
            }
        }),
        json!({
            "name": "ai_auto_horizon_crop",
            "description": "Detect horizon tilt angle and rule-of-thirds saliency crop using Apple Vision ANE, optionally exporting the straightened & cropped result.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input_path": { "type": "string" },
                    "photo_id": { "type": "string" },
                    "output_path": { "type": "string" }
                }
            }
        }),
    ]
}

pub fn call_tool_v2(name: &str, args: &Value) -> Option<Result<Value, String>> {
    match name {
        "render_preview_image" => Some(handle_render_preview(args)),
        "compare_before_after_metrics" => Some(handle_compare_metrics(args)),
        "catalog_query" => Some(handle_catalog_query(args)),
        "catalog_update_metadata" => Some(handle_catalog_update(args)),
        "catalog_semantic_search" => Some(handle_semantic_search(args)),
        "catalog_import_lrcat" => Some(handle_import_lrcat(args)),
        "ai_cull_folder" => Some(handle_ai_cull(args)),
        "ai_create_mask" => Some(handle_ai_create_mask(args)),
        "ai_remove_object" => Some(handle_ai_remove_object(args)),
        "ai_match_look_nondestructive" => Some(handle_match_look(args)),
        "train_personal_style" => Some(handle_train_style(args)),
        "apply_personal_style" => Some(handle_apply_style(args)),
        "batch_smart_export" => Some(handle_batch_smart_export(args)),
        "list_luts" => Some(handle_list_luts()),
        "apply_lut" => Some(handle_apply_lut(args)),
        "ai_auto_horizon_crop" => Some(handle_auto_horizon(args)),
        _ => None,
    }
}

fn handle_render_preview(args: &Value) -> Result<Value, String> {
    let (src_path, cat_dev) = resolve_source_path_and_develop(args)?;
    let max_edge = args["max_edge"].as_u64().unwrap_or(768).clamp(128, 2048) as u32;
    let quality = args["quality"].as_u64().unwrap_or(84).clamp(50, 98) as u8;

    let params = if args["params"].is_object() {
        serde_json::from_value(args["params"].clone()).map_err(|e| e.to_string())?
    } else if let Some(pr) = args["preset"].as_str() {
        resolve_preset_params(pr)?.1
    } else {
        cat_dev.unwrap_or_default()
    };

    let src = load_image(&src_path).map_err(|e| e.to_string())?;
    let small = resize_fit(&src, max_edge);
    let rendered = process_image(&small, &params).map_err(|e| e.to_string())?;
    let data_url = encode_jpeg_data_url(&rendered, quality).map_err(|e| e.to_string())?;
    let b64 = data_url
        .strip_prefix("data:image/jpeg;base64,")
        .unwrap_or(&data_url)
        .to_string();
    let stats = analyze_image(&rendered);
    Ok(json!({
        "status": "ok",
        "width": rendered.width(),
        "height": rendered.height(),
        "mean_luma": stats.mean_luma,
        "highlight_clip_pct": stats.histogram.highlight_clip_pct,
        "shadow_clip_pct": stats.histogram.shadow_clip_pct,
        "sharpness_score": stats.sharpness_score,
        "_mcp_image_base64": b64,
        "_mcp_image_mime": "image/jpeg"
    }))
}

fn handle_compare_metrics(args: &Value) -> Result<Value, String> {
    let (src_path, cat_dev) = resolve_source_path_and_develop(args)?;
    let params = if args["params"].is_object() {
        serde_json::from_value(args["params"].clone()).map_err(|e| e.to_string())?
    } else if let Some(pr) = args["preset"].as_str() {
        resolve_preset_params(pr)?.1
    } else {
        cat_dev.unwrap_or_default()
    };
    let src = resize_fit(&load_image(&src_path).map_err(|e| e.to_string())?, 768);
    let before = analyze_image(&src);
    let rendered = process_image(&src, &params).map_err(|e| e.to_string())?;
    let after = analyze_image(&rendered);

    let mean_abs_rgb_diff = if src.dimensions() == rendered.dimensions() {
        let mut sum = 0.0f64;
        let count = (src.width() * src.height() * 3).max(1) as f64;
        for (a, b) in src.pixels().zip(rendered.pixels()) {
            for c in 0..3 {
                sum += (a.0[c] as f64 - b.0[c] as f64).abs();
            }
        }
        sum / count
    } else {
        -1.0
    };

    Ok(json!({
        "before": {
            "mean_luma": before.mean_luma,
            "contrast_std": before.contrast_std,
            "sharpness_score": before.sharpness_score,
            "shadow_clip_pct": before.histogram.shadow_clip_pct,
            "highlight_clip_pct": before.histogram.highlight_clip_pct,
        },
        "after": {
            "mean_luma": after.mean_luma,
            "contrast_std": after.contrast_std,
            "sharpness_score": after.sharpness_score,
            "shadow_clip_pct": after.histogram.shadow_clip_pct,
            "highlight_clip_pct": after.histogram.highlight_clip_pct,
        },
        "deltas": {
            "luma": after.mean_luma - before.mean_luma,
            "contrast_std": after.contrast_std - before.contrast_std,
            "sharpness": after.sharpness_score - before.sharpness_score,
            "mean_abs_rgb_diff": mean_abs_rgb_diff,
        }
    }))
}

fn handle_catalog_query(args: &Value) -> Result<Value, String> {
    let conn = open_catalog_rw()?;
    let q = args["query"]
        .as_str()
        .map(|s| s.trim().to_ascii_lowercase());
    let min_rating = args["min_rating"].as_u64().unwrap_or(0) as u8;
    let flag_filter = args["flag"].as_str().map(ToString::to_string);
    let color_filter = args["color_label"].as_str().map(ToString::to_string);
    let edited_only = args["edited_only"].as_bool().unwrap_or(false);
    let collection_id = args["collection_id"].as_str().map(ToString::to_string);
    let limit = args["limit"].as_u64().unwrap_or(50).clamp(1, 500) as usize;

    let coll_set: Option<std::collections::HashSet<String>> = if let Some(cid) = collection_id {
        let mut s = std::collections::HashSet::new();
        if let Ok(mut st) =
            conn.prepare("SELECT photo_id FROM collection_photos WHERE collection_id = ?1")
        {
            if let Ok(rows) = st.query_map(params![cid], |r| r.get::<_, String>(0)) {
                for id in rows.flatten() {
                    s.insert(id);
                }
            }
        }
        Some(s)
    } else {
        None
    };

    let mut stmt = conn
        .prepare(
            "SELECT id, path, filename, width, height, format_label, rating, flag, color_label, edited, imported_at
             FROM photos ORDER BY imported_at DESC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "path": r.get::<_, String>(1)?,
                "filename": r.get::<_, String>(2)?,
                "width": r.get::<_, i64>(3)?,
                "height": r.get::<_, i64>(4)?,
                "format_label": r.get::<_, String>(5)?,
                "rating": r.get::<_, i64>(6)?,
                "flag": r.get::<_, String>(7)?,
                "color_label": r.get::<_, String>(8)?,
                "edited": r.get::<_, i64>(9)? != 0,
                "imported_at": r.get::<_, String>(10)?,
            }))
        })
        .map_err(|e| e.to_string())?;

    let mut out = Vec::new();
    for item in rows.flatten() {
        let id = item["id"].as_str().unwrap_or("");
        if let Some(ref cs) = coll_set {
            if !cs.contains(id) {
                continue;
            }
        }
        if item["rating"].as_u64().unwrap_or(0) < min_rating as u64 {
            continue;
        }
        if let Some(ref fl) = flag_filter {
            if item["flag"].as_str() != Some(fl.as_str()) {
                continue;
            }
        }
        if let Some(ref cl) = color_filter {
            if item["color_label"].as_str() != Some(cl.as_str()) {
                continue;
            }
        }
        if edited_only && !item["edited"].as_bool().unwrap_or(false) {
            continue;
        }
        if let Some(ref needle) = q {
            if !needle.is_empty() {
                let hay = format!(
                    "{} {} {}",
                    item["filename"].as_str().unwrap_or(""),
                    item["format_label"].as_str().unwrap_or(""),
                    item["path"].as_str().unwrap_or("")
                )
                .to_ascii_lowercase();
                if !hay.contains(needle) {
                    continue;
                }
            }
        }
        out.push(item);
        if out.len() >= limit {
            break;
        }
    }
    Ok(json!({ "count": out.len(), "photos": out }))
}

fn handle_catalog_update(args: &Value) -> Result<Value, String> {
    let photo_id = args["photo_id"].as_str().ok_or("Missing photo_id")?;
    let conn = open_catalog_rw()?;
    if let Some(rating) = args["rating"].as_u64() {
        conn.execute(
            "UPDATE photos SET rating = ?1 WHERE id = ?2",
            params![rating.min(5) as i64, photo_id],
        )
        .map_err(|e| e.to_string())?;
    }
    if let Some(flag) = args["flag"].as_str() {
        conn.execute(
            "UPDATE photos SET flag = ?1 WHERE id = ?2",
            params![flag, photo_id],
        )
        .map_err(|e| e.to_string())?;
    }
    if let Some(color) = args["color_label"].as_str() {
        conn.execute(
            "UPDATE photos SET color_label = ?1 WHERE id = ?2",
            params![color, photo_id],
        )
        .map_err(|e| e.to_string())?;
    }
    if args["develop"].is_object() {
        let dev: DevelopParams = serde_json::from_value(args["develop"].clone())
            .map_err(|e| format!("Invalid develop JSON: {e}"))?;
        let dev_str = serde_json::to_string(&dev).map_err(|e| e.to_string())?;
        let edited = if dev != DevelopParams::default() {
            1
        } else {
            0
        };
        conn.execute(
            "UPDATE photos SET develop_json = ?1, edited = ?2 WHERE id = ?3",
            params![dev_str, edited, photo_id],
        )
        .map_err(|e| e.to_string())?;
    }
    crate::tools::notify_live_bridge_async(
        "catalog_sync",
        json!({ "photo_id": photo_id, "catalog_changed": true }),
    );
    Ok(json!({ "status": "ok", "photo_id": photo_id }))
}

fn handle_semantic_search(args: &Value) -> Result<Value, String> {
    let query = args["query"].as_str().ok_or("Missing query")?;
    let limit = args["limit"].as_u64().unwrap_or(20).clamp(1, 200) as usize;
    let tokens: Vec<String> = query
        .split_whitespace()
        .map(|t| t.to_ascii_lowercase())
        .filter(|t| !t.is_empty())
        .collect();

    let conn = open_catalog_rw()?;
    let mut stmt = conn
        .prepare(
            "SELECT id, path, filename, format_label, rating, flag, edited, exif_json, develop_json
             FROM photos ORDER BY imported_at DESC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, i64>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, i64>(6)? != 0,
                r.get::<_, String>(7)?,
                r.get::<_, String>(8)?,
            ))
        })
        .map_err(|e| e.to_string())?;

    let mut scored: Vec<(f32, Value)> = Vec::new();
    for (id, path, fname, fmt, rating, flag, edited, exif_str, dev_str) in rows.flatten() {
        let mut score = 0.0f32;
        let hay = format!("{fname} {fmt} {exif_str} {flag}").to_ascii_lowercase();
        for tok in &tokens {
            if hay.contains(tok) {
                score += 2.0;
            }
            if (tok == "picked" || tok == "pick" || tok == "chọn") && flag == "pick" {
                score += 2.5;
            }
            if (tok == "edited" || tok == "chỉnh") && edited {
                score += 2.0;
            }
            if (tok == "bw" || tok == "đen" || tok == "mono")
                && dev_str.contains("\"black_and_white\":true")
            {
                score += 3.0;
            }
            if (tok == "raw" || tok == "dng" || tok == "cr3" || tok == "arw" || tok == "nef")
                && (fmt.eq_ignore_ascii_case("DNG")
                    || fmt.eq_ignore_ascii_case("CR3")
                    || fmt.eq_ignore_ascii_case("ARW")
                    || fmt.eq_ignore_ascii_case("NEF")
                    || fmt.eq_ignore_ascii_case("RAF"))
            {
                score += 2.5;
            }
        }
        // Lightweight optical tag match for top candidates if file exists
        let disk = Path::new(resolve_disk_path(&path));
        if score == 0.0 && disk.exists() {
            if let Ok(im) = load_image(disk) {
                let a = analyze_image(&resize_fit(&im, 256));
                let tag_blob = format!("{} {}", a.scene_tags.join(" "), a.diagnosis.join(" "))
                    .to_ascii_lowercase();
                for tok in &tokens {
                    if tag_blob.contains(tok) {
                        score += 1.5;
                    }
                    if (tok == "tối" || tok == "night" || tok == "dark" || tok == "đêm")
                        && a.mean_luma < 0.35
                    {
                        score += 2.0;
                    }
                    if (tok == "sáng" || tok == "bright" || tok == "day") && a.mean_luma > 0.58 {
                        score += 2.0;
                    }
                    if (tok == "ấm" || tok == "warm" || tok == "golden") && a.color_cast_rb > 0.05
                    {
                        score += 2.0;
                    }
                    if (tok == "lạnh" || tok == "cool" || tok == "blue") && a.color_cast_rb < -0.05
                    {
                        score += 2.0;
                    }
                    if (tok == "nét" || tok == "sharp") && a.sharpness_score > 50.0 {
                        score += 1.8;
                    }
                }
            }
        }
        if score > 0.0 {
            scored.push((
                score,
                json!({
                    "id": id,
                    "filename": fname,
                    "path": path,
                    "format_label": fmt,
                    "rating": rating,
                    "flag": flag,
                    "score": score
                }),
            ));
        }
    }
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    let matches: Vec<Value> = scored.into_iter().take(limit).map(|(_, v)| v).collect();
    Ok(json!({ "query": query, "count": matches.len(), "matches": matches }))
}

fn handle_import_lrcat(args: &Value) -> Result<Value, String> {
    let lrcat_path = Path::new(args["lrcat_path"].as_str().ok_or("Missing lrcat_path")?);
    let summary = parse_lrcat_catalog(lrcat_path)?;
    let conn = open_catalog_rw()?;
    let now = unix_timestamp_string();
    let mut imported_ids = Vec::new();

    for (idx, entry) in summary.entries.iter().enumerate() {
        let p = Path::new(&entry.path);
        let (w, h) = probe_image_dimensions(p).unwrap_or((0, 0));
        let fsize = fs::metadata(p).map(|m| m.len()).unwrap_or(0);
        let exif = read_exif(p, w, h);
        let id = format!("lrcat-{now}-{idx}");
        let dev_json = serde_json::to_string(&entry.develop).map_err(|e| e.to_string())?;
        let exif_json = serde_json::to_string(&exif).map_err(|e| e.to_string())?;
        let fmt = exif.format_label.clone();

        conn.execute(
            "INSERT INTO photos (id, path, filename, width, height, file_size, format_label, rating, flag, color_label, edited, develop_json, exif_json, imported_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
             ON CONFLICT(path) DO UPDATE SET
               rating=excluded.rating,
               flag=excluded.flag,
               color_label=excluded.color_label,
               edited=excluded.edited,
               develop_json=excluded.develop_json",
            params![
                id,
                entry.path,
                entry.filename,
                w as i64,
                h as i64,
                fsize as i64,
                fmt,
                entry.rating as i64,
                entry.flag,
                entry.color_label,
                if entry.edited { 1 } else { 0 },
                dev_json,
                exif_json,
                now
            ],
        )
        .map_err(|e| e.to_string())?;
        imported_ids.push(id);
    }

    Ok(json!({
        "status": "ok",
        "catalog_path": summary.catalog_path,
        "total_rows": summary.total_rows,
        "imported": imported_ids.len(),
        "missing_files": summary.missing_files,
        "imported_ids": imported_ids
    }))
}

fn handle_ai_cull(args: &Value) -> Result<Value, String> {
    let use_catalog = args["use_catalog"].as_bool().unwrap_or(false);
    let apply_to_catalog = args["apply_to_catalog"].as_bool().unwrap_or(false);

    let mut entries: Vec<(Option<String>, PathBuf)> = Vec::new();
    if let Some(dir) = args["input_dir"].as_str() {
        for entry in fs::read_dir(dir).map_err(|e| e.to_string())?.flatten() {
            let p = entry.path();
            if !p.is_symlink() && p.is_file() && is_supported_photo_path(&p) {
                entries.push((None, p));
            }
        }
    } else if use_catalog {
        let conn = open_catalog_rw()?;
        let mut stmt = conn
            .prepare("SELECT id, path FROM photos ORDER BY imported_at DESC")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map_err(|e| e.to_string())?;
        for (id, path) in rows.flatten() {
            let p = PathBuf::from(resolve_disk_path(&path));
            if p.exists() {
                entries.push((Some(id), p));
            }
        }
    } else {
        return Err("Provide input_dir or set use_catalog=true".to_string());
    }

    let report = cull_photo_paths(&entries);
    if apply_to_catalog {
        if let Ok(conn) = open_catalog_rw() {
            for item in &report.items {
                if let Some(ref pid) = item.photo_id {
                    let _ = conn.execute(
                        "UPDATE photos SET flag = ?1, rating = ?2 WHERE id = ?3",
                        params![item.recommended_flag, item.recommended_rating as i64, pid],
                    );
                }
            }
        }
    }
    serde_json::to_value(report).map_err(|e| e.to_string())
}

fn handle_ai_create_mask(args: &Value) -> Result<Value, String> {
    let (src_path, _) = resolve_source_path_and_develop(args)?;
    let kind = args["kind"].as_str().ok_or("Missing mask kind")?;
    let img = load_image(&src_path).map_err(|e| e.to_string())?;
    let mut face_boxes: Vec<[f32; 4]> = Vec::new();
    let (mask, used_vision) = match kind {
        "subject" => generate_vision_raster_mask(&img, false, false, 384),
        "person" => generate_vision_raster_mask(&img, true, false, 384),
        "background" => generate_vision_raster_mask(&img, false, true, 384),
        "sky" => (
            MaskShape::LinearGradient {
                start_x: 0.5,
                start_y: 0.0,
                end_x: 0.5,
                end_y: 0.56,
            },
            false,
        ),
        "face_skin" | "face_eyes" | "face_lips" | "face_teeth" => {
            let analysis = analyze_faces_and_parts(&img, 512);
            face_boxes = analysis.face_boxes;
            let shape = match kind {
                "face_skin" => analysis.skin_mask,
                "face_eyes" => analysis.eyes_mask,
                "face_lips" => analysis.lips_mask,
                _ => analysis.teeth_mask,
            }
            .ok_or_else(|| format!("No face region detected for mask kind '{kind}'"))?;
            (shape, true)
        }
        other => return Err(format!("Unsupported mask kind: {other}")),
    };
    Ok(json!({
        "status": "ok",
        "kind": kind,
        "used_vision": used_vision,
        "face_boxes": face_boxes,
        "mask": mask
    }))
}

fn handle_ai_remove_object(args: &Value) -> Result<Value, String> {
    let input_path = Path::new(args["input_path"].as_str().ok_or("Missing input_path")?);
    let output_path = Path::new(args["output_path"].as_str().ok_or("Missing output_path")?);
    let img = load_image(input_path).map_err(|e| e.to_string())?;
    let (w, h) = img.dimensions();

    let mut mask_r8 = vec![0u8; (w as usize) * (h as usize)];
    if let Some(strokes_val) = args.get("strokes").filter(|v| v.is_array()) {
        let strokes: Vec<BrushStroke> =
            serde_json::from_value(strokes_val.clone()).map_err(|e| e.to_string())?;
        let aspect = w as f32 / h.max(1) as f32;
        mask_r8 = rasterize_brush_strokes(&strokes, w, h, aspect);
    }
    if let Some(boxes) = args.get("boxes").and_then(|v| v.as_array()) {
        for b in boxes {
            if let Some(arr) = b.as_array() {
                if arr.len() == 4 {
                    let bx = arr[0].as_f64().unwrap_or(0.0) as f32;
                    let by = arr[1].as_f64().unwrap_or(0.0) as f32;
                    let bw = arr[2].as_f64().unwrap_or(0.0) as f32;
                    let bh = arr[3].as_f64().unwrap_or(0.0) as f32;
                    let x0 = ((bx * w as f32).floor() as i32).clamp(0, w as i32 - 1) as u32;
                    let y0 = ((by * h as f32).floor() as i32).clamp(0, h as i32 - 1) as u32;
                    let x1 = (((bx + bw) * w as f32).ceil() as i32).clamp(0, w as i32) as u32;
                    let y1 = (((by + bh) * h as f32).ceil() as i32).clamp(0, h as i32) as u32;
                    for y in y0..y1 {
                        for x in x0..x1 {
                            mask_r8[(y * w + x) as usize] = 255;
                        }
                    }
                }
            }
        }
    }
    if !mask_r8.iter().any(|&v| v > 16) {
        return Err("Provide non-empty strokes or boxes to remove".to_string());
    }

    let cleaned = inpaint_object_removal(&img, &mask_r8);
    export_image(
        &cleaned,
        output_path,
        &ExportOptions {
            format: infer_export_format(output_path, None),
            quality: 94,
            source_path_for_metadata: Some(input_path.display().to_string()),
            ..ExportOptions::default()
        },
    )
    .map_err(|e| e.to_string())?;
    Ok(json!({
        "status": "ok",
        "output_path": output_path.display().to_string(),
        "dimensions": [cleaned.width(), cleaned.height()]
    }))
}

fn handle_match_look(args: &Value) -> Result<Value, String> {
    let input_path = Path::new(args["input_path"].as_str().ok_or("Missing input_path")?);
    let reference_path = Path::new(
        args["reference_path"]
            .as_str()
            .ok_or("Missing reference_path")?,
    );
    let strength = args["strength"].as_f64().unwrap_or(100.0) as f32;
    let src = load_image(input_path).map_err(|e| e.to_string())?;
    let reference = load_image(reference_path).map_err(|e| e.to_string())?;
    let matched_params = match_look_nondestructive(&src, &reference, strength);

    let mut rendered_path: Option<String> = None;
    if let Some(out_str) = args["output_path"].as_str() {
        let out_p = Path::new(out_str);
        let processed = process_image(&src, &matched_params).map_err(|e| e.to_string())?;
        export_image(
            &processed,
            out_p,
            &ExportOptions {
                format: infer_export_format(out_p, None),
                quality: 94,
                source_path_for_metadata: Some(input_path.display().to_string()),
                ..ExportOptions::default()
            },
        )
        .map_err(|e| e.to_string())?;
        rendered_path = Some(out_str.to_string());
    }
    Ok(json!({
        "status": "ok",
        "output_path": rendered_path,
        "params": matched_params
    }))
}

fn handle_train_style(args: &Value) -> Result<Value, String> {
    let name = args["name"].as_str().ok_or("Missing style name")?.trim();
    if name.is_empty() {
        return Err("Style name cannot be empty".to_string());
    }
    let conn = open_catalog_rw()?;
    let mut training_pairs = Vec::new();

    if let Some(samples) = args.get("samples").and_then(|v| v.as_array()) {
        for s in samples {
            if let Some(p) = s["input_path"].as_str() {
                let dev: DevelopParams =
                    serde_json::from_value(s["params"].clone()).unwrap_or_default();
                if let Ok(img) = load_image(Path::new(p)) {
                    let a = analyze_image(&resize_fit(&img, 512));
                    training_pairs.push((a, dev));
                }
            }
        }
    } else {
        let filter_ids: Option<std::collections::HashSet<String>> =
            args.get("photo_ids").and_then(|v| v.as_array()).map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_str().map(ToString::to_string))
                    .collect()
            });
        let mut stmt = conn
            .prepare("SELECT id, path, develop_json, edited FROM photos")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)? != 0,
                ))
            })
            .map_err(|e| e.to_string())?;
        for (id, path, dev_str, edited) in rows.flatten() {
            if let Some(ref set) = filter_ids {
                if !set.contains(&id) {
                    continue;
                }
            } else if !edited {
                continue;
            }
            let dev: DevelopParams = serde_json::from_str(&dev_str).unwrap_or_default();
            if let Ok(img) = load_image(Path::new(resolve_disk_path(&path))) {
                let a = analyze_image(&resize_fit(&img, 512));
                training_pairs.push((a, dev));
            }
        }
    }

    let now = unix_timestamp_string();
    let id = format!("tstyle-{now}");
    let profile = train_personal_style(id.clone(), name.to_string(), &training_pairs, now.clone())?;
    let p_json = serde_json::to_string(&profile).map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT OR REPLACE INTO style_profiles (id, name, sample_count, profile_json, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![id, profile.name, profile.sample_count as i64, p_json, now],
    )
    .map_err(|e| e.to_string())?;

    Ok(json!({
        "status": "ok",
        "id": profile.id,
        "name": profile.name,
        "sample_count": profile.sample_count,
        "bw_ratio": profile.bw_ratio,
        "preferred_lut_id": profile.preferred_lut_id
    }))
}

fn handle_apply_style(args: &Value) -> Result<Value, String> {
    let profile_ref = args["profile"]
        .as_str()
        .ok_or("Missing profile id or name")?;
    let strength = args["strength"].as_f64().unwrap_or(100.0) as f32;
    let conn = open_catalog_rw()?;
    let p_json: String = conn
        .query_row(
            "SELECT profile_json FROM style_profiles WHERE id = ?1 OR lower(name) = lower(?1) LIMIT 1",
            params![profile_ref],
            |r| r.get(0),
        )
        .map_err(|_| format!("T-Style profile not found: {profile_ref}"))?;
    let profile: PersonalStyleProfile =
        serde_json::from_str(&p_json).map_err(|e| format!("Corrupt T-Style profile: {e}"))?;

    let (src_path, cat_dev) = resolve_source_path_and_develop(args)?;
    let img = load_image(&src_path).map_err(|e| e.to_string())?;
    let analysis = analyze_image(&resize_fit(&img, 512));
    let predicted =
        apply_personal_style(&profile, &analysis, &cat_dev.unwrap_or_default(), strength);

    if let Some(pid) = args["photo_id"].as_str() {
        let dev_str = serde_json::to_string(&predicted).map_err(|e| e.to_string())?;
        let _ = conn.execute(
            "UPDATE photos SET develop_json = ?1, edited = 1 WHERE id = ?2",
            params![dev_str, pid],
        );
    }

    let mut rendered_path = None;
    if let Some(out_str) = args["output_path"].as_str() {
        let out_p = Path::new(out_str);
        let processed = process_image(&img, &predicted).map_err(|e| e.to_string())?;
        export_image(
            &processed,
            out_p,
            &ExportOptions {
                format: infer_export_format(out_p, None),
                quality: 94,
                source_path_for_metadata: Some(src_path.display().to_string()),
                ..ExportOptions::default()
            },
        )
        .map_err(|e| e.to_string())?;
        rendered_path = Some(out_str.to_string());
    }

    Ok(json!({
        "status": "ok",
        "profile": profile.name,
        "output_path": rendered_path,
        "params": predicted
    }))
}

fn handle_batch_smart_export(args: &Value) -> Result<Value, String> {
    let output_dir = Path::new(args["output_dir"].as_str().ok_or("Missing output_dir")?);
    tphoto_engine::output::validate_destination(&Path::new(output_dir).join("export"))
        .map_err(|e| e.to_string())?;
    let fmt = infer_export_format(Path::new("x.jpg"), args["format"].as_str());
    let color_space = parse_color_space(args["color_space"].as_str());
    let quality = args["quality"].as_u64().unwrap_or(94).clamp(1, 100) as u8;
    let max_edge = args["max_edge"].as_u64().map(|v| v as u32);
    let upscale_2x = args["upscale_2x"].as_bool().unwrap_or(false);
    let strip_metadata = args["strip_metadata"].as_bool().unwrap_or(false);
    let watermark_text = args["watermark_text"].as_str().map(ToString::to_string);

    let conn = open_catalog_rw()?;
    let id_filter: Option<std::collections::HashSet<String>> =
        args.get("photo_ids").and_then(|v| v.as_array()).map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(ToString::to_string))
                .collect()
        });
    let flag_filter = args["flag"].as_str().map(ToString::to_string);
    let min_rating = args["min_rating"].as_u64().unwrap_or(0) as u8;

    let mut stmt = conn
        .prepare("SELECT id, path, filename, rating, flag, develop_json FROM photos")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)? as u8,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
            ))
        })
        .map_err(|e| e.to_string())?;

    let mut jobs = Vec::new();
    for (id, path, fname, rating, flag, dev_str) in rows.flatten() {
        if let Some(ref set) = id_filter {
            if !set.contains(&id) {
                continue;
            }
        }
        if rating < min_rating {
            continue;
        }
        if let Some(ref fl) = flag_filter {
            if &flag != fl {
                continue;
            }
        }
        let dev: DevelopParams = serde_json::from_str(&dev_str).unwrap_or_default();
        jobs.push((PathBuf::from(resolve_disk_path(&path)), fname, dev));
    }

    let ext = match fmt {
        ExportFormat::Jpeg | ExportFormat::HdrJpeg => "jpg",
        ExportFormat::Png | ExportFormat::Png16 => "png",
        ExportFormat::Webp => "webp",
        ExportFormat::Tiff | ExportFormat::Tiff16 => "tiff",
        ExportFormat::Heic => "heic",
        ExportFormat::Avif => "avif",
    };

    let results: Vec<Result<String, String>> = jobs
        .par_iter()
        .map(|(src_p, fname, dev)| {
            let f32_img = load_image_f32(src_p, 0, false).map_err(|e| e.to_string())?;
            let processed = process_image_f32(&f32_img, dev).map_err(|e| e.to_string())?;
            let stem = Path::new(fname)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("photo");
            let dst = output_dir.join(format!("{stem}_tphoto.{ext}"));
            let opts = ExportOptions {
                format: fmt,
                quality,
                max_edge,
                upscale_2x,
                color_space,
                strip_metadata,
                watermark_text: watermark_text.clone(),
                source_path_for_metadata: Some(src_p.display().to_string()),
            };
            let dst = tphoto_engine::io::export_batch_image(&processed, &dst, &opts)
                .map_err(|e| e.to_string())?;
            Ok(dst.display().to_string())
        })
        .collect();

    let outputs: Vec<String> = results
        .iter()
        .filter_map(|r| r.as_ref().ok().cloned())
        .collect();
    let errors: Vec<String> = results
        .iter()
        .filter_map(|r| r.as_ref().err().cloned())
        .collect();
    Ok(json!({
        "status": "ok",
        "succeeded": outputs.len(),
        "failed": errors.len(),
        "outputs": outputs,
        "errors": errors
    }))
}

fn handle_list_luts() -> Result<Value, String> {
    let builtin = builtin_luts();
    let (local, _) = scan_local_luts_only();
    Ok(json!({
        "builtin_count": builtin.len(),
        "local_count": local.len(),
        "builtin_luts": builtin,
        "local_luts": local
    }))
}

fn handle_apply_lut(args: &Value) -> Result<Value, String> {
    let input_path = Path::new(args["input_path"].as_str().ok_or("Missing input_path")?);
    let output_path = Path::new(args["output_path"].as_str().ok_or("Missing output_path")?);
    let lut_id = args["lut_id"].as_str().ok_or("Missing lut_id")?;
    let intensity = args["intensity"].as_f64().unwrap_or(85.0).clamp(0.0, 100.0) as f32;

    let img = load_image(input_path).map_err(|e| e.to_string())?;
    let params = DevelopParams {
        lut_id: Some(lut_id.to_string()),
        lut_intensity: intensity,
        ..DevelopParams::default()
    };
    let out = process_image(&img, &params).map_err(|e| e.to_string())?;
    export_image(
        &out,
        output_path,
        &ExportOptions {
            format: infer_export_format(output_path, None),
            quality: 94,
            source_path_for_metadata: Some(input_path.display().to_string()),
            ..ExportOptions::default()
        },
    )
    .map_err(|e| e.to_string())?;
    Ok(json!({
        "status": "ok",
        "lut_id": lut_id,
        "intensity": intensity,
        "output_path": output_path.display().to_string()
    }))
}

fn handle_auto_horizon(args: &Value) -> Result<Value, String> {
    let (src_path, cat_dev) = resolve_source_path_and_develop(args)?;
    let img = load_image(&src_path).map_err(|e| e.to_string())?;
    let sug = detect_horizon_and_smart_crop(&img);

    let mut rendered_path = None;
    if let Some(out_str) = args["output_path"].as_str() {
        let mut dev = cat_dev.unwrap_or_default();
        dev.crop.straighten = sug.straighten_deg;
        dev.crop.left = sug.crop_left;
        dev.crop.top = sug.crop_top;
        dev.crop.right = sug.crop_right;
        dev.crop.bottom = sug.crop_bottom;
        let out_img = process_image(&img, &dev).map_err(|e| e.to_string())?;
        let out_p = Path::new(out_str);
        export_image(
            &out_img,
            out_p,
            &ExportOptions {
                format: infer_export_format(out_p, None),
                quality: 94,
                source_path_for_metadata: Some(src_path.display().to_string()),
                ..ExportOptions::default()
            },
        )
        .map_err(|e| e.to_string())?;
        rendered_path = Some(out_str.to_string());
    }
    Ok(json!({
        "status": "ok",
        "suggestion": sug,
        "output_path": rendered_path
    }))
}
