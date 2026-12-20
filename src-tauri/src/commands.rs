// language: Rust, file: src-tauri/src/commands.rs, target: macOS aarch64
use crate::bridge::BRIDGE_ADDR;
use crate::catalog_db::{
    resolve_disk_path, CatalogCollection, CatalogPhoto, McpLogEntry, PhotoSnapshot,
    StyleProfileSummary,
};
use crate::AppState;
use chrono::Utc;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use tauri::{AppHandle, Emitter, Manager, State};
use tphoto_ai::{
    apply_personal_style, cull_photo_paths, direct_photo_edit_with_vision, discover_llm_models,
    match_look_nondestructive, parse_lrcat_catalog, test_llm_bridge, train_personal_style,
    AiEditSuggestion, CullBatchReport, LlmConfig, LlmDiscoveryResult, LlmTestResult,
    LocalAiMemoryStatus,
};
use tphoto_engine::{
    analyze_faces_and_parts, analyze_image, builtin_luts, color_match_lab, compute_auto_enhance,
    detect_horizon_and_smart_crop, encode_jpeg_data_url, export_image, export_image_f32,
    generate_vision_raster_mask, inpaint_object_removal, is_supported_photo_path, load_image,
    load_image_f32, merge_focus_stack, merge_hdr_exposure_fusion, probe_image_dimensions,
    process_image, process_image_f32, read_exif, resize_fit, resolve_lut,
    stitch_panorama_horizontal, AutoGeometrySuggestion, BrushStroke, BuiltinLutInfo, DevelopParams,
    ExportColorSpace, ExportFormat, ExportOptions, FaceStudioAnalysis, ImageAnalysis, LocalMask,
    Lut3D, MaskCombineOp, PortraitParams,
};
use tphoto_plugins::{
    apply_any_plugin, export_tplugin_bundle, import_tplugin_file, list_all_plugins,
    save_user_plugin, PluginApplyResult, PluginInfo, TPluginBundle, UserPluginManifest,
};
use tphoto_presets::{
    builtin_presets, export_xmp_preset, load_lrtemplate_file, load_xmp_file,
    scan_local_adobe_assets, scan_local_luts_only, LocalAdobeScanResult, LocalLutFile, PhotoPreset,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreviewPayload {
    pub photo_id: String,
    pub data_url: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreviewPathPayload {
    pub photo_id: String,
    pub file_path: String,
    pub width: u32,
    pub height: u32,
    pub modified_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LutTexturePayload {
    pub id: String,
    pub title: String,
    pub size: usize,
    /// Flattened RGB u8 triples (size^3 * 3) kept for compatibility.
    pub rgb_u8: Vec<u8>,
    /// High-precision floating-point RGB triples (size^3 * 3) for WebGL2 RGB16F 3D LUTs!
    pub rgb_f32: Vec<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchExportRequest {
    pub photo_ids: Vec<String>,
    pub output_dir: String,
    pub format: ExportFormat,
    pub quality: u8,
    pub max_edge: Option<u32>,
    pub upscale_2x: bool,
    pub suffix: String,
    #[serde(default)]
    pub color_space: ExportColorSpace,
    #[serde(default)]
    pub strip_metadata: bool,
    #[serde(default)]
    pub watermark_text: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchExportResult {
    pub succeeded: usize,
    pub failed: usize,
    pub outputs: Vec<String>,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpHubInfo {
    pub bridge_url: String,
    pub mcp_binary_path: String,
    pub mcp_config_json: String,
    pub tools: Value,
    pub logs: Vec<McpLogEntry>,
}

fn disk_cache_file(state: &AppState, bucket: &str, photo_id: &str) -> PathBuf {
    let safe: String = photo_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    state
        .data_dir
        .join("cache")
        .join(bucket)
        .join(format!("{safe}.jpg"))
}

fn cache_is_fresh(cache_path: &Path, src_path: &Path) -> bool {
    if cache_path.is_symlink() {
        return false;
    }
    let Ok(cm) = fs::metadata(cache_path).and_then(|m| m.modified()) else {
        return false;
    };
    let Ok(sm) = fs::metadata(src_path).and_then(|m| m.modified()) else {
        return cache_path.exists();
    };
    cm >= sm
}

fn write_cache_jpeg(img: &image::RgbImage, path: &Path, quality: u8) {
    let _ = tphoto_engine::output::atomic_output(path, |tmp| -> image::ImageResult<()> {
        let file = fs::File::create(tmp)?;
        image::codecs::jpeg::JpegEncoder::new_with_quality(file, quality).encode(
            img.as_raw(),
            img.width(),
            img.height(),
            image::ExtendedColorType::Rgb8,
        )
    });
}

/// Shared 2-level zero-copy `Arc<RgbImage>` LRU RAM + persistent Disk Pyramid cache (320px thumb + 2048px preview).
pub fn load_cached_preview(
    state: &AppState,
    photo_id: &str,
    path: &str,
    max_edge: u32,
) -> Result<Arc<image::RgbImage>, String> {
    let disk_src = Path::new(resolve_disk_path(path));
    // Fast path for grid thumbnails (<= 360px): serve straight from 320px disk thumb without decoding full RAW!
    if max_edge <= 360 {
        let thumb_path = disk_cache_file(state, "thumbs", photo_id);
        if cache_is_fresh(&thumb_path, disk_src) {
            if let Ok(dyn_img) = image::open(&thumb_path) {
                let rgb = dyn_img.to_rgb8();
                return Ok(Arc::new(if rgb.width().max(rgb.height()) <= max_edge {
                    rgb
                } else {
                    resize_fit(&rgb, max_edge)
                }));
            }
        }
    }

    let cached = state
        .preview_cache
        .lock()
        .ok()
        .and_then(|mut c| c.get(photo_id));
    let base: Arc<image::RgbImage> = if let Some(img) = cached {
        img
    } else {
        let prev_path = disk_cache_file(state, "previews", photo_id);
        let working = if cache_is_fresh(&prev_path, disk_src) {
            if let Ok(dyn_img) = image::open(&prev_path) {
                dyn_img.to_rgb8()
            } else {
                let full = load_image(disk_src).map_err(|e| e.to_string())?;
                let w = resize_fit(&full, 2048);
                write_cache_jpeg(&w, &prev_path, 92);
                w
            }
        } else {
            let full = load_image(disk_src).map_err(|e| e.to_string())?;
            let w = resize_fit(&full, 2048);
            write_cache_jpeg(&w, &prev_path, 92);
            let thumb = resize_fit(&w, 320);
            write_cache_jpeg(&thumb, &disk_cache_file(state, "thumbs", photo_id), 82);
            w
        };
        let arc = Arc::new(working);
        if let Ok(mut cache) = state.preview_cache.lock() {
            cache.insert_arc(photo_id.to_string(), Arc::clone(&arc));
        }
        arc
    };
    if base.width().max(base.height()) <= max_edge {
        Ok(base)
    } else {
        Ok(Arc::new(resize_fit(&base, max_edge)))
    }
}

pub(crate) fn import_single_path(state: &AppState, path: &Path) -> Result<CatalogPhoto, String> {
    if !path.exists() || !path.is_file() {
        return Err(format!("File not found: {}", path.display()));
    }

    let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let path_str = canonical.display().to_string();

    // Check SQLite O(1) indexed path BEFORE doing any pixel or header decode!
    {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        if let Some(found) = db.get_photo_by_path(&path_str)? {
            return Ok(found);
        }
    }

    // Fast header-only dimension probe; fall back to full decode only if header lacks dimensions
    let (width, height, maybe_preview) = if let Some((w, h)) = probe_image_dimensions(&canonical) {
        (w, h, None)
    } else {
        let img = load_image(&canonical).map_err(|e| e.to_string())?;
        let w = img.width();
        let h = img.height();
        (w, h, Some(resize_fit(&img, 2048)))
    };

    let exif = read_exif(&canonical, width, height);
    let filename = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("Untitled")
        .to_string();

    let photo = CatalogPhoto {
        id: uuid::Uuid::new_v4().to_string(),
        path: path_str,
        filename,
        width,
        height,
        file_size: exif.file_size_bytes,
        format_label: exif.format_label.clone(),
        rating: 0,
        flag: "none".to_string(),
        color_label: "none".to_string(),
        edited: false,
        develop: DevelopParams::default(),
        exif,
        imported_at: Utc::now().to_rfc3339(),
        stack_id: None,
        parent_photo_id: None,
        copy_name: None,
    };
    {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        db.upsert_photo(&photo)?;
    }

    if let Some(prev) = maybe_preview {
        if let Ok(mut cache) = state.preview_cache.lock() {
            cache.insert(photo.id.clone(), prev);
        }
    }

    Ok(photo)
}

#[tauri::command]
pub fn list_catalog_photos(state: State<'_, Arc<AppState>>) -> Result<Vec<CatalogPhoto>, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.list_photos()
}

#[tauri::command]
pub fn set_active_photo(
    photo_id: Option<String>,
    state: State<'_, Arc<AppState>>,
) -> Result<(), String> {
    if let Ok(mut guard) = state.active_photo_id.lock() {
        *guard = photo_id;
    }
    Ok(())
}

fn collect_photos_recursive(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 6 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut children: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    children.sort();
    for path in children {
        if path.is_symlink() {
            continue;
        }
        if path.is_dir() {
            collect_photos_recursive(&path, out, depth + 1);
        } else if path.is_file() && is_supported_photo_path(&path) {
            out.push(path);
        }
    }
}

pub(crate) fn import_photos_sync(
    state: &AppState,
    paths: &[String],
) -> Result<Vec<CatalogPhoto>, String> {
    let mut expanded: Vec<PathBuf> = Vec::new();
    for raw in paths {
        let p = PathBuf::from(raw);
        if p.is_dir() {
            collect_photos_recursive(&p, &mut expanded, 0);
        } else if p.is_file() && is_supported_photo_path(&p) {
            expanded.push(p);
        }
    }

    let mut imported = Vec::new();
    for path in expanded {
        if let Ok(photo) = import_single_path(state, &path) {
            imported.push(photo);
        }
    }
    Ok(imported)
}

#[tauri::command]
pub async fn import_photos(
    paths: Vec<String>,
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<CatalogPhoto>, String> {
    let app_state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || import_photos_sync(&app_state, &paths))
        .await
        .map_err(|e| format!("Import task failed: {e}"))?
}

/// Ensure 2048px disk preview exists and return its local path + mtime for zero-base64 `asset://` streaming.
#[tauri::command]
pub async fn get_photo_preview_path(
    photo_id: String,
    max_edge: Option<u32>,
    state: State<'_, Arc<AppState>>,
) -> Result<PreviewPathPayload, String> {
    let app_state = state.inner().clone();
    let target_edge = max_edge.unwrap_or(2048).clamp(480, 2600);
    tauri::async_runtime::spawn_blocking(move || {
        let photo = {
            let db = app_state.db.lock().map_err(|e| e.to_string())?;
            db.get_photo(&photo_id)?
                .ok_or_else(|| format!("Photo not found: {photo_id}"))?
        };
        let disk_src = Path::new(resolve_disk_path(&photo.path));
        let prev_path = disk_cache_file(&app_state, "previews", &photo_id);
        let (width, height) = if cache_is_fresh(&prev_path, disk_src) {
            probe_image_dimensions(&prev_path).unwrap_or((photo.width, photo.height))
        } else {
            let img = load_cached_preview(&app_state, &photo_id, &photo.path, target_edge)?;
            if !prev_path.exists() {
                write_cache_jpeg(&img, &prev_path, 92);
            }
            (img.width(), img.height())
        };
        let modified_ms = fs::metadata(&prev_path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        Ok(PreviewPathPayload {
            photo_id,
            file_path: prev_path.display().to_string(),
            width,
            height,
            modified_ms,
        })
    })
    .await
    .map_err(|e| format!("Preview path task failed: {e}"))?
}

#[tauri::command]
pub async fn get_photo_preview(
    photo_id: String,
    max_edge: Option<u32>,
    state: State<'_, Arc<AppState>>,
) -> Result<PreviewPayload, String> {
    let app_state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let target_edge = max_edge.unwrap_or(1600).clamp(160, 2600);
        let photo_path = {
            let cached = app_state
                .preview_cache
                .lock()
                .ok()
                .and_then(|mut c| c.get(&photo_id));
            if let Some(img) = cached {
                let quality = if target_edge <= 480 { 82 } else { 91 };
                let (w, h, data_url) = if img.width().max(img.height()) <= target_edge {
                    (
                        img.width(),
                        img.height(),
                        encode_jpeg_data_url(&img, quality).map_err(|e| e.to_string())?,
                    )
                } else {
                    let resized = resize_fit(&img, target_edge);
                    (
                        resized.width(),
                        resized.height(),
                        encode_jpeg_data_url(&resized, quality).map_err(|e| e.to_string())?,
                    )
                };
                return Ok(PreviewPayload {
                    photo_id,
                    data_url,
                    width: w,
                    height: h,
                });
            }
            let db = app_state.db.lock().map_err(|e| e.to_string())?;
            db.get_photo(&photo_id)?
                .ok_or_else(|| format!("Photo not found: {photo_id}"))?
                .path
        };

        let resized = load_cached_preview(&app_state, &photo_id, &photo_path, target_edge)?;
        let quality = if target_edge <= 480 { 82 } else { 91 };
        let data_url = encode_jpeg_data_url(&resized, quality).map_err(|e| e.to_string())?;
        Ok(PreviewPayload {
            photo_id,
            data_url,
            width: resized.width(),
            height: resized.height(),
        })
    })
    .await
    .map_err(|e| format!("Preview task failed: {e}"))?
}

#[tauri::command]
pub async fn render_processed_preview(
    photo_id: String,
    params: DevelopParams,
    max_edge: Option<u32>,
    state: State<'_, Arc<AppState>>,
) -> Result<PreviewPayload, String> {
    let app_state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let photo = {
            let db = app_state.db.lock().map_err(|e| e.to_string())?;
            db.get_photo(&photo_id)?
                .ok_or_else(|| format!("Photo not found: {photo_id}"))?
        };
        let working = load_cached_preview(
            &app_state,
            &photo_id,
            &photo.path,
            max_edge.unwrap_or(1400).clamp(240, 2400),
        )?;
        let rendered = process_image(&working, &params).map_err(|e| e.to_string())?;
        let data_url = encode_jpeg_data_url(&rendered, 92).map_err(|e| e.to_string())?;
        Ok(PreviewPayload {
            photo_id,
            data_url,
            width: rendered.width(),
            height: rendered.height(),
        })
    })
    .await
    .map_err(|e| format!("Render preview task failed: {e}"))?
}

#[tauri::command]
pub fn save_photo_develop(
    photo_id: String,
    params: DevelopParams,
    state: State<'_, Arc<AppState>>,
) -> Result<(), String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.update_develop(&photo_id, &params)
}

#[tauri::command]
pub fn update_photo_metadata(
    photo_id: String,
    rating: Option<u8>,
    flag: Option<String>,
    color_label: Option<String>,
    state: State<'_, Arc<AppState>>,
) -> Result<(), String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.update_metadata(&photo_id, rating, flag.as_deref(), color_label.as_deref())
}

#[tauri::command]
pub fn remove_photo_from_catalog(
    photo_id: String,
    state: State<'_, Arc<AppState>>,
) -> Result<(), String> {
    if let Ok(mut cache) = state.preview_cache.lock() {
        cache.remove(&photo_id);
    }
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.delete_photo(&photo_id)
}

#[tauri::command]
pub fn sync_develop_to_photos(
    source_params: DevelopParams,
    target_photo_ids: Vec<String>,
    preserve_crop: bool,
    state: State<'_, Arc<AppState>>,
) -> Result<usize, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    let mut count = 0usize;
    for id in target_photo_ids {
        if let Some(existing) = db.get_photo(&id)? {
            let next = if preserve_crop {
                existing
                    .develop
                    .apply_look_preserving_crop(&source_params, 100.0)
            } else {
                source_params.clone()
            };
            db.update_develop(&id, &next)?;
            count += 1;
        }
    }
    Ok(count)
}

