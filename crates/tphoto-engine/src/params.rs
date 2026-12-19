// language: Rust, file: crates/tphoto-engine/src/params.rs, target: macOS aarch64
use serde::{Deserialize, Serialize};

/// Single control point on a Tone Curve in normalized 0..=255 Lightroom coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CurvePoint {
    pub x: f32,
    pub y: f32,
}

impl CurvePoint {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

/// Parametric + Point Tone Curves matching Adobe Lightroom PV11+.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ToneCurve {
    pub highlights: f32, // -100..=100
    pub lights: f32,     // -100..=100
    pub darks: f32,      // -100..=100
    pub shadows: f32,    // -100..=100
    pub rgb: Vec<CurvePoint>,
    pub red: Vec<CurvePoint>,
    pub green: Vec<CurvePoint>,
    pub blue: Vec<CurvePoint>,
}

impl Default for ToneCurve {
    fn default() -> Self {
        let linear = vec![CurvePoint::new(0.0, 0.0), CurvePoint::new(255.0, 255.0)];
        Self {
            highlights: 0.0,
            lights: 0.0,
            darks: 0.0,
            shadows: 0.0,
            rgb: linear.clone(),
            red: linear.clone(),
            green: linear.clone(),
            blue: linear,
        }
    }
}

/// 8-Channel Lightroom HSL / Color Mixer (-100..=100 per channel).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HslChannels {
    pub red: f32,
    pub orange: f32,
    pub yellow: f32,
    pub green: f32,
    pub aqua: f32,
    pub blue: f32,
    pub purple: f32,
    pub magenta: f32,
}

impl HslChannels {
    pub fn as_array(&self) -> [f32; 8] {
        [
            self.red,
            self.orange,
            self.yellow,
            self.green,
            self.aqua,
            self.blue,
            self.purple,
            self.magenta,
        ]
    }

    pub fn scale(&self, factor: f32) -> Self {
        Self {
            red: (self.red * factor).clamp(-100.0, 100.0),
            orange: (self.orange * factor).clamp(-100.0, 100.0),
            yellow: (self.yellow * factor).clamp(-100.0, 100.0),
            green: (self.green * factor).clamp(-100.0, 100.0),
            aqua: (self.aqua * factor).clamp(-100.0, 100.0),
            blue: (self.blue * factor).clamp(-100.0, 100.0),
            purple: (self.purple * factor).clamp(-100.0, 100.0),
            magenta: (self.magenta * factor).clamp(-100.0, 100.0),
        }
    }

    pub fn is_neutral(&self) -> bool {
        self.as_array().iter().all(|v| v.abs() < 1e-4)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HslAdjustments {
    pub hue: HslChannels,
    pub saturation: HslChannels,
    pub luminance: HslChannels,
}

impl HslAdjustments {
    pub fn scale(&self, factor: f32) -> Self {
        Self {
            hue: self.hue.scale(factor),
            saturation: self.saturation.scale(factor),
            luminance: self.luminance.scale(factor),
        }
    }

    pub fn is_neutral(&self) -> bool {
        self.hue.is_neutral() && self.saturation.is_neutral() && self.luminance.is_neutral()
    }
}

/// Single Lightroom Color Grading wheel.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ColorWheel {
    pub hue: f32,        // 0..=360 degrees
    pub saturation: f32, // 0..=100
    pub luminance: f32,  // -100..=100
}

impl ColorWheel {
    pub const fn new(hue: f32, saturation: f32, luminance: f32) -> Self {
        Self {
            hue,
            saturation,
            luminance,
        }
    }

    pub fn scale(&self, factor: f32) -> Self {
        Self {
            hue: self.hue,
            saturation: (self.saturation * factor).clamp(0.0, 100.0),
            luminance: (self.luminance * factor).clamp(-100.0, 100.0),
        }
    }
}

/// 3-Way + Global Color Grading (Lightroom Classic PV11+).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ColorGrading {
    pub shadows: ColorWheel,
    pub midtones: ColorWheel,
    pub highlights: ColorWheel,
    pub global: ColorWheel,
    pub blending: f32, // 0..=100 (default 50)
    pub balance: f32,  // -100..=100 (default 0)
}

impl Default for ColorGrading {
    fn default() -> Self {
        Self {
            shadows: ColorWheel::default(),
            midtones: ColorWheel::default(),
            highlights: ColorWheel::default(),
            global: ColorWheel::default(),
            blending: 50.0,
            balance: 0.0,
        }
    }
}

impl ColorGrading {
    pub fn scale(&self, factor: f32) -> Self {
        Self {
            shadows: self.shadows.scale(factor),
            midtones: self.midtones.scale(factor),
            highlights: self.highlights.scale(factor),
            global: self.global.scale(factor),
            blending: self.blending,
            balance: self.balance,
        }
    }
}

