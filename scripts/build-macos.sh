#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
target=aarch64-apple-darwin
release="${CARGO_TARGET_DIR:-target}/$target/release"
app="$release/bundle/macos/T-Photo.app"
pnpm run build
cargo build --locked --release --target "$target" -p t-photo -p tphoto-mcp --features tauri/custom-protocol
cargo tauri bundle --bundles app --target "$target" --no-sign --ci
ditto "$release/t-photo-mcp" "$app/Contents/MacOS/t-photo-mcp"
for bin in t-photo t-photo-mcp; do
  lipo -verify_arch arm64 "$app/Contents/MacOS/$bin"
done
# Tauri generates Info.plist from the bundle configuration. Verify the actual artifact.
python3 - "$app/Contents/Info.plist" <<'PY'
import json, plistlib, sys
with open(sys.argv[1], 'rb') as source:
    info = plistlib.load(source)
with open("src-tauri/tauri.conf.json") as source:
    config = json.load(source)
with open("package.json") as source:
    version = json.load(source)["version"]
assert info["CFBundleShortVersionString"] == config["version"] == version
assert info["CFBundleVersion"] == version
extensions = {e for doc in info["CFBundleDocumentTypes"] for e in doc["CFBundleTypeExtensions"]}
assert extensions == set(config["bundle"]["fileAssociations"][0]["ext"])
assert set("jpg jpeg png heic avif webp tif tiff dng cr3 nef arw raf orf rw2".split()) <= extensions
print("Verified Info.plist", version, len(extensions), "extensions")
PY
codesign --force --sign - "$app/Contents/MacOS/t-photo-mcp"
codesign --force --deep --sign - "$app"
codesign --verify --deep --strict --verbose=2 "$app"
printf 'Ready: %s\n' "$app"