#[tauri::command]
pub async fn analyze_catalog_photo(
    photo_id: String,
    params: Option<DevelopParams>,
    state: State<'_, Arc<AppState>>,
) -> Result<ImageAnalysis, String> {
    let app_state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let photo = {
            let db = app_state.db.lock().map_err(|e| e.to_string())?;
            db.get_photo(&photo_id)?
                .ok_or_else(|| format!("Photo not found: {photo_id}"))?
        };
        let sample = load_cached_preview(&app_state, &photo_id, &photo.path, 720)?;
        if let Some(p) = params {
            let target = process_image(&sample, &p).map_err(|e| e.to_string())?;
            Ok(analyze_image(&target))
        } else {
            Ok(analyze_image(&sample))
        }
    })
    .await
    .map_err(|e| format!("Analyze task failed: {e}"))?
}

#[tauri::command]
pub async fn compute_photo_auto_enhance(
    photo_id: String,
    state: State<'_, Arc<AppState>>,
) -> Result<DevelopParams, String> {
    let app_state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let photo = {
            let db = app_state.db.lock().map_err(|e| e.to_string())?;
            db.get_photo(&photo_id)?
                .ok_or_else(|| format!("Photo not found: {photo_id}"))?
        };
        let sample = load_cached_preview(&app_state, &photo_id, &photo.path, 720)?;
        let analysis = analyze_image(&sample);
        let mut auto = compute_auto_enhance(&analysis);
        auto.crop = photo.develop.crop;
        Ok(auto)
    })
    .await
    .map_err(|e| format!("Auto enhance task failed: {e}"))?
}

#[tauri::command]
pub async fn list_all_presets(state: State<'_, Arc<AppState>>) -> Result<Vec<PhotoPreset>, String> {
    let app_state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let db = app_state.db.lock().map_err(|e| e.to_string())?;
        let favs: HashSet<String> = db.list_favorite_preset_ids()?.into_iter().collect();
        let mut all = builtin_presets();
        let user_presets = db.list_user_presets()?;
        all.extend(user_presets);
        for p in &mut all {
            if favs.contains(&p.id) {
                p.favorite = true;
            }
        }
        Ok(all)
    })
    .await
    .map_err(|e| format!("Preset loader failed: {e}"))?
}

#[tauri::command]
pub fn toggle_preset_favorite(
    preset_id: String,
    state: State<'_, Arc<AppState>>,
) -> Result<bool, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.toggle_favorite_preset(&preset_id)
}

#[tauri::command]
pub fn save_custom_preset(
    name: String,
    category: String,
    description: String,
    params: DevelopParams,
    state: State<'_, Arc<AppState>>,
) -> Result<PhotoPreset, String> {
    let slug: String = name
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let preset = PhotoPreset {
        id: format!("user:{slug}-{}", &uuid::Uuid::new_v4().to_string()[..6]),
        name,
        category: if category.trim().is_empty() {
            "User Presets".to_string()
        } else {
            category
        },
        description,
        tags: vec!["custom".to_string(), "user".to_string()],
        source: "user".to_string(),
        favorite: true,
        params,
    };
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.save_user_preset(&preset)?;
    Ok(preset)
}

#[tauri::command]
pub fn import_preset_files(
    paths: Vec<String>,
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<PhotoPreset>, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    let mut imported = Vec::new();
    for raw in paths {
        let p = Path::new(&raw);
        let ext = p
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();
        let parsed = if ext == "lrtemplate" {
            load_lrtemplate_file(p)
        } else {
            load_xmp_file(p, "xmp")
        };
        if let Ok(preset) = parsed {
            db.save_user_preset(&preset)?;
            imported.push(preset);
        }
    }
    Ok(imported)
}

