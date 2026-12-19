// language: Rust, file: crates/tphoto-engine/src/annotations.rs, target: macOS aarch64
//! Full-resolution non-destructive Visual Annotations & Brand Logo Overlay renderer.
//! Supports:
//! - Arrow (single/double arrowhead, antialiased SDF capsule, soft shadow)
//! - StepBadge (auto-numbered 1, 2, 3... circular badge with crisp border + macOS CoreText bold numerals)
//! - BlurBox (true separable multi-pass Gaussian blur inside rounded rectangle)
//! - MosaicBox (crisp pixelation mosaic inside rounded rectangle for privacy redaction)
//! - Rect / Ellipse / Line (antialiased SDF stroke + optional translucent highlighter fill)
//! - Text (native macOS CoreText UTF-8 Vietnamese labels with optional rounded pill & shadow)
//! - Brand Logo Overlay (PNG/WebP/JPG alpha compositing, Lanczos3 scale, bilinear rotation, 9 anchors/custom/tile, 4 blend modes)

use crate::macos_native::rasterize_text_rgba_native;
use crate::params::{AnnotationItem, AnnotationKind, LogoOverlayParams};
use image::imageops::FilterType;
use rayon::prelude::*;
use std::path::Path;

fn parse_hex_color(s: &str, fallback: [f32; 4]) -> [f32; 4] {
    let trimmed = s.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("none") || trimmed == "transparent" {
        return [0.0, 0.0, 0.0, 0.0];
    }
    if let Some(inner) = trimmed
        .strip_prefix("rgba(")
        .and_then(|v| v.strip_suffix(')'))
    {
        let parts: Vec<f32> = inner
            .split(',')
            .filter_map(|p| p.trim().parse::<f32>().ok())
            .collect();
        if parts.len() == 4 {
            return [
                (parts[0] / 255.0).clamp(0.0, 1.0),
                (parts[1] / 255.0).clamp(0.0, 1.0),
                (parts[2] / 255.0).clamp(0.0, 1.0),
                parts[3].clamp(0.0, 1.0),
            ];
        }
    }
    let hex = trimmed.strip_prefix('#').unwrap_or(trimmed);
    if hex.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&hex[0..2], 16),
            u8::from_str_radix(&hex[2..4], 16),
            u8::from_str_radix(&hex[4..6], 16),
        ) {
            return [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0];
        }
    } else if hex.len() == 8 {
        if let (Ok(r), Ok(g), Ok(b), Ok(a)) = (
            u8::from_str_radix(&hex[0..2], 16),
            u8::from_str_radix(&hex[2..4], 16),
            u8::from_str_radix(&hex[4..6], 16),
            u8::from_str_radix(&hex[6..8], 16),
        ) {
            return [
                r as f32 / 255.0,
                g as f32 / 255.0,
                b as f32 / 255.0,
                a as f32 / 255.0,
            ];
        }
    }
    fallback
}

#[inline]
fn blend_pixel(dst: &mut [f32; 3], src: [f32; 3], alpha: f32) {
    let a = alpha.clamp(0.0, 1.0);
    if a <= 1e-4 {
        return;
    }
    let inv = 1.0 - a;
    dst[0] = (dst[0] * inv + src[0] * a).clamp(0.0, 1.0);
    dst[1] = (dst[1] * inv + src[1] * a).clamp(0.0, 1.0);
    dst[2] = (dst[2] * inv + src[2] * a).clamp(0.0, 1.0);
}

#[inline]
fn blend_channel(mode: &str, base: f32, top: f32) -> f32 {
    match mode {
        "multiply" => base * top,
        "screen" => 1.0 - (1.0 - base) * (1.0 - top),
        "soft_light" => (1.0 - 2.0 * top) * base * base + 2.0 * top * base,
        _ => top,
    }
}

#[inline]
fn sd_rounded_box(px: f32, py: f32, bx: f32, by: f32, r: f32) -> f32 {
    let qx = px.abs() - bx + r;
    let qy = py.abs() - by + r;
    (qx.max(0.0).hypot(qy.max(0.0))) + qx.max(qy).min(0.0) - r
}

