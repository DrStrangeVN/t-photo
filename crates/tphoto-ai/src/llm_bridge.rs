// language: Rust, file: crates/tphoto-ai/src/llm_bridge.rs, target: macOS aarch64
use crate::director::{interpret_prompt_locally, AiEditSuggestion};
use image::RgbImage;
use serde::{Deserialize, Serialize};
use std::time::Instant;
use tphoto_engine::analysis::{analyze_image, ImageAnalysis};
use tphoto_engine::io::encode_jpeg_data_url;
use tphoto_engine::params::{
    ColorWheel, CurvePoint, DevelopParams, EffectLayer, HslChannels, LogoOverlayParams,
    PointColorSwatch,
};
use tphoto_engine::pipeline::{process_image, resize_fit};

/// Optional external OpenAI-compatible LLM endpoint (supports local `agy-forge` 127.0.0.1:24180/v1, Ollama, OpenAI).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmConfig {
    pub endpoint_url: String,
    pub api_key: String,
    pub model: String,
    pub enabled: bool,
    /// Attach a resized 768px JPEG preview as `image_url` so Vision-LLMs see composition, lighting & skin tone.
    #[serde(default = "default_true")]
    pub vision_enabled: bool,
    /// Run a second visual self-critique pass on the rendered preview to fix highlight clipping or cast.
    #[serde(default)]
    pub two_pass_critique: bool,
}

fn default_true() -> bool {
    true
}