/// Camera Calibration primaries (secret behind pro Lightroom Teal/Orange & Fuji looks).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CameraCalibration {
    pub shadow_tint: f32,      // -100..=100
    pub red_hue: f32,          // -100..=100
    pub red_saturation: f32,   // -100..=100
    pub green_hue: f32,        // -100..=100
    pub green_saturation: f32, // -100..=100
    pub blue_hue: f32,         // -100..=100
    pub blue_saturation: f32,  // -100..=100
}

impl CameraCalibration {
    pub fn scale(&self, factor: f32) -> Self {
        Self {
            shadow_tint: (self.shadow_tint * factor).clamp(-100.0, 100.0),
            red_hue: (self.red_hue * factor).clamp(-100.0, 100.0),
            red_saturation: (self.red_saturation * factor).clamp(-100.0, 100.0),
            green_hue: (self.green_hue * factor).clamp(-100.0, 100.0),
            green_saturation: (self.green_saturation * factor).clamp(-100.0, 100.0),
            blue_hue: (self.blue_hue * factor).clamp(-100.0, 100.0),
            blue_saturation: (self.blue_saturation * factor).clamp(-100.0, 100.0),
        }
    }

    pub fn is_neutral(&self) -> bool {
        self.shadow_tint.abs() < 1e-4
            && self.red_hue.abs() < 1e-4
            && self.red_saturation.abs() < 1e-4
            && self.green_hue.abs() < 1e-4
            && self.green_saturation.abs() < 1e-4
            && self.blue_hue.abs() < 1e-4
            && self.blue_saturation.abs() < 1e-4
    }
}

/// Detail panel (Sharpening & Noise Reduction).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DetailParams {
    pub sharpen_amount: f32,  // 0..=150
    pub sharpen_radius: f32,  // 0.5..=3.0
    pub sharpen_detail: f32,  // 0..=100
    pub sharpen_masking: f32, // 0..=100
    pub noise_luminance: f32, // 0..=100
    pub noise_color: f32,     // 0..=100
    pub skin_smooth: f32,     // 0..=100 (frequency-separated portrait skin retouch)
    pub deband: f32,          // 0..=100 (edge-preserving gradient deband / deposterize)
}

impl Default for DetailParams {
    fn default() -> Self {
        Self {
            sharpen_amount: 0.0,
            sharpen_radius: 1.0,
            sharpen_detail: 25.0,
            sharpen_masking: 0.0,
            noise_luminance: 0.0,
            noise_color: 0.0,
            skin_smooth: 0.0,
            deband: 0.0,
        }
    }
}

/// Effects & Optical Character (Vignette, Grain, 35mm Halation, Orton Glow, Lens).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EffectsParams {
    pub vignette_amount: f32,    // -100..=100
    pub vignette_midpoint: f32,  // 0..=100
    pub vignette_roundness: f32, // -100..=100
    pub vignette_feather: f32,   // 0..=100
    pub grain_amount: f32,       // 0..=100
    pub grain_size: f32,         // 0..=100
    pub grain_roughness: f32,    // 0..=100
    pub halation: f32,           // 0..=100 (35mm optical red/amber highlight bloom)
    pub orton_glow: f32,         // 0..=100 (dreamy soft-focus highlight glow)
    pub fade: f32,               // 0..=100 (film matte black lift)
    pub chromatic_fix: f32,      // 0..=100 (defringe purple/green chromatic aberration)
    pub lens_distortion: f32,    // -100..=100 (barrel / pincushion optical correction)
    pub lens_vignette: f32,      // -100..=100 (optical lens corner falloff correction)
}

impl Default for EffectsParams {
    fn default() -> Self {
        Self {
            vignette_amount: 0.0,
            vignette_midpoint: 50.0,
            vignette_roundness: 0.0,
            vignette_feather: 50.0,
            grain_amount: 0.0,
            grain_size: 25.0,
            grain_roughness: 50.0,
            halation: 0.0,
            orton_glow: 0.0,
            fade: 0.0,
            chromatic_fix: 0.0,
            lens_distortion: 0.0,
            lens_vignette: 0.0,
        }
    }
}

/// Targeted 3D HSL Point Color adjustment swatch (Lightroom Classic Point Color / Capture One Color Editor).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PointColorSwatch {
    pub id: String,
    pub enabled: bool,
    pub src_hue: f32,   // 0..=360 degrees
    pub src_sat: f32,   // 0..=1
    pub src_lum: f32,   // 0..=1
    pub hue_shift: f32, // -100..=100 (maps to -60..+60 deg)
    pub sat_shift: f32, // -100..=100
    pub lum_shift: f32, // -100..=100
    pub range: f32,     // 0..=100 overall falloff width (default 50)
    pub hue_range: f32, // 0..=100 (default 50)
    pub sat_range: f32, // 0..=100 (default 50)
    pub lum_range: f32, // 0..=100 (default 50)
}

