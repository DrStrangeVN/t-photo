// language: Rust, file: src-tauri/src/commands.rs, target: macOS aarch64
use crate::bridge::BRIDGE_ADDR;
use crate::catalog_db::{
    resolve_disk_path, CatalogCollection, CatalogPhoto, McpLogEntry, PhotoSnapshot,
};
use crate::AppState;
use chrono::Utc;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};
use tphoto_ai::{
    direct_photo_edit, discover_llm_models, test_llm_bridge, AiEditSuggestion, LlmConfig,
    LlmDiscoveryResult, LlmTestResult,
};
use tphoto_engine::{
    analyze_image, builtin_luts, color_match_lab, compute_auto_enhance, encode_jpeg_data_url,
    export_image, export_image_f32, is_supported_photo_path, load_image, load_image_f32,
    probe_image_dimensions, process_image, process_image_f32, read_exif, resize_fit, resolve_lut,
    BuiltinLutInfo, DevelopParams, ExportColorSpace, ExportFormat, ExportOptions, ImageAnalysis,
    Lut3D,
};
use tphoto_plugins::{
    apply_any_plugin, list_all_plugins, save_user_plugin, PluginApplyResult, PluginInfo,
    UserPluginManifest,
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
    let Ok(cm) = fs::metadata(cache_path).and_then(|m| m.modified()) else {
        return false;
    };
    let Ok(sm) = fs::metadata(src_path).and_then(|m| m.modified()) else {
        return cache_path.exists();
    };
    cm >= sm
}

fn write_cache_jpeg(img: &image::RgbImage, path: &Path, quality: u8) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(mut file) = fs::File::create(path) {
        let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut file, quality);
        let _ = enc.encode(
            img.as_raw(),
            img.width(),
            img.height(),
            image::ExtendedColorType::Rgb8,
        );
    }
}

/// Shared 2-level LRU RAM + persistent Disk Pyramid cache (320px thumb + 2048px preview).
pub fn load_cached_preview(
    state: &AppState,
    photo_id: &str,
    path: &str,
    max_edge: u32,
) -> Result<image::RgbImage, String> {
    let disk_src = Path::new(resolve_disk_path(path));
    // Fast path for grid thumbnails (<= 360px): serve straight from 320px disk thumb without decoding full RAW!
    if max_edge <= 360 {
        let thumb_path = disk_cache_file(state, "thumbs", photo_id);
        if cache_is_fresh(&thumb_path, disk_src) {
            if let Ok(dyn_img) = image::open(&thumb_path) {
                return Ok(resize_fit(&dyn_img.to_rgb8(), max_edge));
            }
        }
    }

    let cached = state
        .preview_cache
        .lock()
        .ok()
        .and_then(|mut c| c.get(photo_id));
    let base = if let Some(img) = cached {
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
        if let Ok(mut cache) = state.preview_cache.lock() {
            cache.insert(photo_id.to_string(), working.clone());
        }
        working
    };
    Ok(resize_fit(&base, max_edge))
}

fn import_single_path(state: &AppState, path: &Path) -> Result<CatalogPhoto, String> {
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
        if path.is_dir() {
            collect_photos_recursive(&path, out, depth + 1);
        } else if path.is_file() && is_supported_photo_path(&path) {
            out.push(path);
        }
    }
}

#[tauri::command]
pub fn import_photos(
    paths: Vec<String>,
    state: State<'_, Arc<AppState>>,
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
        if let Ok(photo) = import_single_path(&state, &path) {
            imported.push(photo);
        }
    }
    Ok(imported)
}

#[tauri::command]
pub fn get_photo_preview(
    photo_id: String,
    max_edge: Option<u32>,
    state: State<'_, Arc<AppState>>,
) -> Result<PreviewPayload, String> {
    let target_edge = max_edge.unwrap_or(1600).clamp(160, 2600);
    let photo_path = {
        let cached = state
            .preview_cache
            .lock()
            .ok()
            .and_then(|mut c| c.get(&photo_id));
        if let Some(img) = cached {
            let resized = resize_fit(&img, target_edge);
            let quality = if target_edge <= 480 { 82 } else { 91 };
            let data_url = encode_jpeg_data_url(&resized, quality).map_err(|e| e.to_string())?;
            return Ok(PreviewPayload {
                photo_id,
                data_url,
                width: resized.width(),
                height: resized.height(),
            });
        }
        let db = state.db.lock().map_err(|e| e.to_string())?;
        db.get_photo(&photo_id)?
            .ok_or_else(|| format!("Photo not found: {photo_id}"))?
            .path
    };

    let resized = load_cached_preview(&state, &photo_id, &photo_path, target_edge)?;
    let quality = if target_edge <= 480 { 82 } else { 91 };
    let data_url = encode_jpeg_data_url(&resized, quality).map_err(|e| e.to_string())?;
    Ok(PreviewPayload {
        photo_id,
        data_url,
        width: resized.width(),
        height: resized.height(),
    })
}

