# T-Photo v3.7.0 — Native Rust Apple Silicon Pro Photo Studio

> **Native macOS Apple Silicon non-destructive RAW & 16-bit photo studio built in Rust (`Tauri v2` + `Rayon` + `WebGL2 Metal GPU` + `CoreImage` + `CoreText` + `Apple Vision ANE`) with Zero-Jank Async Architecture (`spawn_blocking` off-main-thread execution, zero-copy `Arc<RgbImage>` 256 MiB LRU cache, zero-base64 `asset://` previews, code-split frontend), Apple Tahoe Liquid Glass UI, Linear CAT16 + AgX Color Pipeline, 152 built-in presets (+ local macOS Adobe Lightroom `.xmp`/`.lrtemplate`/`.lrcat` & Photoshop/ON1 `.cube`/`.3dl`/`.look` auto-discovery), 24 one-click plugins + Open `.tplugin` SDK v1.0, Lightroom-Class Folder Batch Studio, 3-Level Pyramid PatchMatch AI Object Removal & 64-Spot Smart Heal/Clone, Non-Destructive Visual Markup Studio & Brand PNG Logo Overlay, DaVinci-class Pro Color Scopes, ICC Soft Proofing, True Linear CMY Film Lab, Computational HDR / Panorama / Focus Stack, Local Apple Silicon AI Studio (`< 1.5 GB` RAM), and a full 40-tool Rust MCP 3.0 + Concurrent Muse Remote MCP Server.**

---

## New in 3.7.0

- Open one or more images through Finder, the Dock, or the command line. The main window queues files during startup, opens the first image in Develop and selects the rest for batch work. T-Photo registers as an alternate editor and leaves the current default app in place.
- Keep editing after WebGL context loss. T-Photo rebuilds the GPU resources and replays the current photo, LUT, masks and view settings. Preview and analysis responses from a previous selection are discarded.
- Export batches without overwriting previous files. In a collision, the first available suffix starts at `_2`. Temporary files are created in the destination directory. Paths with parent traversal or symbolic links are rejected, apart from standard macOS root aliases.
- Export a JPEG with an ISO gain map on macOS 15 or later. T-Photo derives a brighter rendition from the edited SDR image and verifies the embedded gain map before publishing. This does not recover clipped sensor detail. AVIF falls back to the Rust AV1 encoder when the native encoder is unavailable. That fallback uses 8-bit RGB and does not embed the native ICC, EXIF or text watermark.
- See the [verification notes](docs/RELEASE-3.7.0.md) for scope and limitations.

## Architecture & Competitive Highlights

See the forensic architecture teardown in [`docs/REA_ANALYSIS.md`](docs/REA_ANALYSIS.md).

### 1. Dual-Engine Color Pipeline (`RGBA16F` WebGL2 Metal GPU ↔ Rust `f32` CPU)
- **Native macOS CoreImage & 16-Bit Color Engine (`crates/tphoto-engine`)**: Native FFI decoding of Camera RAW (CR3, NEF, ARW, RAF, DNG, ORF, RW2), 16-bit TIFF/PNG, HEIC, AVIF, and HDR JPEG via Apple CoreImage / ImageIO with embedded ICC color profile support (sRGB, Display P3, Adobe RGB, ProPhoto RGB) and full EXIF metadata/orientation preservation.
- **Photometric Linear Science**: Scene-linear **CAT16 White Balance**, **AgX Filmic Highlight Roll-Off**, **8-Swatch Point Color** (`Lch` selective hue/sat/lum shift with smooth falloff), **Tetrahedral 3D LUT** interpolation (`.cube` / `.3dl` / unclamped HDR Photoshop `.look` / Adobe `crs:RGBTable` & `crs:LookTable` Z85+zlib), and optical **Lens Distortion / Chromatic Aberration / Vignette** correction.
- **True Linear CMY Film Lab & Reorderable Effect Stack (Stage 4.5)**: Subtractive CMY printer lights in linear optical density space, Print Density, Film Highlight Compression, Optical Bloom, and RGB Silver Grain (presets: Kodak 2383, Fuji 3513, Portra 400, CineStill 800T), followed by a modular reorderable **Effect Stack** (`Bleach Bypass`, `Orton Dream`, `Film Halation`, `Matte Lift`, `Split Warmth`, `Clarity Punch`) across 5 blend modes (`Normal`, `Overlay`, `SoftLight`, `Screen`, `Multiply`).
- **Verified GPU ↔ CPU Numerical Parity**: Automated headless Chrome WebGL2 Metal vs. Rust CPU parity suite (`crates/tphoto-engine/tests/gpu_cpu_parity.rs`) passes **21/21 test cases** covering tone, curves, HSL, 3-way grading, Point Color, 3D LUTs, lens optics, masks, heal spots, `.look` tables, and Stage 4.5 Film Lab + Effect Stack (`MAE = 0.05/255`, `maxDiff = 1/255` on Film Lab + Effect Stack).