impl Default for PointColorSwatch {
    fn default() -> Self {
        Self {
            id: "pc-1".to_string(),
            enabled: true,
            src_hue: 28.0,
            src_sat: 0.45,
            src_lum: 0.55,
            hue_shift: 0.0,
            sat_shift: 0.0,
            lum_shift: 0.0,
            range: 50.0,
            hue_range: 50.0,
            sat_range: 50.0,
            lum_range: 50.0,
        }
    }
}

impl PointColorSwatch {
    pub fn scale(&self, factor: f32) -> Self {
        Self {
            id: self.id.clone(),
            enabled: self.enabled,
            src_hue: self.src_hue,
            src_sat: self.src_sat,
            src_lum: self.src_lum,
            hue_shift: (self.hue_shift * factor).clamp(-100.0, 100.0),
            sat_shift: (self.sat_shift * factor).clamp(-100.0, 100.0),
            lum_shift: (self.lum_shift * factor).clamp(-100.0, 100.0),
            range: self.range,
            hue_range: self.hue_range,
            sat_range: self.sat_range,
            lum_range: self.lum_range,
        }
    }
}

/// Crop, Straighten, Rotation, Flip & Perspective Geometry.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CropTransform {
    pub left: f32,       // 0.0..=1.0
    pub top: f32,        // 0.0..=1.0
    pub right: f32,      // 0.0..=1.0
    pub bottom: f32,     // 0.0..=1.0
    pub straighten: f32, // -45.0..=45.0 degrees
    pub rotate_90: i32,  // 0, 1, 2, 3 quarter turns clockwise
    pub flip_horizontal: bool,
    pub flip_vertical: bool,
    pub perspective_v: f32, // -100..=100
    pub perspective_h: f32, // -100..=100
}

impl Default for CropTransform {
    fn default() -> Self {
        Self {
            left: 0.0,
            top: 0.0,
            right: 1.0,
            bottom: 1.0,
            straighten: 0.0,
            rotate_90: 0,
            flip_horizontal: false,
            flip_vertical: false,
            perspective_v: 0.0,
            perspective_h: 0.0,
        }
    }
}

impl CropTransform {
    pub fn is_identity(&self) -> bool {
        self.left <= 1e-4
            && self.top <= 1e-4
            && (self.right - 1.0).abs() <= 1e-4
            && (self.bottom - 1.0).abs() <= 1e-4
            && self.straighten.abs() <= 1e-4
            && self.rotate_90.rem_euclid(4) == 0
            && !self.flip_horizontal
            && !self.flip_vertical
            && self.perspective_v.abs() <= 1e-4
            && self.perspective_h.abs() <= 1e-4
    }
}

/// Mask boolean combination operator against the preceding active mask layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaskCombineOp {
    #[default]
    Add,
    Subtract,
    Intersect,
}

/// Freehand brush stroke for local masking or AI Object Removal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BrushStroke {
    pub points: Vec<[f32; 2]>, // normalized 0..=1 points
    pub radius: f32,           // brush radius relative to image height (0.005..=0.25)
    pub feather: f32,          // 0..=100
    pub flow: f32,             // 0..=100
    pub erase: bool,
    pub auto_mask: bool,
}

impl Default for BrushStroke {
    fn default() -> Self {
        Self {
            points: Vec::new(),
            radius: 0.045,
            feather: 55.0,
            flow: 100.0,
            erase: false,
            auto_mask: false,
        }
    }
}

/// Optical AI Lens Blur (Bokeh) parameters — 5/7/9-blade aperture, Cat's Eye, Specular Bloom & Subject Depth.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OpticalLensBlurParams {
    pub enabled: bool,
    pub blur_amount: f32,    // 0..=100
    pub focal_distance: f32, // 0..=1 (0.15 = foreground subject, 0.85 = background)
    pub blade_count: u8,     // 5, 7, or 9 polygonal aperture blades
    pub cats_eye: f32,       // 0..=100 mechanical corner bokeh squeeze
    pub specular_bloom: f32, // 0..=100 specular highlight disc boost
    pub depth_mask_rle_b64: String,
    pub depth_mask_w: u32,
    pub depth_mask_h: u32,
}

impl Default for OpticalLensBlurParams {
    fn default() -> Self {
        Self {
            enabled: false,
            blur_amount: 0.0,
            focal_distance: 0.15,
            blade_count: 7,
            cats_eye: 25.0,
            specular_bloom: 35.0,
            depth_mask_rle_b64: String::new(),
            depth_mask_w: 0,
            depth_mask_h: 0,
        }
    }
}

