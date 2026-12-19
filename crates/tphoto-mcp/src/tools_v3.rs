// language: Rust, file: crates/tphoto-mcp/src/tools_v3.rs, target: macOS aarch64
//! MCP 3.0 Studio & v3.5 Full Control Tools (Tools 31..40):
//! Lightroom Folder Batch Pipeline (Auto Straighten + Aspect Auto Crop + Preset/Sample + AI Auto Enhance + Brand Logo + Token Rename),
//! Brand PNG Logo Library & Overlay, Visual Markup (Arrows, Step Badges, Blur/Mosaic Boxes, Shapes, Vietnamese CoreText),
//! Custom Preset saving, Catalog Photo Import, Collection Management, and T-Style Profile listing.

use chrono::Utc;
use rayon::prelude::*;
use rusqlite::params;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tphoto_engine::{
    analyze_image, compute_auto_enhance, detect_horizon_and_smart_crop, export_image_f32,
    is_supported_photo_path, load_image, load_image_f32, probe_image_dimensions, process_image_f32,
    read_exif, resize_fit, AnnotationItem, AnnotationKind, CropTransform, DevelopParams,
    ExportColorSpace, ExportFormat, ExportOptions, LogoOverlayParams,
};
use tphoto_presets::PhotoPreset;

use crate::tools::{
    infer_export_format, notify_live_bridge_async, resolve_preset_params, resolve_tphoto_data_dirs,
};
use crate::tools_v2::{
    open_catalog_rw_pub, resolve_disk_path_pub, resolve_source_path_and_develop_pub,
};

fn primary_data_dir() -> Result<PathBuf, String> {
    let dirs = resolve_tphoto_data_dirs();
    for d in &dirs {
        if d.join("catalog.sqlite3").exists() || d.join("logos").exists() {
            return Ok(d.clone());
        }
    }
    let first = dirs
        .into_iter()
        .next()
        .ok_or_else(|| "Unable to resolve T-Photo data directory".to_string())?;
    fs::create_dir_all(&first).map_err(|e| e.to_string())?;
    Ok(first)
}

