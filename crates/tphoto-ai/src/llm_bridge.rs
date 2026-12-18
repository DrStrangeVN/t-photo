// language: Rust, file: crates/tphoto-ai/src/llm_bridge.rs, target: macOS aarch64
use crate::director::{interpret_prompt_locally, AiEditSuggestion};
use serde::{Deserialize, Serialize};
use tphoto_engine::analysis::ImageAnalysis;
use tphoto_engine::params::DevelopParams;

/// Optional external OpenAI-compatible LLM endpoint (supports local `agy-forge` 127.0.0.1:24180/v1, Ollama, OpenAI).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmConfig {
    pub endpoint_url: String,
    pub api_key: String,
    pub model: String,
    pub enabled: bool,
}

impl Default for LlmConfig {
    fn default() -> Self {
        Self {
            endpoint_url: "http://127.0.0.1:24180/v1/chat/completions".to_string(),
            api_key: String::new(),
            model: "auto".to_string(),
            enabled: false,
        }
    }
}

#[derive(Debug, Deserialize)]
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
    skin_smooth: Option<f32>,
    halation: Option<f32>,
    orton_glow: Option<f32>,
    vignette_amount: Option<f32>,
    grain_amount: Option<f32>,
    black_and_white: Option<bool>,
    explanation: Option<String>,
}

/// Run AI photo direction: tries configured LLM Bridge when enabled, falls back seamlessly to local deterministic AI Director.
pub fn direct_photo_edit(
    prompt: &str,
    base: &DevelopParams,
    analysis: Option<&ImageAnalysis>,
    llm_cfg: Option<&LlmConfig>,
) -> AiEditSuggestion {
    if let Some(cfg) = llm_cfg {
        if cfg.enabled && !cfg.endpoint_url.trim().is_empty() {
            if let Some(llm_res) = call_openai_compatible(prompt, base, analysis, cfg) {
                return llm_res;
            }
        }
    }
    interpret_prompt_locally(prompt, base, analysis)
}

fn call_openai_compatible(
    prompt: &str,
    base: &DevelopParams,
    analysis: Option<&ImageAnalysis>,
    cfg: &LlmConfig,
) -> Option<AiEditSuggestion> {
    let stats_str = analysis
        .map(|a| {
            format!(
                "Image {}x{}, mean_luma={:.2}, contrast_std={:.2}, dynamic_range={:.2}, sharpness={:.1}, tags={:?}",
                a.width, a.height, a.mean_luma, a.contrast_std, a.dynamic_range, a.sharpness_score, a.scene_tags
            )
        })
        .unwrap_or_else(|| "No image stats".to_string());

    let system_prompt = "You are a master Lightroom colorist for T-Photo. Respond ONLY with a compact JSON object containing numeric Lightroom Develop fields to set: temperature (-100..100), tint (-100..100), exposure (-3..3), contrast (-100..100), highlights (-100..100), shadows (-100..100), whites (-100..100), blacks (-100..100), texture (-100..100), clarity (-100..100), dehaze (-100..100), vibrance (-100..100), saturation (-100..100), sharpen_amount (0..120), skin_smooth (0..80), halation (0..80), orton_glow (0..60), vignette_amount (-60..40), grain_amount (0..50), black_and_white (bool), explanation (concise Vietnamese/English string). No markdown fences.";

    let payload = serde_json::json!({
        "model": cfg.model,
        "temperature": 0.3,
        "messages": [
            { "role": "system", "content": system_prompt },
            { "role": "user", "content": format!("Scene: {stats_str}\nRequest: {prompt}") }
        ]
    });

    let mut req = ureq::post(&cfg.endpoint_url)
        .timeout(std::time::Duration::from_secs(12))
        .set("Content-Type", "application/json");
    if !cfg.api_key.trim().is_empty() {
        req = req.set("Authorization", &format!("Bearer {}", cfg.api_key.trim()));
    }

    let resp = req.send_json(payload).ok()?;
    let json: serde_json::Value = resp.into_json().ok()?;
    let content = json["choices"][0]["message"]["content"].as_str()?;

    // Extract JSON block even if model wrapped it in code fences
    let start = content.find('{')?;
    let end = content.rfind('}')? + 1;
    let delta: LlmDevelopDelta = serde_json::from_str(&content[start..end]).ok()?;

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
    if let Some(v) = delta.sharpen_amount {
        next.detail.sharpen_amount = v.clamp(0.0, 150.0);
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
    if let Some(v) = delta.vignette_amount {
        next.effects.vignette_amount = v.clamp(-100.0, 100.0);
    }
    if let Some(v) = delta.grain_amount {
        next.effects.grain_amount = v.clamp(0.0, 100.0);
    }
    if let Some(bw) = delta.black_and_white {
        next.black_and_white = bw;
    }

    Some(AiEditSuggestion {
        params: next,
        explanation: delta.explanation.unwrap_or_else(|| {
            "Đã áp dụng tinh chỉnh màu sắc từ AI Vision/LLM Bridge.".to_string()
        }),
        matched_intents: vec![format!("LLM Model: {}", cfg.model)],
        recommended_preset_ids: Vec::new(),
        provider: "llm-bridge".to_string(),
    })
}
