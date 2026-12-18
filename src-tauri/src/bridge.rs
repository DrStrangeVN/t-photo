// language: Rust, file: src-tauri/src/bridge.rs, target: macOS aarch64
use crate::AppState;
use serde_json::{json, Value};
use std::sync::Arc;
use tauri::{AppHandle, Emitter};
use tiny_http::{Header, Method, Response, Server};

pub const BRIDGE_ADDR: &str = "127.0.0.1:37421";

/// Spawn the local loopback MCP HTTP bridge so `t-photo-mcp` / Claude / Cursor / Antigravity
/// can live-control the open T-Photo Studio window in real time!
pub fn spawn_mcp_bridge(app: AppHandle, state: Arc<AppState>) {
    std::thread::spawn(move || {
        let Ok(server) = Server::http(BRIDGE_ADDR) else {
            return;
        };

        for mut request in server.incoming_requests() {
            let url = request.url().to_string();
            let method = request.method().clone();

            let reply = if method == Method::Get && url == "/health" {
                let photo_count = state
                    .db
                    .lock()
                    .ok()
                    .and_then(|db| db.list_photos().ok())
                    .map(|v| v.len())
                    .unwrap_or(0);
                json!({
                    "status": "online",
                    "app": "T-Photo",
                    "version": env!("CARGO_PKG_VERSION"),
                    "bridge": BRIDGE_ADDR,
                    "catalog_photos": photo_count
                })
            } else if method == Method::Post && url == "/api/mcp/command" {
                let mut body = String::new();
                let _ = request.as_reader().read_to_string(&mut body);
                match serde_json::from_str::<Value>(&body) {
                    Ok(cmd) => {
                        let action = cmd["action"].as_str().unwrap_or("unknown").to_string();
                        let summary = format!("Live MCP command: {action}");
                        if let Ok(db) = state.db.lock() {
                            let _ = db.log_mcp(&action, &summary);
                        }
                        if action == "get_state" {
                            let photos = state
                                .db
                                .lock()
                                .ok()
                                .and_then(|db| db.list_photos().ok())
                                .unwrap_or_default();
                            json!({
                                "status": "ok",
                                "catalog_count": photos.len(),
                                "photos": photos.iter().map(|p| json!({
                                    "id": p.id, "filename": p.filename, "path": p.path, "edited": p.edited
                                })).collect::<Vec<_>>()
                            })
                        } else {
                            let _ = app.emit("mcp-studio-command", cmd.clone());
                            json!({
                                "status": "dispatched",
                                "action": action,
                                "delivered_to_studio": true
                            })
                        }
                    }
                    Err(e) => json!({ "status": "error", "message": e.to_string() }),
                }
            } else {
                json!({ "status": "not_found", "path": url })
            };

            let json_str = reply.to_string();
            let mut resp = Response::from_string(json_str);
            if let Ok(h) = Header::from_bytes("Content-Type", "application/json") {
                resp = resp.with_header(h);
            }
            let _ = request.respond(resp);
        }
    });
}