pub(crate) fn logos_dir() -> Result<PathBuf, String> {
    let dir = primary_data_dir()?.join("logos");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

fn sanitize_stem(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '-' | '_' | ' ' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    if trimmed.is_empty() {
        "photo".to_string()
    } else {
        trimmed.to_string()
    }
}

fn parse_aspect_ratio(spec: Option<&str>) -> Option<f32> {
    let raw = spec?.trim().to_ascii_lowercase();
    if raw.is_empty() || raw == "original" || raw == "none" {
        return None;
    }
    match raw.as_str() {
        "1:1" | "square" => Some(1.0),
        "4:5" | "instagram" => Some(4.0 / 5.0),
        "5:4" => Some(5.0 / 4.0),
        "3:2" => Some(3.0 / 2.0),
        "2:3" => Some(2.0 / 3.0),
        "4:3" => Some(4.0 / 3.0),
        "3:4" => Some(3.0 / 4.0),
        "16:9" => Some(16.0 / 9.0),
        "9:16" | "story" | "reels" => Some(9.0 / 16.0),
        "21:9" | "cinema" => Some(21.0 / 9.0),
        other => {
            if let Some((a, b)) = other.split_once(':') {
                let w = a.trim().parse::<f32>().ok()?;
                let h = b.trim().parse::<f32>().ok()?;
                if w > 0.0 && h > 0.0 {
                    return Some(w / h);
                }
            }
            None
        }
    }
}

fn apply_aspect_crop(
    img_w: u32,
    img_h: u32,
    base: CropTransform,
    target_aspect: f32,
    focal: Option<(f32, f32)>,
) -> CropTransform {
    let fw = img_w.max(1) as f32;
    let fh = img_h.max(1) as f32;
    let base_l = base.left.clamp(0.0, 0.92);
    let base_t = base.top.clamp(0.0, 0.92);
    let base_r = base.right.clamp(base_l + 0.08, 1.0);
    let base_b = base.bottom.clamp(base_t + 0.08, 1.0);
    let avail_px_w = (base_r - base_l) * fw;
    let avail_px_h = (base_b - base_t) * fh;
    let cur_aspect = avail_px_w / avail_px_h.max(1.0);
    let (new_px_w, new_px_h) = if cur_aspect > target_aspect {
        (avail_px_h * target_aspect, avail_px_h)
    } else {
        (avail_px_w, avail_px_w / target_aspect.max(1e-4))
    };
    let nw = (new_px_w / fw).clamp(0.05, base_r - base_l);
    let nh = (new_px_h / fh).clamp(0.05, base_b - base_t);
    let (fx, fy) = focal.unwrap_or(((base_l + base_r) * 0.5, (base_t + base_b) * 0.5));
    let cx = fx.clamp(base_l + nw * 0.5, base_r - nw * 0.5);
    let cy = fy.clamp(base_t + nh * 0.5, base_b - nh * 0.5);
    CropTransform {
        left: (cx - nw * 0.5).clamp(0.0, 1.0 - nw),
        top: (cy - nh * 0.5).clamp(0.0, 1.0 - nh),
        right: (cx + nw * 0.5).clamp(nw, 1.0),
        bottom: (cy + nh * 0.5).clamp(nh, 1.0),
        ..base
    }
}

fn collect_photos_recursive(dir: &Path, recursive: bool, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 6 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut children: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    children.sort();
    for p in children {
        if p.is_file() && is_supported_photo_path(&p) {
            out.push(p);
        } else if recursive && p.is_dir() {
            collect_photos_recursive(&p, true, out, depth + 1);
        }
    }
}

fn parse_color_space(raw: Option<&str>) -> ExportColorSpace {
    match raw.unwrap_or("srgb").trim().to_ascii_lowercase().as_str() {
        "display_p3" | "p3" | "displayp3" => ExportColorSpace::DisplayP3,
        "adobe_rgb" | "adobergb" => ExportColorSpace::AdobeRgb,
        "pro_photo_rgb" | "prophoto" | "prophotorgb" => ExportColorSpace::ProPhotoRgb,
        _ => ExportColorSpace::Srgb,
    }
}

fn format_batch_filename(
    orig_name: &str,
    folder_name: &str,
    preset_name: &str,
    index: usize,
    rename: &Value,
    ext: &str,
) -> String {
    let orig_stem = Path::new(orig_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("photo");
    let template = rename["template"].as_str().unwrap_or("{prefix}_{seq:03}");
    let prefix = rename["prefix"].as_str().unwrap_or("TPhoto");
    let start_number = rename["start_number"].as_u64().unwrap_or(1) as u32;
    let find_text = rename["find_text"].as_str().unwrap_or("");
    let replace_text = rename["replace_text"].as_str().unwrap_or("");
    let case_mode = rename["case_mode"].as_str().unwrap_or("keep");

    let seq = start_number.saturating_add(index as u32);
    let date_str = Utc::now().format("%Y%m%d").to_string();
    let clean_preset = if preset_name.trim().is_empty() {
        "Edited"
    } else {
        preset_name.trim()
    };

    let mut out = if template.trim().is_empty() {
        orig_stem.to_string()
    } else {
        template
            .replace("{name}", orig_stem)
            .replace("{prefix}", prefix.trim())
            .replace("{seq:04}", &format!("{seq:04}"))
            .replace("{seq:03}", &format!("{seq:03}"))
            .replace("{seq:02}", &format!("{seq:02}"))
            .replace("{seq}", &seq.to_string())
            .replace("{date}", &date_str)
            .replace("{folder}", folder_name.trim())
            .replace("{preset}", clean_preset)
    };

    if !find_text.is_empty() {
        out = out.replace(find_text, replace_text);
    }
    out = sanitize_stem(&out);
    out = match case_mode {
        "lower" => out.to_lowercase(),
        "upper" => out.to_uppercase(),
        _ => out,
    };
    format!("{out}.{ext}")
}

pub(crate) fn list_saved_logos_json() -> Vec<Value> {
    let Ok(dir) = logos_dir() else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    let mut items = Vec::new();
    for p in paths {
        if !p.is_file() {
            continue;
        }
        let ext = p
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        if !matches!(ext.as_str(), "png" | "webp" | "jpg" | "jpeg") {
            continue;
        }
        let id = p
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("logo")
            .to_string();
        let display_name = id
            .strip_prefix("logo-")
            .and_then(|s| s.rsplit_once('-').map(|(a, _)| a))
            .unwrap_or(&id)
            .to_string();
        let (width, height) = probe_image_dimensions(&p).unwrap_or((256, 256));
        items.push(json!({
            "id": id,
            "name": display_name,
            "path": p.display().to_string(),
            "width": width,
            "height": height
        }));
    }
    items
}

pub fn tool_definitions_v3() -> Vec<Value> {
    vec![
        json!({
            "name": "batch_folder_pipeline",
            "description": "Full Lightroom-class Folder Batch Pipeline (parallel Rayon 32-bit ICC): auto-straighten horizon, auto aspect-ratio crop (16:9, 3:2, 4:3, 4:5, 1:1, 9:16), apply built-in/user/Adobe preset or explicit DevelopParams (0..200%), optional AI Auto Enhance, optional Brand PNG Logo overlay, Lightroom token batch rename ({prefix}, {name}, {seq:03}, {seq:04}, {date}, {folder}, {preset}), and multi-format export.",
            "inputSchema": {
                "type": "object",
                "required": ["output_dir"],
                "properties": {
                    "input_dir": { "type": "string", "description": "Folder of source photos to process" },
                    "source_paths": { "type": "array", "items": { "type": "string" }, "description": "Optional explicit list of source image paths (alternative to input_dir)" },
                    "output_dir": { "type": "string" },
                    "recursive": { "type": "boolean" },
                    "preset": { "type": "string", "description": "Preset id/name (built-in, saved user, or .xmp/.lrtemplate path)" },
                    "params": { "type": "object", "description": "Optional explicit DevelopParams template" },
                    "preset_amount": { "type": "number", "description": "0..200 (default 100)" },
                    "auto_straighten": { "type": "boolean" },
                    "auto_crop_aspect": { "type": "string", "description": "e.g. 'original', '16:9', '3:2', '4:3', '4:5', '1:1', '9:16'" },
                    "auto_enhance": { "type": "boolean" },
                    "logo_overlay": { "type": "object", "description": "Optional LogoOverlayParams ({enabled, logo_path, anchor, scale, opacity, rotation, margin, blend_mode})" },
                    "rename": {
                        "type": "object",
                        "properties": {
                            "template": { "type": "string" },
                            "prefix": { "type": "string" },
                            "start_number": { "type": "integer" },
                            "find_text": { "type": "string" },
                            "replace_text": { "type": "string" },
                            "case_mode": { "type": "string", "enum": ["keep", "lower", "upper"] }
                        }
                    },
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
            "name": "list_brand_logos",
            "description": "List all persistent Brand PNG/WebP/JPG logos saved in T-Photo's Brand Logo library.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "import_brand_logo",
            "description": "Import a local PNG/WebP/JPG logo file into T-Photo's persistent Brand Logo library for reuse across Develop and Batch Studio.",
            "inputSchema": {
                "type": "object",
                "required": ["source_path"],
                "properties": {
                    "source_path": { "type": "string", "description": "Absolute path to PNG/WebP/JPG logo file" }
                }
            }
        }),
        json!({
            "name": "apply_logo_overlay",
            "description": "Apply a Brand PNG Logo onto a photo (by input_path -> output_path and/or non-destructively onto a catalog photo_id with live studio sync). Supports 9 quick anchors, custom (x, y), diagonal 'tile' watermark mode, scale, opacity, rotation, margin, and blend modes (normal, multiply, screen, soft_light).",
            "inputSchema": {
                "type": "object",
                "required": ["logo_path"],
                "properties": {
                    "input_path": { "type": "string" },
                    "photo_id": { "type": "string" },
                    "output_path": { "type": "string" },
                    "logo_path": { "type": "string", "description": "Path or saved logo id from list_brand_logos" },
                    "anchor": { "type": "string", "enum": ["top_left", "top_center", "top_right", "center_left", "center", "center_right", "bottom_left", "bottom_center", "bottom_right", "custom", "tile"] },
                    "x": { "type": "number", "description": "Custom normalized center X (0..1)" },
                    "y": { "type": "number", "description": "Custom normalized center Y (0..1)" },
                    "scale": { "type": "number", "description": "Logo width % of photo (5..60, default 16)" },
                    "opacity": { "type": "number", "description": "0..100 (default 85)" },
                    "rotation": { "type": "number", "description": "-180..180 degrees" },
                    "margin": { "type": "number", "description": "Edge margin % (0..20, default 3.5)" },
                    "blend_mode": { "type": "string", "enum": ["normal", "multiply", "screen", "soft_light"] }
                }
            }
        }),
        json!({
            "name": "add_markup_annotations",
            "description": "Add non-destructive Visual Markup annotations onto a photo (arrow, step_badge 1-2-3, blur_box Gaussian privacy blur, mosaic_box pixelation, rect, ellipse, line, or Vietnamese UTF-8 CoreText text label). Renders to output_path and/or persists onto catalog photo_id with live studio sync.",
            "inputSchema": {
                "type": "object",
                "required": ["annotations"],
                "properties": {
                    "input_path": { "type": "string" },
                    "photo_id": { "type": "string" },
                    "output_path": { "type": "string" },
                    "replace_existing": { "type": "boolean", "description": "If true, replace existing annotations instead of appending" },
                    "annotations": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "required": ["kind", "x1", "y1"],
                            "properties": {
                                "kind": { "type": "string", "enum": ["arrow", "step_badge", "blur_box", "mosaic_box", "rect", "ellipse", "line", "text"] },
                                "x1": { "type": "number" },
                                "y1": { "type": "number" },
                                "x2": { "type": "number" },
                                "y2": { "type": "number" },
                                "color": { "type": "string" },
                                "bg_color": { "type": "string" },
                                "stroke_width": { "type": "number" },
                                "opacity": { "type": "number" },
                                "strength": { "type": "number" },
                                "number": { "type": "integer" },
                                "text": { "type": "string" },
                                "font_size": { "type": "number" },
                                "fill_opacity": { "type": "number" },
                                "corner_radius": { "type": "number" },
                                "double_arrow": { "type": "boolean" }
                            }
                        }
                    }
                }
            }
        }),
        json!({
            "name": "clear_markup_annotations",
            "description": "Remove all (or specific annotation_ids) Visual Markup items from a catalog photo and sync the live Studio window.",
            "inputSchema": {
                "type": "object",
                "required": ["photo_id"],
                "properties": {
                    "photo_id": { "type": "string" },
                    "annotation_ids": { "type": "array", "items": { "type": "string" } }
                }
            }
        }),
        json!({
            "name": "save_custom_preset",
            "description": "Save a new reusable custom preset into T-Photo's SQLite catalog (from explicit DevelopParams JSON or from an existing catalog photo_id).",
            "inputSchema": {
                "type": "object",
                "required": ["name"],
                "properties": {
                    "name": { "type": "string" },
                    "category": { "type": "string" },
                    "description": { "type": "string" },
                    "photo_id": { "type": "string", "description": "Optional catalog photo_id whose current DevelopParams will be saved" },
                    "params": { "type": "object", "description": "Optional explicit DevelopParams JSON" }
                }
            }
        }),
        json!({
            "name": "catalog_import_photos",
            "description": "Import one or more image files or folders recursively into T-Photo's SQLite catalog (with EXIF & dimension probing) and notify the live Studio window.",
            "inputSchema": {
                "type": "object",
                "required": ["paths"],
                "properties": {
                    "paths": { "type": "array", "items": { "type": "string" } },
                    "recursive": { "type": "boolean" }
                }
            }
        }),
        json!({
            "name": "catalog_manage_collections",
            "description": "Manage T-Photo Catalog Collections: list, create, delete, add_photos, remove_photo, or list_photos.",
            "inputSchema": {
                "type": "object",
                "required": ["action"],
                "properties": {
                    "action": { "type": "string", "enum": ["list", "create", "delete", "add_photos", "remove_photo", "list_photos"] },
                    "collection_id": { "type": "string" },
                    "name": { "type": "string" },
                    "photo_ids": { "type": "array", "items": { "type": "string" } },
                    "photo_id": { "type": "string" }
                }
            }
        }),
        json!({
            "name": "list_style_profiles",
            "description": "List all locally trained T-Style Personal Color Learning profiles stored in T-Photo's SQLite catalog.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
    ]
}

pub fn call_tool_v3(name: &str, args: &Value) -> Option<Result<Value, String>> {
    match name {
        "batch_folder_pipeline" => Some(handle_batch_folder_pipeline(args)),
        "list_brand_logos" => Some(Ok(json!({
            "count": list_saved_logos_json().len(),
            "logos": list_saved_logos_json()
        }))),
        "import_brand_logo" => Some(handle_import_brand_logo(args)),
        "apply_logo_overlay" => Some(handle_apply_logo_overlay(args)),
        "add_markup_annotations" => Some(handle_add_markup_annotations(args)),
        "clear_markup_annotations" => Some(handle_clear_markup_annotations(args)),
        "save_custom_preset" => Some(handle_save_custom_preset(args)),
        "catalog_import_photos" => Some(handle_catalog_import_photos(args)),
        "catalog_manage_collections" => Some(handle_catalog_manage_collections(args)),
        "list_style_profiles" => Some(handle_list_style_profiles()),
        _ => None,
    }
}

fn resolve_logo_path(raw: &str) -> Result<String, String> {
    let direct = Path::new(raw);
    if direct.exists() && direct.is_file() {
        return Ok(raw.to_string());
    }
    let low = raw.trim().to_ascii_lowercase();
    for item in list_saved_logos_json() {
        let id = item["id"].as_str().unwrap_or("").to_ascii_lowercase();
        let name = item["name"].as_str().unwrap_or("").to_ascii_lowercase();
        if id == low || name == low || name.contains(&low) {
            if let Some(p) = item["path"].as_str() {
                return Ok(p.to_string());
            }
        }
    }
    Err(format!("Brand logo not found: {raw}"))
}

fn handle_batch_folder_pipeline(args: &Value) -> Result<Value, String> {
    let output_dir = args["output_dir"].as_str().ok_or("Missing output_dir")?;
    let recursive = args["recursive"].as_bool().unwrap_or(false);
    let mut source_paths: Vec<PathBuf> = Vec::new();
    let mut folder_name = "Batch".to_string();

    if let Some(arr) = args["source_paths"].as_array() {
        for v in arr {
            if let Some(s) = v.as_str() {
                let p = PathBuf::from(resolve_disk_path_pub(s));
                if p.is_file() {
                    source_paths.push(p);
                }
            }
        }
    } else if let Some(in_dir) = args["input_dir"].as_str() {
        let dir = Path::new(in_dir);
        if !dir.is_dir() {
            return Err(format!("input_dir not found: {in_dir}"));
        }
        folder_name = dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Batch")
            .to_string();
        collect_photos_recursive(dir, recursive, &mut source_paths, 0);
    } else {
        return Err("Provide either input_dir or source_paths".to_string());
    }

    if source_paths.is_empty() {
        return Err("No supported photos found for batch_folder_pipeline".to_string());
    }

    fs::create_dir_all(output_dir).map_err(|e| e.to_string())?;

    let preset_amount = args["preset_amount"].as_f64().unwrap_or(100.0) as f32;
    let (preset_name, develop_template) = if args["params"].is_object() {
        let dev: DevelopParams = serde_json::from_value(args["params"].clone())
            .map_err(|e| format!("Invalid params: {e}"))?;
        ("Custom".to_string(), Some(dev))
    } else if let Some(pr) = args["preset"].as_str() {
        let (n, p) = resolve_preset_params(pr)?;
        (n, Some(p))
    } else {
        (String::new(), None)
    };

    let auto_straighten = args["auto_straighten"].as_bool().unwrap_or(false);
    let target_aspect = parse_aspect_ratio(args["auto_crop_aspect"].as_str());
    let auto_enhance = args["auto_enhance"].as_bool().unwrap_or(false);
    let quality = args["quality"].as_u64().unwrap_or(92).clamp(1, 100) as u8;
    let max_edge = args["max_edge"].as_u64().map(|v| v as u32);
    let upscale_2x = args["upscale_2x"].as_bool().unwrap_or(false);
    let strip_metadata = args["strip_metadata"].as_bool().unwrap_or(false);
    let watermark_text = args["watermark_text"].as_str().map(ToString::to_string);
    let color_space = parse_color_space(args["color_space"].as_str());
    let format = infer_export_format(Path::new("out.jpg"), args["format"].as_str());
    let ext = match format {
        ExportFormat::Jpeg | ExportFormat::HdrJpeg => "jpg",
        ExportFormat::Png | ExportFormat::Png16 => "png",
        ExportFormat::Webp => "webp",
        ExportFormat::Tiff | ExportFormat::Tiff16 => "tiff",
        ExportFormat::Heic => "heic",
        ExportFormat::Avif => "avif",
    };

    let batch_logo: Option<LogoOverlayParams> = if args["logo_overlay"].is_object() {
        let mut logo: LogoOverlayParams = serde_json::from_value(args["logo_overlay"].clone())
            .map_err(|e| format!("Invalid logo_overlay: {e}"))?;
        if logo.enabled && !logo.logo_path.is_empty() {
            logo.logo_path = resolve_logo_path(&logo.logo_path)?;
        }
        Some(logo)
    } else {
        None
    };

    let rename_cfg = args.get("rename").cloned().unwrap_or_else(|| json!({}));
    let used_names = Mutex::new(HashSet::<String>::new());

    let results: Vec<Result<String, String>> = source_paths
        .par_iter()
        .enumerate()
        .map(|(idx, src_path)| {
            let orig_name = src_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("photo.jpg")
                .to_string();
            let full_f32 =
                load_image_f32(src_path, 0, false).map_err(|e| format!("{orig_name}: {e}"))?;

            let mut dev = if let Some(ref tpl) = develop_template {
                let mut scaled = tpl.scaled(preset_amount);
                scaled.crop = CropTransform::default();
                scaled.heal_spots.clear();
                scaled.annotations.clear();
                scaled
            } else {
                DevelopParams::default()
            };

            if auto_enhance || auto_straighten || target_aspect.is_some() {
                let proxy = resize_fit(&full_f32.to_rgb8(), 640);
                if auto_enhance {
                    let auto_p = compute_auto_enhance(&analyze_image(&proxy));
                    dev.exposure = (dev.exposure + auto_p.exposure * 0.65).clamp(-5.0, 5.0);
                    dev.shadows = (dev.shadows + auto_p.shadows * 0.5).clamp(-100.0, 100.0);
                    dev.highlights =
                        (dev.highlights + auto_p.highlights * 0.5).clamp(-100.0, 100.0);
                    dev.whites = (dev.whites + auto_p.whites * 0.45).clamp(-100.0, 100.0);
                    dev.blacks = (dev.blacks + auto_p.blacks * 0.45).clamp(-100.0, 100.0);
                }
                let mut focal: Option<(f32, f32)> = None;
                if auto_straighten {
                    let s = detect_horizon_and_smart_crop(&proxy);
                    dev.crop = CropTransform {
                        left: s.crop_left,
                        top: s.crop_top,
                        right: s.crop_right,
                        bottom: s.crop_bottom,
                        straighten: s.straighten_deg,
                        ..CropTransform::default()
                    };
                    let [sx, sy, sw, sh] = s.saliency_rect;
                    if sw > 0.02 && sh > 0.02 {
                        focal = Some((sx + sw * 0.5, sy + sh * 0.5));
                    }
                }
                if let Some(aspect) = target_aspect {
                    dev.crop =
                        apply_aspect_crop(full_f32.width, full_f32.height, dev.crop, aspect, focal);
                }
            }

            if let Some(ref logo) = batch_logo {
                if logo.enabled && !logo.logo_path.is_empty() {
                    dev.logo_overlay = logo.clone();
                }
            }

            let processed =
                process_image_f32(&full_f32, &dev).map_err(|e| format!("{orig_name}: {e}"))?;
            let base_filename = format_batch_filename(
                &orig_name,
                &folder_name,
                &preset_name,
                idx,
                &rename_cfg,
                ext,
            );
            let final_name = {
                let mut guard = used_names.lock().map_err(|e| e.to_string())?;
                if guard.insert(base_filename.to_lowercase()) {
                    base_filename
                } else {
                    let stem = Path::new(&base_filename)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("photo");
                    let mut n = 2u32;
                    loop {
                        let cand = format!("{stem}_{n}.{ext}");
                        if guard.insert(cand.to_lowercase()) {
                            break cand;
                        }
                        n += 1;
                    }
                }
            };

            let out_path = Path::new(output_dir).join(&final_name);
            let opts = ExportOptions {
                format,
                quality,
                max_edge,
                upscale_2x,
                color_space,
                strip_metadata,
                watermark_text: watermark_text.clone(),
                source_path_for_metadata: Some(src_path.display().to_string()),
            };
            export_image_f32(&processed, &out_path, &opts)
                .map_err(|e| format!("{orig_name}: {e}"))?;
            Ok(out_path.display().to_string())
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
        "total": source_paths.len(),
        "succeeded": outputs.len(),
        "failed": errors.len(),
        "output_dir": output_dir,
        "outputs": outputs,
        "errors": errors
    }))
}

fn handle_import_brand_logo(args: &Value) -> Result<Value, String> {
    let source_path = args["source_path"].as_str().ok_or("Missing source_path")?;
    let src = Path::new(source_path);
    if !src.exists() || !src.is_file() {
        return Err(format!("Logo file not found: {source_path}"));
    }
    let decoded = image::open(src).map_err(|e| format!("Invalid logo image: {e}"))?;
    let width = decoded.width();
    let height = decoded.height();
    let ext = src
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .filter(|e| matches!(e.as_str(), "png" | "webp" | "jpg" | "jpeg"))
        .unwrap_or_else(|| "png".to_string());
    let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("logo");
    let safe_stem = sanitize_stem(stem);
    let id = format!("logo-{safe_stem}-{}", Utc::now().timestamp_millis());
    let dst = logos_dir()?.join(format!("{id}.{ext}"));
    fs::copy(src, &dst).map_err(|e| e.to_string())?;
    notify_live_bridge_async("catalog_sync", json!({ "logos_changed": true }));
    Ok(json!({
        "status": "ok",
        "id": id,
        "name": stem,
        "path": dst.display().to_string(),
        "width": width,
        "height": height
    }))
}

fn handle_apply_logo_overlay(args: &Value) -> Result<Value, String> {
    let raw_logo = args["logo_path"].as_str().ok_or("Missing logo_path")?;
    let resolved_logo = resolve_logo_path(raw_logo)?;
    let logo = LogoOverlayParams {
        enabled: true,
        logo_path: resolved_logo,
        anchor: args["anchor"]
            .as_str()
            .unwrap_or("bottom_right")
            .to_string(),
        x: args["x"].as_f64().unwrap_or(0.5) as f32,
        y: args["y"].as_f64().unwrap_or(0.5) as f32,
        scale: (args["scale"].as_f64().unwrap_or(16.0) as f32).clamp(3.0, 80.0),
        opacity: (args["opacity"].as_f64().unwrap_or(85.0) as f32).clamp(0.0, 100.0),
        rotation: (args["rotation"].as_f64().unwrap_or(0.0) as f32).clamp(-180.0, 180.0),
        margin: (args["margin"].as_f64().unwrap_or(3.5) as f32).clamp(0.0, 25.0),
        blend_mode: args["blend_mode"].as_str().unwrap_or("normal").to_string(),
    };

    let (src_path, cat_dev) = resolve_source_path_and_develop_pub(args)?;
    let mut dev = cat_dev.unwrap_or_default();
    dev.logo_overlay = logo.clone();

    if let Some(pid) = args["photo_id"].as_str() {
        let conn = open_catalog_rw_pub()?;
        let dev_str = serde_json::to_string(&dev).map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE photos SET develop_json = ?1, edited = 1 WHERE id = ?2",
            params![dev_str, pid],
        )
        .map_err(|e| e.to_string())?;
        notify_live_bridge_async(
            "set_params",
            json!({ "photo_id": pid, "params": { "logo_overlay": logo } }),
        );
    }

    if let Some(out_path) = args["output_path"].as_str() {
        let full = load_image_f32(&src_path, 0, false).map_err(|e| e.to_string())?;
        let rendered = process_image_f32(&full, &dev).map_err(|e| e.to_string())?;
        let out_p = Path::new(out_path);
        export_image_f32(
            &rendered,
            out_p,
            &ExportOptions {
                format: infer_export_format(out_p, None),
                quality: 94,
                source_path_for_metadata: Some(src_path.display().to_string()),
                ..ExportOptions::default()
            },
        )
        .map_err(|e| e.to_string())?;
    }

    Ok(json!({
        "status": "ok",
        "logo_overlay": dev.logo_overlay,
        "photo_id": args.get("photo_id"),
        "output_path": args.get("output_path")
    }))
}

fn parse_annotation_kind(raw: &str) -> Result<AnnotationKind, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "arrow" => Ok(AnnotationKind::Arrow),
        "step_badge" | "badge" | "number" => Ok(AnnotationKind::StepBadge),
        "blur_box" | "blur" => Ok(AnnotationKind::BlurBox),
        "mosaic_box" | "mosaic" | "pixelate" => Ok(AnnotationKind::MosaicBox),
        "rect" | "rectangle" | "box" => Ok(AnnotationKind::Rect),
        "ellipse" | "circle" => Ok(AnnotationKind::Ellipse),
        "line" => Ok(AnnotationKind::Line),
        "text" | "label" => Ok(AnnotationKind::Text),
        other => Err(format!("Unknown annotation kind: {other}")),
    }
}

