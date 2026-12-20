// language: Rust, file: src-tauri/src/lib.rs, target: macOS aarch64
#![cfg_attr(test, allow(clippy::expect_used, clippy::unwrap_used))]

mod batch_pipeline;
mod bridge;
mod catalog_db;
mod commands;
mod documents;

use catalog_db::CatalogDb;
use image::RgbImage;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{atomic::AtomicBool, Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::image::Image;
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Manager, PhysicalPosition, WindowEvent};
use tphoto_ai::LocalAiModelManager;

/// Zero-copy `Arc<RgbImage>` bounded LRU cache with both entry-count and RAM byte-budget limits.
pub struct LruPreviewCache {
    capacity: usize,
    max_bytes: usize,
    current_bytes: usize,
    tick: u64,
    entries: HashMap<String, (u64, usize, Arc<RgbImage>)>,
}

impl LruPreviewCache {
    /// Default 256 MiB RAM budget so large 40MP catalogs never bloat Unified Memory.
    pub const DEFAULT_MAX_BYTES: usize = 256 * 1024 * 1024;

    pub fn new(capacity: usize) -> Self {
        Self::with_limits(capacity, Self::DEFAULT_MAX_BYTES)
    }

    pub fn with_limits(capacity: usize, max_bytes: usize) -> Self {
        Self {
            capacity: capacity.max(4),
            max_bytes: max_bytes.max(4 * 1024 * 1024),
            current_bytes: 0,
            tick: 0,
            entries: HashMap::new(),
        }
    }

    pub fn get(&mut self, key: &str) -> Option<Arc<RgbImage>> {
        self.tick = self.tick.wrapping_add(1);
        let t = self.tick;
        if let Some(slot) = self.entries.get_mut(key) {
            slot.0 = t;
            Some(Arc::clone(&slot.2))
        } else {
            None
        }
    }

    pub fn insert(&mut self, key: String, img: RgbImage) -> Arc<RgbImage> {
        let arc = Arc::new(img);
        self.insert_arc(key, Arc::clone(&arc));
        arc
    }

    pub fn insert_arc(&mut self, key: String, img: Arc<RgbImage>) {
        self.tick = self.tick.wrapping_add(1);
        let t = self.tick;
        let bytes = img.as_raw().len();
        if let Some((_, old_bytes, _)) = self.entries.remove(&key) {
            self.current_bytes = self.current_bytes.saturating_sub(old_bytes);
        }
        if bytes > self.max_bytes {
            return;
        }
        while !self.entries.is_empty()
            && (self.entries.len() >= self.capacity || self.current_bytes + bytes > self.max_bytes)
        {
            if let Some(oldest_key) = self
                .entries
                .iter()
                .min_by_key(|(_, (stamp, _, _))| *stamp)
                .map(|(k, _)| k.clone())
            {
                if let Some((_, evicted_bytes, _)) = self.entries.remove(&oldest_key) {
                    self.current_bytes = self.current_bytes.saturating_sub(evicted_bytes);
                }
            } else {
                break;
            }
        }
        self.current_bytes = self.current_bytes.saturating_add(bytes);
        self.entries.insert(key, (t, bytes, img));
    }

    pub fn remove(&mut self, key: &str) {
        if let Some((_, old_bytes, _)) = self.entries.remove(key) {
            self.current_bytes = self.current_bytes.saturating_sub(old_bytes);
        }
    }

