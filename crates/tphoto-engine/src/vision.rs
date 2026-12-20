// language: Rust, file: crates/tphoto-engine/src/vision.rs, target: macOS aarch64
//! Apple Vision ANE Studio AI wrappers: Subject/Person/Background segmentation,
//! Guided Alpha Matting edge refinement, Face Landmarks + Eye-Sharpness/Blink analysis,
//! Auto-Horizon Straighten, and Attention-Saliency Smart Crop.

use crate::macos_native::{
    vision_detect_faces, vision_detect_horizon, vision_saliency_rect, vision_segment_mask,
    VisionFaceLandmarks,
};
use crate::params::{BrushStroke, MaskShape};
use crate::pipeline::resize_fit;
use base64::Engine;
use image::RgbImage;
use serde::{Deserialize, Serialize};

/// PackBits-style RLE + Base64 encoding for compact R8 alpha masks stored in SQLite/JSON.
pub fn encode_alpha_rle_b64(alpha: &[u8]) -> String {
    let mut rle = Vec::with_capacity(alpha.len() / 2 + 16);
    let mut i = 0usize;
    let n = alpha.len();
    while i < n {
        let v = alpha[i];
        let mut run = 1usize;
        while i + run < n && alpha[i + run] == v && run < 128 {
            run += 1;
        }
        if run >= 3 {
            // High bit set => repeat next byte (count - 1) + 1 times
            rle.push(0x80 | ((run - 1) as u8));
            rle.push(v);
            i += run;
        } else {
            let start = i;
            let mut lit = 0usize;
            while i < n && lit < 128 {
                if i + 2 < n && alpha[i] == alpha[i + 1] && alpha[i] == alpha[i + 2] {
                    break;
                }
                i += 1;
                lit += 1;
            }
            if lit > 0 {
                rle.push((lit - 1) as u8);
                rle.extend_from_slice(&alpha[start..start + lit]);
            }
        }
    }
    base64::engine::general_purpose::STANDARD.encode(&rle)
}

/// Decode PackBits-style RLE + Base64 alpha mask back to `width * height` bytes.
pub fn decode_alpha_rle_b64(b64: &str, expected_len: usize) -> Option<Vec<u8>> {
    if expected_len == 0 || expected_len > 64 * 1024 * 1024 {
        return None;
    }
    let raw = base64::engine::general_purpose::STANDARD.decode(b64).ok()?;
    let mut out = Vec::with_capacity(expected_len);
    let mut i = 0usize;
    while i < raw.len() && out.len() < expected_len {
        let hdr = raw[i];
        i += 1;
        if (hdr & 0x80) != 0 {
            let count = ((hdr & 0x7F) as usize) + 1;
            let val = *raw.get(i)?;
            i += 1;
            let take = count.min(expected_len - out.len());
            out.resize(out.len() + take, val);
        } else {
            let count = (hdr as usize) + 1;
            let end = (i + count).min(raw.len());
            let slice = &raw[i..end];
            let take = slice.len().min(expected_len - out.len());
            out.extend_from_slice(&slice[..take]);
            i = end;
        }
    }
    if out.len() < expected_len {
        out.resize(expected_len, 0);
    }
    Some(out)
}

