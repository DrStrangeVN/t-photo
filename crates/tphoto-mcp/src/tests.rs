// language: Rust, file: crates/tphoto-mcp/src/tests.rs, target: macOS aarch64
use crate::handle_mcp_request;
use image::{Rgb, RgbImage};
use serde_json::json;

#[test]
fn mcp_initialize_and_list_30_tools() {
    let init = handle_mcp_request(&json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {}
    }))
    .expect("init response");
    assert_eq!(init["result"]["serverInfo"]["name"], "t-photo-mcp");

    let list = handle_mcp_request(&json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/list"
    }))
    .expect("tools list");
    let tools = list["result"]["tools"].as_array().expect("tools array");
    assert_eq!(tools.len(), 30);
}

#[test]
fn mcp_end_to_end_image_develop_xmp_and_cube_lut_export() {
    let dir = std::env::temp_dir().join(format!("tphoto_mcp_test_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("mkdir");
    let src = dir.join("in.png");
    let dst = dir.join("out.jpg");
    let xmp_dst = dir.join("grade.xmp");
    let lut_dst = dir.join("grade.cube");

    let img = RgbImage::from_fn(48, 36, |x, y| Rgb([(x * 4) as u8, (y * 6) as u8, 120]));
    img.save(&src).expect("save src");

    let preset_res = handle_mcp_request(&json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "tools/call",
        "params": {
            "name": "apply_preset",
            "arguments": {
                "input_path": src.display().to_string(),
                "output_path": dst.display().to_string(),
                "preset": "vn-dalat-mist",
                "amount": 100
            }
        }
    }))
    .expect("apply preset resp");
    assert_eq!(preset_res["result"]["isError"], false);
    assert!(dst.exists());

    let xmp_res = handle_mcp_request(&json!({
        "jsonrpc": "2.0",
        "id": 4,
        "method": "tools/call",
        "params": {
            "name": "export_xmp_preset",
            "arguments": {
                "output_path": xmp_dst.display().to_string(),
                "name": "Dalat MCP Export",
                "preset_id": "vn-dalat-mist"
            }
        }
    }))
    .expect("export xmp resp");
    assert_eq!(xmp_res["result"]["isError"], false);
    assert!(xmp_dst.exists());

    let lut_res = handle_mcp_request(&json!({
        "jsonrpc": "2.0",
        "id": 5,
        "method": "tools/call",
        "params": {
            "name": "export_cube_lut",
            "arguments": {
                "output_path": lut_dst.display().to_string(),
                "title": "Dalat LUT",
                "preset_id": "vn-dalat-mist",
                "size": 9
            }
        }
    }))
    .expect("export cube resp");
    assert_eq!(lut_res["result"]["isError"], false);
    assert!(lut_dst.exists());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn mcp_v2_render_preview_image_block_metrics_look_match_and_horizon() {
    let dir = std::env::temp_dir().join(format!("tphoto_mcp_v2_test_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("mkdir");
    let src = dir.join("src.png");
    let ref_img = dir.join("ref.png");

    let img = RgbImage::from_fn(64, 48, |x, y| {
        Rgb([(x * 3 + 30) as u8, (y * 4 + 20) as u8, 110])
    });
    let ref_warm = RgbImage::from_fn(64, 48, |x, y| {
        Rgb([(x * 2 + 120) as u8, (y * 2 + 95) as u8, 60])
    });
    img.save(&src).expect("save src");
    ref_warm.save(&ref_img).expect("save ref");

    // 1. render_preview_image must emit native MCP content[1].type == "image"
    let preview = handle_mcp_request(&json!({
        "jsonrpc": "2.0",
        "id": 10,
        "method": "tools/call",
        "params": {
            "name": "render_preview_image",
            "arguments": {
                "input_path": src.display().to_string(),
                "preset": "vn-dalat-mist",
                "max_edge": 256
            }
        }
    }))
    .expect("render preview");
    assert_eq!(preview["result"]["isError"], false);
    let content = preview["result"]["content"]
        .as_array()
        .expect("content array");
    assert!(
        content.iter().any(|c| c["type"] == "image"
            && c["mimeType"] == "image/jpeg"
            && !c["data"].as_str().unwrap_or("").is_empty()),
        "render_preview_image must return a native MCP image content block"
    );

    // 2. compare_before_after_metrics
    let metrics = handle_mcp_request(&json!({
        "jsonrpc": "2.0",
        "id": 11,
        "method": "tools/call",
        "params": {
            "name": "compare_before_after_metrics",
            "arguments": {
                "input_path": src.display().to_string(),
                "preset": "kodak-2383-print"
            }
        }
    }))
    .expect("metrics");
    assert_eq!(metrics["result"]["isError"], false);

    // 3. ai_match_look_nondestructive
    let look = handle_mcp_request(&json!({
        "jsonrpc": "2.0",
        "id": 12,
        "method": "tools/call",
        "params": {
            "name": "ai_match_look_nondestructive",
            "arguments": {
                "input_path": src.display().to_string(),
                "reference_path": ref_img.display().to_string(),
                "strength": 100
            }
        }
    }))
    .expect("look match");
    assert_eq!(look["result"]["isError"], false);

    // 4. list_luts & ai_auto_horizon_crop
    let luts = handle_mcp_request(&json!({
        "jsonrpc": "2.0",
        "id": 13,
        "method": "tools/call",
        "params": { "name": "list_luts", "arguments": {} }
    }))
    .expect("list luts");
    assert_eq!(luts["result"]["isError"], false);

    let horizon = handle_mcp_request(&json!({
        "jsonrpc": "2.0",
        "id": 14,
        "method": "tools/call",
        "params": {
            "name": "ai_auto_horizon_crop",
            "arguments": { "input_path": src.display().to_string() }
        }
    }))
    .expect("auto horizon");
    assert_eq!(horizon["result"]["isError"], false);

    let _ = std::fs::remove_dir_all(&dir);
}