#[tauri::command]
pub async fn list_local_luts() -> Result<Vec<LocalLutFile>, String> {
    tauri::async_runtime::spawn_blocking(|| scan_local_luts_only().0)
        .await
        .map_err(|e| format!("Local LUT scan failed: {e}"))
}

#[tauri::command]
pub async fn scan_and_import_local_adobe(
    import_into_catalog: bool,
    state: State<'_, Arc<AppState>>,
) -> Result<LocalAdobeScanResult, String> {
    let app_state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let scan = scan_local_adobe_assets(1200);
        if import_into_catalog {
            let db = app_state.db.lock().map_err(|e| e.to_string())?;
            let _ = db.save_user_presets_batch(&scan.presets);
            let _ = db.set_meta("adobe_auto_imported", "1");
        }
        Ok(scan)
    })
    .await
    .map_err(|e| format!("Adobe scan task failed: {e}"))?
}

/// First-boot background importer: discovers installed Adobe Lightroom XMP presets & Photoshop/ON1 LUTs
/// on this Mac without blocking startup, persists presets into SQLite in a single transaction, and notifies the UI.
pub fn spawn_first_boot_adobe_import(app: AppHandle, state: Arc<AppState>) {
    std::thread::spawn(move || {
        let already_imported = state
            .db
            .lock()
            .ok()
            .and_then(|db| db.get_meta("adobe_auto_imported").ok().flatten())
            .as_deref()
            == Some("1");

        let (imported_count, luts) = if !already_imported {
            let scan = scan_local_adobe_assets(1200);
            let mut n_imported = 0usize;
            if !scan.presets.is_empty() {
                if let Ok(db) = state.db.lock() {
                    if let Ok(n) = db.save_user_presets_batch(&scan.presets) {
                        n_imported = n;
                        let _ = db.set_meta("adobe_auto_imported", "1");
                    }
                }
            }
            (n_imported, scan.luts)
        } else {
            (0, scan_local_luts_only().0)
        };
        let _ = app.emit(
            "local-assets-ready",
            json!({
                "presetsImported": imported_count,
                "luts": luts,
            }),
        );
    });
}

#[tauri::command]
pub fn export_preset_to_xmp(
    output_path: String,
    name: String,
    category: String,
    params: DevelopParams,
) -> Result<String, String> {
    let xmp = export_xmp_preset(&name, &category, &params);
    tphoto_engine::output::write_sidecar(Path::new(&output_path), &xmp, "xmp")
        .map_err(|e| e.to_string())?;
    Ok(output_path)
}

#[tauri::command]
pub fn list_builtin_luts() -> Vec<BuiltinLutInfo> {
    builtin_luts()
}

#[tauri::command]
pub async fn load_lut_texture(lut_id: String) -> Result<LutTexturePayload, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let lut = resolve_lut(&lut_id).map_err(|e| e.to_string())?;
        let mut rgb_u8 = Vec::with_capacity(lut.data.len() * 3);
        let mut rgb_f32 = Vec::with_capacity(lut.data.len() * 3);
        for px in &lut.data {
            let r = px[0].clamp(0.0, 1.0);
            let g = px[1].clamp(0.0, 1.0);
            let b = px[2].clamp(0.0, 1.0);
            rgb_u8.push((r * 255.0).round() as u8);
            rgb_u8.push((g * 255.0).round() as u8);
            rgb_u8.push((b * 255.0).round() as u8);
            rgb_f32.push(r);
            rgb_f32.push(g);
            rgb_f32.push(b);
        }
        Ok(LutTexturePayload {
            id: lut_id,
            title: lut.title,
            size: lut.size,
            rgb_u8,
            rgb_f32,
        })
    })
    .await
    .map_err(|e| format!("Load LUT task failed: {e}"))?
}

#[tauri::command]
pub async fn export_grade_as_cube_lut(
    output_path: String,
    title: String,
    params: DevelopParams,
    size: Option<usize>,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let lut = Lut3D::bake_from_params(&params, title, size.unwrap_or(33));
        let text = lut.to_cube_string();
        tphoto_engine::output::write_sidecar(Path::new(&output_path), &text, "cube")
            .map_err(|e| e.to_string())?;
        Ok(output_path)
    })
    .await
    .map_err(|e| format!("Export LUT task failed: {e}"))?
}

#[tauri::command]
pub fn list_plugins() -> Vec<PluginInfo> {
    list_all_plugins()
}

#[tauri::command]
pub async fn run_plugin(
    photo_id: String,
    plugin_id: String,
    base_params: DevelopParams,
    intensity: f32,
    state: State<'_, Arc<AppState>>,
) -> Result<PluginApplyResult, String> {
    let app_state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let photo_path = {
            let db = app_state.db.lock().map_err(|e| e.to_string())?;
            db.get_photo(&photo_id)?.map(|p| p.path)
        };
        let img_opt = photo_path
            .as_deref()
            .and_then(|p| load_cached_preview(&app_state, &photo_id, p, 720).ok());
        apply_any_plugin(&plugin_id, &base_params, img_opt.as_deref(), intensity)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("Plugin task failed: {e}"))?
}

#[tauri::command]
pub async fn run_color_match_export(
    photo_id: String,
    reference_path: String,
    strength: f32,
    state: State<'_, Arc<AppState>>,
) -> Result<CatalogPhoto, String> {
    let app_state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let photo = {
            let db = app_state.db.lock().map_err(|e| e.to_string())?;
            db.get_photo(&photo_id)?
                .ok_or_else(|| format!("Photo not found: {photo_id}"))?
        };
        let target = load_image(Path::new(&photo.path)).map_err(|e| e.to_string())?;
        let reference = load_image(Path::new(&reference_path)).map_err(|e| e.to_string())?;
        let matched = color_match_lab(&target, &reference, strength).map_err(|e| e.to_string())?;

        let out_dir = app_state.data_dir.join("color-matched");
        fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
        let stem = Path::new(&photo.filename)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("photo");
        let out_path = out_dir.join(format!(
            "{stem}_colormatch_{}.jpg",
            &uuid::Uuid::new_v4().to_string()[..6]
        ));
        export_image(&matched, &out_path, &ExportOptions::default()).map_err(|e| e.to_string())?;
        import_single_path(&app_state, &out_path)
    })
    .await
    .map_err(|e| format!("Color match task failed: {e}"))?
}

#[tauri::command]
pub fn install_custom_plugin(manifest: UserPluginManifest) -> Result<String, String> {
    let p = save_user_plugin(&manifest).map_err(|e| e.to_string())?;
    Ok(p.display().to_string())
}

#[tauri::command]
pub fn import_tplugin_file_cmd(src_path: String) -> Result<TPluginBundle, String> {
    import_tplugin_file(Path::new(&src_path)).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn export_tplugin_bundle_cmd(
    bundle: TPluginBundle,
    output_path: String,
) -> Result<String, String> {
    let p = export_tplugin_bundle(&bundle, Path::new(&output_path)).map_err(|e| e.to_string())?;
    Ok(p.display().to_string())
}

fn load_catalog_images_for_merge(
    photo_ids: &[String],
    state: &Arc<AppState>,
) -> Result<(Vec<image::RgbImage>, String), String> {
    if photo_ids.len() < 2 {
        return Err("Hãy chọn ít nhất 2 ảnh trong Thư viện để ghép.".to_string());
    }
    let photos: Vec<CatalogPhoto> = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        let mut out = Vec::new();
        for pid in photo_ids {
            if let Some(p) = db.get_photo(pid)? {
                out.push(p);
            }
        }
        out
    };
    if photos.len() < 2 {
        return Err("Không tìm thấy đủ ảnh nguồn trong Catalog.".to_string());
    }
    let stem = Path::new(&photos[0].filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("merged")
        .to_string();
    let mut imgs = Vec::with_capacity(photos.len());
    for p in &photos {
        let im = load_image(Path::new(resolve_disk_path(&p.path))).map_err(|e| e.to_string())?;
        // Cap computational merge working edge at 2400px so 5x 40MP shots finish cleanly within seconds
        imgs.push(resize_fit(&im, 2400));
    }
    Ok((imgs, stem))
}

fn save_merged_derivative(
    img: &image::RgbImage,
    stem: &str,
    tag: &str,
    state: &Arc<AppState>,
) -> Result<CatalogPhoto, String> {
    let out_dir = state.data_dir.join("merges");
    fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
    let out_path = out_dir.join(format!(
        "{stem}_{tag}_{}.png",
        Utc::now().timestamp_millis()
    ));
    tphoto_engine::output::atomic_output(&out_path, |tmp| {
        img.save_with_format(tmp, image::ImageFormat::Png)
    })
    .map_err(|e| e.to_string())?;
    import_single_path(state, &out_path)
}

#[tauri::command]
pub async fn merge_hdr_photos(
    photo_ids: Vec<String>,
    state: State<'_, Arc<AppState>>,
) -> Result<CatalogPhoto, String> {
    let app_state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (imgs, stem) = load_catalog_images_for_merge(&photo_ids, &app_state)?;
        let merged = merge_hdr_exposure_fusion(&imgs).map_err(|e| e.to_string())?;
        save_merged_derivative(&merged, &stem, "HDR", &app_state)
    })
    .await
    .map_err(|e| format!("HDR merge task failed: {e}"))?
}

#[tauri::command]
pub async fn stitch_panorama_photos(
    photo_ids: Vec<String>,
    state: State<'_, Arc<AppState>>,
) -> Result<CatalogPhoto, String> {
    let app_state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (imgs, stem) = load_catalog_images_for_merge(&photo_ids, &app_state)?;
        let merged = stitch_panorama_horizontal(&imgs).map_err(|e| e.to_string())?;
        save_merged_derivative(&merged, &stem, "Pano", &app_state)
    })
    .await
    .map_err(|e| format!("Panorama stitch task failed: {e}"))?
}

