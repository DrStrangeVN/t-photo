// language: Rust, file: crates/tphoto-plugins/src/sdk.rs, target: macOS aarch64
//! Open `.tplugin` Plugin SDK v1.0 for T-Photo:
//! Supports distributable `.tplugin` JSON bundles with Develop recipes, modular Effect Stack layers,
//! Film Lab parameters, custom UI slider metadata, and optional GLSL shader hooks stored in
//! `~/Library/Application Support/T-Photo/plugins/*.tplugin`.

use crate::builtin::{PluginError, Result};
use crate::custom::user_plugins_dir;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use tphoto_engine::params::{DevelopParams, EffectLayer};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TPluginSliderDef {
    pub key: String,
    pub label: String,
    pub min: f32,
    pub max: f32,
    pub default_value: f32,
}

impl Default for TPluginSliderDef {
    fn default() -> Self {
        Self {
            key: "intensity".to_string(),
            label: "Intensity".to_string(),
            min: 0.0,
            max: 150.0,
            default_value: 100.0,
        }
    }
}

/// Distributable `.tplugin` SDK v1.0 manifest bundle.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TPluginBundle {
    pub sdk_version: String,
    pub id: String,
    pub name: String,
    pub author: String,
    pub version: String,
    pub category: String,
    pub badge: String,
    pub description: String,
    pub params: DevelopParams,
    pub effect_layers: Vec<EffectLayer>,
    pub sliders: Vec<TPluginSliderDef>,
    pub optional_glsl_snippet: Option<String>,
}

impl Default for TPluginBundle {
    fn default() -> Self {
        Self {
            sdk_version: "1.0".to_string(),
            id: "tplugin-custom".to_string(),
            name: "Custom T-Plugin".to_string(),
            author: "T-Photo Studio".to_string(),
            version: "1.0.0".to_string(),
            category: "T-Plugin SDK".to_string(),
            badge: "SDK".to_string(),
            description: "Modular .tplugin color & effect bundle.".to_string(),
            params: DevelopParams::default(),
            effect_layers: Vec::new(),
            sliders: vec![TPluginSliderDef::default()],
            optional_glsl_snippet: None,
        }
    }
}

pub fn load_tplugin_bundles_from_dir(dir: &Path) -> Vec<TPluginBundle> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) == Some("tplugin") {
            if let Ok(raw) = fs::read_to_string(&p) {
                if let Ok(bundle) = serde_json::from_str::<TPluginBundle>(&raw) {
                    if !bundle.id.trim().is_empty() && !bundle.name.trim().is_empty() {
                        out.push(bundle);
                    }
                }
            }
        }
    }
    out
}

pub fn list_installed_tplugins() -> Vec<TPluginBundle> {
    user_plugins_dir()
        .map(|d| load_tplugin_bundles_from_dir(&d))
        .unwrap_or_default()
}

pub fn save_tplugin_bundle(bundle: &TPluginBundle) -> Result<PathBuf> {
    let dir = user_plugins_dir().ok_or_else(|| {
        PluginError::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "HOME environment variable unavailable",
        ))
    })?;
    fs::create_dir_all(&dir)?;
    let safe_id: String = bundle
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
    let out_path = dir.join(format!("{safe_id}.tplugin"));
    let json = serde_json::to_string_pretty(bundle)?;
    fs::write(&out_path, json)?;
    Ok(out_path)
}

/// Validate and install an external `.tplugin` file into the user's T-Photo plugins folder.
pub fn import_tplugin_file(src_path: &Path) -> Result<TPluginBundle> {
    let raw = fs::read_to_string(src_path)?;
    let bundle: TPluginBundle = serde_json::from_str(&raw)?;
    if bundle.id.trim().is_empty() || bundle.name.trim().is_empty() {
        return Err(PluginError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "Invalid .tplugin manifest: missing id or name",
        )));
    }
    save_tplugin_bundle(&bundle)?;
    Ok(bundle)
}

/// Export a `.tplugin` bundle to any disk path so creators can share recipes & Effect Stacks.
pub fn export_tplugin_bundle(bundle: &TPluginBundle, output_path: &Path) -> Result<PathBuf> {
    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let json = serde_json::to_string_pretty(bundle)?;
    fs::write(output_path, json)?;
    Ok(output_path.to_path_buf())
}
