// language: Rust, file: crates/tphoto-plugins/src/lib.rs, target: macOS aarch64
#![cfg_attr(test, allow(clippy::expect_used, clippy::unwrap_used))]

pub mod builtin;
pub mod custom;
pub mod sdk;

#[cfg(test)]
mod tests;

pub use builtin::{
    apply_builtin_plugin, builtin_plugins, PluginApplyResult, PluginError, PluginInfo, Result,
};
pub use custom::{
    apply_any_plugin, list_all_plugins, load_user_plugins_from_dir, save_user_plugin,
    user_plugins_dir, UserPluginManifest,
};
pub use sdk::{
    export_tplugin_bundle, import_tplugin_file, list_installed_tplugins,
    load_tplugin_bundles_from_dir, save_tplugin_bundle, TPluginBundle, TPluginSliderDef,
};