#[inline]
fn sd_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let pax = px - ax;
    let pay = py - ay;
    let bax = bx - ax;
    let bay = by - ay;
    let denom = (bax * bax + bay * bay).max(1e-6);
    let h = ((pax * bax + pay * bay) / denom).clamp(0.0, 1.0);
    (pax - bax * h).hypot(pay - bay * h)
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn point_in_triangle_sdf(
    px: f32,
    py: f32,
    ax: f32,
    ay: f32,
    bx: f32,
    by: f32,
    cx: f32,
    cy: f32,
) -> f32 {
    let d1 = sd_segment(px, py, ax, ay, bx, by);
    let d2 = sd_segment(px, py, bx, by, cx, cy);
    let d3 = sd_segment(px, py, cx, cy, ax, ay);
    let min_d = d1.min(d2).min(d3);

    let s1 = (px - bx) * (ay - by) - (ax - bx) * (py - by);
    let s2 = (px - cx) * (by - cy) - (bx - cx) * (py - cy);
    let s3 = (px - ax) * (cy - ay) - (cx - ax) * (py - ay);
    let has_neg = (s1 < 0.0) || (s2 < 0.0) || (s3 < 0.0);
    let has_pos = (s1 > 0.0) || (s2 > 0.0) || (s3 > 0.0);
    if !(has_neg && has_pos) {
        -min_d
    } else {
        min_d
    }
}

#[allow(clippy::too_many_arguments)]
fn composite_premultiplied_rgba(
    buf: &mut [[f32; 3]],
    w: usize,
    h: usize,
    rgba: &[u8],
    rw: u32,
    rh: u32,
    dest_x: i32,
    dest_y: i32,
    opacity: f32,
) {
    let op = opacity.clamp(0.0, 1.0);
    if op <= 1e-4 || rw == 0 || rh == 0 {
        return;
    }
    let rw_i = rw as i32;
    let rh_i = rh as i32;
    let y0 = dest_y.max(0);
    let y1 = (dest_y + rh_i).min(h as i32);
    let x0 = dest_x.max(0);
    let x1 = (dest_x + rw_i).min(w as i32);
    if x0 >= x1 || y0 >= y1 {
        return;
    }

    for y in y0..y1 {
        let sy = (y - dest_y) as usize;
        let row_off = (y as usize) * w;
        for x in x0..x1 {
            let sx = (x - dest_x) as usize;
            let idx4 = (sy * rw as usize + sx) * 4;
            let a = (rgba[idx4 + 3] as f32 / 255.0) * op;
            if a <= 1e-4 {
                continue;
            }
            // rgba from CoreGraphics is premultiplied by alpha
            let pr = (rgba[idx4] as f32 / 255.0) * op;
            let pg = (rgba[idx4 + 1] as f32 / 255.0) * op;
            let pb = (rgba[idx4 + 2] as f32 / 255.0) * op;
            let inv = 1.0 - a;
            let dst = &mut buf[row_off + x as usize];
            dst[0] = (dst[0] * inv + pr).clamp(0.0, 1.0);
            dst[1] = (dst[1] * inv + pg).clamp(0.0, 1.0);
            dst[2] = (dst[2] * inv + pb).clamp(0.0, 1.0);
        }
    }
}

