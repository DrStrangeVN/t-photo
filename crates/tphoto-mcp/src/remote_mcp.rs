// language: Rust, file: crates/tphoto-mcp/src/remote_mcp.rs, target: macOS aarch64
//! Unified Muse Remote MCP Streamable HTTP server for T-Photo (`127.0.0.1:54834`).

use crate::{handle_mcp_request_with_permission, tools};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::Read;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicBool, AtomicU16, Ordering},
    Arc, Condvar, Mutex, RwLock,
};
use std::thread::JoinHandle;
use tiny_http::{Header, Method, Response, Server, StatusCode};

pub const DEFAULT_MUSE_MCP_PORT: u16 = 54834;
pub const ENV_MCP_PORT: &str = "TPHOTO_MCP_PORT";
pub const ENV_MCP_REMOTE_TOKEN: &str = "TPHOTO_MCP_REMOTE_TOKEN";
pub const APP_SLUG: &str = "t-photo";
pub const MAX_MCP_BODY_BYTES: usize = 4 * 1024 * 1024;

const REMOTE_MCP_TOKEN_FILE: &str = ".mcp-remote-token";
const REMOTE_MCP_CONFIG_FILE: &str = "muse-remote-mcp.json";
const MIN_REMOTE_MCP_PORT: u16 = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum RemoteMcpPermission {
    #[default]
    ReadOnly,
    SafeControl,
    Full,
}

impl RemoteMcpPermission {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ReadOnly => "read_only",
            Self::SafeControl => "safe_control",
            Self::Full => "full",
        }
    }

    #[must_use]
    pub fn parse_str(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "read_only" | "readonly" | "read-only" => Some(Self::ReadOnly),
            "safe_control" | "safecontrol" | "safe-control" => Some(Self::SafeControl),
            "full" => Some(Self::Full),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MuseRemoteMcpConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub permission: RemoteMcpPermission,
    #[serde(default = "default_port")]
    pub port: u16,
}

fn default_port() -> u16 {
    DEFAULT_MUSE_MCP_PORT
}

impl Default for MuseRemoteMcpConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            permission: RemoteMcpPermission::ReadOnly,
            port: DEFAULT_MUSE_MCP_PORT,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MuseRemoteMcpStatus {
    pub slug: String,
    pub enabled: bool,
    pub running: bool,
    pub port: u16,
    pub configured_port: u16,
    pub env_port_override: bool,
    pub listen_addr: String,
    pub permission: String,
    pub allowed_tool_count: usize,
    pub total_tool_count: usize,
    pub allowed_tools: Vec<String>,
    pub token_hint: String,
    pub token_storage: String,
    pub tailscale_host: Option<String>,
    pub local_mcp_url: String,
    pub muse_mcp_url: String,
    pub remote_url: String,
    pub serve_command: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MuseRemoteMcpTokenResult {
    pub token: String,
    pub hint: String,
    pub storage: String,
    pub rotated: bool,
}

/// 3-tier permission gating for T-Photo Remote MCP tools (40 tools total).
#[must_use]
pub fn is_tool_allowed_for_remote(tool_name: &str, perm: RemoteMcpPermission) -> bool {
    match perm {
        RemoteMcpPermission::Full => true,
        RemoteMcpPermission::ReadOnly => matches!(
            tool_name,
            "list_presets"
                | "list_plugins"
                | "list_luts"
                | "list_brand_logos"
                | "list_style_profiles"
                | "analyze_image"
                | "render_preview_image"
                | "compare_before_after_metrics"
                | "catalog_query"
                | "catalog_semantic_search"
        ),
        RemoteMcpPermission::SafeControl => {
            is_tool_allowed_for_remote(tool_name, RemoteMcpPermission::ReadOnly)
                || matches!(
                    tool_name,
                    "apply_preset"
                        | "apply_plugin"
                        | "develop_image"
                        | "ai_auto_enhance"
                        | "ai_edit_by_prompt"
                        | "export_xmp_preset"
                        | "export_cube_lut"
                        | "color_match"
                        | "catalog_update_metadata"
                        | "ai_cull_folder"
                        | "ai_create_mask"
                        | "ai_remove_object"
                        | "ai_match_look_nondestructive"
                        | "train_personal_style"
                        | "apply_personal_style"
                        | "apply_lut"
                        | "ai_auto_horizon_crop"
                        | "import_brand_logo"
                        | "apply_logo_overlay"
                        | "add_markup_annotations"
                        | "clear_markup_annotations"
                        | "save_custom_preset"
                        | "catalog_manage_collections"
                )
        }
    }
}

#[must_use]
pub fn allowed_tool_names(perm: RemoteMcpPermission) -> Vec<String> {
    tools::tool_definitions()
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|t| {
                    let name = t.get("name")?.as_str()?;
                    is_tool_allowed_for_remote(name, perm).then(|| name.to_string())
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Generate a fresh 256-bit (64 lowercase hex char) bearer token using the OS CSPRNG.
#[must_use]
pub fn generate_token_hex() -> String {
    let mut bytes = [0u8; 32];
    let filled = std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .is_ok();
    if !filled {
        let a = uuid::Uuid::new_v4();
        let b = uuid::Uuid::new_v4();
        bytes[..16].copy_from_slice(a.as_bytes());
        bytes[16..].copy_from_slice(b.as_bytes());
    }
    let mut out = String::with_capacity(64);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Constant-time comparison of two UTF-8 strings (full scan when equal length).
#[must_use]
pub fn constant_time_eq(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in ab.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[must_use]
pub fn verify_bearer(expected_token: &str, auth_header: &str) -> bool {
    if expected_token.is_empty() {
        return false;
    }
    let trimmed = auth_header.trim();
    let Some((scheme, rest)) = trimmed.split_once(' ') else {
        return false;
    };
    if !scheme.eq_ignore_ascii_case("bearer") {
        return false;
    }
    let candidate = rest.trim();
    !candidate.is_empty() && constant_time_eq(candidate, expected_token)
}

#[must_use]
pub fn mask_token_hint(tok: &str) -> String {
    let chars: Vec<char> = tok.chars().collect();
    if chars.len() <= 12 {
        return "••••••••".to_string();
    }
    let head: String = chars[..6].iter().collect();
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{head}••••{tail}")
}

fn security_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("security")
}

pub fn token_store_path(data_dir: &Path) -> PathBuf {
    security_dir(data_dir).join(REMOTE_MCP_TOKEN_FILE)
}

pub fn config_store_path(data_dir: &Path) -> PathBuf {
    security_dir(data_dir).join(REMOTE_MCP_CONFIG_FILE)
}

fn write_owner_only_file(path: &Path, content: &str) -> Result<(), String> {
    tphoto_engine::output::validate_destination(path).map_err(|e| e.to_string())?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700))
                .map_err(|e| e.to_string())?;
        }
    }
    // tempfile creates the file as 0600 before writing the first byte.
    tphoto_engine::output::atomic_output(path, |tmp| std::fs::write(tmp, content))
        .map_err(|e| e.to_string())
}