#[tauri::command]
pub async fn merge_focus_stack_photos(
    photo_ids: Vec<String>,
    state: State<'_, Arc<AppState>>,
) -> Result<CatalogPhoto, String> {
    let app_state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (imgs, stem) = load_catalog_images_for_merge(&photo_ids, &app_state)?;
        let merged = merge_focus_stack(&imgs).map_err(|e| e.to_string())?;
        save_merged_derivative(&merged, &stem, "FocusStack", &app_state)
    })
    .await
    .map_err(|e| format!("Focus stack task failed: {e}"))?
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TetherStatus {
    pub active: bool,
    pub folder: Option<String>,
    pub imported_count: usize,
}

#[tauri::command]
pub fn get_tether_status(state: State<'_, Arc<AppState>>) -> Result<TetherStatus, String> {
    let t = state.tether.lock().map_err(|e| e.to_string())?;
    Ok(TetherStatus {
        active: t.stop_flag.is_some(),
        folder: t.folder.clone(),
        imported_count: t.imported_count,
    })
}

/// Start live Tethered Shooting folder watch: auto-imports newly written camera shots and emits `tether-photo-imported`.
#[tauri::command]
pub fn start_tether_watch(
    folder: String,
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<TetherStatus, String> {
    let watch_dir = PathBuf::from(&folder);
    if !watch_dir.is_dir() {
        return Err(format!("Thư mục Tether không tồn tại: {folder}"));
    }

    // Stop any previous watcher cleanly
    let stop_flag = Arc::new(AtomicBool::new(false));
    {
        let mut t = state.tether.lock().map_err(|e| e.to_string())?;
        if let Some(prev) = t.stop_flag.take() {
            prev.store(true, Ordering::SeqCst);
        }
        t.folder = Some(folder.clone());
        t.stop_flag = Some(stop_flag.clone());
        t.imported_count = 0;
    }

    // Seed baseline set of existing files so only NEW camera shots trigger live tether import
    let mut seen: HashSet<PathBuf> = HashSet::new();
    if let Ok(entries) = fs::read_dir(&watch_dir) {
        for e in entries.flatten() {
            seen.insert(e.path());
        }
    }

    let state_bg = state.inner().clone();
    std::thread::spawn(move || {
        while !stop_flag.load(Ordering::SeqCst) {
            std::thread::sleep(std::time::Duration::from_millis(750));
            if stop_flag.load(Ordering::SeqCst) {
                break;
            }
            let Ok(entries) = fs::read_dir(&watch_dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let p = entry.path();
                if seen.contains(&p) || !p.is_file() || !is_supported_photo_path(&p) {
                    continue;
                }
                // Wait briefly for camera/tether transfer to flush file size completely
                let s1 = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                std::thread::sleep(std::time::Duration::from_millis(180));
                let s2 = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                if s2 == 0 || s1 != s2 {
                    continue;
                }
                seen.insert(p.clone());
                if let Ok(photo) = import_single_path(&state_bg, &p) {
                    if let Ok(mut t) = state_bg.tether.lock() {
                        t.imported_count += 1;
                    }
                    let _ = app.emit("tether-photo-imported", &photo);
                }
            }
        }
    });

    Ok(TetherStatus {
        active: true,
        folder: Some(folder),
        imported_count: 0,
    })
}

#[tauri::command]
pub fn stop_tether_watch(state: State<'_, Arc<AppState>>) -> Result<TetherStatus, String> {
    let mut t = state.tether.lock().map_err(|e| e.to_string())?;
    if let Some(prev) = t.stop_flag.take() {
        prev.store(true, Ordering::SeqCst);
    }
    let count = t.imported_count;
    t.folder = None;
    Ok(TetherStatus {
        active: false,
        folder: None,
        imported_count: count,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LrcatImportResult {
    pub catalog_path: String,
    pub total_rows: usize,
    pub imported: usize,
    pub missing_files: usize,
    pub photos: Vec<CatalogPhoto>,
}

#[tauri::command]
pub async fn ai_direct_photo(
    photo_id: Option<String>,
    prompt: String,
    base_params: DevelopParams,
    llm_config: Option<LlmConfig>,
    state: State<'_, Arc<AppState>>,
) -> Result<AiEditSuggestion, String> {
    let app_state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut source_preview = None;
        let mut exif_summary: Option<String> = None;
        if let Some(pid) = photo_id {
            let photo = {
                let db = app_state.db.lock().map_err(|e| e.to_string())?;
                db.get_photo(&pid)?
            };
            if let Some(p) = photo {
                let mut parts: Vec<String> = Vec::new();
                if let Some(ref cam) = p.exif.camera_model {
                    parts.push(cam.clone());
                }
                if let Some(ref lens) = p.exif.lens_model {
                    parts.push(lens.clone());
                }
                if let Some(ref fl) = p.exif.focal_length {
                    parts.push(fl.clone());
                }
                if let Some(ref ap) = p.exif.aperture {
                    parts.push(ap.clone());
                }
                if let Some(ref sh) = p.exif.shutter_speed {
                    parts.push(sh.clone());
                }
                if let Some(ref iso) = p.exif.iso {
                    parts.push(format!("ISO {iso}"));
                }
                if !parts.is_empty() {
                    exif_summary = Some(parts.join(" · "));
                }
                source_preview = load_cached_preview(&app_state, &p.id, &p.path, 768).ok();
            }
        }
        let analysis = source_preview.as_deref().map(analyze_image);

        Ok(direct_photo_edit_with_vision(
            &prompt,
            &base_params,
            source_preview.as_deref(),
            analysis.as_ref(),
            exif_summary.as_deref(),
            llm_config.as_ref(),
        ))
    })
    .await
    .map_err(|e| format!("AI director task failed: {e}"))?
}

/// Read-only Adobe Lightroom Classic `.lrcat` catalog importer preserving star ratings, flags, color labels, and Develop parameters.
#[tauri::command]
pub async fn import_lrcat_catalog(
    lrcat_path: String,
    state: State<'_, Arc<AppState>>,
) -> Result<LrcatImportResult, String> {
    let app_state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let summary = parse_lrcat_catalog(Path::new(&lrcat_path))?;
        let mut imported_photos = Vec::new();

        for entry in summary.entries {
            if let Ok(mut photo) = import_single_path(&app_state, Path::new(&entry.path)) {
                photo.rating = entry.rating;
                photo.flag = entry.flag.clone();
                photo.color_label = entry.color_label.clone();
                photo.develop = entry.develop.clone();
                photo.edited = entry.edited;
                {
                    let db = app_state.db.lock().map_err(|e| e.to_string())?;
                    let _ = db.update_metadata(
                        &photo.id,
                        Some(photo.rating),
                        Some(&photo.flag),
                        Some(&photo.color_label),
                    );
                    if photo.edited {
                        let _ = db.update_develop(&photo.id, &photo.develop);
                    }
                }
                imported_photos.push(photo);
            }
        }

        Ok(LrcatImportResult {
            catalog_path: summary.catalog_path,
            total_rows: summary.total_rows,
            imported: imported_photos.len(),
            missing_files: summary.missing_files,
            photos: imported_photos,
        })
    })
    .await
    .map_err(|e| format!("Lightroom catalog import failed: {e}"))?
}

/// Parallel Apple Vision ANE AI Culling (Eye Sharpness, Blink Detection, dHash Burst Duplicate Grouping).
#[tauri::command]
pub async fn ai_cull_catalog_photos(
    photo_ids: Vec<String>,
    apply_flags: bool,
    state: State<'_, Arc<AppState>>,
) -> Result<CullBatchReport, String> {
    let app_state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let photos = {
            let db = app_state.db.lock().map_err(|e| e.to_string())?;
            if photo_ids.is_empty() {
                db.list_photos()?
            } else {
                let mut out = Vec::new();
                for pid in &photo_ids {
                    if let Some(p) = db.get_photo(pid)? {
                        out.push(p);
                    }
                }
                out
            }
        };

        let entries: Vec<(Option<String>, PathBuf)> = photos
            .iter()
            .map(|p| {
                (
                    Some(p.id.clone()),
                    PathBuf::from(resolve_disk_path(&p.path)),
                )
            })
            .collect();

        let report = cull_photo_paths(&entries);
        if apply_flags {
            let db = app_state.db.lock().map_err(|e| e.to_string())?;
            for item in &report.items {
                if let Some(ref pid) = item.photo_id {
                    let _ = db.update_metadata(
                        pid,
                        Some(item.recommended_rating),
                        Some(&item.recommended_flag),
                        None,
                    );
                }
            }
        }
        Ok(report)
    })
    .await
    .map_err(|e| format!("AI culling task failed: {e}"))?
}

/// Non-Destructive Look Matcher: analytically solves reversible Lightroom DevelopParams matching a reference photo!
#[tauri::command]
pub async fn ai_match_look_nondestructive(
    photo_id: String,
    reference_path: String,
    strength: f32,
    state: State<'_, Arc<AppState>>,
) -> Result<DevelopParams, String> {
    let app_state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let photo = {
            let db = app_state.db.lock().map_err(|e| e.to_string())?;
            db.get_photo(&photo_id)?
                .ok_or_else(|| format!("Photo not found: {photo_id}"))?
        };
        let source = load_cached_preview(&app_state, &photo.id, &photo.path, 640)?;
        let reference = resize_fit(
            &load_image(Path::new(&reference_path)).map_err(|e| e.to_string())?,
            640,
        );
        let matched = match_look_nondestructive(&source, &reference, strength);
        Ok(photo.develop.apply_look_preserving_crop(&matched, 100.0))
    })
    .await
    .map_err(|e| format!("Look match task failed: {e}"))?
}

