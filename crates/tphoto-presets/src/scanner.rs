// language: Rust, file: crates/tphoto-presets/src/scanner.rs, target: macOS aarch64
use crate::lrtemplate::load_lrtemplate_file;
use crate::xmp::{load_xmp_file, PhotoPreset};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use tphoto_engine::params::DevelopParams;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalLutFile {
    pub id: String,
    pub name: String,
    pub path: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalAdobeScanResult {
    pub presets: Vec<PhotoPreset>,
    pub luts: Vec<LocalLutFile>,
    pub scanned_roots: Vec<String>,
}

fn collect_files(
    dir: &Path,
    exts: &[&str],
    out: &mut Vec<PathBuf>,
    max_files: usize,
    depth: usize,
) {
    if depth > 5 || out.len() >= max_files {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if out.len() >= max_files {
            break;
        }
        let path = entry.path();
        if path.is_dir() {
            collect_files(&path, exts, out, max_files, depth + 1);
        } else if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            let low = ext.to_ascii_lowercase();
            if exts.iter().any(|allowed| *allowed == low) {
                out.push(path);
            }
        }
    }
}

fn candidate_home_dirs() -> Vec<PathBuf> {
    let mut homes: Vec<PathBuf> = Vec::new();
    let mut seen: HashSet<PathBuf> = HashSet::new();

    if let Ok(home) = std::env::var("HOME") {
        let p = PathBuf::from(home);
        if p.exists() && seen.insert(p.clone()) {
            homes.push(p);
        }
    }
    for var in ["USER", "LOGNAME"] {
        if let Ok(user) = std::env::var(var) {
            if !user.trim().is_empty() {
                let p = PathBuf::from("/Users").join(user.trim());
                if p.exists() && seen.insert(p.clone()) {
                    homes.push(p);
                }
            }
        }
    }
    homes
}

/// Fast scan of locally installed Photoshop (`.cube`/`.3dl`/`.look`), ON1 (`.cube`), and User 3D LUTs
/// without re-parsing hundreds of Adobe XMP presets.
pub fn scan_local_luts_only() -> (Vec<LocalLutFile>, Vec<String>) {
    let mut lut_roots: Vec<PathBuf> = vec![
        PathBuf::from("/Applications/Adobe Photoshop 2026/Presets/3DLUTs"),
        PathBuf::from("/Applications/Adobe Photoshop 2025/Presets/3DLUTs"),
        PathBuf::from("/Applications/Adobe Photoshop (Beta)/Presets/3DLUTs"),
        PathBuf::from("/Library/Application Support/ON1/Extras 2026/LUTs"),
        PathBuf::from("/Library/Application Support/ON1/Extras 2025/LUTs"),
        PathBuf::from("/Library/Application Support/ON1/LUTs"),
    ];
    for h in candidate_home_dirs() {
        lut_roots.push(h.join("Library/Application Support/T-Photo/luts"));
    }

    let mut scanned_roots = Vec::new();
    let mut lut_files = Vec::new();
    let mut seen_lut_roots: HashSet<PathBuf> = HashSet::new();
    for root in &lut_roots {
        if root.exists() && seen_lut_roots.insert(root.clone()) {
            scanned_roots.push(root.display().to_string());
            collect_files(root, &["cube", "3dl", "look"], &mut lut_files, 400, 0);
        }
    }
    lut_files.sort();
    lut_files.dedup();

    let mut luts = Vec::new();
    for file in lut_files {
        let name = file
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Local LUT")
            .to_string();
        let path_str = file.display().to_string();
        let source = if path_str.contains("/ON1/") {
            "local-on1"
        } else if path_str.contains("Photoshop") {
            "local-photoshop"
        } else {
            "local-user"
        };
        let display_name = if source == "local-on1" {
            if let Some(parent) = file
                .parent()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                .filter(|p| *p != "LUTs")
            {
                format!("ON1 · {parent} · {name}")
            } else {
                format!("ON1 · {name}")
            }
        } else {
            name
        };
        luts.push(LocalLutFile {
            id: path_str.clone(),
            name: display_name,
            path: path_str,
            source: source.to_string(),
        });
    }

    (luts, scanned_roots)
}

/// Scan local macOS Adobe Lightroom / CameraRaw / Photoshop / ON1 directories on the user's machine.
/// Keeps zero proprietary assets in git while letting photographers auto-load their installed presets & LUTs!
pub fn scan_local_adobe_assets(max_presets: usize) -> LocalAdobeScanResult {
    let mut preset_roots: Vec<PathBuf> = vec![PathBuf::from(
        "/Library/Application Support/Adobe/CameraRaw/Settings",
    )];

    for h in candidate_home_dirs() {
        preset_roots.push(h.join("Library/Application Support/Adobe/CameraRaw/Settings"));
        preset_roots.push(h.join("Library/Application Support/Adobe/Lightroom/Develop Presets"));
        preset_roots.push(h.join("Library/Application Support/T-Photo/presets"));
    }

    let mut scanned_roots = Vec::new();
    let mut preset_files = Vec::new();
    let mut seen_preset_roots: HashSet<PathBuf> = HashSet::new();
    for root in &preset_roots {
        if root.exists() && seen_preset_roots.insert(root.clone()) {
            scanned_roots.push(root.display().to_string());
            collect_files(
                root,
                &["xmp", "lrtemplate"],
                &mut preset_files,
                max_presets.saturating_mul(2).max(1600),
                0,
            );
        }
    }
    preset_files.sort();
    preset_files.dedup();

    let neutral = DevelopParams::default();
    let mut seen_ids: HashSet<String> = HashSet::new();
    let mut presets = Vec::new();
    for file in preset_files {
        if presets.len() >= max_presets {
            break;
        }
        let ext = file
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();
        let parsed = if ext == "lrtemplate" {
            load_lrtemplate_file(&file)
        } else {
            load_xmp_file(&file, "adobe-local")
        };
        if let Ok(mut pr) = parsed {
            // Skip opaque binary-table-only camera profiles that have zero editable develop adjustments
            if pr.params == neutral {
                continue;
            }
            if !seen_ids.insert(pr.id.clone()) {
                continue;
            }
            // Derive clean category from parent folder if generic
            if pr.category == "Imported Lightroom XMP" {
                if let Some(parent) = file
                    .parent()
                    .and_then(|p| p.file_name())
                    .and_then(|n| n.to_str())
                {
                    pr.category = format!("Adobe: {parent}");
                }
            }
            presets.push(pr);
        }
    }

    let (luts, lut_roots_scanned) = scan_local_luts_only();
    scanned_roots.extend(lut_roots_scanned);

    LocalAdobeScanResult {
        presets,
        luts,
        scanned_roots,
    }
}