    pub fn remove_matching(&mut self, needle: &str) {
        let mut remaining_bytes = 0usize;
        self.entries.retain(|k, (_, bytes, _)| {
            let keep = !k.contains(needle);
            if keep {
                remaining_bytes = remaining_bytes.saturating_add(*bytes);
            }
            keep
        });
        self.current_bytes = remaining_bytes;
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    #[cfg(test)]
    pub fn current_bytes(&self) -> usize {
        self.current_bytes
    }
}

pub struct TetherSession {
    pub folder: Option<String>,
    pub stop_flag: Option<Arc<AtomicBool>>,
    pub imported_count: usize,
}

pub struct AppState {
    pub db: Mutex<CatalogDb>,
    pub preview_cache: Mutex<LruPreviewCache>,
    pub ai_models: Mutex<LocalAiModelManager>,
    pub active_photo_id: Mutex<Option<String>>,
    pub tray_status: Mutex<String>,
    pub tether: Mutex<TetherSession>,
    pub data_dir: PathBuf,
    pub bridge_token: String,
    pub muse_remote_mcp: Arc<tphoto_mcp::remote_mcp::MuseRemoteMcpState>,
    pub muse_remote_mcp_server: Mutex<Option<tphoto_mcp::remote_mcp::MuseRemoteMcpServer>>,
}

fn default_data_dir() -> PathBuf {
    std::env::var("HOME")
        .map(|h| PathBuf::from(h).join("Library/Application Support/T-Photo"))
        .unwrap_or_else(|_| std::env::temp_dir().join("t-photo"))
}

#[cfg(target_os = "macos")]
fn apply_macos_liquid_glass(window: &tauri::WebviewWindow, is_popover: bool) {
    use window_vibrancy::{apply_vibrancy, NSVisualEffectMaterial, NSVisualEffectState};
    // Sync native macOS NSWindow NSAppearance to Dark on boot so vibrancy never bleeds light-gray frost into Dark Mode!
    let _ = window.set_theme(Some(tauri::Theme::Dark));
    let material = if is_popover {
        NSVisualEffectMaterial::Popover
    } else {
        NSVisualEffectMaterial::UnderWindowBackground
    };
    let _ = apply_vibrancy(
        window,
        material,
        Some(NSVisualEffectState::Active),
        Some(14.0),
    );
}

#[cfg(not(target_os = "macos"))]
fn apply_macos_liquid_glass(_window: &tauri::WebviewWindow, _is_popover: bool) {}

fn load_tray_icon(app: &tauri::App) -> Option<Image<'static>> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(res_dir) = app.path().resource_dir() {
        candidates.push(res_dir.join("icons/tray-template@2x.png"));
        candidates.push(res_dir.join("icons/tray-template.png"));
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("src-tauri/icons/tray-template@2x.png"));
        candidates.push(cwd.join("icons/tray-template@2x.png"));
    }
    for path in candidates {
        if path.exists() {
            if let Ok(img) = Image::from_path(&path) {
                return Some(img);
            }
        }
    }
    app.default_window_icon()
        .map(|img| Image::new_owned(img.rgba().to_vec(), img.width(), img.height()))
}

