// language: Rust, file: crates/tphoto-plugins/src/custom.rs, target: macOS aarch64
use crate::builtin::{PluginApplyResult, PluginError, PluginInfo, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use tphoto_engine::params::DevelopParams;

/// User-installable JSON plugin manifest stored in `~/Library/Application Support/T-Photo/plugins/*.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserPluginManifest {
    pub id: String,
    pub name: String,
    pub category: String,
    pub badge: String,
    pub description: String,
    pub params: DevelopParams,
}

pub fn user_plugins_dir() -> Option<PathBuf> {
    std::env::var("HOME")
        .ok()
        .map(|h| PathBuf::from(h).join("Library/Application Support/T-Photo/plugins"))
}

pub fn load_user_plugins_from_dir(dir: &Path) -> Vec<UserPluginManifest> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) == Some("json") {
            if let Ok(raw) = fs::read_to_string(&p) {
                if let Ok(manifest) = serde_json::from_str::<UserPluginManifest>(&raw) {
                    out.push(manifest);
                }
            }
        }
    }
    out
}

pub fn list_all_plugins() -> Vec<PluginInfo> {
    let mut all = crate::builtin::builtin_plugins();
    if let Some(dir) = user_plugins_dir() {
        for user_p in load_user_plugins_from_dir(&dir) {
            all.push(PluginInfo {
                id: user_p.id,
                name: user_p.name,
                category: user_p.category,
                badge: user_p.badge,
                description: user_p.description,
                requires_reference: false,
                supports_intensity: true,
                source: "user".to_string(),
            });
        }
        for sdk_p in crate::sdk::load_tplugin_bundles_from_dir(&dir) {
            all.push(PluginInfo {
                id: sdk_p.id,
                name: sdk_p.name,
                category: sdk_p.category,
                badge: sdk_p.badge,
                description: format!(
                    "{} (v{} · {})",
                    sdk_p.description, sdk_p.version, sdk_p.author
                ),
                requires_reference: false,
                supports_intensity: true,
                source: "tplugin-sdk".to_string(),
            });
        }
    }
    all
}

pub fn save_user_plugin(manifest: &UserPluginManifest) -> Result<PathBuf> {
    let dir = user_plugins_dir().ok_or_else(|| {
        PluginError::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "HOME environment variable unavailable",
        ))
    })?;
    fs::create_dir_all(&dir)?;
    let safe_id: String = manifest
        .id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let out_path = dir.join(format!("{safe_id}.json"));
    let json = serde_json::to_string_pretty(manifest)?;
    fs::write(&out_path, json)?;
    Ok(out_path)
}

pub fn apply_any_plugin(
    plugin_id: &str,
    base: &DevelopParams,
    image: Option<&image::RgbImage>,
    intensity_percent: f32,
) -> Result<PluginApplyResult> {
    match crate::builtin::apply_builtin_plugin(plugin_id, base, image, intensity_percent) {
        Ok(res) => Ok(res),
        Err(PluginError::NotFound(_)) => {
            if let Some(dir) = user_plugins_dir() {
                if let Some(found) = load_user_plugins_from_dir(&dir)
                    .into_iter()
                    .find(|m| m.id == plugin_id)
                {
                    let next = base.apply_look_preserving_crop(&found.params, intensity_percent);
                    return Ok(PluginApplyResult {
                        plugin_id: found.id,
                        plugin_name: found.name.clone(),
                        params: next,
                        summary: format!("Đã áp dụng User Plugin '{}'.", found.name),
                        upscale_2x_requested: false,
                    });
                }
                if let Some(sdk_p) = crate::sdk::load_tplugin_bundles_from_dir(&dir)
                    .into_iter()
                    .find(|m| m.id == plugin_id)
                {
                    let mut merged_look = sdk_p.params.clone();
                    for layer in sdk_p.effect_layers {
                        if !merged_look.effect_stack.iter().any(|e| e.id == layer.id) {
                            merged_look.effect_stack.push(layer);
                        }
                    }
                    let next = base.apply_look_preserving_crop(&merged_look, intensity_percent);
                    return Ok(PluginApplyResult {
                        plugin_id: sdk_p.id,
                        plugin_name: sdk_p.name.clone(),
                        params: next,
                        summary: format!(
                            "Đã áp dụng .tplugin SDK '{}' (v{}).",
                            sdk_p.name, sdk_p.version
                        ),
                        upscale_2x_requested: false,
                    });
                }
            }
            Err(PluginError::NotFound(plugin_id.to_string()))
        }
        Err(other) => Err(other),
    }
}