/// List all trained T-Style Personal Color Learning profiles stored locally in SQLite.
#[tauri::command]
pub fn list_style_profiles(
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<StyleProfileSummary>, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.list_style_profiles()
}

/// Train a 100% local T-Style Ridge Regression color profile from edited catalog photos (<5ms, zero cloud).
#[tauri::command]
pub async fn train_style_profile(
    name: String,
    photo_ids: Vec<String>,
    state: State<'_, Arc<AppState>>,
) -> Result<StyleProfileSummary, String> {
    let app_state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let clean_name = name.trim();
        if clean_name.is_empty() {
            return Err("Tên T-Style Profile không được để trống.".to_string());
        }
        let photos = {
            let db = app_state.db.lock().map_err(|e| e.to_string())?;
            if photo_ids.is_empty() {
                db.list_photos()?
                    .into_iter()
                    .filter(|p| p.edited)
                    .collect::<Vec<_>>()
            } else {
                let mut out = Vec::new();
                for pid in &photo_ids {
                    if let Some(p) = db.get_photo(pid)? {
                        out.push(p);
                    }
                }
                out
            }
        };
        if photos.is_empty() {
            return Err(
                "Cần ít nhất 1 ảnh đã chỉnh sửa (hoặc chọn danh sách ảnh) để huấn luyện T-Style."
                    .to_string(),
            );
        }

        let pairs: Vec<(ImageAnalysis, DevelopParams)> = photos
            .iter()
            .filter_map(|p| {
                let preview = load_cached_preview(&app_state, &p.id, &p.path, 512).ok()?;
                Some((analyze_image(&preview), p.develop.clone()))
            })
            .collect();
        if pairs.is_empty() {
            return Err("Không đọc được ảnh nguồn để phân tích T-Style.".to_string());
        }

        let id = format!("tstyle-{}", Utc::now().timestamp_millis());
        let profile =
            train_personal_style(id, clean_name.to_string(), &pairs, Utc::now().to_rfc3339())?;
        let db = app_state.db.lock().map_err(|e| e.to_string())?;
        db.save_style_profile(&profile)
    })
    .await
    .map_err(|e| format!("Train T-Style failed: {e}"))?
}

/// Apply a trained T-Style profile adaptively to a single photo (preserving crop, heal spots & masks).
#[tauri::command]
pub async fn apply_style_profile(
    profile_id: String,
    photo_id: String,
    strength: f32,
    state: State<'_, Arc<AppState>>,
) -> Result<DevelopParams, String> {
    let app_state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (profile, photo) = {
            let db = app_state.db.lock().map_err(|e| e.to_string())?;
            let prof = db
                .get_style_profile(&profile_id)?
                .ok_or_else(|| format!("T-Style profile not found: {profile_id}"))?;
            let ph = db
                .get_photo(&photo_id)?
                .ok_or_else(|| format!("Photo not found: {photo_id}"))?;
            (prof, ph)
        };
        let preview = load_cached_preview(&app_state, &photo.id, &photo.path, 512)?;
        let analysis = analyze_image(&preview);
        let next = apply_personal_style(&profile, &analysis, &photo.develop, strength);
        Ok(next)
    })
    .await
    .map_err(|e| format!("Apply T-Style failed: {e}"))?
}

/// Batch apply a trained T-Style profile across multiple catalog photos — each photo gets adaptive per-image exposure/WB/tone prediction!
#[tauri::command]
pub async fn apply_style_profile_batch(
    profile_id: String,
    target_photo_ids: Vec<String>,
    strength: f32,
    state: State<'_, Arc<AppState>>,
) -> Result<usize, String> {
    let app_state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (profile, targets) = {
            let db = app_state.db.lock().map_err(|e| e.to_string())?;
            let prof = db
                .get_style_profile(&profile_id)?
                .ok_or_else(|| format!("T-Style profile not found: {profile_id}"))?;
            let list = if target_photo_ids.is_empty() {
                db.list_photos()?
            } else {
                let mut out = Vec::new();
                for pid in &target_photo_ids {
                    if let Some(p) = db.get_photo(pid)? {
                        out.push(p);
                    }
                }
                out
            };
            (prof, list)
        };

        let mut applied = 0usize;
        for photo in targets {
            if let Ok(preview) = load_cached_preview(&app_state, &photo.id, &photo.path, 512) {
                let analysis = analyze_image(&preview);
                let next = apply_personal_style(&profile, &analysis, &photo.develop, strength);
                let db = app_state.db.lock().map_err(|e| e.to_string())?;
                if db.update_develop(&photo.id, &next).is_ok() {
                    applied += 1;
                }
            }
        }
        Ok(applied)
    })
    .await
    .map_err(|e| format!("Batch T-Style failed: {e}"))?
}

#[tauri::command]
pub fn delete_style_profile(
    profile_id: String,
    state: State<'_, Arc<AppState>>,
) -> Result<(), String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.delete_style_profile(&profile_id)
}

#[tauri::command]
pub async fn discover_ai_llm_models(
    endpoint_url: String,
    api_key: String,
) -> Result<LlmDiscoveryResult, String> {
    tauri::async_runtime::spawn_blocking(move || discover_llm_models(&endpoint_url, &api_key))
        .await
        .map_err(|e| format!("LLM discovery failed: {e}"))
}

#[tauri::command]
pub async fn test_ai_llm_bridge(llm_config: LlmConfig) -> Result<LlmTestResult, String> {
    tauri::async_runtime::spawn_blocking(move || test_llm_bridge(&llm_config))
        .await
        .map_err(|e| format!("LLM bridge test failed: {e}"))
}

#[tauri::command]
pub fn create_snapshot(
    photo_id: String,
    name: String,
    params: DevelopParams,
    state: State<'_, Arc<AppState>>,
) -> Result<PhotoSnapshot, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.add_snapshot(&photo_id, &name, &params)
}

#[tauri::command]
pub fn list_snapshots(
    photo_id: String,
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<PhotoSnapshot>, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.list_snapshots(&photo_id)
}

pub(crate) fn export_single_photo_sync(
    state: &AppState,
    photo_id: &str,
    params: &DevelopParams,
    output_path: &str,
    mut options: ExportOptions,
) -> Result<String, String> {
    let photo = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        db.get_photo(photo_id)?
            .ok_or_else(|| format!("Photo not found: {photo_id}"))?
    };
    let destination = Path::new(output_path);
    let ext = destination
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !matches!(
        ext.as_str(),
        "jpg" | "jpeg" | "png" | "tiff" | "tif" | "heif" | "heic" | "avif" | "webp"
    ) {
        return Err("Đuôi tệp xuất ảnh không hợp lệ.".into());
    }
    let disk_path = resolve_disk_path(&photo.path).to_string();
    options.source_path_for_metadata = Some(disk_path.clone());
    let full_f32 = load_image_f32(Path::new(&disk_path), 0, false).map_err(|e| e.to_string())?;
    let processed_f32 = process_image_f32(&full_f32, params).map_err(|e| e.to_string())?;
    export_image_f32(&processed_f32, Path::new(output_path), &options)
        .map_err(|e| e.to_string())?;
    Ok(output_path.to_string())
}

#[tauri::command]
pub async fn export_single_photo(
    photo_id: String,
    params: DevelopParams,
    output_path: String,
    options: ExportOptions,
    state: State<'_, Arc<AppState>>,
) -> Result<String, String> {
    let app_state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        export_single_photo_sync(&app_state, &photo_id, &params, &output_path, options)
    })
    .await
    .map_err(|e| format!("Export task failed: {e}"))?
}

#[tauri::command]
pub async fn batch_export_photos(
    req: BatchExportRequest,
    state: State<'_, Arc<AppState>>,
) -> Result<BatchExportResult, String> {
    let app_state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let photos: Vec<CatalogPhoto> = {
            let db = app_state.db.lock().map_err(|e| e.to_string())?;
            let mut selected = Vec::new();
            for id in &req.photo_ids {
                if let Some(p) = db.get_photo(id)? {
                    selected.push(p);
                }
            }
            selected
        };

        if req.suffix.contains(['/', '\\', ':', '\0']) {
            return Err("Invalid filename suffix".into());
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

        let results: Vec<Result<String, String>> = photos
            .par_iter()
            .map(|photo| {
                let disk_path = resolve_disk_path(&photo.path);
                let full_f32 =
                    load_image_f32(Path::new(disk_path), 0, false).map_err(|e| e.to_string())?;
                let processed_f32 =
                    process_image_f32(&full_f32, &photo.develop).map_err(|e| e.to_string())?;
                let stem = Path::new(&photo.filename)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("photo");
                let suffix = if req.suffix.is_empty() {
                    "_tphoto"
                } else {
                    req.suffix.as_str()
                };
                let out_path = Path::new(&req.output_dir).join(format!("{stem}{suffix}.{ext}"));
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
                let out_path =
                    tphoto_engine::io::export_batch_image(&processed_f32, &out_path, &opts)
                        .map_err(|e| e.to_string())?;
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
        Ok(BatchExportResult {
            succeeded: outputs.len(),
            failed: errors.len(),
            outputs,
            errors,
        })
    })
    .await
    .map_err(|e| format!("Batch export task failed: {e}"))?
}

/// Ensure 320px disk thumbnail exists and return its local path for zero-base64 `asset://` streaming.
#[tauri::command]
pub async fn get_photo_thumbnail_path(
    photo_id: String,
    state: State<'_, Arc<AppState>>,
) -> Result<String, String> {
    let app_state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let photo = {
            let db = app_state.db.lock().map_err(|e| e.to_string())?;
            db.get_photo(&photo_id)?
                .ok_or_else(|| format!("Photo not found: {photo_id}"))?
        };
        let disk_src = Path::new(resolve_disk_path(&photo.path));
        let thumb_path = disk_cache_file(&app_state, "thumbs", &photo_id);
        if !cache_is_fresh(&thumb_path, disk_src) {
            let thumb_img = load_cached_preview(&app_state, &photo_id, &photo.path, 320)?;
            write_cache_jpeg(&thumb_img, &thumb_path, 82);
        }
        Ok(thumb_path.display().to_string())
    })
    .await
    .map_err(|e| format!("Thumbnail task failed: {e}"))?
}