impl OpticalLensBlurParams {
    pub fn scale(&self, factor: f32) -> Self {
        let mut next = self.clone();
        next.blur_amount = (self.blur_amount * factor).clamp(0.0, 100.0);
        next
    }
}

/// Evoto-Class 2-Band Frequency Separation AI Portrait Studio (0đ/photo, 100% offline).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PortraitParams {
    pub skin_smooth_low: f32,    // 0..=100 low-frequency tone evening
    pub skin_texture_keep: f32,  // 0..=100 high-frequency micro-pore retention
    pub blemish_remove: f32,     // 0..=100 auto acne/blemish suppression
    pub dark_circle_remove: f32, // 0..=100 under-eye shadow lift & color neutralize
    pub skin_tone_even: f32,     // 0..=100 unify reddish/blotchy skin hues
    pub shine_remove: f32,       // 0..=100 specular oil shine attenuation
    pub teeth_whiten: f32,       // 0..=100 yellow teeth desaturation & bright lift
    pub eye_enhance: f32,        // 0..=100 iris clarity & catchlight sparkle
    pub face_boxes: Vec<[f32; 4]>,
}

impl Default for PortraitParams {
    fn default() -> Self {
        Self {
            skin_smooth_low: 0.0,
            skin_texture_keep: 75.0,
            blemish_remove: 0.0,
            dark_circle_remove: 0.0,
            skin_tone_even: 0.0,
            shine_remove: 0.0,
            teeth_whiten: 0.0,
            eye_enhance: 0.0,
            face_boxes: Vec::new(),
        }
    }
}

impl PortraitParams {
    pub fn is_identity(&self) -> bool {
        self.skin_smooth_low <= 0.5
            && self.blemish_remove <= 0.5
            && self.dark_circle_remove <= 0.5
            && self.skin_tone_even <= 0.5
            && self.shine_remove <= 0.5
            && self.teeth_whiten <= 0.5
            && self.eye_enhance <= 0.5
    }

    pub fn scale(&self, factor: f32) -> Self {
        Self {
            skin_smooth_low: (self.skin_smooth_low * factor).clamp(0.0, 100.0),
            skin_texture_keep: self.skin_texture_keep,
            blemish_remove: (self.blemish_remove * factor).clamp(0.0, 100.0),
            dark_circle_remove: (self.dark_circle_remove * factor).clamp(0.0, 100.0),
            skin_tone_even: (self.skin_tone_even * factor).clamp(0.0, 100.0),
            shine_remove: (self.shine_remove * factor).clamp(0.0, 100.0),
            teeth_whiten: (self.teeth_whiten * factor).clamp(0.0, 100.0),
            eye_enhance: (self.eye_enhance * factor).clamp(0.0, 100.0),
            face_boxes: self.face_boxes.clone(),
        }
    }
}

/// Local Mask kind (Lightroom Masking + Apple Vision ANE Raster & Brush parity).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MaskShape {
    LinearGradient {
        start_x: f32,
        start_y: f32,
        end_x: f32,
        end_y: f32,
    },
    RadialGradient {
        center_x: f32,
        center_y: f32,
        radius_x: f32,
        radius_y: f32,
        feather: f32, // 0..=100
    },
    LuminanceRange {
        min_luma: f32,   // 0..=1
        max_luma: f32,   // 0..=1
        smoothness: f32, // 0..=1
    },
    ColorRange {
        target_hue: f32, // 0..=360
        hue_range: f32,  // 5..=180
        min_sat: f32,    // 0..=1
    },
    SkyAuto {
        horizon_y: f32, // 0.1..=0.9 (default 0.55)
        feather: f32,   // 0..=100
    },
    SubjectRadial {
        center_x: f32,
        center_y: f32,
        radius: f32,
        feather: f32,
    },
    RasterMask {
        width: u32,
        height: u32,
        alpha_rle_b64: String,
        feather: f32,
    },
    BrushStrokes {
        strokes: Vec<BrushStroke>,
    },
}

/// Non-destructive local adjustment mask layer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LocalMask {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub inverted: bool,
    pub opacity: f32, // 0..=100
    pub combine_op: MaskCombineOp,
    pub shape: MaskShape,
    pub exposure: f32,   // -4..=4
    pub contrast: f32,   // -100..=100
    pub highlights: f32, // -100..=100
    pub shadows: f32,    // -100..=100
    pub temp: f32,       // -100..=100
    pub tint: f32,       // -100..=100
    pub saturation: f32, // -100..=100
    pub clarity: f32,    // -100..=100
    pub dehaze: f32,     // -100..=100
    pub sharpness: f32,  // -100..=100
}

