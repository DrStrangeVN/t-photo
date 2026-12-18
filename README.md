# T-Photo — Native Rust macOS Pro Photo Studio

> **Lightroom-class non-destructive photo editor built in Rust (`super-rust` / Tauri v2 + Rayon + WebGL2 Metal GPU) with Apple Tahoe Liquid Glass UI, 96 handcrafted pro presets, 12 built-in 3D LUTs, 18 one-click enhancement plugins ("Ấn là đẹp nét"), Vietnamese/English AI Photo Director, and a native 14-tool Rust MCP server.**

---

## Highlights (Cloned & Surpassed from Lightroom Classic, Photoshop, Pixelmator Pro & ON1 Photo RAW)

See full `/super-rea` forensic breakdown in [`docs/REA_ANALYSIS.md`](docs/REA_ANALYSIS.md).

### 1. Dual-Engine Bit-Exact Architecture (Rust + WebGL2 Metal GPU)
- **Live Viewport (`src/engine/webglPipeline.ts`)**: 60–120fps WebGL2 shader executing the complete non-destructive Develop pipeline on Apple Silicon Metal — zero lag when dragging Exposure, Tone Curve, 8-Channel HSL, 3-Way Color Grading wheels, 3D LUTs, Local Masks, Halation, Orton Glow, and interactive Before/After split wipe.
- **Pure Safe Rust Core (`crates/tphoto-engine`)**: Multi-threaded `rayon` high-precision `f32` renderer powering full-resolution JPEG/PNG/WebP/TIFF exports, Camera RAW / HEIC / AVIF decoding via macOS ImageIO, EXIF extraction (`kamadak-exif`), 33×33×33 `.cube` LUT baking, CIE-LAB Reinhard Color Match, Lanczos3 + Edge-Guided 2× Super-Resolution, and parallel folder batch processing.

### 2. Full Lightroom PV11+ Develop Studio
- **Live Hover Preset Preview** + **Adaptive Preset Amount (0–200%)**
- **Basic**: Temp/Tint (plus `W` Eyedropper), Exposure (filmic shoulder roll-off), Contrast, Highlights, Shadows, Whites, Blacks, Texture, Clarity, Dehaze, Skin-Protected Vibrance, Saturation, B&W 8-Channel Mixer
- **Tone Curve**: Interactive Point + Parametric Curves (RGB Master, Red, Green, Blue) with Fritsch-Carlson monotone Hermite splines
- **8-Channel HSL / Color Mixer**: Hue, Saturation, Luminance across Red, Orange, Yellow, Green, Aqua, Blue, Purple, Magenta
- **3-Way + Global Color Grading Wheels**: Interactive Shadows, Midtones, Highlights, Global + Blending & Balance
- **Detail**: Edge-Masked Unsharp Sharpening, Bilateral Edge-Preserving Luminance & Color Denoise, Frequency-Separated Portrait Skin Smooth
- **Effects & 35mm Optics**: 35mm Optical Red-Amber Halation, Orton Dream Glow, Film Matte Fade, Post-Crop Vignette, Organic Silver Film Grain
- **Camera Calibration**: Shadow Tint + R/G/B Primary Hue & Saturation
- **Local Masking**: Linear Gradient, Radial Gradient, AI Sky Auto, Luminance Range, Color Range, Subject Radial (with invert & opacity)
- **Crop & Geometry**: Straighten, 90° Rotate, Flip H/V, Aspect Ratio Presets, Vertical/Horizontal Perspective Keystone
- **Non-Destructive SQLite Catalog**: Star ratings (`1–5`), Pick/Reject flags (`P`/`X`), Color Labels, Snapshots, Unlimited Undo/Redo History, Copy/Paste/Sync Develop Settings

