// language: Rust, file: crates/tphoto-mcp/src/lib.rs, target: macOS aarch64
#![cfg_attr(test, allow(clippy::expect_used, clippy::unwrap_used))]

pub mod remote_mcp;
pub mod tools;
pub mod tools_v2;
pub mod tools_v3;

#[cfg(test)]
mod tests;

use serde_json::{json, Value};

/// Handle a single MCP JSON-RPC 2.0 request and return an optional JSON-RPC response.
/// Notifications (without `id`) return `None`.
pub fn handle_mcp_request(req: &Value) -> Option<Value> {
    handle_mcp_request_with_permission(req, None).map(|(_, body)| body)
}

/// Handle a single MCP JSON-RPC 2.0 request with optional remote permission tier gating.
/// Returns `None` for notifications (HTTP 202), or `Some((http_status, json_rpc_body))`.
pub fn handle_mcp_request_with_permission(
    req: &Value,
    remote_perm: Option<remote_mcp::RemoteMcpPermission>,
) -> Option<(u16, Value)> {
    let id = req.get("id").cloned();
    let method = req["method"].as_str().unwrap_or("");

    // Notifications without id (or notifications/*) receive no JSON-RPC reply
    if id.is_none() || method.starts_with("notifications/") {
        return None;
    }

    let req_id = id.unwrap_or(Value::Null);

    let (status, response) = match method {
        "initialize" => (
            200,
            json!({
                "jsonrpc": "2.0",
                "id": req_id,
                "result": {
                    "protocolVersion": "2025-03-26",
                    "capabilities": {
                        "tools": { "listChanged": false },
                        "resources": { "subscribe": false, "listChanged": false }
                    },
                    "serverInfo": {
                        "name": "t-photo-mcp",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                }
            }),
        ),
        "ping" => (200, json!({ "jsonrpc": "2.0", "id": req_id, "result": {} })),
        "tools/list" => {
            let mut defs = tools::tool_definitions();
            if let Some(perm) = remote_perm {
                if let Some(arr) = defs.as_array_mut() {
                    arr.retain(|t| {
                        t.get("name")
                            .and_then(Value::as_str)
                            .is_some_and(|n| remote_mcp::is_tool_allowed_for_remote(n, perm))
                    });
                }
            }
            (
                200,
                json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "result": {
                        "tools": defs
                    }
                }),
            )
        }
        "resources/list" => (
            200,
            json!({
                "jsonrpc": "2.0",
                "id": req_id,
                "result": {
                    "resources": [
                        {
                            "uri": "tphoto://presets/catalog",
                            "name": "T-Photo 152+ Built-in, User & Adobe Presets Catalog",
                            "mimeType": "application/json"
                        },
                        {
                            "uri": "tphoto://plugins/catalog",
                            "name": "T-Photo 24 One-Click Pro Plugins Catalog",
                            "mimeType": "application/json"
                        },
                        {
                            "uri": "tphoto://logos/catalog",
                            "name": "T-Photo Brand PNG Logo Library",
                            "mimeType": "application/json"
                        },
                        {
                            "uri": "tphoto://studio/state",
                            "name": "T-Photo Live Studio & Catalog Summary",
                            "mimeType": "application/json"
                        }
                    ]
                }
            }),
        ),
        "resources/read" => {
            let uri = req["params"]["uri"].as_str().unwrap_or("");
            let content = match uri {
                "tphoto://presets/catalog" => {
                    let mut all = tphoto_presets::builtin_presets();
                    all.extend(tools::load_sqlite_user_presets());
                    serde_json::to_string_pretty(&all).unwrap_or_else(|_| "[]".to_string())
                }
                "tphoto://plugins/catalog" => {
                    serde_json::to_string_pretty(&tphoto_plugins::list_all_plugins())
                        .unwrap_or_else(|_| "[]".to_string())
                }
                "tphoto://logos/catalog" => {
                    serde_json::to_string_pretty(&tools_v3::list_saved_logos_json())
                        .unwrap_or_else(|_| "[]".to_string())
                }
                "tphoto://studio/state" => {
                    let val =
                        tools::call_tool("studio_live_command", &json!({ "action": "get_state" }))
                            .or_else(|_| tools::call_tool("catalog_query", &json!({ "limit": 50 })))
                            .unwrap_or_else(|e| json!({ "status": "offline", "error": e }));
                    serde_json::to_string_pretty(&val).unwrap_or_else(|_| "{}".to_string())
                }
                _ => {
                    return Some((
                        200,
                        json!({
                            "jsonrpc": "2.0",
                            "id": req_id,
                            "error": { "code": -32602, "message": format!("Unknown resource URI: {uri}") }
                        }),
                    ));
                }
            };
            (
                200,
                json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "result": {
                        "contents": [{ "uri": uri, "mimeType": "application/json", "text": content }]
                    }
                }),
            )
        }
        "tools/call" => {
            let tool_name = req["params"]["name"].as_str().unwrap_or("");
            if let Some(perm) = remote_perm {
                if !remote_mcp::is_tool_allowed_for_remote(tool_name, perm) {
                    return Some((
                        403,
                        json!({
                            "jsonrpc": "2.0",
                            "id": req_id,
                            "error": {
                                "code": -32003,
                                "message": format!(
                                    "Tool '{tool_name}' is not allowed under Muse Remote MCP permission tier '{}'",
                                    perm.as_str()
                                )
                            }
                        }),
                    ));
                }
            }
            let args = req["params"]
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let body = match tools::call_tool(tool_name, &args) {
                Ok(mut val) => {
                    let mut content = Vec::new();
                    if let Some(obj) = val.as_object_mut() {
                        if let Some(img_b64) = obj
                            .remove("_mcp_image_base64")
                            .and_then(|v| v.as_str().map(ToString::to_string))
                        {
                            let mime = obj
                                .remove("_mcp_image_mime")
                                .and_then(|v| v.as_str().map(ToString::to_string))
                                .unwrap_or_else(|| "image/jpeg".to_string());
                            content.push(json!({
                                "type": "image",
                                "data": img_b64,
                                "mimeType": mime
                            }));
                        }
                    }
                    let pretty =
                        serde_json::to_string_pretty(&val).unwrap_or_else(|_| val.to_string());
                    content.push(json!({ "type": "text", "text": pretty }));
                    json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "result": {
                            "content": content,
                            "isError": false
                        }
                    })
                }
                Err(msg) => json!({
                    "jsonrpc": "2.0",
                    "id": req_id,
                    "result": {
                        "content": [{ "type": "text", "text": msg }],
                        "isError": true
                    }
                }),
            };
            (200, body)
        }
        _ => (
            200,
            json!({
                "jsonrpc": "2.0",
                "id": req_id,
                "error": {
                    "code": -32601,
                    "message": format!("Method not found: {method}")
                }
            }),
        ),
    };

    Some((status, response))
}