### 2. DaVinci-Class Pro Scopes, Wide Gamut Display P3 / HDR EDR & ICC Soft Proofing
- **Zero-Stall Pro Color Scopes (`ProScopesPanel`)**: Reuses the live `128×128` GPU telemetry FBO for real-time **Interactive Drag-on-Histogram** (drag Blacks/Shadows/Exposure/Highlights/Whites zones directly on the graph), **Luma Waveform (0–100 IRE)**, **RGB Parade**, and **Vectorscope with Skin-Tone I-Line**.
- **ICC Soft Proofing & Wide Gamut**: Real-time viewport gamut simulation (`sRGB`, `Display P3`, `Adobe RGB`, `CMYK Print`), **Out-of-Gamut magenta warning overlay**, and `display-p3` wide-gamut WebGL2 drawing buffer with HDR EDR headroom toggle.
- **Pro Mac Ergonomics**: `⌘⇧P` fuzzy **Command Palette** (45+ studio & preset actions), **Solo-Mode Inspector Accordion**, **Instant VI / EN Language Switch**, macOS **Trackpad Pinch-to-Zoom & 2-Finger / `Shift+Wheel` Fine Straighten**, 1:1/2:1/4:1 Tiled Loupe, Compare 2-Photo 1:1 Synced Zoom/Pan, Survey View, and **9-Format Export Modal** (JPEG, PNG 8/16-bit, WebP, TIFF 8/16-bit, HEIC, AVIF, HDR JPEG) with ICC profile selection, resize, and watermark.

### 3. Pro Retouching (3-Level Pyramid Inpaint & 64-Spot Smart Heal), Visual Markup, Brand Logo & Lightroom Batch Folder Studio
- **Lightroom-Class Folder Batch Pipeline Studio (`⌘⇧B`)**: Select an entire local folder or catalog selection, optionally open any file as a sample to develop & save as a reusable preset, run per-photo **AI Auto Straighten & Saliency Aspect Auto-Crop** (`Original`, `16:9`, `3:2`, `4:3`, `4:5`, `1:1`, `9:16`), apply sample edits or any of 152+ presets (0–200%) + optional AI Auto Enhance + saved **Brand PNG Logo**, **batch rename** with Lightroom tokens (`{prefix}`, `{name}`, `{seq:03}`, `{seq:04}`, `{date}`, `{folder}`, `{preset}`, find/replace, case) + live preview table, and parallel Rayon 32-bit ICC export with live progress & Finder reveal.
- **3-Level Pyramid PatchMatch AI Object Removal**: 2px clean-donor dilation, 3-level coarse-to-fine Gaussian pyramid, bidirectional PatchMatch with 4× edge weighting + sharp coherence voting, and 24-pass Jacobi harmonic Poisson boundary blending — running in-place at ROI resolution with **Auto-Remove on release** and instant **Restore Original** safety.
- **64-Spot Smart Heal & Clone Brush (`H`)**: Shared 8-tap perimeter ring luminance/chrominance matching in both Rust CPU and WebGL2 GPU, continuous freehand brush stroke dragging, automatic 36-candidate **Smart Auto-Donor Search**, `Option+Click` explicit donor anchor sampling, opacity control, live brush ring cursor, and `[` / `]` brush resize hotkeys.
- **Non-Destructive Visual Markup Studio (`A`)**: Interactive **Arrows** (single/double), **Auto-Numbered Step Badges (`1, 2, 3...`)**, **Live 60fps Gaussian Blur & Mosaic Privacy Boxes**, **Rectangles / Highlighters**, **Ellipses**, **Lines**, and **Vietnamese UTF-8 Text Labels** rendered natively via macOS **CoreText** at full export resolution.
- **Brand Image Logo Library (`L`)**: Persistent saved PNG/WebP/JPG logos, direct viewport drag & scale or 9 quick anchor presets + diagonal **Tile** watermark mode, opacity, rotation, and 4 blend modes (`normal`, `multiply`, `screen`, `soft_light`) across both Develop and Folder Batch Studio.