pub(crate) fn read_private_file(path: &Path) -> Option<String> {
    tphoto_engine::output::validate_destination(path).ok()?;
    let meta = path.metadata().ok()?;
    if !meta.is_file() || meta.len() > 4096 {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        if meta.nlink() != 1 {
            return None;
        }
        if meta.mode() & 0o777 != 0o600 {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).ok()?;
        }
    }
    std::fs::read_to_string(path).ok()
}

pub fn load_bridge_token(data_dir: &Path) -> String {
    let path = data_dir.join("bridge.token");
    if let Some(token) = read_private_file(&path) {
        if token.trim().len() >= 32 {
            return token.trim().to_owned();
        }
    }
    let fresh = generate_token_hex();
    if write_owner_only_file(&path, &format!("{fresh}\n")).is_err() {
        return String::new();
    }
    fresh
}

fn is_valid_token_string(raw: &str) -> bool {
    let trimmed = raw.trim();
    trimmed.len() == 64 && trimmed.bytes().all(|b| b.is_ascii_hexdigit())
}

fn load_or_create_token(data_dir: &Path, honor_env: bool) -> String {
    if honor_env {
        if let Ok(env_tok) = std::env::var(ENV_MCP_REMOTE_TOKEN) {
            let trimmed = env_tok.trim();
            if trimmed.len() >= 32 {
                return trimmed.to_string();
            }
        }
    }
    let path = token_store_path(data_dir);
    if let Some(existing) = read_private_file(&path) {
        let trimmed = existing.trim();
        if is_valid_token_string(trimmed) {
            return trimmed.to_ascii_lowercase();
        }
    }
    let fresh = generate_token_hex();
    if write_owner_only_file(&path, &format!("{fresh}\n")).is_err() {
        return String::new();
    }
    fresh
}

fn load_config(data_dir: &Path) -> MuseRemoteMcpConfig {
    let path = config_store_path(data_dir);
    if let Some(raw) = read_private_file(&path) {
        if let Ok(mut cfg) = serde_json::from_str::<MuseRemoteMcpConfig>(&raw) {
            if cfg.port < MIN_REMOTE_MCP_PORT {
                cfg.port = DEFAULT_MUSE_MCP_PORT;
            }
            return cfg;
        }
    }
    MuseRemoteMcpConfig::default()
}

fn save_config(data_dir: &Path, cfg: &MuseRemoteMcpConfig) -> Result<(), String> {
    let body = serde_json::to_string_pretty(cfg)
        .map_err(|e| format!("Failed serializing Remote MCP config: {e}"))?;
    write_owner_only_file(&config_store_path(data_dir), &body)
}

#[must_use]
pub fn env_port_override() -> Option<u16> {
    std::env::var(ENV_MCP_PORT)
        .ok()
        .and_then(|v| v.trim().parse::<u16>().ok())
        .filter(|&p| p >= MIN_REMOTE_MCP_PORT)
}

/// Extract bare host (without port and without IPv6 brackets) from an HTTP Host header.
#[must_use]
fn parse_host_bare(host: &str) -> Option<String> {
    let trimmed = host.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix('[') {
        let (bracketed, after) = rest.split_once(']')?;
        let port_ok = after.is_empty()
            || after
                .strip_prefix(':')
                .is_some_and(|p| p.parse::<u16>().is_ok());
        if !port_ok || bracketed.parse::<Ipv6Addr>().is_err() {
            return None;
        }
        return Some(bracketed.to_ascii_lowercase());
    }
    // Check bare IPv6 (contains multiple colons)
    if trimmed.matches(':').count() >= 2 {
        if trimmed.parse::<Ipv6Addr>().is_ok() {
            return Some(trimmed.to_ascii_lowercase());
        }
        return None;
    }
    let bare = match trimmed.rsplit_once(':') {
        Some((h, port)) => {
            if port.parse::<u16>().is_ok() {
                h
            } else {
                return None;
            }
        }
        None => trimmed,
    };
    if bare.is_empty() {
        return None;
    }
    Some(bare.to_ascii_lowercase())
}

#[must_use]
pub fn is_loopback_host(host: &str) -> bool {
    let Some(bare) = parse_host_bare(host) else {
        return false;
    };
    matches!(bare.as_str(), "127.0.0.1" | "localhost" | "::1")
}

#[must_use]
pub fn is_tailscale_ipv4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    // 100.64.0.0/10 (CGNAT range used by Tailscale)
    o[0] == 100 && (o[1] & 0xC0) == 64
}

#[must_use]
pub fn is_tailscale_ipv6(ip: Ipv6Addr) -> bool {
    let s = ip.segments();
    // fd7a:115c:a1e0::/48
    s[0] == 0xfd7a && s[1] == 0x115c && s[2] == 0xa1e0
}