/// Fast guided-filter edge refinement on an R8 alpha matte using image luminance as guide.
/// Snaps soft neural mask boundaries tightly onto fine hair and garment edges without halos.
pub fn refine_alpha_guided_filter(img: &RgbImage, raw_mask: &[u8], radius: i32) -> Vec<u8> {
    let w = img.width() as usize;
    let h = img.height() as usize;
    if w == 0 || h == 0 || raw_mask.len() != w * h {
        return raw_mask.to_vec();
    }
    let rad = radius.clamp(1, 8);
    let mut guide = vec![0.0f32; w * h];
    let mut p = vec![0.0f32; w * h];
    for (idx, px) in img.pixels().enumerate() {
        guide[idx] =
            (0.2126 * px.0[0] as f32 + 0.7152 * px.0[1] as f32 + 0.0722 * px.0[2] as f32) / 255.0;
        p[idx] = raw_mask[idx] as f32 / 255.0;
    }

    let box_mean = |src: &[f32]| -> Vec<f32> {
        let mut tmp = vec![0.0f32; w * h];
        let mut dst = vec![0.0f32; w * h];
        for y in 0..h {
            let row = y * w;
            for x in 0..w {
                let x0 = (x as i32 - rad).max(0) as usize;
                let x1 = (x as i32 + rad).min(w as i32 - 1) as usize;
                let mut s = 0.0f32;
                for xx in x0..=x1 {
                    s += src[row + xx];
                }
                tmp[row + x] = s / (x1 - x0 + 1) as f32;
            }
        }
        for y in 0..h {
            let y0 = (y as i32 - rad).max(0) as usize;
            let y1 = (y as i32 + rad).min(h as i32 - 1) as usize;
            let cnt = (y1 - y0 + 1) as f32;
            for x in 0..w {
                let mut s = 0.0f32;
                for yy in y0..=y1 {
                    s += tmp[yy * w + x];
                }
                dst[y * w + x] = s / cnt;
            }
        }
        dst
    };

    let mean_i = box_mean(&guide);
    let mean_p = box_mean(&p);
    let ii: Vec<f32> = guide.iter().map(|v| v * v).collect();
    let ip: Vec<f32> = guide.iter().zip(&p).map(|(a, b)| a * b).collect();
    let mean_ii = box_mean(&ii);
    let mean_ip = box_mean(&ip);

    let eps = 0.0025f32;
    let mut a = vec![0.0f32; w * h];
    let mut b = vec![0.0f32; w * h];
    for idx in 0..w * h {
        let var_i = (mean_ii[idx] - mean_i[idx] * mean_i[idx]).max(0.0);
        let cov_ip = mean_ip[idx] - mean_i[idx] * mean_p[idx];
        a[idx] = cov_ip / (var_i + eps);
        b[idx] = mean_p[idx] - a[idx] * mean_i[idx];
    }
    let mean_a = box_mean(&a);
    let mean_b = box_mean(&b);

    let mut out = vec![0u8; w * h];
    for idx in 0..w * h {
        let q = (mean_a[idx] * guide[idx] + mean_b[idx]).clamp(0.0, 1.0);
        // Preserve crisp interior & exterior while refining transition band
        let blended = if raw_mask[idx] > 245 || raw_mask[idx] < 10 {
            0.35 * q + 0.65 * p[idx]
        } else {
            q
        };
        out[idx] = (blended.clamp(0.0, 1.0) * 255.0).round() as u8;
    }
    out
}

/// Generate a crisp AI Subject / Person / Background raster mask via Apple Vision ANE + Guided Matting.
pub fn generate_vision_raster_mask(
    img: &RgbImage,
    person_only: bool,
    invert: bool,
    max_edge: u32,
) -> (MaskShape, bool) {
    let work = resize_fit(img, max_edge.clamp(128, 512));
    let w = work.width();
    let h = work.height();

    let (mut alpha, used_vision) = if let Some(raw) = vision_segment_mask(&work, person_only) {
        let sum: u64 = raw.iter().map(|&v| v as u64).sum();
        if sum > (w as u64 * h as u64) * 2 {
            (refine_alpha_guided_filter(&work, &raw, 3), true)
        } else {
            (fallback_salient_mask(&work), false)
        }
    } else {
        (fallback_salient_mask(&work), false)
    };

    if invert {
        for v in &mut alpha {
            *v = 255 - *v;
        }
    }

    let shape = MaskShape::RasterMask {
        width: w,
        height: h,
        alpha_rle_b64: encode_alpha_rle_b64(&alpha),
        feather: 12.0,
    };
    (shape, used_vision)
}