fn draw_blur_box(buf: &mut [[f32; 3]], w: usize, h: usize, ann: &AnnotationItem) {
    let x0 = (ann.x1.min(ann.x2).clamp(0.0, 1.0) * w as f32).floor() as usize;
    let x1 = (ann.x1.max(ann.x2).clamp(0.0, 1.0) * w as f32)
        .ceil()
        .min(w as f32) as usize;
    let y0 = (ann.y1.min(ann.y2).clamp(0.0, 1.0) * h as f32).floor() as usize;
    let y1 = (ann.y1.max(ann.y2).clamp(0.0, 1.0) * h as f32)
        .ceil()
        .min(h as f32) as usize;
    let rw = x1.saturating_sub(x0);
    let rh = y1.saturating_sub(y0);
    if rw < 2 || rh < 2 {
        return;
    }

    let short_edge = w.min(h) as f32;
    let blur_rad = ((short_edge * 0.004
        + (ann.strength.clamp(10.0, 100.0) / 100.0) * short_edge * 0.026)
        .round() as usize)
        .clamp(3, 64);

    // Extract padded region so border blur never darkens
    let pad = blur_rad.min(48);
    let px0 = x0.saturating_sub(pad);
    let py0 = y0.saturating_sub(pad);
    let px1 = (x1 + pad).min(w);
    let py1 = (y1 + pad).min(h);
    let pw = px1 - px0;
    let ph = py1 - py0;

    let mut region = vec![[0.0f32; 3]; pw * ph];
    for y in 0..ph {
        let src_off = (py0 + y) * w + px0;
        region[y * pw..(y + 1) * pw].copy_from_slice(&buf[src_off..src_off + pw]);
    }

    // 3-pass separable box blur approximates true Gaussian blur smoothly in O(1) per pixel via prefix sums
    let mut tmp = vec![[0.0f32; 3]; pw * ph];
    let pass_rad = (blur_rad / 2).max(2);
    for _ in 0..3 {
        // Horizontal prefix-sum box blur
        for y in 0..ph {
            let row = y * pw;
            let mut pref = vec![[0.0f32; 3]; pw + 1];
            for x in 0..pw {
                let p = region[row + x];
                pref[x + 1] = [pref[x][0] + p[0], pref[x][1] + p[1], pref[x][2] + p[2]];
            }
            for x in 0..pw {
                let a = x.saturating_sub(pass_rad);
                let b = (x + pass_rad + 1).min(pw);
                let inv = 1.0 / (b - a).max(1) as f32;
                tmp[row + x] = [
                    (pref[b][0] - pref[a][0]) * inv,
                    (pref[b][1] - pref[a][1]) * inv,
                    (pref[b][2] - pref[a][2]) * inv,
                ];
            }
        }
        // Vertical prefix-sum box blur
        for x in 0..pw {
            let mut pref = vec![[0.0f32; 3]; ph + 1];
            for y in 0..ph {
                let p = tmp[y * pw + x];
                pref[y + 1] = [pref[y][0] + p[0], pref[y][1] + p[1], pref[y][2] + p[2]];
            }
            for y in 0..ph {
                let a = y.saturating_sub(pass_rad);
                let b = (y + pass_rad + 1).min(ph);
                let inv = 1.0 / (b - a).max(1) as f32;
                region[y * pw + x] = [
                    (pref[b][0] - pref[a][0]) * inv,
                    (pref[b][1] - pref[a][1]) * inv,
                    (pref[b][2] - pref[a][2]) * inv,
                ];
            }
        }
    }

    let cx = (x0 + x1) as f32 * 0.5;
    let cy = (y0 + y1) as f32 * 0.5;
    let bx = rw as f32 * 0.5;
    let by = rh as f32 * 0.5;
    let cr = (ann.corner_radius.clamp(0.0, 50.0) / 100.0) * (rw.min(rh) as f32);
    let op = (ann.opacity / 100.0).clamp(0.0, 1.0);

    for y in y0..y1 {
        let ry = y - py0;
        for x in x0..x1 {
            let rx = x - px0;
            let d = sd_rounded_box(x as f32 + 0.5 - cx, y as f32 + 0.5 - cy, bx, by, cr);
            let cov = (0.75 - d).clamp(0.0, 1.0) * op;
            if cov > 1e-4 {
                blend_pixel(&mut buf[y * w + x], region[ry * pw + rx], cov);
            }
        }
    }
}

fn draw_mosaic_box(buf: &mut [[f32; 3]], w: usize, h: usize, ann: &AnnotationItem) {
    let x0 = (ann.x1.min(ann.x2).clamp(0.0, 1.0) * w as f32).floor() as usize;
    let x1 = (ann.x1.max(ann.x2).clamp(0.0, 1.0) * w as f32)
        .ceil()
        .min(w as f32) as usize;
    let y0 = (ann.y1.min(ann.y2).clamp(0.0, 1.0) * h as f32).floor() as usize;
    let y1 = (ann.y1.max(ann.y2).clamp(0.0, 1.0) * h as f32)
        .ceil()
        .min(h as f32) as usize;
    let rw = x1.saturating_sub(x0);
    let rh = y1.saturating_sub(y0);
    if rw < 2 || rh < 2 {
        return;
    }

    let short_edge = w.min(h) as f32;
    let block = ((short_edge * (0.008 + (ann.strength.clamp(10.0, 100.0) / 100.0) * 0.032)).round()
        as usize)
        .clamp(4, 96);

    let cx = (x0 + x1) as f32 * 0.5;
    let cy = (y0 + y1) as f32 * 0.5;
    let bx = rw as f32 * 0.5;
    let by = rh as f32 * 0.5;
    let cr = (ann.corner_radius.clamp(0.0, 50.0) / 100.0) * (rw.min(rh) as f32);
    let op = (ann.opacity / 100.0).clamp(0.0, 1.0);

    let mut by0 = y0;
    while by0 < y1 {
        let by1 = (by0 + block).min(y1);
        let mut bx0 = x0;
        while bx0 < x1 {
            let bx1 = (bx0 + block).min(x1);
            let mut acc = [0.0f32; 3];
            let mut cnt = 0.0f32;
            for y in by0..by1 {
                for x in bx0..bx1 {
                    let p = buf[y * w + x];
                    acc[0] += p[0];
                    acc[1] += p[1];
                    acc[2] += p[2];
                    cnt += 1.0;
                }
            }
            if cnt > 0.0 {
                let avg = [acc[0] / cnt, acc[1] / cnt, acc[2] / cnt];
                for y in by0..by1 {
                    for x in bx0..bx1 {
                        let d =
                            sd_rounded_box(x as f32 + 0.5 - cx, y as f32 + 0.5 - cy, bx, by, cr);
                        let cov = (0.75 - d).clamp(0.0, 1.0) * op;
                        if cov > 1e-4 {
                            blend_pixel(&mut buf[y * w + x], avg, cov);
                        }
                    }
                }
            }
            bx0 = bx1;
        }
        by0 = by1;
    }
}