fn handle_add_markup_annotations(args: &Value) -> Result<Value, String> {
    let arr = args["annotations"]
        .as_array()
        .ok_or("Missing annotations array")?;
    if arr.is_empty() {
        return Err("annotations array cannot be empty".to_string());
    }

    let (src_path, cat_dev) = resolve_source_path_and_develop_pub(args)?;
    let mut dev = cat_dev.unwrap_or_default();
    if args["replace_existing"].as_bool().unwrap_or(false) {
        dev.annotations.clear();
    }

    let mut next_badge = dev
        .annotations
        .iter()
        .filter(|a| a.kind == AnnotationKind::StepBadge)
        .map(|a| a.number)
        .max()
        .unwrap_or(0)
        + 1;

    let mut added = Vec::new();
    for (idx, item) in arr.iter().enumerate() {
        let kind = parse_annotation_kind(item["kind"].as_str().ok_or("Missing annotation.kind")?)?;
        let x1 = (item["x1"].as_f64().ok_or("Missing annotation.x1")? as f32).clamp(0.0, 1.0);
        let y1 = (item["y1"].as_f64().ok_or("Missing annotation.y1")? as f32).clamp(0.0, 1.0);
        let x2 = (item["x2"].as_f64().unwrap_or(x1 as f64) as f32).clamp(0.0, 1.0);
        let y2 = (item["y2"].as_f64().unwrap_or(y1 as f64) as f32).clamp(0.0, 1.0);
        let num = if kind == AnnotationKind::StepBadge {
            let n = item["number"]
                .as_u64()
                .map(|v| v as u32)
                .unwrap_or(next_badge);
            next_badge = next_badge.max(n) + 1;
            n
        } else {
            item["number"].as_u64().unwrap_or(1) as u32
        };

        let ann = AnnotationItem {
            id: item["id"]
                .as_str()
                .map(ToString::to_string)
                .unwrap_or_else(|| format!("ann-mcp-{}-{idx}", Utc::now().timestamp_millis())),
            kind,
            x1,
            y1,
            x2,
            y2,
            color: item["color"].as_str().unwrap_or("#F43F5E").to_string(),
            bg_color: item["bg_color"].as_str().unwrap_or("#0F1116").to_string(),
            stroke_width: (item["stroke_width"].as_f64().unwrap_or(4.5) as f32).clamp(1.0, 30.0),
            opacity: (item["opacity"].as_f64().unwrap_or(100.0) as f32).clamp(0.0, 100.0),
            strength: (item["strength"].as_f64().unwrap_or(55.0) as f32).clamp(5.0, 100.0),
            number: num,
            text: item["text"].as_str().unwrap_or("").to_string(),
            font_size: (item["font_size"].as_f64().unwrap_or(32.0) as f32).clamp(8.0, 120.0),
            fill_opacity: (item["fill_opacity"].as_f64().unwrap_or(0.0) as f32).clamp(0.0, 100.0),
            corner_radius: (item["corner_radius"].as_f64().unwrap_or(8.0) as f32).clamp(0.0, 50.0),
            double_arrow: item["double_arrow"].as_bool().unwrap_or(false),
            visible: true,
        };
        added.push(ann.clone());
        dev.annotations.push(ann);
    }

    if let Some(pid) = args["photo_id"].as_str() {
        let conn = open_catalog_rw_pub()?;
        let dev_str = serde_json::to_string(&dev).map_err(|e| e.to_string())?;
        conn.execute(
            "UPDATE photos SET develop_json = ?1, edited = 1 WHERE id = ?2",
            params![dev_str, pid],
        )
        .map_err(|e| e.to_string())?;
        notify_live_bridge_async(
            "set_params",
            json!({ "photo_id": pid, "params": { "annotations": dev.annotations } }),
        );
    }

    if let Some(out_path) = args["output_path"].as_str() {
        let full = load_image_f32(&src_path, 0, false).map_err(|e| e.to_string())?;
        let rendered = process_image_f32(&full, &dev).map_err(|e| e.to_string())?;
        let out_p = Path::new(out_path);
        export_image_f32(
            &rendered,
            out_p,
            &ExportOptions {
                format: infer_export_format(out_p, None),
                quality: 94,
                source_path_for_metadata: Some(src_path.display().to_string()),
                ..ExportOptions::default()
            },
        )
        .map_err(|e| e.to_string())?;
    }

    Ok(json!({
        "status": "ok",
        "added_count": added.len(),
        "total_annotations": dev.annotations.len(),
        "annotations": dev.annotations,
        "output_path": args.get("output_path")
    }))
}

