// language: Rust, file: crates/tphoto-plugins/src/builtin.rs, target: macOS aarch64
use image::RgbImage;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tphoto_engine::analysis::{analyze_image, compute_auto_enhance};
use tphoto_engine::params::{ColorWheel, CurvePoint, DevelopParams, LocalMask, MaskShape};

#[derive(Debug, Error)]
pub enum PluginError {
    #[error("Plugin not found: {0}")]
    NotFound(String),

    #[error("Plugin I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Invalid custom plugin manifest: {0}")]
    Manifest(#[from] serde_json::Error),

    #[error("Engine error: {0}")]
    Engine(#[from] tphoto_engine::EngineError),
}

pub type Result<T> = std::result::Result<T, PluginError>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginInfo {
    pub id: String,
    pub name: String,
    pub category: String,
    pub badge: String,
    pub description: String,
    pub requires_reference: bool,
    pub supports_intensity: bool,
    pub source: String, // "builtin" | "user"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginApplyResult {
    pub plugin_id: String,
    pub plugin_name: String,
    pub params: DevelopParams,
    pub summary: String,
    pub upscale_2x_requested: bool,
}

/// Complete catalog of 24 built-in One-Click Pro Plugins ("Ấn Là Đẹp Nét").
pub fn builtin_plugins() -> Vec<PluginInfo> {
    vec![
        PluginInfo {
            id: "ai-auto-enhance".into(),
            name: "AI Pro Auto Enhance".into(),
            category: "AI Magic".into(),
            badge: "1-Click".into(),
            description: "Phân tích Histogram + ánh sáng + màu gốc, tự động cân bằng sáng tối, khử mù và bật màu da đẹp tự nhiên.".into(),
            requires_reference: false,
            supports_intensity: true,
            source: "builtin".into(),
        },
        PluginInfo {
            id: "ultra-crisp-hd".into(),
            name: "Instant Ultra Crisp HD (Nét Căng)".into(),
            category: "Detail & Sharp".into(),
            badge: "Nét Căng".into(),
            description: "Tăng nét đa tầng không gắt viền (Unsharp Mask + Micro Texture + Clarity + Dehaze nhẹ) giúp ảnh trong vắt tức thì.".into(),
            requires_reference: false,
            supports_intensity: true,
            source: "builtin".into(),
        },
        PluginInfo {
            id: "portrait-skin-glow".into(),
            name: "Portrait Skin Glow & Retouch".into(),
            category: "Portrait".into(),
            badge: "Da Mịn".into(),
            description: "Tách tần số làm mịn da thông minh giữ nguyên mắt & tóc sắc nét, sáng da nhẹ và ánh sáng mềm studio.".into(),
            requires_reference: false,
            supports_intensity: true,
            source: "builtin".into(),
        },
        PluginInfo {
            id: "cinema-halation-35mm".into(),
            name: "Cinema 35mm Halation & Film".into(),
            category: "Cinema".into(),
            badge: "35mm".into(),
            description: "Mô phỏng phim nhựa 35mm cao cấp: quầng đỏ halation quanh nguồn sáng, đường cong Kodak 2383 và hạt bạc mịn.".into(),
            requires_reference: false,
            supports_intensity: true,
            source: "builtin".into(),
        },
        PluginInfo {
            id: "hdr-fusion-boost".into(),
            name: "HDR Fusion Dynamic Recovery".into(),
            category: "Tone & Light".into(),
            badge: "HDR".into(),
            description: "Cứu chi tiết vùng sáng cháy & vùng tối sâu đồng thời, mở dải tương phản rộng như máy ảnh medium format.".into(),
            requires_reference: false,
            supports_intensity: true,
            source: "builtin".into(),
        },
        PluginInfo {
            id: "ai-denoise-pro".into(),
            name: "AI Smart Denoise Pro".into(),
            category: "Detail & Sharp".into(),
            badge: "Khử Nhiễu".into(),
            description: "Lọc nhiễu ISO cao bảo toàn cạnh (Bilateral Edge-Preserving) cho ảnh chụp đêm & thiếu sáng cực sạch.".into(),
            requires_reference: false,
            supports_intensity: true,
            source: "builtin".into(),
        },
        PluginInfo {
            id: "sky-drama-enhancer".into(),
            name: "Sky Drama & Cloud Sculpt".into(),
            category: "Landscape".into(),
            badge: "Mask AI".into(),
            description: "Tự động tạo mặt nạ bầu trời thông minh: kéo mây nổi khối, xanh sâu bầu trời và giữ nguyên mặt đất tươi sáng.".into(),
            requires_reference: false,
            supports_intensity: true,
            source: "builtin".into(),
        },
        PluginInfo {
            id: "golden-hour-relight".into(),
            name: "Golden Hour Sun Relight".into(),
            category: "Tone & Light".into(),
            badge: "Ánh Nắng".into(),
            description: "Bổ sung nguồn nắng chiều hổ phách dịu ấm từ góc trên kèm quầng sáng điện ảnh mượt mà.".into(),
            requires_reference: false,
            supports_intensity: true,
            source: "builtin".into(),
        },
        PluginInfo {
            id: "dehaze-atmospheric".into(),
            name: "Dehaze & Crystal Clear".into(),
            category: "Detail & Sharp".into(),
            badge: "Trong Trẻo".into(),
            description: "Loại bỏ sương mù, khói bụi và độ đục ảnh phong cảnh/ngoại cảnh ngay lập tức bằng thuật toán Dark-Channel.".into(),
            requires_reference: false,
            supports_intensity: true,
            source: "builtin".into(),
        },
        PluginInfo {
            id: "product-studio-pop".into(),
            name: "Product Commercial Studio Pop".into(),
            category: "Commercial".into(),
            badge: "TMĐT".into(),
            description: "Tối ưu ảnh sản phẩm bán hàng: tương phản sạch, trắng tinh khôi, tăng độ sắc cạnh kim loại/vật liệu.".into(),
            requires_reference: false,
            supports_intensity: true,
            source: "builtin".into(),
        },
        PluginInfo {
            id: "food-appetite-boost".into(),
            name: "Food & Coffee Appetite Boost".into(),
            category: "Commercial".into(),
            badge: "Ẩm Thực".into(),
            description: "Bật sắc ấm hấp dẫn cho món ăn & đồ uống, nổi vân chi tiết và viền tối nhẹ tập trung vào đĩa món.".into(),
            requires_reference: false,
            supports_intensity: true,
            source: "builtin".into(),
        },
        PluginInfo {
            id: "architecture-clean".into(),
            name: "Architecture Crisp & Neutral".into(),
            category: "Commercial".into(),
            badge: "Kiến Trúc".into(),
            description: "Chỉnh màu trung tính chuẩn kiến trúc nội thất, làm sắc đường nét hình học và cân bằng trắng lạnh sạch.".into(),
            requires_reference: false,
            supports_intensity: true,
            source: "builtin".into(),
        },
        PluginInfo {
            id: "bw-fine-art-master".into(),
            name: "B&W Fine Art Zone Master".into(),
            category: "Creative".into(),
            badge: "Fine Art".into(),
            description: "Chuyển đen trắng nghệ thuật 10 vùng sáng Ansel Adams với trộn kênh đỏ/cam/xanh và hạt bạc cổ điển.".into(),
            requires_reference: false,
            supports_intensity: true,
            source: "builtin".into(),
        },
        PluginInfo {
            id: "cyber-night-neon".into(),
            name: "Cyber Night & Neon Reflections".into(),
            category: "Cinema".into(),
            badge: "Đêm Phố".into(),
            description: "Biến ảnh đường phố ban đêm thành khung hình điện ảnh rực rỡ ánh phản chiếu cyan/amber + halation.".into(),
            requires_reference: false,
            supports_intensity: true,
            source: "builtin".into(),
        },
        PluginInfo {
            id: "orton-dream-glow".into(),
            name: "Orton Dreamy Highlight Glow".into(),
            category: "Creative".into(),
            badge: "Mơ Màng".into(),
            description: "Kỹ thuật Michael Orton kết hợp chi tiết sắc nét với lớp hào quang mềm huyền ảo cho phong cảnh & chân dung.".into(),
            requires_reference: false,
            supports_intensity: true,
            source: "builtin".into(),
        },
        PluginInfo {
            id: "matte-editorial-mag".into(),
            name: "Matte Editorial Magazine".into(),
            category: "Creative".into(),
            badge: "Tạp Chí".into(),
            description: "Nâng vùng đen film matte nhẹ nhàng, dịu màu xanh lá và giữ tông da tinh tế chuẩn tạp chí Kinfolk/Vogue.".into(),
            requires_reference: false,
            supports_intensity: true,
            source: "builtin".into(),
        },
        PluginInfo {
            id: "color-match-lab".into(),
            name: "AI Color Match (Style Transfer)".into(),
            category: "AI Magic".into(),
            badge: "Copy Màu".into(),
            description: "Chọn bất kỳ ảnh mẫu nào bạn thích — chuyển toàn bộ bảng màu và không khí ảnh đó sang ảnh của bạn (CIE-LAB).".into(),
            requires_reference: true,
            supports_intensity: true,
            source: "builtin".into(),
        },
        PluginInfo {
            id: "super-resolution-2x".into(),
            name: "Super-Resolution 2x Crisp Upscale".into(),
            category: "AI Magic".into(),
            badge: "2x HD".into(),
            description: "Phóng to gấp đôi độ phân giải (4× số điểm ảnh) với lọc Lanczos3 + phục hồi cạnh sắc nét cho in ấn & crop.".into(),
            requires_reference: false,
            supports_intensity: true,
            source: "builtin".into(),
        },
        PluginInfo {
            id: "chromatic-defringe-pro".into(),
            name: "Optical Lens Defringe Pro".into(),
            category: "Detail & Sharp".into(),
            badge: "Khử Viền Tím".into(),
            description: "Loại bỏ tức thì quang sai viền tím/xanh lá tại rìa ngược sáng và tăng độ nét vi chi tiết chuẩn ống kính G-Master.".into(),
            requires_reference: false,
            supports_intensity: true,
            source: "builtin".into(),
        },
        PluginInfo {
            id: "wong-kar-wai-cinema".into(),
            name: "Wong Kar-wai 90s HK Cinema".into(),
            category: "Cinema".into(),
            badge: "HK 90s".into(),
            description: "Ánh sáng điện ảnh Hồng Kông thập niên 90: bóng tối xanh lục bảo sâu, đèn dây tóc hổ phách, halation 35mm và hạt phim.".into(),
            requires_reference: false,
            supports_intensity: true,
            source: "builtin".into(),
        },
        PluginInfo {
            id: "portrait-eyes-pop".into(),
            name: "AI Portrait Subject & Eyes Pop".into(),
            category: "Portrait".into(),
            badge: "Bật Chủ Thể".into(),
            description: "Tạo mặt nạ chủ thể trung tâm tự động làm sáng khuôn mặt, bật sáng ánh mắt/tóc sắc nét và làm dịu nền xung quanh.".into(),
            requires_reference: false,
            supports_intensity: true,
            source: "builtin".into(),
        },
        PluginInfo {
            id: "aerial-drone-clarity".into(),
            name: "Drone & Aerial Haze Crusher".into(),
            category: "Landscape".into(),
            badge: "Flycam".into(),
            description: "Tối ưu ảnh chụp từ flycam/trên cao: khử mù không khí, tạo mặt nạ bầu trời sâu và bật sắc nước biển xanh ngọc.".into(),
            requires_reference: false,
            supports_intensity: true,
            source: "builtin".into(),
        },
        PluginInfo {
            id: "wedding-creamy-ivory".into(),
            name: "Wedding Creamy Ivory & Skin".into(),
            category: "Portrait".into(),
            badge: "Ảnh Cưới".into(),
            description: "Tông ảnh cưới cao cấp trong sáng: dịu sắc xanh lá gắt, vùng sáng kem mượt, da rạng rỡ và ánh sáng Orton dịu mắt.".into(),
            requires_reference: false,
            supports_intensity: true,
            source: "builtin".into(),
        },
        PluginInfo {
            id: "darkroom-silver-gelatin".into(),
            name: "Silver Gelatin Darkroom Print".into(),
            category: "Creative".into(),
            badge: "Phòng Tối".into(),
            description: "Mô phỏng bản in rọi giấy bạc phòng tối truyền thống với hạt bạc thô hữu cơ, dải xám sâu và viền tối tròn cổ điển.".into(),
            requires_reference: false,
            supports_intensity: true,
            source: "builtin".into(),
        },
    ]
}

/// Apply any built-in plugin onto existing `DevelopParams` (using optional image analysis for adaptive plugins).
pub fn apply_builtin_plugin(
    plugin_id: &str,
    base: &DevelopParams,
    image: Option<&RgbImage>,
    intensity_percent: f32,
) -> Result<PluginApplyResult> {
    let f = (intensity_percent / 100.0).clamp(0.0, 2.0);
    let mut next = base.clone();
    let mut upscale_2x_requested = false;

    let (name, summary) = match plugin_id {
        "ai-auto-enhance" => {
            let auto = if let Some(img) = image {
                let analysis = analyze_image(img);
                compute_auto_enhance(&analysis)
            } else {
                let mut d = DevelopParams {
                    exposure: 0.14,
                    contrast: 16.0,
                    highlights: -24.0,
                    shadows: 22.0,
                    whites: 10.0,
                    blacks: -10.0,
                    clarity: 12.0,
                    dehaze: 10.0,
                    vibrance: 18.0,
                    ..DevelopParams::default()
                };
                d.detail.sharpen_amount = 34.0;
                d
            };
            next = base.apply_look_preserving_crop(&auto, intensity_percent);
            (
                "AI Pro Auto Enhance",
                "Đã tự động tối ưu phơi sáng, tương phản, cân bằng trắng và độ nét theo phân tích Histogram.",
            )
        }
        "ultra-crisp-hd" => {
            next.contrast = (next.contrast + 16.0 * f).clamp(-100.0, 100.0);
            next.highlights = (next.highlights - 18.0 * f).clamp(-100.0, 100.0);
            next.shadows = (next.shadows + 16.0 * f).clamp(-100.0, 100.0);
            next.blacks = (next.blacks - 10.0 * f).clamp(-100.0, 100.0);
            next.texture = (next.texture + 28.0 * f).clamp(-100.0, 100.0);
            next.clarity = (next.clarity + 24.0 * f).clamp(-100.0, 100.0);
            next.dehaze = (next.dehaze + 14.0 * f).clamp(-100.0, 100.0);
            next.vibrance = (next.vibrance + 14.0 * f).clamp(-100.0, 100.0);
            next.detail.sharpen_amount =
                (next.detail.sharpen_amount.max(20.0) + 52.0 * f).clamp(0.0, 150.0);
            next.detail.sharpen_radius = 1.0;
            next.detail.sharpen_masking = 22.0;
            (
                "Instant Ultra Crisp HD (Nét Căng)",
                "Đã kích hoạt tăng nét đa tầng, Clarity + Texture + Dehaze cho ảnh trong sắc nét.",
            )
        }
        "portrait-skin-glow" => {
            next.exposure = (next.exposure + 0.16 * f).clamp(-5.0, 5.0);
            next.highlights = (next.highlights - 22.0 * f).clamp(-100.0, 100.0);
            next.shadows = (next.shadows + 24.0 * f).clamp(-100.0, 100.0);
            next.hsl.luminance.orange = (next.hsl.luminance.orange + 16.0 * f).clamp(-100.0, 100.0);
            next.hsl.saturation.orange =
                (next.hsl.saturation.orange - 10.0 * f).clamp(-100.0, 100.0);
            next.detail.skin_smooth = (next.detail.skin_smooth + 52.0 * f).clamp(0.0, 100.0);
            next.detail.sharpen_amount =
                (next.detail.sharpen_amount.max(10.0) + 32.0 * f).clamp(0.0, 150.0);
            next.detail.sharpen_masking = 42.0;
            next.effects.orton_glow = (next.effects.orton_glow + 14.0 * f).clamp(0.0, 100.0);
            (
                "Portrait Skin Glow & Retouch",
                "Đã làm mịn da giữ nét mắt/tóc, nâng sáng da tự nhiên và làm dịu ánh sáng chân dung.",
            )
        }
        "cinema-halation-35mm" => {
            next.contrast = (next.contrast + 16.0 * f).clamp(-100.0, 100.0);
            next.highlights = (next.highlights - 20.0 * f).clamp(-100.0, 100.0);
            next.lut_id = Some("lut:kodak-2383".to_string());
            next.lut_intensity = (70.0 * f).clamp(0.0, 100.0);
            next.effects.halation = (54.0 * f).clamp(0.0, 100.0);
            next.effects.grain_amount = (22.0 * f).clamp(0.0, 100.0);
            next.effects.vignette_amount = (-16.0 * f).clamp(-100.0, 100.0);
            (
                "Cinema 35mm Halation & Film",
                "Đã áp mô phỏng phim nhựa Kodak 2383 kèm quầng halation 35mm và hạt bạc hữu cơ.",
            )
        }
        "hdr-fusion-boost" => {
            next.highlights = (-68.0 * f).clamp(-100.0, 100.0);
            next.shadows = (64.0 * f).clamp(-100.0, 100.0);
            next.whites = (18.0 * f).clamp(-100.0, 100.0);
            next.blacks = (-18.0 * f).clamp(-100.0, 100.0);
            next.clarity = (next.clarity + 28.0 * f).clamp(-100.0, 100.0);
            next.dehaze = (next.dehaze + 18.0 * f).clamp(-100.0, 100.0);
            next.vibrance = (next.vibrance + 22.0 * f).clamp(-100.0, 100.0);
            next.detail.sharpen_amount = (next.detail.sharpen_amount + 42.0 * f).clamp(0.0, 150.0);
            (
                "HDR Fusion Dynamic Recovery",
                "Đã phục hồi tối đa vùng sáng/tối và mở rộng dải tương phản động HDR.",
            )
        }
        "ai-denoise-pro" => {
            next.detail.noise_luminance =
                (next.detail.noise_luminance + 58.0 * f).clamp(0.0, 100.0);
            next.detail.noise_color = (next.detail.noise_color + 64.0 * f).clamp(0.0, 100.0);
            next.detail.sharpen_amount =
                (next.detail.sharpen_amount.max(18.0) + 22.0 * f).clamp(0.0, 150.0);
            next.detail.sharpen_masking = 52.0;
            (
                "AI Smart Denoise Pro",
                "Đã bật bộ lọc khử nhiễu độ sáng & sắc độ bảo toàn biên sắc nét.",
            )
        }
        "sky-drama-enhancer" => {
            next.masks.retain(|m| m.id != "plugin-sky-drama");
            next.masks.push(LocalMask {
                id: "plugin-sky-drama".to_string(),
                name: "AI Sky Drama".to_string(),
                enabled: true,
                inverted: false,
                opacity: (90.0 * f).clamp(0.0, 100.0),
                combine_op: Default::default(),
                shape: MaskShape::SkyAuto {
                    horizon_y: 0.56,
                    feather: 42.0,
                },
                exposure: -0.55 * f,
                contrast: 22.0 * f,
                highlights: -36.0 * f,
                shadows: 0.0,
                temp: -10.0 * f,
                tint: 4.0 * f,
                saturation: 22.0 * f,
                clarity: 24.0 * f,
                dehaze: 34.0 * f,
                sharpness: 18.0 * f,
            });
            (
                "Sky Drama & Cloud Sculpt",
                "Đã tạo lớp mặt nạ bầu trời thông minh tăng khối mây, chiều sâu và độ trong vùng trời.",
            )
        }
        "golden-hour-relight" => {
            next.temperature = (next.temperature + 14.0 * f).clamp(-100.0, 100.0);
            next.effects.halation = (next.effects.halation + 26.0 * f).clamp(0.0, 100.0);
            next.masks.retain(|m| m.id != "plugin-golden-sun");
            next.masks.push(LocalMask {
                id: "plugin-golden-sun".to_string(),
                name: "Golden Sun Glow".to_string(),
                enabled: true,
                inverted: false,
                opacity: (82.0 * f).clamp(0.0, 100.0),
                combine_op: Default::default(),
                shape: MaskShape::RadialGradient {
                    center_x: 0.22,
                    center_y: 0.18,
                    radius_x: 0.58,
                    radius_y: 0.48,
                    feather: 85.0,
                },
                exposure: 0.52 * f,
                contrast: -8.0 * f,
                highlights: 16.0 * f,
                shadows: 24.0 * f,
                temp: 44.0 * f,
                tint: 10.0 * f,
                saturation: 18.0 * f,
                clarity: -10.0 * f,
                dehaze: -18.0 * f,
                sharpness: 0.0,
            });
            (
                "Golden Hour Sun Relight",
                "Đã thêm nguồn sáng hoàng hôn vàng ấm từ góc trên kèm tán xạ dịu mắt.",
            )
        }
        "dehaze-atmospheric" => {
            next.dehaze = (next.dehaze + 42.0 * f).clamp(-100.0, 100.0);
            next.clarity = (next.clarity + 20.0 * f).clamp(-100.0, 100.0);
            next.contrast = (next.contrast + 12.0 * f).clamp(-100.0, 100.0);
            next.shadows = (next.shadows + 14.0 * f).clamp(-100.0, 100.0);
            next.detail.sharpen_amount = (next.detail.sharpen_amount + 32.0 * f).clamp(0.0, 150.0);
            (
                "Dehaze & Crystal Clear",
                "Đã khử mù khí quyển mạnh mẽ và cân bằng lại vùng tối rõ nét.",
            )
        }
        "product-studio-pop" => {
            next.exposure = (next.exposure + 0.14 * f).clamp(-5.0, 5.0);
            next.contrast = (next.contrast + 22.0 * f).clamp(-100.0, 100.0);
            next.whites = (next.whites + 20.0 * f).clamp(-100.0, 100.0);
            next.blacks = (next.blacks - 14.0 * f).clamp(-100.0, 100.0);
            next.texture = (next.texture + 28.0 * f).clamp(-100.0, 100.0);
            next.clarity = (next.clarity + 22.0 * f).clamp(-100.0, 100.0);
            next.vibrance = (next.vibrance + 16.0 * f).clamp(-100.0, 100.0);
            next.detail.sharpen_amount = (next.detail.sharpen_amount + 62.0 * f).clamp(0.0, 150.0);
            (
                "Product Commercial Studio Pop",
                "Đã tối ưu tương phản sạch, trắng sáng và độ nét chi tiết chuẩn ảnh quảng cáo.",
            )
        }
        "food-appetite-boost" => {
            next.temperature = (next.temperature + 12.0 * f).clamp(-100.0, 100.0);
            next.contrast = (next.contrast + 18.0 * f).clamp(-100.0, 100.0);
            next.shadows = (next.shadows + 18.0 * f).clamp(-100.0, 100.0);
            next.texture = (next.texture + 26.0 * f).clamp(-100.0, 100.0);
            next.clarity = (next.clarity + 18.0 * f).clamp(-100.0, 100.0);
            next.vibrance = (next.vibrance + 24.0 * f).clamp(-100.0, 100.0);
            next.hsl.saturation.orange =
                (next.hsl.saturation.orange + 20.0 * f).clamp(-100.0, 100.0);
            next.hsl.saturation.red = (next.hsl.saturation.red + 18.0 * f).clamp(-100.0, 100.0);
            next.effects.vignette_amount = (-18.0 * f).clamp(-100.0, 100.0);
            next.detail.sharpen_amount = (next.detail.sharpen_amount + 54.0 * f).clamp(0.0, 150.0);
            (
                "Food & Coffee Appetite Boost",
                "Đã tăng sắc ấm ngon mắt, vân món ăn sắc nét và viền tập trung trung tâm.",
            )
        }
        "architecture-clean" => {
            next.temperature = (next.temperature - 8.0 * f).clamp(-100.0, 100.0);
            next.contrast = (next.contrast + 20.0 * f).clamp(-100.0, 100.0);
            next.highlights = (next.highlights - 24.0 * f).clamp(-100.0, 100.0);
            next.shadows = (next.shadows + 22.0 * f).clamp(-100.0, 100.0);
            next.texture = (next.texture + 24.0 * f).clamp(-100.0, 100.0);
            next.clarity = (next.clarity + 26.0 * f).clamp(-100.0, 100.0);
            next.saturation = (next.saturation - 12.0 * f).clamp(-100.0, 100.0);
            next.detail.sharpen_amount = (next.detail.sharpen_amount + 56.0 * f).clamp(0.0, 150.0);
            (
                "Architecture Crisp & Neutral",
                "Đã tối ưu đường nét kiến trúc sắc sảo, cân bằng trắng sạch và giữ chi tiết cửa sổ.",
            )
        }
        "bw-fine-art-master" => {
            next.black_and_white = true;
            next.contrast = (34.0 * f).clamp(-100.0, 100.0);
            next.whites = (20.0 * f).clamp(-100.0, 100.0);
            next.blacks = (-22.0 * f).clamp(-100.0, 100.0);
            next.clarity = (26.0 * f).clamp(-100.0, 100.0);
            next.bw_mix.red = 24.0 * f;
            next.bw_mix.orange = 20.0 * f;
            next.bw_mix.blue = -44.0 * f;
            next.effects.grain_amount = (18.0 * f).clamp(0.0, 100.0);
            next.detail.sharpen_amount = (48.0 * f).clamp(0.0, 150.0);
            (
                "B&W Fine Art Zone Master",
                "Đã chuyển sang Đen Trắng nghệ thuật độ tương phản sâu theo hệ 10 vùng sáng.",
            )
        }
        "cyber-night-neon" => {
            next.temperature = (-12.0 * f).clamp(-100.0, 100.0);
            next.tint = (14.0 * f).clamp(-100.0, 100.0);
            next.contrast = (26.0 * f).clamp(-100.0, 100.0);
            next.clarity = (22.0 * f).clamp(-100.0, 100.0);
            next.vibrance = (28.0 * f).clamp(-100.0, 100.0);
            next.calibration.blue_hue = (-38.0 * f).clamp(-100.0, 100.0);
            next.color_grading.shadows = ColorWheel::new(218.0, 26.0 * f, -4.0 * f);
            next.color_grading.highlights = ColorWheel::new(330.0, 18.0 * f, 2.0 * f);
            next.effects.halation = (46.0 * f).clamp(0.0, 100.0);
            next.detail.sharpen_amount = (44.0 * f).clamp(0.0, 150.0);
            (
                "Cyber Night & Neon Reflections",
                "Đã kích hoạt bảng màu phố đêm Cyan/Neon kèm hiệu ứng halation phát sáng.",
            )
        }
        "orton-dream-glow" => {
            next.highlights = (next.highlights - 16.0 * f).clamp(-100.0, 100.0);
            next.shadows = (next.shadows + 18.0 * f).clamp(-100.0, 100.0);
            next.vibrance = (next.vibrance + 14.0 * f).clamp(-100.0, 100.0);
            next.effects.orton_glow = (next.effects.orton_glow + 46.0 * f).clamp(0.0, 100.0);
            next.detail.sharpen_amount = (next.detail.sharpen_amount + 28.0 * f).clamp(0.0, 150.0);
            (
                "Orton Dreamy Highlight Glow",
                "Đã phủ lớp hào quang mềm Michael Orton giữ nguyên độ nét nền chủ thể.",
            )
        }
        "matte-editorial-mag" => {
            next.contrast = (next.contrast + 8.0 * f).clamp(-100.0, 100.0);
            next.highlights = (next.highlights - 24.0 * f).clamp(-100.0, 100.0);
            next.shadows = (next.shadows + 20.0 * f).clamp(-100.0, 100.0);
            next.saturation = (next.saturation - 16.0 * f).clamp(-100.0, 100.0);
            next.hsl.saturation.green = (next.hsl.saturation.green - 34.0 * f).clamp(-100.0, 100.0);
            next.effects.fade = (next.effects.fade + 20.0 * f).clamp(0.0, 100.0);
            next.effects.grain_amount = (next.effects.grain_amount + 16.0 * f).clamp(0.0, 100.0);
            next.tone_curve.rgb = vec![
                CurvePoint::new(0.0, 22.0 * f),
                CurvePoint::new(60.0, 56.0),
                CurvePoint::new(196.0, 204.0),
                CurvePoint::new(255.0, 242.0),
            ];
            (
                "Matte Editorial Magazine",
                "Đã nâng đen matte mượt và tinh chỉnh màu xanh trầm theo chuẩn tạp chí Editorial.",
            )
        }
        "color-match-lab" => (
            "AI Color Match (Style Transfer)",
            "Sẵn sàng chuyển bảng màu CIE-LAB từ ảnh tham chiếu đã chọn.",
        ),
        "super-resolution-2x" => {
            upscale_2x_requested = true;
            next.texture = (next.texture + 14.0 * f).clamp(-100.0, 100.0);
            next.detail.sharpen_amount = (next.detail.sharpen_amount + 46.0 * f).clamp(0.0, 150.0);
            next.detail.sharpen_masking = 18.0;
            (
                "Super-Resolution 2x Crisp Upscale",
                "Đã kích hoạt tăng nét siêu phân giải + đánh dấu xuất ảnh 2x Lanczos3 Crisp.",
            )
        }
        "chromatic-defringe-pro" => {
            next.effects.chromatic_fix = (next.effects.chromatic_fix + 78.0 * f).clamp(0.0, 100.0);
            next.detail.sharpen_amount = (next.detail.sharpen_amount + 36.0 * f).clamp(0.0, 150.0);
            next.detail.sharpen_detail = (next.detail.sharpen_detail + 25.0 * f).clamp(0.0, 100.0);
            next.detail.sharpen_masking = 28.0;
            next.clarity = (next.clarity + 12.0 * f).clamp(-100.0, 100.0);
            (
                "Optical Lens Defringe Pro",
                "Đã khử quang sai viền tím/xanh tại rìa tương phản cao và phục hồi độ sắc nét viền.",
            )
        }
        "wong-kar-wai-cinema" => {
            next.temperature = (next.temperature + 10.0 * f).clamp(-100.0, 100.0);
            next.tint = (next.tint - 12.0 * f).clamp(-100.0, 100.0);
            next.contrast = (next.contrast + 22.0 * f).clamp(-100.0, 100.0);
            next.highlights = (next.highlights - 22.0 * f).clamp(-100.0, 100.0);
            next.color_grading.shadows =
                ColorWheel::new(152.0, (32.0 * f).clamp(0.0, 100.0), -4.0 * f);
            next.color_grading.highlights =
                ColorWheel::new(36.0, (28.0 * f).clamp(0.0, 100.0), 4.0 * f);
            next.effects.halation = (54.0 * f).clamp(0.0, 100.0);
            next.effects.fade = (14.0 * f).clamp(0.0, 100.0);
            next.effects.grain_amount = (26.0 * f).clamp(0.0, 100.0);
            next.effects.grain_roughness = 72.0;
            (
                "Wong Kar-wai 90s HK Cinema",
                "Đã áp bảng màu điện ảnh Hồng Kông thập niên 90: bóng xanh lục bảo, đèn hổ phách và halation 35mm.",
            )
        }
        "portrait-eyes-pop" => {
            next.effects.vignette_amount =
                (next.effects.vignette_amount - 14.0 * f).clamp(-100.0, 100.0);
            next.effects.vignette_roundness = 25.0;
            next.masks.retain(|m| m.id != "plugin-subject-pop");
            next.masks.push(LocalMask {
                id: "plugin-subject-pop".to_string(),
                name: "AI Subject & Eyes Pop".to_string(),
                enabled: true,
                inverted: false,
                opacity: (88.0 * f).clamp(0.0, 100.0),
                combine_op: Default::default(),
                shape: MaskShape::SubjectRadial {
                    center_x: 0.5,
                    center_y: 0.44,
                    radius: 0.34,
                    feather: 58.0,
                },
                exposure: 0.28 * f,
                contrast: 12.0 * f,
                highlights: -10.0 * f,
                shadows: 18.0 * f,
                temp: 6.0 * f,
                tint: 0.0,
                saturation: 8.0 * f,
                clarity: 22.0 * f,
                dehaze: 8.0 * f,
                sharpness: 38.0 * f,
            });
            (
                "AI Portrait Subject & Eyes Pop",
                "Đã tạo mặt nạ chủ thể trung tâm bật sáng khuôn mặt, tăng sắc nét mắt/tóc và dịu hậu cảnh.",
            )
        }
        "aerial-drone-clarity" => {
            next.dehaze = (next.dehaze + 30.0 * f).clamp(-100.0, 100.0);
            next.clarity = (next.clarity + 20.0 * f).clamp(-100.0, 100.0);
            next.vibrance = (next.vibrance + 22.0 * f).clamp(-100.0, 100.0);
            next.hsl.saturation.aqua = (next.hsl.saturation.aqua + 24.0 * f).clamp(-100.0, 100.0);
            next.detail.sharpen_amount = (next.detail.sharpen_amount + 46.0 * f).clamp(0.0, 150.0);
            next.masks.retain(|m| m.id != "plugin-aerial-sky");
            next.masks.push(LocalMask {
                id: "plugin-aerial-sky".to_string(),
                name: "Aerial Horizon Sky".to_string(),
                enabled: true,
                inverted: false,
                opacity: (80.0 * f).clamp(0.0, 100.0),
                combine_op: Default::default(),
                shape: MaskShape::SkyAuto {
                    horizon_y: 0.45,
                    feather: 48.0,
                },
                exposure: -0.35 * f,
                contrast: 16.0 * f,
                highlights: -26.0 * f,
                shadows: 0.0,
                temp: -8.0 * f,
                tint: 0.0,
                saturation: 18.0 * f,
                clarity: 18.0 * f,
                dehaze: 28.0 * f,
                sharpness: 12.0 * f,
            });
            (
                "Drone & Aerial Haze Crusher",
                "Đã khử mù khí quyển cho ảnh trên cao, bật sắc nước biển xanh ngọc và tạo chiều sâu đường chân trời.",
            )
        }
        "wedding-creamy-ivory" => {
            next.exposure = (next.exposure + 0.24 * f).clamp(-5.0, 5.0);
            next.temperature = (next.temperature + 6.0 * f).clamp(-100.0, 100.0);
            next.contrast = (next.contrast - 6.0 * f).clamp(-100.0, 100.0);
            next.highlights = (next.highlights - 30.0 * f).clamp(-100.0, 100.0);
            next.shadows = (next.shadows + 32.0 * f).clamp(-100.0, 100.0);
            next.hsl.saturation.green = (next.hsl.saturation.green - 32.0 * f).clamp(-100.0, 100.0);
            next.hsl.luminance.orange = (next.hsl.luminance.orange + 14.0 * f).clamp(-100.0, 100.0);
            next.detail.skin_smooth = (next.detail.skin_smooth + 38.0 * f).clamp(0.0, 100.0);
            next.effects.orton_glow = (next.effects.orton_glow + 18.0 * f).clamp(0.0, 100.0);
            (
                "Wedding Creamy Ivory & Skin",
                "Đã tối ưu ảnh cưới tông trắng kem thanh lịch, dịu xanh lá và làm mịn sáng da tự nhiên.",
            )
        }
        "darkroom-silver-gelatin" => {
            next.black_and_white = true;
            next.contrast = (28.0 * f).clamp(-100.0, 100.0);
            next.highlights = (-18.0 * f).clamp(-100.0, 100.0);
            next.shadows = (14.0 * f).clamp(-100.0, 100.0);
            next.whites = (16.0 * f).clamp(-100.0, 100.0);
            next.blacks = (-20.0 * f).clamp(-100.0, 100.0);
            next.bw_mix.red = 16.0 * f;
            next.bw_mix.orange = 20.0 * f;
            next.bw_mix.blue = -34.0 * f;
            next.effects.fade = (10.0 * f).clamp(0.0, 100.0);
            next.effects.grain_amount = (28.0 * f).clamp(0.0, 100.0);
            next.effects.grain_roughness = 78.0;
            next.effects.vignette_amount = (-22.0 * f).clamp(-100.0, 100.0);
            next.effects.vignette_roundness = 40.0;
            (
                "Silver Gelatin Darkroom Print",
                "Đã tạo bản in đen trắng phòng tối giấy bạc với hạt bạc hữu cơ và dải sắc xám giàu chiều sâu.",
            )
        }
        _ => return Err(PluginError::NotFound(plugin_id.to_string())),
    };

    Ok(PluginApplyResult {
        plugin_id: plugin_id.to_string(),
        plugin_name: name.to_string(),
        params: next,
        summary: summary.to_string(),
        upscale_2x_requested,
    })
}