/// Render a full-resolution 1:1 / 2:1 / 4:1 pixel-peeping loupe tile from the original image file.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn get_photo_loupe_tile(
    photo_id: String,
    norm_x: f32,
    norm_y: f32,
    norm_w: f32,
    norm_h: f32,
    max_edge: Option<u32>,
    params: DevelopParams,
    state: State<'_, Arc<AppState>>,
) -> Result<PreviewPayload, String> {
    let app_state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let photo = {
            let db = app_state.db.lock().map_err(|e| e.to_string())?;
            db.get_photo(&photo_id)?
                .ok_or_else(|| format!("Photo not found: {photo_id}"))?
        };
        let disk_src = Path::new(resolve_disk_path(&photo.path));
        let full = load_image(disk_src).map_err(|e| e.to_string())?;
        let mut tile_params = params;
        // Compose requested viewport tile inside the photo's existing crop rectangle
        let cl = tile_params.crop.left.clamp(0.0, 0.98);
        let ct = tile_params.crop.top.clamp(0.0, 0.98);
        let cr = tile_params.crop.right.clamp(cl + 0.02, 1.0);
        let cb = tile_params.crop.bottom.clamp(ct + 0.02, 1.0);
        let cw = cr - cl;
        let ch = cb - ct;
        let nl = (cl + norm_x.clamp(0.0, 0.96) * cw).clamp(0.0, 0.98);
        let nt = (ct + norm_y.clamp(0.0, 0.96) * ch).clamp(0.0, 0.98);
        let nr = (nl + norm_w.clamp(0.02, 1.0) * cw).clamp(nl + 0.02, 1.0);
        let nb = (nt + norm_h.clamp(0.02, 1.0) * ch).clamp(nt + 0.02, 1.0);
        tile_params.crop.left = nl;
        tile_params.crop.top = nt;
        tile_params.crop.right = nr;
        tile_params.crop.bottom = nb;

        let developed = process_image(&full, &tile_params).map_err(|e| e.to_string())?;
        let fitted = resize_fit(&developed, max_edge.unwrap_or(1400).clamp(256, 2400));
        let data_url = encode_jpeg_data_url(&fitted, 94).map_err(|e| e.to_string())?;
        Ok(PreviewPayload {
            photo_id,
            data_url,
            width: fitted.width(),
            height: fitted.height(),
        })
    })
    .await
    .map_err(|e| format!("Loupe tile task failed: {e}"))?
}

/// 2-way Lightroom Classic `.xmp` sidecar sync next to the original photo on disk (`"read"` or `"write"`).
#[tauri::command]
pub fn sync_xmp_sidecar(
    photo_id: String,
    direction: String,
    state: State<'_, Arc<AppState>>,
) -> Result<CatalogPhoto, String> {
    let mut photo = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        db.get_photo(&photo_id)?
            .ok_or_else(|| format!("Photo not found: {photo_id}"))?
    };
    let src_path = PathBuf::from(resolve_disk_path(&photo.path));
    let sidecar_path = src_path.with_extension("xmp");

    if direction.eq_ignore_ascii_case("read") {
        let preset = load_xmp_file(&sidecar_path, "xmp-sidecar")
            .map_err(|e| format!("No readable sidecar at {}: {e}", sidecar_path.display()))?;
        photo.develop = photo
            .develop
            .apply_look_preserving_crop(&preset.params, 100.0);
        photo.edited = true;
        let db = state.db.lock().map_err(|e| e.to_string())?;
        db.update_develop(&photo.id, &photo.develop)?;
        Ok(photo)
    } else {
        let xml = export_xmp_preset(&photo.filename, "T-Photo Sidecar", &photo.develop);
        tphoto_engine::output::write_sidecar(Path::new(&sidecar_path), &xml, "xmp")
            .map_err(|e| e.to_string())?;
        Ok(photo)
    }
}

#[tauri::command]
pub fn create_virtual_copy(
    photo_id: String,
    copy_name: Option<String>,
    state: State<'_, Arc<AppState>>,
) -> Result<CatalogPhoto, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.create_virtual_copy(&photo_id, copy_name.as_deref())
}

#[tauri::command]
pub fn set_photo_stack(
    photo_ids: Vec<String>,
    stack_id: Option<String>,
    state: State<'_, Arc<AppState>>,
) -> Result<(), String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.set_photo_stack(&photo_ids, stack_id.as_deref())
}

#[tauri::command]
pub fn list_collections(state: State<'_, Arc<AppState>>) -> Result<Vec<CatalogCollection>, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.list_collections()
}

#[tauri::command]
pub fn create_collection(
    name: String,
    kind: Option<String>,
    query_json: Option<String>,
    state: State<'_, Arc<AppState>>,
) -> Result<CatalogCollection, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.create_collection(
        &name,
        kind.as_deref().unwrap_or("manual"),
        query_json.as_deref(),
    )
}

#[tauri::command]
pub fn delete_collection(
    collection_id: String,
    state: State<'_, Arc<AppState>>,
) -> Result<(), String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.delete_collection(&collection_id)
}

#[tauri::command]
pub fn add_photos_to_collection(
    collection_id: String,
    photo_ids: Vec<String>,
    state: State<'_, Arc<AppState>>,
) -> Result<usize, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.add_photos_to_collection(&collection_id, &photo_ids)
}

#[tauri::command]
pub fn remove_photo_from_collection(
    collection_id: String,
    photo_id: String,
    state: State<'_, Arc<AppState>>,
) -> Result<(), String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.remove_photo_from_collection(&collection_id, &photo_id)
}

#[tauri::command]
pub fn list_collection_photo_ids(
    collection_id: String,
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<String>, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.list_collection_photo_ids(&collection_id)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiMaskResult {
    pub mask: LocalMask,
    pub used_vision: bool,
    pub face_boxes: Vec<[f32; 4]>,
}

pub(crate) fn ai_generate_mask_sync(
    state: &AppState,
    photo_id: &str,
    kind: &str,
) -> Result<AiMaskResult, String> {
    let photo = state
        .db
        .lock()
        .map_err(|e| e.to_string())?
        .get_photo(photo_id)?
        .ok_or_else(|| format!("Photo not found: {photo_id}"))?;
    let preview = load_cached_preview(state, photo_id, &photo.path, 640)?;
    let cropped = tphoto_engine::apply_geometry(&preview, &photo.develop.crop)
        .unwrap_or_else(|_| (*preview).clone());

    let k = kind.to_ascii_lowercase();
    let id = format!("ai-mask-{}", Utc::now().timestamp_millis());
    let mut face_boxes = Vec::new();
    let (shape, name, used_vision) = match k.as_str() {
        "person" => {
            let (s, uv) = generate_vision_raster_mask(&cropped, true, false, 320);
            (s, "AI Person (ANE)".to_string(), uv)
        }
        "background" => {
            let (s, uv) = generate_vision_raster_mask(&cropped, false, true, 320);
            (s, "AI Background (ANE)".to_string(), uv)
        }
        "face_skin" | "face_eyes" | "face_lips" | "face_teeth" => {
            let analysis = analyze_faces_and_parts(&cropped, 512);
            face_boxes = analysis.face_boxes;
            let picked = match k.as_str() {
                "face_skin" => (analysis.skin_mask, "AI Face Skin"),
                "face_eyes" => (analysis.eyes_mask, "AI Eyes / Iris"),
                "face_lips" => (analysis.lips_mask, "AI Lips"),
                _ => (analysis.teeth_mask, "AI Teeth"),
            };
            if let Some(s) = picked.0 {
                (s, picked.1.to_string(), true)
            } else {
                let (s, uv) = generate_vision_raster_mask(&cropped, true, false, 320);
                (s, format!("{} (Subject fallback)", picked.1), uv)
            }
        }
        _ => {
            let (s, uv) = generate_vision_raster_mask(&cropped, false, false, 320);
            (s, "AI Subject (ANE)".to_string(), uv)
        }
    };

    let mask = LocalMask {
        id,
        name,
        enabled: true,
        inverted: false,
        opacity: 100.0,
        combine_op: MaskCombineOp::Add,
        shape,
        ..LocalMask::default()
    };

    Ok(AiMaskResult {
        mask,
        used_vision,
        face_boxes,
    })
}

/// Generate a crisp Apple Vision ANE + Guided-Filter raster mask (Subject / Person / Background / Face Parts).
#[tauri::command]
pub async fn ai_generate_mask(
    photo_id: String,
    kind: String,
    state: State<'_, Arc<AppState>>,
) -> Result<AiMaskResult, String> {
    let app_state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        ai_generate_mask_sync(&app_state, &photo_id, &kind)
    })
    .await
    .map_err(|e| format!("AI mask task failed: {e}"))?
}

/// 1-click AI Horizon Straighten + Attention-Saliency Rule-of-Thirds Smart Crop via Apple Vision ANE.
#[tauri::command]
pub async fn ai_auto_straighten_and_crop(
    photo_id: String,
    state: State<'_, Arc<AppState>>,
) -> Result<AutoGeometrySuggestion, String> {
    let app_state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let photo = app_state
            .db
            .lock()
            .map_err(|e| e.to_string())?
            .get_photo(&photo_id)?
            .ok_or_else(|| format!("Photo not found: {photo_id}"))?;
        let preview = load_cached_preview(&app_state, &photo_id, &photo.path, 640)?;
        Ok(detect_horizon_and_smart_crop(&preview))
    })
    .await
    .map_err(|e| format!("Auto straighten task failed: {e}"))?
}

