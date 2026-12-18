// language: Rust, file: crates/tphoto-plugins/src/tests.rs, target: macOS aarch64
use crate::builtin::{apply_builtin_plugin, builtin_plugins};
use image::{Rgb, RgbImage};
use std::collections::HashSet;
use tphoto_engine::params::DevelopParams;

#[test]
fn all_24_builtin_plugins_exist_and_apply_cleanly() {
    let list = builtin_plugins();
    assert_eq!(list.len(), 24);

    let img = RgbImage::from_pixel(32, 32, Rgb([90, 100, 120]));
    let base = DevelopParams::default();
    let mut ids = HashSet::new();

    for info in &list {
        assert!(
            ids.insert(info.id.clone()),
            "duplicate plugin id {}",
            info.id
        );
        let res = apply_builtin_plugin(&info.id, &base, Some(&img), 100.0).expect("apply plugin");
        assert_eq!(res.plugin_id, info.id);
        assert!(!res.summary.is_empty());
    }
}

#[test]
fn unknown_plugin_returns_error() {
    let res = apply_builtin_plugin("does-not-exist", &DevelopParams::default(), None, 100.0);
    assert!(res.is_err());
}

#[test]
fn sky_drama_creates_sky_mask_without_duplicating_on_reapply() {
    let base = DevelopParams::default();
    let r1 = apply_builtin_plugin("sky-drama-enhancer", &base, None, 100.0).expect("first apply");
    assert_eq!(r1.params.masks.len(), 1);
    let r2 =
        apply_builtin_plugin("sky-drama-enhancer", &r1.params, None, 80.0).expect("second apply");
    assert_eq!(
        r2.params.masks.len(),
        1,
        "reapplying sky drama must replace, not duplicate"
    );
}