#[must_use]
pub fn is_tailscale_host(host: &str) -> bool {
    let Some(bare) = parse_host_bare(host) else {
        return false;
    };
    if let Ok(ip) = bare.parse::<IpAddr>() {
        return match ip {
            IpAddr::V4(v4) => is_tailscale_ipv4(v4),
            IpAddr::V6(v6) => is_tailscale_ipv6(v6),
        };
    }
    let normalized = bare.trim_end_matches('.');
    let Some(prefix) = normalized.strip_suffix(".ts.net") else {
        return false;
    };
    if prefix.is_empty() {
        return false;
    }
    prefix.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    })
}

#[must_use]
pub fn is_allowed_host(host: &str) -> bool {
    is_loopback_host(host) || is_tailscale_host(host)
}

/// Parse an HTTP Origin header into `(scheme_lower, host_with_optional_port)`.
fn parse_origin(origin: &str) -> Option<(String, String)> {
    let trimmed = origin.trim();
    let (scheme, rest) = trimmed.split_once("://")?;
    let scheme_lower = scheme.to_ascii_lowercase();
    if rest.is_empty()
        || rest.contains('/')
        || rest.contains('?')
        || rest.contains('#')
        || rest.contains('@')
    {
        return None;
    }
    Some((scheme_lower, rest.to_string()))
}

#[must_use]
pub fn is_allowed_origin(origin: &str) -> bool {
    let trimmed = origin.trim();
    if trimmed.is_empty() {
        return true;
    }
    if trimmed.eq_ignore_ascii_case("tauri://localhost")
        || trimmed.eq_ignore_ascii_case("https://tauri.localhost")
    {
        return true;
    }
    let Some((scheme, authority)) = parse_origin(trimmed) else {
        return false;
    };
    if (scheme == "http" || scheme == "https") && is_loopback_host(&authority) {
        return true;
    }
    scheme == "https" && is_tailscale_host(&authority)
}

#[must_use]
pub fn is_remote_tailscale_request(headers: &[(String, String)]) -> bool {
    for (k, v) in headers {
        let key = k.to_ascii_lowercase();
        let val = v.trim();
        if val.is_empty() {
            continue;
        }
        if key == "host" && is_tailscale_host(val) {
            return true;
        }
        if matches!(
            key.as_str(),
            "x-forwarded-for" | "x-forwarded-host" | "tailscale-user-login" | "tailscale-user-name"
        ) {
            return true;
        }
    }
    false
}

fn detect_tailscale_magicdns() -> Option<String> {
    if cfg!(test) {
        return None;
    }
    let bins = [
        "tailscale",
        "/usr/local/bin/tailscale",
        "/opt/homebrew/bin/tailscale",
        "/Applications/Tailscale.app/Contents/MacOS/Tailscale",
    ];
    for bin in bins {
        let Ok(out) = std::process::Command::new(bin)
            .args(["status", "--json"])
            .output()
        else {
            continue;
        };
        if !out.status.success() {
            continue;
        }
        let Ok(val) = serde_json::from_slice::<Value>(&out.stdout) else {
            continue;
        };
        if let Some(dns) = val
            .pointer("/Self/DNSName")
            .and_then(Value::as_str)
            .map(|s| s.trim().trim_end_matches('.'))
            .filter(|s| !s.is_empty() && s.ends_with(".ts.net"))
        {
            return Some(dns.to_string());
        }
    }
    None
}

pub struct MuseRemoteMcpState {
    data_dir: PathBuf,
    config: RwLock<MuseRemoteMcpConfig>,
    token: RwLock<String>,
    running: AtomicBool,
    bound_port: AtomicU16,
    last_error: Mutex<Option<String>>,
    honor_env_port: bool,
}

impl MuseRemoteMcpState {
    pub fn load(data_dir: PathBuf) -> Self {
        Self::load_with_options(data_dir, true)
    }

    pub fn load_isolated(data_dir: PathBuf) -> Self {
        Self::load_with_options(data_dir, false)
    }

    fn load_with_options(data_dir: PathBuf, honor_env: bool) -> Self {
        let cfg = load_config(&data_dir);
        let tok = load_or_create_token(&data_dir, honor_env);
        Self {
            data_dir,
            config: RwLock::new(cfg),
            token: RwLock::new(tok),
            running: AtomicBool::new(false),
            bound_port: AtomicU16::new(0),
            last_error: Mutex::new(None),
            honor_env_port: honor_env,
        }
    }

    #[must_use]
    pub fn effective_port(&self) -> u16 {
        let bound = self.bound_port.load(Ordering::Relaxed);
        if bound != 0 {
            return bound;
        }
        if self.honor_env_port {
            if let Some(p) = env_port_override() {
                return p;
            }
        }
        self.config
            .read()
            .map(|c| c.port)
            .unwrap_or(DEFAULT_MUSE_MCP_PORT)
    }

    #[must_use]
    pub fn config_snapshot(&self) -> MuseRemoteMcpConfig {
        self.config.read().map(|c| c.clone()).unwrap_or_default()
    }

    #[must_use]
    pub fn is_enabled(&self) -> bool {
        self.config.read().map(|c| c.enabled).unwrap_or(false)
    }

    #[must_use]
    pub fn permission(&self) -> RemoteMcpPermission {
        self.config
            .read()
            .map(|c| c.permission)
            .unwrap_or(RemoteMcpPermission::ReadOnly)
    }

    #[must_use]
    pub fn verify_bearer_header(&self, auth_header: &str) -> bool {
        self.token
            .read()
            .map(|tok| verify_bearer(&tok, auth_header))
            .unwrap_or(false)
    }

    pub fn reveal_token(&self) -> Result<MuseRemoteMcpTokenResult, String> {
        let tok = self
            .token
            .read()
            .map_err(|_| "Remote MCP token lock poisoned".to_string())?
            .clone();
        Ok(MuseRemoteMcpTokenResult {
            hint: mask_token_hint(&tok),
            token: tok,
            storage: "file_0600".to_string(),
            rotated: false,
        })
    }

