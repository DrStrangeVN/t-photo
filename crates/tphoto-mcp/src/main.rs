// language: Rust, file: crates/tphoto-mcp/src/main.rs, target: macOS aarch64
use anyhow::Result;
use serde_json::Value;
use std::io::{self, BufRead, Write};
use tphoto_mcp::handle_mcp_request;

fn main() -> Result<()> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();

    for line_res in stdin.lock().lines() {
        let line = line_res?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let parsed: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                let err_resp = serde_json::json!({
                    "jsonrpc": "2.0",
                    "id": null,
                    "error": { "code": -32700, "message": format!("Parse error: {e}") }
                });
                writeln!(out, "{err_resp}")?;
                out.flush()?;
                continue;
            }
        };

        if let Some(resp) = handle_mcp_request(&parsed) {
            writeln!(out, "{resp}")?;
            out.flush()?;
        }
    }

    Ok(())
}
