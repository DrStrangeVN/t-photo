// language: Rust, file: crates/tphoto-ai/src/models.rs, target: macOS aarch64
//! Commercial-Safe Local AI Model Manager for Apple Silicon (16 GB Unified Memory Safe).
//! Enforces:
//! 1. Strict Commercial-Safe License Gate (Apache 2.0 / MIT / BSD / Apple System ONLY — zero CC-BY-NC!).
//! 2. Hard `< 1.5 GB` Peak AI RAM Budget (`MAX_AI_RAM_BUDGET_MB = 1400`) with automatic LRU eviction.
//! 3. Zero-download Apple Vision ANE built-in backend + optional local CoreML/ONNX packs in App Support.

use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};

/// Hard ceiling for concurrent local AI model memory on 16 GB Apple Silicon Macs.
pub const MAX_AI_RAM_BUDGET_MB: u32 = 1400;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalAiModelSpec {
    pub id: String,
    pub name: String,
    pub task: String,
    pub license: String,
    pub commercial_safe: bool,
    pub runtime: String,
    pub disk_mb: u32,
    pub ram_mb: u32,
    pub filename: String,
    pub builtin: bool,
    pub installed: bool,
    pub active_in_ram: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalAiMemoryStatus {
    pub max_ram_budget_mb: u32,
    pub active_ram_mb: u32,
    pub active_models: Vec<String>,
    pub models_dir: String,
    pub models: Vec<LocalAiModelSpec>,
}

/// Canonical commercial-safe catalog (strictly NO Depth Anything V2 Base/Large/Giant CC-BY-NC!).
pub fn commercial_safe_model_catalog(models_dir: &Path) -> Vec<LocalAiModelSpec> {
    let entries = [
        (
            "apple-vision-ane",
            "Apple Vision Neural Engine (Subject / Face / Horizon / Saliency)",
            "segmentation+face+horizon",
            "Apple macOS System Framework",
            "CoreML / Apple ANE (Zero-Download)",
            0,
            120,
            "",
            true,
        ),
        (
            "depth-anything-v2-small-fp16",
            "Depth Anything V2 Small FP16 (Optical Bokeh Depth)",
            "depth",
            "Apache-2.0",
            "CoreML ANE FP16",
            49,
            180,
            "DepthAnythingV2SmallF16.mlpackage",
            false,
        ),
        (
            "birefnet-lite-fp16",
            "BiRefNet-Lite FP16 (Ultra-Fine Hair & Transparent Matting)",
            "segmentation",
            "MIT",
            "CoreML ANE FP16",
            88,
            320,
            "BiRefNetLiteF16.mlpackage",
            false,
        ),
        (
            "mobilesam-fp16",
            "MobileSAM FP16 (Click-to-Select Any Object)",
            "interactive-segment",
            "Apache-2.0",
            "CoreML ANE FP16",
            42,
            190,
            "MobileSAMF16.mlpackage",
            false,
        ),
        (
            "lama-dilated-fp16",
            "LaMa-Dilated FP16 (Large Object Removal Inpainting)",
            "inpaint",
            "Apache-2.0",
            "CoreML ANE FP16",
            104,
            410,
            "LaMaDilatedF16.mlpackage",
            false,
        ),
        (
            "nafnet-width32-fp16",
            "NAFNet-width32 FP16 (Deep High-ISO Denoise & Deblur)",
            "denoise",
            "MIT",
            "CoreML ANE FP16",
            64,
            280,
            "NAFNetWidth32F16.mlpackage",
            false,
        ),
        (
            "realplksr-2x-fp16",
            "RealPLKSR 2x/4x FP16 (Photographic Super-Resolution)",
            "super-resolution",
            "BSD-3-Clause",
            "CoreML ANE FP16",
            34,
            210,
            "RealPLKSR2xF16.mlpackage",
            false,
        ),
    ];

    entries
        .into_iter()
        .map(
            |(id, name, task, license, runtime, disk_mb, ram_mb, filename, builtin)| {
                let installed =
                    builtin || (!filename.is_empty() && models_dir.join(filename).exists());
                LocalAiModelSpec {
                    id: id.to_string(),
                    name: name.to_string(),
                    task: task.to_string(),
                    license: license.to_string(),
                    commercial_safe: is_license_commercial_safe(license),
                    runtime: runtime.to_string(),
                    disk_mb,
                    ram_mb,
                    filename: filename.to_string(),
                    builtin,
                    installed,
                    active_in_ram: builtin,
                }
            },
        )
        .collect()
}

pub fn is_license_commercial_safe(license: &str) -> bool {
    let low = license.to_ascii_lowercase();
    if low.contains("nc") || low.contains("non-commercial") || low.contains("noncommercial") {
        return false;
    }
    low.contains("apache") || low.contains("mit") || low.contains("bsd") || low.contains("apple")
}

/// LRU RAM-bounded model lease manager guaranteeing peak AI RAM <= `MAX_AI_RAM_BUDGET_MB`.
#[derive(Debug, Default)]
pub struct LocalAiModelManager {
    models_dir: PathBuf,
    loaded_lru: VecDeque<(String, u32)>,
}

impl LocalAiModelManager {
    pub fn new(models_dir: PathBuf) -> Self {
        let mut mgr = Self {
            models_dir,
            loaded_lru: VecDeque::new(),
        };
        mgr.loaded_lru
            .push_back(("apple-vision-ane".to_string(), 120));
        mgr
    }

    pub fn active_ram_mb(&self) -> u32 {
        self.loaded_lru.iter().map(|(_, ram)| *ram).sum()
    }

    /// Acquire a model into active RAM budget, evicting oldest non-builtin models if needed.
    pub fn acquire_model(&mut self, model_id: &str) -> Result<u32, String> {
        let catalog = commercial_safe_model_catalog(&self.models_dir);
        let spec = catalog
            .into_iter()
            .find(|m| m.id == model_id)
            .ok_or_else(|| format!("Unknown or unapproved AI model: {model_id}"))?;
        if !spec.commercial_safe {
            return Err(format!(
                "Blocked non-commercial model {} ({})",
                spec.id, spec.license
            ));
        }
        // Move to MRU if already loaded
        if let Some(pos) = self.loaded_lru.iter().position(|(id, _)| id == model_id) {
            let item = self.loaded_lru.remove(pos);
            if let Some(it) = item {
                self.loaded_lru.push_back(it);
            }
            return Ok(self.active_ram_mb());
        }
        // Evict LRU non-builtin models until budget permits
        while self.active_ram_mb() + spec.ram_mb > MAX_AI_RAM_BUDGET_MB {
            if let Some(pos) = self
                .loaded_lru
                .iter()
                .position(|(id, _)| id != "apple-vision-ane")
            {
                self.loaded_lru.remove(pos);
            } else {
                break;
            }
        }
        self.loaded_lru.push_back((spec.id, spec.ram_mb));
        Ok(self.active_ram_mb())
    }

    /// Explicitly unload all optional AI models to reclaim Unified Memory immediately.
    pub fn unload_optional_models(&mut self) {
        self.loaded_lru.retain(|(id, _)| id == "apple-vision-ane");
    }

    pub fn status(&self) -> LocalAiMemoryStatus {
        let mut models = commercial_safe_model_catalog(&self.models_dir);
        for m in &mut models {
            m.active_in_ram = self.loaded_lru.iter().any(|(id, _)| id == &m.id);
        }
        LocalAiMemoryStatus {
            max_ram_budget_mb: MAX_AI_RAM_BUDGET_MB,
            active_ram_mb: self.active_ram_mb(),
            active_models: self.loaded_lru.iter().map(|(id, _)| id.clone()).collect(),
            models_dir: self.models_dir.display().to_string(),
            models,
        }
    }
}