fn draw_rect_or_ellipse(buf: &mut [[f32; 3]], w: usize, h: usize, ann: &AnnotationItem) {
    let x0 = ann.x1.min(ann.x2).clamp(0.0, 1.0) * w as f32;
    let x1 = ann.x1.max(ann.x2).clamp(0.0, 1.0) * w as f32;
    let y0 = ann.y1.min(ann.y2).clamp(0.0, 1.0) * h as f32;
    let y1 = ann.y1.max(ann.y2).clamp(0.0, 1.0) * h as f32;
    let rw = (x1 - x0).max(2.0);
    let rh = (y1 - y0).max(2.0);

    let short_edge = w.min(h) as f32;
    let sw = (ann.stroke_width.clamp(1.0, 30.0) / 1000.0 * short_edge).max(1.5);
    let col = parse_hex_color(&ann.color, [0.957, 0.247, 0.369, 1.0]);
    let op = (ann.opacity / 100.0).clamp(0.0, 1.0) * col[3];
    let fill_op = (ann.fill_opacity / 100.0).clamp(0.0, 1.0) * op;
    let is_ellipse = ann.kind == AnnotationKind::Ellipse;

    let cx = (x0 + x1) * 0.5;
    let cy = (y0 + y1) * 0.5;
    let bx = rw * 0.5;
    let by = rh * 0.5;
    let cr = (ann.corner_radius.clamp(0.0, 50.0) / 100.0) * rw.min(rh);

    let pad = (sw + 6.0).ceil();
    let ix0 = ((x0 - pad).floor() as isize).max(0) as usize;
    let ix1 = ((x1 + pad).ceil() as isize).min(w as isize) as usize;
    let iy0 = ((y0 - pad).floor() as isize).max(0) as usize;
    let iy1 = ((y1 + pad).ceil() as isize).min(h as isize) as usize;

    let half_sw = sw * 0.5;
    for y in iy0..iy1 {
        let py = y as f32 + 0.5 - cy;
        let row_off = y * w;
        for x in ix0..ix1 {
            let px = x as f32 + 0.5 - cx;
            let d = if is_ellipse {
                let nx = px / bx.max(1.0);
                let ny = py / by.max(1.0);
                let r = nx.hypot(ny);
                // Gradient-normalized approximate Euclidean SDF for ellipse
                let grad = (nx / bx.max(1.0)).hypot(ny / by.max(1.0)).max(1e-5);
                if r < 1e-4 {
                    -bx.min(by)
                } else {
                    (r - 1.0) / grad
                }
            } else {
                sd_rounded_box(px, py, bx, by, cr)
            };

            // Subtle drop shadow for crisp visibility over bright highlights
            let d_sh = if is_ellipse {
                let sx = (px - 1.5) / bx.max(1.0);
                let sy = (py - 2.0) / by.max(1.0);
                let r = sx.hypot(sy);
                let grad = (sx / bx.max(1.0)).hypot(sy / by.max(1.0)).max(1e-5);
                if r < 1e-4 {
                    -bx.min(by)
                } else {
                    (r - 1.0) / grad
                }
            } else {
                sd_rounded_box(px - 1.5, py - 2.0, bx, by, cr)
            };
            let sh_ring = ((half_sw + 2.5 - d_sh.abs()) / 3.0).clamp(0.0, 1.0) * 0.30 * op;
            if sh_ring > 1e-4 {
                blend_pixel(&mut buf[row_off + x], [0.0, 0.0, 0.0], sh_ring);
            }

            if fill_op > 1e-4 && d < 0.75 {
                let inside = (0.75 - d).clamp(0.0, 1.0);
                blend_pixel(
                    &mut buf[row_off + x],
                    [col[0], col[1], col[2]],
                    inside * fill_op,
                );
            }

            let stroke_cov = (half_sw + 0.75 - d.abs()).clamp(0.0, 1.0);
            if stroke_cov > 1e-4 {
                blend_pixel(
                    &mut buf[row_off + x],
                    [col[0], col[1], col[2]],
                    stroke_cov * op,
                );
            }
        }
    }
}