### 4. Apple Silicon Local AI Studio (`< 1.5 GB` Peak RAM, 100% Commercial-Safe)
- **Apple Vision ANE Pixel-Accurate Masking**: Hardware-accelerated Subject, Person, Background, Sky, and Face masks stored compactly with **PackBits RLE**, refined via **Guided-Filter Alpha Matting**, inspected with **Ruby Mask Overlay (`O`)**, edited with **Freehand Mask Brush (`B`)**, and combined via `Add` / `Subtract` / `Intersect` boolean operations.
- **Evoto-Class AI Portrait Studio**: 2-Band Frequency Separation skin/blemish retouching, eye brighten, teeth whitening, face sculpt, and 1-click ANE Batch Sync across portraits.
- **Full-Res AI Retouching & Optics**: Optical AI Lens Blur (depth-aware bokeh), full-resolution Multi-Band **PatchMatch AI Object Removal**, Smart 10-bit Deband, and AI Auto Straighten & Horizon Crop.
- **Strict Commercial-Safe RAM Governor**: Curated local AI model catalog enforces `MAX_AI_RAM_BUDGET_MB = 1400` (`< 1.5 GB`) and strictly excludes non-commercial weights.

### 5. Agentic AI, T-Style Personal Color Learning & Lightroom Migration
- **Multimodal Vision-LLM 2-Pass Self-Critique**: Sends a live rendered preview to a Vision-capable LLM (auto-discovered local `agy-forge`, Ollama, or OpenAI-compatible bridge), diagnoses exposure/color/skin flaws, applies non-destructive edits, and verifies via a second visual pass.
- **T-Style Personal Color Learning (`crates/tphoto-ai/src/tstyle.rs`)**: Local **Ridge Regression** trained privately on your own edited photos (`style_profiles` in SQLite) to learn your signature tonal/color response while preserving per-photo crops and masks — plus non-destructive `match_look_nondestructive` reference look transfer.
- **AI Smart Culling (`crates/tphoto-ai/src/cull.rs`)**: Apple Vision ANE Eye Sharpness & Blink detection combined with perceptual **dHash Burst Grouping** to surface the sharpest keeper in every burst.
- **Lightroom Classic `.lrcat` Importer**: Read-only SQLite importer (`crates/tphoto-ai/src/lrcat.rs`) reading star ratings, pick/reject flags, color labels, and Lua develop settings directly from existing `.lrcat` catalogs.

### 6. Computational Merge, Live Tethering, WebMIDI & Open `.tplugin` SDK v1.0
- **Parallel Rayon Computational Photography (`crates/tphoto-engine/src/merge.rs`)**:
  - **HDR Exposure Fusion** (Mertens contrast/saturation/well-exposedness weighting)
  - **Focus Stacking** (Laplacian sharpness map selection)
  - **Horizontal Panorama Stitching** (NCC overlap alignment + cosine feather blending)
- **Live Tethered Shooting**: Folder watcher (`start_tether_watch`) auto-importing RAW/JPEG captures straight from camera tethering utilities into the live Develop viewport via `tether-photo-imported` events.
- **Hardware MIDI Controller (`src/engine/midiController.ts`)**: Native **WebMIDI** support for Loupedeck / MIDI2LR / Behringer X-Touch controllers with CC 1–9 Develop knob bindings, live **MIDI Learn**, and Note C3–F3 Undo/Redo/Pick/Reject triggers.
- **152 Built-in Presets + 24 Built-in Plugins + Open `.tplugin` SDK v1.0 (`crates/tphoto-plugins/src/sdk.rs`)**: Zero proprietary third-party files committed to git; 1-click import/export of `.xmp`, `.lrtemplate`, `.cube`, `.3dl`, `.look`, and open `.tplugin` JSON plugin bundles with custom sliders, Film Lab params, and Effect Stack layers.