fn handle_clear_markup_annotations(args: &Value) -> Result<Value, String> {
    let photo_id = args["photo_id"].as_str().ok_or("Missing photo_id")?;
    let conn = open_catalog_rw_pub()?;
    let raw_dev: String = conn
        .query_row(
            "SELECT develop_json FROM photos WHERE id = ?1 LIMIT 1",
            params![photo_id],
            |r| r.get(0),
        )
        .map_err(|_| format!("Photo ID not found: {photo_id}"))?;
    let mut dev: DevelopParams = serde_json::from_str(&raw_dev).unwrap_or_default();
    let before = dev.annotations.len();

    if let Some(ids) = args["annotation_ids"].as_array() {
        let remove_set: HashSet<String> = ids
            .iter()
            .filter_map(|v| v.as_str().map(ToString::to_string))
            .collect();
        dev.annotations.retain(|a| !remove_set.contains(&a.id));
    } else {
        dev.annotations.clear();
    }

    let dev_str = serde_json::to_string(&dev).map_err(|e| e.to_string())?;
    conn.execute(
        "UPDATE photos SET develop_json = ?1 WHERE id = ?2",
        params![dev_str, photo_id],
    )
    .map_err(|e| e.to_string())?;
    notify_live_bridge_async(
        "set_params",
        json!({ "photo_id": photo_id, "params": { "annotations": dev.annotations } }),
    );

    Ok(json!({
        "status": "ok",
        "photo_id": photo_id,
        "removed": before.saturating_sub(dev.annotations.len()),
        "remaining": dev.annotations.len()
    }))
}