pub fn run() {
    let data_dir = default_data_dir();
    let db_path = data_dir.join("catalog.sqlite3");
    let db = match CatalogDb::open(&db_path) {
        Ok(d) => d,
        Err(err) => {
            eprintln!("Failed to open T-Photo catalog database: {err}");
            return;
        }
    };

    let bridge_token = bridge::load_or_create_bridge_token(&data_dir);
    let muse_remote_mcp = Arc::new(tphoto_mcp::remote_mcp::MuseRemoteMcpState::load(
        data_dir.clone(),
    ));
    let models_dir = data_dir.join("models");
    let state = Arc::new(AppState {
        db: Mutex::new(db),
        preview_cache: Mutex::new(LruPreviewCache::new(48)),
        ai_models: Mutex::new(LocalAiModelManager::new(models_dir)),
        active_photo_id: Mutex::new(None),
        tray_status: Mutex::new("initializing".to_string()),
        tether: Mutex::new(TetherSession {
            folder: None,
            stop_flag: None,
            imported_count: 0,
        }),
        data_dir,
        bridge_token,
        muse_remote_mcp,
        muse_remote_mcp_server: Mutex::new(None),
    });

    let pending = documents::PendingDocuments::default();
    pending.enqueue(documents::cli_paths(std::env::args_os().skip(1)));
    let app_result = tauri::Builder::default()
        .manage(pending)
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(state.clone())
        .setup(move |app| {
            // Apply native macOS NSVisualEffectView + Dark NSAppearance to both studio & tray popover
            if let Some(main_win) = app.get_webview_window("main") {
                apply_macos_liquid_glass(&main_win, false);
            }
            // Track popover blur timestamp so clicking the menu bar icon while open cleanly closes instead of bouncing back open
            let popover_last_blur: Arc<Mutex<Option<Instant>>> = Arc::new(Mutex::new(None));
            if let Some(pop_win) = app.get_webview_window("tray-popover") {
                apply_macos_liquid_glass(&pop_win, true);
                let pop_clone = pop_win.clone();
                let blur_stamp = popover_last_blur.clone();
                pop_win.on_window_event(move |evt| {
                    if let WindowEvent::Focused(false) = evt {
                        if pop_clone.is_visible().unwrap_or(false) {
                            if let Ok(mut guard) = blur_stamp.lock() {
                                *guard = Some(Instant::now());
                            }
                            let _ = pop_clone.hide();
                        }
                    }
                });
            }

            // Build adaptive macOS Menu Bar Icon -> synchronized Liquid Glass Popover (never plain NSMenu!)
            let blur_check = popover_last_blur.clone();
            let mut tray_builder = TrayIconBuilder::with_id("t-photo-tray")
                .autosave_name("com.drstrange.tphoto.tray")
                .tooltip("T-Photo Pro Studio")
                .show_menu_on_left_click(false)
                .show_menu_on_right_click(false)
                .on_tray_icon_event(move |tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left | MouseButton::Right,
                        button_state: MouseButtonState::Up,
                        rect,
                        ..
                    } = event
                    {
                        // If popover just hid on mouseDown blur (<280ms ago), honor toggle-off without bouncing open
                        if let Ok(mut guard) = blur_check.lock() {
                            if let Some(ts) = guard.take() {
                                if ts.elapsed() < Duration::from_millis(280) {
                                    return;
                                }
                            }
                        }
                        let app_handle = tray.app_handle();
                        if let Some(pop) = app_handle.get_webview_window("tray-popover") {
                            let is_vis = pop.is_visible().unwrap_or(false);
                            if is_vis {
                                let _ = pop.hide();
                            } else {
                                let scale = pop.scale_factor().unwrap_or(2.0);
                                let pop_w = (356.0 * scale) as i32;
                                let rect_pos = rect.position.to_physical::<i32>(scale);
                                let rect_size = rect.size.to_physical::<i32>(scale);
                                let mut x = (rect_pos.x + rect_size.width / 2 - pop_w / 2).max(8);
                                if let Ok(Some(mon)) = pop.current_monitor() {
                                    let m_pos = mon.position();
                                    let m_size = mon.size();
                                    let max_x = m_pos.x + m_size.width as i32 - pop_w - 8;
                                    x = x.clamp(m_pos.x + 8, max_x.max(m_pos.x + 8));
                                }
                                let y = rect_pos.y + rect_size.height + (6.0 * scale) as i32;
                                let _ = pop.set_position(PhysicalPosition::new(x, y));
                                let _ = pop.show();
                                let _ = pop.set_focus();
                            }
                        }
                    }
                });

            let icon_loaded = load_tray_icon(app);
            let icon_desc = icon_loaded
                .as_ref()
                .map(|i| format!("{}x{}", i.width(), i.height()))
                .unwrap_or_else(|| "none".to_string());
            if let Some(icon) = icon_loaded {
                tray_builder = tray_builder.icon_templated(icon);
            }
            match tray_builder.build(app) {
                Ok(tray) => {
                    let rect_desc = format!("{:?}", tray.rect());
                    let msg = format!("ok icon={icon_desc} rect={rect_desc}");
                    eprintln!("[T-Photo tray] {msg}");
                    if let Ok(mut st) = state.tray_status.lock() {
                        *st = msg;
                    }
                    // Work around tray-icon 0.27 macOS layout race: during setup(), NSStatusBarButton.frame()
                    // has height=0 so TaoTrayTarget initializes at 0px height and misses clicks. Calling
                    // set_tooltip() after AppKit lays out the menu bar invokes tray_target.update_dimensions().
                    let tray_handle = app.handle().clone();
                    let tray_state = state.clone();
                    std::thread::spawn(move || {
                        for delay_ms in [350u64, 1200u64] {
                            std::thread::sleep(Duration::from_millis(delay_ms));
                            let h = tray_handle.clone();
                            let st_clone = tray_state.clone();
                            let _ = tray_handle.run_on_main_thread(move || {
                                if let Some(t) = h.tray_by_id("t-photo-tray") {
                                    let _ = t.set_tooltip(Some("T-Photo Pro Studio"));
                                    if let Ok(mut st) = st_clone.tray_status.lock() {
                                        *st = format!("ok synced rect={:?}", t.rect());
                                    }
                                }
                            });
                        }
                    });
                }
                Err(err) => {
                    let msg = format!("err icon={icon_desc} error={err}");
                    eprintln!("[T-Photo tray] FAILED: {msg}");
                    if let Ok(mut st) = state.tray_status.lock() {
                        *st = msg;
                    }
                }
            }

            // Seed 4 photorealistic studio sample photos on first run
            commands::seed_samples_if_empty(app.handle(), &state);

            // Auto-import locally installed Adobe Lightroom presets + Photoshop/ON1 3D LUTs on first boot (zero git bloat!)
            commands::spawn_first_boot_adobe_import(app.handle().clone(), state.clone());

            // Launch local loopback live MCP bridge (127.0.0.1:37421)
            bridge::spawn_mcp_bridge(app.handle().clone(), state.clone());

            // Launch loopback-only Streamable HTTP Muse Remote MCP server (127.0.0.1:54834 / TPHOTO_MCP_PORT)
            match tphoto_mcp::remote_mcp::MuseRemoteMcpServer::start(
                Arc::clone(&state.muse_remote_mcp),
                None,
            ) {
                Ok(srv) => {
                    if let Ok(mut guard) = state.muse_remote_mcp_server.lock() {
                        *guard = Some(srv);
                    }
                }
                Err(err) => {
                    eprintln!("[T-Photo Muse Remote MCP] {err}");
                }
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            documents::take_open_documents,
            commands::list_catalog_photos,
            commands::set_active_photo,
            commands::import_photos,
            commands::get_photo_preview,
            commands::get_photo_preview_path,
            commands::render_processed_preview,
            commands::save_photo_develop,
            commands::update_photo_metadata,
            commands::remove_photo_from_catalog,
            commands::sync_develop_to_photos,
            commands::analyze_catalog_photo,
            commands::compute_photo_auto_enhance,
            commands::list_all_presets,
            commands::toggle_preset_favorite,
            commands::save_custom_preset,
            commands::import_preset_files,
            commands::scan_and_import_local_adobe,
            commands::export_preset_to_xmp,
            commands::list_builtin_luts,
            commands::list_local_luts,
            commands::load_lut_texture,
            commands::export_grade_as_cube_lut,
            commands::list_plugins,
            commands::run_plugin,
            commands::run_color_match_export,
            commands::install_custom_plugin,
            commands::import_tplugin_file_cmd,
            commands::export_tplugin_bundle_cmd,
            commands::merge_hdr_photos,
            commands::stitch_panorama_photos,
            commands::merge_focus_stack_photos,
            commands::start_tether_watch,
            commands::stop_tether_watch,
            commands::get_tether_status,
            commands::ai_direct_photo,
            commands::import_lrcat_catalog,
            commands::ai_cull_catalog_photos,
            commands::ai_match_look_nondestructive,
            commands::list_style_profiles,
            commands::train_style_profile,
            commands::apply_style_profile,
            commands::apply_style_profile_batch,
            commands::delete_style_profile,
            commands::discover_ai_llm_models,
            commands::test_ai_llm_bridge,
            commands::create_snapshot,
            commands::list_snapshots,
            commands::export_single_photo,
            commands::batch_export_photos,
            commands::get_photo_thumbnail_path,
            commands::get_photo_loupe_tile,
            commands::sync_xmp_sidecar,
            commands::create_virtual_copy,
            commands::set_photo_stack,
            commands::list_collections,
            commands::create_collection,
            commands::delete_collection,
            commands::add_photos_to_collection,
            commands::remove_photo_from_collection,
            commands::list_collection_photo_ids,
            commands::ai_generate_mask,
            commands::ai_auto_straighten_and_crop,
            commands::ai_analyze_portrait_faces,
            commands::ai_remove_object_brush,
            commands::restore_photo_original_source,
            commands::ai_sync_portrait_batch,
            batch_pipeline::scan_batch_folder,
            batch_pipeline::run_folder_batch_pipeline,
            batch_pipeline::import_brand_logo,
            batch_pipeline::list_brand_logos,
            batch_pipeline::delete_brand_logo,
            batch_pipeline::open_folder_in_finder,
            commands::get_local_ai_models_status,
            commands::acquire_local_ai_model,
            commands::unload_local_ai_models,
            commands::get_mcp_hub_info,
            commands::get_muse_remote_mcp_status,
            commands::update_muse_remote_mcp_config,
            commands::reveal_muse_remote_mcp_token,
            commands::rotate_muse_remote_mcp_token,
            commands::get_app_setting,
            commands::set_app_setting,
            commands::sync_appearance_across_windows,
            commands::open_main_window,
            commands::trigger_quick_action_from_popover,
            commands::quit_app,
        ])
        .build(tauri::generate_context!());

    match app_result {
        Ok(app) => app.run(|handle, event| {
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Opened { urls } = event {
                documents::opened(handle, urls);
            }
        }),
        Err(err) => eprintln!("Error while running T-Photo: {err}"),
    }
}

