// language: Rust, file: crates/tphoto-mcp/src/main.rs, target: macOS aarch64
use anyhow::Result;
use serde_json::Value;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::sync::Arc;
use tphoto_mcp::handle_mcp_request;
use tphoto_mcp::remote_mcp::{MuseRemoteMcpServer, MuseRemoteMcpState};

fn default_data_dir() -> PathBuf {
    if let Ok(custom) = std::env::var("TPHOTO_DATA_DIR") {
        if !custom.trim().is_empty() {
            return PathBuf::from(custom);
        }
    }
    std::env::var("HOME")
        .map(|h| PathBuf::from(h).join("Library/Application Support/T-Photo"))
        .unwrap_or_else(|_| std::env::temp_dir().join("t-photo"))
}

fn run_headless_muse_server(args: &[String]) -> Result<()> {
    let mut port_override: Option<u16> = None;
    let mut enable_full = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--port" if i + 1 < args.len() => {
                if let Ok(p) = args[i + 1].parse::<u16>() {
                    port_override = Some(p);
                }
                i += 1;
            }
            "--enable-full" => {
                enable_full = true;
            }
            _ => {}
        }
        i += 1;
    }

    let state = Arc::new(MuseRemoteMcpState::load(default_data_dir()));
    if enable_full {
        let _ = state.update_config(Some(true), Some("full"), port_override);
    }
    let server = MuseRemoteMcpServer::start(Arc::clone(&state), port_override)
        .map_err(|e| anyhow::anyhow!(e))?;
    let st = state.status();
    eprintln!(
        "T-Photo Muse Remote MCP headless server listening on {} (enabled={}, permission={}, tools={}/{})",
        st.muse_mcp_url, st.enabled, st.permission, st.allowed_tool_count, st.total_tool_count
    );
    loop {
        std::thread::sleep(std::time::Duration::from_secs(60));
        let _ = server.bound_port();
    }
}

fn main() -> Result<()> {
    let cli_args: Vec<String> = std::env::args().skip(1).collect();
    if cli_args
        .iter()
        .any(|a| a == "--serve-muse" || a == "--serve")
    {
        return run_headless_muse_server(&cli_args);
    }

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