impl Default for LocalMask {
    fn default() -> Self {
        Self {
            id: "mask-1".to_string(),
            name: "Mask 1".to_string(),
            enabled: true,
            inverted: false,
            opacity: 100.0,
            combine_op: MaskCombineOp::Add,
            shape: MaskShape::RadialGradient {
                center_x: 0.5,
                center_y: 0.5,
                radius_x: 0.35,
                radius_y: 0.35,
                feather: 60.0,
            },
            exposure: 0.0,
            contrast: 0.0,
            highlights: 0.0,
            shadows: 0.0,
            temp: 0.0,
            tint: 0.0,
            saturation: 0.0,
            clarity: 0.0,
            dehaze: 0.0,
            sharpness: 0.0,
        }
    }
}

/// Non-destructive Spot Healing / Blemish & Object Removal patch (normalized post-crop 0..=1 coords).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HealSpot {
    pub id: String,
    pub x: f32,          // target center X (0..=1)
    pub y: f32,          // target center Y (0..=1)
    pub source_x: f32,   // donor patch center X (0..=1)
    pub source_y: f32,   // donor patch center Y (0..=1)
    pub radius: f32,     // brush radius relative to image height (0.004..=0.25)
    pub feather: f32,    // edge softness (0..=100)
    pub opacity: f32,    // blend strength (0..=100)
    pub heal_mode: bool, // true = luminance-matched seamless heal, false = direct clone
}