fn handle_save_custom_preset(args: &Value) -> Result<Value, String> {
    let name = args["name"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or("Missing non-empty name")?;
    let category = args["category"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("User Presets");
    let description = args["description"].as_str().unwrap_or("");

    let conn = open_catalog_rw_pub()?;
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS user_presets (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            category TEXT NOT NULL,
            description TEXT NOT NULL,
            tags_json TEXT NOT NULL,
            source TEXT NOT NULL,
            favorite INTEGER NOT NULL DEFAULT 0,
            params_json TEXT NOT NULL,
            created_at TEXT NOT NULL
        );",
    )
    .map_err(|e| e.to_string())?;

    let dev: DevelopParams = if args["params"].is_object() {
        serde_json::from_value(args["params"].clone())
            .map_err(|e| format!("Invalid params: {e}"))?
    } else if let Some(pid) = args["photo_id"].as_str() {
        let raw: String = conn
            .query_row(
                "SELECT develop_json FROM photos WHERE id = ?1 LIMIT 1",
                params![pid],
                |r| r.get(0),
            )
            .map_err(|_| format!("Photo ID not found: {pid}"))?;
        serde_json::from_str(&raw).unwrap_or_default()
    } else {
        DevelopParams::default()
    };

    let slug: String = name
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let preset = PhotoPreset {
        id: format!("user:{slug}-{}", &uuid::Uuid::new_v4().to_string()[..6]),
        name: name.to_string(),
        category: category.to_string(),
        description: description.to_string(),
        tags: vec!["custom".to_string(), "mcp".to_string()],
        source: "user".to_string(),
        favorite: true,
        params: dev,
    };
    let tags_json = serde_json::to_string(&preset.tags).map_err(|e| e.to_string())?;
    let params_json = serde_json::to_string(&preset.params).map_err(|e| e.to_string())?;
    conn.execute(
        "INSERT OR REPLACE INTO user_presets (id, name, category, description, tags_json, source, favorite, params_json, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            preset.id,
            preset.name,
            preset.category,
            preset.description,
            tags_json,
            preset.source,
            if preset.favorite { 1 } else { 0 },
            params_json,
            Utc::now().to_rfc3339()
        ],
    )
    .map_err(|e| e.to_string())?;
    notify_live_bridge_async("catalog_sync", json!({ "presets_changed": true }));

    Ok(json!({
        "status": "ok",
        "preset": {
            "id": preset.id,
            "name": preset.name,
            "category": preset.category,
            "source": preset.source
        }
    }))
}

