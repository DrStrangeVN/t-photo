// language: Rust, file: crates/tphoto-engine/build.rs, target: macOS aarch64
fn main() {
    #[cfg(target_os = "macos")]
    {
        println!("cargo:rerun-if-changed=native/macos_bridge.m");
        cc::Build::new()
            .file("native/macos_bridge.m")
            .flag("-fobjc-arc")
            .flag("-Wno-deprecated-declarations")
            .compile("tphoto_macos_bridge");

        for fw in [
            "Foundation",
            "CoreGraphics",
            "CoreImage",
            "ImageIO",
            "UniformTypeIdentifiers",
            "Vision",
            "CoreVideo",
            "CoreText",
        ] {
            println!("cargo:rustc-link-lib=framework={fw}");
        }
    }
}