fn draw_arrow_or_line(buf: &mut [[f32; 3]], w: usize, h: usize, ann: &AnnotationItem) {
    let ax = ann.x1.clamp(0.0, 1.0) * w as f32;
    let ay = ann.y1.clamp(0.0, 1.0) * h as f32;
    let bx = ann.x2.clamp(0.0, 1.0) * w as f32;
    let by = ann.y2.clamp(0.0, 1.0) * h as f32;
    let dx = bx - ax;
    let dy = by - ay;
    let len = dx.hypot(dy);
    if len < 2.0 {
        return;
    }
    let ux = dx / len;
    let uy = dy / len;
    let nx = -uy;
    let ny = ux;

    let short_edge = w.min(h) as f32;
    let sw = (ann.stroke_width.clamp(1.0, 30.0) / 1000.0 * short_edge).max(2.0);
    let half_sw = sw * 0.5;
    let is_arrow = ann.kind == AnnotationKind::Arrow;
    let head_len = if is_arrow {
        (sw * 3.8).min(len * 0.48)
    } else {
        0.0
    };
    let head_half_w = sw * 1.95;

    // Trim shaft slightly before tip so arrowhead stays razor sharp
    let shaft_bx = if is_arrow {
        bx - ux * (head_len * 0.75)
    } else {
        bx
    };
    let shaft_by = if is_arrow {
        by - uy * (head_len * 0.75)
    } else {
        by
    };
    let shaft_ax = if is_arrow && ann.double_arrow {
        ax + ux * (head_len * 0.75)
    } else {
        ax
    };
    let shaft_ay = if is_arrow && ann.double_arrow {
        ay + uy * (head_len * 0.75)
    } else {
        ay
    };

    let t1_lx = bx - ux * head_len + nx * head_half_w;
    let t1_ly = by - uy * head_len + ny * head_half_w;
    let t1_rx = bx - ux * head_len - nx * head_half_w;
    let t1_ry = by - uy * head_len - ny * head_half_w;

    let t2_lx = ax + ux * head_len + nx * head_half_w;
    let t2_ly = ay + uy * head_len + ny * head_half_w;
    let t2_rx = ax + ux * head_len - nx * head_half_w;
    let t2_ry = ay + uy * head_len - ny * head_half_w;

    let pad = (head_half_w + sw + 8.0).ceil();
    let ix0 = ((ax.min(bx) - pad).floor() as isize).max(0) as usize;
    let ix1 = ((ax.max(bx) + pad).ceil() as isize).min(w as isize) as usize;
    let iy0 = ((ay.min(by) - pad).floor() as isize).max(0) as usize;
    let iy1 = ((ay.max(by) + pad).ceil() as isize).min(h as isize) as usize;

    let col = parse_hex_color(&ann.color, [0.957, 0.247, 0.369, 1.0]);
    let op = (ann.opacity / 100.0).clamp(0.0, 1.0) * col[3];

    let shape_sdf = |px: f32, py: f32| -> f32 {
        let mut d = sd_segment(px, py, shaft_ax, shaft_ay, shaft_bx, shaft_by) - half_sw;
        if is_arrow {
            d = d.min(point_in_triangle_sdf(
                px, py, bx, by, t1_lx, t1_ly, t1_rx, t1_ry,
            ));
            if ann.double_arrow {
                d = d.min(point_in_triangle_sdf(
                    px, py, ax, ay, t2_lx, t2_ly, t2_rx, t2_ry,
                ));
            }
        }
        d
    };

    for y in iy0..iy1 {
        let py = y as f32 + 0.5;
        let row_off = y * w;
        for x in ix0..ix1 {
            let px = x as f32 + 0.5;
            let d_sh = shape_sdf(px - 1.5, py - 2.2);
            let sh = ((2.2 - d_sh) / 3.4).clamp(0.0, 1.0) * 0.36 * op;
            if sh > 1e-4 {
                blend_pixel(&mut buf[row_off + x], [0.0, 0.0, 0.0], sh);
            }
            let d = shape_sdf(px, py);
            let cov = (0.75 - d).clamp(0.0, 1.0);
            if cov > 1e-4 {
                blend_pixel(&mut buf[row_off + x], [col[0], col[1], col[2]], cov * op);
            }
        }
    }
}

