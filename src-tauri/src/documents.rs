use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{Emitter, Manager};

/// Finder can deliver Opened before the main webview has subscribed.
#[derive(Default)]
pub struct PendingDocuments(Mutex<Vec<String>>);

impl PendingDocuments {
    pub fn enqueue(&self, paths: impl IntoIterator<Item = PathBuf>) -> bool {
        let Ok(mut queue) = self.0.lock() else {
            return false;
        };
        for path in paths {
            if !tphoto_engine::is_supported_photo_path(&path) {
                continue;
            }
            let Ok(real) = path.canonicalize() else {
                continue;
            };
            if !real.is_file() || !tphoto_engine::is_supported_photo_path(&real) {
                continue;
            }
            if let Ok(name) = real.into_os_string().into_string() {
                if !queue.contains(&name) {
                    queue.push(name);
                }
            }
        }
        !queue.is_empty()
    }
    fn drain(&self) -> Result<Vec<String>, String> {
        self.0
            .lock()
            .map(|mut queue| std::mem::take(&mut *queue))
            .map_err(|e| e.to_string())
    }
}

pub fn cli_paths(args: impl Iterator<Item = std::ffi::OsString>) -> impl Iterator<Item = PathBuf> {
    args.filter(|arg| !arg.to_string_lossy().starts_with('-'))
        .map(PathBuf::from)
}

#[tauri::command]
pub fn take_open_documents(
    state: tauri::State<'_, PendingDocuments>,
) -> Result<Vec<String>, String> {
    state.drain()
}

#[cfg(target_os = "macos")]
pub fn opened(app: &tauri::AppHandle, urls: Vec<tauri::Url>) {
    let paths = urls.iter().filter_map(|url| url.to_file_path().ok());
    if app.state::<PendingDocuments>().enqueue(paths) {
        if let Some(win) = app.get_webview_window("main") {
            let _ = win.show();
            let _ = win.unminimize();
            let _ = win.set_focus();
            let _ = win.emit("open-documents", ());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cli_and_finder_keep_order_ignore_invalid_and_drain_once() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let sample = root.join("resources/samples/01_dalat_sunrise.jpg");
        let second = root.join("resources/samples/02_cafe_portrait.jpg");
        let queue = PendingDocuments::default();
        let args = vec![
            "-psn_0_1".into(),
            root.clone().into_os_string(),
            root.join("Cargo.toml").into_os_string(),
            sample.clone().into_os_string(),
        ];
        assert!(queue.enqueue(cli_paths(args.into_iter())));
        assert!(queue.enqueue([sample.clone(), second.clone(), root.join("missing.jpg")]));
        assert_eq!(
            queue.drain().expect("queue"),
            vec![sample.display().to_string(), second.display().to_string()]
        );
        assert!(queue.drain().expect("empty").is_empty());
    }
    #[test]
    fn associations_are_supported_by_importer() {
        let cfg: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).expect("config");
        let extensions = cfg["bundle"]["fileAssociations"][0]["ext"]
            .as_array()
            .expect("types");
        for ext in extensions {
            let file = PathBuf::from("Photo")
                .with_extension(ext.as_str().expect("extension").to_uppercase());
            assert!(tphoto_engine::is_supported_photo_path(&file));
        }
        assert_eq!(cfg["version"], env!("CARGO_PKG_VERSION"));
    }
}
