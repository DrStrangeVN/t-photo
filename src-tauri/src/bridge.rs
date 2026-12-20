// language: Rust, file: src-tauri/src/bridge.rs, target: macOS aarch64
use crate::batch_pipeline::{
    apply_aspect_crop, execute_folder_batch_pipeline, list_brand_logos_sync, parse_aspect_ratio,
    FolderBatchPipelineRequest,
};
use crate::commands::{
    ai_generate_mask_sync, ai_remove_object_brush_sync, export_single_photo_sync,
    import_photos_sync, load_cached_preview, restore_photo_original_source_sync,
};
use crate::AppState;
use serde_json::{json, Value};
use std::io::Read;
use std::path::Path;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition};
use tiny_http::{Header, Method, Response, Server, StatusCode};
use tphoto_ai::direct_photo_edit;
use tphoto_engine::{
    analyze_image, compute_auto_enhance, detect_horizon_and_smart_crop, AnnotationItem,
    AnnotationKind, BrushStroke, CropTransform, DevelopParams, ExportColorSpace, ExportFormat,
    ExportOptions, LogoOverlayParams,
};
use tphoto_plugins::{apply_any_plugin, list_all_plugins};
use tphoto_presets::{
    builtin_presets, find_builtin_preset, load_lrtemplate_file, load_xmp_file, PhotoPreset,
};

pub const BRIDGE_ADDR: &str = "127.0.0.1:37421";
pub const MAX_BRIDGE_BODY_BYTES: usize = 4 * 1024 * 1024;

pub(crate) use tphoto_mcp::remote_mcp::{
    is_loopback_host, load_bridge_token as load_or_create_bridge_token, unambiguous_headers,
    verify_bearer,
};
fn is_allowed_origin(origin: &str) -> bool {
    let lower = origin.trim().to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "tauri://localhost" | "https://tauri.localhost"
    ) || lower
        .split_once("://")
        .is_some_and(|(scheme, host)| matches!(scheme, "http" | "https") && is_loopback_host(host))
}

/// Enforce DNS-rebinding Host check, cross-site Origin CSRF rejection, and Bearer token authentication.
pub(crate) fn validate_bridge_request(
    headers: &[(String, String)],
    require_auth: bool,
    expected_token: &str,
) -> Result<(), (u16, Value)> {
    if !unambiguous_headers(headers) {
        return Err((
            403,
            json!({"status":"error","message":"Missing or ambiguous security headers"}),
        ));
    }
    let mut auth_header: Option<&str> = None;
    for (k, v) in headers {
        let key = k.to_ascii_lowercase();
        if key == "host" && !is_loopback_host(v) {
            return Err((
                403,
                json!({ "status": "error", "message": "Forbidden Host header (loopback only)" }),
            ));
        }
        if key == "origin" && !is_allowed_origin(v) {
            return Err((
                403,
                json!({ "status": "error", "message": "Forbidden cross-origin request" }),
            ));
        }
        if key == "authorization" {
            auth_header = Some(v.as_str());
        }
    }

    if require_auth {
        match auth_header {
            Some(value) if verify_bearer(expected_token, value) => {}
            _ => {
                return Err((
                    401,
                    json!({ "status": "error", "message": "Unauthorized: missing or invalid Bearer token" }),
                ));
            }
        }
    }
    Ok(())
}

/// Read HTTP request body with a strict upper bound so oversized payloads cannot exhaust RAM.
pub(crate) fn read_bounded_body<R: Read>(
    reader: R,
    max_bytes: usize,
) -> Result<String, (u16, Value)> {
    let mut buf = Vec::new();
    reader
        .take((max_bytes + 1) as u64)
        .read_to_end(&mut buf)
        .map_err(|e| (400, json!({ "status": "error", "message": e.to_string() })))?;
    if buf.len() > max_bytes {
        return Err((
            413,
            json!({ "status": "error", "message": format!("Payload exceeds {max_bytes} byte limit") }),
        ));
    }
    String::from_utf8(buf).map_err(|e| {
        (
            400,
            json!({ "status": "error", "message": format!("Invalid UTF-8: {e}") }),
        )
    })
}

/// Recursive JSON merge so partial nested DevelopParams updates (e.g. `{"effects":{"halation":40}}`)
/// never clobber sibling fields with missing/NaN defaults.
pub(crate) fn deep_merge_json(dst: &mut Value, patch: &Value) {
    match (dst, patch) {
        (Value::Object(dst_map), Value::Object(patch_map)) => {
            for (k, v) in patch_map {
                deep_merge_json(dst_map.entry(k.clone()).or_insert(Value::Null), v);
            }
        }
        (dst_slot, patch_val) => {
            *dst_slot = patch_val.clone();
        }
    }
}