fn handle_catalog_import_photos(args: &Value) -> Result<Value, String> {
    let arr = args["paths"].as_array().ok_or("Missing paths array")?;
    let recursive = args["recursive"].as_bool().unwrap_or(true);
    let mut expanded: Vec<PathBuf> = Vec::new();
    for v in arr {
        if let Some(s) = v.as_str() {
            let p = PathBuf::from(s);
            if p.is_dir() {
                collect_photos_recursive(&p, recursive, &mut expanded, 0);
            } else if p.is_file() && is_supported_photo_path(&p) {
                expanded.push(p);
            }
        }
    }

    let conn = open_catalog_rw_pub()?;
    let mut imported = Vec::new();
    let now = Utc::now().to_rfc3339();
    for path in expanded {
        let canonical = fs::canonicalize(&path).unwrap_or(path);
        let path_str = canonical.display().to_string();
        if let Ok(existing_id) = conn.query_row(
            "SELECT id FROM photos WHERE path = ?1 LIMIT 1",
            params![path_str],
            |r| r.get::<_, String>(0),
        ) {
            imported
                .push(json!({ "id": existing_id, "path": path_str, "already_in_catalog": true }));
            continue;
        }
        let (w, h) = match probe_image_dimensions(&canonical) {
            Some(dims) => dims,
            None => match load_image(&canonical) {
                Ok(im) => (im.width(), im.height()),
                Err(_) => continue,
            },
        };
        let exif = read_exif(&canonical, w, h);
        let fname = canonical
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("photo")
            .to_string();
        let id = uuid::Uuid::new_v4().to_string();
        let dev_json =
            serde_json::to_string(&DevelopParams::default()).unwrap_or_else(|_| "{}".into());
        let exif_json = serde_json::to_string(&exif).unwrap_or_else(|_| "{}".into());
        if conn
            .execute(
                "INSERT INTO photos (id, path, filename, width, height, file_size, format_label, rating, flag, color_label, edited, develop_json, exif_json, imported_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, 'none', 'none', 0, ?8, ?9, ?10)",
                params![id, path_str, fname, w as i64, h as i64, exif.file_size_bytes as i64, exif.format_label, dev_json, exif_json, now],
            )
            .is_ok()
        {
            imported.push(json!({ "id": id, "filename": fname, "path": path_str, "width": w, "height": h }));
        }
    }

    notify_live_bridge_async("catalog_sync", json!({ "catalog_changed": true }));
    Ok(json!({
        "status": "ok",
        "imported_count": imported.len(),
        "photos": imported
    }))
}

