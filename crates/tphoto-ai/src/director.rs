// language: Rust, file: crates/tphoto-ai/src/director.rs, target: macOS aarch64
use serde::{Deserialize, Serialize};
use tphoto_engine::analysis::{compute_auto_enhance, ImageAnalysis};
use tphoto_engine::params::{ColorWheel, DevelopParams};
use tphoto_presets::catalog::find_builtin_preset;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiEditSuggestion {
    pub params: DevelopParams,
    pub explanation: String,
    pub matched_intents: Vec<String>,
    pub recommended_preset_ids: Vec<String>,
    pub provider: String, // "local-director" | "llm-bridge"
}

fn has_any(text: &str, keys: &[&str]) -> bool {
    keys.iter().any(|k| text.contains(k))
}

/// Instant offline Vietnamese & English AI Photo Director.
/// Understands compound artistic directions ("nét căng, màu Đà Lạt ấm nhẹ, mịn da, kéo mây")
/// and combines histogram scene awareness with real Lightroom Develop adjustments.
pub fn interpret_prompt_locally(
    prompt: &str,
    base: &DevelopParams,
    analysis: Option<&ImageAnalysis>,
) -> AiEditSuggestion {
    let low = prompt.to_lowercase();
    let mut next = base.clone();
    let mut intents: Vec<String> = Vec::new();
    let mut recommended_presets: Vec<String> = Vec::new();

    // 0. Reset / auto baseline if requested
    if has_any(&low, &["reset", "gốc", "về ban đầu", "mặc định"]) {
        next = DevelopParams::default();
        next.crop = base.crop;
        intents.push("Khôi phục thông số gốc".to_string());
    }

    if has_any(
        &low,
        &[
            "auto",
            "tự động",
            "cân bằng",
            "đẹp lên",
            "tối ưu",
            "enhance",
            "fix",
        ],
    ) {
        if let Some(a) = analysis {
            let auto = compute_auto_enhance(a);
            next = next.apply_look_preserving_crop(&auto, 100.0);
        } else {
            next.contrast = (next.contrast + 14.0).clamp(-100.0, 100.0);
            next.highlights = (next.highlights - 22.0).clamp(-100.0, 100.0);
            next.shadows = (next.shadows + 22.0).clamp(-100.0, 100.0);
            next.vibrance = (next.vibrance + 16.0).clamp(-100.0, 100.0);
        }
        intents.push("AI Auto cân bằng sáng tối & màu".to_string());
        recommended_presets.push("crisp-ultra-studio-hd".to_string());
    }

    // 1. Named style / film / signature presets
    let style_map: &[(&[&str], &str, &str)] = &[
        (
            &["đà lạt", "da lat", "dalat", "sương mờ"],
            "vn-dalat-mist",
            "Phong cách phim Đà Lạt sương mờ",
        ),
        (
            &["hội an", "hoi an", "hoian", "đèn lồng"],
            "vn-hoian-lantern",
            "Màu vàng hoàng hôn Hội An",
        ),
        (
            &["sài gòn", "sai gon", "saigon", "cyber", "neon"],
            "vn-saigon-neon",
            "Sài Gòn đêm Neon điện ảnh",
        ),
        (
            &["hà nội", "ha noi", "hanoi", "thu vàng"],
            "vn-hanoi-autumn",
            "Hà Nội thu vàng hoài niệm",
        ),
        (
            &["cà phê", "ca phe", "coffee", "phin"],
            "vn-cafe-phin",
            "Tông cà phê phin ấm trầm",
        ),
        (
            &["phú quốc", "phu quoc", "biển", "beach", "aqua"],
            "vn-phuquoc-aqua",
            "Biển xanh trong Phú Quốc",
        ),
        (
            &["nhật", "japan", "tokyo", "pastel"],
            "asia-japanese-pastel",
            "Phim Nhật trong sáng pastel",
        ),
        (
            &["fuji", "classic chrome"],
            "fuji-classic-chrome",
            "Fujifilm Classic Chrome",
        ),
        (&["velvia"], "fuji-velvia-50", "Fujifilm Velvia 50 Vivid"),
        (&["portra"], "kodak-portra-400", "Kodak Portra 400 Film"),
        (
            &["gold 200", "kodak gold"],
            "kodak-gold-200",
            "Kodak Gold 200 Vintage",
        ),
        (
            &["cinestill", "800t", "halation"],
            "cinestill-800t",
            "CineStill 800T Halation 35mm",
        ),
        (
            &[
                "teal",
                "orange",
                "điện ảnh",
                "cinematic",
                "hollywood",
                "phim rạp",
            ],
            "cine-teal-orange",
            "Cinematic Teal & Orange",
        ),
        (
            &["hàn quốc", "korean", "glass skin"],
            "portrait-korean-glass",
            "Korean Glass Skin chân dung",
        ),
        (
            &["vogue", "thời trang", "fashion"],
            "portrait-vogue-crisp",
            "High-Fashion Vogue sắc nét",
        ),
        (
            &["cưới", "wedding", "trong trẻo"],
            "wed-timeless-ivory",
            "Ảnh cưới trong sáng Ivory",
        ),
        (
            &[
                "đen trắng",
                "black and white",
                "b&w",
                "bw",
                "monochrome",
                "leica mono",
            ],
            "bw-leica-monochrom",
            "Leica Monochrom Đen Trắng",
        ),
        (
            &["món ăn", "đồ ăn", "food", "ẩm thực"],
            "food-michelin-pop",
            "Food Michelin nổi bật",
        ),
        (
            &[
                "sản phẩm",
                "product",
                "shopee",
                "thương mại",
                "studio white",
            ],
            "product-luxury-minimal",
            "Sản phẩm thương mại sắc nét",
        ),
    ];

    for (keywords, preset_id, label) in style_map {
        if has_any(&low, keywords) {
            if let Some(preset) = find_builtin_preset(preset_id) {
                next = next.apply_look_preserving_crop(&preset.params, 92.0);
                intents.push((*label).to_string());
                recommended_presets.push(preset.id);
                break;
            }
        }
    }

    // 2. Crispness / Sharpness ("nét căng", "rõ nét", "crisp", "sharp")
    if has_any(
        &low,
        &[
            "nét",
            "crisp",
            "sharp",
            "rõ",
            "chi tiết",
            "hd",
            "4k",
            "trong trẻo",
            "trong",
        ],
    ) {
        next.texture = (next.texture + 22.0).clamp(-100.0, 100.0);
        next.clarity = (next.clarity + 20.0).clamp(-100.0, 100.0);
        next.dehaze = (next.dehaze + 12.0).clamp(-100.0, 100.0);
        next.detail.sharpen_amount =
            (next.detail.sharpen_amount.max(18.0) + 46.0).clamp(0.0, 150.0);
        next.detail.sharpen_masking = 22.0;
        intents.push("Tăng nét căng & độ trong chi tiết".to_string());
        recommended_presets.push("crisp-ultra-studio-hd".to_string());
    }

    // 3. Brightness & Exposure
    if has_any(
        &low,
        &[
            "sáng hơn",
            "tăng sáng",
            "nâng sáng",
            "brighter",
            "bright",
            "airy",
        ],
    ) {
        next.exposure = (next.exposure + 0.42).clamp(-5.0, 5.0);
        next.shadows = (next.shadows + 24.0).clamp(-100.0, 100.0);
        intents.push("Nâng sáng tổng thể & mở vùng tối".to_string());
    } else if has_any(
        &low,
        &["tối hơn", "giảm sáng", "trầm", "moody", "dark", "deep"],
    ) {
        next.exposure = (next.exposure - 0.30).clamp(-5.0, 5.0);
        next.blacks = (next.blacks - 16.0).clamp(-100.0, 100.0);
        next.effects.vignette_amount = (next.effects.vignette_amount - 18.0).clamp(-100.0, 100.0);
        intents.push("Tạo chiều sâu trầm moody & tối viền nhẹ".to_string());
    }

    if has_any(&low, &["vùng tối", "shadows", "kéo tối", "cứu tối"]) {
        next.shadows = (next.shadows + 36.0).clamp(-100.0, 100.0);
        intents.push("Kéo sáng chi tiết vùng tối (Shadows +36)".to_string());
    }
    if has_any(
        &low,
        &[
            "cháy sáng",
            "vùng sáng",
            "highlights",
            "cứu trời",
            "kéo mây",
        ],
    ) {
        next.highlights = (next.highlights - 44.0).clamp(-100.0, 100.0);
        next.dehaze = (next.dehaze + 14.0).clamp(-100.0, 100.0);
        intents.push("Phục hồi vùng sáng & chi tiết mây trời".to_string());
    }

    // 4. Temperature / Color mood
    if has_any(
        &low,
        &[
            "ấm",
            "warm",
            "nắng",
            "vàng",
            "golden",
            "hoàng hôn",
            "sunset",
        ],
    ) {
        next.temperature = (next.temperature + 16.0).clamp(-100.0, 100.0);
        next.color_grading.highlights = ColorWheel::new(38.0, 18.0, 2.0);
        intents.push("Tăng sắc ấm nắng chiều & highlight hổ phách".to_string());
    } else if has_any(
        &low,
        &["lạnh", "mát", "cool", "cold", "xanh", "nordic", "winter"],
    ) {
        next.temperature = (next.temperature - 16.0).clamp(-100.0, 100.0);
        next.color_grading.shadows = ColorWheel::new(212.0, 18.0, 0.0);
        intents.push("Chuyển tông lạnh mát & bóng xanh điện ảnh".to_string());
    }

    // 5. Portrait skin retouch
    if has_any(
        &low,
        &[
            "da",
            "skin",
            "mịn",
            "chân dung",
            "portrait",
            "mặt",
            "beauty",
        ],
    ) {
        next.detail.skin_smooth = (next.detail.skin_smooth + 42.0).clamp(0.0, 100.0);
        next.hsl.luminance.orange = (next.hsl.luminance.orange + 14.0).clamp(-100.0, 100.0);
        next.hsl.saturation.orange = (next.hsl.saturation.orange - 8.0).clamp(-100.0, 100.0);
        intents.push("Làm mịn & bật sáng tông da tự nhiên".to_string());
        recommended_presets.push("portrait-porcelain-skin".to_string());
    }

    // 6. Denoise
    if has_any(&low, &["nhiễu", "noise", "denoise", "mượt ảnh đêm", "iso"]) {
        next.detail.noise_luminance = (next.detail.noise_luminance + 46.0).clamp(0.0, 100.0);
        next.detail.noise_color = (next.detail.noise_color + 52.0).clamp(0.0, 100.0);
        intents.push("Khử nhiễu ISO cao bảo toàn cạnh".to_string());
    }

    // 7. Film grain, matte fade, glow, vibrant
    if has_any(
        &low,
        &["hạt phim", "grain", "film", "analog", "vintage", "cổ điển"],
    ) {
        next.effects.grain_amount = (next.effects.grain_amount + 20.0).clamp(0.0, 100.0);
        next.effects.fade = (next.effects.fade + 10.0).clamp(0.0, 100.0);
        intents.push("Thêm hạt phim nhựa 35mm & lớp matte dịu".to_string());
    }
    if has_any(&low, &["mơ màng", "glow", "orton", "dream", "lung linh"]) {
        next.effects.orton_glow = (next.effects.orton_glow + 32.0).clamp(0.0, 100.0);
        intents.push("Hiệu ứng hào quang mơ màng Orton Glow".to_string());
    }
    if has_any(
        &low,
        &["rực", "vivid", "tươi", "vibrant", "sống động", "pop"],
    ) {
        next.vibrance = (next.vibrance + 26.0).clamp(-100.0, 100.0);
        next.contrast = (next.contrast + 12.0).clamp(-100.0, 100.0);
        intents.push("Tăng độ rực màu sống động (Vibrance +26)".to_string());
    }
    if has_any(&low, &["nhạt", "matte", "tối giản", "muted", "desat"]) {
        next.saturation = (next.saturation - 20.0).clamp(-100.0, 100.0);
        next.effects.fade = (next.effects.fade + 14.0).clamp(0.0, 100.0);
        intents.push("Giảm bão hoà tạo chất màu tối giản sang trọng".to_string());
    }

    // Fallback smart polish if prompt had unrecognized phrasing
    if intents.is_empty() {
        if let Some(a) = analysis {
            let auto = compute_auto_enhance(a);
            next = next.apply_look_preserving_crop(&auto, 90.0);
        } else {
            next.contrast = (next.contrast + 14.0).clamp(-100.0, 100.0);
            next.highlights = (next.highlights - 18.0).clamp(-100.0, 100.0);
            next.shadows = (next.shadows + 18.0).clamp(-100.0, 100.0);
            next.clarity = (next.clarity + 12.0).clamp(-100.0, 100.0);
            next.vibrance = (next.vibrance + 16.0).clamp(-100.0, 100.0);
            next.detail.sharpen_amount = (next.detail.sharpen_amount + 32.0).clamp(0.0, 150.0);
        }
        intents.push("Tự động cân chỉnh chuyên nghiệp (Smart Studio Polish)".to_string());
        recommended_presets.push("crisp-natural-pro".to_string());
    }

    recommended_presets.sort();
    recommended_presets.dedup();

    let explanation = format!(
        "T-Photo AI Director đã áp dụng {} tinh chỉnh: {}.",
        intents.len(),
        intents.join(" · ")
    );

    AiEditSuggestion {
        params: next,
        explanation,
        matched_intents: intents,
        recommended_preset_ids: recommended_presets,
        provider: "local-director".to_string(),
    }
}
