// language: Rust, file: crates/tphoto-mcp/src/lib.rs, target: macOS aarch64
#![cfg_attr(test, allow(clippy::expect_used, clippy::unwrap_used))]

pub mod tools;

#[cfg(test)]
mod tests;

use serde_json::{json, Value};

/// Handle a single MCP JSON-RPC 2.0 request and return an optional JSON-RPC response.
/// Notifications (without `id`) return `None`.
pub fn handle_mcp_request(req: &Value) -> Option<Value> {
    let id = req.get("id").cloned();
    let method = req["method"].as_str().unwrap_or("");

    // Notifications without id receive no reply per JSON-RPC 2.0
    if id.is_none() && method.starts_with("notifications/") {
        return None;
    }

    let req_id = id.unwrap_or(Value::Null);

    let response = match method {
        "initialize" => json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": {
                "protocolVersion": "2024-11-05",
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
        "ping" => json!({ "jsonrpc": "2.0", "id": req_id, "result": {} }),
        "tools/list" => json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": {
                "tools": tools::tool_definitions()
            }
        }),
        "resources/list" => json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "result": {
                "resources": [
                    {
                        "uri": "tphoto://presets/catalog",
                        "name": "T-Photo 96 Pro Presets Catalog",
                        "mimeType": "application/json"
                    },
                    {
                        "uri": "tphoto://plugins/catalog",
                        "name": "T-Photo 18 One-Click Plugins Catalog",
                        "mimeType": "application/json"
                    }
                ]
            }
        }),
        "resources/read" => {
            let uri = req["params"]["uri"].as_str().unwrap_or("");
            let content = match uri {
                "tphoto://presets/catalog" => {
                    serde_json::to_string_pretty(&tphoto_presets::builtin_presets())
                        .unwrap_or_else(|_| "[]".to_string())
                }
                "tphoto://plugins/catalog" => {
                    serde_json::to_string_pretty(&tphoto_plugins::list_all_plugins())
                        .unwrap_or_else(|_| "[]".to_string())
                }
                _ => {
                    return Some(json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "error": { "code": -32602, "message": format!("Unknown resource URI: {uri}") }
                    }));
                }
            };
            json!({
                "jsonrpc": "2.0",
                "id": req_id,
                "result": {
                    "contents": [{ "uri": uri, "mimeType": "application/json", "text": content }]
                }
            })
        }
        "tools/call" => {
            let tool_name = req["params"]["name"].as_str().unwrap_or("");
            let args = req["params"]
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            match tools::call_tool(tool_name, &args) {
                Ok(val) => {
                    let pretty =
                        serde_json::to_string_pretty(&val).unwrap_or_else(|_| val.to_string());
                    json!({
                        "jsonrpc": "2.0",
                        "id": req_id,
                        "result": {
                            "content": [{ "type": "text", "text": pretty }],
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
            }
        }
        _ => json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "error": {
                "code": -32601,
                "message": format!("Method not found: {method}")
            }
        }),
    };

    Some(response)
}
