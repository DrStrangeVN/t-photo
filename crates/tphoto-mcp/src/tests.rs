// language: Rust, file: crates/tphoto-mcp/src/tests.rs, target: macOS aarch64
use crate::handle_mcp_request;
use image::{Rgb, RgbImage};
use serde_json::json;

#[test]
fn mcp_initialize_and_list_14_tools() {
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
    assert_eq!(tools.len(), 14);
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
