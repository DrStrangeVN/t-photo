# T-Photo — Native Rust macOS Pro Photo Studio

> **Lightroom-class non-destructive photo editor built in Rust (`super-rust` / Tauri v2 + Rayon + WebGL2 Metal GPU) with Apple Tahoe Liquid Glass UI, 152 handcrafted built-in presets (+ auto-imported local macOS Adobe Lightroom `.xmp` presets = 544+), 12 built-in + Photoshop `.cube`/`.3dl`/`.look` + ON1 `.cube` 3D LUTs (83+), 24 one-click enhancement plugins ("Ấn là đẹp nét"), Spot Healing, Vietnamese/English AI Photo Director with live `agy-forge` / OpenAI LLM Bridge, and a native 14-tool Rust MCP server.**

---

## Highlights (Cloned & Surpassed from Lightroom Classic, Photoshop, Pixelmator Pro & ON1 Photo RAW)

See full `/super-rea` forensic breakdown in [`docs/REA_ANALYSIS.md`](docs/REA_ANALYSIS.md).

### 1. Dual-Engine Bit-Exact Architecture (Rust + WebGL2 Metal GPU)
- **Live Viewport (`src/engine/webglPipeline.ts`)**: 60–120fps multi-pass FBO WebGL2 shader executing the complete non-destructive Develop pipeline on Apple Silicon Metal — zero lag when dragging Exposure, Tone Curve, 8-Channel HSL, 3-Way Color Grading wheels, 3D LUTs (`.cube`/`.3dl`/`.look`), Local Masks, Spot Healing, Halation, Orton Glow, and interactive Before/After split wipe. Automated Apple Metal WebGL2 vs. Rust CPU parity suite (`gpu_cpu_parity.rs`) verifies `MAE <= 0.87/255` across tone, curves, HSL, grading, LUTs, geometry, masks, heal spots, and Photoshop `.look` LUTs.
- **Pure Safe Rust Core (`crates/tphoto-engine`)**: Multi-threaded `rayon` high-precision `f32` renderer powering full-resolution JPEG/PNG/WebP/TIFF exports, EXIF Orientation auto-rotation + metadata extraction (`kamadak-exif`), Camera RAW / HEIC / AVIF decoding via macOS ImageIO, native `.cube` / `.3dl` / Photoshop `.look` (unclamped HDR f32 trilinear resampling) 3D LUT engine, 33×33×33 `.cube` LUT baking, CIE-LAB Reinhard Color Match, Lanczos3 + Edge-Guided 2× Super-Resolution, and parallel folder batch processing.

### 2. Full Lightroom PV11+ Develop Studio
- **Live Hover Preset Preview** + **Adaptive Preset Amount (0–200%)**
- **Basic**: Temp/Tint (plus `W` Eyedropper), Exposure (filmic shoulder roll-off), Contrast, Highlights, Shadows, Whites, Blacks, Texture, Clarity, Dehaze, Skin-Protected Vibrance, Saturation, B&W 8-Channel Mixer
- **Tone Curve**: Interactive Point + Parametric Curves (RGB Master, Red, Green, Blue) with Fritsch-Carlson monotone Hermite splines
- **8-Channel HSL / Color Mixer**: Hue, Saturation, Luminance across Red, Orange, Yellow, Green, Aqua, Blue, Purple, Magenta
- **3-Way + Global Color Grading Wheels**: Interactive Shadows, Midtones, Highlights, Global + Blending & Balance
- **Detail**: Edge-Masked Unsharp Sharpening (Amount, Radius, Detail, Masking), Bilateral Edge-Preserving Luminance & Color Denoise, Frequency-Separated Portrait Skin Smooth
- **Effects & 35mm Optics**: 35mm Optical Red-Amber Halation, Orton Dream Glow, Film Matte Fade, Chromatic Aberration Defringe, Post-Crop Vignette (Amount, Midpoint, Roundness, Feather), Organic Silver Film Grain (Amount, Size, Roughness)
- **Camera Calibration**: Shadow Tint + R/G/B Primary Hue & Saturation
- **Local Masking & Spot Healing**: Linear Gradient, Radial Gradient, AI Sky Auto, Luminance Range, Color Range, Subject Radial (interactive draggable viewport pins, invert, opacity, clarity/sharpness) + **Non-Destructive Spot Healing / Blemish Removal** with draggable target/donor pins
- **Crop & Geometry**: Interactive 8-Handle Crop Box, Straighten, 90° Rotate, Flip H/V, Aspect Ratio Presets, Vertical/Horizontal Perspective Keystone
- **Non-Destructive SQLite Catalog**: Star ratings (`1–5`), Pick/Reject flags (`P`/`X`/`U`), Color Labels, Snapshots, Coalesced Undo/Redo History (`⌘Z`/`⌘⇧Z`), Copy/Paste/Sync Develop Settings