fn fallback_salient_mask(img: &RgbImage) -> Vec<u8> {
    let w = img.width() as usize;
    let h = img.height() as usize;
    let rect = vision_saliency_rect(img).unwrap_or([0.22, 0.16, 0.56, 0.68]);
    let cx = rect[0] + rect[2] * 0.5;
    let cy = rect[1] + rect[3] * 0.5;
    let rx = (rect[2] * 0.58).max(0.15);
    let ry = (rect[3] * 0.58).max(0.15);
    let mut out = vec![0u8; w * h];
    for y in 0..h {
        let ny = (y as f32 + 0.5) / h.max(1) as f32;
        for x in 0..w {
            let nx = (x as f32 + 0.5) / w.max(1) as f32;
            let dx = (nx - cx) / rx;
            let dy = (ny - cy) / ry;
            let d = (dx * dx + dy * dy).sqrt();
            let v = if d <= 0.65 {
                1.0
            } else if d >= 1.15 {
                0.0
            } else {
                let t = (d - 0.65) / 0.50;
                1.0 - t * t * (3.0 - 2.0 * t)
            };
            out[y * w + x] = (v * 255.0).round() as u8;
        }
    }
    refine_alpha_guided_filter(img, &out, 3)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutoGeometrySuggestion {
    pub straighten_deg: f32,
    pub horizon_confidence: f32,
    pub saliency_rect: [f32; 4],
    pub crop_left: f32,
    pub crop_top: f32,
    pub crop_right: f32,
    pub crop_bottom: f32,
}

/// 1-click AI Horizon Straighten + Attention-Saliency Rule-of-Thirds Smart Crop.
pub fn detect_horizon_and_smart_crop(img: &RgbImage) -> AutoGeometrySuggestion {
    let work = resize_fit(img, 512);
    let (angle_raw, conf) = vision_detect_horizon(&work).unwrap_or((0.0, 0.0));
    // Clamp extreme false horizon detections to practical photographic straighten range
    let straighten_deg = if conf >= 0.25 && angle_raw.abs() <= 20.0 {
        (-angle_raw).clamp(-15.0, 15.0)
    } else {
        0.0
    };

    let sal = vision_saliency_rect(&work).unwrap_or([0.2, 0.2, 0.6, 0.6]);
    // Frame salient subject generously on a clean 1/3 compositional anchor
    let cx = sal[0] + sal[2] * 0.5;
    let cy = sal[1] + sal[3] * 0.5;
    let pad_w = (sal[2] * 1.45).clamp(0.55, 0.96);
    let pad_h = (sal[3] * 1.45).clamp(0.55, 0.96);
    // Shift subject slightly toward nearest vertical third (0.38 or 0.62) when off-center
    let target_cx = if cx < 0.45 {
        cx.max(pad_w * 0.38)
    } else if cx > 0.55 {
        cx.min(1.0 - pad_w * 0.38)
    } else {
        cx
    };
    let left = (target_cx - pad_w * 0.5).clamp(0.0, 1.0 - pad_w);
    let top = (cy - pad_h * 0.5).clamp(0.0, 1.0 - pad_h);
    let right = (left + pad_w).clamp(left + 0.2, 1.0);
    let bottom = (top + pad_h).clamp(top + 0.2, 1.0);

    AutoGeometrySuggestion {
        straighten_deg: (straighten_deg * 10.0).round() / 10.0,
        horizon_confidence: conf,
        saliency_rect: sal,
        crop_left: left,
        crop_top: top,
        crop_right: right,
        crop_bottom: bottom,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FaceStudioAnalysis {
    pub faces: Vec<VisionFaceLandmarks>,
    pub face_boxes: Vec<[f32; 4]>,
    pub eye_sharpness_score: f32,
    pub blink_detected: bool,
    pub capture_quality: f32,
    pub skin_mask: Option<MaskShape>,
    pub eyes_mask: Option<MaskShape>,
    pub lips_mask: Option<MaskShape>,
    pub teeth_mask: Option<MaskShape>,
}

fn point_in_polygon(px: f32, py: f32, poly: &[[f32; 2]]) -> bool {
    if poly.len() < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = poly.len() - 1;
    for i in 0..poly.len() {
        let xi = poly[i][0];
        let yi = poly[i][1];
        let xj = poly[j][0];
        let yj = poly[j][1];
        let intersect =
            ((yi > py) != (yj > py)) && (px < (xj - xi) * (py - yi) / (yj - yi + 1e-7) + xi);
        if intersect {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn rasterize_polygons(w: u32, h: u32, polys: &[Vec<[f32; 2]>]) -> Vec<u8> {
    let mut buf = vec![0u8; (w as usize) * (h as usize)];
    for y in 0..h {
        let ny = (y as f32 + 0.5) / h.max(1) as f32;
        for x in 0..w {
            let nx = (x as f32 + 0.5) / w.max(1) as f32;
            for poly in polys {
                if point_in_polygon(nx, ny, poly) {
                    buf[(y * w + x) as usize] = 255;
                    break;
                }
            }
        }
    }
    buf
}

fn compute_eye_laplacian_sharpness(img: &RgbImage, faces: &[VisionFaceLandmarks]) -> f32 {
    if faces.is_empty() {
        return 0.0;
    }
    let w = img.width() as i32;
    let h = img.height() as i32;
    let luma = |x: i32, y: i32| -> f32 {
        let px = img
            .get_pixel(x.clamp(0, w - 1) as u32, y.clamp(0, h - 1) as u32)
            .0;
        0.2126 * px[0] as f32 + 0.7152 * px[1] as f32 + 0.0722 * px[2] as f32
    };
    let mut sum_sq = 0.0f64;
    let mut count = 0u64;
    for f in faces {
        for eye in [&f.left_eye, &f.right_eye] {
            if eye.is_empty() {
                continue;
            }
            let (mut min_x, mut max_x) = (1.0f32, 0.0f32);
            let (mut min_y, mut max_y) = (1.0f32, 0.0f32);
            for pt in eye {
                min_x = min_x.min(pt[0]);
                max_x = max_x.max(pt[0]);
                min_y = min_y.min(pt[1]);
                max_y = max_y.max(pt[1]);
            }
            let x0 = ((min_x * w as f32).floor() as i32 - 2).max(1);
            let x1 = ((max_x * w as f32).ceil() as i32 + 2).min(w - 2);
            let y0 = ((min_y * h as f32).floor() as i32 - 2).max(1);
            let y1 = ((max_y * h as f32).ceil() as i32 + 2).min(h - 2);
            for y in y0..=y1 {
                for x in x0..=x1 {
                    let lap = 4.0 * luma(x, y)
                        - luma(x - 1, y)
                        - luma(x + 1, y)
                        - luma(x, y - 1)
                        - luma(x, y + 1);
                    sum_sq += (lap as f64) * (lap as f64);
                    count += 1;
                }
            }
        }
    }
    if count == 0 {
        return 0.0;
    }
    let rms = (sum_sq / count as f64).sqrt() as f32;
    (rms / 35.0 * 100.0).clamp(0.0, 100.0)
}

fn detect_blink_from_landmarks(faces: &[VisionFaceLandmarks]) -> bool {
    for f in faces {
        for eye in [&f.left_eye, &f.right_eye] {
            if eye.len() < 4 {
                continue;
            }
            let (mut min_x, mut max_x) = (1.0f32, 0.0f32);
            let (mut min_y, mut max_y) = (1.0f32, 0.0f32);
            for pt in eye {
                min_x = min_x.min(pt[0]);
                max_x = max_x.max(pt[0]);
                min_y = min_y.min(pt[1]);
                max_y = max_y.max(pt[1]);
            }
            let ew = (max_x - min_x).max(1e-4);
            let eh = (max_y - min_y).max(0.0);
            if eh / ew < 0.14 {
                return true;
            }
        }
    }
    false
}

/// Detect faces, anatomical masks (Skin, Eyes, Lips, Teeth), Eye Sharpness & Blink state via Apple Vision.
pub fn analyze_faces_and_parts(img: &RgbImage, max_edge: u32) -> FaceStudioAnalysis {
    let work = resize_fit(img, max_edge.clamp(256, 640));
    let faces = vision_detect_faces(&work);
    let face_boxes: Vec<[f32; 4]> = faces.iter().map(|f| [f.x, f.y, f.w, f.h]).collect();
    let eye_sharpness_score = compute_eye_laplacian_sharpness(&work, &faces);
    let blink_detected = detect_blink_from_landmarks(&faces);
    let capture_quality = if faces.is_empty() {
        0.0
    } else {
        faces.iter().map(|f| f.quality).sum::<f32>() / faces.len() as f32
    };

    if faces.is_empty() {
        return FaceStudioAnalysis {
            faces,
            face_boxes,
            eye_sharpness_score,
            blink_detected,
            capture_quality,
            skin_mask: None,
            eyes_mask: None,
            lips_mask: None,
            teeth_mask: None,
        };
    }

    let mw = work.width().min(256);
    let mh =
        ((mw as f32 * work.height() as f32 / work.width().max(1) as f32).round() as u32).max(1);
    let small = resize_fit(&work, mw.max(mh));
    let sw = small.width();
    let sh = small.height();

    let mut skin_polys = Vec::new();
    let mut eye_polys = Vec::new();
    let mut lip_polys = Vec::new();
    let mut teeth_polys = Vec::new();
    for f in &faces {
        if f.face_contour.len() >= 3 {
            let mut closed = f.face_contour.clone();
            // Close top of forehead gently using face bounding box top
            closed.push([f.x + f.w * 0.85, f.y + f.h * 0.08]);
            closed.push([f.x + f.w * 0.5, f.y + f.h * 0.02]);
            closed.push([f.x + f.w * 0.15, f.y + f.h * 0.08]);
            skin_polys.push(closed);
        } else {
            // Fallback oval inside face box
            let mut oval = Vec::with_capacity(16);
            for i in 0..16 {
                let a = (i as f32 / 16.0) * std::f32::consts::TAU;
                oval.push([
                    f.x + f.w * (0.5 + 0.45 * a.cos()),
                    f.y + f.h * (0.5 + 0.48 * a.sin()),
                ]);
            }
            skin_polys.push(oval);
        }
        if f.left_eye.len() >= 3 {
            eye_polys.push(f.left_eye.clone());
        }
        if f.right_eye.len() >= 3 {
            eye_polys.push(f.right_eye.clone());
        }
        if f.outer_lips.len() >= 3 {
            lip_polys.push(f.outer_lips.clone());
        }
        if f.inner_lips.len() >= 3 {
            teeth_polys.push(f.inner_lips.clone());
        }
    }

    let eye_raw = rasterize_polygons(sw, sh, &eye_polys);
    let lip_raw = rasterize_polygons(sw, sh, &lip_polys);
    let teeth_raw = rasterize_polygons(sw, sh, &teeth_polys);
    let mut skin_raw = rasterize_polygons(sw, sh, &skin_polys);
    // Subtract eyes and lips from skin mask so smoothing never blurs eyes or lipstick
    for ((skin_v, &eye_v), &lip_v) in skin_raw.iter_mut().zip(&eye_raw).zip(&lip_raw) {
        if eye_v > 127 || lip_v > 127 {
            *skin_v = 0;
        }
    }

    let to_shape = |buf: Vec<u8>, feather: f32| -> Option<MaskShape> {
        if buf.iter().any(|&v| v > 16) {
            let refined = refine_alpha_guided_filter(&small, &buf, 2);
            Some(MaskShape::RasterMask {
                width: sw,
                height: sh,
                alpha_rle_b64: encode_alpha_rle_b64(&refined),
                feather,
            })
        } else {
            None
        }
    };

    FaceStudioAnalysis {
        faces,
        face_boxes,
        eye_sharpness_score,
        blink_detected,
        capture_quality,
        skin_mask: to_shape(skin_raw, 18.0),
        eyes_mask: to_shape(eye_raw, 8.0),
        lips_mask: to_shape(lip_raw, 10.0),
        teeth_mask: to_shape(teeth_raw, 6.0),
    }
}

#[inline]
fn dist_point_to_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32, aspect: f32) -> f32 {
    let pax = (px - ax) * aspect;
    let pay = py - ay;
    let bax = (bx - ax) * aspect;
    let bay = by - ay;
    let l2 = bax * bax + bay * bay;
    let t = if l2 <= 1e-8 {
        0.0
    } else {
        ((pax * bax + pay * bay) / l2).clamp(0.0, 1.0)
    };
    let dx = pax - bax * t;
    let dy = pay - bay * t;
    (dx * dx + dy * dy).sqrt()
}

/// Rasterize vector freehand brush strokes into an R8 alpha matte (exact formula mirrored in WebGL2).
pub fn rasterize_brush_strokes(
    strokes: &[BrushStroke],
    width: u32,
    height: u32,
    aspect: f32,
) -> Vec<u8> {
    let w = width.max(1) as usize;
    let h = height.max(1) as usize;
    let mut alpha = vec![0.0f32; w * h];
    let asp = aspect.max(0.1);

    for stroke in strokes {
        if stroke.points.is_empty() {
            continue;
        }
        let rad = stroke.radius.clamp(0.004, 0.35);
        let feather = (stroke.feather / 100.0).clamp(0.02, 1.0);
        let flow = (stroke.flow / 100.0).clamp(0.0, 1.0);
        let inner = 1.0 - feather;

        // Compute stroke bounding box to skip distant pixels fast
        let (mut min_x, mut max_x) = (1.0f32, 0.0f32);
        let (mut min_y, mut max_y) = (1.0f32, 0.0f32);
        for pt in &stroke.points {
            min_x = min_x.min(pt[0]);
            max_x = max_x.max(pt[0]);
            min_y = min_y.min(pt[1]);
            max_y = max_y.max(pt[1]);
        }
        let pad_x = rad / asp + 0.01;
        let pad_y = rad + 0.01;
        let x0 = (((min_x - pad_x) * w as f32).floor() as i32).clamp(0, w as i32 - 1) as usize;
        let x1 = (((max_x + pad_x) * w as f32).ceil() as i32).clamp(0, w as i32 - 1) as usize;
        let y0 = (((min_y - pad_y) * h as f32).floor() as i32).clamp(0, h as i32 - 1) as usize;
        let y1 = (((max_y + pad_y) * h as f32).ceil() as i32).clamp(0, h as i32 - 1) as usize;

        for y in y0..=y1 {
            let ny = (y as f32 + 0.5) / h as f32;
            let row = y * w;
            for x in x0..=x1 {
                let nx = (x as f32 + 0.5) / w as f32;
                let mut min_d = f32::MAX;
                if stroke.points.len() == 1 {
                    let p = stroke.points[0];
                    let dx = (nx - p[0]) * asp;
                    let dy = ny - p[1];
                    min_d = (dx * dx + dy * dy).sqrt();
                } else {
                    for seg in stroke.points.windows(2) {
                        let d = dist_point_to_segment(
                            nx, ny, seg[0][0], seg[0][1], seg[1][0], seg[1][1], asp,
                        );
                        if d < min_d {
                            min_d = d;
                        }
                    }
                }
                let nd = min_d / rad;
                if nd >= 1.0 {
                    continue;
                }
                let raw = (1.0 - (nd - inner) / feather).clamp(0.0, 1.0);
                let w_s = raw * raw * (3.0 - 2.0 * raw) * flow;
                let slot = &mut alpha[row + x];
                if stroke.erase {
                    *slot *= 1.0 - w_s;
                } else {
                    *slot = (*slot).max(w_s);
                }
            }
        }
    }

    alpha
        .into_iter()
        .map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
        .collect()
}
