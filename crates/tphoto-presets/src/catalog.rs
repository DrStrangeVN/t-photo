// language: Rust, file: crates/tphoto-presets/src/catalog.rs, target: macOS aarch64
use crate::xmp::PhotoPreset;
use tphoto_engine::params::{ColorWheel, CurvePoint, DevelopParams};

fn curve(pts: &[(f32, f32)]) -> Vec<CurvePoint> {
    pts.iter().map(|&(x, y)| CurvePoint::new(x, y)).collect()
}

fn make_preset(
    id: &str,
    name: &str,
    category: &str,
    description: &str,
    tags: &[&str],
    configure: impl FnOnce(&mut DevelopParams),
) -> PhotoPreset {
    let mut params = DevelopParams::default();
    configure(&mut params);
    PhotoPreset {
        id: id.to_string(),
        name: name.to_string(),
        category: category.to_string(),
        description: description.to_string(),
        tags: tags.iter().map(|s| (*s).to_string()).collect(),
        source: "builtin".to_string(),
        favorite: false,
        params,
    }
}

/// Returns all 96 handcrafted pro studio presets across 12 curated collections.
pub fn builtin_presets() -> Vec<PhotoPreset> {
    let mut list = Vec::with_capacity(96);

    // =========================================================================
    // 01. INSTANT CRISP & MASTER ENHANCE — "Ấn Là Đẹp Nét" (8)
    // =========================================================================
    let cat = "01. Instant Crisp (Ấn Là Đẹp Nét)";
    list.push(make_preset(
        "crisp-ultra-studio-hd",
        "Ultra Crisp Studio HD",
        cat,
        "Nét căng tức thì, trong trẻo chi tiết, cân bằng sáng tối và độ sâu chuyên nghiệp.",
        &["crisp", "sharp", "one-click", "master"],
        |p| {
            p.exposure = 0.12;
            p.contrast = 20.0;
            p.highlights = -24.0;
            p.shadows = 22.0;
            p.whites = 14.0;
            p.blacks = -12.0;
            p.texture = 24.0;
            p.clarity = 22.0;
            p.dehaze = 14.0;
            p.vibrance = 18.0;
            p.detail.sharpen_amount = 58.0;
            p.detail.sharpen_radius = 1.0;
            p.detail.sharpen_masking = 22.0;
            p.tone_curve.rgb = curve(&[(0.0, 0.0), (58.0, 50.0), (195.0, 206.0), (255.0, 255.0)]);
        },
    ));
    list.push(make_preset(
        "crisp-master-pop",
        "1-Click Master Pop",
        cat,
        "Tăng lực màu sắc, nổi khối 3D và sắc nét tự nhiên cho mọi thể loại ảnh.",
        &["pop", "vivid", "one-click"],
        |p| {
            p.contrast = 24.0;
            p.highlights = -20.0;
            p.shadows = 26.0;
            p.whites = 16.0;
            p.blacks = -14.0;
            p.texture = 18.0;
            p.clarity = 18.0;
            p.dehaze = 12.0;
            p.vibrance = 26.0;
            p.saturation = 6.0;
            p.detail.sharpen_amount = 48.0;
            p.detail.sharpen_masking = 18.0;
            p.effects.vignette_amount = -10.0;
        },
    ));
    list.push(make_preset(
        "crisp-natural-pro",
        "Natural Pro Polish",
        cat,
        "Trong trẻo chuẩn màu gốc, phục hồi chi tiết vùng sáng và da cực kỳ tinh tế.",
        &["natural", "clean", "balanced"],
        |p| {
            p.exposure = 0.08;
            p.contrast = 12.0;
            p.highlights = -26.0;
            p.shadows = 18.0;
            p.whites = 10.0;
            p.blacks = -6.0;
            p.texture = 12.0;
            p.clarity = 10.0;
            p.vibrance = 14.0;
            p.detail.sharpen_amount = 36.0;
            p.detail.sharpen_masking = 25.0;
        },
    ));
    list.push(make_preset(
        "crisp-true-clarity",
        "True-to-Life Clarity",
        cat,
        "Khử mù sương nhẹ, mở chi tiết micro-contrast mà không gắt viền.",
        &["clarity", "dehaze", "clean"],
        |p| {
            p.contrast = 14.0;
            p.highlights = -18.0;
            p.shadows = 20.0;
            p.blacks = -10.0;
            p.texture = 20.0;
            p.clarity = 28.0;
            p.dehaze = 18.0;
            p.vibrance = 12.0;
            p.detail.sharpen_amount = 44.0;
            p.detail.sharpen_masking = 30.0;
        },
    ));
    list.push(make_preset(
        "crisp-commercial-white",
        "Commercial Crisp White",
        cat,
        "Trắng tinh khôi, tương phản sạch sẽ chuẩn ảnh studio quảng cáo Apple.",
        &["commercial", "white", "clean", "product"],
        |p| {
            p.exposure = 0.18;
            p.temperature = -4.0;
            p.contrast = 18.0;
            p.highlights = -12.0;
            p.shadows = 16.0;
            p.whites = 22.0;
            p.blacks = -12.0;
            p.texture = 22.0;
            p.clarity = 16.0;
            p.vibrance = 14.0;
            p.detail.sharpen_amount = 54.0;
            p.detail.sharpen_masking = 20.0;
        },
    ));
    list.push(make_preset(
        "crisp-social-viral",
        "Social Media Viral Pop",
        cat,
        "Tông màu bắt mắt, rực rỡ nhưng giữ da hài hoà — tối ưu cho Instagram/TikTok.",
        &["social", "instagram", "bright", "crisp"],
        |p| {
            p.exposure = 0.15;
            p.temperature = 6.0;
            p.contrast = 18.0;
            p.highlights = -30.0;
            p.shadows = 32.0;
            p.whites = 12.0;
            p.blacks = -10.0;
            p.texture = 16.0;
            p.clarity = 14.0;
            p.vibrance = 28.0;
            p.hsl.luminance.orange = 10.0;
            p.hsl.hue.blue = -12.0;
            p.hsl.saturation.blue = 18.0;
            p.detail.sharpen_amount = 46.0;
        },
    ));
    list.push(make_preset(
        "crisp-dynamic-hdr",
        "Clean Dynamic HDR",
        cat,
        "Mở rộng dải tương phản động cực lớn — kéo mây trời và vùng tối rõ nét.",
        &["hdr", "dynamic-range", "crisp"],
        |p| {
            p.contrast = 16.0;
            p.highlights = -62.0;
            p.shadows = 58.0;
            p.whites = 20.0;
            p.blacks = -20.0;
            p.texture = 24.0;
            p.clarity = 30.0;
            p.dehaze = 20.0;
            p.vibrance = 22.0;
            p.detail.sharpen_amount = 50.0;
            p.detail.noise_luminance = 12.0;
        },
    ));
    list.push(make_preset(
        "crisp-velvet-contrast",
        "Velvet Contrast Pro",
        cat,
        "Tương phản mượt như nhung, vùng đen sâu chắc và vùng sáng êm mắt.",
        &["velvet", "contrast", "pro"],
        |p| {
            p.contrast = 26.0;
            p.highlights = -28.0;
            p.shadows = 14.0;
            p.whites = 8.0;
            p.blacks = -16.0;
            p.texture = 18.0;
            p.clarity = 16.0;
            p.vibrance = 16.0;
            p.tone_curve.rgb = curve(&[(0.0, 6.0), (54.0, 44.0), (192.0, 204.0), (255.0, 248.0)]);
            p.detail.sharpen_amount = 42.0;
            p.effects.vignette_amount = -14.0;
        },
    ));

    // =========================================================================
    // 02. FUJIFILM FILM SIMULATIONS (8)
    // =========================================================================
    let cat = "02. Fujifilm Film Lab";
    list.push(make_preset(
        "fuji-classic-chrome",
        "Fuji Classic Chrome Pro",
        cat,
        "Tông báo chí huyền thoại của Fujifilm: xanh lục trầm, đỏ đậm, vùng tối chắc.",
        &["fujifilm", "classic-chrome", "editorial"],
        |p| {
            p.temperature = 4.0;
            p.contrast = 18.0;
            p.highlights = -22.0;
            p.shadows = 12.0;
            p.blacks = -8.0;
            p.clarity = 10.0;
            p.vibrance = -6.0;
            p.saturation = -10.0;
            p.hsl.hue.green = 16.0;
            p.hsl.saturation.green = -34.0;
            p.hsl.luminance.green = -14.0;
            p.hsl.hue.blue = -14.0;
            p.hsl.saturation.blue = -18.0;
            p.hsl.saturation.red = 14.0;
            p.hsl.luminance.red = -10.0;
            p.color_grading.shadows = ColorWheel::new(204.0, 12.0, -2.0);
            p.color_grading.highlights = ColorWheel::new(42.0, 10.0, 0.0);
            p.tone_curve.rgb = curve(&[(0.0, 8.0), (62.0, 52.0), (196.0, 206.0), (255.0, 246.0)]);
            p.effects.grain_amount = 14.0;
            p.detail.sharpen_amount = 30.0;
        },
    ));
    list.push(make_preset(
        "fuji-velvia-50",
        "Fuji Velvia 50 Vivid",
        cat,
        "Màu slide rực rỡ sâu thẳm cho phong cảnh, lá xanh ngọc lục bảo và trời xanh biếc.",
        &["fujifilm", "velvia", "landscape", "vivid"],
        |p| {
            p.contrast = 26.0;
            p.highlights = -18.0;
            p.shadows = 10.0;
            p.blacks = -14.0;
            p.dehaze = 12.0;
            p.vibrance = 34.0;
            p.saturation = 14.0;
            p.hsl.hue.green = 10.0;
            p.hsl.saturation.green = 24.0;
            p.hsl.saturation.blue = 26.0;
            p.hsl.luminance.blue = -16.0;
            p.hsl.saturation.magenta = 18.0;
            p.detail.sharpen_amount = 38.0;
        },
    ));
    list.push(make_preset(
        "fuji-provia-100f",
        "Fuji Provia 100F Standard",
        cat,
        "Màu phim cân bằng chuẩn mực, sắc nét tinh tế và chuyển tông mượt.",
        &["fujifilm", "provia", "standard"],
        |p| {
            p.contrast = 14.0;
            p.highlights = -14.0;
            p.shadows = 14.0;
            p.vibrance = 14.0;
            p.hsl.hue.green = 8.0;
            p.hsl.luminance.orange = 6.0;
            p.detail.sharpen_amount = 34.0;
            p.effects.grain_amount = 8.0;
        },
    ));
    list.push(make_preset(
        "fuji-classic-neg",
        "Fuji Classic Neg 400",
        cat,
        "Chất ảnh phim Superia cổ điển: vùng tối ám xanh lá/cyan, vùng sáng ấm đỏ hổ phách.",
        &["fujifilm", "classic-neg", "street", "film"],
        |p| {
            p.temperature = 6.0;
            p.contrast = 24.0;
            p.highlights = -26.0;
            p.shadows = 8.0;
            p.blacks = -12.0;
            p.saturation = -8.0;
            p.hsl.hue.red = 12.0;
            p.hsl.hue.orange = -8.0;
            p.hsl.hue.green = 26.0;
            p.hsl.saturation.green = -26.0;
            p.hsl.luminance.green = -18.0;
            p.color_grading.shadows = ColorWheel::new(168.0, 16.0, -2.0);
            p.color_grading.highlights = ColorWheel::new(28.0, 14.0, 0.0);
            p.tone_curve.rgb = curve(&[(0.0, 10.0), (58.0, 46.0), (192.0, 204.0), (255.0, 242.0)]);
            p.effects.grain_amount = 20.0;
        },
    ));
    list.push(make_preset(
        "fuji-eterna-cinema",
        "Fuji Eterna Cinema 250D",
        cat,
        "Màu điện ảnh mềm mại, giữ chi tiết vùng sáng cực rộng và sắc độ dịu mắt.",
        &["fujifilm", "eterna", "cinema"],
        |p| {
            p.contrast = -8.0;
            p.highlights = -32.0;
            p.shadows = 24.0;
            p.blacks = 10.0;
            p.saturation = -18.0;
            p.vibrance = 10.0;
            p.lut_id = Some("lut:fuji-eterna-250d".to_string());
            p.lut_intensity = 72.0;
            p.effects.halation = 18.0;
            p.effects.grain_amount = 14.0;
        },
    ));
    list.push(make_preset(
        "fuji-nostalgic-neg",
        "Fuji Nostalgic Neg Warm",
        cat,
        "Màu phim thập niên 70 ấm hổ phách, vùng tối giàu chiều sâu chuẩn medium format.",
        &["fujifilm", "nostalgic", "warm", "medium-format"],
        |p| {
            p.temperature = 14.0;
            p.tint = 4.0;
            p.contrast = 12.0;
            p.highlights = -24.0;
            p.shadows = 16.0;
            p.hsl.hue.red = 10.0;
            p.hsl.saturation.orange = 16.0;
            p.hsl.saturation.blue = -22.0;
            p.color_grading.highlights = ColorWheel::new(40.0, 20.0, 2.0);
            p.color_grading.shadows = ColorWheel::new(210.0, 10.0, 4.0);
            p.effects.grain_amount = 16.0;
        },
    ));
    list.push(make_preset(
        "fuji-pro-400h",
        "Fuji Pro 400H Airy",
        cat,
        "Huyền thoại ảnh cưới & chân dung: sáng trong, xanh mint dịu và da hồng phấn.",
        &["fujifilm", "pro400h", "airy", "portrait"],
        |p| {
            p.exposure = 0.28;
            p.temperature = -4.0;
            p.tint = 8.0;
            p.contrast = -8.0;
            p.highlights = -26.0;
            p.shadows = 34.0;
            p.blacks = 8.0;
            p.vibrance = 12.0;
            p.hsl.hue.green = 18.0;
            p.hsl.saturation.green = -22.0;
            p.hsl.luminance.orange = 12.0;
            p.hsl.luminance.green = 12.0;
            p.color_grading.shadows = ColorWheel::new(172.0, 10.0, 6.0);
            p.effects.grain_amount = 12.0;
        },
    ));
    list.push(make_preset(
        "fuji-acros-100",
        "Fuji Acros 100 Mono",
        cat,
        "Đen trắng siêu mịn, dải xám tinh tế và chuyển sắc mượt không tì vết.",
        &["fujifilm", "acros", "bw", "monochrome"],
        |p| {
            p.black_and_white = true;
            p.contrast = 26.0;
            p.highlights = -14.0;
            p.shadows = 12.0;
            p.whites = 16.0;
            p.blacks = -14.0;
            p.clarity = 16.0;
            p.bw_mix.red = 16.0;
            p.bw_mix.orange = 20.0;
            p.bw_mix.yellow = 10.0;
            p.bw_mix.blue = -24.0;
            p.effects.grain_amount = 16.0;
            p.detail.sharpen_amount = 42.0;
        },
    ));

    // =========================================================================
    // 03. KODAK & CINE FILM STOCKS (8)
    // =========================================================================
    let cat = "03. Kodak & Cine Film";
    list.push(make_preset(
        "kodak-portra-400",
        "Kodak Portra 400 Soft",
        cat,
        "Vua phim chân dung: da ấm mịn màng, pastel dịu nhẹ và chuyển highlight cực êm.",
        &["kodak", "portra", "portrait", "film"],
        |p| {
            p.exposure = 0.16;
            p.temperature = 10.0;
            p.tint = 6.0;
            p.contrast = -6.0;
            p.highlights = -32.0;
            p.shadows = 28.0;
            p.blacks = 10.0;
            p.vibrance = 12.0;
            p.saturation = -6.0;
            p.hsl.hue.yellow = -12.0;
            p.hsl.saturation.yellow = -16.0;
            p.hsl.saturation.green = -28.0;
            p.hsl.luminance.orange = 14.0;
            p.color_grading.highlights = ColorWheel::new(44.0, 14.0, 2.0);
            p.color_grading.shadows = ColorWheel::new(208.0, 8.0, 4.0);
            p.tone_curve.rgb = curve(&[(0.0, 12.0), (64.0, 62.0), (196.0, 202.0), (255.0, 246.0)]);
            p.effects.grain_amount = 15.0;
        },
    ));
    list.push(make_preset(
        "kodak-portra-800",
        "Kodak Portra 800 Golden",
        cat,
        "Sắc vàng mật ong đậm đà, tương phản ấm áp và hạt phim điện ảnh tự nhiên.",
        &["kodak", "portra800", "golden", "film"],
        |p| {
            p.temperature = 16.0;
            p.tint = 4.0;
            p.contrast = 14.0;
            p.highlights = -24.0;
            p.shadows = 18.0;
            p.vibrance = 18.0;
            p.hsl.hue.yellow = -16.0;
            p.hsl.saturation.orange = 14.0;
            p.hsl.saturation.green = -22.0;
            p.color_grading.highlights = ColorWheel::new(38.0, 18.0, 2.0);
            p.color_grading.shadows = ColorWheel::new(220.0, 12.0, 0.0);
            p.effects.grain_amount = 24.0;
            p.effects.halation = 14.0;
        },
    ));
    list.push(make_preset(
        "kodak-gold-200",
        "Kodak Gold 200 Vintage",
        cat,
        "Nắng hè hoài niệm: vàng rực ấm áp, xanh dương cổ điển và hạt phim vui tươi.",
        &["kodak", "gold200", "summer", "vintage"],
        |p| {
            p.temperature = 18.0;
            p.contrast = 12.0;
            p.highlights = -20.0;
            p.shadows = 16.0;
            p.vibrance = 22.0;
            p.hsl.hue.yellow = -14.0;
            p.hsl.saturation.yellow = 20.0;
            p.hsl.hue.blue = -14.0;
            p.hsl.saturation.green = -14.0;
            p.color_grading.highlights = ColorWheel::new(46.0, 22.0, 2.0);
            p.color_grading.shadows = ColorWheel::new(155.0, 10.0, 4.0);
            p.effects.grain_amount = 22.0;
        },
    ));
    list.push(make_preset(
        "kodak-ektar-100",
        "Kodak Ektar 100 Rich",
        cat,
        "Hạt siêu mịn, đỏ và xanh dương căng đậm — đỉnh cao cho du lịch & đường phố nắng.",
        &["kodak", "ektar", "rich", "travel"],
        |p| {
            p.temperature = 8.0;
            p.contrast = 22.0;
            p.highlights = -18.0;
            p.shadows = 14.0;
            p.blacks = -12.0;
            p.clarity = 14.0;
            p.vibrance = 28.0;
            p.hsl.saturation.red = 22.0;
            p.hsl.saturation.blue = 20.0;
            p.hsl.luminance.blue = -14.0;
            p.detail.sharpen_amount = 42.0;
            p.effects.grain_amount = 10.0;
        },
    ));
    list.push(make_preset(
        "kodak-trix-400",
        "Kodak Tri-X 400 Gritty",
        cat,
        "Phim đen trắng đường phố kinh điển: tương phản gắt, hạt bạc rõ nét đầy cảm xúc.",
        &["kodak", "trix", "bw", "street"],
        |p| {
            p.black_and_white = true;
            p.contrast = 38.0;
            p.whites = 20.0;
            p.blacks = -24.0;
            p.clarity = 26.0;
            p.bw_mix.red = 22.0;
            p.bw_mix.blue = -30.0;
            p.effects.grain_amount = 34.0;
            p.effects.grain_size = 38.0;
            p.effects.vignette_amount = -18.0;
        },
    ));
    list.push(make_preset(
        "cinestill-800t",
        "CineStill 800T Halation",
        cat,
        "Phim điện ảnh chụp đêm huyền thoại với quầng đỏ halation quanh ánh đèn neon.",
        &["cinestill", "800t", "halation", "night"],
        |p| {
            p.temperature = -16.0;
            p.tint = 6.0;
            p.contrast = 18.0;
            p.highlights = -16.0;
            p.shadows = 18.0;
            p.clarity = 12.0;
            p.lut_id = Some("lut:cinestill-800t".to_string());
            p.lut_intensity = 65.0;
            p.effects.halation = 62.0;
            p.effects.grain_amount = 26.0;
            p.detail.sharpen_amount = 32.0;
        },
    ));
    list.push(make_preset(
        "kodak-2383-print",
        "Kodak 2383 Cinema Print",
        cat,
        "Chuẩn in phim chiếu rạp Hollywood 2383: bóng râm xanh teal, vùng da vàng ấm.",
        &["kodak", "2383", "cinema", "lut"],
        |p| {
            p.contrast = 16.0;
            p.highlights = -18.0;
            p.shadows = 14.0;
            p.lut_id = Some("lut:kodak-2383".to_string());
            p.lut_intensity = 78.0;
            p.effects.halation = 24.0;
            p.effects.grain_amount = 16.0;
            p.detail.sharpen_amount = 34.0;
        },
    ));
    list.push(make_preset(
        "ilford-hp5-400",
        "Ilford HP5 Plus 400",
        cat,
        "Đen trắng giàu midtone, dịu tương phản và giữ chi tiết vùng tối phóng sự.",
        &["ilford", "hp5", "bw", "documentary"],
        |p| {
            p.black_and_white = true;
            p.contrast = 16.0;
            p.highlights = -18.0;
            p.shadows = 24.0;
            p.blacks = 6.0;
            p.effects.fade = 14.0;
            p.effects.grain_amount = 28.0;
        },
    ));

    // =========================================================================
    // 04. VIETNAM & ASIA SIGNATURES (8)
    // =========================================================================
    let cat = "04. Vietnam & Asia Signature";
    list.push(make_preset(
        "vn-dalat-mist",
        "Đà Lạt Sương Mờ Film",
        cat,
        "Xanh thông trầm sâu, sương sớm dịu mát, ánh nắng vàng nhạt lãng mạn cao nguyên.",
        &["vietnam", "dalat", "film", "mist"],
        |p| {
            p.temperature = 6.0;
            p.tint = -4.0;
            p.contrast = 10.0;
            p.highlights = -28.0;
            p.shadows = 24.0;
            p.blacks = 8.0;
            p.clarity = 8.0;
            p.vibrance = 10.0;
            p.saturation = -12.0;
            p.hsl.hue.green = 22.0;
            p.hsl.saturation.green = -26.0;
            p.hsl.luminance.green = -18.0;
            p.hsl.hue.yellow = -14.0;
            p.color_grading.shadows = ColorWheel::new(192.0, 18.0, 4.0);
            p.color_grading.highlights = ColorWheel::new(42.0, 16.0, 2.0);
            p.effects.orton_glow = 18.0;
            p.effects.grain_amount = 14.0;
            p.detail.sharpen_amount = 34.0;
        },
    ));
    list.push(make_preset(
        "vn-hoian-lantern",
        "Hội An Hoàng Hôn Vàng",
        cat,
        "Tường vàng nắng chiều, đèn lồng hổ phách ấm rực và bóng đổ sâu cổ kính.",
        &["vietnam", "hoian", "golden", "warm"],
        |p| {
            p.temperature = 20.0;
            p.tint = 6.0;
            p.contrast = 18.0;
            p.highlights = -24.0;
            p.shadows = 20.0;
            p.vibrance = 22.0;
            p.hsl.hue.yellow = -18.0;
            p.hsl.saturation.yellow = 24.0;
            p.hsl.saturation.orange = 18.0;
            p.hsl.saturation.blue = -18.0;
            p.color_grading.highlights = ColorWheel::new(36.0, 24.0, 2.0);
            p.color_grading.shadows = ColorWheel::new(225.0, 14.0, -4.0);
            p.effects.halation = 24.0;
            p.effects.vignette_amount = -14.0;
            p.detail.sharpen_amount = 36.0;
        },
    ));
    list.push(make_preset(
        "vn-saigon-neon",
        "Sài Gòn Đêm Neon",
        cat,
        "Phố đêm sau mưa rực rỡ: ánh phản chiếu xanh ngọc & đèn đường cam điện ảnh.",
        &["vietnam", "saigon", "night", "neon", "cyber"],
        |p| {
            p.temperature = -10.0;
            p.tint = 10.0;
            p.contrast = 26.0;
            p.highlights = -20.0;
            p.shadows = 24.0;
            p.blacks = -14.0;
            p.clarity = 22.0;
            p.dehaze = 14.0;
            p.vibrance = 28.0;
            p.hsl.hue.blue = -20.0;
            p.hsl.saturation.aqua = 34.0;
            p.hsl.saturation.orange = 20.0;
            p.hsl.saturation.magenta = 24.0;
            p.calibration.blue_hue = -36.0;
            p.calibration.blue_saturation = 22.0;
            p.color_grading.shadows = ColorWheel::new(212.0, 24.0, -4.0);
            p.color_grading.highlights = ColorWheel::new(30.0, 18.0, 2.0);
            p.effects.halation = 44.0;
            p.detail.sharpen_amount = 42.0;
        },
    ));
    list.push(make_preset(
        "vn-hanoi-autumn",
        "Hà Nội Thu Vàng Cổ",
        cat,
        "Sắc thu dịu dàng phố cổ, nắng mật ong dịu nhẹ và màu xanh rêu hoài niệm.",
        &["vietnam", "hanoi", "autumn", "vintage"],
        |p| {
            p.temperature = 14.0;
            p.contrast = 10.0;
            p.highlights = -22.0;
            p.shadows = 22.0;
            p.saturation = -10.0;
            p.vibrance = 14.0;
            p.hsl.hue.green = -22.0;
            p.hsl.saturation.green = -30.0;
            p.hsl.hue.yellow = -16.0;
            p.color_grading.highlights = ColorWheel::new(45.0, 18.0, 0.0);
            p.color_grading.shadows = ColorWheel::new(180.0, 12.0, 4.0);
            p.effects.fade = 12.0;
            p.effects.grain_amount = 16.0;
        },
    ));
    list.push(make_preset(
        "vn-cafe-phin",
        "Cà Phê Phin Ấm Trầm",
        cat,
        "Tông nâu gỗ espresso sang trọng, bóng tối sâu và ánh sáng cửa sổ mịn màng.",
        &["vietnam", "coffee", "cafe", "moody"],
        |p| {
            p.temperature = 12.0;
            p.contrast = 20.0;
            p.highlights = -26.0;
            p.shadows = 12.0;
            p.blacks = -16.0;
            p.texture = 22.0;
            p.clarity = 16.0;
            p.saturation = -14.0;
            p.vibrance = 12.0;
            p.hsl.saturation.orange = 16.0;
            p.hsl.luminance.orange = -8.0;
            p.hsl.saturation.blue = -36.0;
            p.color_grading.shadows = ColorWheel::new(30.0, 14.0, -6.0);
            p.effects.vignette_amount = -22.0;
            p.detail.sharpen_amount = 44.0;
        },
    ));
    list.push(make_preset(
        "vn-phuquoc-aqua",
        "Biển Phú Quốc Xanh Trong",
        cat,
        "Nước biển xanh ngọc bích trong vắt, cát trắng nắng vàng rạng rỡ.",
        &["vietnam", "beach", "tropical", "aqua"],
        |p| {
            p.exposure = 0.14;
            p.temperature = 4.0;
            p.contrast = 16.0;
            p.highlights = -28.0;
            p.shadows = 26.0;
            p.dehaze = 14.0;
            p.vibrance = 28.0;
            p.hsl.hue.blue = -24.0;
            p.hsl.saturation.aqua = 32.0;
            p.hsl.saturation.blue = 22.0;
            p.hsl.luminance.aqua = 12.0;
            p.hsl.luminance.orange = 10.0;
            p.detail.sharpen_amount = 40.0;
        },
    ));
    list.push(make_preset(
        "asia-japanese-pastel",
        "Phim Nhật Trong Sáng",
        cat,
        "Tông Nhật Bản trong veo: xanh cyan thanh khiết, độ tương phản dịu và da trắng sáng.",
        &["japan", "pastel", "airy", "clean"],
        |p| {
            p.exposure = 0.30;
            p.temperature = -8.0;
            p.contrast = -10.0;
            p.highlights = -24.0;
            p.shadows = 36.0;
            p.whites = 10.0;
            p.vibrance = 14.0;
            p.saturation = -8.0;
            p.hsl.hue.blue = -16.0;
            p.hsl.luminance.blue = 22.0;
            p.hsl.luminance.orange = 16.0;
            p.hsl.saturation.green = -24.0;
            p.color_grading.shadows = ColorWheel::new(198.0, 14.0, 6.0);
            p.detail.sharpen_amount = 30.0;
        },
    ));
    list.push(make_preset(
        "vn-highland-harvest",
        "Tây Bắc Mùa Lúa Vàng",
        cat,
        "Ruộng bậc thang rực nắng vàng ươm, mây núi sắc nét và bầu trời sâu.",
        &["vietnam", "harvest", "landscape", "golden"],
        |p| {
            p.temperature = 14.0;
            p.contrast = 20.0;
            p.highlights = -32.0;
            p.shadows = 24.0;
            p.clarity = 20.0;
            p.dehaze = 18.0;
            p.vibrance = 24.0;
            p.hsl.hue.yellow = -12.0;
            p.hsl.saturation.yellow = 28.0;
            p.hsl.saturation.green = 12.0;
            p.hsl.luminance.blue = -16.0;
            p.detail.sharpen_amount = 48.0;
        },
    ));

    // =========================================================================
    // 05. PORTRAIT & SKIN PERFECTION (8)
    // =========================================================================
    let cat = "05. Portrait & Skin Perfection";
    list.push(make_preset(
        "portrait-porcelain-skin",
        "Porcelain Natural Skin",
        cat,
        "Da sáng mịn tự nhiên, giữ nguyên độ nét mắt tóc, cân bằng đỏ/cam chuẩn studio.",
        &["portrait", "skin", "beauty", "clean"],
        |p| {
            p.exposure = 0.18;
            p.contrast = 8.0;
            p.highlights = -24.0;
            p.shadows = 28.0;
            p.clarity = -4.0;
            p.vibrance = 12.0;
            p.hsl.hue.red = 8.0;
            p.hsl.saturation.orange = -12.0;
            p.hsl.luminance.orange = 16.0;
            p.detail.skin_smooth = 38.0;
            p.detail.sharpen_amount = 36.0;
            p.detail.sharpen_masking = 35.0;
        },
    ));
    list.push(make_preset(
        "portrait-warm-editorial",
        "Warm Editorial Portrait",
        cat,
        "Chân dung tạp chí ấm áp, da ánh đồng khoẻ khoắn và hậu cảnh trầm sang.",
        &["portrait", "editorial", "warm"],
        |p| {
            p.temperature = 12.0;
            p.contrast = 16.0;
            p.highlights = -26.0;
            p.shadows = 18.0;
            p.blacks = -10.0;
            p.vibrance = 14.0;
            p.hsl.saturation.green = -38.0;
            p.hsl.saturation.blue = -26.0;
            p.hsl.luminance.orange = 10.0;
            p.color_grading.shadows = ColorWheel::new(210.0, 10.0, -4.0);
            p.color_grading.highlights = ColorWheel::new(38.0, 14.0, 2.0);
            p.detail.skin_smooth = 26.0;
            p.detail.sharpen_amount = 38.0;
            p.effects.vignette_amount = -16.0;
        },
    ));
    list.push(make_preset(
        "portrait-korean-glass",
        "Korean Glass Skin Glow",
        cat,
        "Da căng bóng kiểu Hàn Quốc, ánh sáng mềm trong veo và màu môi hồng đào.",
        &["portrait", "korean", "glow", "beauty"],
        |p| {
            p.exposure = 0.24;
            p.temperature = -4.0;
            p.tint = 8.0;
            p.contrast = -6.0;
            p.highlights = -18.0;
            p.shadows = 32.0;
            p.vibrance = 14.0;
            p.hsl.saturation.red = 14.0;
            p.hsl.saturation.orange = -16.0;
            p.hsl.luminance.orange = 20.0;
            p.detail.skin_smooth = 48.0;
            p.effects.orton_glow = 16.0;
            p.detail.sharpen_amount = 32.0;
            p.detail.sharpen_masking = 40.0;
        },
    ));
    list.push(make_preset(
        "portrait-vogue-crisp",
        "High-Fashion Vogue Crisp",
        cat,
        "Sắc nét từng sợi tóc, tương phản cao cấp thời trang và sắc độ tinh gọn.",
        &["portrait", "fashion", "vogue", "crisp"],
        |p| {
            p.contrast = 26.0;
            p.highlights = -20.0;
            p.shadows = 14.0;
            p.whites = 16.0;
            p.blacks = -18.0;
            p.texture = 20.0;
            p.clarity = 16.0;
            p.saturation = -12.0;
            p.vibrance = 16.0;
            p.hsl.luminance.orange = 8.0;
            p.detail.skin_smooth = 22.0;
            p.detail.sharpen_amount = 54.0;
            p.detail.sharpen_masking = 30.0;
        },
    ));
    list.push(make_preset(
        "portrait-golden-backlit",
        "Golden Backlit Dream",
        cat,
        "Chân dung ngược nắng chiều: viền tóc sáng ấm, tương phản dịu và mơ màng.",
        &["portrait", "backlit", "golden", "sunset"],
        |p| {
            p.exposure = 0.20;
            p.temperature = 18.0;
            p.tint = 6.0;
            p.contrast = -8.0;
            p.highlights = -30.0;
            p.shadows = 36.0;
            p.vibrance = 18.0;
            p.color_grading.highlights = ColorWheel::new(40.0, 26.0, 4.0);
            p.effects.orton_glow = 24.0;
            p.effects.halation = 20.0;
            p.detail.skin_smooth = 30.0;
        },
    ));
    list.push(make_preset(
        "portrait-chiaroscuro",
        "Moody Chiaroscuro Studio",
        cat,
        "Ánh sáng kịch tính kiểu Rembrandt, nền tối sâu tôn gương mặt nổi bật.",
        &["portrait", "moody", "dark", "studio"],
        |p| {
            p.exposure = -0.18;
            p.contrast = 28.0;
            p.highlights = -16.0;
            p.shadows = -12.0;
            p.blacks = -22.0;
            p.clarity = 18.0;
            p.saturation = -16.0;
            p.hsl.luminance.orange = 10.0;
            p.effects.vignette_amount = -34.0;
            p.detail.sharpen_amount = 42.0;
        },
    ));
    list.push(make_preset(
        "portrait-soft-beauty",
        "Soft Studio Beauty",
        cat,
        "Ánh sáng softbox dịu mượt, loại bỏ khuyết điểm nhẹ mà vẫn giữ chất da thật.",
        &["portrait", "beauty", "soft"],
        |p| {
            p.exposure = 0.16;
            p.temperature = 4.0;
            p.contrast = 6.0;
            p.highlights = -20.0;
            p.shadows = 24.0;
            p.vibrance = 10.0;
            p.hsl.luminance.orange = 14.0;
            p.detail.skin_smooth = 44.0;
            p.detail.sharpen_amount = 30.0;
            p.detail.sharpen_masking = 42.0;
        },
    ));
    list.push(make_preset(
        "portrait-airy-pastel",
        "Airy Window Pastel",
        cat,
        "Ánh sáng cửa sổ nhẹ nhàng, bảng màu pastel sáng sạch hợp ảnh chân dung cafe.",
        &["portrait", "cafe", "airy", "pastel"],
        |p| {
            p.exposure = 0.22;
            p.temperature = 4.0;
            p.contrast = -6.0;
            p.highlights = -28.0;
            p.shadows = 32.0;
            p.blacks = 10.0;
            p.saturation = -10.0;
            p.vibrance = 16.0;
            p.hsl.luminance.orange = 14.0;
            p.hsl.saturation.green = -22.0;
            p.detail.skin_smooth = 32.0;
        },
    ));

    // =========================================================================
    // 06. CINEMATIC & HOLLYWOOD COLOR GRADING (8)
    // =========================================================================
    let cat = "06. Cinematic & Hollywood";
    list.push(make_preset(
        "cine-teal-orange",
        "Blockbuster Teal & Orange",
        cat,
        "Công thức điện ảnh kinh điển bằng Camera Calibration + 3-Way Wheels chuẩn rạp.",
        &["cinematic", "teal-orange", "hollywood"],
        |p| {
            p.contrast = 22.0;
            p.highlights = -24.0;
            p.shadows = 16.0;
            p.blacks = -14.0;
            p.clarity = 16.0;
            p.vibrance = 18.0;
            p.hsl.hue.yellow = -26.0;
            p.hsl.hue.green = -36.0;
            p.hsl.saturation.green = -38.0;
            p.hsl.hue.blue = -18.0;
            p.calibration.blue_hue = -48.0;
            p.calibration.blue_saturation = 24.0;
            p.calibration.red_hue = 16.0;
            p.color_grading.shadows = ColorWheel::new(198.0, 24.0, -4.0);
            p.color_grading.highlights = ColorWheel::new(34.0, 18.0, 2.0);
            p.effects.vignette_amount = -18.0;
            p.detail.sharpen_amount = 38.0;
        },
    ));
    list.push(make_preset(
        "cine-blade-runner",
        "Blade Runner 2049 Cyber",
        cat,
        "Tông xanh lạnh tương lai tương phản cam cháy cùng hiệu ứng halation mờ ảo.",
        &["cinematic", "cyberpunk", "scifi"],
        |p| {
            p.temperature = -14.0;
            p.contrast = 26.0;
            p.highlights = -22.0;
            p.shadows = 14.0;
            p.blacks = -16.0;
            p.dehaze = 14.0;
            p.calibration.blue_hue = -42.0;
            p.color_grading.shadows = ColorWheel::new(192.0, 30.0, -6.0);
            p.color_grading.highlights = ColorWheel::new(26.0, 26.0, 2.0);
            p.effects.halation = 48.0;
            p.effects.grain_amount = 18.0;
        },
    ));
    list.push(make_preset(
        "cine-wong-kar-wai",
        "Wong Kar-wai 90s Emerald",
        cat,
        "Sắc xanh ngọc lục bảo đèn huỳnh quang Hồng Kông và đỏ thẫm đầy mê hoặc.",
        &["cinematic", "hongkong", "emerald", "retro"],
        |p| {
            p.temperature = 6.0;
            p.tint = -18.0;
            p.contrast = 20.0;
            p.highlights = -20.0;
            p.shadows = 12.0;
            p.hsl.saturation.red = 26.0;
            p.hsl.hue.green = 16.0;
            p.hsl.saturation.green = 18.0;
            p.color_grading.shadows = ColorWheel::new(152.0, 28.0, -4.0);
            p.color_grading.highlights = ColorWheel::new(48.0, 22.0, 0.0);
            p.effects.halation = 42.0;
            p.effects.grain_amount = 26.0;
        },
    ));
    list.push(make_preset(
        "cine-wes-anderson",
        "Wes Anderson Pastel Sym",
        cat,
        "Bảng màu pastel ấm ngọt, xanh ngọc mint, vàng mù tạt và hồng san hô duy mỹ.",
        &["cinematic", "pastel", "vintage", "creative"],
        |p| {
            p.exposure = 0.18;
            p.temperature = 14.0;
            p.tint = 6.0;
            p.contrast = -4.0;
            p.highlights = -22.0;
            p.shadows = 28.0;
            p.vibrance = 22.0;
            p.hsl.hue.blue = -22.0;
            p.hsl.hue.yellow = -10.0;
            p.hsl.saturation.yellow = 22.0;
            p.hsl.saturation.aqua = 20.0;
            p.color_grading.highlights = ColorWheel::new(44.0, 18.0, 4.0);
            p.effects.grain_amount = 14.0;
        },
    ));
    list.push(make_preset(
        "cine-dune-desert",
        "Dune Desert Amber",
        cat,
        "Vàng cát sa mạc hùng vĩ, độ trong khí quyển và vùng tối nâu sẫm điện ảnh.",
        &["cinematic", "amber", "desert", "epic"],
        |p| {
            p.temperature = 22.0;
            p.contrast = 22.0;
            p.highlights = -26.0;
            p.shadows = 10.0;
            p.blacks = -14.0;
            p.clarity = 20.0;
            p.dehaze = 16.0;
            p.saturation = -18.0;
            p.hsl.saturation.orange = 20.0;
            p.hsl.saturation.blue = -48.0;
            p.color_grading.midtones = ColorWheel::new(34.0, 18.0, 0.0);
            p.color_grading.shadows = ColorWheel::new(28.0, 14.0, -6.0);
            p.effects.vignette_amount = -20.0;
        },
    ));
    list.push(make_preset(
        "cine-nordic-thriller",
        "Nordic Cold Thriller",
        cat,
        "Tông xanh thép Bắc Âu lạnh lùng, trầm mặc và độ nét vi mô sắc sảo.",
        &["cinematic", "nordic", "cold", "moody"],
        |p| {
            p.temperature = -18.0;
            p.contrast = 18.0;
            p.highlights = -20.0;
            p.shadows = 14.0;
            p.clarity = 18.0;
            p.saturation = -28.0;
            p.hsl.saturation.green = -48.0;
            p.hsl.saturation.yellow = -42.0;
            p.color_grading.shadows = ColorWheel::new(212.0, 22.0, -4.0);
            p.color_grading.highlights = ColorWheel::new(200.0, 10.0, 0.0);
            p.detail.sharpen_amount = 40.0;
        },
    ));
    list.push(make_preset(
        "cine-70s-kodak",
        "Vintage 70s Cinema Warm",
        cat,
        "Chất phim nhựa 35mm thập niên 70 với đen nâng nhẹ, highlight vàng kem ấm.",
        &["cinematic", "70s", "retro", "film"],
        |p| {
            p.temperature = 16.0;
            p.contrast = 8.0;
            p.highlights = -28.0;
            p.shadows = 20.0;
            p.blacks = 12.0;
            p.saturation = -12.0;
            p.color_grading.shadows = ColorWheel::new(148.0, 14.0, 6.0);
            p.color_grading.highlights = ColorWheel::new(42.0, 22.0, 0.0);
            p.effects.fade = 14.0;
            p.effects.halation = 26.0;
            p.effects.grain_amount = 24.0;
        },
    ));
    list.push(make_preset(
        "cine-neo-noir",
        "Neo-Noir High Contrast",
        cat,
        "Đen sâu kịch tính, ánh sáng cắt gắt và điểm màu đỏ/xanh lạnh cô đọng.",
        &["cinematic", "noir", "dramatic"],
        |p| {
            p.temperature = -8.0;
            p.contrast = 34.0;
            p.highlights = -14.0;
            p.shadows = -10.0;
            p.blacks = -26.0;
            p.clarity = 24.0;
            p.saturation = -34.0;
            p.hsl.saturation.red = 30.0;
            p.color_grading.shadows = ColorWheel::new(220.0, 20.0, -8.0);
            p.effects.vignette_amount = -28.0;
            p.detail.sharpen_amount = 44.0;
        },
    ));

    // =========================================================================
    // 07. LANDSCAPE & NATURE (8)
    // =========================================================================
    let cat = "07. Landscape & Nature";
    list.push(make_preset(
        "land-alpine-crisp",
        "Alpine Crisp Vivid",
        cat,
        "Khử mù núi non, kéo mây rõ khối, xanh trời sâu và độ sắc nét chuẩn National Geographic.",
        &["landscape", "mountain", "crisp", "vivid"],
        |p| {
            p.contrast = 20.0;
            p.highlights = -38.0;
            p.shadows = 32.0;
            p.whites = 14.0;
            p.blacks = -14.0;
            p.texture = 22.0;
            p.clarity = 24.0;
            p.dehaze = 24.0;
            p.vibrance = 24.0;
            p.hsl.luminance.blue = -18.0;
            p.hsl.saturation.blue = 18.0;
            p.detail.sharpen_amount = 52.0;
        },
    ));
    list.push(make_preset(
        "land-emerald-forest",
        "Emerald Forest Moody",
        cat,
        "Rừng thông xanh thẫm huyền bí, tách màu rêu & gỗ đầy chiều sâu điện ảnh.",
        &["landscape", "forest", "moody", "green"],
        |p| {
            p.exposure = -0.10;
            p.contrast = 20.0;
            p.highlights = -28.0;
            p.shadows = 14.0;
            p.blacks = -14.0;
            p.clarity = 18.0;
            p.dehaze = 14.0;
            p.hsl.hue.green = 24.0;
            p.hsl.saturation.green = -18.0;
            p.hsl.luminance.green = -24.0;
            p.hsl.hue.yellow = -22.0;
            p.hsl.saturation.yellow = -26.0;
            p.color_grading.shadows = ColorWheel::new(186.0, 18.0, -4.0);
            p.effects.vignette_amount = -20.0;
            p.detail.sharpen_amount = 42.0;
        },
    ));
    list.push(make_preset(
        "land-sunset-fire",
        "Sunset Fire Horizon",
        cat,
        "Hoàng hôn rực lửa cam tím, phục hồi chi tiết mặt trời và bóng núi giàu tương phản.",
        &["landscape", "sunset", "golden", "dramatic"],
        |p| {
            p.temperature = 20.0;
            p.tint = 12.0;
            p.contrast = 20.0;
            p.highlights = -46.0;
            p.shadows = 28.0;
            p.dehaze = 18.0;
            p.vibrance = 30.0;
            p.hsl.saturation.orange = 26.0;
            p.hsl.saturation.red = 20.0;
            p.hsl.saturation.magenta = 22.0;
            p.color_grading.highlights = ColorWheel::new(28.0, 26.0, 2.0);
            p.effects.halation = 22.0;
            p.detail.sharpen_amount = 40.0;
        },
    ));
    list.push(make_preset(
        "land-blue-hour",
        "Blue Hour Twilight",
        cat,
        "Chạng vạng xanh cobalt sâu lắng, làm nổi bật ánh đèn thành phố ấm vàng.",
        &["landscape", "twilight", "blue-hour"],
        |p| {
            p.temperature = -16.0;
            p.tint = 8.0;
            p.contrast = 18.0;
            p.highlights = -24.0;
            p.shadows = 22.0;
            p.dehaze = 16.0;
            p.vibrance = 22.0;
            p.hsl.saturation.blue = 24.0;
            p.hsl.saturation.orange = 24.0;
            p.color_grading.shadows = ColorWheel::new(225.0, 22.0, -4.0);
            p.detail.sharpen_amount = 38.0;
        },
    ));
    list.push(make_preset(
        "land-misty-matte",
        "Misty Mountain Matte",
        cat,
        "Sương mù mờ ảo kiểu Fine Art, độ mềm Orton nhẹ và bảng màu trầm thanh thoát.",
        &["landscape", "mist", "matte", "dreamy"],
        |p| {
            p.contrast = 6.0;
            p.highlights = -30.0;
            p.shadows = 24.0;
            p.blacks = 10.0;
            p.saturation = -18.0;
            p.hsl.saturation.green = -30.0;
            p.effects.orton_glow = 28.0;
            p.effects.fade = 12.0;
        },
    ));
    list.push(make_preset(
        "land-ocean-crystal",
        "Ocean Crystal Deep",
        cat,
        "Biển sâu sắc nét, bọt sóng trắng tinh và màu nước ngọc lam trong vắt.",
        &["landscape", "ocean", "crisp", "aqua"],
        |p| {
            p.contrast = 22.0;
            p.highlights = -30.0;
            p.shadows = 22.0;
            p.whites = 16.0;
            p.clarity = 22.0;
            p.dehaze = 18.0;
            p.vibrance = 24.0;
            p.hsl.hue.blue = -18.0;
            p.hsl.saturation.aqua = 28.0;
            p.hsl.luminance.blue = -12.0;
            p.detail.sharpen_amount = 46.0;
        },
    ));
    list.push(make_preset(
        "land-autumn-maple",
        "Autumn Maple Gold",
        cat,
        "Biến sắc lá xanh sang vàng đồng & đỏ phong mùa thu quyến rũ.",
        &["landscape", "autumn", "warm", "foliage"],
        |p| {
            p.temperature = 14.0;
            p.contrast = 18.0;
            p.highlights = -24.0;
            p.shadows = 18.0;
            p.vibrance = 20.0;
            p.hsl.hue.green = -68.0;
            p.hsl.hue.yellow = -28.0;
            p.hsl.saturation.orange = 28.0;
            p.hsl.saturation.red = 20.0;
            p.hsl.saturation.green = -22.0;
            p.detail.sharpen_amount = 40.0;
        },
    ));
    list.push(make_preset(
        "land-desert-drama",
        "Desert Sun Drama",
        cat,
        "Nắng gắt sa mạc đầy uy lực, cát nổi vân 3D và bầu trời xanh thẫm.",
        &["landscape", "desert", "drama", "crisp"],
        |p| {
            p.temperature = 14.0;
            p.contrast = 26.0;
            p.highlights = -36.0;
            p.shadows = 18.0;
            p.blacks = -18.0;
            p.texture = 28.0;
            p.clarity = 28.0;
            p.dehaze = 20.0;
            p.hsl.luminance.blue = -26.0;
            p.detail.sharpen_amount = 50.0;
        },
    ));

    // =========================================================================
    // 08. STREET & URBAN NIGHT (8)
    // =========================================================================
    let cat = "08. Street & Urban Night";
    list.push(make_preset(
        "street-tokyo-midnight",
        "Tokyo Midnight Blue",
        cat,
        "Xanh đêm Tokyo sạch bóng, đèn bảng hiệu neon nổi bật và tương phản cao cấp.",
        &["street", "tokyo", "night", "blue"],
        |p| {
            p.temperature = -14.0;
            p.tint = 8.0;
            p.contrast = 24.0;
            p.highlights = -22.0;
            p.shadows = 20.0;
            p.blacks = -16.0;
            p.clarity = 20.0;
            p.vibrance = 24.0;
            p.hsl.hue.blue = -14.0;
            p.hsl.saturation.aqua = 28.0;
            p.hsl.saturation.red = 22.0;
            p.color_grading.shadows = ColorWheel::new(220.0, 26.0, -4.0);
            p.effects.halation = 34.0;
            p.detail.sharpen_amount = 42.0;
        },
    ));
    list.push(make_preset(
        "street-leica-punch",
        "Leica Street Punch",
        cat,
        "Chất ống kính Leica M: tương phản vi mô dày khối, đỏ/đen sâu và nét đứt tay.",
        &["street", "leica", "crisp", "punch"],
        |p| {
            p.contrast = 26.0;
            p.highlights = -22.0;
            p.shadows = 12.0;
            p.whites = 12.0;
            p.blacks = -18.0;
            p.texture = 22.0;
            p.clarity = 24.0;
            p.saturation = -8.0;
            p.vibrance = 16.0;
            p.hsl.saturation.red = 18.0;
            p.hsl.luminance.red = -10.0;
            p.effects.vignette_amount = -20.0;
            p.detail.sharpen_amount = 52.0;
        },
    ));
    list.push(make_preset(
        "street-rainy-asphalt",
        "Rainy Asphalt Reflection",
        cat,
        "Tăng độ bóng mặt đường ướt, làm sạch bóng tối và bật sắc đèn phản chiếu.",
        &["street", "rain", "night", "reflections"],
        |p| {
            p.temperature = -8.0;
            p.contrast = 26.0;
            p.highlights = -18.0;
            p.shadows = 22.0;
            p.blacks = -18.0;
            p.texture = 26.0;
            p.clarity = 26.0;
            p.dehaze = 16.0;
            p.vibrance = 22.0;
            p.effects.halation = 30.0;
            p.detail.sharpen_amount = 48.0;
        },
    ));
    list.push(make_preset(
        "street-urban-concrete",
        "Urban Concrete Minimal",
        cat,
        "Bê tông xám lạnh tối giản kiến trúc, sắc độ tinh gọn kiểu tạp chí Monocle.",
        &["street", "architecture", "minimal", "concrete"],
        |p| {
            p.temperature = -10.0;
            p.contrast = 18.0;
            p.highlights = -20.0;
            p.shadows = 16.0;
            p.clarity = 22.0;
            p.saturation = -36.0;
            p.vibrance = 10.0;
            p.detail.sharpen_amount = 48.0;
        },
    ));
    list.push(make_preset(
        "street-cyberpunk-glow",
        "Neon Cyberpunk Glow",
        cat,
        "Tách sắc tím hồng & xanh điện mạnh mẽ cùng bloom ánh sáng đêm đậm chất điện ảnh.",
        &["street", "cyberpunk", "neon", "night"],
        |p| {
            p.temperature = -14.0;
            p.tint = 20.0;
            p.contrast = 26.0;
            p.highlights = -16.0;
            p.shadows = 18.0;
            p.clarity = 20.0;
            p.lut_id = Some("lut:cyber-neon".to_string());
            p.lut_intensity = 72.0;
            p.effects.halation = 50.0;
            p.detail.sharpen_amount = 40.0;
        },
    ));
    list.push(make_preset(
        "street-mono-grit",
        "Monochrome Street Grit",
        cat,
        "Đen trắng đường phố góc cạnh, cấu trúc gai góc và viền tối tập trung chủ thể.",
        &["street", "bw", "grit", "high-contrast"],
        |p| {
            p.black_and_white = true;
            p.contrast = 34.0;
            p.whites = 18.0;
            p.blacks = -22.0;
            p.texture = 26.0;
            p.clarity = 32.0;
            p.effects.grain_amount = 30.0;
            p.effects.vignette_amount = -24.0;
            p.detail.sharpen_amount = 48.0;
        },
    ));
    list.push(make_preset(
        "street-subway-tungsten",
        "Subway Tungsten Film",
        cat,
        "Tông đèn sợi đốt/huỳnh quang tàu điện ngầm đậm chất phim tài liệu Mỹ.",
        &["street", "tungsten", "film", "night"],
        |p| {
            p.temperature = -12.0;
            p.tint = -10.0;
            p.contrast = 20.0;
            p.highlights = -24.0;
            p.shadows = 18.0;
            p.color_grading.shadows = ColorWheel::new(165.0, 20.0, 0.0);
            p.color_grading.highlights = ColorWheel::new(44.0, 20.0, 0.0);
            p.effects.grain_amount = 24.0;
            p.effects.halation = 24.0;
        },
    ));
    list.push(make_preset(
        "street-brutalist",
        "Brutalist Architecture",
        cat,
        "Đường nét hình học sắc lẹm, độ trong cao và màu trầm kim loại.",
        &["architecture", "brutalist", "sharp"],
        |p| {
            p.temperature = -8.0;
            p.contrast = 28.0;
            p.highlights = -22.0;
            p.shadows = 14.0;
            p.whites = 16.0;
            p.blacks = -20.0;
            p.texture = 28.0;
            p.clarity = 32.0;
            p.dehaze = 16.0;
            p.saturation = -28.0;
            p.detail.sharpen_amount = 56.0;
        },
    ));

    // =========================================================================
    // 09. FOOD, COFFEE & PRODUCT E-COMMERCE (8)
    // =========================================================================
    let cat = "09. Food, Coffee & Product";
    list.push(make_preset(
        "food-michelin-pop",
        "Michelin Dish Pop",
        cat,
        "Món ăn trông cực kỳ ngon mắt: ánh bóng mượt, đỏ/cam ấm tươi và chi tiết sắc nét.",
        &["food", "restaurant", "crisp", "warm"],
        |p| {
            p.exposure = 0.14;
            p.temperature = 10.0;
            p.contrast = 18.0;
            p.highlights = -22.0;
            p.shadows = 24.0;
            p.texture = 24.0;
            p.clarity = 18.0;
            p.vibrance = 24.0;
            p.hsl.saturation.red = 18.0;
            p.hsl.saturation.orange = 20.0;
            p.hsl.saturation.green = 16.0;
            p.effects.vignette_amount = -14.0;
            p.detail.sharpen_amount = 52.0;
        },
    ));
    list.push(make_preset(
        "food-bakery-warm",
        "Artisan Bakery Warm",
        cat,
        "Bánh ngọt & cà phê sáng ấm áp, vỏ bánh vàng giòn rực rỡ và ánh sáng dịu.",
        &["food", "bakery", "warm", "golden"],
        |p| {
            p.exposure = 0.16;
            p.temperature = 16.0;
            p.contrast = 14.0;
            p.highlights = -24.0;
            p.shadows = 26.0;
            p.texture = 20.0;
            p.vibrance = 18.0;
            p.hsl.saturation.orange = 20.0;
            p.hsl.luminance.orange = 8.0;
            p.detail.sharpen_amount = 44.0;
        },
    ));
    list.push(make_preset(
        "food-specialty-coffee",
        "Specialty Coffee Rich",
        cat,
        "Nổi bật giọt nước đá, vân hạt cà phê và màu crema hổ phách trên nền đá tối.",
        &["coffee", "drink", "product", "rich"],
        |p| {
            p.temperature = 10.0;
            p.contrast = 24.0;
            p.highlights = -20.0;
            p.shadows = 16.0;
            p.whites = 14.0;
            p.blacks = -18.0;
            p.texture = 28.0;
            p.clarity = 24.0;
            p.vibrance = 18.0;
            p.hsl.saturation.orange = 22.0;
            p.hsl.saturation.blue = -30.0;
            p.effects.vignette_amount = -22.0;
            p.detail.sharpen_amount = 58.0;
        },
    ));
    list.push(make_preset(
        "product-luxury-minimal",
        "Minimal Luxury Product",
        cat,
        "Ảnh sản phẩm cao cấp đồng hồ/nước hoa/công nghệ: kim loại bóng sắc, nền sạch sâu.",
        &["product", "luxury", "ecommerce", "crisp"],
        |p| {
            p.contrast = 24.0;
            p.highlights = -18.0;
            p.shadows = 14.0;
            p.whites = 18.0;
            p.blacks = -16.0;
            p.texture = 26.0;
            p.clarity = 22.0;
            p.dehaze = 10.0;
            p.saturation = -8.0;
            p.vibrance = 14.0;
            p.detail.sharpen_amount = 60.0;
            p.detail.sharpen_masking = 18.0;
        },
    ));
    list.push(make_preset(
        "product-apple-white",
        "Clean Apple Studio White",
        cat,
        "Nền trắng sáng tinh khiết, màu trung thực tuyệt đối cho sàn TMĐT Shopee/Web.",
        &["product", "white", "ecommerce", "clean"],
        |p| {
            p.exposure = 0.24;
            p.temperature = -3.0;
            p.contrast = 16.0;
            p.highlights = -8.0;
            p.shadows = 24.0;
            p.whites = 28.0;
            p.blacks = -10.0;
            p.texture = 20.0;
            p.clarity = 14.0;
            p.vibrance = 14.0;
            p.detail.sharpen_amount = 54.0;
        },
    ));
    list.push(make_preset(
        "food-dark-beverage",
        "Dark Moody Beverage",
        cat,
        "Đồ uống/cocktail trên nền tối sang trọng, ánh sáng phản chiếu thuỷ tinh lung linh.",
        &["food", "drink", "dark", "moody"],
        |p| {
            p.exposure = -0.14;
            p.contrast = 28.0;
            p.highlights = -14.0;
            p.shadows = -8.0;
            p.whites = 20.0;
            p.blacks = -24.0;
            p.texture = 24.0;
            p.clarity = 24.0;
            p.vibrance = 20.0;
            p.effects.vignette_amount = -28.0;
            p.detail.sharpen_amount = 54.0;
        },
    ));
    list.push(make_preset(
        "food-organic-bright",
        "Fresh Organic Bright",
        cat,
        "Rau củ/trái cây tươi mọng sáng trong, xanh lá sống động và nền sáng hiện đại.",
        &["food", "fresh", "bright", "organic"],
        |p| {
            p.exposure = 0.22;
            p.contrast = 12.0;
            p.highlights = -18.0;
            p.shadows = 28.0;
            p.whites = 14.0;
            p.texture = 18.0;
            p.vibrance = 26.0;
            p.hsl.saturation.green = 22.0;
            p.hsl.luminance.green = 10.0;
            p.detail.sharpen_amount = 46.0;
        },
    ));
    list.push(make_preset(
        "food-street-vibrant",
        "Street Food Vibrant",
        cat,
        "Ẩm thực đường phố bùng nổ hương vị, độ nét cao và sắc nóng hấp dẫn.",
        &["food", "street-food", "vibrant"],
        |p| {
            p.temperature = 12.0;
            p.contrast = 22.0;
            p.highlights = -24.0;
            p.shadows = 24.0;
            p.texture = 24.0;
            p.clarity = 20.0;
            p.vibrance = 30.0;
            p.hsl.saturation.red = 22.0;
            p.hsl.saturation.orange = 24.0;
            p.detail.sharpen_amount = 50.0;
        },
    ));

    // =========================================================================
    // 10. WEDDING & LIFESTYLE AIRY (8)
    // =========================================================================
    let cat = "10. Wedding & Lifestyle";
    list.push(make_preset(
        "wed-timeless-ivory",
        "Timeless Ivory Airy",
        cat,
        "Ảnh cưới trong sáng chuẩn phim medium format: váy trắng tinh khôi, lá xanh dịu.",
        &["wedding", "airy", "ivory", "clean"],
        |p| {
            p.exposure = 0.28;
            p.temperature = 4.0;
            p.contrast = -6.0;
            p.highlights = -32.0;
            p.shadows = 38.0;
            p.whites = 10.0;
            p.vibrance = 10.0;
            p.hsl.hue.green = 14.0;
            p.hsl.saturation.green = -32.0;
            p.hsl.luminance.orange = 14.0;
            p.detail.skin_smooth = 24.0;
            p.detail.sharpen_amount = 34.0;
        },
    ));
    list.push(make_preset(
        "wed-romantic-warm",
        "Romantic Warm Film",
        cat,
        "Hơi ấm lãng mạn nhẹ nhàng, da mượt tự nhiên và tương phản phim sang trọng.",
        &["wedding", "romantic", "warm", "film"],
        |p| {
            p.exposure = 0.16;
            p.temperature = 14.0;
            p.tint = 4.0;
            p.contrast = 8.0;
            p.highlights = -28.0;
            p.shadows = 26.0;
            p.hsl.saturation.green = -28.0;
            p.hsl.luminance.orange = 12.0;
            p.color_grading.highlights = ColorWheel::new(42.0, 16.0, 2.0);
            p.effects.grain_amount = 12.0;
            p.detail.skin_smooth = 22.0;
        },
    ));
    list.push(make_preset(
        "wed-boho-earth",
        "Editorial Boho Earth",
        cat,
        "Tông đất caramel & olive sang trọng rất được ưa chuộng cho ảnh cưới ngoại cảnh.",
        &["wedding", "boho", "earth", "editorial"],
        |p| {
            p.temperature = 16.0;
            p.contrast = 14.0;
            p.highlights = -30.0;
            p.shadows = 20.0;
            p.saturation = -14.0;
            p.hsl.hue.green = -48.0;
            p.hsl.saturation.green = -44.0;
            p.hsl.hue.yellow = -24.0;
            p.hsl.saturation.blue = -34.0;
            p.color_grading.shadows = ColorWheel::new(34.0, 14.0, 0.0);
            p.effects.fade = 10.0;
        },
    ));
    list.push(make_preset(
        "wed-champagne-glow",
        "Soft Champagne Glow",
        cat,
        "Ánh sâm panh lung linh tiệc cưới, da rạng rỡ và độ sáng mơ màng.",
        &["wedding", "champagne", "glow"],
        |p| {
            p.exposure = 0.20;
            p.temperature = 12.0;
            p.tint = 6.0;
            p.highlights = -24.0;
            p.shadows = 28.0;
            p.color_grading.highlights = ColorWheel::new(44.0, 20.0, 4.0);
            p.effects.orton_glow = 20.0;
            p.detail.skin_smooth = 28.0;
        },
    ));
    list.push(make_preset(
        "wed-documentary-clean",
        "Classic Documentary Clean",
        cat,
        "Phóng sự cưới chân thật, màu bền vững theo thời gian và sắc nét khoảnh khắc.",
        &["wedding", "documentary", "clean", "true"],
        |p| {
            p.exposure = 0.10;
            p.contrast = 14.0;
            p.highlights = -24.0;
            p.shadows = 22.0;
            p.whites = 10.0;
            p.blacks = -8.0;
            p.clarity = 10.0;
            p.vibrance = 12.0;
            p.detail.sharpen_amount = 40.0;
        },
    ));
    list.push(make_preset(
        "wed-sunset-beach",
        "Sunset Beach Love",
        cat,
        "Biển hoàng hôn ấm ngọt, nước biển dịu xanh và bầu trời chuyển sắc mượt.",
        &["wedding", "beach", "sunset"],
        |p| {
            p.exposure = 0.14;
            p.temperature = 16.0;
            p.tint = 8.0;
            p.highlights = -34.0;
            p.shadows = 30.0;
            p.vibrance = 20.0;
            p.hsl.hue.blue = -14.0;
            p.color_grading.highlights = ColorWheel::new(36.0, 20.0, 2.0);
            p.effects.orton_glow = 14.0;
        },
    ));
    list.push(make_preset(
        "wed-garden-dew",
        "Garden Pastel Dew",
        cat,
        "Khu vườn buổi sáng tươi mát, xanh lá thanh tao và tông hoa pastel nhẹ.",
        &["wedding", "garden", "pastel", "fresh"],
        |p| {
            p.exposure = 0.24;
            p.contrast = -4.0;
            p.highlights = -26.0;
            p.shadows = 32.0;
            p.vibrance = 14.0;
            p.hsl.hue.green = 12.0;
            p.hsl.saturation.green = -18.0;
            p.hsl.luminance.green = 14.0;
            p.detail.sharpen_amount = 34.0;
        },
    ));
    list.push(make_preset(
        "wed-candlelight",
        "Intimate Candlelight",
        cat,
        "Tiệc tối ánh nến ấm áp, khử nhiễu mượt ISO cao và giữ không khí sang trọng.",
        &["wedding", "night", "candlelight", "warm"],
        |p| {
            p.exposure = 0.15;
            p.temperature = 10.0;
            p.contrast = 16.0;
            p.highlights = -30.0;
            p.shadows = 26.0;
            p.detail.noise_luminance = 26.0;
            p.detail.noise_color = 28.0;
            p.effects.halation = 24.0;
            p.effects.vignette_amount = -18.0;
        },
    ));

    // =========================================================================
    // 11. BLACK & WHITE FINE ART (8)
    // =========================================================================
    let cat = "11. Black & White Fine Art";
    list.push(make_preset(
        "bw-ansel-zone",
        "Ansel Zone System Master",
        cat,
        "Hệ thống 10 vùng sáng Ansel Adams: trời đen kịch tính, mây trắng tinh và vân đá sắc lẹm.",
        &["bw", "landscape", "fine-art", "dramatic"],
        |p| {
            p.black_and_white = true;
            p.contrast = 34.0;
            p.highlights = -22.0;
            p.shadows = 16.0;
            p.whites = 24.0;
            p.blacks = -24.0;
            p.clarity = 28.0;
            p.dehaze = 18.0;
            p.bw_mix.red = 26.0;
            p.bw_mix.orange = 18.0;
            p.bw_mix.blue = -48.0;
            p.bw_mix.aqua = -34.0;
            p.detail.sharpen_amount = 52.0;
        },
    ));
    list.push(make_preset(
        "bw-leica-monochrom",
        "Leica Monochrom Pure",
        cat,
        "Đen trắng cảm biến đơn sắc Leica: độ chuyển xám mịn tuyệt đối, chiều sâu 3D.",
        &["bw", "leica", "pure", "clean"],
        |p| {
            p.black_and_white = true;
            p.contrast = 24.0;
            p.highlights = -16.0;
            p.shadows = 14.0;
            p.whites = 14.0;
            p.blacks = -16.0;
            p.clarity = 16.0;
            p.bw_mix.orange = 20.0;
            p.bw_mix.blue = -20.0;
            p.detail.sharpen_amount = 46.0;
        },
    ));
    list.push(make_preset(
        "bw-silver-matte",
        "Silver Gelatin Matte",
        cat,
        "Chất ảnh rọi phòng tối trên giấy bạc matte: đen nâng nhẹ và hạt phim tinh tế.",
        &["bw", "matte", "silver", "film"],
        |p| {
            p.black_and_white = true;
            p.contrast = 18.0;
            p.highlights = -20.0;
            p.shadows = 18.0;
            p.effects.fade = 22.0;
            p.effects.grain_amount = 24.0;
        },
    ));
    list.push(make_preset(
        "bw-high-key-fashion",
        "High-Key Fashion B&W",
        cat,
        "Đen trắng sáng cao thời trang, da phát sáng mượt mà và sạch sẽ.",
        &["bw", "high-key", "fashion", "portrait"],
        |p| {
            p.black_and_white = true;
            p.exposure = 0.42;
            p.contrast = 14.0;
            p.highlights = -10.0;
            p.shadows = 34.0;
            p.whites = 22.0;
            p.bw_mix.orange = 34.0;
            p.bw_mix.red = 22.0;
            p.detail.skin_smooth = 24.0;
        },
    ));
    list.push(make_preset(
        "bw-low-key-noir",
        "Low-Key Dramatic Noir",
        cat,
        "Đen trắng bí ẩn giàu bóng đổ sâu, ánh sáng ven sắc lạnh.",
        &["bw", "noir", "low-key", "dramatic"],
        |p| {
            p.black_and_white = true;
            p.exposure = -0.25;
            p.contrast = 42.0;
            p.whites = 16.0;
            p.blacks = -32.0;
            p.clarity = 24.0;
            p.effects.vignette_amount = -32.0;
            p.detail.sharpen_amount = 44.0;
        },
    ));
    list.push(make_preset(
        "bw-infrared-dream",
        "Infrared Foliage Dream",
        cat,
        "Hiệu ứng phim hồng ngoại: tán cây trắng tuyết lung linh trên nền trời đen tuyền.",
        &["bw", "infrared", "creative", "landscape"],
        |p| {
            p.black_and_white = true;
            p.contrast = 28.0;
            p.bw_mix.green = 75.0;
            p.bw_mix.yellow = 60.0;
            p.bw_mix.blue = -65.0;
            p.bw_mix.aqua = -50.0;
            p.effects.orton_glow = 22.0;
        },
    ));
    list.push(make_preset(
        "bw-sepia-archival",
        "Sepia Archival Warm",
        cat,
        "Đen trắng nhuộm sepia ấm bảo tàng, cổ điển sang trọng không bị sến.",
        &["bw", "sepia", "vintage", "archival"],
        |p| {
            p.saturation = -88.0;
            p.contrast = 20.0;
            p.highlights = -16.0;
            p.shadows = 14.0;
            p.color_grading.midtones = ColorWheel::new(36.0, 22.0, 0.0);
            p.color_grading.shadows = ColorWheel::new(32.0, 16.0, -4.0);
            p.effects.fade = 12.0;
            p.effects.grain_amount = 18.0;
        },
    ));
    list.push(make_preset(
        "bw-selenium-cool",
        "Selenium Cool Print",
        cat,
        "Bản in phòng tối phủ selenium ánh xanh lam trầm lạnh cực kỳ tinh tế.",
        &["bw", "selenium", "cool", "fine-art"],
        |p| {
            p.saturation = -92.0;
            p.contrast = 26.0;
            p.whites = 14.0;
            p.blacks = -16.0;
            p.color_grading.shadows = ColorWheel::new(225.0, 18.0, -4.0);
            p.color_grading.highlights = ColorWheel::new(210.0, 8.0, 2.0);
            p.detail.sharpen_amount = 42.0;
        },
    ));

    // =========================================================================
    // 12. CREATIVE & EDITORIAL MOODS (8)
    // =========================================================================
    let cat = "12. Creative & Editorial";
    list.push(make_preset(
        "ed-soft-matte-fade",
        "Soft Matte Fade",
        cat,
        "Đen nâng mượt phong cách tạp chí Kinfolk, dịu nhẹ tinh giản.",
        &["editorial", "matte", "fade", "minimal"],
        |p| {
            p.contrast = 8.0;
            p.highlights = -26.0;
            p.shadows = 22.0;
            p.saturation = -18.0;
            p.tone_curve.rgb = curve(&[(0.0, 24.0), (56.0, 54.0), (196.0, 202.0), (255.0, 240.0)]);
            p.effects.fade = 16.0;
            p.effects.grain_amount = 14.0;
        },
    ));
    list.push(make_preset(
        "ed-sage-cream",
        "Matte Sage & Cream",
        cat,
        "Xanh lá xô thơm (sage) kết hợp kem ấm — chuẩn thẩm mỹ lifestyle hiện đại.",
        &["editorial", "sage", "cream", "aesthetic"],
        |p| {
            p.temperature = 8.0;
            p.contrast = 6.0;
            p.highlights = -24.0;
            p.shadows = 24.0;
            p.saturation = -16.0;
            p.hsl.hue.green = 12.0;
            p.hsl.saturation.green = -34.0;
            p.hsl.luminance.green = 10.0;
            p.hsl.saturation.blue = -30.0;
            p.color_grading.highlights = ColorWheel::new(46.0, 14.0, 2.0);
            p.effects.fade = 14.0;
        },
    ));
    list.push(make_preset(
        "ed-copper-teal",
        "Copper & Teal Luxury",
        cat,
        "Đồng ánh kim sang trọng tương phản xanh teal trầm cho du lịch & thời trang.",
        &["editorial", "copper", "teal", "luxury"],
        |p| {
            p.contrast = 22.0;
            p.highlights = -22.0;
            p.shadows = 16.0;
            p.blacks = -14.0;
            p.clarity = 16.0;
            p.hsl.hue.yellow = -30.0;
            p.hsl.hue.green = -50.0;
            p.hsl.saturation.green = -45.0;
            p.hsl.hue.blue = -20.0;
            p.calibration.blue_hue = -44.0;
            p.color_grading.shadows = ColorWheel::new(194.0, 22.0, -4.0);
            p.color_grading.highlights = ColorWheel::new(32.0, 18.0, 2.0);
        },
    ));
    list.push(make_preset(
        "ed-pastel-bloom",
        "Pastel Dream Bloom",
        cat,
        "Ánh sáng khuếch tán mềm mộng mơ với bảng màu hoa cỏ dịu ngọt.",
        &["editorial", "dream", "bloom", "pastel"],
        |p| {
            p.exposure = 0.22;
            p.tint = 8.0;
            p.contrast = -10.0;
            p.highlights = -22.0;
            p.shadows = 32.0;
            p.vibrance = 18.0;
            p.effects.orton_glow = 36.0;
            p.effects.fade = 10.0;
        },
    ));
    list.push(make_preset(
        "ed-bleach-bypass",
        "Bleach Bypass Raw",
        cat,
        "Hiệu ứng bỏ qua bước tẩy bạc điện ảnh: sắc kim loại gai góc, tương phản mạnh.",
        &["editorial", "bleach-bypass", "raw", "dramatic"],
        |p| {
            p.contrast = 34.0;
            p.highlights = -16.0;
            p.blacks = -20.0;
            p.clarity = 28.0;
            p.saturation = -46.0;
            p.lut_id = Some("lut:bleach-bypass".to_string());
            p.lut_intensity = 65.0;
            p.effects.grain_amount = 20.0;
            p.detail.sharpen_amount = 46.0;
        },
    ));
    list.push(make_preset(
        "ed-cross-process",
        "Cross-Process Retro",
        cat,
        "Rửa phim chéo hoá chất Lomo: bóng tối xanh lơ và vùng sáng ánh vàng chanh nghệ thuật.",
        &["editorial", "cross-process", "lomo", "retro"],
        |p| {
            p.contrast = 20.0;
            p.tone_curve.red = curve(&[(0.0, 0.0), (64.0, 48.0), (192.0, 212.0), (255.0, 255.0)]);
            p.tone_curve.green = curve(&[(0.0, 8.0), (128.0, 138.0), (255.0, 248.0)]);
            p.tone_curve.blue = curve(&[(0.0, 24.0), (128.0, 118.0), (255.0, 224.0)]);
            p.effects.grain_amount = 22.0;
            p.effects.vignette_amount = -20.0;
        },
    ));
    list.push(make_preset(
        "ed-swiss-neutral",
        "Minimalist Swiss Neutral",
        cat,
        "Bảng màu trung tính sạch tuyệt đối, đường nét sắc bén kiểu thiết kế Thuỵ Sĩ.",
        &["editorial", "swiss", "neutral", "clean"],
        |p| {
            p.contrast = 16.0;
            p.highlights = -18.0;
            p.shadows = 16.0;
            p.whites = 12.0;
            p.blacks = -10.0;
            p.clarity = 14.0;
            p.saturation = -14.0;
            p.vibrance = 10.0;
            p.detail.sharpen_amount = 46.0;
        },
    ));
    list.push(make_preset(
        "ed-aerochrome-red",
        "Kodak Aerochrome Red",
        cat,
        "Phim hồng ngoại màu huyền thoại biến tán cây xanh thành đỏ thẫm siêu thực.",
        &["editorial", "aerochrome", "surreal", "creative"],
        |p| {
            p.contrast = 20.0;
            p.vibrance = 24.0;
            p.hsl.hue.green = -100.0;
            p.hsl.hue.yellow = -85.0;
            p.hsl.saturation.red = 36.0;
            p.hsl.saturation.magenta = 32.0;
            p.calibration.green_hue = -80.0;
            p.calibration.red_hue = -24.0;
            p.effects.grain_amount = 18.0;
        },
    ));

    list
}

/// Find a built-in preset by exact id or case-insensitive name match.
pub fn find_builtin_preset(id_or_name: &str) -> Option<PhotoPreset> {
    let needle = id_or_name.trim().to_ascii_lowercase();
    builtin_presets().into_iter().find(|p| {
        p.id.to_ascii_lowercase() == needle
            || p.name.to_ascii_lowercase() == needle
            || p.name.to_ascii_lowercase().contains(&needle)
    })
}