### 3. 152 Built-in Studio Presets + Native `.xmp` / `.lrtemplate` / `.cube` / `.3dl` / `.look` + Auto Mac Adobe & ON1 Scanner
12+ curated studio collections (**152 original handcrafted presets** — zero proprietary files committed to git):
1. **Instant Crisp ("Ấn Là Đẹp Nét")** — Ultra Crisp Studio HD, 1-Click Master Pop, Natural Pro Polish, Clean Dynamic HDR, Commercial Crisp White, Social Viral Pop, Velvet Contrast, Studio Master Clarify
2. **Fujifilm Film Lab** — Classic Chrome Pro, Velvia 50, Provia 100F, Classic Neg 400, Eterna Cinema 250D, Nostalgic Neg, Pro 400H Airy, Acros 100 Mono, Astia Soft, Reala Ace
3. **Kodak & Cine Film** — Portra 400/800, Gold 200, Ektar 100, Tri-X 400, CineStill 800T Halation, Kodak 2383 Print, Ilford HP5, Vision3 500T, ColorPlus 200
4. **Vietnam & Asia Signatures** — Đà Lạt Sương Mờ, Hội An Hoàng Hôn, Sài Gòn Đêm Neon, Hà Nội Thu Vàng, Cà Phê Phin, Biển Phú Quốc, Phim Nhật Trong Sáng, Tây Bắc Mùa Lúa Vàng, Sapa Mây Trắng, Huế Cổ Kính
5. **Portrait & Skin Perfection** — Porcelain Skin, Korean Glass Skin, High-Fashion Vogue Crisp, Golden Backlit, Chiaroscuro, Soft Beauty Editorial
6. **Cinematic & Hollywood** — Teal & Orange, Blade Runner Cyber, Wong Kar-wai Emerald, Wes Anderson Pastel, Dune Amber, Nordic Thriller, 70s Cinema, Neo-Noir, Anamorphic Halation
7. **Landscape & Nature** · **8. Street & Urban Night** · **9. Food, Coffee & Product** · **10. Wedding & Lifestyle** · **11. B&W Fine Art** · **12. Creative, Real Estate & Adaptive Looks**

Plus **1-Click Import/Export** of `.xmp` / `.lrtemplate` / `.cube` / `.3dl` / `.look` AND **Automatic Local Mac Adobe Lightroom (`.xmp` including Adaptive Masks), Photoshop (`3DLUTs/*.cube|*.3dl|*.look`), and ON1 (`Extras/LUTs/*.cube`) Discovery**.

### 4. 24 Built-in One-Click Plugins ("Kho Plugin Ấn Là Đẹp")
`AI Pro Auto Enhance` · `Instant Ultra Crisp HD` · `Portrait Skin Glow` · `Cinema 35mm Halation` · `HDR Fusion Boost` · `AI Smart Denoise Pro` · `Sky Drama AI Mask` · `Golden Hour Sun Relight` · `Dehaze Crystal Clear` · `Product Commercial Studio Pop` · `Food & Coffee Appetite` · `Architecture Clean` · `B&W Fine Art Master` · `Cyber Night Neon` · `Orton Dream Glow` · `Matte Editorial` · `AI Color Match (CIE-LAB Transfer)` · `Super-Resolution 2x Crisp Upscale` · `Lens Defringe & CA Fix` · `Pro Spotlight Focus` · `Leica Monochrom Silver` · `Wedding Bright & Airy` · `Real Estate HDR Window Pull` · `Instant Social 4K Sharp` — plus custom JSON User Plugins!

### 5. AI Photo Director & Native 14-Tool Rust MCP Server (`t-photo-mcp`)
- **Offline Vietnamese/English AI Director** + **Auto-Discovered Live OpenAI-Compatible LLM Bridge** (`agy-forge` `http://127.0.0.1:24180/v1/models` auto-probe, Ollama, OpenAI) + **Inline Quick AI Bar** directly inside the Develop viewport.
- **Authoritative MCP Server (`t-photo-mcp`)** implementing JSON-RPC 2.0 over stdio with 14 tools (`list_presets`, `list_plugins`, `analyze_image`, `apply_preset`, `apply_plugin`, `develop_image`, `ai_auto_enhance`, `ai_edit_by_prompt`, `import_xmp_preset`, `export_xmp_preset`, `export_cube_lut`, `batch_process`, `color_match`, `studio_live_command`) synced live to the desktop studio on `127.0.0.1:37421`.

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
