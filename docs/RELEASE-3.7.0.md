# T-Photo 3.7.0 verification notes

## Desktop workflow

Tauri generates the bundle version and document declarations from `tauri.conf.json`. The packaging script checks both version keys and all 17 extensions in the resulting Info.plist. The queue accepts existing supported image files, resolves paths and deduplicates them in arrival order. Directories continue to use the folder import workflow. RAW decoding depends on camera support in the installed macOS image frameworks.

The React regression test runs the studio in Chrome with mocked Tauri IPC. It delays one preview until another image has loaded, edits exposure on both images, checks both saves, forces WebGL context loss and sends a pending file event. This isolates UI ordering from the speed of disk, SQLite and the native decoder.

## Rendering and export

The Rust integration suite renders the same input through Chrome/Metal and the CPU pipeline. Use `--nocapture` to see each case and check for skipped prerequisites. The optional Photoshop look case depends on local LUT availability. On the release machine all 21 cases ran. An isolated capture of each engine’s RGB output at e625d7d and 3.7.0 produced 42 byte-identical before/after pairs across the 21 cases. The reported mean absolute error and peak difference matched the pre-upgrade baseline in every case. Maximum mean absolute error was 0.87 on the 0–255 scale. A rotated crop had a peak difference of 65. The test permits numerical differences between GPU and CPU. A separate assertion requires identical RGBA bytes before and after context recovery with a loaded LUT.

The native bridge checks buffer dimensions before allocation, validates image extents before integer conversion and guards Core Graphics and Core Text allocations. Rust validates slice lengths and releases native storage on failed copies. The Objective-C helper returning a created CGImage explicitly transfers ownership. Static analysis and tests cover these paths. Long-running Instruments leak profiling and physical display sleep/wake testing are separate checks.

Batch exports use a same-directory temporary file and a no-replace publish operation. Two concurrent workers requesting the same name each receive a distinct output. The export test checks that an existing file survives. PNG and TIFF preserve the requested 16-bit depth in fallback encoding. ISO HDR JPEG needs macOS 15 or later and is checked with ImageIO before the file becomes visible.

## Local access and permissions

The Bridge restricts Host and Origin to the local app and loopback, bounds its worker pool and checks Bearer credentials on commands. The Muse route enforces authentication and the configured enable switch. Forwarded requests and browser requests with an Origin on the local MCP route use the same gate. Origin-less local CLI clients retain their existing access to `/mcp`. Safe Control uses an explicit allowlist. HTTP bodies and individual stdio messages are bounded at 4 MiB.

The asset protocol serves cached previews, thumbnails and library logos. Recursive folder scans skip linked entries. Output protection covers path components and file replacement. It is not an operating system sandbox. Full access tools can still read local files and write selected destinations with the permissions of the current account.

The smoke test verifies the public schemas, both MCP transports, credential file permissions, an oversized stdio line followed by a valid request and nine export modes on supported macOS versions. Schema coverage does not exercise every live edit action. Test inputs are local application resources and generated pixels.
