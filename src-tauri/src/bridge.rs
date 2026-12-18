// language: Rust, file: src-tauri/src/bridge.rs, target: macOS aarch64
use crate::AppState;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition};
use tiny_http::{Header, Method, Response, Server, StatusCode};
use tphoto_ai::direct_photo_edit;
use tphoto_engine::{analyze_image, load_image, resize_fit, DevelopParams};
use tphoto_plugins::{apply_any_plugin, list_all_plugins};
use tphoto_presets::{builtin_presets, find_builtin_preset, load_lrtemplate_file, load_xmp_file};

pub const BRIDGE_ADDR: &str = "127.0.0.1:37421";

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

    let photo = match resolve_target_photo(state, payload["photo_id"].as_str()) {
        Ok(p) => p,
        Err(msg) => return (404, json!({ "status": "error", "message": msg })),
    };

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
                let sample = load_image(Path::new(&photo.path))
                    .ok()
                    .map(|img| resize_fit(&img, 720));
                let res =
                    match apply_any_plugin(plugin_id, &photo.develop, sample.as_ref(), intensity) {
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
                let analysis = load_image(Path::new(&photo.path))
                    .ok()
                    .map(|img| analyze_image(&resize_fit(&img, 640)));
                let llm_cfg: Option<tphoto_ai::LlmConfig> = payload
                    .get("llm_config")
                    .and_then(|v| serde_json::from_value(v.clone()).ok())
                    .or_else(|| {
                        if payload["use_llm"].as_bool().unwrap_or(false) {
                            Some(tphoto_ai::LlmConfig {
                                enabled: true,
                                ..tphoto_ai::LlmConfig::default()
                            })
                        } else {
                            None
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

        for mut request in server.incoming_requests() {
            let app_clone = app.clone();
            let state_clone = state.clone();
            std::thread::spawn(move || {
                let url = request.url().to_string();
                let method = request.method().clone();

                let (status_code, reply) =
                    if method == Method::Get && (url == "/health" || url == "/api/mcp/health") {
                        let photo_count = state_clone
                            .db
                            .lock()
                            .ok()
                            .and_then(|db| db.list_photos().ok())
                            .map(|v| v.len())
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
                                "catalog_photos": photo_count,
                                "active_photo_id": active_id,
                                "tray_status": tray_status,
                                "tray_live_rect": tray_live_rect
                            }),
                        )
                    } else if method == Method::Post && url == "/api/mcp/command" {
                        let mut body = String::new();
                        let _ = request.as_reader().read_to_string(&mut body);
                        match serde_json::from_str::<Value>(&body) {
                            Ok(cmd) => handle_command(&app_clone, &state_clone, &cmd),
                            Err(e) => (400, json!({ "status": "error", "message": e.to_string() })),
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
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::deep_merge_json;
    use serde_json::json;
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
}