/// Detect faces, anatomical masks, eye sharpness, and blink status via Apple Vision ANE.
#[tauri::command]
pub async fn ai_analyze_portrait_faces(
    photo_id: String,
    state: State<'_, Arc<AppState>>,
) -> Result<FaceStudioAnalysis, String> {
    let app_state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let photo = app_state
            .db
            .lock()
            .map_err(|e| e.to_string())?
            .get_photo(&photo_id)?
            .ok_or_else(|| format!("Photo not found: {photo_id}"))?;
        let preview = load_cached_preview(&app_state, &photo_id, &photo.path, 640)?;
        let cropped = tphoto_engine::apply_geometry(&preview, &photo.develop.crop)
            .unwrap_or_else(|_| (*preview).clone());
        Ok(analyze_faces_and_parts(&cropped, 512))
    })
    .await
    .map_err(|e| format!("Face analysis task failed: {e}"))?
}

pub(crate) fn ai_remove_object_brush_sync(
    state: &AppState,
    photo_id: &str,
    strokes: &[BrushStroke],
    in_place: bool,
) -> Result<CatalogPhoto, String> {
    if strokes.is_empty() {
        return Err("Paint over an object before running AI Object Removal.".to_string());
    }
    let photo = state
        .db
        .lock()
        .map_err(|e| e.to_string())?
        .get_photo(photo_id)?
        .ok_or_else(|| format!("Photo not found: {photo_id}"))?;
    let disk_src = Path::new(resolve_disk_path(&photo.path));
    let full = load_image(disk_src).map_err(|e| e.to_string())?;
    let mut working =
        tphoto_engine::apply_geometry(&full, &photo.develop.crop).unwrap_or_else(|_| full.clone());

    let w = working.width();
    let h = working.height();
    let aspect = w as f32 / h.max(1) as f32;

    let (mut min_nx, mut max_nx) = (1.0f32, 0.0f32);
    let (mut min_ny, mut max_ny) = (1.0f32, 0.0f32);
    let mut any_painted = false;
    for st in strokes {
        let rx = (st.radius / aspect.max(0.25)) * 1.35;
        let ry = st.radius * 1.35;
        for &[px, py] in &st.points {
            min_nx = min_nx.min((px - rx).clamp(0.0, 1.0));
            max_nx = max_nx.max((px + rx).clamp(0.0, 1.0));
            min_ny = min_ny.min((py - ry).clamp(0.0, 1.0));
            max_ny = max_ny.max((py + ry).clamp(0.0, 1.0));
            any_painted = true;
        }
    }
    if !any_painted || max_nx <= min_nx || max_ny <= min_ny {
        return Err("Brush mask is empty.".to_string());
    }

    let pad_x = ((max_nx - min_nx) * 1.25).max(0.18);
    let pad_y = ((max_ny - min_ny) * 1.25).max(0.18);
    let rx0 =
        (((min_nx - pad_x).clamp(0.0, 1.0) * w as f32).floor() as u32).min(w.saturating_sub(1));
    let ry0 =
        (((min_ny - pad_y).clamp(0.0, 1.0) * h as f32).floor() as u32).min(h.saturating_sub(1));
    let rx1 = (((max_nx + pad_x).clamp(0.0, 1.0) * w as f32).ceil() as u32).clamp(rx0 + 1, w);
    let ry1 = (((max_ny + pad_y).clamp(0.0, 1.0) * h as f32).ceil() as u32).clamp(ry0 + 1, h);
    let rw = rx1 - rx0;
    let rh = ry1 - ry0;

    let roi_img = image::imageops::crop_imm(&working, rx0, ry0, rw, rh).to_image();
    let work_roi = resize_fit(&roi_img, 896);
    let ww = work_roi.width();
    let wh = work_roi.height();

    let mut roi_mask = vec![0u8; (ww as usize) * (wh as usize)];
    for st in strokes {
        if st.points.is_empty() {
            continue;
        }
        let rad = st.radius.clamp(0.004, 0.25);
        for y in 0..wh {
            let ny =
                (ry0 as f32 + (y as f32 + 0.5) * (rh as f32 / wh.max(1) as f32)) / h.max(1) as f32;
            for x in 0..ww {
                let nx = (rx0 as f32 + (x as f32 + 0.5) * (rw as f32 / ww.max(1) as f32))
                    / w.max(1) as f32;
                let mut min_d = f32::MAX;
                if st.points.len() == 1 {
                    let dx = (nx - st.points[0][0]) * aspect;
                    let dy = ny - st.points[0][1];
                    min_d = (dx * dx + dy * dy).sqrt();
                } else {
                    for seg in st.points.windows(2) {
                        let ax = seg[0][0] * aspect;
                        let ay = seg[0][1];
                        let bx = seg[1][0] * aspect;
                        let by = seg[1][1];
                        let px = nx * aspect;
                        let py = ny;
                        let abx = bx - ax;
                        let aby = by - ay;
                        let len2 = (abx * abx + aby * aby).max(1e-8);
                        let t = (((px - ax) * abx + (py - ay) * aby) / len2).clamp(0.0, 1.0);
                        let dx = px - (ax + abx * t);
                        let dy = py - (ay + aby * t);
                        min_d = min_d.min((dx * dx + dy * dy).sqrt());
                    }
                }
                if min_d <= rad * 1.05 {
                    let norm = min_d / rad.max(1e-4);
                    let v = if norm <= 0.85 {
                        255u8
                    } else {
                        ((1.0 - (norm - 0.85) / 0.20).clamp(0.0, 1.0) * 255.0).round() as u8
                    };
                    let slot = &mut roi_mask[(y * ww + x) as usize];
                    if v > *slot {
                        *slot = v;
                    }
                }
            }
        }
    }

    let inpainted_small = inpaint_object_removal(&work_roi, &roi_mask);
    let inpainted_roi = if ww != rw || wh != rh {
        image::imageops::resize(
            &inpainted_small,
            rw,
            rh,
            image::imageops::FilterType::CatmullRom,
        )
    } else {
        inpainted_small
    };

    for y in 0..rh {
        let sy = ((y as f32 / rh.max(1) as f32) * (wh.saturating_sub(1)) as f32)
            .round()
            .clamp(0.0, (wh.saturating_sub(1)) as f32) as u32;
        for x in 0..rw {
            let sx = ((x as f32 / rw.max(1) as f32) * (ww.saturating_sub(1)) as f32)
                .round()
                .clamp(0.0, (ww.saturating_sub(1)) as f32) as u32;
            let a = roi_mask[(sy * ww + sx) as usize] as f32 / 255.0;
            if a <= 0.01 {
                continue;
            }
            let orig = working.get_pixel(rx0 + x, ry0 + y).0;
            let fill = inpainted_roi.get_pixel(x, y).0;
            let blend = |o: u8, f: u8| -> u8 {
                (o as f32 * (1.0 - a) + f as f32 * a)
                    .round()
                    .clamp(0.0, 255.0) as u8
            };
            working.put_pixel(
                rx0 + x,
                ry0 + y,
                image::Rgb([
                    blend(orig[0], fill[0]),
                    blend(orig[1], fill[1]),
                    blend(orig[2], fill[2]),
                ]),
            );
        }
    }

    let deriv_dir = state.data_dir.join("derivatives");
    let _ = fs::create_dir_all(&deriv_dir);
    let stem = Path::new(&photo.filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("photo");
    let out_path = deriv_dir.join(format!(
        "{stem}_clean_{}.png",
        Utc::now().timestamp_millis()
    ));
    tphoto_engine::output::atomic_output(&out_path, |tmp| {
        working.save_with_format(tmp, image::ImageFormat::Png)
    })
    .map_err(|e| e.to_string())?;

    if in_place {
        let mut preserved = photo.develop.clone();
        preserved.crop = Default::default();
        let new_path_str = out_path.display().to_string();
        {
            let db = state.db.lock().map_err(|e| e.to_string())?;
            let orig_key = format!("orig_path:{}", photo.id);
            if db.get_meta(&orig_key)?.is_none() {
                let _ = db.set_meta(&orig_key, &photo.path);
            }
            db.update_photo_path(&photo.id, &new_path_str, w, h)?;
            db.update_develop(&photo.id, &preserved)?;
        }
        if let Ok(mut cache) = state.preview_cache.lock() {
            cache.remove_matching(&photo.id);
        }
        let _ = fs::remove_file(disk_cache_file(state, "thumbs", &photo.id));
        let _ = fs::remove_file(disk_cache_file(state, "previews", &photo.id));
        let updated = state
            .db
            .lock()
            .map_err(|e| e.to_string())?
            .get_photo(&photo.id)?
            .ok_or_else(|| "Failed to reload updated photo".to_string())?;
        return Ok(updated);
    }

    let mut imported = import_single_path(state, &out_path)?;
    let mut preserved = photo.develop.clone();
    preserved.crop = Default::default();
    imported.develop = preserved.clone();
    imported.edited = true;
    {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        let _ = db.update_develop(&imported.id, &preserved);
    }
    Ok(imported)
}

/// 3-Level Multi-Scale Pyramid PatchMatch + Harmonic Poisson Seamless AI Object Removal (async worker thread).
#[tauri::command]
pub async fn ai_remove_object_brush(
    photo_id: String,
    strokes: Vec<BrushStroke>,
    in_place: Option<bool>,
    state: State<'_, Arc<AppState>>,
) -> Result<CatalogPhoto, String> {
    let app_state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        ai_remove_object_brush_sync(&app_state, &photo_id, &strokes, in_place.unwrap_or(true))
    })
    .await
    .map_err(|e| format!("Object removal task failed: {e}"))?
}