#[tauri::command]
pub fn render_processed_preview(
    photo_id: String,
    params: DevelopParams,
    max_edge: Option<u32>,
    state: State<'_, Arc<AppState>>,
) -> Result<PreviewPayload, String> {
    let photo = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        db.get_photo(&photo_id)?
            .ok_or_else(|| format!("Photo not found: {photo_id}"))?
    };
    let working = load_cached_preview(
        &state,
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
pub fn analyze_catalog_photo(
    photo_id: String,
    params: Option<DevelopParams>,
    state: State<'_, Arc<AppState>>,
) -> Result<ImageAnalysis, String> {
    let photo = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        db.get_photo(&photo_id)?
            .ok_or_else(|| format!("Photo not found: {photo_id}"))?
    };
    let sample = load_cached_preview(&state, &photo_id, &photo.path, 720)?;
    let target = if let Some(p) = params {
        process_image(&sample, &p).map_err(|e| e.to_string())?
    } else {
        sample
    };
    Ok(analyze_image(&target))
}

#[tauri::command]
pub fn compute_photo_auto_enhance(
    photo_id: String,
    state: State<'_, Arc<AppState>>,
) -> Result<DevelopParams, String> {
    let photo = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        db.get_photo(&photo_id)?
            .ok_or_else(|| format!("Photo not found: {photo_id}"))?
    };
    let sample = load_cached_preview(&state, &photo_id, &photo.path, 720)?;
    let analysis = analyze_image(&sample);
    let mut auto = compute_auto_enhance(&analysis);
    auto.crop = photo.develop.crop;
    Ok(auto)
}

#[tauri::command]
pub fn list_all_presets(state: State<'_, Arc<AppState>>) -> Result<Vec<PhotoPreset>, String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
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
pub fn list_local_luts() -> Vec<LocalLutFile> {
    scan_local_luts_only().0
}

#[tauri::command]
pub fn scan_and_import_local_adobe(
    import_into_catalog: bool,
    state: State<'_, Arc<AppState>>,
) -> Result<LocalAdobeScanResult, String> {
    let scan = scan_local_adobe_assets(1200);
    if import_into_catalog {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        let _ = db.save_user_presets_batch(&scan.presets);
        let _ = db.set_meta("adobe_auto_imported", "1");
    }
    Ok(scan)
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
    if let Some(parent) = Path::new(&output_path).parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }
    fs::write(&output_path, xmp).map_err(|e| e.to_string())?;
    Ok(output_path)
}

#[tauri::command]
pub fn list_builtin_luts() -> Vec<BuiltinLutInfo> {
    builtin_luts()
}

#[tauri::command]
pub fn load_lut_texture(lut_id: String) -> Result<LutTexturePayload, String> {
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
}

#[tauri::command]
pub fn export_grade_as_cube_lut(
    output_path: String,
    title: String,
    params: DevelopParams,
    size: Option<usize>,
) -> Result<String, String> {
    let lut = Lut3D::bake_from_params(&params, title, size.unwrap_or(33));
    let text = lut.to_cube_string();
    if let Some(parent) = Path::new(&output_path).parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }
    fs::write(&output_path, text).map_err(|e| e.to_string())?;
    Ok(output_path)
}

#[tauri::command]
pub fn list_plugins() -> Vec<PluginInfo> {
    list_all_plugins()
}

#[tauri::command]
pub fn run_plugin(
    photo_id: String,
    plugin_id: String,
    base_params: DevelopParams,
    intensity: f32,
    state: State<'_, Arc<AppState>>,
) -> Result<PluginApplyResult, String> {
    let photo_path = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        db.get_photo(&photo_id)?.map(|p| p.path)
    };
    let img_opt = photo_path
        .as_deref()
        .and_then(|p| load_cached_preview(&state, &photo_id, p, 720).ok());
    apply_any_plugin(&plugin_id, &base_params, img_opt.as_ref(), intensity)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn run_color_match_export(
    photo_id: String,
    reference_path: String,
    strength: f32,
    state: State<'_, Arc<AppState>>,
) -> Result<CatalogPhoto, String> {
    let photo = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        db.get_photo(&photo_id)?
            .ok_or_else(|| format!("Photo not found: {photo_id}"))?
    };
    let target = load_image(Path::new(&photo.path)).map_err(|e| e.to_string())?;
    let reference = load_image(Path::new(&reference_path)).map_err(|e| e.to_string())?;
    let matched = color_match_lab(&target, &reference, strength).map_err(|e| e.to_string())?;

    let out_dir = state.data_dir.join("color-matched");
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
    import_single_path(&state, &out_path)
}

