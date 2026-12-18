// language: Rust, file: src-tauri/src/main.rs, target: macOS aarch64
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    t_photo_lib::run();
}