fn draw_step_badge(buf: &mut [[f32; 3]], w: usize, h: usize, ann: &AnnotationItem) {
    let cx = ann.x1.clamp(0.0, 1.0) * w as f32;
    let cy = ann.y1.clamp(0.0, 1.0) * h as f32;
    let short_edge = w.min(h) as f32;
    let rad = (ann.font_size.clamp(1.5, 14.0) / 100.0 * short_edge * 0.62).max(11.0);
    let border_w = (rad * 0.14).clamp(1.5, 5.0);

    let bg = parse_hex_color(&ann.color, [0.957, 0.247, 0.369, 1.0]);
    let op = (ann.opacity / 100.0).clamp(0.0, 1.0) * bg[3];

    let pad = (rad + border_w + 8.0).ceil();
    let ix0 = ((cx - pad).floor() as isize).max(0) as usize;
    let ix1 = ((cx + pad).ceil() as isize).min(w as isize) as usize;
    let iy0 = ((cy - pad).floor() as isize).max(0) as usize;
    let iy1 = ((cy + pad).ceil() as isize).min(h as isize) as usize;

    for y in iy0..iy1 {
        let py = y as f32 + 0.5;
        let row_off = y * w;
        for x in ix0..ix1 {
            let px = x as f32 + 0.5;
            let d_sh = (px - cx - 1.0).hypot(py - cy - 2.5) - (rad + border_w);
            let sh = ((2.5 - d_sh) / 4.5).clamp(0.0, 1.0) * 0.42 * op;
            if sh > 1e-4 {
                blend_pixel(&mut buf[row_off + x], [0.0, 0.0, 0.0], sh);
            }
            let dist = (px - cx).hypot(py - cy);
            let outer_cov = (rad + border_w + 0.75 - dist).clamp(0.0, 1.0);
            if outer_cov > 1e-4 {
                let inner_cov = (rad + 0.75 - dist).clamp(0.0, 1.0);
                // White crisp outer ring + colored filled circle
                let c = [
                    1.0 * (1.0 - inner_cov) + bg[0] * inner_cov,
                    1.0 * (1.0 - inner_cov) + bg[1] * inner_cov,
                    1.0 * (1.0 - inner_cov) + bg[2] * inner_cov,
                ];
                blend_pixel(&mut buf[row_off + x], c, outer_cov * op);
            }
        }
    }

    let label = ann.number.max(1).to_string();
    let font_px = (rad * if label.len() > 1 { 0.96 } else { 1.18 }).max(10.0);
    if let Some((tw, th, rgba)) = rasterize_text_rgba_native(
        &label,
        font_px,
        true,
        [1.0, 1.0, 1.0, 1.0],
        [0.0, 0.0, 0.0, 0.0],
        0.0,
        0.0,
        0.0,
    ) {
        let dx = (cx - tw as f32 * 0.5).round() as i32;
        let dy = (cy - th as f32 * 0.5).round() as i32;
        composite_premultiplied_rgba(buf, w, h, &rgba, tw, th, dx, dy, op);
    }
}

fn draw_text_label(buf: &mut [[f32; 3]], w: usize, h: usize, ann: &AnnotationItem) {
    if ann.text.trim().is_empty() {
        return;
    }
    let cx = ann.x1.clamp(0.0, 1.0) * w as f32;
    let cy = ann.y1.clamp(0.0, 1.0) * h as f32;
    let short_edge = w.min(h) as f32;
    let font_px = (ann.font_size.clamp(1.5, 14.0) / 100.0 * short_edge).max(12.0);
    let fg = parse_hex_color(&ann.color, [1.0, 1.0, 1.0, 1.0]);
    let bg = parse_hex_color(&ann.bg_color, [0.06, 0.07, 0.09, 0.82]);
    let op = (ann.opacity / 100.0).clamp(0.0, 1.0);
    let pad_x = if bg[3] > 0.01 { font_px * 0.42 } else { 0.0 };
    let pad_y = if bg[3] > 0.01 { font_px * 0.24 } else { 0.0 };
    let cr = if bg[3] > 0.01 { font_px * 0.34 } else { 0.0 };

    if let Some((tw, th, rgba)) =
        rasterize_text_rgba_native(&ann.text, font_px, true, fg, bg, pad_x, pad_y, cr)
    {
        let dx = (cx - tw as f32 * 0.5).round() as i32;
        let dy = (cy - th as f32 * 0.5).round() as i32;
        composite_premultiplied_rgba(buf, w, h, &rgba, tw, th, dx, dy, op);
    }
}