#[cfg(test)]
mod cache_tests {
    use super::LruPreviewCache;
    use image::RgbImage;
    use std::sync::Arc;

    #[test]
    fn lru_preview_cache_enforces_byte_budget_and_zero_copy_arc_hits() {
        // 4 MiB floor budget, each 1024x512 RGB8 image is ~1.5 MiB -> fits at most 2 images
        let mut cache = LruPreviewCache::with_limits(16, 4 * 1024 * 1024);
        let a = cache.insert("a".to_string(), RgbImage::new(1024, 512));
        let b = cache.insert("b".to_string(), RgbImage::new(1024, 512));
        let hit_a = cache.get("a").expect("a present");
        assert!(Arc::ptr_eq(&a, &hit_a));
        assert_eq!(cache.len(), 2);

        // Touching "a" made "b" oldest -> inserting "c" must evict "b" under the 4 MiB byte cap
        let _c = cache.insert("c".to_string(), RgbImage::new(1024, 512));
        assert!(cache.get("b").is_none());
        assert!(cache.get("a").is_some());
        assert!(cache.get("c").is_some());
        assert!(cache.current_bytes() <= 4 * 1024 * 1024);
        assert_eq!(Arc::strong_count(&b), 1);

        cache.insert("oversized".into(), RgbImage::new(2048, 1024));
        assert!(cache.get("oversized").is_none());
        cache.remove_matching("a");
        assert_eq!(cache.len(), 1);
    }
}
