// language: Rust, file: src-tauri/src/batch_pipeline.rs, target: macOS aarch64
//! Lightroom-class Folder Batch Pipeline, Token Batch Rename Engine & Saved Brand Logo Library.
//! Supports:
//! - Scanning entire local photo folders (JPG/PNG/WebP/TIFF/HEIC/AVIF/Camera RAW)
//! - Per-photo AI Auto Straighten + Aspect Ratio Auto Crop (16:9 / 4:5 / 1:1 / 3:2 / 9:16 / Original)
//! - Applying Sample Photo Edits or any Preset (0..200% amount) + optional AI Auto Enhance
//! - Compositing saved Brand Image Logos (PNG/WebP/JPG) or text watermarks
//! - Flexible Lightroom-style Token Batch Rename (`{prefix}_{seq:03}`, `{date}_{name}`, find/replace, case)
//! - Parallel Rayon 32-bit float ICC export with live `batch-pipeline-progress` events

use crate::AppState;
use chrono::Local;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};
use tphoto_engine::{
    analyze_image, compute_auto_enhance, detect_horizon_and_smart_crop, is_supported_photo_path,
    load_image_f32, probe_image_dimensions, process_image_f32, resize_fit, CropTransform,
    DevelopParams, ExportColorSpace, ExportFormat, ExportOptions, LogoOverlayParams,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BatchRenameConfig {
    /// Pattern supporting `{name}`, `{prefix}`, `{seq}`, `{seq:02}`..`{seq:06}`, `{date}`, `{datetime}`, `{folder}`, `{preset}`
    pub template: String,
    pub prefix: String,
    pub start_number: u32,
    pub find_text: String,
    pub replace_text: String,
    /// `"keep" | "lower" | "upper"`
    pub case_mode: String,
}

impl Default for BatchRenameConfig {
    fn default() -> Self {
        Self {
            template: "{name}_{seq:03}".to_string(),
            prefix: "TPhoto".to_string(),
            start_number: 1,
            find_text: String::new(),
            replace_text: String::new(),
            case_mode: "keep".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchFolderScanItem {
    pub path: String,
    pub filename: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchFolderScanResult {
    pub folder_path: String,
    pub folder_name: String,
    pub total_count: usize,
    pub files: Vec<BatchFolderScanItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct FolderBatchPipelineRequest {
    pub source_paths: Vec<String>,
    pub folder_name: String,
    pub output_dir: String,
    /// Run per-photo AI Horizon Detection & inscribed straighten crop
    pub auto_straighten: bool,
    /// `None` | `"none"` | `"original"` | `"16:9"` | `"3:2"` | `"4:3"` | `"4:5"` | `"1:1"` | `"9:16"`
    pub auto_crop_aspect: Option<String>,
    /// Optional per-photo AI Auto Enhance assist before look
    pub auto_enhance: bool,
    /// Optional Develop look (either from user's sample photo edit or chosen preset)
    pub develop_template: Option<DevelopParams>,
    pub preset_name: String,
    /// Preset/look intensity (0..=200)
    pub preset_amount: f32,
    /// Optional Brand PNG Logo applied to every exported photo
    pub logo_overlay: Option<LogoOverlayParams>,
    pub rename: BatchRenameConfig,
    pub format: ExportFormat,
    pub quality: u8,
    pub max_edge: Option<u32>,
    pub upscale_2x: bool,
    pub color_space: ExportColorSpace,
    pub strip_metadata: bool,
    pub watermark_text: Option<String>,
}

impl Default for FolderBatchPipelineRequest {
    fn default() -> Self {
        Self {
            source_paths: Vec::new(),
            folder_name: "Batch".to_string(),
            output_dir: String::new(),
            auto_straighten: false,
            auto_crop_aspect: None,
            auto_enhance: false,
            develop_template: None,
            preset_name: "Original".to_string(),
            preset_amount: 100.0,
            logo_overlay: None,
            rename: BatchRenameConfig::default(),
            format: ExportFormat::Jpeg,
            quality: 94,
            max_edge: None,
            upscale_2x: false,
            color_space: ExportColorSpace::DisplayP3,
            strip_metadata: false,
            watermark_text: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FolderBatchPipelineResult {
    pub total: usize,
    pub succeeded: usize,
    pub failed: usize,
    pub output_dir: String,
    pub outputs: Vec<String>,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrandLogoItem {
    pub id: String,
    pub name: String,
    pub path: String,
    pub width: u32,
    pub height: u32,
}

fn sanitize_filename_stem(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '\0' => '_',
            _ => c,
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    if trimmed.is_empty() {
        "photo".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Pure Lightroom-style token filename formatter (deterministic & sanitized).
pub fn format_batch_filename(
    orig_filename: &str,
    folder_name: &str,
    preset_name: &str,
    index_zero_based: usize,
    cfg: &BatchRenameConfig,
    ext: &str,
) -> String {
    let orig_stem = Path::new(orig_filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("photo");
    let seq_num = cfg.start_number.saturating_add(index_zero_based as u32);
    let now = Local::now();
    let date_str = now.format("%Y%m%d").to_string();
    let datetime_str = now.format("%Y%m%d_%H%M%S").to_string();
    let safe_folder = sanitize_filename_stem(folder_name);
    let safe_preset = sanitize_filename_stem(preset_name).replace(' ', "_");
    let safe_prefix = if cfg.prefix.trim().is_empty() {
        "TPhoto".to_string()
    } else {
        sanitize_filename_stem(&cfg.prefix)
    };

    let tpl = if cfg.template.trim().is_empty() {
        "{name}_{seq:03}"
    } else {
        cfg.template.trim()
    };

    let mut out = tpl
        .replace("{name}", orig_stem)
        .replace("{prefix}", &safe_prefix)
        .replace("{date}", &date_str)
        .replace("{datetime}", &datetime_str)
        .replace("{folder}", &safe_folder)
        .replace("{preset}", &safe_preset)
        .replace("{seq:06}", &format!("{seq_num:06}"))
        .replace("{seq:05}", &format!("{seq_num:05}"))
        .replace("{seq:04}", &format!("{seq_num:04}"))
        .replace("{seq:03}", &format!("{seq_num:03}"))
        .replace("{seq:02}", &format!("{seq_num:02}"))
        .replace("{seq}", &seq_num.to_string());

    if !cfg.find_text.is_empty() {
        out = out.replace(&cfg.find_text, &cfg.replace_text);
    }
    out = match cfg.case_mode.as_str() {
        "lower" => out.to_lowercase(),
        "upper" => out.to_uppercase(),
        _ => out,
    };

    let stem = sanitize_filename_stem(&out);
    format!("{stem}.{ext}")
}

pub fn parse_aspect_ratio(aspect: Option<&str>) -> Option<f32> {
    match aspect.map(str::trim) {
        Some("16:9") => Some(16.0 / 9.0),
        Some("3:2") => Some(3.0 / 2.0),
        Some("4:3") => Some(4.0 / 3.0),
        Some("5:4") => Some(5.0 / 4.0),
        Some("4:5") => Some(4.0 / 5.0),
        Some("2:3") => Some(2.0 / 3.0),
        Some("1:1") => Some(1.0),
        Some("9:16") => Some(9.0 / 16.0),
        _ => None,
    }
}

/// Apply target aspect ratio crop inside `base_crop` (centered around optional saliency focal point).
pub fn apply_aspect_crop(
    img_w: u32,
    img_h: u32,
    base_crop: CropTransform,
    target_aspect: f32,
    focal_center: Option<(f32, f32)>,
) -> CropTransform {
    if img_w == 0 || img_h == 0 || target_aspect <= 0.05 {
        return base_crop;
    }
    let bw = (base_crop.right - base_crop.left).clamp(0.1, 1.0);
    let bh = (base_crop.bottom - base_crop.top).clamp(0.1, 1.0);
    let cur_px_w = bw * img_w as f32;
    let cur_px_h = bh * img_h as f32;
    let cur_aspect = cur_px_w / cur_px_h.max(1.0);

    let (new_w, new_h) = if cur_aspect > target_aspect {
        let nw = (cur_px_h * target_aspect) / img_w as f32;
        (nw.min(bw), bh)
    } else {
        let nh = (cur_px_w / target_aspect) / img_h as f32;
        (bw, nh.min(bh))
    };

    let (fcx, fcy) = focal_center.unwrap_or((
        (base_crop.left + base_crop.right) * 0.5,
        (base_crop.top + base_crop.bottom) * 0.5,
    ));
    let left = (fcx - new_w * 0.5).clamp(
        base_crop.left,
        (base_crop.right - new_w).max(base_crop.left),
    );
    let top =
        (fcy - new_h * 0.5).clamp(base_crop.top, (base_crop.bottom - new_h).max(base_crop.top));
    CropTransform {
        left,
        top,
        right: (left + new_w).min(base_crop.right),
        bottom: (top + new_h).min(base_crop.bottom),
        ..base_crop
    }
}

fn collect_folder_photos(dir: &Path, recursive: bool, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for p in paths {
        if p.is_symlink() {
            continue;
        }
        if p.is_file() && is_supported_photo_path(&p) {
            out.push(p);
        } else if recursive && p.is_dir() {
            let hidden = p
                .file_name()
                .and_then(|n| n.to_str())
                .map(|s| s.starts_with('.'))
                .unwrap_or(false);
            if !hidden {
                collect_folder_photos(&p, true, out);
            }
        }
    }
}

/// Scan a local folder of photos for the Lightroom Folder Batch Pipeline (non-blocking worker thread).
#[tauri::command]
pub async fn scan_batch_folder(
    folder_path: String,
    recursive: Option<bool>,
) -> Result<BatchFolderScanResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let dir = Path::new(&folder_path);
        if !dir.exists() || !dir.is_dir() {
            return Err(format!("Thư mục không tồn tại: {folder_path}"));
        }
        let mut found = Vec::new();
        collect_folder_photos(dir, recursive.unwrap_or(false), &mut found);

        let files: Vec<BatchFolderScanItem> = found
            .into_iter()
            .map(|p| {
                let filename = p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("photo")
                    .to_string();
                let size_bytes = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                BatchFolderScanItem {
                    path: p.display().to_string(),
                    filename,
                    size_bytes,
                }
            })
            .collect();

        let folder_name = dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Batch")
            .to_string();

        Ok(BatchFolderScanResult {
            folder_path,
            folder_name,
            total_count: files.len(),
            files,
        })
    })
    .await
    .map_err(|e| format!("Batch scan task failed: {e}"))?
}

/// Core parallel Rayon Folder Batch Pipeline shared by both the Tauri Studio UI and the Live MCP Bridge.
pub fn execute_folder_batch_pipeline<F>(
    req: &FolderBatchPipelineRequest,
    on_progress: F,
) -> Result<FolderBatchPipelineResult, String>
where
    F: Fn(usize, usize, &str, &str) + Sync,
{
    if req.source_paths.is_empty() {
        return Err("Chưa có ảnh nào để xử lý hàng loạt.".to_string());
    }
    if req.output_dir.trim().is_empty() {
        return Err("Chưa chọn thư mục đích để xuất ảnh.".to_string());
    }
    tphoto_engine::output::validate_destination(&Path::new(&req.output_dir).join("export"))
        .map_err(|e| e.to_string())?;

    let ext = match req.format {
        ExportFormat::Jpeg | ExportFormat::HdrJpeg => "jpg",
        ExportFormat::Png | ExportFormat::Png16 => "png",
        ExportFormat::Webp => "webp",
        ExportFormat::Tiff | ExportFormat::Tiff16 => "tiff",
        ExportFormat::Heic => "heic",
        ExportFormat::Avif => "avif",
    };

    let total = req.source_paths.len();
    let done_counter = Arc::new(AtomicUsize::new(0));
    let target_aspect = parse_aspect_ratio(req.auto_crop_aspect.as_deref());

    let results: Vec<Result<String, String>> = req
        .source_paths
        .par_iter()
        .enumerate()
        .map(|(idx, raw_path)| {
            let disk_path = crate::catalog_db::resolve_disk_path(raw_path);
            let src_path = Path::new(disk_path);
            let orig_name = src_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("photo.jpg")
                .to_string();

            let full_f32 =
                load_image_f32(src_path, 0, false).map_err(|e| format!("{orig_name}: {e}"))?;

            // Start from sample edit / chosen preset scaled by preset_amount, or neutral
            let mut dev = if let Some(ref tpl) = req.develop_template {
                let mut scaled = tpl.scaled(req.preset_amount);
                // Reset source photo's specific crop/heal/annotations so each batch photo gets its own geometry cleanly
                scaled.crop = CropTransform::default();
                scaled.heal_spots.clear();
                scaled.annotations.clear();
                scaled
            } else {
                DevelopParams::default()
            };

            // Optional per-photo AI Auto Enhance (balanced smart exposure/shadow assist blended gently)
            if req.auto_enhance || req.auto_straighten || target_aspect.is_some() {
                let proxy_u8 = resize_fit(&full_f32.to_rgb8(), 640);
                if req.auto_enhance {
                    let analysis = analyze_image(&proxy_u8);
                    let auto_p = compute_auto_enhance(&analysis);
                    dev.exposure = (dev.exposure + auto_p.exposure * 0.65).clamp(-5.0, 5.0);
                    dev.shadows = (dev.shadows + auto_p.shadows * 0.5).clamp(-100.0, 100.0);
                    dev.highlights =
                        (dev.highlights + auto_p.highlights * 0.5).clamp(-100.0, 100.0);
                    dev.whites = (dev.whites + auto_p.whites * 0.45).clamp(-100.0, 100.0);
                    dev.blacks = (dev.blacks + auto_p.blacks * 0.45).clamp(-100.0, 100.0);
                }

                let mut focal: Option<(f32, f32)> = None;
                if req.auto_straighten {
                    let suggestion = detect_horizon_and_smart_crop(&proxy_u8);
                    dev.crop = CropTransform {
                        left: suggestion.crop_left,
                        top: suggestion.crop_top,
                        right: suggestion.crop_right,
                        bottom: suggestion.crop_bottom,
                        straighten: suggestion.straighten_deg,
                        ..CropTransform::default()
                    };
                    let [sx, sy, sw, sh] = suggestion.saliency_rect;
                    if sw > 0.02 && sh > 0.02 {
                        focal = Some((sx + sw * 0.5, sy + sh * 0.5));
                    } else {
                        focal = Some((
                            (suggestion.crop_left + suggestion.crop_right) * 0.5,
                            (suggestion.crop_top + suggestion.crop_bottom) * 0.5,
                        ));
                    }
                }
                if let Some(aspect) = target_aspect {
                    dev.crop =
                        apply_aspect_crop(full_f32.width, full_f32.height, dev.crop, aspect, focal);
                }
            }

            // Optional batch Brand Logo Overlay (overrides or adds logo onto every photo!)
            if let Some(ref batch_logo) = req.logo_overlay {
                if batch_logo.enabled && !batch_logo.logo_path.is_empty() {
                    dev.logo_overlay = batch_logo.clone();
                }
            }

            let processed_f32 =
                process_image_f32(&full_f32, &dev).map_err(|e| format!("{orig_name}: {e}"))?;

            // Collision-safe batch rename
            let base_filename = format_batch_filename(
                &orig_name,
                &req.folder_name,
                &req.preset_name,
                idx,
                &req.rename,
                ext,
            );
            let out_path = Path::new(&req.output_dir).join(base_filename);
            let opts = ExportOptions {
                format: req.format,
                quality: req.quality,
                max_edge: req.max_edge,
                upscale_2x: req.upscale_2x,
                color_space: req.color_space,
                strip_metadata: req.strip_metadata,
                watermark_text: req.watermark_text.clone(),
                source_path_for_metadata: Some(disk_path.to_string()),
            };
            let out_path = tphoto_engine::io::export_batch_image(&processed_f32, &out_path, &opts)
                .map_err(|e| format!("{orig_name}: {e}"))?;

            let done = done_counter.fetch_add(1, Ordering::Relaxed) + 1;
            on_progress(
                done,
                total,
                &orig_name,
                out_path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or_default(),
            );

            Ok(out_path.display().to_string())
        })
        .collect();

    let outputs: Vec<String> = results
        .iter()
        .filter_map(|r| r.as_ref().ok().cloned())
        .collect();
    let errors: Vec<String> = results
        .iter()
        .filter_map(|r| r.as_ref().err().cloned())
        .collect();

    Ok(FolderBatchPipelineResult {
        total,
        succeeded: outputs.len(),
        failed: errors.len(),
        output_dir: req.output_dir.clone(),
        outputs,
        errors,
    })
}

/// Execute the full Lightroom-style Folder Batch Pipeline in parallel (Rayon) off the UI thread.
#[tauri::command]
pub async fn run_folder_batch_pipeline(
    app: AppHandle,
    req: FolderBatchPipelineRequest,
) -> Result<FolderBatchPipelineResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        execute_folder_batch_pipeline(&req, |done, total, orig_name, final_filename| {
            let _ = app.emit(
                "batch-pipeline-progress",
                json!({
                    "done": done,
                    "total": total,
                    "current_file": orig_name,
                    "output_name": final_filename,
                }),
            );
        })
    })
    .await
    .map_err(|e| format!("Batch pipeline task failed: {e}"))?
}

fn logos_dir_path(data_dir: &Path) -> PathBuf {
    let dir = data_dir.join("logos");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn import_brand_logo_sync(data_dir: &Path, source_path: &str) -> Result<BrandLogoItem, String> {
    let src = Path::new(source_path);
    if !src.exists() || !src.is_file() {
        return Err(format!("Không tìm thấy tệp logo: {source_path}"));
    }
    let decoded = image::open(src).map_err(|e| format!("Tệp logo không hợp lệ: {e}"))?;
    let width = decoded.width();
    let height = decoded.height();

    let ext = src
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .filter(|e| matches!(e.as_str(), "png" | "webp" | "jpg" | "jpeg"))
        .unwrap_or_else(|| "png".to_string());
    let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("logo");
    let safe_stem = sanitize_filename_stem(stem);
    let id = format!(
        "logo-{}-{}",
        safe_stem,
        chrono::Utc::now().timestamp_millis()
    );
    let dst = logos_dir_path(data_dir).join(format!("{id}.{ext}"));
    tphoto_engine::output::atomic_output(&dst, |tmp| fs::copy(src, tmp).map(|_| ()))
        .map_err(|e| e.to_string())?;

    Ok(BrandLogoItem {
        id,
        name: stem.to_string(),
        path: dst.display().to_string(),
        width,
        height,
    })
}

pub fn list_brand_logos_sync(data_dir: &Path) -> Vec<BrandLogoItem> {
    let dir = logos_dir_path(data_dir);
    let mut items = Vec::new();
    let Ok(entries) = fs::read_dir(&dir) else {
        return items;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for p in paths {
        if p.is_symlink() {
            continue;
        }
        if !p.is_file() {
            continue;
        }
        let ext = p
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        if !matches!(ext.as_str(), "png" | "webp" | "jpg" | "jpeg") {
            continue;
        }
        let id = p
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("logo")
            .to_string();
        let display_name = id
            .strip_prefix("logo-")
            .and_then(|s| s.rsplit_once('-').map(|(a, _)| a))
            .unwrap_or(&id)
            .to_string();
        let (width, height) = probe_image_dimensions(&p).unwrap_or((256, 256));
        items.push(BrandLogoItem {
            id,
            name: display_name,
            path: p.display().to_string(),
            width,
            height,
        });
    }
    items
}

/// Import a user PNG/WebP/JPG logo into the persistent Brand Logo library (`<data_dir>/logos/`).
#[tauri::command]
pub async fn import_brand_logo(
    source_path: String,
    state: State<'_, Arc<AppState>>,
) -> Result<BrandLogoItem, String> {
    let data_dir = state.data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || import_brand_logo_sync(&data_dir, &source_path))
        .await
        .map_err(|e| format!("Import logo failed: {e}"))?
}

/// List all saved Brand Logos in `<data_dir>/logos/`.
#[tauri::command]
pub async fn list_brand_logos(
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<BrandLogoItem>, String> {
    let data_dir = state.data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || Ok(list_brand_logos_sync(&data_dir)))
        .await
        .map_err(|e| format!("List logos failed: {e}"))?
}

fn valid_logo_path(dir: &Path, target: &Path) -> bool {
    target.parent() == Some(dir)
        && !dir.is_symlink()
        && !target.is_symlink()
        && target
            .file_name()
            .is_some_and(|s| s.to_string_lossy().starts_with("logo-"))
}

/// Delete a saved Brand Logo from `<data_dir>/logos/`.
#[tauri::command]
pub fn delete_brand_logo(logo_path: String, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    let dir = logos_dir_path(&state.data_dir);
    let target = Path::new(&logo_path);
    if !valid_logo_path(&dir, target) {
        return Err("Invalid library logo path".into());
    }
    if target.is_file() {
        fs::remove_file(target).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Open an output directory in macOS Finder after batch export completes.
#[tauri::command]
pub fn open_folder_in_finder(path: String) -> Result<(), String> {
    let target = Path::new(&path);
    if !target.is_dir() {
        return Err(format!("Đường dẫn không tồn tại: {path}"));
    }
    std::process::Command::new("open")
        .arg(target.canonicalize().map_err(|e| e.to_string())?)
        .status()
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logo_deletion_is_confined_to_direct_children() {
        let dir = Path::new("logos");
        assert!(valid_logo_path(dir, Path::new("logos/logo-1.png")));
        assert!(!valid_logo_path(dir, Path::new("logos/../logo-1.png")));
        assert!(!valid_logo_path(dir, Path::new("logos/sub/logo-1.png")));
    }

    #[test]
    fn batch_rename_formats_tokens_find_replace_and_case() {
        let cfg = BatchRenameConfig {
            template: "{prefix}_{folder}_{name}_{seq:04}".into(),
            prefix: "Dalat".into(),
            start_number: 10,
            find_text: "IMG_".into(),
            replace_text: "Shot_".into(),
            case_mode: "keep".into(),
        };
        let r0 = format_batch_filename("IMG_4821.CR3", "Wedding", "Portra 400", 0, &cfg, "jpg");
        let r1 = format_batch_filename("IMG_4822.CR3", "Wedding", "Portra 400", 1, &cfg, "jpg");
        assert_eq!(r0, "Dalat_Wedding_Shot_4821_0010.jpg");
        assert_eq!(r1, "Dalat_Wedding_Shot_4822_0011.jpg");

        let cfg_lower = BatchRenameConfig {
            template: "{preset}_{seq:03}".into(),
            prefix: "".into(),
            start_number: 1,
            find_text: "".into(),
            replace_text: "".into(),
            case_mode: "lower".into(),
        };
        let r2 = format_batch_filename("DSC001.ARW", "Trip", "Kodak 2383", 2, &cfg_lower, "png");
        assert_eq!(r2, "kodak_2383_003.png");
    }

    #[test]
    fn aspect_crop_computes_exact_target_ratio_within_bounds() {
        let base = CropTransform {
            left: 0.05,
            top: 0.05,
            right: 0.95,
            bottom: 0.95,
            ..CropTransform::default()
        };
        let sq = apply_aspect_crop(3000, 2000, base, 1.0, None);
        let px_w = (sq.right - sq.left) * 3000.0;
        let px_h = (sq.bottom - sq.top) * 2000.0;
        assert!((px_w / px_h - 1.0).abs() < 0.01);
        assert!(sq.left >= base.left - 1e-4 && sq.right <= base.right + 1e-4);
        assert!(sq.top >= base.top - 1e-4 && sq.bottom <= base.bottom + 1e-4);
    }
}