pub(crate) fn restore_photo_original_source_sync(
    state: &AppState,
    photo_id: &str,
) -> Result<CatalogPhoto, String> {
    let orig_path = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        db.get_meta(&format!("orig_path:{photo_id}"))?
    }
    .ok_or_else(|| "Ảnh này chưa có bản sao gốc trước khi xoá vật thể.".to_string())?;

    let disk = Path::new(resolve_disk_path(&orig_path));
    if !disk.exists() {
        return Err(format!("Không tìm thấy file gốc: {orig_path}"));
    }
    let (w, h) = probe_image_dimensions(disk).unwrap_or((1200, 800));
    {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        db.update_photo_path(photo_id, &orig_path, w, h)?;
    }
    if let Ok(mut cache) = state.preview_cache.lock() {
        cache.remove_matching(photo_id);
    }
    let _ = fs::remove_file(disk_cache_file(state, "thumbs", photo_id));
    let _ = fs::remove_file(disk_cache_file(state, "previews", photo_id));
    state
        .db
        .lock()
        .map_err(|e| e.to_string())?
        .get_photo(photo_id)?
        .ok_or_else(|| "Photo not found".to_string())
}

/// Restore a photo's original untouched file path after in-place AI Object Removal.
#[tauri::command]
pub async fn restore_photo_original_source(
    photo_id: String,
    state: State<'_, Arc<AppState>>,
) -> Result<CatalogPhoto, String> {
    let app_state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        restore_photo_original_source_sync(&app_state, &photo_id)
    })
    .await
    .map_err(|e| format!("Restore original task failed: {e}"))?
}

/// 1-click Batch Sync Portrait across selected photos — automatically re-detecting each photo's face boxes via Apple Vision ANE!
#[tauri::command]
pub async fn ai_sync_portrait_batch(
    source_portrait: PortraitParams,
    target_photo_ids: Vec<String>,
    state: State<'_, Arc<AppState>>,
) -> Result<usize, String> {
    let app_state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut updated = 0usize;
        for pid in target_photo_ids {
            let photo_opt = app_state
                .db
                .lock()
                .map_err(|e| e.to_string())?
                .get_photo(&pid)?;
            let Some(mut photo) = photo_opt else {
                continue;
            };
            let mut next_portrait = source_portrait.clone();
            if let Ok(preview) = load_cached_preview(&app_state, &pid, &photo.path, 512) {
                let analysis = analyze_faces_and_parts(&preview, 384);
                next_portrait.face_boxes = analysis.face_boxes;
            } else {
                next_portrait.face_boxes.clear();
            }
            photo.develop.portrait = next_portrait;
            app_state
                .db
                .lock()
                .map_err(|e| e.to_string())?
                .update_develop(&pid, &photo.develop)?;
            updated += 1;
        }
        Ok(updated)
    })
    .await
    .map_err(|e| format!("Batch portrait sync failed: {e}"))?
}

/// Inspect Local Apple Silicon AI Models & `< 1.5 GB` Unified Memory RAM Budget.
#[tauri::command]
pub fn get_local_ai_models_status(
    state: State<'_, Arc<AppState>>,
) -> Result<LocalAiMemoryStatus, String> {
    let mgr = state.ai_models.lock().map_err(|e| e.to_string())?;
    Ok(mgr.status())
}

#[tauri::command]
pub fn acquire_local_ai_model(
    model_id: String,
    state: State<'_, Arc<AppState>>,
) -> Result<LocalAiMemoryStatus, String> {
    let mut mgr = state.ai_models.lock().map_err(|e| e.to_string())?;
    let _ = mgr.acquire_model(&model_id)?;
    Ok(mgr.status())
}

#[tauri::command]
pub fn unload_local_ai_models(
    state: State<'_, Arc<AppState>>,
) -> Result<LocalAiMemoryStatus, String> {
    let mut mgr = state.ai_models.lock().map_err(|e| e.to_string())?;
    mgr.unload_optional_models();
    Ok(mgr.status())
}

#[tauri::command]
pub fn get_mcp_hub_info(state: State<'_, Arc<AppState>>) -> Result<McpHubInfo, String> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(home) = std::env::var("HOME") {
        candidates.push(PathBuf::from(home).join(".cargo/bin/t-photo-mcp"));
    }
    if let Ok(user) = std::env::var("USER") {
        candidates.push(
            PathBuf::from("/Users")
                .join(user)
                .join(".cargo/bin/t-photo-mcp"),
        );
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("t-photo-mcp"));
        }
    }
    candidates.push(PathBuf::from(
        "/Applications/T-Photo.app/Contents/MacOS/t-photo-mcp",
    ));

    let mcp_binary_path = candidates
        .iter()
        .find(|p| p.exists())
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "/Applications/T-Photo.app/Contents/MacOS/t-photo-mcp".to_string());

    let config = json!({
        "mcpServers": {
            "t-photo": {
                "command": mcp_binary_path,
                "args": []
            }
        }
    });
    let mcp_config_json =
        serde_json::to_string_pretty(&config).unwrap_or_else(|_| "{}".to_string());
    let logs = state
        .db
        .lock()
        .map_err(|e| e.to_string())?
        .list_mcp_logs(30)?;

    Ok(McpHubInfo {
        bridge_url: format!("http://{BRIDGE_ADDR}"),
        mcp_binary_path,
        mcp_config_json,
        tools: tphoto_mcp::tools::tool_definitions(),
        logs,
    })
}

#[tauri::command]
pub async fn get_muse_remote_mcp_status(
    state: State<'_, Arc<AppState>>,
) -> Result<tphoto_mcp::remote_mcp::MuseRemoteMcpStatus, String> {
    let muse = Arc::clone(&state.muse_remote_mcp);
    tauri::async_runtime::spawn_blocking(move || Ok(muse.status()))
        .await
        .map_err(|e| format!("Muse status task failed: {e}"))?
}

#[tauri::command]
pub async fn update_muse_remote_mcp_config(
    enabled: Option<bool>,
    permission: Option<String>,
    port: Option<u16>,
    state: State<'_, Arc<AppState>>,
) -> Result<tphoto_mcp::remote_mcp::MuseRemoteMcpStatus, String> {
    let muse = Arc::clone(&state.muse_remote_mcp);
    tauri::async_runtime::spawn_blocking(move || {
        muse.update_config(enabled, permission.as_deref(), port)
    })
    .await
    .map_err(|e| format!("Muse config task failed: {e}"))?
}

#[tauri::command]
pub fn reveal_muse_remote_mcp_token(
    state: State<'_, Arc<AppState>>,
) -> Result<tphoto_mcp::remote_mcp::MuseRemoteMcpTokenResult, String> {
    state.muse_remote_mcp.reveal_token()
}

#[tauri::command]
pub fn rotate_muse_remote_mcp_token(
    state: State<'_, Arc<AppState>>,
) -> Result<tphoto_mcp::remote_mcp::MuseRemoteMcpTokenResult, String> {
    state.muse_remote_mcp.rotate_token()
}

#[tauri::command]
pub fn get_app_setting(
    key: String,
    state: State<'_, Arc<AppState>>,
) -> Result<Option<String>, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.get_meta(&key)
}

#[tauri::command]
pub fn set_app_setting(
    key: String,
    value: String,
    state: State<'_, Arc<AppState>>,
) -> Result<(), String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    db.set_meta(&key, &value)
}

#[tauri::command]
pub fn sync_appearance_across_windows(
    app: AppHandle,
    theme: String,
    glass_level: f32,
) -> Result<(), String> {
    let native_theme = if theme.eq_ignore_ascii_case("light") {
        tauri::Theme::Light
    } else {
        tauri::Theme::Dark
    };
    for label in ["main", "tray-popover"] {
        if let Some(win) = app.get_webview_window(label) {
            let _ = win.set_theme(Some(native_theme));
        }
    }
    let _ = app.emit(
        "studio-appearance-changed",
        json!({ "theme": theme, "glassLevel": glass_level }),
    );
    Ok(())
}

#[tauri::command]
pub fn open_main_window(app: AppHandle) -> Result<(), String> {
    if let Some(pop) = app.get_webview_window("tray-popover") {
        let _ = pop.hide();
    }
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
    Ok(())
}

#[tauri::command]
pub fn trigger_quick_action_from_popover(app: AppHandle, action: String) -> Result<(), String> {
    open_main_window(app.clone())?;
    let _ = app.emit("popover-quick-action", json!({ "action": action }));
    Ok(())
}

/// Mandatory direct 1-click Quit command for T-Photo Menu Bar Popover (`super-ui` Section 2.1).
#[tauri::command]
pub fn quit_app(app: AppHandle) {
    app.exit(0);
}

/// Seed the 4 built-in photorealistic studio sample photos on first launch so Trí can test presets immediately.
pub fn seed_samples_if_empty(app: &AppHandle, state: &AppState) {
    let is_empty = state
        .db
        .lock()
        .ok()
        .and_then(|db| db.list_photos().ok())
        .map(|v| v.is_empty())
        .unwrap_or(false);
    if !is_empty {
        return;
    }

    let mut sample_dirs: Vec<PathBuf> = Vec::new();
    if let Ok(res_dir) = app.path().resource_dir() {
        sample_dirs.push(res_dir.join("resources/samples"));
        sample_dirs.push(res_dir.join("samples"));
    }
    // Dev fallback
    if let Ok(cwd) = std::env::current_dir() {
        sample_dirs.push(cwd.join("src-tauri/resources/samples"));
        sample_dirs.push(cwd.join("resources/samples"));
    }

    for dir in sample_dirs {
        if !dir.exists() {
            continue;
        }
        if let Ok(entries) = fs::read_dir(&dir) {
            let mut files: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file() && is_supported_photo_path(p))
                .collect();
            files.sort();
            if !files.is_empty() {
                // Reverse import order so 01_dalat_sunrise.jpg has the newest timestamp and opens first
                for f in files.iter().rev() {
                    let _ = import_single_path(state, f);
                    std::thread::sleep(std::time::Duration::from_millis(2));
                }
                return;
            }
        }
    }
}