    pub fn rotate_token(&self) -> Result<MuseRemoteMcpTokenResult, String> {
        let fresh = generate_token_hex();
        write_owner_only_file(&token_store_path(&self.data_dir), &format!("{fresh}\n"))?;
        {
            let mut guard = self
                .token
                .write()
                .map_err(|_| "Remote MCP token lock poisoned".to_string())?;
            *guard = fresh.clone();
        }
        Ok(MuseRemoteMcpTokenResult {
            hint: mask_token_hint(&fresh),
            token: fresh,
            storage: "file_0600".to_string(),
            rotated: true,
        })
    }

    pub fn update_config(
        &self,
        enabled: Option<bool>,
        permission: Option<&str>,
        port: Option<u16>,
    ) -> Result<MuseRemoteMcpStatus, String> {
        let mut next = self.config_snapshot();
        if let Some(en) = enabled {
            next.enabled = en;
        }
        if let Some(perm_raw) = permission {
            let Some(p) = RemoteMcpPermission::parse_str(perm_raw) else {
                return Err(
                    "Invalid permission tier (expected read_only, safe_control, or full)"
                        .to_string(),
                );
            };
            next.permission = p;
        }
        if let Some(p) = port {
            if p < MIN_REMOTE_MCP_PORT {
                return Err(format!(
                    "Port must be between {MIN_REMOTE_MCP_PORT} and 65535"
                ));
            }
            next.port = p;
        }
        save_config(&self.data_dir, &next)?;
        {
            let mut guard = self
                .config
                .write()
                .map_err(|_| "Remote MCP config lock poisoned".to_string())?;
            *guard = next;
        }
        Ok(self.status())
    }

    #[must_use]
    pub fn status(&self) -> MuseRemoteMcpStatus {
        let cfg = self.config_snapshot();
        let env_ov = self.honor_env_port && env_port_override().is_some();
        let port = self.effective_port();
        let running = self.running.load(Ordering::Relaxed);
        let allowed = allowed_tool_names(cfg.permission);
        let total = tools::tool_definitions()
            .as_array()
            .map(Vec::len)
            .unwrap_or(0);
        let hint = self
            .token
            .read()
            .map(|t| mask_token_hint(&t))
            .unwrap_or_else(|_| "••••••••".to_string());
        let ts_host = detect_tailscale_magicdns();
        let display_host = ts_host.as_deref().unwrap_or("<machine>.<tailnet>.ts.net");
        let remote_url = format!("https://{display_host}/{APP_SLUG}/muse/mcp");
        let last_error = self.last_error.lock().ok().and_then(|g| g.clone());

        MuseRemoteMcpStatus {
            slug: APP_SLUG.to_string(),
            enabled: cfg.enabled,
            running,
            port,
            configured_port: cfg.port,
            env_port_override: env_ov,
            listen_addr: format!("127.0.0.1:{port}"),
            permission: cfg.permission.as_str().to_string(),
            allowed_tool_count: allowed.len(),
            total_tool_count: total,
            allowed_tools: allowed,
            token_hint: hint,
            token_storage: "file_0600".to_string(),
            tailscale_host: ts_host,
            local_mcp_url: format!("http://127.0.0.1:{port}/mcp"),
            muse_mcp_url: format!("http://127.0.0.1:{port}/muse/mcp"),
            remote_url,
            serve_command: format!(
                "tailscale serve --bg --https=443 --set-path=/{APP_SLUG}/muse/mcp http://127.0.0.1:{port}/muse/mcp"
            ),
            error: last_error,
        }
    }

    fn set_running(&self, running: bool, port: u16, err: Option<String>) {
        self.running.store(running, Ordering::Relaxed);
        self.bound_port.store(port, Ordering::Relaxed);
        if let Ok(mut guard) = self.last_error.lock() {
            *guard = err;
        }
    }
}