impl Default for HealSpot {
    fn default() -> Self {
        Self {
            id: "heal-1".to_string(),
            x: 0.5,
            y: 0.5,
            source_x: 0.58,
            source_y: 0.5,
            radius: 0.035,
            feather: 55.0,
            opacity: 100.0,
            heal_mode: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FilmLabParams {
    pub enabled: bool,
    /// Subtractive Cyan printer light (-100..=100, absorbs Red in linear optical density)
    pub cmy_cyan: f32,
    /// Subtractive Magenta printer light (-100..=100, absorbs Green in linear optical density)
    pub cmy_magenta: f32,
    /// Subtractive Yellow printer light (-100..=100, absorbs Blue in linear optical density)
    pub cmy_yellow: f32,
    /// Print density & D-max paper shoulder (-100..=100)
    pub print_density: f32,
    /// Smooth linear-light film highlight compression roll-off (0..=100)
    pub film_compression: f32,
    /// Optical specular highlight bloom (0..=100)
    pub optical_bloom: f32,
    /// Photochemical RGB dye-cloud silver grain (0..=100)
    pub rgb_silver_grain: f32,
}

impl Default for FilmLabParams {
    fn default() -> Self {
        Self {
            enabled: false,
            cmy_cyan: 0.0,
            cmy_magenta: 0.0,
            cmy_yellow: 0.0,
            print_density: 0.0,
            film_compression: 0.0,
            optical_bloom: 0.0,
            rgb_silver_grain: 0.0,
        }
    }
}

impl FilmLabParams {
    pub fn scale(&self, f: f32) -> Self {
        Self {
            enabled: self.enabled && f > 0.01,
            cmy_cyan: (self.cmy_cyan * f).clamp(-100.0, 100.0),
            cmy_magenta: (self.cmy_magenta * f).clamp(-100.0, 100.0),
            cmy_yellow: (self.cmy_yellow * f).clamp(-100.0, 100.0),
            print_density: (self.print_density * f).clamp(-100.0, 100.0),
            film_compression: (self.film_compression * f).clamp(0.0, 100.0),
            optical_bloom: (self.optical_bloom * f).clamp(0.0, 100.0),
            rgb_silver_grain: (self.rgb_silver_grain * f).clamp(0.0, 100.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectBlendMode {
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
    SoftLight,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EffectLayer {
    pub id: String,
    pub name: String,
    /// `"bleach_bypass"` | `"split_warmth"` | `"matte_lift"` | `"orton_dream"` | `"film_halation"` | `"clarity_punch"`
    pub kind: String,
    pub enabled: bool,
    /// Layer opacity (0..=100)
    pub opacity: f32,
    /// Effect intensity (0..=100)
    pub intensity: f32,
    pub blend_mode: EffectBlendMode,
}

impl Default for EffectLayer {
    fn default() -> Self {
        Self {
            id: "fx-1".to_string(),
            name: "Effect Layer".to_string(),
            kind: "bleach_bypass".to_string(),
            enabled: true,
            opacity: 60.0,
            intensity: 75.0,
            blend_mode: EffectBlendMode::Normal,
        }
    }
}

impl EffectLayer {
    pub fn scale(&self, f: f32) -> Self {
        let mut c = self.clone();
        c.opacity = (self.opacity * f).clamp(0.0, 100.0);
        c
    }
}

/// Visual Markup / Annotation tool kinds (normalized post-crop 0..=1 coords, non-destructive).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnnotationKind {
    #[default]
    Arrow,
    StepBadge,
    BlurBox,
    MosaicBox,
    Rect,
    Ellipse,
    Line,
    Text,
}

/// Non-destructive interactive visual markup item (arrows, numbered steps, privacy blur/mosaic, boxes, text).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AnnotationItem {
    pub id: String,
    pub kind: AnnotationKind,
    pub visible: bool,
    /// Primary point / box corner 1 (normalized 0..=1)
    pub x1: f32,
    pub y1: f32,
    /// Secondary point / box corner 2 (normalized 0..=1)
    pub x2: f32,
    pub y2: f32,
    /// Hex color string (e.g. `"#F43F5E"`)
    pub color: String,
    /// Optional pill/badge background hex color (`""` = transparent)
    pub bg_color: String,
    /// Stroke thickness relative to image short edge (1..=30, default 4.5)
    pub stroke_width: f32,
    /// Fill opacity for Rect/Ellipse highlighter (0..=100)
    pub fill_opacity: f32,
    /// Blur strength or Mosaic block density (10..=100)
    pub strength: f32,
    /// Corner radius percentage (0..=50)
    pub corner_radius: f32,
    /// Step number (`1, 2, 3...`) for `StepBadge`
    pub number: u32,
    /// Text content for `Text` callout (full UTF-8 Vietnamese supported)
    pub text: String,
    /// Font / badge size percentage relative to short edge (1.5..=14.0)
    pub font_size: f32,
    /// Overall opacity (0..=100)
    pub opacity: f32,
    /// Double-ended arrow toggle
    pub double_arrow: bool,
}

impl Default for AnnotationItem {
    fn default() -> Self {
        Self {
            id: "ann-1".to_string(),
            kind: AnnotationKind::Arrow,
            visible: true,
            x1: 0.3,
            y1: 0.5,
            x2: 0.65,
            y2: 0.35,
            color: "#F43F5E".to_string(),
            bg_color: "rgba(15,17,22,0.82)".to_string(),
            stroke_width: 4.5,
            fill_opacity: 0.0,
            strength: 65.0,
            corner_radius: 8.0,
            number: 1,
            text: "Ghi chú".to_string(),
            font_size: 4.2,
            opacity: 100.0,
            double_arrow: false,
        }
    }
}

/// Non-destructive Brand Image Logo overlay (PNG/WebP/JPG alpha composited at full resolution).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LogoOverlayParams {
    pub enabled: bool,
    /// Absolute path to saved PNG/WebP/JPG logo file
    pub logo_path: String,
    /// `"top_left" | "top_center" | "top_right" | "center_left" | "center" | "center_right" | "bottom_left" | "bottom_center" | "bottom_right" | "custom" | "tile"`
    pub anchor: String,
    /// Custom normalized center X (0..=1) used when `anchor == "custom"`
    pub x: f32,
    /// Custom normalized center Y (0..=1) used when `anchor == "custom"`
    pub y: f32,
    /// Logo width relative to image short edge (4..=65%)
    pub scale: f32,
    /// Opacity (5..=100%)
    pub opacity: f32,
    /// Rotation in degrees (-180..=180)
    pub rotation: f32,
    /// Edge padding percentage for anchored placements (0..=15%)
    pub margin: f32,
    /// `"normal" | "multiply" | "screen" | "soft_light"`
    pub blend_mode: String,
}

impl Default for LogoOverlayParams {
    fn default() -> Self {
        Self {
            enabled: false,
            logo_path: String::new(),
            anchor: "bottom_right".to_string(),
            x: 0.86,
            y: 0.88,
            scale: 16.0,
            opacity: 85.0,
            rotation: 0.0,
            margin: 3.5,
            blend_mode: "normal".to_string(),
        }
    }
}

/// Complete non-destructive Lightroom PV11+ Develop parameter graph.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DevelopParams {
    // White Balance
    pub temperature: f32, // -100..=100 (relative WB shift; 0 = As Shot / 5500K neutral)
    pub tint: f32,        // -100..=100 (green..magenta)

    // Basic Tone
    pub exposure: f32,   // -5.0..=5.0 EV
    pub contrast: f32,   // -100..=100
    pub highlights: f32, // -100..=100
    pub shadows: f32,    // -100..=100
    pub whites: f32,     // -100..=100
    pub blacks: f32,     // -100..=100

    // Presence
    pub texture: f32,    // -100..=100
    pub clarity: f32,    // -100..=100
    pub dehaze: f32,     // -100..=100
    pub vibrance: f32,   // -100..=100
    pub saturation: f32, // -100..=100

    // Monochrome toggle + B&W channel mix
    pub black_and_white: bool,
    pub bw_mix: HslChannels,

    // Advanced Color & Tone Modules
    pub tone_curve: ToneCurve,
    pub hsl: HslAdjustments,
    pub color_grading: ColorGrading,
    pub calibration: CameraCalibration,
    pub detail: DetailParams,
    pub effects: EffectsParams,
    pub crop: CropTransform,

    // 3D LUT reference (built-in id or path to .cube/.3dl/.look)
    pub lut_id: Option<String>,
    pub lut_intensity: f32, // 0..=100

    // Local Adjustment Masks
    pub masks: Vec<LocalMask>,

    // Non-destructive Spot Healing / Clone Patches
    pub heal_spots: Vec<HealSpot>,

    // Phase 1 Pro Color Science (Scene-referred Linear CAT16 + AgX, Point Color, Optical Lens)
    pub linear_color_science: bool,
    pub point_colors: Vec<PointColorSwatch>,
    pub lens_profile_name: Option<String>,

    // Phase 2 Apple Silicon Local AI Studio (Optical Lens Blur Bokeh + Evoto-Class AI Portrait Studio)
    pub lens_blur: OpticalLensBlurParams,
    pub portrait: PortraitParams,

    // Phase 4 True Linear Photochemical Film Lab + Modular Non-Destructive Effect Stack
    pub film_lab: FilmLabParams,
    pub effect_stack: Vec<EffectLayer>,

    // Phase 5 Visual Markup Annotations (Arrows, Numbered Steps, Blur/Mosaic, Boxes, Text) & Brand Logo Overlay
    pub annotations: Vec<AnnotationItem>,
    pub logo_overlay: LogoOverlayParams,
}

impl Default for DevelopParams {
    fn default() -> Self {
        Self {
            temperature: 0.0,
            tint: 0.0,
            exposure: 0.0,
            contrast: 0.0,
            highlights: 0.0,
            shadows: 0.0,
            whites: 0.0,
            blacks: 0.0,
            texture: 0.0,
            clarity: 0.0,
            dehaze: 0.0,
            vibrance: 0.0,
            saturation: 0.0,
            black_and_white: false,
            bw_mix: HslChannels::default(),
            tone_curve: ToneCurve::default(),
            hsl: HslAdjustments::default(),
            color_grading: ColorGrading::default(),
            calibration: CameraCalibration::default(),
            detail: DetailParams::default(),
            effects: EffectsParams::default(),
            crop: CropTransform::default(),
            lut_id: None,
            lut_intensity: 100.0,
            masks: Vec::new(),
            heal_spots: Vec::new(),
            linear_color_science: false,
            point_colors: Vec::new(),
            lens_profile_name: None,
            lens_blur: OpticalLensBlurParams::default(),
            portrait: PortraitParams::default(),
            film_lab: FilmLabParams::default(),
            effect_stack: Vec::new(),
            annotations: Vec::new(),
            logo_overlay: LogoOverlayParams::default(),
        }
    }
}

impl DevelopParams {
    /// Scale preset strength smoothly from 0% (neutral) to 200% (double intensity), matching Lightroom Preset Amount!
    pub fn scaled(&self, amount_percent: f32) -> Self {
        let f = (amount_percent / 100.0).clamp(0.0, 2.0);
        let scale_curve = |pts: &[CurvePoint]| -> Vec<CurvePoint> {
            pts.iter()
                .map(|p| CurvePoint {
                    x: p.x,
                    y: (p.x + (p.y - p.x) * f).clamp(0.0, 255.0),
                })
                .collect()
        };

        Self {
            temperature: (self.temperature * f).clamp(-100.0, 100.0),
            tint: (self.tint * f).clamp(-100.0, 100.0),
            exposure: (self.exposure * f).clamp(-5.0, 5.0),
            contrast: (self.contrast * f).clamp(-100.0, 100.0),
            highlights: (self.highlights * f).clamp(-100.0, 100.0),
            shadows: (self.shadows * f).clamp(-100.0, 100.0),
            whites: (self.whites * f).clamp(-100.0, 100.0),
            blacks: (self.blacks * f).clamp(-100.0, 100.0),
            texture: (self.texture * f).clamp(-100.0, 100.0),
            clarity: (self.clarity * f).clamp(-100.0, 100.0),
            dehaze: (self.dehaze * f).clamp(-100.0, 100.0),
            vibrance: (self.vibrance * f).clamp(-100.0, 100.0),
            saturation: (self.saturation * f).clamp(-100.0, 100.0),
            black_and_white: self.black_and_white && f > 0.01,
            bw_mix: self.bw_mix.scale(f),
            tone_curve: ToneCurve {
                highlights: (self.tone_curve.highlights * f).clamp(-100.0, 100.0),
                lights: (self.tone_curve.lights * f).clamp(-100.0, 100.0),
                darks: (self.tone_curve.darks * f).clamp(-100.0, 100.0),
                shadows: (self.tone_curve.shadows * f).clamp(-100.0, 100.0),
                rgb: scale_curve(&self.tone_curve.rgb),
                red: scale_curve(&self.tone_curve.red),
                green: scale_curve(&self.tone_curve.green),
                blue: scale_curve(&self.tone_curve.blue),
            },
            hsl: self.hsl.scale(f),
            color_grading: self.color_grading.scale(f),
            calibration: self.calibration.scale(f),
            detail: DetailParams {
                sharpen_amount: (self.detail.sharpen_amount * f).clamp(0.0, 150.0),
                sharpen_radius: self.detail.sharpen_radius,
                sharpen_detail: self.detail.sharpen_detail,
                sharpen_masking: self.detail.sharpen_masking,
                noise_luminance: (self.detail.noise_luminance * f).clamp(0.0, 100.0),
                noise_color: (self.detail.noise_color * f).clamp(0.0, 100.0),
                skin_smooth: (self.detail.skin_smooth * f).clamp(0.0, 100.0),
                deband: (self.detail.deband * f).clamp(0.0, 100.0),
            },
            effects: EffectsParams {
                vignette_amount: (self.effects.vignette_amount * f).clamp(-100.0, 100.0),
                vignette_midpoint: self.effects.vignette_midpoint,
                vignette_roundness: self.effects.vignette_roundness,
                vignette_feather: self.effects.vignette_feather,
                grain_amount: (self.effects.grain_amount * f).clamp(0.0, 100.0),
                grain_size: self.effects.grain_size,
                grain_roughness: self.effects.grain_roughness,
                halation: (self.effects.halation * f).clamp(0.0, 100.0),
                orton_glow: (self.effects.orton_glow * f).clamp(0.0, 100.0),
                fade: (self.effects.fade * f).clamp(0.0, 100.0),
                chromatic_fix: (self.effects.chromatic_fix * f).clamp(0.0, 100.0),
                lens_distortion: self.effects.lens_distortion,
                lens_vignette: (self.effects.lens_vignette * f).clamp(-100.0, 100.0),
            },
            crop: self.crop,
            lut_id: self.lut_id.clone(),
            lut_intensity: (self.lut_intensity * f).clamp(0.0, 100.0),
            masks: self
                .masks
                .iter()
                .map(|m| {
                    let mut c = m.clone();
                    c.opacity = (m.opacity * f).clamp(0.0, 100.0);
                    c
                })
                .collect(),
            heal_spots: self.heal_spots.clone(),
            linear_color_science: self.linear_color_science,
            point_colors: self.point_colors.iter().map(|s| s.scale(f)).collect(),
            lens_profile_name: self.lens_profile_name.clone(),
            lens_blur: self.lens_blur.scale(f),
            portrait: self.portrait.scale(f),
            film_lab: self.film_lab.scale(f),
            effect_stack: self.effect_stack.iter().map(|e| e.scale(f)).collect(),
            annotations: self.annotations.clone(),
            logo_overlay: self.logo_overlay.clone(),
        }
    }

    /// Merge non-crop develop look onto existing photo while preserving user's crop, geometry, heal spots, annotations & detected face/depth maps.
    pub fn apply_look_preserving_crop(&self, look: &DevelopParams, amount_percent: f32) -> Self {
        let mut next = look.scaled(amount_percent);
        next.crop = self.crop;
        next.heal_spots = self.heal_spots.clone();
        next.annotations = self.annotations.clone();
        if !next.logo_overlay.enabled && self.logo_overlay.enabled {
            next.logo_overlay = self.logo_overlay.clone();
        }
        if next.portrait.face_boxes.is_empty() && !self.portrait.face_boxes.is_empty() {
            next.portrait.face_boxes = self.portrait.face_boxes.clone();
        }
        if next.lens_blur.depth_mask_rle_b64.is_empty()
            && !self.lens_blur.depth_mask_rle_b64.is_empty()
        {
            next.lens_blur.depth_mask_rle_b64 = self.lens_blur.depth_mask_rle_b64.clone();
            next.lens_blur.depth_mask_w = self.lens_blur.depth_mask_w;
            next.lens_blur.depth_mask_h = self.lens_blur.depth_mask_h;
        }
        next
    }
}
