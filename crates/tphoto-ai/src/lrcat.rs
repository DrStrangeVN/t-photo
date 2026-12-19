// language: Rust, file: crates/tphoto-ai/src/lrcat.rs, target: macOS aarch64
//! Read-only Adobe Lightroom Classic `.lrcat` SQLite Catalog Importer.
//! Extracts real file paths, star ratings, Pick/Reject flags, color labels, and Develop settings (`s = { ... }` Lua).

use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tphoto_engine::DevelopParams;
use tphoto_presets::parse_lrtemplate;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LrcatPhotoEntry {
    pub path: String,
    pub filename: String,
    pub rating: u8,
    pub flag: String,
    pub color_label: String,
    pub edited: bool,
    pub develop: DevelopParams,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LrcatParseSummary {
    pub catalog_path: String,
    pub total_rows: usize,
    pub existing_files: usize,
    pub missing_files: usize,
    pub entries: Vec<LrcatPhotoEntry>,
}

fn map_lrcat_color(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "red" | "đỏ" => "red".to_string(),
        "yellow" | "vàng" => "yellow".to_string(),
        "green" | "xanh lá" => "green".to_string(),
        "blue" | "xanh dương" => "blue".to_string(),
        "purple" | "tím" => "purple".to_string(),
        _ => "none".to_string(),
    }
}

fn join_lrcat_path(root: &str, rel_folder: &str, base: &str, ext: &str) -> PathBuf {
    let mut p = PathBuf::from(root.trim_end_matches('/'));
    let rel = rel_folder.trim_matches('/');
    if !rel.is_empty() {
        p.push(rel);
    }
    let fname = if ext.trim().is_empty() {
        base.to_string()
    } else {
        format!("{base}.{}", ext.trim_start_matches('.'))
    };
    p.push(fname);
    p
}

/// Parse an Adobe Lightroom Classic `.lrcat` SQLite file safely in read-only mode.
pub fn parse_lrcat_catalog(lrcat_path: &Path) -> Result<LrcatParseSummary, String> {
    if !lrcat_path.exists() {
        return Err(format!(
            "Không tìm thấy file .lrcat: {}",
            lrcat_path.display()
        ));
    }
    let conn = Connection::open_with_flags(lrcat_path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("Không mở được Lightroom catalog SQLite: {e}"))?;

    // Primary standard Lightroom Classic schema query (LR 6 -> LR Classic 14+)
    let query_with_dev = "
        SELECT
            rf.absolutePath,
            fl.pathFromRoot,
            af.baseName,
            af.extension,
            COALESCE(img.rating, 0),
            COALESCE(img.pick, 0),
            COALESCE(img.colorLabels, ''),
            dev.text
        FROM Adobe_images img
        JOIN AgLibraryFile af ON img.rootFile = af.id_local
        JOIN AgLibraryFolder fl ON af.folder = fl.id_local
        JOIN AgLibraryRootFolder rf ON fl.rootFolder = rf.id_local
        LEFT JOIN Adobe_imageDevelopSettings dev ON dev.image = img.id_local
    ";

    let query_minimal = "
        SELECT
            rf.absolutePath,
            fl.pathFromRoot,
            af.baseName,
            af.extension,
            COALESCE(img.rating, 0),
            COALESCE(img.pick, 0),
            COALESCE(img.colorLabels, ''),
            NULL
        FROM Adobe_images img
        JOIN AgLibraryFile af ON img.rootFile = af.id_local
        JOIN AgLibraryFolder fl ON af.folder = fl.id_local
        JOIN AgLibraryRootFolder rf ON fl.rootFolder = rf.id_local
    ";

    let mut stmt = conn
        .prepare(query_with_dev)
        .or_else(|_| conn.prepare(query_minimal))
        .map_err(|e| format!("Schema .lrcat không hợp lệ: {e}"))?;

    let mut total_rows = 0usize;
    let mut existing_files = 0usize;
    let mut missing_files = 0usize;
    let mut entries = Vec::new();

    let rows = stmt
        .query_map([], |row| {
            let root: String = row.get(0).unwrap_or_default();
            let rel: String = row.get(1).unwrap_or_default();
            let base: String = row.get(2).unwrap_or_default();
            let ext: String = row.get(3).unwrap_or_default();
            let rating: f64 = row.get(4).unwrap_or(0.0);
            let pick: f64 = row.get(5).unwrap_or(0.0);
            let color: String = row.get(6).unwrap_or_default();
            let dev_text: Option<String> = row.get(7).ok().flatten();
            Ok((root, rel, base, ext, rating, pick, color, dev_text))
        })
        .map_err(|e| format!("Lỗi đọc bản ghi .lrcat: {e}"))?;

    for r in rows.flatten() {
        total_rows += 1;
        let (root, rel, base, ext, rating_f, pick_f, color_raw, dev_text) = r;
        let full_path = join_lrcat_path(&root, &rel, &base, &ext);
        if !full_path.exists() {
            missing_files += 1;
            continue;
        }
        existing_files += 1;

        let rating = rating_f.round().clamp(0.0, 5.0) as u8;
        let flag = if pick_f > 0.5 {
            "pick".to_string()
        } else if pick_f < -0.5 {
            "reject".to_string()
        } else {
            "none".to_string()
        };
        let color_label = map_lrcat_color(&color_raw);

        let (develop, edited) = if let Some(ref lua) = dev_text {
            if !lua.trim().is_empty() {
                let wrapped = if lua.contains("settings") {
                    lua.clone()
                } else {
                    format!("settings = {{\n{lua}\n}}")
                };
                match parse_lrtemplate(&wrapped, &base) {
                    Ok(preset) => {
                        let is_edited = preset.params != DevelopParams::default();
                        (preset.params, is_edited)
                    }
                    Err(_) => (DevelopParams::default(), false),
                }
            } else {
                (DevelopParams::default(), false)
            }
        } else {
            (DevelopParams::default(), false)
        };

        let filename = full_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&base)
            .to_string();

        entries.push(LrcatPhotoEntry {
            path: full_path.display().to_string(),
            filename,
            rating,
            flag,
            color_label,
            edited,
            develop,
        });
    }

    Ok(LrcatParseSummary {
        catalog_path: lrcat_path.display().to_string(),
        total_rows,
        existing_files,
        missing_files,
        entries,
    })
}