#[tauri::command]
pub fn install_custom_plugin(manifest: UserPluginManifest) -> Result<String, String> {
    let p = save_user_plugin(&manifest).map_err(|e| e.to_string())?;
    Ok(p.display().to_string())
}

#[tauri::command]
pub fn ai_direct_photo(
    photo_id: Option<String>,
    prompt: String,
    base_params: DevelopParams,
    llm_config: Option<LlmConfig>,
    state: State<'_, Arc<AppState>>,
) -> Result<AiEditSuggestion, String> {
    let analysis = if let Some(pid) = photo_id {
        let photo = {
            let db = state.db.lock().map_err(|e| e.to_string())?;
            db.get_photo(&pid)?
        };
        photo
            .and_then(|p| load_cached_preview(&state, &p.id, &p.path, 640).ok())
            .map(|i| analyze_image(&i))
    } else {
        None
    };

    Ok(direct_photo_edit(
        &prompt,
        &base_params,
        analysis.as_ref(),
        llm_config.as_ref(),
    ))
}

#[tauri::command]
pub fn discover_ai_llm_models(endpoint_url: String, api_key: String) -> LlmDiscoveryResult {
    discover_llm_models(&endpoint_url, &api_key)
}

#[tauri::command]
pub fn test_ai_llm_bridge(llm_config: LlmConfig) -> LlmTestResult {
    test_llm_bridge(&llm_config)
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

#[tauri::command]
pub fn export_single_photo(
    photo_id: String,
    params: DevelopParams,
    output_path: String,
    mut options: ExportOptions,
    state: State<'_, Arc<AppState>>,
) -> Result<String, String> {
    let photo = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        db.get_photo(&photo_id)?
            .ok_or_else(|| format!("Photo not found: {photo_id}"))?
    };
    let disk_path = resolve_disk_path(&photo.path).to_string();
    if options.source_path_for_metadata.is_none() {
        options.source_path_for_metadata = Some(disk_path.clone());
    }
    let full_f32 = load_image_f32(Path::new(&disk_path), 0, false).map_err(|e| e.to_string())?;
    let processed_f32 = process_image_f32(&full_f32, &params).map_err(|e| e.to_string())?;
    export_image_f32(&processed_f32, Path::new(&output_path), &options)
        .map_err(|e| e.to_string())?;
    Ok(output_path)
}

#[tauri::command]
pub fn batch_export_photos(
    req: BatchExportRequest,
    state: State<'_, Arc<AppState>>,
) -> Result<BatchExportResult, String> {
    let photos: Vec<CatalogPhoto> = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        let mut selected = Vec::new();
        for id in &req.photo_ids {
            if let Some(p) = db.get_photo(id)? {
                selected.push(p);
            }
        }
        selected
    };

    fs::create_dir_all(&req.output_dir).map_err(|e| e.to_string())?;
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
            export_image_f32(&processed_f32, &out_path, &opts).map_err(|e| e.to_string())?;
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
}

/// Ensure 320px disk thumbnail exists and return its local path for zero-base64 `asset://` streaming.
#[tauri::command]
pub fn get_photo_thumbnail_path(
    photo_id: String,
    state: State<'_, Arc<AppState>>,
) -> Result<String, String> {
    let photo = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
        db.get_photo(&photo_id)?
            .ok_or_else(|| format!("Photo not found: {photo_id}"))?
    };
    let disk_src = Path::new(resolve_disk_path(&photo.path));
    let thumb_path = disk_cache_file(&state, "thumbs", &photo_id);
    if !cache_is_fresh(&thumb_path, disk_src) {
        let thumb_img = load_cached_preview(&state, &photo_id, &photo.path, 320)?;
        write_cache_jpeg(&thumb_img, &thumb_path, 82);
    }
    Ok(thumb_path.display().to_string())
}

/// Render a full-resolution 1:1 / 2:1 / 4:1 pixel-peeping loupe tile from the original image file.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn get_photo_loupe_tile(
    photo_id: String,
    norm_x: f32,
    norm_y: f32,
    norm_w: f32,
    norm_h: f32,
    max_edge: Option<u32>,
    params: DevelopParams,
    state: State<'_, Arc<AppState>>,
) -> Result<PreviewPayload, String> {
    let photo = {
        let db = state.db.lock().map_err(|e| e.to_string())?;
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
        fs::write(&sidecar_path, xml).map_err(|e| e.to_string())?;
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