pub struct MuseRemoteMcpServer {
    server: Arc<Server>,
    state: Arc<MuseRemoteMcpState>,
    stop_flag: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl MuseRemoteMcpServer {
    pub fn start(
        state: Arc<MuseRemoteMcpState>,
        bind_port_override: Option<u16>,
    ) -> Result<Self, String> {
        let target_port = bind_port_override.unwrap_or_else(|| state.effective_port());
        let addr = format!("127.0.0.1:{target_port}");
        let server = match Server::http(&addr) {
            Ok(s) => Arc::new(s),
            Err(err) => {
                let msg = format!("Failed binding Muse Remote MCP on {addr}: {err}");
                state.set_running(false, 0, Some(msg.clone()));
                return Err(msg);
            }
        };
        let actual_port = server
            .server_addr()
            .to_ip()
            .map(|a| a.port())
            .unwrap_or(target_port);
        state.set_running(true, actual_port, None);

        let srv_clone = Arc::clone(&server);
        let st_clone = Arc::clone(&state);
        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_clone = Arc::clone(&stop_flag);

        const MAX_CONCURRENT_REQUESTS: usize = 12;
        let inflight = Arc::new((Mutex::new(0usize), Condvar::new()));

        let handle = std::thread::spawn(move || {
            for request in srv_clone.incoming_requests() {
                if stop_clone.load(Ordering::Relaxed) {
                    break;
                }
                // Bounded concurrent worker dispatch so heavy batch/inpaint calls never block parallel Muse requests!
                {
                    let (lock, cvar) = &*inflight;
                    if let Ok(mut active) = lock.lock() {
                        while *active >= MAX_CONCURRENT_REQUESTS {
                            active = cvar.wait(active).unwrap_or_else(|e| e.into_inner());
                        }
                        *active += 1;
                    }
                }
                let st_req = Arc::clone(&st_clone);
                let inflight_req = Arc::clone(&inflight);
                std::thread::spawn(move || {
                    handle_http_request(request, &st_req);
                    let (lock, cvar) = &*inflight_req;
                    if let Ok(mut active) = lock.lock() {
                        *active = active.saturating_sub(1);
                        cvar.notify_one();
                    }
                });
            }
            st_clone.set_running(false, 0, None);
        });

        Ok(Self {
            server,
            state,
            stop_flag,
            handle: Some(handle),
        })
    }

    #[must_use]
    pub fn bound_port(&self) -> u16 {
        self.state.effective_port()
    }

    #[must_use]
    pub fn state(&self) -> &Arc<MuseRemoteMcpState> {
        &self.state
    }

    pub fn stop(mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        self.server.unblock();
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for MuseRemoteMcpServer {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        self.server.unblock();
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn header_pair(name: &str, value: &str) -> Option<Header> {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).ok()
}

fn respond_json(
    req: tiny_http::Request,
    status: u16,
    body: &Value,
    extra_headers: &[(&str, &str)],
) {
    let text = serde_json::to_string(body).unwrap_or_else(|_| "{}".to_string());
    let mut resp = Response::from_string(text).with_status_code(StatusCode(status));
    if let Some(h) = header_pair("Content-Type", "application/json") {
        resp.add_header(h);
    }
    if let Some(h) = header_pair("Cache-Control", "no-store") {
        resp.add_header(h);
    }
    for &(k, v) in extra_headers {
        if let Some(h) = header_pair(k, v) {
            resp.add_header(h);
        }
    }
    let _ = req.respond(resp);
}

fn respond_empty(req: tiny_http::Request, status: u16, extra_headers: &[(&str, &str)]) {
    let mut resp = Response::empty(StatusCode(status));
    if let Some(h) = header_pair("Cache-Control", "no-store") {
        resp.add_header(h);
    }
    for &(k, v) in extra_headers {
        if let Some(h) = header_pair(k, v) {
            resp.add_header(h);
        }
    }
    let _ = req.respond(resp);
}

fn read_bounded_body<R: Read>(reader: R, max_bytes: usize) -> Result<String, (u16, Value)> {
    let mut buf = Vec::new();
    reader
        .take((max_bytes + 1) as u64)
        .read_to_end(&mut buf)
        .map_err(|e| {
            (
                400,
                json!({
                    "jsonrpc": "2.0",
                    "id": null,
                    "error": { "code": -32700, "message": format!("Read error: {e}") }
                }),
            )
        })?;
    if buf.len() > max_bytes {
        return Err((
            413,
            json!({
                "jsonrpc": "2.0",
                "id": null,
                "error": { "code": -32600, "message": format!("Payload exceeds {max_bytes} bytes") }
            }),
        ));
    }
    String::from_utf8(buf).map_err(|e| {
        (
            400,
            json!({
                "jsonrpc": "2.0",
                "id": null,
                "error": { "code": -32700, "message": format!("Invalid UTF-8: {e}") }
            }),
        )
    })
}

pub fn unambiguous_headers(headers: &[(String, String)]) -> bool {
    let count = |name: &str| {
        headers
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case(name))
            .count()
    };
    count("Host") == 1
        && count("Authorization") <= 1
        && count("Origin") <= 1
        && !headers
            .iter()
            .any(|(k, v)| k.eq_ignore_ascii_case("origin") && v.trim().is_empty())
}

fn handle_http_request(mut req: tiny_http::Request, state: &MuseRemoteMcpState) {
    let raw_url = req.url().to_string();
    let path = raw_url.split('?').next().unwrap_or("");
    let is_muse_route = path == "/muse/mcp";
    let is_mcp_route = path == "/mcp";

    let headers: Vec<(String, String)> = req
        .headers()
        .iter()
        .map(|h| {
            (
                h.field.as_str().as_str().to_string(),
                h.value.as_str().to_string(),
            )
        })
        .collect();

    if !unambiguous_headers(&headers) {
        respond_json(
            req,
            403,
            &json!({"error":"Missing or ambiguous security headers"}),
            &[],
        );
        return;
    }
    // 1. Strict Host allowlist on all requests
    let host_val = headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("host"))
        .map(|(_, v)| v.as_str());
    let host_ok = host_val.is_some_and(is_allowed_host);
    if !host_ok {
        respond_json(req, 403, &json!({ "error": "Forbidden Host header" }), &[]);
        return;
    }

    // 2. Strict Origin allowlist on all requests
    let origin_val = headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("origin"))
        .map(|(_, v)| v.as_str())
        .unwrap_or("");
    if !origin_val.is_empty() && !is_allowed_origin(origin_val) {
        respond_json(
            req,
            403,
            &json!({ "error": "Forbidden Origin header" }),
            &[],
        );
        return;
    }

    if !is_muse_route && !is_mcp_route {
        respond_json(req, 404, &json!({ "error": "Not Found" }), &[]);
        return;
    }

    // A browser Origin must not inherit the trusted, origin-less local CLI route.
    let strict_muse =
        is_muse_route || !origin_val.is_empty() || is_remote_tailscale_request(&headers);

