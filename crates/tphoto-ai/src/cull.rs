// language: Rust, file: crates/tphoto-ai/src/cull.rs, target: macOS aarch64
//! Local AI Smart Culling Engine: 64-bit Difference Hash (dHash) duplicate burst grouping,
//! Apple Vision ANE Eye Sharpness & Blink detection, exposure balance scoring, and auto Pick/Reject flags.

use image::{imageops::FilterType, RgbImage};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::path::Path;
use tphoto_engine::{analyze_faces_and_parts, analyze_image, load_image, resize_fit};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CullPhotoScore {
    pub photo_id: Option<String>,
    pub path: String,
    pub filename: String,
    pub quality_score: f32,
    pub sharpness_score: f32,
    pub eye_sharpness_score: f32,
    pub face_count: usize,
    pub blink_detected: bool,
    pub exposure_score: f32,
    pub dhash_hex: String,
    pub burst_group_id: Option<usize>,
    pub is_burst_winner: bool,
    pub recommended_flag: String, // "pick" | "none" | "reject"
    pub recommended_rating: u8,   // 1..=5
    pub reasons: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CullBatchReport {
    pub total: usize,
    pub picked: usize,
    pub rejected: usize,
    pub burst_groups: usize,
    pub items: Vec<CullPhotoScore>,
}

/// Compute 64-bit horizontal gradient difference hash (dHash) for fast burst/duplicate clustering.
pub fn compute_dhash64(img: &RgbImage) -> u64 {
    let small = image::imageops::resize(img, 9, 8, FilterType::Triangle);
    let mut hash = 0u64;
    let mut bit = 0u32;
    for y in 0..8u32 {
        for x in 0..8u32 {
            let p1 = small.get_pixel(x, y).0;
            let p2 = small.get_pixel(x + 1, y).0;
            let l1 = 0.2126 * p1[0] as f32 + 0.7152 * p1[1] as f32 + 0.0722 * p1[2] as f32;
            let l2 = 0.2126 * p2[0] as f32 + 0.7152 * p2[1] as f32 + 0.0722 * p2[2] as f32;
            if l1 > l2 {
                hash |= 1u64 << bit;
            }
            bit += 1;
        }
    }
    hash
}

pub fn hamming_distance_u64(a: u64, b: u64) -> u32 {
    (a ^ b).count_ones()
}

/// Score a single image for culling quality (sharpness, ANE eye focus, blink warning, exposure & clipping).
pub fn score_image_for_culling(
    photo_id: Option<String>,
    path: &Path,
    img: &RgbImage,
) -> (CullPhotoScore, u64) {
    let work = resize_fit(img, 768);
    let analysis = analyze_image(&work);
    let face_info = analyze_faces_and_parts(&work, 768);
    let dhash = compute_dhash64(&work);

    let clip_penalty =
        (analysis.histogram.highlight_clip_pct + analysis.histogram.shadow_clip_pct) * 1.4;
    let luma_dev = (analysis.mean_luma - 0.48).abs();
    let exposure_score = (100.0 - luma_dev * 145.0 - clip_penalty).clamp(0.0, 100.0);

    let face_count = face_info.faces.len();
    let focus_metric = if face_count > 0 {
        0.65 * face_info.eye_sharpness_score + 0.35 * analysis.sharpness_score
    } else {
        analysis.sharpness_score
    };

    let mut quality =
        0.55 * focus_metric + 0.30 * exposure_score + 0.15 * (analysis.dynamic_range * 100.0);
    let mut reasons = Vec::new();

    if face_info.blink_detected {
        quality -= 34.0;
        reasons.push("Phát hiện nhắm mắt (Blink)".to_string());
    }
    if focus_metric < 22.0 {
        quality -= 20.0;
        reasons.push("Ảnh hơi mờ / out nét".to_string());
    } else if focus_metric >= 62.0 {
        reasons.push(if face_count > 0 {
            format!("Nét mắt tốt ({:.0}/100)", face_info.eye_sharpness_score)
        } else {
            format!("Độ sắc nét cao ({:.0}/100)", analysis.sharpness_score)
        });
    }
    if analysis.histogram.highlight_clip_pct > 10.0 {
        reasons.push(format!(
            "Cháy sáng {:.1}%",
            analysis.histogram.highlight_clip_pct
        ));
    }
    if analysis.histogram.shadow_clip_pct > 15.0 {
        reasons.push(format!(
            "Bệt tối {:.1}%",
            analysis.histogram.shadow_clip_pct
        ));
    }
    if reasons.is_empty() {
        reasons.push("Ánh sáng & độ nét cân bằng".to_string());
    }

    let quality_score = quality.clamp(0.0, 100.0);
    let (recommended_flag, recommended_rating) = if face_info.blink_detected || quality_score < 36.0
    {
        ("reject".to_string(), 1)
    } else if quality_score >= 68.0 {
        (
            "pick".to_string(),
            if quality_score >= 82.0 { 5 } else { 4 },
        )
    } else {
        ("none".to_string(), 3)
    };

    let filename = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("photo")
        .to_string();

    (
        CullPhotoScore {
            photo_id,
            path: path.display().to_string(),
            filename,
            quality_score: (quality_score * 10.0).round() / 10.0,
            sharpness_score: (analysis.sharpness_score * 10.0).round() / 10.0,
            eye_sharpness_score: (face_info.eye_sharpness_score * 10.0).round() / 10.0,
            face_count,
            blink_detected: face_info.blink_detected,
            exposure_score: (exposure_score * 10.0).round() / 10.0,
            dhash_hex: format!("{dhash:016x}"),
            burst_group_id: None,
            is_burst_winner: false,
            recommended_flag,
            recommended_rating,
            reasons,
        },
        dhash,
    )
}

/// Parallel Rayon AI Culling across a list of `(Option<photo_id>, PathBuf)` items with duplicate burst clustering.
pub fn cull_photo_paths(entries: &[(Option<String>, std::path::PathBuf)]) -> CullBatchReport {
    let mut scored: Vec<(CullPhotoScore, u64)> = entries
        .par_iter()
        .filter_map(|(id, path)| {
            let img = load_image(path).ok()?;
            Some(score_image_for_culling(id.clone(), path, &img))
        })
        .collect();

    // Cluster near-duplicate burst frames (dHash Hamming distance <= 10)
    let n = scored.len();
    let mut visited = vec![false; n];
    let mut group_counter = 0usize;

    for i in 0..n {
        if visited[i] {
            continue;
        }
        let mut members = vec![i];
        visited[i] = true;
        let anchor_hash = scored[i].1;
        for j in (i + 1)..n {
            if !visited[j] && hamming_distance_u64(anchor_hash, scored[j].1) <= 10 {
                visited[j] = true;
                members.push(j);
            }
        }
        if members.len() >= 2 {
            group_counter += 1;
            let best_idx = members
                .iter()
                .copied()
                .max_by(|&a, &b| {
                    scored[a]
                        .0
                        .quality_score
                        .total_cmp(&scored[b].0.quality_score)
                })
                .unwrap_or(i);
            for idx in members {
                scored[idx].0.burst_group_id = Some(group_counter);
                if idx == best_idx {
                    scored[idx].0.is_burst_winner = true;
                    if !scored[idx].0.blink_detected {
                        scored[idx].0.recommended_flag = "pick".to_string();
                        scored[idx].0.recommended_rating = scored[idx].0.recommended_rating.max(4);
                        scored[idx]
                            .0
                            .reasons
                            .push(format!("Tấm nét nhất nhóm Burst #{group_counter}"));
                    }
                } else {
                    scored[idx].0.is_burst_winner = false;
                    if scored[idx].0.recommended_flag == "pick" {
                        scored[idx].0.recommended_flag = "none".to_string();
                    }
                    scored[idx]
                        .0
                        .reasons
                        .push(format!("Trùng góc trong Burst #{group_counter}"));
                }
            }
        }
    }

    let items: Vec<CullPhotoScore> = scored.into_iter().map(|(s, _)| s).collect();
    let picked = items
        .iter()
        .filter(|i| i.recommended_flag == "pick")
        .count();
    let rejected = items
        .iter()
        .filter(|i| i.recommended_flag == "reject")
        .count();

    CullBatchReport {
        total: items.len(),
        picked,
        rejected,
        burst_groups: group_counter,
        items,
    }
}