### 7. Native 40-Tool Rust MCP 3.0 Server (`t-photo-mcp`), Concurrent Muse Remote MCP & 22-Action Live Bridge
- **Bearer-Authenticated Live Bridge (`127.0.0.1:37421`)**: Enforces per-install `bridge.token` Bearer authentication (`401` on missing/invalid token), strict `Host`/`Origin` validation, `4 MB` payload cap, and **22 real-time Studio actions** (`get_state`, `apply_preset`, `apply_plugin`, `set_params`, `ai_prompt`, `reset`, `open_photo`, `set_mode`, `import_photos`, `auto_enhance`, `auto_straighten_crop`, `ai_generate_mask`, `ai_remove_object_in_place`, `restore_original`, `add_markup`, `clear_markup`, `set_logo`, `save_preset`, `export_active`, `run_folder_batch`, `undo`, `redo`).
- **Concurrent Muse Remote MCP (`127.0.0.1:54834/muse/mcp`)**: Bounded multi-threaded Streamable HTTP (`2025-03-26`) server with 256-bit `0600` Bearer auth, Host/Origin allowlist, 3-tier permissions (`read_only` / `safe_control` / `full`), **1-Click Enable Full Access + Copy Muse JSON Config** in AI & MCP Hub, and headless CLI mode (`t-photo-mcp --serve-muse --enable-full`) when the desktop GUI is closed.
- **40 MCP 3.0 Tools + 4 Live Resources** (`tphoto://presets/catalog`, `tphoto://plugins/catalog`, `tphoto://logos/catalog`, `tphoto://studio/state`):
  - **Core Develop & Presets (14):** `list_presets` (built-in + SQLite user & Adobe presets), `list_plugins`, `analyze_image`, `apply_preset`, `apply_plugin`, `develop_image`, `ai_auto_enhance`, `ai_edit_by_prompt`, `import_xmp_preset`, `export_xmp_preset`, `export_cube_lut`, `batch_process`, `color_match`, `studio_live_command`
  - **MCP 2.0 Vision, Catalog, AI & T-Style (16):** `render_preview_image`, `compare_before_after_metrics`, `catalog_query`, `catalog_update_metadata`, `catalog_semantic_search`, `catalog_import_lrcat`, `ai_cull_folder`, `ai_create_mask`, `ai_remove_object`, `ai_match_look_nondestructive`, `train_personal_style`, `apply_personal_style`, `batch_smart_export`, `list_luts`, `apply_lut`, `ai_auto_horizon_crop`
  - **MCP 3.0 Batch Studio, Brand Logo, Markup & Catalog Ops (10):** `batch_folder_pipeline`, `list_brand_logos`, `import_brand_logo`, `apply_logo_overlay`, `add_markup_annotations`, `clear_markup_annotations`, `save_custom_preset`, `catalog_import_photos`, `catalog_manage_collections`, `list_style_profiles`

```json
{
  "mcpServers": {
    "t-photo": {
      "command": "/Applications/T-Photo.app/Contents/MacOS/t-photo-mcp",
      "args": []
    }
  }
}
```

---

## Build and verify on Apple Silicon

Use a current Rust toolchain with the `aarch64-apple-darwin` target, Xcode command line tools, Tauri CLI v2, Node.js 22+, pnpm and Python 3. Install Google Chrome in Applications for the browser tests.

```bash
pnpm install --frozen-lockfile
pnpm run build
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace -- --nocapture
node scripts/studio-test.mjs
./scripts/build-macos.sh
node scripts/smoke-test.mjs
```

The build script generates `target/aarch64-apple-darwin/release/bundle/macos/T-Photo.app`, embeds the MCP executable, verifies the generated Info.plist and checks the ad-hoc signature. This is a local build without Developer ID notarization.

The smoke test runs an isolated Muse server on an ephemeral port with a temporary data directory. It never enables remote access in the desktop application. With the installed app running on its default ports, use `node scripts/smoke-test.mjs --installed` to check both installed binaries, Bridge and the current Muse policy. An authenticated disabled response is expected when remote access is off.