    // 3. Bearer auth required when strict Muse guard applies
    if strict_muse {
        let auth_val = headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("authorization"))
            .map(|(_, v)| v.as_str());
        let authorized = auth_val.is_some_and(|h| state.verify_bearer_header(h));
        if !authorized {
            respond_json(
                req,
                401,
                &json!({ "error": "Missing or invalid Muse Remote MCP Bearer token" }),
                &[("WWW-Authenticate", "Bearer")],
            );
            return;
        }
    }

    // 4. Full Streamable HTTP method semantics
    match req.method() {
        Method::Get => {
            respond_json(
                req,
                405,
                &json!({ "error": "Method Not Allowed: use POST for Streamable HTTP MCP" }),
                &[("Allow", "POST, DELETE")],
            );
            return;
        }
        Method::Delete => {
            respond_empty(req, 204, &[]);
            return;
        }
        Method::Options => {
            respond_empty(req, 204, &[("Allow", "POST, DELETE")]);
            return;
        }
        Method::Post => {}
        _ => {
            respond_json(
                req,
                405,
                &json!({ "error": "Method Not Allowed" }),
                &[("Allow", "POST, DELETE")],
            );
            return;
        }
    }

    let body_str = match read_bounded_body(req.as_reader(), MAX_MCP_BODY_BYTES) {
        Ok(s) => s,
        Err((code, err_val)) => {
            respond_json(req, code, &err_val, &[]);
            return;
        }
    };

    let rpc_req: Value = match serde_json::from_str(&body_str) {
        Ok(v) => v,
        Err(err) => {
            respond_json(
                req,
                400,
                &json!({
                    "jsonrpc": "2.0",
                    "id": null,
                    "error": { "code": -32700, "message": format!("Parse error: {err}") }
                }),
                &[],
            );
            return;
        }
    };

    // 5. Live On/Off switch for strict Muse requests (disabled -> HTTP 403 JSON-RPC -32001)
    if strict_muse && !state.is_enabled() {
        let req_id = rpc_req.get("id").cloned().unwrap_or(Value::Null);
        respond_json(
            req,
            403,
            &json!({
                "jsonrpc": "2.0",
                "id": req_id,
                "error": {
                    "code": -32001,
                    "message": "Muse Remote MCP is disabled in T-Photo settings"
                }
            }),
            &[],
        );
        return;
    }

    let is_init = rpc_req.get("method").and_then(Value::as_str) == Some("initialize");
    let perm_gate = strict_muse.then(|| state.permission());

    match handle_mcp_request_with_permission(&rpc_req, perm_gate) {
        None => {
            respond_empty(req, 202, &[]);
        }
        Some((status, resp_val)) => {
            if is_init && status == 200 {
                let sid = uuid::Uuid::new_v4().to_string();
                respond_json(req, status, &resp_val, &[("Mcp-Session-Id", &sid)]);
            } else {
                respond_json(req, status, &resp_val, &[]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpStream;
    use tempfile::tempdir;

    struct RawHttpResp {
        status: u16,
        headers: Vec<(String, String)>,
        body: String,
    }

    impl RawHttpResp {
        fn header(&self, name: &str) -> Option<&str> {
            self.headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(name))
                .map(|(_, v)| v.as_str())
        }

        fn json(&self) -> Value {
            serde_json::from_str(&self.body).expect("valid json body")
        }
    }

    fn raw_request(
        port: u16,
        method: &str,
        path: &str,
        host: &str,
        extra_headers: &[(&str, &str)],
        body: Option<&str>,
    ) -> RawHttpResp {
        let mut stream = TcpStream::connect(format!("127.0.0.1:{port}")).expect("connect");
        let payload = body.unwrap_or("");
        let mut req_txt =
            format!("{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n");
        for (k, v) in extra_headers {
            req_txt.push_str(&format!("{k}: {v}\r\n"));
        }
        if body.is_some() {
            req_txt.push_str(&format!(
                "Content-Type: application/json\r\nContent-Length: {}\r\n",
                payload.len()
            ));
        }
        req_txt.push_str("\r\n");
        req_txt.push_str(payload);
        stream.write_all(req_txt.as_bytes()).expect("write req");
        stream.flush().expect("flush");

        let mut reader = BufReader::new(stream);
        let mut status_line = String::new();
        reader.read_line(&mut status_line).expect("status line");
        let status = status_line
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse::<u16>().ok())
            .expect("status code");

        let mut headers = Vec::new();
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).expect("header line");
            let trimmed = line.trim_end_matches(['\r', '\n']);
            if trimmed.is_empty() {
                break;
            }
            if let Some((k, v)) = trimmed.split_once(':') {
                headers.push((k.trim().to_string(), v.trim().to_string()));
            }
        }
        let mut body_out = String::new();
        reader.read_to_string(&mut body_out).expect("read body");
        RawHttpResp {
            status,
            headers,
            body: body_out,
        }
    }

    #[test]
    fn credentials_and_permissions_fail_closed() {
        assert!(!verify_bearer("test", "𝄞𝄞𝄞"));
        assert!(!is_allowed_host("[localhost]:54834"));
        assert!(!is_tool_allowed_for_remote(
            "unknown",
            RemoteMcpPermission::SafeControl
        ));
        assert_eq!(
            allowed_tool_names(RemoteMcpPermission::SafeControl).len(),
            33
        );
        let dir = tempfile::tempdir().expect("dir");
        let token = load_bridge_token(dir.path());
        assert_eq!(token.len(), 64);
        assert_eq!(token, load_bridge_token(dir.path()));
        #[cfg(unix)]
        {
            let link = dir.path().join("security");
            std::os::unix::fs::symlink(dir.path(), &link).expect("symlink");
            assert!(load_or_create_token(dir.path(), false).is_empty());
            assert!(!dir.path().join(REMOTE_MCP_TOKEN_FILE).exists());
        }
    }

    #[test]
    fn host_and_origin_allowlist_covers_loopback_and_tailscale() {
        assert!(is_allowed_host("127.0.0.1:54834"));
        assert!(is_allowed_host("localhost:54834"));
        assert!(is_allowed_host("[::1]:54834"));
        assert!(is_allowed_host("mac.tailc0ef99.ts.net"));
        assert!(is_allowed_host("mac.tailc0ef99.ts.net:443"));
        assert!(is_allowed_host("100.64.0.1:54834"));
        assert!(is_allowed_host("100.127.255.254"));
        assert!(is_allowed_host("[fd7a:115c:a1e0::1]:54834"));
        assert!(!is_allowed_host("100.63.255.255"));
        assert!(!is_allowed_host("100.128.0.1"));
        assert!(!is_allowed_host("evil.attacker.com"));
        assert!(!is_allowed_host("fake.ts.net.attacker.com"));

        assert!(is_allowed_origin(""));
        assert!(is_allowed_origin("http://127.0.0.1:1420"));
        assert!(is_allowed_origin("https://localhost:54834"));
        assert!(is_allowed_origin("https://mac.tailc0ef99.ts.net"));
        assert!(is_allowed_origin("https://100.100.10.2"));
        assert!(is_allowed_origin("https://[fd7a:115c:a1e0::1]"));
        assert!(!is_allowed_origin("http://mac.tailc0ef99.ts.net"));
        assert!(!is_allowed_origin("https://evil.attacker.com"));
    }

    #[test]
    fn full_muse_remote_mcp_invariants_end_to_end() {
        let dir = tempdir().expect("tempdir");
        let state = Arc::new(MuseRemoteMcpState::load_isolated(dir.path().to_path_buf()));
        let server = MuseRemoteMcpServer::start(Arc::clone(&state), Some(0)).expect("start server");
        let port = server.bound_port();
        let host = format!("127.0.0.1:{port}");

        // Verify token stored as 0600 file in temp dir
        let tok_info = state.reveal_token().expect("reveal");
        let token = tok_info.token;
        assert_eq!(token.len(), 64);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(token_store_path(dir.path()))
                .expect("meta")
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
        }

        let auth_hdr = format!("Bearer {token}");
        let ping_body = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;

        // 1. Evil Host -> 403
        let r = raw_request(
            port,
            "POST",
            "/muse/mcp",
            "evil.attacker.com",
            &[("Authorization", &auth_hdr)],
            Some(ping_body),
        );
        assert_eq!(r.status, 403);

        // 2. Evil Origin -> 403
        let r = raw_request(
            port,
            "POST",
            "/muse/mcp",
            &host,
            &[
                ("Origin", "https://evil.attacker.com"),
                ("Authorization", &auth_hdr),
            ],
            Some(ping_body),
        );
        assert_eq!(r.status, 403);

        // HTTP (non-HTTPS) Tailscale Origin -> 403
        let r = raw_request(
            port,
            "POST",
            "/muse/mcp",
            "mac.tail123.ts.net",
            &[
                ("Origin", "http://mac.tail123.ts.net"),
                ("Authorization", &auth_hdr),
            ],
            Some(ping_body),
        );
        assert_eq!(r.status, 403);

        // 3. Missing & Wrong Bearer -> 401 + WWW-Authenticate: Bearer
        let r_missing = raw_request(port, "POST", "/muse/mcp", &host, &[], Some(ping_body));
        assert_eq!(r_missing.status, 401);
        assert_eq!(r_missing.header("www-authenticate"), Some("Bearer"));
        assert_eq!(r_missing.header("cache-control"), Some("no-store"));

        let r_wrong = raw_request(
            port,
            "POST",
            "/muse/mcp",
            &host,
            &[(
                "Authorization",
                "Bearer 0000000000000000000000000000000000000000000000000000000000000000",
            )],
            Some(ping_body),
        );
        assert_eq!(r_wrong.status, 401);
        assert_eq!(r_wrong.header("www-authenticate"), Some("Bearer"));

        // 4. Disabled by default -> HTTP 403 JSON-RPC -32001 on /muse/mcp AND Tailscale /mcp
        let r_dis = raw_request(
            port,
            "POST",
            "/muse/mcp",
            &host,
            &[("Authorization", &auth_hdr)],
            Some(ping_body),
        );
        assert_eq!(r_dis.status, 403);
        assert_eq!(r_dis.json()["error"]["code"], -32001);

        let r_ts_dis = raw_request(
            port,
            "POST",
            "/mcp",
            "mac.tail123.ts.net",
            &[("Authorization", &auth_hdr)],
            Some(ping_body),
        );
        assert_eq!(r_ts_dis.status, 403);
        assert_eq!(r_ts_dis.json()["error"]["code"], -32001);

        // Tailscale header on /mcp also triggers strict Muse guard (401 without token)
        let r_xff = raw_request(
            port,
            "POST",
            "/mcp",
            &host,
            &[("X-Forwarded-For", "100.64.1.2")],
            Some(ping_body),
        );
        assert_eq!(r_xff.status, 401);
        assert_eq!(r_xff.header("www-authenticate"), Some("Bearer"));

        // 5. Pure loopback /mcp stays backward-compatible even while remote is disabled & no remote token!
        let r_local = raw_request(
            port,
            "POST",
            "/mcp",
            &host,
            &[],
            Some(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#),
        );
        assert_eq!(r_local.status, 200);
        let local_tools_len = r_local.json()["result"]["tools"]
            .as_array()
            .expect("tools array")
            .len();
        assert_eq!(
            local_tools_len,
            tools::tool_definitions()
                .as_array()
                .map(Vec::len)
                .unwrap_or(0)
        );

        // 6. Enable Remote MCP live (default tier = read_only) & check config 0600 persisted
        let st = state
            .update_config(Some(true), Some("read_only"), None)
            .expect("enable");
        assert!(st.enabled);
        assert_eq!(st.permission, "read_only");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(config_store_path(dir.path()))
                .expect("cfg meta")
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
        }

        // 7. GET -> 405 Allow: POST, DELETE; DELETE -> 204
        let r_get = raw_request(
            port,
            "GET",
            "/muse/mcp",
            &host,
            &[("Authorization", &auth_hdr)],
            None,
        );
        assert_eq!(r_get.status, 405);
        assert_eq!(r_get.header("allow"), Some("POST, DELETE"));
        assert_eq!(r_get.header("cache-control"), Some("no-store"));

        let r_del = raw_request(
            port,
            "DELETE",
            "/muse/mcp",
            &host,
            &[("Authorization", &auth_hdr)],
            None,
        );
        assert_eq!(r_del.status, 204);
        assert_eq!(r_del.header("cache-control"), Some("no-store"));

        // 8. initialize -> 200 + Mcp-Session-Id + Cache-Control: no-store
        let r_init = raw_request(
            port,
            "POST",
            "/muse/mcp",
            "mac.tail123.ts.net",
            &[
                ("Origin", "https://mac.tail123.ts.net"),
                ("Authorization", &auth_hdr),
            ],
            Some(
                r#"{"jsonrpc":"2.0","id":3,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}"#,
            ),
        );
        assert_eq!(r_init.status, 200);
        assert!(r_init
            .header("mcp-session-id")
            .is_some_and(|s| !s.is_empty()));
        assert_eq!(r_init.header("cache-control"), Some("no-store"));

        // Notification -> 202
        let r_notif = raw_request(
            port,
            "POST",
            "/muse/mcp",
            &host,
            &[("Authorization", &auth_hdr)],
            Some(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#),
        );
        assert_eq!(r_notif.status, 202);

        // 9. 3-tier gating: read_only -> safe_control -> full
        let r_list_ro = raw_request(
            port,
            "POST",
            "/muse/mcp",
            &host,
            &[("Authorization", &auth_hdr)],
            Some(r#"{"jsonrpc":"2.0","id":4,"method":"tools/list"}"#),
        );
        assert_eq!(r_list_ro.status, 200);
        let ro_count = r_list_ro.json()["result"]["tools"]
            .as_array()
            .expect("arr")
            .len();
        assert_eq!(
            ro_count,
            allowed_tool_names(RemoteMcpPermission::ReadOnly).len()
        );
        assert!(ro_count < local_tools_len);

        // Calling safe_control tool in read_only -> 403 -32003
        let r_call_ro_deny = raw_request(
            port,
            "POST",
            "/muse/mcp",
            &host,
            &[("Authorization", &auth_hdr)],
            Some(
                r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"apply_preset","arguments":{}}}"#,
            ),
        );
        assert_eq!(r_call_ro_deny.status, 403);
        assert_eq!(r_call_ro_deny.json()["error"]["code"], -32003);

        // Read-only tool succeeds
        let r_call_ro_ok = raw_request(
            port,
            "POST",
            "/muse/mcp",
            &host,
            &[("Authorization", &auth_hdr)],
            Some(
                r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"list_presets","arguments":{}}}"#,
            ),
        );
        assert_eq!(r_call_ro_ok.status, 200);

        // Switch live to safe_control: apply_preset allowed (reaches tool handler), studio_live_command denied 403 -32003
        state
            .update_config(None, Some("safe_control"), None)
            .expect("safe_control");
        let r_sc_ok = raw_request(
            port,
            "POST",
            "/muse/mcp",
            &host,
            &[("Authorization", &auth_hdr)],
            Some(
                r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"apply_preset","arguments":{}}}"#,
            ),
        );
        assert_eq!(r_sc_ok.status, 200);

        let r_sc_deny = raw_request(
            port,
            "POST",
            "/muse/mcp",
            &host,
            &[("Authorization", &auth_hdr)],
            Some(
                r#"{"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"studio_live_command","arguments":{"action":"get_state"}}}"#,
            ),
        );
        assert_eq!(r_sc_deny.status, 403);
        assert_eq!(r_sc_deny.json()["error"]["code"], -32003);

        // Switch live to full: studio_live_command reaches tool handler (HTTP 200) & tools/list returns all tools
        state.update_config(None, Some("full"), None).expect("full");
        let r_list_full = raw_request(
            port,
            "POST",
            "/muse/mcp",
            &host,
            &[("Authorization", &auth_hdr)],
            Some(r#"{"jsonrpc":"2.0","id":9,"method":"tools/list"}"#),
        );
        assert_eq!(
            r_list_full.json()["result"]["tools"]
                .as_array()
                .expect("arr")
                .len(),
            local_tools_len
        );
        let r_full_ok = raw_request(
            port,
            "POST",
            "/muse/mcp",
            &host,
            &[("Authorization", &auth_hdr)],
            Some(
                r#"{"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"batch_process","arguments":{}}}"#,
            ),
        );
        assert_eq!(r_full_ok.status, 200);

        // 10. Live token rotation: old token -> 401 immediately, new token -> 200
        let rot = state.rotate_token().expect("rotate");
        assert!(rot.rotated);
        assert_ne!(rot.token, token);
        let new_auth = format!("Bearer {}", rot.token);

        let r_old = raw_request(
            port,
            "POST",
            "/muse/mcp",
            &host,
            &[("Authorization", &auth_hdr)],
            Some(ping_body),
        );
        assert_eq!(r_old.status, 401);

        let r_new = raw_request(
            port,
            "POST",
            "/muse/mcp",
            &host,
            &[("Authorization", &new_auth)],
            Some(ping_body),
        );
        assert_eq!(r_new.status, 200);

        // 11. Live disable -> 403 -32001
        state
            .update_config(Some(false), None, None)
            .expect("disable");
        let r_off = raw_request(
            port,
            "POST",
            "/muse/mcp",
            &host,
            &[("Authorization", &new_auth)],
            Some(ping_body),
        );
        assert_eq!(r_off.status, 403);
        assert_eq!(r_off.json()["error"]["code"], -32001);

        server.stop();
    }

    #[test]
    fn muse_remote_mcp_handles_parallel_concurrent_requests() {
        let dir = tempdir().expect("tempdir");
        let state = Arc::new(MuseRemoteMcpState::load_isolated(dir.path().to_path_buf()));
        state
            .update_config(Some(true), Some("full"), None)
            .expect("enable full");
        let server = MuseRemoteMcpServer::start(Arc::clone(&state), Some(0)).expect("start");
        let port = server.bound_port();
        let token = state.reveal_token().expect("token").token;

        let mut handles = Vec::new();
        for i in 0..8u64 {
            let tok = token.clone();
            handles.push(std::thread::spawn(move || {
                let host = format!("127.0.0.1:{port}");
                let auth = format!("Bearer {tok}");
                let body = format!(
                    r#"{{"jsonrpc":"2.0","id":{},"method":"tools/call","params":{{"name":"list_brand_logos","arguments":{{}}}}}}"#,
                    100 + i
                );
                let resp = raw_request(
                    port,
                    "POST",
                    "/muse/mcp",
                    &host,
                    &[("Authorization", &auth)],
                    Some(&body),
                );
                assert_eq!(resp.status, 200);
                assert_eq!(resp.json()["result"]["isError"], false);
            }));
        }
        for h in handles {
            h.join().expect("worker joined");
        }
        server.stop();
    }
}