fn resolve_target_photo(
    state: &AppState,
    explicit_photo_id: Option<&str>,
) -> Result<crate::catalog_db::CatalogPhoto, String> {
    let preferred = explicit_photo_id.map(ToString::to_string).or_else(|| {
        state
            .active_photo_id
            .lock()
            .ok()
            .and_then(|guard| guard.clone())
    });

    let db = state.db.lock().map_err(|e| e.to_string())?;
    if let Some(pid) = preferred {
        if let Some(found) = db.get_photo(&pid)? {
            return Ok(found);
        }
    }
    let photos = db.list_photos()?;
    photos
        .into_iter()
        .next()
        .ok_or_else(|| "Catalog is empty; import a photo first".to_string())
}

fn resolve_any_preset(
    state: &AppState,
    preset_ref: &str,
) -> Result<(String, DevelopParams), String> {
    let p = Path::new(preset_ref);
    if p.exists() && p.is_file() {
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

    if let Some(found) = find_builtin_preset(preset_ref) {
        return Ok((found.name, found.params));
    }

    let low = preset_ref.to_ascii_lowercase();
    if let Ok(db) = state.db.lock() {
        if let Ok(user_presets) = db.list_user_presets() {
            if let Some(found) = user_presets.into_iter().find(|pr| {
                pr.id.to_ascii_lowercase() == low || pr.name.to_ascii_lowercase().contains(&low)
            }) {
                return Ok((found.name, found.params));
            }
        }
    }

    Err(format!("Preset not found: {preset_ref}"))
}

fn handle_command(app: &AppHandle, state: &AppState, cmd: &Value) -> (u16, Value) {
    let action = cmd["action"].as_str().unwrap_or("unknown");
    let payload = cmd.get("payload").cloned().unwrap_or_else(|| json!({}));

    if let Ok(db) = state.db.lock() {
        let _ = db.log_mcp(action, &format!("Live MCP command: {action}"));
    }

    if action == "toggle_popover" || action == "show_popover" || action == "hide_popover" {
        let Some(pop) = app.get_webview_window("tray-popover") else {
            return (
                404,
                json!({ "status": "error", "message": "tray-popover window not found" }),
            );
        };
        let is_vis = pop.is_visible().unwrap_or(false);
        let want_show = match action {
            "show_popover" => true,
            "hide_popover" => false,
            _ => !is_vis,
        };
        if want_show {
            let scale = pop.scale_factor().unwrap_or(2.0);
            let pop_w = (356.0 * scale) as i32;
            let (mut x, mut y) = ((1200.0 * scale) as i32, (42.0 * scale) as i32);
            if let Some(tray) = app.tray_by_id("t-photo-tray") {
                if let Ok(Some(rect)) = tray.rect() {
                    let rp = rect.position.to_physical::<i32>(scale);
                    let rs = rect.size.to_physical::<i32>(scale);
                    x = rp.x + rs.width / 2 - pop_w / 2;
                    y = rp.y + rs.height + (6.0 * scale) as i32;
                }
            }
            if let Ok(Some(mon)) = pop.current_monitor() {
                let mp = mon.position();
                let ms = mon.size();
                let max_x = mp.x + ms.width as i32 - pop_w - 8;
                x = x.clamp(mp.x + 8, max_x.max(mp.x + 8));
            }
            let _ = pop.set_position(PhysicalPosition::new(x, y));
            let _ = pop.show();
            let _ = pop.set_focus();
        } else {
            let _ = pop.hide();
        }
        return (
            200,
            json!({ "status": "ok", "action": action, "visible": want_show }),
        );
    }

    if action == "get_state" {
        let active_id = state.active_photo_id.lock().ok().and_then(|g| g.clone());
        let (photos, user_preset_count) = state
            .db
            .lock()
            .ok()
            .map(|db| {
                let ph = db.list_photos().unwrap_or_default();
                let up = db.list_user_presets().map(|v| v.len()).unwrap_or(0);
                (ph, up)
            })
            .unwrap_or_default();

        let active_photo = active_id
            .as_deref()
            .and_then(|id| photos.iter().find(|p| p.id == id))
            .or_else(|| photos.first());

        return (
            200,
            json!({
                "status": "ok",
                "catalog_count": photos.len(),
                "preset_count": builtin_presets().len() + user_preset_count,
                "plugin_count": list_all_plugins().len(),
                "active_photo_id": active_photo.map(|p| p.id.clone()),
                "active_photo": active_photo.map(|p| json!({
                    "id": p.id,
                    "filename": p.filename,
                    "path": p.path,
                    "edited": p.edited,
                    "develop": p.develop,
                })),
                "photos": photos.iter().map(|p| json!({
                    "id": p.id,
                    "filename": p.filename,
                    "path": p.path,
                    "edited": p.edited
                })).collect::<Vec<_>>()
            }),
        );
    }

    if action == "catalog_sync" {
        let _ = app.emit(
            "mcp-studio-ui-action",
            json!({ "action": "catalog_sync", "payload": payload }),
        );
        return (200, json!({ "status": "ok", "action": "catalog_sync" }));
    }

    if action == "set_mode" {
        let mode = payload["mode"].as_str().unwrap_or("develop");
        let _ = app.emit(
            "mcp-studio-ui-action",
            json!({ "action": "set_mode", "mode": mode }),
        );
        return (
            200,
            json!({ "status": "ok", "action": "set_mode", "mode": mode }),
        );
    }

    if action == "undo" || action == "redo" {
        let _ = app.emit("mcp-studio-ui-action", json!({ "action": action }));
        return (200, json!({ "status": "ok", "action": action }));
    }

    if action == "open_photo" {
        let target = {
            let Ok(db) = state.db.lock() else {
                return (
                    500,
                    json!({ "status": "error", "message": "DB lock failed" }),
                );
            };
            if let Some(pid) = payload["photo_id"].as_str() {
                db.get_photo(pid).ok().flatten()
            } else if let Some(fname) = payload["filename"].as_str() {
                let low = fname.to_ascii_lowercase();
                db.list_photos().ok().and_then(|v| {
                    v.into_iter()
                        .find(|p| p.filename.to_ascii_lowercase().contains(&low))
                })
            } else {
                None
            }
        };
        let Some(found) = target else {
            return (
                404,
                json!({ "status": "error", "message": "Photo not found in catalog" }),
            );
        };
        if let Ok(mut active) = state.active_photo_id.lock() {
            *active = Some(found.id.clone());
        }
        let _ = app.emit(
            "mcp-studio-ui-action",
            json!({ "action": "open_photo", "photo_id": found.id }),
        );
        return (
            200,
            json!({
                "status": "ok",
                "action": "open_photo",
                "photo_id": found.id,
                "filename": found.filename
            }),
        );
    }

    if action == "import_photos" {
        let paths: Vec<String> = payload["paths"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(ToString::to_string))
                    .collect()
            })
            .unwrap_or_default();
        if paths.is_empty() {
            return (
                400,
                json!({ "status": "error", "message": "Missing payload.paths array" }),
            );
        }
        match import_photos_sync(state, &paths) {
            Ok(imported) => {
                let first_id = imported.first().map(|p| p.id.clone());
                let _ = app.emit(
                    "mcp-studio-ui-action",
                    json!({
                        "action": "catalog_sync",
                        "payload": { "catalog_changed": true, "open_photo_id": first_id }
                    }),
                );
                return (
                    200,
                    json!({
                        "status": "ok",
                        "action": "import_photos",
                        "imported_count": imported.len(),
                        "photos": imported.iter().map(|p| json!({"id": p.id, "filename": p.filename, "path": p.path})).collect::<Vec<_>>()
                    }),
                );
            }
            Err(e) => return (500, json!({ "status": "error", "message": e })),
        }
    }

    if action == "run_folder_batch" {
        let req: FolderBatchPipelineRequest = match serde_json::from_value(payload.clone()) {
            Ok(r) => r,
            Err(e) => {
                return (
                    400,
                    json!({ "status": "error", "message": format!("Invalid FolderBatchPipelineRequest payload: {e}") }),
                )
            }
        };
        let app_for_emit = app.clone();
        match execute_folder_batch_pipeline(&req, move |done, total, orig_name, final_filename| {
            let _ = app_for_emit.emit(
                "batch-pipeline-progress",
                json!({
                    "done": done,
                    "total": total,
                    "current_file": orig_name,
                    "output_name": final_filename,
                }),
            );
        }) {
            Ok(res) => {
                return (
                    200,
                    json!({ "status": "ok", "action": "run_folder_batch", "result": res }),
                )
            }
            Err(e) => return (500, json!({ "status": "error", "message": e })),
        }
    }

    let photo = match resolve_target_photo(state, payload["photo_id"].as_str()) {
        Ok(p) => p,
        Err(msg) => return (404, json!({ "status": "error", "message": msg })),
    };

    if action == "save_preset" {
        let name = payload["name"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("MCP Preset");
        let category = payload["category"].as_str().unwrap_or("User Presets");
        let description = payload["description"].as_str().unwrap_or("");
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
            params: photo.develop.clone(),
        };
        if let Ok(db) = state.db.lock() {
            if let Err(e) = db.save_user_preset(&preset) {
                return (500, json!({ "status": "error", "message": e }));
            }
        }
        let _ = app.emit(
            "mcp-studio-ui-action",
            json!({ "action": "catalog_sync", "payload": { "presets_changed": true } }),
        );
        return (
            200,
            json!({ "status": "ok", "action": "save_preset", "preset_id": preset.id, "name": preset.name }),
        );
    }

    if action == "export_active" {
        let Some(output_path) = payload["output_path"].as_str() else {
            return (
                400,
                json!({ "status": "error", "message": "Missing payload.output_path" }),
            );
        };
        let format = match payload["format"]
            .as_str()
            .unwrap_or("jpeg")
            .to_ascii_lowercase()
            .as_str()
        {
            "png" => ExportFormat::Png,
            "png16" => ExportFormat::Png16,
            "webp" => ExportFormat::Webp,
            "tiff" | "tif" => ExportFormat::Tiff,
            "tiff16" => ExportFormat::Tiff16,
            "heic" | "heif" => ExportFormat::Heic,
            "avif" => ExportFormat::Avif,
            "hdrjpeg" | "hdr" => ExportFormat::HdrJpeg,
            _ => ExportFormat::Jpeg,
        };
        let color_space = match payload["color_space"]
            .as_str()
            .unwrap_or("srgb")
            .to_ascii_lowercase()
            .as_str()
        {
            "display_p3" | "p3" => ExportColorSpace::DisplayP3,
            "adobe_rgb" => ExportColorSpace::AdobeRgb,
            "pro_photo_rgb" | "prophoto" => ExportColorSpace::ProPhotoRgb,
            _ => ExportColorSpace::Srgb,
        };
        let opts = ExportOptions {
            format,
            quality: payload["quality"].as_u64().unwrap_or(94).clamp(1, 100) as u8,
            max_edge: payload["max_edge"].as_u64().map(|v| v as u32),
            upscale_2x: payload["upscale_2x"].as_bool().unwrap_or(false),
            color_space,
            strip_metadata: payload["strip_metadata"].as_bool().unwrap_or(false),
            watermark_text: payload["watermark_text"].as_str().map(ToString::to_string),
            source_path_for_metadata: None,
        };
        match export_single_photo_sync(state, &photo.id, &photo.develop, output_path, opts) {
            Ok(out) => {
                return (
                    200,
                    json!({ "status": "ok", "action": "export_active", "photo_id": photo.id, "output_path": out }),
                )
            }
            Err(e) => return (500, json!({ "status": "error", "message": e })),
        }
    }

    if action == "ai_remove_object_in_place" {
        let mut strokes: Vec<BrushStroke> = payload
            .get("strokes")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();
        if strokes.is_empty() {
            if let Some(boxes) = payload["boxes"].as_array() {
                for b in boxes {
                    if let Some(arr) = b.as_array() {
                        if arr.len() >= 4 {
                            let x = arr[0].as_f64().unwrap_or(0.5) as f32;
                            let y = arr[1].as_f64().unwrap_or(0.5) as f32;
                            let bw = arr[2].as_f64().unwrap_or(0.08) as f32;
                            let bh = arr[3].as_f64().unwrap_or(0.08) as f32;
                            let rad = (bw.min(bh) * 0.5).clamp(0.01, 0.2);
                            strokes.push(BrushStroke {
                                points: vec![
                                    [x + bw * 0.25, y + bh * 0.5],
                                    [x + bw * 0.75, y + bh * 0.5],
                                ],
                                radius: rad,
                                feather: 0.25,
                                flow: 1.0,
                                erase: false,
                                auto_mask: false,
                            });
                        }
                    }
                }
            }
        }
        let in_place = payload["in_place"].as_bool().unwrap_or(true);
        match ai_remove_object_brush_sync(state, &photo.id, &strokes, in_place) {
            Ok(updated) => {
                let _ = app.emit(
                    "mcp-studio-ui-action",
                    json!({ "action": "photo_reloaded", "photo": updated }),
                );
                return (
                    200,
                    json!({ "status": "ok", "action": "ai_remove_object_in_place", "photo_id": updated.id, "path": updated.path }),
                );
            }
            Err(e) => return (400, json!({ "status": "error", "message": e })),
        }
    }

    if action == "restore_original" {
        match restore_photo_original_source_sync(state, &photo.id) {
            Ok(restored) => {
                let _ = app.emit(
                    "mcp-studio-ui-action",
                    json!({ "action": "photo_reloaded", "photo": restored }),
                );
                return (
                    200,
                    json!({ "status": "ok", "action": "restore_original", "photo_id": restored.id, "path": restored.path }),
                );
            }
            Err(e) => return (400, json!({ "status": "error", "message": e })),
        }
    }

    let (next_params, label, summary, upscale_2x): (DevelopParams, String, String, bool) =
        match action {
            "apply_preset" => {
                let Some(preset_ref) = payload["preset"].as_str() else {
                    return (
                        400,
                        json!({ "status": "error", "message": "Missing payload.preset" }),
                    );
                };
                let amount = payload["amount"].as_f64().unwrap_or(100.0) as f32;
                let (name, raw) = match resolve_any_preset(state, preset_ref) {
                    Ok(v) => v,
                    Err(e) => return (404, json!({ "status": "error", "message": e })),
                };
                let next = photo.develop.apply_look_preserving_crop(&raw, amount);
                (
                    next,
                    format!("MCP Preset: {name}"),
                    format!(
                        "Applied preset '{name}' ({amount:.0}%) to {}",
                        photo.filename
                    ),
                    false,
                )
            }
            "apply_plugin" => {
                let Some(plugin_id) = payload["plugin_id"].as_str() else {
                    return (
                        400,
                        json!({ "status": "error", "message": "Missing payload.plugin_id" }),
                    );
                };
                let intensity = payload["intensity"].as_f64().unwrap_or(100.0) as f32;
                let sample = load_cached_preview(state, &photo.id, &photo.path, 720).ok();
                let res =
                    match apply_any_plugin(plugin_id, &photo.develop, sample.as_deref(), intensity)
                    {
                        Ok(r) => r,
                        Err(e) => {
                            return (404, json!({ "status": "error", "message": e.to_string() }))
                        }
                    };
                (
                    res.params,
                    format!("MCP Plugin: {}", res.plugin_name),
                    res.summary,
                    res.upscale_2x_requested,
                )
            }
            "set_params" => {
                let Some(patch) = payload.get("params").filter(|v| v.is_object()) else {
                    return (
                        400,
                        json!({ "status": "error", "message": "Missing object payload.params" }),
                    );
                };
                let mut merged_val =
                    serde_json::to_value(&photo.develop).unwrap_or_else(|_| json!({}));
                deep_merge_json(&mut merged_val, patch);
                let parsed: DevelopParams = match serde_json::from_value(merged_val) {
                    Ok(p) => p,
                    Err(e) => {
                        return (
                            400,
                            json!({ "status": "error", "message": format!("Invalid DevelopParams patch: {e}") }),
                        )
                    }
                };
                (
                    parsed,
                    "MCP Live Develop".to_string(),
                    format!("Updated develop parameters on {}", photo.filename),
                    false,
                )
            }
            "ai_prompt" => {
                let Some(prompt) = payload["prompt"].as_str() else {
                    return (
                        400,
                        json!({ "status": "error", "message": "Missing payload.prompt" }),
                    );
                };
                let analysis = load_cached_preview(state, &photo.id, &photo.path, 640)
                    .ok()
                    .map(|img| analyze_image(&img));
                let persisted_llm: Option<tphoto_ai::LlmConfig> = state
                    .db
                    .lock()
                    .ok()
                    .and_then(|db| db.get_meta("llm_config").ok().flatten())
                    .and_then(|raw| serde_json::from_str(&raw).ok());
                let llm_cfg: Option<tphoto_ai::LlmConfig> = payload
                    .get("llm_config")
                    .and_then(|v| serde_json::from_value(v.clone()).ok())
                    .or_else(|| {
                        if let Some(use_llm) = payload["use_llm"].as_bool() {
                            if use_llm {
                                Some(persisted_llm.clone().map_or_else(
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
                            persisted_llm.filter(|c| c.enabled)
                        }
                    });
                let suggestion =
                    direct_photo_edit(prompt, &photo.develop, analysis.as_ref(), llm_cfg.as_ref());
                (
                    suggestion.params,
                    format!("MCP AI: {}", prompt.chars().take(28).collect::<String>()),
                    suggestion.explanation,
                    false,
                )
            }
            "auto_enhance" => {
                let sample = match load_cached_preview(state, &photo.id, &photo.path, 720) {
                    Ok(im) => im,
                    Err(e) => return (500, json!({ "status": "error", "message": e })),
                };
                let analysis = analyze_image(&sample);
                let auto = compute_auto_enhance(&analysis);
                let next = photo.develop.apply_look_preserving_crop(&auto, 100.0);
                (
                    next,
                    "MCP AI Auto Enhance".to_string(),
                    format!("AI Auto Enhanced {}", photo.filename),
                    false,
                )
            }
            "auto_straighten_crop" => {
                let sample = match load_cached_preview(state, &photo.id, &photo.path, 640) {
                    Ok(im) => im,
                    Err(e) => return (500, json!({ "status": "error", "message": e })),
                };
                let s = detect_horizon_and_smart_crop(&sample);
                let mut crop = CropTransform {
                    left: s.crop_left,
                    top: s.crop_top,
                    right: s.crop_right,
                    bottom: s.crop_bottom,
                    straighten: s.straighten_deg,
                    ..photo.develop.crop
                };
                if let Some(aspect) = parse_aspect_ratio(payload["aspect_ratio"].as_str()) {
                    let [sx, sy, sw, sh] = s.saliency_rect;
                    let focal = if sw > 0.02 && sh > 0.02 {
                        Some((sx + sw * 0.5, sy + sh * 0.5))
                    } else {
                        None
                    };
                    crop = apply_aspect_crop(photo.width, photo.height, crop, aspect, focal);
                }
                let mut next = photo.develop.clone();
                next.crop = crop;
                (
                    next,
                    "MCP AI Auto Straighten & Crop".to_string(),
                    format!(
                        "Straightened ({:.1}°) & auto-cropped {}",
                        s.straighten_deg, photo.filename
                    ),
                    false,
                )
            }
            "ai_generate_mask" => {
                let kind = payload["kind"].as_str().unwrap_or("subject");
                let res = match ai_generate_mask_sync(state, &photo.id, kind) {
                    Ok(r) => r,
                    Err(e) => return (500, json!({ "status": "error", "message": e })),
                };
                let mut mask = res.mask;
                if let Some(v) = payload["exposure"].as_f64() {
                    mask.exposure = v as f32;
                }
                if let Some(v) = payload["contrast"].as_f64() {
                    mask.contrast = v as f32;
                }
                if let Some(v) = payload["clarity"].as_f64() {
                    mask.clarity = v as f32;
                }
                if let Some(v) = payload["saturation"].as_f64() {
                    mask.saturation = v as f32;
                }
                if let Some(v) = payload["temp"]
                    .as_f64()
                    .or_else(|| payload["temperature"].as_f64())
                {
                    mask.temp = v as f32;
                }
                if let Some(v) = payload["sharpness"].as_f64() {
                    mask.sharpness = v as f32;
                }
                let mask_name = mask.name.clone();
                let mut next = photo.develop.clone();
                next.masks.push(mask);
                (
                    next,
                    format!("MCP Mask: {mask_name}"),
                    format!("Generated {mask_name} on {}", photo.filename),
                    false,
                )
            }
            "add_markup" => {
                let Some(arr) = payload["annotations"].as_array() else {
                    return (
                        400,
                        json!({ "status": "error", "message": "Missing payload.annotations array" }),
                    );
                };
                let mut next = photo.develop.clone();
                if payload["replace_existing"].as_bool().unwrap_or(false) {
                    next.annotations.clear();
                }
                let mut next_badge = next
                    .annotations
                    .iter()
                    .filter(|a| a.kind == AnnotationKind::StepBadge)
                    .map(|a| a.number)
                    .max()
                    .unwrap_or(0)
                    + 1;
                let mut added = 0usize;
                for (idx, item) in arr.iter().enumerate() {
                    let kind = match item["kind"]
                        .as_str()
                        .unwrap_or("arrow")
                        .to_ascii_lowercase()
                        .as_str()
                    {
                        "arrow" => AnnotationKind::Arrow,
                        "step_badge" | "badge" | "number" => AnnotationKind::StepBadge,
                        "blur_box" | "blur" => AnnotationKind::BlurBox,
                        "mosaic_box" | "mosaic" => AnnotationKind::MosaicBox,
                        "rect" | "rectangle" | "box" => AnnotationKind::Rect,
                        "ellipse" | "circle" => AnnotationKind::Ellipse,
                        "line" => AnnotationKind::Line,
                        "text" | "label" => AnnotationKind::Text,
                        _ => continue,
                    };
                    let x1 = (item["x1"].as_f64().unwrap_or(0.2) as f32).clamp(0.0, 1.0);
                    let y1 = (item["y1"].as_f64().unwrap_or(0.2) as f32).clamp(0.0, 1.0);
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
                        1
                    };
                    next.annotations.push(AnnotationItem {
                        id: format!("ann-live-{}-{idx}", chrono::Utc::now().timestamp_millis()),
                        kind,
                        x1,
                        y1,
                        x2,
                        y2,
                        color: item["color"].as_str().unwrap_or("#F43F5E").to_string(),
                        bg_color: item["bg_color"].as_str().unwrap_or("#0F1116").to_string(),
                        stroke_width: (item["stroke_width"].as_f64().unwrap_or(4.5) as f32)
                            .clamp(1.0, 30.0),
                        opacity: (item["opacity"].as_f64().unwrap_or(100.0) as f32)
                            .clamp(0.0, 100.0),
                        strength: (item["strength"].as_f64().unwrap_or(55.0) as f32)
                            .clamp(5.0, 100.0),
                        number: num,
                        text: item["text"].as_str().unwrap_or("").to_string(),
                        font_size: (item["font_size"].as_f64().unwrap_or(32.0) as f32)
                            .clamp(8.0, 120.0),
                        fill_opacity: (item["fill_opacity"].as_f64().unwrap_or(0.0) as f32)
                            .clamp(0.0, 100.0),
                        corner_radius: (item["corner_radius"].as_f64().unwrap_or(8.0) as f32)
                            .clamp(0.0, 50.0),
                        double_arrow: item["double_arrow"].as_bool().unwrap_or(false),
                        visible: true,
                    });
                    added += 1;
                }
                (
                    next,
                    format!("MCP Markup (+{added})"),
                    format!("Added {added} markup annotation(s) on {}", photo.filename),
                    false,
                )
            }
            "clear_markup" => {
                let mut next = photo.develop.clone();
                next.annotations.clear();
                (
                    next,
                    "MCP Clear Markup".to_string(),
                    format!("Cleared markup annotations on {}", photo.filename),
                    false,
                )
            }
            "set_logo" => {
                let mut next = photo.develop.clone();
                if payload["enabled"].as_bool() == Some(false) {
                    next.logo_overlay.enabled = false;
                } else {
                    let mut logo: LogoOverlayParams = serde_json::from_value(payload.clone())
                        .unwrap_or_else(|_| next.logo_overlay.clone());
                    if !logo.logo_path.is_empty() && !Path::new(&logo.logo_path).exists() {
                        let low = logo.logo_path.to_ascii_lowercase();
                        if let Some(found) = list_brand_logos_sync(&state.data_dir)
                            .into_iter()
                            .find(|l| {
                                l.id.to_ascii_lowercase() == low
                                    || l.name.to_ascii_lowercase().contains(&low)
                            })
                        {
                            logo.logo_path = found.path;
                        }
                    }
                    logo.enabled = !logo.logo_path.is_empty();
                    next.logo_overlay = logo;
                }
                (
                    next,
                    "MCP Brand Logo".to_string(),
                    format!("Updated Brand Logo overlay on {}", photo.filename),
                    false,
                )
            }
            "reset" => {
                let reset = DevelopParams {
                    crop: photo.develop.crop,
                    ..DevelopParams::default()
                };
                (
                    reset,
                    "MCP Reset Develop".to_string(),
                    format!("Reset develop adjustments on {}", photo.filename),
                    false,
                )
            }
            other => {
                return (
                    400,
                    json!({ "status": "error", "message": format!("Unknown action: {other}") }),
                )
            }
        };

    // Persist directly to SQLite so live state is authoritative even before UI debounce or window focus
    if let Ok(db) = state.db.lock() {
        if let Err(e) = db.update_develop(&photo.id, &next_params) {
            return (500, json!({ "status": "error", "message": e }));
        }
    }
    if let Ok(mut active) = state.active_photo_id.lock() {
        *active = Some(photo.id.clone());
    }

    let _ = app.emit(
        "mcp-studio-state-updated",
        json!({
            "photo_id": photo.id,
            "params": next_params,
            "label": label,
            "summary": summary,
            "upscale_2x_requested": upscale_2x,
        }),
    );

    (
        200,
        json!({
            "status": "ok",
            "action": action,
            "photo_id": photo.id,
            "filename": photo.filename,
            "applied": true,
            "delivered_to_studio": true,
            "upscale_2x_requested": upscale_2x,
            "summary": summary,
            "params": next_params
        }),
    )
}

/// Spawn the local loopback MCP HTTP bridge so `t-photo-mcp` / Claude / Cursor / Antigravity
/// can live-control the open T-Photo Studio window in real time with zero startup race conditions.
pub fn spawn_mcp_bridge(app: AppHandle, state: Arc<AppState>) {
    std::thread::spawn(move || {
        let Ok(server) = Server::http(BRIDGE_ADDR) else {
            return;
        };

        // Fixed workers bound the number of concurrent decodes and body buffers.
        let server = Arc::new(server);
        for _ in 0..4 {
            let server = Arc::clone(&server);
            let app_clone = app.clone();
            let state_clone = state.clone();
            std::thread::spawn(move || {
                for mut request in server.incoming_requests() {
                    let url = request.url().to_string();
                    let method = request.method().clone();
                    let headers: Vec<(String, String)> = request
                        .headers()
                        .iter()
                        .map(|h| (h.field.as_str().to_string(), h.value.as_str().to_string()))
                        .collect();

                    let (status_code, reply) = if method == Method::Get
                        && (url == "/health" || url == "/api/mcp/health")
                    {
                        if let Err(err_resp) =
                            validate_bridge_request(&headers, false, &state_clone.bridge_token)
                        {
                            err_resp
                        } else {
                            let photo_count = state_clone
                                .db
                                .lock()
                                .ok()
                                .and_then(|db| db.count_photos().ok())
                                .unwrap_or(0);
                            let active_id = state_clone
                                .active_photo_id
                                .lock()
                                .ok()
                                .and_then(|g| g.clone());
                            let tray_status = state_clone
                                .tray_status
                                .lock()
                                .ok()
                                .map(|g| g.clone())
                                .unwrap_or_default();
                            let tray_live_rect = app_clone
                                .tray_by_id("t-photo-tray")
                                .map(|t| format!("{:?}", t.rect()));
                            (
                                200u16,
                                json!({
                                    "status": "online",
                                    "app": "T-Photo",
                                    "version": env!("CARGO_PKG_VERSION"),
                                    "bridge": BRIDGE_ADDR,
                                    "auth_required": true,
                                    "catalog_photos": photo_count,
                                    "active_photo_id": active_id,
                                    "tray_status": tray_status,
                                    "tray_live_rect": tray_live_rect
                                }),
                            )
                        }
                    } else if method == Method::Post && url == "/api/mcp/command" {
                        match validate_bridge_request(&headers, true, &state_clone.bridge_token) {
                            Err(err_resp) => err_resp,
                            Ok(()) => {
                                match read_bounded_body(request.as_reader(), MAX_BRIDGE_BODY_BYTES)
                                {
                                    Err(err_resp) => err_resp,
                                    Ok(body) => match serde_json::from_str::<Value>(&body) {
                                        Ok(cmd) => handle_command(&app_clone, &state_clone, &cmd),
                                        Err(e) => (
                                            400,
                                            json!({ "status": "error", "message": e.to_string() }),
                                        ),
                                    },
                                }
                            }
                        }
                    } else {
                        (404, json!({ "status": "not_found", "path": url }))
                    };

                    let json_str = reply.to_string();
                    let mut resp =
                        Response::from_string(json_str).with_status_code(StatusCode(status_code));
                    if let Ok(h) = Header::from_bytes("Content-Type", "application/json") {
                        resp = resp.with_header(h);
                    }
                    let _ = request.respond(resp);
                }
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{deep_merge_json, read_bounded_body, validate_bridge_request};
    use serde_json::json;
    use std::io::Cursor;
    use tphoto_engine::DevelopParams;

    #[test]
    fn deep_merge_preserves_nested_sibling_fields() {
        let mut base = serde_json::to_value(DevelopParams::default()).expect("serialize base");
        let patch = json!({
            "exposure": 0.65,
            "effects": { "halation": 48.0 },
            "detail": { "sharpen_amount": 72.0 }
        });
        deep_merge_json(&mut base, &patch);
        let merged: DevelopParams = serde_json::from_value(base).expect("deserialize merged");
        assert!((merged.exposure - 0.65).abs() < 1e-4);
        assert!((merged.effects.halation - 48.0).abs() < 1e-4);
        assert!((merged.effects.vignette_midpoint - 50.0).abs() < 1e-4);
        assert!((merged.effects.grain_size - 25.0).abs() < 1e-4);
        assert!((merged.detail.sharpen_amount - 72.0).abs() < 1e-4);
        assert!((merged.detail.sharpen_radius - 1.0).abs() < 1e-4);
    }

    #[test]
    fn bridge_rejects_missing_or_duplicate_headers_and_prefix_matches() {
        let host = ("Host".into(), "[::1]:37421".into());
        assert!(validate_bridge_request(&[], false, "").is_err());
        assert!(validate_bridge_request(std::slice::from_ref(&host), false, "").is_ok());
        assert!(validate_bridge_request(&[host.clone(), host.clone()], false, "").is_err());
        for origin in [
            "http://localhost.example",
            "https://127.0.0.10",
            "http://localhost:abc",
            "https://host.ts.net",
        ] {
            assert!(validate_bridge_request(
                &[host.clone(), ("Origin".into(), origin.into())],
                false,
                ""
            )
            .is_err());
        }
    }
    #[test]
    fn bridge_security_enforces_bearer_origin_host_and_body_cap() {
        let tok = "abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789";

        // Missing Bearer -> 401
        let err = validate_bridge_request(&[("Host".into(), "127.0.0.1:37421".into())], true, tok)
            .expect_err("missing token");
        assert_eq!(err.0, 401);

        // Wrong Bearer -> 401
        let err = validate_bridge_request(
            &[
                ("Host".into(), "127.0.0.1:37421".into()),
                ("Authorization".into(), "Bearer wrong".into()),
            ],
            true,
            tok,
        )
        .expect_err("wrong token");
        assert_eq!(err.0, 401);

        // Cross-site Origin -> 403
        let err = validate_bridge_request(
            &[
                ("Host".into(), "127.0.0.1:37421".into()),
                ("Origin".into(), "https://evil.example".into()),
                ("Authorization".into(), format!("Bearer {tok}")),
            ],
            true,
            tok,
        )
        .expect_err("cross origin");
        assert_eq!(err.0, 403);

        // DNS-rebinding Host -> 403
        let err = validate_bridge_request(
            &[
                ("Host".into(), "rebind.evil.com:37421".into()),
                ("Authorization".into(), format!("Bearer {tok}")),
            ],
            true,
            tok,
        )
        .expect_err("bad host");
        assert_eq!(err.0, 403);

        // Valid loopback + Bearer -> Ok
        assert!(validate_bridge_request(
            &[
                ("Host".into(), "127.0.0.1:37421".into()),
                ("Authorization".into(), format!("Bearer {tok}")),
            ],
            true,
            tok,
        )
        .is_ok());

        // Body cap -> 413
        let big = vec![b'a'; 128];
        let err = read_bounded_body(Cursor::new(big), 64).expect_err("oversized body");
        assert_eq!(err.0, 413);
        let ok = read_bounded_body(Cursor::new(b"{\"ok\":true}"), 64).expect("bounded ok");
        assert_eq!(ok, "{\"ok\":true}");
    }
}