impl Default for LlmConfig {
    fn default() -> Self {
        Self {
            endpoint_url: "http://127.0.0.1:24180/v1/chat/completions".to_string(),
            api_key: String::new(),
            model: "auto".to_string(),
            enabled: false,
            vision_enabled: true,
            two_pass_critique: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmDiscoveryResult {
    pub reachable: bool,
    pub models_url: String,
    pub models: Vec<String>,
    pub selected_model: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmTestResult {
    pub ok: bool,
    pub resolved_model: String,
    pub latency_ms: u64,
    pub explanation: String,
    pub error: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct PartialHslChannels {
    red: Option<f32>,
    orange: Option<f32>,
    yellow: Option<f32>,
    green: Option<f32>,
    aqua: Option<f32>,
    blue: Option<f32>,
    purple: Option<f32>,
    magenta: Option<f32>,
}

impl PartialHslChannels {
    fn apply_into(&self, dst: &mut HslChannels) {
        if let Some(v) = self.red {
            dst.red = v.clamp(-100.0, 100.0);
        }
        if let Some(v) = self.orange {
            dst.orange = v.clamp(-100.0, 100.0);
        }
        if let Some(v) = self.yellow {
            dst.yellow = v.clamp(-100.0, 100.0);
        }
        if let Some(v) = self.green {
            dst.green = v.clamp(-100.0, 100.0);
        }
        if let Some(v) = self.aqua {
            dst.aqua = v.clamp(-100.0, 100.0);
        }
        if let Some(v) = self.blue {
            dst.blue = v.clamp(-100.0, 100.0);
        }
        if let Some(v) = self.purple {
            dst.purple = v.clamp(-100.0, 100.0);
        }
        if let Some(v) = self.magenta {
            dst.magenta = v.clamp(-100.0, 100.0);
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct PartialHsl {
    hue: Option<PartialHslChannels>,
    saturation: Option<PartialHslChannels>,
    luminance: Option<PartialHslChannels>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct PartialWheel {
    hue: Option<f32>,
    saturation: Option<f32>,
    luminance: Option<f32>,
}

impl PartialWheel {
    fn apply_into(&self, dst: &mut ColorWheel) {
        if let Some(v) = self.hue {
            dst.hue = v.rem_euclid(360.0);
        }
        if let Some(v) = self.saturation {
            dst.saturation = v.clamp(0.0, 100.0);
        }
        if let Some(v) = self.luminance {
            dst.luminance = v.clamp(-100.0, 100.0);
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct PartialColorGrading {
    shadows: Option<PartialWheel>,
    midtones: Option<PartialWheel>,
    highlights: Option<PartialWheel>,
    global: Option<PartialWheel>,
    blending: Option<f32>,
    balance: Option<f32>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct PartialCalibration {
    shadow_tint: Option<f32>,
    red_hue: Option<f32>,
    red_saturation: Option<f32>,
    green_hue: Option<f32>,
    green_saturation: Option<f32>,
    blue_hue: Option<f32>,
    blue_saturation: Option<f32>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct PartialToneCurve {
    highlights: Option<f32>,
    lights: Option<f32>,
    darks: Option<f32>,
    shadows: Option<f32>,
    rgb: Option<Vec<CurvePoint>>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct PartialDetail {
    sharpen_amount: Option<f32>,
    sharpen_radius: Option<f32>,
    sharpen_detail: Option<f32>,
    sharpen_masking: Option<f32>,
    noise_luminance: Option<f32>,
    noise_color: Option<f32>,
    skin_smooth: Option<f32>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct PartialEffects {
    vignette_amount: Option<f32>,
    vignette_midpoint: Option<f32>,
    vignette_roundness: Option<f32>,
    vignette_feather: Option<f32>,
    grain_amount: Option<f32>,
    grain_size: Option<f32>,
    grain_roughness: Option<f32>,
    halation: Option<f32>,
    orton_glow: Option<f32>,
    fade: Option<f32>,
    chromatic_fix: Option<f32>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct PartialFilmLab {
    enabled: Option<bool>,
    cmy_cyan: Option<f32>,
    cmy_magenta: Option<f32>,
    cmy_yellow: Option<f32>,
    print_density: Option<f32>,
    film_compression: Option<f32>,
    optical_bloom: Option<f32>,
    rgb_silver_grain: Option<f32>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct PartialCrop {
    left: Option<f32>,
    top: Option<f32>,
    right: Option<f32>,
    bottom: Option<f32>,
    straighten: Option<f32>,
    rotate_90: Option<i32>,
    flip_horizontal: Option<bool>,
    flip_vertical: Option<bool>,
    perspective_v: Option<f32>,
    perspective_h: Option<f32>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct LlmDevelopDelta {
    temperature: Option<f32>,
    tint: Option<f32>,
    exposure: Option<f32>,
    contrast: Option<f32>,
    highlights: Option<f32>,
    shadows: Option<f32>,
    whites: Option<f32>,
    blacks: Option<f32>,
    texture: Option<f32>,
    clarity: Option<f32>,
    dehaze: Option<f32>,
    vibrance: Option<f32>,
    saturation: Option<f32>,
    sharpen_amount: Option<f32>,
    sharpen_radius: Option<f32>,
    sharpen_detail: Option<f32>,
    sharpen_masking: Option<f32>,
    noise_luminance: Option<f32>,
    noise_color: Option<f32>,
    skin_smooth: Option<f32>,
    halation: Option<f32>,
    orton_glow: Option<f32>,
    fade: Option<f32>,
    chromatic_fix: Option<f32>,
    vignette_amount: Option<f32>,
    vignette_midpoint: Option<f32>,
    vignette_roundness: Option<f32>,
    vignette_feather: Option<f32>,
    grain_amount: Option<f32>,
    grain_size: Option<f32>,
    grain_roughness: Option<f32>,
    black_and_white: Option<bool>,
    linear_color_science: Option<bool>,
    detail: Option<PartialDetail>,
    effects: Option<PartialEffects>,
    hsl: Option<PartialHsl>,
    color_grading: Option<PartialColorGrading>,
    calibration: Option<PartialCalibration>,
    tone_curve: Option<PartialToneCurve>,
    film_lab: Option<PartialFilmLab>,
    effect_stack: Option<Vec<EffectLayer>>,
    point_colors: Option<Vec<PointColorSwatch>>,
    crop: Option<PartialCrop>,
    logo_overlay: Option<LogoOverlayParams>,
    lut_id: Option<String>,
    lut_intensity: Option<f32>,
    recommended_preset_ids: Option<Vec<String>>,
    explanation: Option<String>,
}

/// Derive `/v1/models` URL from any OpenAI-compatible chat completions or base URL.
pub fn derive_models_url(endpoint_url: &str) -> String {
    let trimmed = endpoint_url.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return "http://127.0.0.1:24180/v1/models".to_string();
    }
    if let Some(prefix) = trimmed.strip_suffix("/chat/completions") {
        return format!("{prefix}/models");
    }
    if trimmed.ends_with("/models") {
        return trimmed.to_string();
    }
    if trimmed.ends_with("/v1") {
        return format!("{trimmed}/models");
    }
    format!("{trimmed}/v1/models")
}

/// Normalize endpoint URL so users can supply either base URL (`http://127.0.0.1:24180`) or full `/v1/chat/completions`.
pub fn normalize_completions_url(endpoint_url: &str) -> String {
    let trimmed = endpoint_url.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return "http://127.0.0.1:24180/v1/chat/completions".to_string();
    }
    if trimmed.ends_with("/chat/completions") {
        return trimmed.to_string();
    }
    if let Some(prefix) = trimmed.strip_suffix("/models") {
        return format!("{prefix}/chat/completions");
    }
    if trimmed.ends_with("/v1") {
        return format!("{trimmed}/chat/completions");
    }
    format!("{trimmed}/v1/chat/completions")
}

fn pick_preferred_model(models: &[String]) -> Option<String> {
    if models.is_empty() {
        return None;
    }
    // Prefer fast/capable general models on agy-forge / OpenAI / Ollama
    let priority = [
        "codex-gpt-6.1-terra",
        "codex-gpt-6.2-sol",
        "codex-gpt-6.1-sol",
        "codex-gpt-6.2-astra",
        "gpt-4o-mini",
        "gpt-4o",
        "claude-sonnet",
        "gemini",
    ];
    for pref in priority {
        if let Some(found) = models
            .iter()
            .find(|m| m.to_ascii_lowercase().contains(pref))
        {
            return Some(found.clone());
        }
    }
    models
        .iter()
        .find(|m| !m.to_ascii_lowercase().contains("embed"))
        .cloned()
        .or_else(|| models.first().cloned())
}

/// Query `/v1/models` on an OpenAI-compatible endpoint (e.g. local `agy-forge` at `127.0.0.1:24180`) to discover live models.
pub fn discover_llm_models(endpoint_url: &str, api_key: &str) -> LlmDiscoveryResult {
    let models_url = derive_models_url(endpoint_url);
    let mut req = ureq::get(&models_url).timeout(std::time::Duration::from_secs(4));
    if !api_key.trim().is_empty() {
        req = req.set("Authorization", &format!("Bearer {}", api_key.trim()));
    }

    match req.call() {
        Ok(resp) => match resp.into_json::<serde_json::Value>() {
            Ok(json) => {
                let mut models: Vec<String> = Vec::new();
                if let Some(arr) = json.get("data").and_then(|d| d.as_array()) {
                    for item in arr {
                        if let Some(id) = item.get("id").and_then(|v| v.as_str()) {
                            let clean = id.trim();
                            if !clean.is_empty() && !models.iter().any(|x| x == clean) {
                                models.push(clean.to_string());
                            }
                        }
                    }
                } else if let Some(arr) = json.get("models").and_then(|d| d.as_array()) {
                    for item in arr {
                        if let Some(id) = item
                            .get("id")
                            .or_else(|| item.get("name"))
                            .and_then(|v| v.as_str())
                        {
                            let clean = id.trim();
                            if !clean.is_empty() && !models.iter().any(|x| x == clean) {
                                models.push(clean.to_string());
                            }
                        }
                    }
                }
                let selected_model = pick_preferred_model(&models);
                LlmDiscoveryResult {
                    reachable: true,
                    models_url,
                    models,
                    selected_model,
                    error: None,
                }
            }
            Err(err) => LlmDiscoveryResult {
                reachable: false,
                models_url,
                models: Vec::new(),
                selected_model: None,
                error: Some(format!("Invalid JSON from /v1/models: {err}")),
            },
        },
        Err(err) => LlmDiscoveryResult {
            reachable: false,
            models_url,
            models: Vec::new(),
            selected_model: None,
            error: Some(err.to_string()),
        },
    }
}

/// Resolve `"auto"` or empty model ID dynamically against `/v1/models`.
fn resolve_model_id(cfg: &LlmConfig) -> Option<String> {
    let trimmed = cfg.model.trim();
    if !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case("auto") {
        return Some(trimmed.to_string());
    }
    let disc = discover_llm_models(&cfg.endpoint_url, &cfg.api_key);
    disc.selected_model
}

/// Live end-to-end health & JSON-completion check for the configured LLM Bridge.
pub fn test_llm_bridge(cfg: &LlmConfig) -> LlmTestResult {
    let start = Instant::now();
    let Some(resolved_model) = resolve_model_id(cfg) else {
        return LlmTestResult {
            ok: false,
            resolved_model: cfg.model.clone(),
            latency_ms: start.elapsed().as_millis() as u64,
            explanation: String::new(),
            error: Some(
                "Không tìm thấy model khả dụng từ /v1/models (kiểm tra endpoint đang chạy)."
                    .to_string(),
            ),
        };
    };

    let mut test_cfg = cfg.clone();
    test_cfg.enabled = true;
    test_cfg.model = resolved_model.clone();

    match call_openai_compatible(
        "Crisp warm golden-hour portrait with subtle Kodak 2383 cinema contrast",
        &DevelopParams::default(),
        None,
        &test_cfg,
    ) {
        Ok(res) => LlmTestResult {
            ok: true,
            resolved_model,
            latency_ms: start.elapsed().as_millis() as u64,
            explanation: res.explanation,
            error: None,
        },
        Err(err) => LlmTestResult {
            ok: false,
            resolved_model,
            latency_ms: start.elapsed().as_millis() as u64,
            explanation: String::new(),
            error: Some(err),
        },
    }
}

/// Run AI photo direction: tries configured LLM Bridge when enabled, falls back seamlessly to local deterministic AI Director.
pub fn direct_photo_edit(
    prompt: &str,
    base: &DevelopParams,
    analysis: Option<&ImageAnalysis>,
    llm_cfg: Option<&LlmConfig>,
) -> AiEditSuggestion {
    direct_photo_edit_with_vision(prompt, base, None, analysis, None, llm_cfg)
}

/// Multimodal Agentic Vision AI Director:
/// - Pass 1 attaches resized `<= 768px` JPEG `image_url` + Histogram/EXIF telemetry (auto-fallback to text-only if model rejects images).
/// - Pass 2 (when `cfg.two_pass_critique == true`) renders Pass 1 output on CPU, compares before/after clipping & contrast, and refines via Vision critique!
pub fn direct_photo_edit_with_vision(
    prompt: &str,
    base: &DevelopParams,
    source_img: Option<&RgbImage>,
    analysis: Option<&ImageAnalysis>,
    exif_summary: Option<&str>,
    llm_cfg: Option<&LlmConfig>,
) -> AiEditSuggestion {
    if let Some(cfg) = llm_cfg {
        if cfg.enabled && !cfg.endpoint_url.trim().is_empty() {
            let preview_768 = source_img.map(|im| resize_fit(im, 768));
            let preview_url = if cfg.vision_enabled {
                preview_768
                    .as_ref()
                    .and_then(|im| encode_jpeg_data_url(im, 82).ok())
            } else {
                None
            };

            let pass1 = call_openai_compatible_multimodal(
                prompt,
                base,
                analysis,
                exif_summary,
                preview_url.as_deref(),
                cfg,
            )
            .or_else(|_| {
                // Automatic graceful fallback if endpoint/model is text-only and rejects image_url
                call_openai_compatible(prompt, base, analysis, cfg)
            });

            if let Ok(mut first) = pass1 {
                if cfg.two_pass_critique {
                    if let Some(ref src_small) = preview_768 {
                        if let Ok(rendered) = process_image(src_small, &first.params) {
                            let after_stats = analyze_image(&rendered);
                            let after_url = if cfg.vision_enabled {
                                encode_jpeg_data_url(&rendered, 82).ok()
                            } else {
                                None
                            };
                            let critique_prompt = format!(
                                "CRITIQUE PASS 2 for user request: '{prompt}'.\n\
                                 Post-edit telemetry: mean_luma={:.2}, highlight_clip={:.1}%, shadow_clip={:.1}%, contrast_std={:.2}, sharpness={:.1}.\n\
                                 Inspect the rendered photo and return ONLY refined JSON adjustments if highlights clip, shadows crush, skin tones look unnatural, or the mood needs polishing; otherwise return a subtle confirmation JSON.",
                                after_stats.mean_luma,
                                after_stats.histogram.highlight_clip_pct,
                                after_stats.histogram.shadow_clip_pct,
                                after_stats.contrast_std,
                                after_stats.sharpness_score
                            );
                            if let Ok(mut pass2) = call_openai_compatible_multimodal(
                                &critique_prompt,
                                &first.params,
                                Some(&after_stats),
                                exif_summary,
                                after_url.as_deref(),
                                cfg,
                            ) {
                                pass2.provider = "vision-llm-2pass".to_string();
                                pass2.matched_intents.push("2-Pass Critique".to_string());
                                return pass2;
                            }
                        }
                    }
                }
                if preview_url.is_some() {
                    first.provider = "vision-llm".to_string();
                }
                return first;
            }
        }
    }
    interpret_prompt_locally(prompt, base, analysis)
}

/// Verified built-in preset IDs offered to LLM prompts (every ID is verified in tests against `tphoto_presets::builtin_presets()`).
pub const CURATED_LLM_PRESET_IDS: &[&str] = &[
    "crisp-ultra-studio-hd",
    "crisp-master-pop",
    "fuji-classic-chrome",
    "fuji-velvia-50",
    "kodak-portra-400",
    "kodak-gold-200",
    "cinestill-800t",
    "vn-dalat-mist",
    "vn-saigon-neon",
    "vn-hoian-lantern",
    "vn-hanoi-autumn",
    "portrait-korean-glass",
    "portrait-golden-backlit",
    "cine-teal-orange",
    "kodak-2383-print",
    "bw-leica-monochrom",
    "wed-timeless-ivory",
    "mf-hasselblad-x2d",
];

/// Strip any dead or hallucinated preset IDs returned by an LLM so the UI never displays dead pills.
pub fn sanitize_recommended_preset_ids(raw: Vec<String>) -> Vec<String> {
    let mut out = Vec::new();
    for id in raw {
        let trimmed = id.trim();
        if trimmed.is_empty() {
            continue;
        }
        if tphoto_presets::find_builtin_preset(trimmed).is_some()
            && !out.iter().any(|existing: &String| existing == trimmed)
        {
            out.push(trimmed.to_string());
        }
    }
    out
}

fn call_openai_compatible(
    prompt: &str,
    base: &DevelopParams,
    analysis: Option<&ImageAnalysis>,
    cfg: &LlmConfig,
) -> Result<AiEditSuggestion, String> {
    call_openai_compatible_multimodal(prompt, base, analysis, None, None, cfg)
}

fn call_openai_compatible_multimodal(
    prompt: &str,
    base: &DevelopParams,
    analysis: Option<&ImageAnalysis>,
    exif_summary: Option<&str>,
    preview_data_url: Option<&str>,
    cfg: &LlmConfig,
) -> Result<AiEditSuggestion, String> {
    let model = resolve_model_id(cfg)
        .ok_or_else(|| "Unable to resolve valid model id from /v1/models".to_string())?;
    let url = normalize_completions_url(&cfg.endpoint_url);

    let stats_str = analysis
        .map(|a| {
            format!(
                "Image {}x{}, mean_luma={:.2}, contrast_std={:.2}, dynamic_range={:.2}, sharpness={:.1}, shadow_clip={:.1}%, highlight_clip={:.1}%, tags={:?}",
                a.width,
                a.height,
                a.mean_luma,
                a.contrast_std,
                a.dynamic_range,
                a.sharpness_score,
                a.histogram.shadow_clip_pct,
                a.histogram.highlight_clip_pct,
                a.scene_tags
            )
        })
        .unwrap_or_else(|| "No image stats".to_string());
    let exif_line = exif_summary
        .filter(|s| !s.trim().is_empty())
        .map(|s| format!("\nEXIF: {s}"))
        .unwrap_or_default();

    let preset_list = CURATED_LLM_PRESET_IDS.join(", ");
    let system_prompt = format!(
        concat!(
            "You are a master Lightroom & cinema colorist for T-Photo. ",
            "Respond ONLY with a compact JSON object (no markdown fences) containing Lightroom Develop fields to set:\n",
            "Basic: temperature (-100..100), tint (-100..100), exposure (-3..3), contrast (-100..100), highlights (-100..100), shadows (-100..100), whites (-100..100), blacks (-100..100), texture (-100..100), clarity (-100..100), dehaze (-100..100), vibrance (-100..100), saturation (-100..100), black_and_white (bool).\n",
            "Detail/Effects: sharpen_amount (0..120), sharpen_radius (0.5..3.0), sharpen_detail (0..100), sharpen_masking (0..100), noise_luminance (0..80), noise_color (0..80), skin_smooth (0..80), halation (0..80), orton_glow (0..60), fade (0..50), chromatic_fix (0..100), vignette_amount (-60..40), vignette_roundness (-100..100), grain_amount (0..50), grain_roughness (0..100).\n",
            "Optional nested objects: linear_color_science (bool), hsl:{{hue,saturation,luminance:{{red,orange,yellow,green,aqua,blue,purple,magenta}}}}, color_grading:{{shadows,midtones,highlights,global:{{hue(0..360),saturation(0..100),luminance(-100..100)}}}}, calibration:{{shadow_tint,red_hue,red_saturation,green_hue,green_saturation,blue_hue,blue_saturation}}, tone_curve:{{highlights,lights,darks,shadows}}, film_lab:{{enabled,cmy_cyan,cmy_magenta,cmy_yellow,print_density,film_compression,optical_bloom,rgb_silver_grain}}, crop:{{left,top,right,bottom,straighten,perspective_v,perspective_h}}, point_colors:[...], effect_stack:[...], lut_id (optional one of lut:kodak-2383, lut:fuji-eterna-250d, lut:cinestill-800t, lut:bleach-bypass, lut:teal-orange-pro, lut:golden-hour, lut:nordic-mist, lut:leica-mono, lut:tokyo-pastel, lut:vintage-70s, lut:cyber-neon, lut:commercial-crisp), lut_intensity (0..100), recommended_preset_ids (optional 1-3 ids ONLY from: {}), explanation (concise Vietnamese/English summary)."
        ),
        preset_list
    );

    let user_text = format!("Scene: {stats_str}{exif_line}\nRequest: {prompt}");
    let user_content = if let Some(img_url) = preview_data_url {
        serde_json::json!([
            { "type": "text", "text": user_text },
            { "type": "image_url", "image_url": { "url": img_url, "detail": "low" } }
        ])
    } else {
        serde_json::json!(user_text)
    };

    let payload = serde_json::json!({
        "model": model,
        "temperature": 0.3,
        "messages": [
            { "role": "system", "content": system_prompt },
            { "role": "user", "content": user_content }
        ]
    });

    let mut req = ureq::post(&url)
        .timeout(std::time::Duration::from_secs(28))
        .set("Content-Type", "application/json");
    if !cfg.api_key.trim().is_empty() {
        req = req.set("Authorization", &format!("Bearer {}", cfg.api_key.trim()));
    }

    let resp = req.send_json(payload).map_err(|e| e.to_string())?;
    let json: serde_json::Value = resp.into_json().map_err(|e| e.to_string())?;
    let content = json["choices"][0]["message"]["content"]
        .as_str()
        .ok_or_else(|| "Missing choices[0].message.content in LLM response".to_string())?;

    // Extract JSON block even if model wrapped it in markdown fences or prose
    let start = content
        .find('{')
        .ok_or_else(|| "No JSON object found in LLM content".to_string())?;
    let end = content
        .rfind('}')
        .ok_or_else(|| "Incomplete JSON object in LLM content".to_string())?
        + 1;
    let delta: LlmDevelopDelta =
        serde_json::from_str(&content[start..end]).map_err(|e| e.to_string())?;

    let mut next = base.clone();
    if let Some(v) = delta.temperature {
        next.temperature = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = delta.tint {
        next.tint = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = delta.exposure {
        next.exposure = v.clamp(-5.0, 5.0);
    }
    if let Some(v) = delta.contrast {
        next.contrast = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = delta.highlights {
        next.highlights = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = delta.shadows {
        next.shadows = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = delta.whites {
        next.whites = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = delta.blacks {
        next.blacks = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = delta.texture {
        next.texture = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = delta.clarity {
        next.clarity = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = delta.dehaze {
        next.dehaze = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = delta.vibrance {
        next.vibrance = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = delta.saturation {
        next.saturation = v.clamp(-100.0, 100.0);
    }
    if let Some(d) = delta.detail {
        if let Some(v) = d.sharpen_amount {
            next.detail.sharpen_amount = v.clamp(0.0, 150.0);
        }
        if let Some(v) = d.sharpen_radius {
            next.detail.sharpen_radius = v.clamp(0.5, 3.0);
        }
        if let Some(v) = d.sharpen_detail {
            next.detail.sharpen_detail = v.clamp(0.0, 100.0);
        }
        if let Some(v) = d.sharpen_masking {
            next.detail.sharpen_masking = v.clamp(0.0, 100.0);
        }
        if let Some(v) = d.noise_luminance {
            next.detail.noise_luminance = v.clamp(0.0, 100.0);
        }
        if let Some(v) = d.noise_color {
            next.detail.noise_color = v.clamp(0.0, 100.0);
        }
        if let Some(v) = d.skin_smooth {
            next.detail.skin_smooth = v.clamp(0.0, 100.0);
        }
    }
    if let Some(e) = delta.effects {
        if let Some(v) = e.halation {
            next.effects.halation = v.clamp(0.0, 100.0);
        }
        if let Some(v) = e.orton_glow {
            next.effects.orton_glow = v.clamp(0.0, 100.0);
        }
        if let Some(v) = e.fade {
            next.effects.fade = v.clamp(0.0, 100.0);
        }
        if let Some(v) = e.chromatic_fix {
            next.effects.chromatic_fix = v.clamp(0.0, 100.0);
        }
        if let Some(v) = e.vignette_amount {
            next.effects.vignette_amount = v.clamp(-100.0, 100.0);
        }
        if let Some(v) = e.vignette_midpoint {
            next.effects.vignette_midpoint = v.clamp(0.0, 100.0);
        }
        if let Some(v) = e.vignette_roundness {
            next.effects.vignette_roundness = v.clamp(-100.0, 100.0);
        }
        if let Some(v) = e.vignette_feather {
            next.effects.vignette_feather = v.clamp(5.0, 100.0);
        }
        if let Some(v) = e.grain_amount {
            next.effects.grain_amount = v.clamp(0.0, 100.0);
        }
        if let Some(v) = e.grain_size {
            next.effects.grain_size = v.clamp(5.0, 100.0);
        }
        if let Some(v) = e.grain_roughness {
            next.effects.grain_roughness = v.clamp(0.0, 100.0);
        }
    }
    if let Some(v) = delta.sharpen_amount {
        next.detail.sharpen_amount = v.clamp(0.0, 150.0);
    }
    if let Some(v) = delta.sharpen_radius {
        next.detail.sharpen_radius = v.clamp(0.5, 3.0);
    }
    if let Some(v) = delta.sharpen_detail {
        next.detail.sharpen_detail = v.clamp(0.0, 100.0);
    }
    if let Some(v) = delta.sharpen_masking {
        next.detail.sharpen_masking = v.clamp(0.0, 100.0);
    }
    if let Some(v) = delta.noise_luminance {
        next.detail.noise_luminance = v.clamp(0.0, 100.0);
    }
    if let Some(v) = delta.noise_color {
        next.detail.noise_color = v.clamp(0.0, 100.0);
    }
    if let Some(v) = delta.skin_smooth {
        next.detail.skin_smooth = v.clamp(0.0, 100.0);
    }
    if let Some(v) = delta.halation {
        next.effects.halation = v.clamp(0.0, 100.0);
    }
    if let Some(v) = delta.orton_glow {
        next.effects.orton_glow = v.clamp(0.0, 100.0);
    }
    if let Some(v) = delta.fade {
        next.effects.fade = v.clamp(0.0, 100.0);
    }
    if let Some(v) = delta.chromatic_fix {
        next.effects.chromatic_fix = v.clamp(0.0, 100.0);
    }
    if let Some(v) = delta.vignette_amount {
        next.effects.vignette_amount = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = delta.vignette_midpoint {
        next.effects.vignette_midpoint = v.clamp(0.0, 100.0);
    }
    if let Some(v) = delta.vignette_roundness {
        next.effects.vignette_roundness = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = delta.vignette_feather {
        next.effects.vignette_feather = v.clamp(5.0, 100.0);
    }
    if let Some(v) = delta.grain_amount {
        next.effects.grain_amount = v.clamp(0.0, 100.0);
    }
    if let Some(v) = delta.grain_size {
        next.effects.grain_size = v.clamp(5.0, 100.0);
    }
    if let Some(v) = delta.grain_roughness {
        next.effects.grain_roughness = v.clamp(0.0, 100.0);
    }
    if let Some(bw) = delta.black_and_white {
        next.black_and_white = bw;
    }
    if let Some(lin) = delta.linear_color_science {
        next.linear_color_science = lin;
    }
    if let Some(fl) = delta.film_lab {
        if let Some(v) = fl.enabled {
            next.film_lab.enabled = v;
        }
        if let Some(v) = fl.cmy_cyan {
            next.film_lab.cmy_cyan = v.clamp(-100.0, 100.0);
        }
        if let Some(v) = fl.cmy_magenta {
            next.film_lab.cmy_magenta = v.clamp(-100.0, 100.0);
        }
        if let Some(v) = fl.cmy_yellow {
            next.film_lab.cmy_yellow = v.clamp(-100.0, 100.0);
        }
        if let Some(v) = fl.print_density {
            next.film_lab.print_density = v.clamp(-100.0, 100.0);
        }
        if let Some(v) = fl.film_compression {
            next.film_lab.film_compression = v.clamp(0.0, 100.0);
        }
        if let Some(v) = fl.optical_bloom {
            next.film_lab.optical_bloom = v.clamp(0.0, 100.0);
        }
        if let Some(v) = fl.rgb_silver_grain {
            next.film_lab.rgb_silver_grain = v.clamp(0.0, 100.0);
        }
    }
    if let Some(layers) = delta.effect_stack {
        next.effect_stack = layers;
    }
    if let Some(swatches) = delta.point_colors {
        next.point_colors = swatches;
    }
    if let Some(cr) = delta.crop {
        if let Some(v) = cr.left {
            next.crop.left = v.clamp(0.0, 0.95);
        }
        if let Some(v) = cr.top {
            next.crop.top = v.clamp(0.0, 0.95);
        }
        if let Some(v) = cr.right {
            next.crop.right = v.clamp(next.crop.left + 0.05, 1.0);
        }
        if let Some(v) = cr.bottom {
            next.crop.bottom = v.clamp(next.crop.top + 0.05, 1.0);
        }
        if let Some(v) = cr.straighten {
            next.crop.straighten = v.clamp(-45.0, 45.0);
        }
        if let Some(v) = cr.rotate_90 {
            next.crop.rotate_90 = v.rem_euclid(4);
        }
        if let Some(v) = cr.flip_horizontal {
            next.crop.flip_horizontal = v;
        }
        if let Some(v) = cr.flip_vertical {
            next.crop.flip_vertical = v;
        }
        if let Some(v) = cr.perspective_v {
            next.crop.perspective_v = v.clamp(-100.0, 100.0);
        }
        if let Some(v) = cr.perspective_h {
            next.crop.perspective_h = v.clamp(-100.0, 100.0);
        }
    }
    if let Some(logo) = delta.logo_overlay {
        next.logo_overlay = logo;
    }

    if let Some(hsl) = delta.hsl {
        if let Some(h) = hsl.hue {
            h.apply_into(&mut next.hsl.hue);
        }
        if let Some(s) = hsl.saturation {
            s.apply_into(&mut next.hsl.saturation);
        }
        if let Some(l) = hsl.luminance {
            l.apply_into(&mut next.hsl.luminance);
        }
    }

    if let Some(cg) = delta.color_grading {
        if let Some(w) = cg.shadows {
            w.apply_into(&mut next.color_grading.shadows);
        }
        if let Some(w) = cg.midtones {
            w.apply_into(&mut next.color_grading.midtones);
        }
        if let Some(w) = cg.highlights {
            w.apply_into(&mut next.color_grading.highlights);
        }
        if let Some(w) = cg.global {
            w.apply_into(&mut next.color_grading.global);
        }
        if let Some(v) = cg.blending {
            next.color_grading.blending = v.clamp(0.0, 100.0);
        }
        if let Some(v) = cg.balance {
            next.color_grading.balance = v.clamp(-100.0, 100.0);
        }
    }

    if let Some(cal) = delta.calibration {
        if let Some(v) = cal.shadow_tint {
            next.calibration.shadow_tint = v.clamp(-100.0, 100.0);
        }
        if let Some(v) = cal.red_hue {
            next.calibration.red_hue = v.clamp(-100.0, 100.0);
        }
        if let Some(v) = cal.red_saturation {
            next.calibration.red_saturation = v.clamp(-100.0, 100.0);
        }
        if let Some(v) = cal.green_hue {
            next.calibration.green_hue = v.clamp(-100.0, 100.0);
        }
        if let Some(v) = cal.green_saturation {
            next.calibration.green_saturation = v.clamp(-100.0, 100.0);
        }
        if let Some(v) = cal.blue_hue {
            next.calibration.blue_hue = v.clamp(-100.0, 100.0);
        }
        if let Some(v) = cal.blue_saturation {
            next.calibration.blue_saturation = v.clamp(-100.0, 100.0);
        }
    }

    if let Some(tc) = delta.tone_curve {
        if let Some(v) = tc.highlights {
            next.tone_curve.highlights = v.clamp(-100.0, 100.0);
        }
        if let Some(v) = tc.lights {
            next.tone_curve.lights = v.clamp(-100.0, 100.0);
        }
        if let Some(v) = tc.darks {
            next.tone_curve.darks = v.clamp(-100.0, 100.0);
        }
        if let Some(v) = tc.shadows {
            next.tone_curve.shadows = v.clamp(-100.0, 100.0);
        }
        if let Some(pts) = tc.rgb {
            if pts.len() >= 2 {
                next.tone_curve.rgb = pts
                    .into_iter()
                    .map(|p| CurvePoint::new(p.x.clamp(0.0, 255.0), p.y.clamp(0.0, 255.0)))
                    .collect();
            }
        }
    }

    if let Some(lut_id) = delta.lut_id {
        let trimmed = lut_id.trim();
        if !trimmed.is_empty() && tphoto_engine::lut::resolve_lut(trimmed).is_ok() {
            next.lut_id = Some(trimmed.to_string());
        }
    }
    if let Some(v) = delta.lut_intensity {
        next.lut_intensity = v.clamp(0.0, 100.0);
    }

    Ok(AiEditSuggestion {
        params: next,
        explanation: delta.explanation.unwrap_or_else(|| {
            format!("Đã áp dụng tinh chỉnh màu sắc từ AI LLM Bridge ({model}).")
        }),
        matched_intents: vec![format!("LLM: {model}")],
        recommended_preset_ids: sanitize_recommended_preset_ids(
            delta.recommended_preset_ids.unwrap_or_default(),
        ),
        provider: "llm-bridge".to_string(),
    })
}