### 3. 96 Built-in Studio Presets + Native `.xmp` / `.lrtemplate` / `.cube` / `.3dl` + Mac Adobe Scanner
12 curated collections (**96 original presets**):
1. **Instant Crisp ("Ấn Là Đẹp Nét")** (8) — Ultra Crisp Studio HD, 1-Click Master Pop, Natural Pro Polish, Clean Dynamic HDR, Commercial Crisp White, Social Viral Pop, Velvet Contrast
2. **Fujifilm Film Lab** (8) — Classic Chrome Pro, Velvia 50, Provia 100F, Classic Neg 400, Eterna Cinema 250D, Nostalgic Neg, Pro 400H Airy, Acros 100 Mono
3. **Kodak & Cine Film** (8) — Portra 400/800, Gold 200, Ektar 100, Tri-X 400, CineStill 800T Halation, Kodak 2383 Print, Ilford HP5
4. **Vietnam & Asia Signatures** (8) — Đà Lạt Sương Mờ, Hội An Hoàng Hôn, Sài Gòn Đêm Neon, Hà Nội Thu Vàng, Cà Phê Phin, Biển Phú Quốc, Phim Nhật Trong Sáng, Tây Bắc Mùa Lúa Vàng
5. **Portrait & Skin Perfection** (8) — Porcelain Skin, Korean Glass Skin, High-Fashion Vogue Crisp, Golden Backlit, Chiaroscuro
6. **Cinematic & Hollywood** (8) — Teal & Orange, Blade Runner Cyber, Wong Kar-wai Emerald, Wes Anderson Pastel, Dune Amber, Nordic Thriller, 70s Cinema, Neo-Noir
7. **Landscape & Nature** (8) · **8. Street & Urban Night** (8) · **9. Food, Coffee & Product** (8) · **10. Wedding & Lifestyle** (8) · **11. B&W Fine Art** (8) · **12. Creative & Editorial** (8)

Plus **1-Click Import** of `.xmp` / `.lrtemplate` / `.cube` / `.3dl` AND **1-Click Local Mac Adobe Preset & Photoshop LUT Scanner**.

### 4. 18 Built-in One-Click Plugins ("Kho Plugin Ấn Là Đẹp")
`AI Pro Auto Enhance` · `Instant Ultra Crisp HD` · `Portrait Skin Glow` · `Cinema 35mm Halation` · `HDR Fusion Boost` · `AI Smart Denoise Pro` · `Sky Drama AI Mask` · `Golden Hour Sun Relight` · `Dehaze Crystal Clear` · `Product Commercial Studio Pop` · `Food & Coffee Appetite` · `Architecture Clean` · `B&W Fine Art Master` · `Cyber Night Neon` · `Orton Dream Glow` · `Matte Editorial` · `AI Color Match (CIE-LAB Transfer)` · `Super-Resolution 2x Crisp Upscale` — plus custom JSON User Plugins!

### 5. AI Photo Director & Native 14-Tool Rust MCP Server (`t-photo-mcp`)
- **Offline Vietnamese/English AI Director** + optional live OpenAI-compatible LLM bridge (`agy-forge` `http://127.0.0.1:24180/v1`, Ollama, OpenAI).
- **MCP Server (`t-photo-mcp`)** implementing JSON-RPC 2.0 over stdio with 14 tools (`list_presets`, `list_plugins`, `analyze_image`, `apply_preset`, `apply_plugin`, `develop_image`, `ai_auto_enhance`, `ai_edit_by_prompt`, `import_xmp_preset`, `export_xmp_preset`, `export_cube_lut`, `batch_process`, `color_match`, `studio_live_command`).

```json
{
  "mcpServers": {
    "t-photo": {
      "command": "/Users/steven/.cargo/bin/t-photo-mcp",
      "args": []
    }
  }
}
```

## Build, Test & Install (macOS Apple Silicon)

```bash
# 1. Run full Rust test suite & lints
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# 2. Build frontend & native macOS T-Photo.app bundle
pnpm install
pnpm build
cargo tauri build --bundles app

# 3. Install T-Photo.app & t-photo-mcp CLI
cp -R src-tauri/target/release/bundle/macos/T-Photo.app /Applications/
cargo install --path crates/tphoto-mcp --force
```