fn handle_catalog_manage_collections(args: &Value) -> Result<Value, String> {
    let action = args["action"].as_str().ok_or("Missing action")?;
    let conn = open_catalog_rw_pub()?;
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS collections (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL,
            kind TEXT NOT NULL DEFAULT 'manual',
            query_json TEXT,
            created_at TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS collection_photos (
            collection_id TEXT NOT NULL,
            photo_id TEXT NOT NULL,
            added_at TEXT NOT NULL,
            PRIMARY KEY (collection_id, photo_id)
        );",
    )
    .map_err(|e| e.to_string())?;

    match action {
        "list" => {
            let mut stmt = conn
                .prepare(
                    "SELECT c.id, c.name, c.created_at, COUNT(cp.photo_id)
                     FROM collections c
                     LEFT JOIN collection_photos cp ON cp.collection_id = c.id
                     GROUP BY c.id ORDER BY c.created_at DESC",
                )
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |r| {
                    Ok(json!({
                        "id": r.get::<_, String>(0)?,
                        "name": r.get::<_, String>(1)?,
                        "created_at": r.get::<_, String>(2)?,
                        "photo_count": r.get::<_, i64>(3)?
                    }))
                })
                .map_err(|e| e.to_string())?;
            let list: Vec<Value> = rows.flatten().collect();
            Ok(json!({ "count": list.len(), "collections": list }))
        }
        "create" => {
            let name = args["name"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or("Missing collection name")?;
            let id = format!("coll-{}", uuid::Uuid::new_v4());
            let now = Utc::now().to_rfc3339();
            conn.execute(
                "INSERT INTO collections (id, name, created_at) VALUES (?1, ?2, ?3)",
                params![id, name, now],
            )
            .map_err(|e| e.to_string())?;
            notify_live_bridge_async("catalog_sync", json!({ "collections_changed": true }));
            Ok(json!({ "status": "ok", "id": id, "name": name }))
        }
        "delete" => {
            let cid = args["collection_id"]
                .as_str()
                .ok_or("Missing collection_id")?;
            conn.execute(
                "DELETE FROM collection_photos WHERE collection_id = ?1",
                params![cid],
            )
            .map_err(|e| e.to_string())?;
            conn.execute("DELETE FROM collections WHERE id = ?1", params![cid])
                .map_err(|e| e.to_string())?;
            notify_live_bridge_async("catalog_sync", json!({ "collections_changed": true }));
            Ok(json!({ "status": "ok", "deleted": cid }))
        }
        "add_photos" => {
            let cid = args["collection_id"]
                .as_str()
                .ok_or("Missing collection_id")?;
            let pids = args["photo_ids"]
                .as_array()
                .ok_or("Missing photo_ids array")?;
            let now = Utc::now().to_rfc3339();
            let mut added = 0usize;
            for v in pids {
                if let Some(pid) = v.as_str() {
                    if conn
                        .execute(
                            "INSERT OR IGNORE INTO collection_photos (collection_id, photo_id, added_at) VALUES (?1, ?2, ?3)",
                            params![cid, pid, now],
                        )
                        .is_ok()
                    {
                        added += 1;
                    }
                }
            }
            notify_live_bridge_async("catalog_sync", json!({ "collections_changed": true }));
            Ok(json!({ "status": "ok", "collection_id": cid, "added": added }))
        }
        "remove_photo" => {
            let cid = args["collection_id"]
                .as_str()
                .ok_or("Missing collection_id")?;
            let pid = args["photo_id"].as_str().ok_or("Missing photo_id")?;
            conn.execute(
                "DELETE FROM collection_photos WHERE collection_id = ?1 AND photo_id = ?2",
                params![cid, pid],
            )
            .map_err(|e| e.to_string())?;
            notify_live_bridge_async("catalog_sync", json!({ "collections_changed": true }));
            Ok(json!({ "status": "ok", "collection_id": cid, "removed_photo_id": pid }))
        }
        "list_photos" => {
            let cid = args["collection_id"]
                .as_str()
                .ok_or("Missing collection_id")?;
            let mut stmt = conn
                .prepare("SELECT photo_id FROM collection_photos WHERE collection_id = ?1")
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map(params![cid], |r| r.get::<_, String>(0))
                .map_err(|e| e.to_string())?;
            let ids: Vec<String> = rows.flatten().collect();
            Ok(json!({ "collection_id": cid, "count": ids.len(), "photo_ids": ids }))
        }
        other => Err(format!("Unknown collection action: {other}")),
    }
}

fn handle_list_style_profiles() -> Result<Value, String> {
    let conn = open_catalog_rw_pub()?;
    let mut stmt = conn
        .prepare(
            "SELECT id, name, sample_count, created_at FROM style_profiles ORDER BY created_at DESC",
        )
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "name": r.get::<_, String>(1)?,
                "sample_count": r.get::<_, i64>(2)?,
                "created_at": r.get::<_, String>(3)?
            }))
        })
        .map_err(|e| e.to_string())?;
    let profiles: Vec<Value> = rows.flatten().collect();
    Ok(json!({ "count": profiles.len(), "profiles": profiles }))
}
