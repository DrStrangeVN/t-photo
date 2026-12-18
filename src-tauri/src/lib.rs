// language: Rust, file: src-tauri/src/lib.rs, target: macOS aarch64
#![cfg_attr(test, allow(clippy::expect_used, clippy::unwrap_used))]

mod bridge;
mod catalog_db;
mod commands;

use catalog_db::CatalogDb;
use image::RgbImage;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::image::Image;
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Manager, PhysicalPosition, WindowEvent};

pub struct AppState {
    pub db: Mutex<CatalogDb>,
    pub preview_cache: Mutex<HashMap<String, RgbImage>>,
    pub active_photo_id: Mutex<Option<String>>,
    pub data_dir: PathBuf,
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

    let state = Arc::new(AppState {
        db: Mutex::new(db),
        preview_cache: Mutex::new(HashMap::new()),
        active_photo_id: Mutex::new(None),
        data_dir,
    });

    let app_result = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(state.clone())
        .setup(move |app| {
            // Apply native macOS NSVisualEffectView + Dark NSAppearance to both studio & tray popover
            if let Some(main_win) = app.get_webview_window("main") {
                apply_macos_liquid_glass(&main_win, false);
            }
            if let Some(pop_win) = app.get_webview_window("tray-popover") {
                apply_macos_liquid_glass(&pop_win, true);
                let pop_clone = pop_win.clone();
                pop_win.on_window_event(move |evt| {
                    if let WindowEvent::Focused(false) = evt {
                        let _ = pop_clone.hide();
                    }
                });
            }

            // Build adaptive macOS Menu Bar Icon -> synchronized Liquid Glass Popover (never plain NSMenu!)
            let mut tray_builder = TrayIconBuilder::with_id("t-photo-tray")
                .tooltip("T-Photo Pro Studio")
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        rect,
                        ..
                    } = event
                    {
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
                                let x = (rect_pos.x + rect_size.width / 2 - pop_w / 2).max(8);
                                let y = rect_pos.y + rect_size.height + (6.0 * scale) as i32;
                                let _ = pop.set_position(PhysicalPosition::new(x, y));
                                let _ = pop.show();
                                let _ = pop.set_focus();
                            }
                        }
                    }
                });

            if let Some(icon) = load_tray_icon(app) {
                tray_builder = tray_builder.icon_templated(icon);
            }
            let _ = tray_builder.build(app);

            // Seed 4 photorealistic studio sample photos on first run
            commands::seed_samples_if_empty(app.handle(), &state);

            // Auto-import locally installed Adobe Lightroom presets + Photoshop/ON1 3D LUTs on first boot (zero git bloat!)
            commands::spawn_first_boot_adobe_import(app.handle().clone(), state.clone());

            // Launch local loopback live MCP bridge (127.0.0.1:37421)
            bridge::spawn_mcp_bridge(app.handle().clone(), state.clone());

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_catalog_photos,
            commands::set_active_photo,
            commands::import_photos,
            commands::get_photo_preview,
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
            commands::load_lut_texture,
            commands::export_grade_as_cube_lut,
            commands::list_plugins,
            commands::run_plugin,
            commands::run_color_match_export,
            commands::install_custom_plugin,
            commands::ai_direct_photo,
            commands::discover_ai_llm_models,
            commands::test_ai_llm_bridge,
            commands::create_snapshot,
            commands::list_snapshots,
            commands::export_single_photo,
            commands::batch_export_photos,
            commands::get_mcp_hub_info,
            commands::sync_appearance_across_windows,
            commands::open_main_window,
            commands::trigger_quick_action_from_popover,
            commands::quit_app,
        ])
        .run(tauri::generate_context!());

    if let Err(err) = app_result {
        eprintln!("Error while running T-Photo: {err}");
    }
}