/// Apply all visible non-destructive annotations onto a linear/sRGB f32 image buffer (Stage 6).
pub fn apply_annotations_buf(
    buf: &mut [[f32; 3]],
    w: usize,
    h: usize,
    annotations: &[AnnotationItem],
) {
    if annotations.is_empty() || w < 4 || h < 4 {
        return;
    }
    for ann in annotations {
        if !ann.visible || ann.opacity <= 0.5 {
            continue;
        }
        match ann.kind {
            AnnotationKind::BlurBox => draw_blur_box(buf, w, h, ann),
            AnnotationKind::MosaicBox => draw_mosaic_box(buf, w, h, ann),
            AnnotationKind::Rect | AnnotationKind::Ellipse => draw_rect_or_ellipse(buf, w, h, ann),
            AnnotationKind::Arrow | AnnotationKind::Line => draw_arrow_or_line(buf, w, h, ann),
            AnnotationKind::StepBadge => draw_step_badge(buf, w, h, ann),
            AnnotationKind::Text => draw_text_label(buf, w, h, ann),
        }
    }
}

/// Composite a PNG/WebP/JPG Brand Logo onto the full-resolution image buffer with alpha, rotation, blend modes & tile support.
pub fn apply_logo_overlay_buf(buf: &mut [[f32; 3]], w: usize, h: usize, logo: &LogoOverlayParams) {
    if !logo.enabled || logo.logo_path.trim().is_empty() || logo.opacity <= 0.5 || w < 8 || h < 8 {
        return;
    }
    let path = Path::new(&logo.logo_path);
    if !path.exists() {
        return;
    }
    let Ok(dyn_img) = image::open(path) else {
        return;
    };
    let rgba = dyn_img.to_rgba8();
    let lw0 = rgba.width().max(1);
    let lh0 = rgba.height().max(1);

    let short_edge = w.min(h) as f32;
    let target_w = ((short_edge * (logo.scale.clamp(3.0, 75.0) / 100.0)).round() as u32).max(12);
    let target_h = ((target_w as f32 * (lh0 as f32 / lw0 as f32)).round() as u32).max(8);

    let scaled = if target_w != lw0 || target_h != lh0 {
        image::imageops::resize(&rgba, target_w, target_h, FilterType::Lanczos3)
    } else {
        rgba
    };

    let sw = scaled.width() as f32;
    let sh = scaled.height() as f32;
    let op = (logo.opacity / 100.0).clamp(0.0, 1.0);
    let rad = logo.rotation.to_radians();
    let cos_r = rad.cos();
    let sin_r = rad.sin();
    let margin_px = short_edge * (logo.margin.clamp(0.0, 20.0) / 100.0);
    let mode = logo.blend_mode.as_str();

    // Compute rotated bounding box extents
    let bbox_w = (sw * cos_r.abs() + sh * sin_r.abs()).ceil() as i32;
    let bbox_h = (sw * sin_r.abs() + sh * cos_r.abs()).ceil() as i32;
    let half_bw = bbox_w as f32 * 0.5;
    let half_bh = bbox_h as f32 * 0.5;

    let centers: Vec<(f32, f32)> = if logo.anchor == "tile" {
        let step_x = (sw * 1.95).max(80.0);
        let step_y = (sh * 2.25).max(80.0);
        let mut pts = Vec::new();
        let mut row_idx = 0usize;
        let mut cy = step_y * 0.5;
        while cy < h as f32 + step_y * 0.25 {
            let offset_x = if row_idx % 2 == 1 { step_x * 0.5 } else { 0.0 };
            let mut cx = step_x * 0.45 + offset_x;
            while cx < w as f32 + step_x * 0.25 {
                pts.push((cx, cy));
                cx += step_x;
            }
            cy += step_y;
            row_idx += 1;
        }
        pts
    } else {
        let cx = match logo.anchor.as_str() {
            "top_left" | "center_left" | "bottom_left" => margin_px + half_bw,
            "top_center" | "center" | "bottom_center" => w as f32 * 0.5,
            "top_right" | "center_right" | "bottom_right" => w as f32 - margin_px - half_bw,
            _ => logo.x.clamp(0.0, 1.0) * w as f32,
        };
        let cy = match logo.anchor.as_str() {
            "top_left" | "top_center" | "top_right" => margin_px + half_bh,
            "center_left" | "center" | "center_right" => h as f32 * 0.5,
            "bottom_left" | "bottom_center" | "bottom_right" => h as f32 - margin_px - half_bh,
            _ => logo.y.clamp(0.0, 1.0) * h as f32,
        };
        vec![(cx, cy)]
    };

    let raw_scaled = scaled.as_raw();
    let sw_u = scaled.width() as usize;
    let sh_u = scaled.height() as usize;

    let sample_logo_bilinear = |fx: f32, fy: f32| -> [f32; 4] {
        if fx < 0.0 || fy < 0.0 || fx > (sw_u - 1) as f32 || fy > (sh_u - 1) as f32 {
            return [0.0; 4];
        }
        let x0 = fx.floor() as usize;
        let y0 = fy.floor() as usize;
        let x1 = (x0 + 1).min(sw_u - 1);
        let y1 = (y0 + 1).min(sh_u - 1);
        let tx = fx - x0 as f32;
        let ty = fy - y0 as f32;
        let p = |x: usize, y: usize| -> [f32; 4] {
            let i = (y * sw_u + x) * 4;
            [
                raw_scaled[i] as f32 / 255.0,
                raw_scaled[i + 1] as f32 / 255.0,
                raw_scaled[i + 2] as f32 / 255.0,
                raw_scaled[i + 3] as f32 / 255.0,
            ]
        };
        let p00 = p(x0, y0);
        let p10 = p(x1, y0);
        let p01 = p(x0, y1);
        let p11 = p(x1, y1);
        let mut out = [0.0f32; 4];
        for c in 0..4 {
            let top = p00[c] + (p10[c] - p00[c]) * tx;
            let bot = p01[c] + (p11[c] - p01[c]) * tx;
            out[c] = top + (bot - top) * ty;
        }
        out
    };

    for (cx, cy) in centers {
        let y0 = ((cy - half_bh - 1.0).floor() as isize).max(0) as usize;
        let y1 = ((cy + half_bh + 1.0).ceil() as isize).min(h as isize) as usize;
        let x0 = ((cx - half_bw - 1.0).floor() as isize).max(0) as usize;
        let x1 = ((cx + half_bw + 1.0).ceil() as isize).min(w as isize) as usize;
        if x0 >= x1 || y0 >= y1 {
            continue;
        }

        buf[y0 * w..y1 * w]
            .par_chunks_mut(w)
            .enumerate()
            .for_each(|(dy_i, row)| {
                let y = y0 + dy_i;
                let dy = y as f32 + 0.5 - cy;
                for (x, dst) in row.iter_mut().enumerate().take(x1).skip(x0) {
                    let dx = x as f32 + 0.5 - cx;
                    // Inverse rotation into logo local coordinates
                    let lx = dx * cos_r + dy * sin_r + sw * 0.5 - 0.5;
                    let ly = -dx * sin_r + dy * cos_r + sh * 0.5 - 0.5;
                    if lx < 0.0 || ly < 0.0 || lx > sw - 1.0 || ly > sh - 1.0 {
                        continue;
                    }
                    let px = sample_logo_bilinear(lx, ly);
                    let a = (px[3] * op).clamp(0.0, 1.0);
                    if a <= 1e-4 {
                        continue;
                    }
                    let br = blend_channel(mode, dst[0], px[0]);
                    let bg = blend_channel(mode, dst[1], px[1]);
                    let bb = blend_channel(mode, dst[2], px[2]);
                    let inv = 1.0 - a;
                    dst[0] = (dst[0] * inv + br * a).clamp(0.0, 1.0);
                    dst[1] = (dst[1] * inv + bg * a).clamp(0.0, 1.0);
                    dst[2] = (dst[2] * inv + bb * a).clamp(0.0, 1.0);
                }
            });
    }
}
