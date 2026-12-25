//! Cross-platform document scanning, handwriting erasure, A4 ID layout,
//! office document packaging (`.pptx`, `.docx`), and password-protected PDF 1.4 export.

use image::codecs::jpeg::JpegEncoder;
use image::ExtendedColorType;
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
use std::io::Write as _;

pub const MAX_DOC_WARP_EDGE_PX: u32 = 3200;
pub const A4_150_DPI_WIDTH_PX: u32 = 1240;
pub const A4_150_DPI_HEIGHT_PX: u32 = 1754;
pub const MAX_DOC_EXPORT_PAGES: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocPoint {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocQuad {
    pub tl: DocPoint,
    pub tr: DocPoint,
    pub br: DocPoint,
    pub bl: DocPoint,
}

impl DocQuad {
    pub const fn full() -> Self {
        Self {
            tl: DocPoint { x: 0.0, y: 0.0 },
            tr: DocPoint { x: 1.0, y: 0.0 },
            br: DocPoint { x: 1.0, y: 1.0 },
            bl: DocPoint { x: 0.0, y: 1.0 },
        }
    }
}

impl Default for DocQuad {
    fn default() -> Self {
        Self::full()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DocScanFilter {
    Original,
    BrightDoc,
    #[default]
    ShadowRemove,
    HighContrastBw,
    Grayscale,
    InkSaver,
    EraseHandwriting,
    EraseBlueRedInk,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum IdCardLayoutKind {
    #[default]
    IdCard,
    Passport,
    DriverLicense,
    HouseholdBook,
}

impl IdCardLayoutKind {
    fn card_size_mm(self) -> (f32, f32) {
        match self {
            Self::IdCard => (85.6, 54.0),
            Self::Passport => (125.0, 88.0),
            Self::DriverLicense => (88.0, 60.0),
            Self::HouseholdBook => (143.0, 105.0),
        }
    }
}

// =============================================================================
// 1. Automatic Document Boundary Quad Detection
// =============================================================================

fn clamp01_f32(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn clamp_u8(v: f32) -> u8 {
    if !v.is_finite() || v <= 0.0 {
        0
    } else if v >= 255.0 {
        255
    } else {
        v.round() as u8
    }
}

fn clamp_u8_f64(v: f64) -> u8 {
    if !v.is_finite() || v <= 0.0 {
        0
    } else if v >= 255.0 {
        255
    } else {
        v.round() as u8
    }
}

fn is_valid_convex_quad(q: &DocQuad, min_area: f32) -> bool {
    let pts = [q.tl, q.tr, q.br, q.bl];
    let mut area2 = 0.0f32;
    let mut sign = 0i8;
    for i in 0..4 {
        let a = pts[i];
        let b = pts[(i + 1) % 4];
        let c = pts[(i + 2) % 4];
        area2 += a.x * b.y - b.x * a.y;
        let cross = (b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x);
        if cross.abs() < 1e-4 {
            return false;
        }
        let cur = if cross > 0.0 { 1 } else { -1 };
        if sign == 0 {
            sign = cur;
        } else if sign != cur {
            return false;
        }
    }
    let area = area2.abs() * 0.5;
    (min_area..=0.999).contains(&area)
}

fn convex_hull(points: &[(f32, f32)]) -> Vec<(f32, f32)> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let mut sorted = points.to_vec();
    sorted.sort_by(|a, b| {
        a.0.total_cmp(&b.0).then_with(|| a.1.total_cmp(&b.1))
    });

    let cross = |o: (f32, f32), a: (f32, f32), b: (f32, f32)| -> f32 {
        (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0)
    };

    let mut lower: Vec<(f32, f32)> = Vec::new();
    for &p in &sorted {
        while lower.len() >= 2 && cross(lower[lower.len() - 2], lower[lower.len() - 1], p) <= 0.0 {
            lower.pop();
        }
        lower.push(p);
    }

    let mut upper: Vec<(f32, f32)> = Vec::new();
    for &p in sorted.iter().rev() {
        while upper.len() >= 2 && cross(upper[upper.len() - 2], upper[upper.len() - 1], p) <= 0.0 {
            upper.pop();
        }
        upper.push(p);
    }

    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}

/// Automatically detects the 4 normalized document corners (`[0.0, 1.0]`) in an RGBA8 frame.
pub fn detect_document_quad_rgba(rgba: &[u8], width: u32, height: u32) -> DocQuad {
    let expected = (width as usize)
        .saturating_mul(height as usize)
        .saturating_mul(4);
    if width < 8 || height < 8 || rgba.len() < expected {
        return DocQuad::full();
    }

    let max_side = 160u32;
    let longest = width.max(height);
    let scale = if longest > max_side {
        f64::from(max_side) / f64::from(longest)
    } else {
        1.0
    };
    let sw = ((f64::from(width) * scale).round() as usize).max(8);
    let sh = ((f64::from(height) * scale).round() as usize).max(8);
    let total = sw * sh;
    let w_usize = width as usize;
    let h_usize = height as usize;

    let mut r_arr = vec![0.0f32; total];
    let mut g_arr = vec![0.0f32; total];
    let mut b_arr = vec![0.0f32; total];
    let mut luma = vec![0.0f32; total];

    let mut min_l = 255.0f32;
    let mut max_l = 0.0f32;

    for y in 0..sh {
        let sy = (y * (h_usize - 1)) / (sh - 1).max(1);
        for x in 0..sw {
            let sx = (x * (w_usize - 1)) / (sw - 1).max(1);
            let off = (sy * w_usize + sx) * 4;
            let r = f32::from(rgba[off]);
            let g = f32::from(rgba[off + 1]);
            let b = f32::from(rgba[off + 2]);
            let idx = y * sw + x;
            r_arr[idx] = r;
            g_arr[idx] = g;
            b_arr[idx] = b;
            let l = 0.299 * r + 0.587 * g + 0.114 * b;
            luma[idx] = l;
            if l < min_l {
                min_l = l;
            }
            if l > max_l {
                max_l = l;
            }
        }
    }

    if max_l - min_l < 14.0 {
        return DocQuad::full();
    }

    // Sample outer border ring for desk background median color
    let ring = (sw.min(sh) / 36).max(2);
    let mut bg_r_samples = Vec::with_capacity((sw + sh) * ring * 2);
    let mut bg_g_samples = Vec::with_capacity((sw + sh) * ring * 2);
    let mut bg_b_samples = Vec::with_capacity((sw + sh) * ring * 2);
    for y in 0..sh {
        for x in 0..sw {
            if x < ring || x + ring >= sw || y < ring || y + ring >= sh {
                let idx = y * sw + x;
                bg_r_samples.push(r_arr[idx]);
                bg_g_samples.push(g_arr[idx]);
                bg_b_samples.push(b_arr[idx]);
            }
        }
    }
    if bg_r_samples.is_empty() {
        return DocQuad::full();
    }
    bg_r_samples.sort_by(f32::total_cmp);
    bg_g_samples.sort_by(f32::total_cmp);
    bg_b_samples.sort_by(f32::total_cmp);
    let mid = bg_r_samples.len() / 2;
    let bg_r = bg_r_samples[mid];
    let bg_g = bg_g_samples[mid];
    let bg_b = bg_b_samples[mid];

    let mut dist = vec![0.0f32; total];
    for (i, slot) in dist.iter_mut().enumerate() {
        *slot = (r_arr[i] - bg_r).abs() + (g_arr[i] - bg_g).abs() + (b_arr[i] - bg_b).abs();
    }

    let mut sorted_dist = dist.clone();
    sorted_dist.sort_by(f32::total_cmp);
    let p95 = sorted_dist[((total * 95) / 100).min(total - 1)];
    if p95 < 42.0 {
        return DocQuad::full();
    }
    let thresh = (p95 * 0.34).clamp(36.0, 140.0);

    // Border-seeded flood fill to label background connected to frame boundary
    let mut is_bg = vec![false; total];
    let mut queue = Vec::with_capacity(total);
    let mut enqueue_bg = |idx: usize, is_bg: &mut [bool], queue: &mut Vec<usize>| {
        if !is_bg[idx] && dist[idx] <= thresh {
            is_bg[idx] = true;
            queue.push(idx);
        }
    };

    for x in 0..sw {
        enqueue_bg(x, &mut is_bg, &mut queue);
        enqueue_bg((sh - 1) * sw + x, &mut is_bg, &mut queue);
    }
    for y in 1..sh.saturating_sub(1) {
        enqueue_bg(y * sw, &mut is_bg, &mut queue);
        enqueue_bg(y * sw + sw - 1, &mut is_bg, &mut queue);
    }

    let mut head = 0usize;
    while head < queue.len() {
        let cur = queue[head];
        head += 1;
        let cx = cur % sw;
        let cy = cur / sw;
        if cx > 0 {
            enqueue_bg(cur - 1, &mut is_bg, &mut queue);
        }
        if cx + 1 < sw {
            enqueue_bg(cur + 1, &mut is_bg, &mut queue);
        }
        if cy > 0 {
            enqueue_bg(cur - sw, &mut is_bg, &mut queue);
        }
        if cy + 1 < sh {
            enqueue_bg(cur + sw, &mut is_bg, &mut queue);
        }
    }

    // Largest foreground connected component
    let mut visited = vec![false; total];
    let mut best_comp: Vec<usize> = Vec::new();
    let mut comp_q: Vec<usize> = Vec::new();

    for start in 0..total {
        if is_bg[start] || visited[start] {
            continue;
        }
        comp_q.clear();
        visited[start] = true;
        comp_q.push(start);
        let mut ch = 0usize;
        while ch < comp_q.len() {
            let cur = comp_q[ch];
            ch += 1;
            let cx = cur % sw;
            let cy = cur / sw;
            if cx > 0 && !is_bg[cur - 1] && !visited[cur - 1] {
                visited[cur - 1] = true;
                comp_q.push(cur - 1);
            }
            if cx + 1 < sw && !is_bg[cur + 1] && !visited[cur + 1] {
                visited[cur + 1] = true;
                comp_q.push(cur + 1);
            }
            if cy > 0 && !is_bg[cur - sw] && !visited[cur - sw] {
                visited[cur - sw] = true;
                comp_q.push(cur - sw);
            }
            if cy + 1 < sh && !is_bg[cur + sw] && !visited[cur + sw] {
                visited[cur + sw] = true;
                comp_q.push(cur + sw);
            }
        }
        if comp_q.len() > best_comp.len() {
            best_comp.clear();
            best_comp.extend_from_slice(&comp_q);
        }
    }

    let area_ratio = best_comp.len() as f32 / total as f32;
    if (0.06..=0.985).contains(&area_ratio) {
        let mut in_best = vec![false; total];
        for &idx in &best_comp {
            in_best[idx] = true;
        }
        let mut boundary = Vec::with_capacity((sw + sh) * 4);
        for &idx in &best_comp {
            let x = idx % sw;
            let y = idx / sw;
            let is_edge = x == 0
                || y == 0
                || x + 1 == sw
                || y + 1 == sh
                || !in_best[idx - 1]
                || !in_best[idx + 1]
                || !in_best[idx - sw]
                || !in_best[idx + sw];
            if is_edge {
                boundary.push((x as f32, y as f32));
            }
        }
        let hull = convex_hull(&boundary);
        if hull.len() >= 4 {
            let mut tl = hull[0];
            let mut tr = hull[0];
            let mut br = hull[0];
            let mut bl = hull[0];
            let mut min_sum = f32::MAX;
            let mut max_sum = f32::MIN;
            let mut max_diff = f32::MIN;
            let mut min_diff = f32::MAX;
            for &(x, y) in &hull {
                let s = x + y;
                let d = x - y;
                if s < min_sum {
                    min_sum = s;
                    tl = (x, y);
                }
                if s > max_sum {
                    max_sum = s;
                    br = (x, y);
                }
                if d > max_diff {
                    max_diff = d;
                    tr = (x, y);
                }
                if d < min_diff {
                    min_diff = d;
                    bl = (x, y);
                }
            }
            let inv_w = 1.0 / (sw - 1).max(1) as f32;
            let inv_h = 1.0 / (sh - 1).max(1) as f32;
            let cand = DocQuad {
                tl: DocPoint {
                    x: clamp01_f32(tl.0 * inv_w),
                    y: clamp01_f32(tl.1 * inv_h),
                },
                tr: DocPoint {
                    x: clamp01_f32(tr.0 * inv_w),
                    y: clamp01_f32(tr.1 * inv_h),
                },
                br: DocPoint {
                    x: clamp01_f32(br.0 * inv_w),
                    y: clamp01_f32(br.1 * inv_h),
                },
                bl: DocPoint {
                    x: clamp01_f32(bl.0 * inv_w),
                    y: clamp01_f32(bl.1 * inv_h),
                },
            };
            if is_valid_convex_quad(&cand, 0.06) {
                return cand;
            }
        }
    }

    // Sobel gradient projection fallback
    let mut col_energy = vec![0.0f32; sw];
    let mut row_energy = vec![0.0f32; sh];
    for y in 1..sh.saturating_sub(1) {
        for x in 1..sw.saturating_sub(1) {
            let gx = -luma[(y - 1) * sw + x - 1]
                - 2.0 * luma[y * sw + x - 1]
                - luma[(y + 1) * sw + x - 1]
                + luma[(y - 1) * sw + x + 1]
                + 2.0 * luma[y * sw + x + 1]
                + luma[(y + 1) * sw + x + 1];
            let gy = -luma[(y - 1) * sw + x - 1]
                - 2.0 * luma[(y - 1) * sw + x]
                - luma[(y - 1) * sw + x + 1]
                + luma[(y + 1) * sw + x - 1]
                + 2.0 * luma[(y + 1) * sw + x]
                + luma[(y + 1) * sw + x + 1];
            col_energy[x] += gx.abs();
            row_energy[y] += gy.abs();
        }
    }
    let max_col = col_energy.iter().copied().fold(0.0f32, f32::max);
    let max_row = row_energy.iter().copied().fold(0.0f32, f32::max);
    if max_col > 1.0 && max_row > 1.0 {
        let col_cut = max_col * 0.35;
        let row_cut = max_row * 0.35;
        let mut left = 0usize;
        while left < sw / 2 && col_energy[left] < col_cut {
            left += 1;
        }
        let mut right = sw - 1;
        while right > sw / 2 && col_energy[right] < col_cut {
            right -= 1;
        }
        let mut top = 0usize;
        while top < sh / 2 && row_energy[top] < row_cut {
            top += 1;
        }
        let mut bottom = sh - 1;
        while bottom > sh / 2 && row_energy[bottom] < row_cut {
            bottom -= 1;
        }
        let inv_w = 1.0 / (sw - 1).max(1) as f32;
        let inv_h = 1.0 / (sh - 1).max(1) as f32;
        let fallback = DocQuad {
            tl: DocPoint {
                x: clamp01_f32(left as f32 * inv_w),
                y: clamp01_f32(top as f32 * inv_h),
            },
            tr: DocPoint {
                x: clamp01_f32(right as f32 * inv_w),
                y: clamp01_f32(top as f32 * inv_h),
            },
            br: DocPoint {
                x: clamp01_f32(right as f32 * inv_w),
                y: clamp01_f32(bottom as f32 * inv_h),
            },
            bl: DocPoint {
                x: clamp01_f32(left as f32 * inv_w),
                y: clamp01_f32(bottom as f32 * inv_h),
            },
        };
        if is_valid_convex_quad(&fallback, 0.08) {
            return fallback;
        }
    }

    DocQuad::full()
}

// =============================================================================
// 2. Projective Perspective Rectification (3x3 Gaussian Elimination + Bilinear)
// =============================================================================

fn solve_projective_3x3(src: [(f64, f64); 4], dst: [(f64, f64); 4]) -> Option<[f64; 9]> {
    let mut a = [[0.0f64; 9]; 8];
    for i in 0..4 {
        let (x, y) = src[i];
        let (u, v) = dst[i];
        let r0 = i * 2;
        let r1 = r0 + 1;
        a[r0] = [x, y, 1.0, 0.0, 0.0, 0.0, -u * x, -u * y, u];
        a[r1] = [0.0, 0.0, 0.0, x, y, 1.0, -v * x, -v * y, v];
    }

    for col in 0..8 {
        let mut pivot_row = col;
        let mut max_val = a[col][col].abs();
        for (row_idx, row) in a.iter().enumerate().skip(col + 1) {
            let v = row[col].abs();
            if v > max_val {
                max_val = v;
                pivot_row = row_idx;
            }
        }
        if !max_val.is_finite() || max_val < 1e-12 {
            return None;
        }
        if pivot_row != col {
            a.swap(col, pivot_row);
        }
        let pivot = a[col][col];
        for val in a[col].iter_mut().skip(col) {
            *val /= pivot;
        }
        let pivot_row_copy = a[col];
        for (row_idx, row) in a.iter_mut().enumerate() {
            if row_idx == col {
                continue;
            }
            let factor = row[col];
            if factor.abs() > 1e-15 {
                for (dst_val, &piv_val) in row[col..9].iter_mut().zip(&pivot_row_copy[col..9]) {
                    *dst_val -= factor * piv_val;
                }
            }
        }
    }

    let mut h = [0.0f64; 9];
    for (dst, row) in h[..8].iter_mut().zip(a.iter()) {
        if !row[8].is_finite() {
            return None;
        }
        *dst = row[8];
    }
    h[8] = 1.0;
    Some(h)
}

fn bilinear_sample_rgba(rgba: &[u8], width: usize, height: usize, sx: f64, sy: f64) -> [u8; 4] {
    let max_x = (width - 1) as f64;
    let max_y = (height - 1) as f64;
    let cx = sx.clamp(0.0, max_x);
    let cy = sy.clamp(0.0, max_y);
    let x0 = cx.floor() as usize;
    let y0 = cy.floor() as usize;
    let x1 = (x0 + 1).min(width - 1);
    let y1 = (y0 + 1).min(height - 1);
    let fx = cx - x0 as f64;
    let fy = cy - y0 as f64;
    let w00 = (1.0 - fx) * (1.0 - fy);
    let w10 = fx * (1.0 - fy);
    let w01 = (1.0 - fx) * fy;
    let w11 = fx * fy;

    let o00 = (y0 * width + x0) * 4;
    let o10 = (y0 * width + x1) * 4;
    let o01 = (y1 * width + x0) * 4;
    let o11 = (y1 * width + x1) * 4;

    let mut out = [255u8; 4];
    for (c, slot) in out.iter_mut().enumerate() {
        let v = f64::from(rgba[o00 + c]) * w00
            + f64::from(rgba[o10 + c]) * w10
            + f64::from(rgba[o01 + c]) * w01
            + f64::from(rgba[o11 + c]) * w11;
        *slot = clamp_u8_f64(v);
    }
    out
}

/// Rectifies a quadrilateral region of an RGBA8 image via projective warping and bilinear sampling.
/// Output longest edge is clamped to `<= 3200px`.
pub fn perspective_warp_rgba(
    rgba: &[u8],
    width: u32,
    height: u32,
    quad: &DocQuad,
) -> Result<(Vec<u8>, u32, u32), String> {
    if width < 2 || height < 2 {
        return Err("输入图像尺寸过小，无法执行透视矫正".to_string());
    }
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|p| p.checked_mul(4))
        .ok_or_else(|| "图像尺寸溢出".to_string())?;
    if rgba.len() < expected {
        return Err("输入图像像素缓冲区长度不足".to_string());
    }

    let sw = f64::from(width - 1);
    let sh = f64::from(height - 1);
    let tl = (f64::from(clamp01_f32(quad.tl.x)) * sw, f64::from(clamp01_f32(quad.tl.y)) * sh);
    let tr = (f64::from(clamp01_f32(quad.tr.x)) * sw, f64::from(clamp01_f32(quad.tr.y)) * sh);
    let br = (f64::from(clamp01_f32(quad.br.x)) * sw, f64::from(clamp01_f32(quad.br.y)) * sh);
    let bl = (f64::from(clamp01_f32(quad.bl.x)) * sw, f64::from(clamp01_f32(quad.bl.y)) * sh);

    let top_w = (tr.0 - tl.0).hypot(tr.1 - tl.1);
    let bot_w = (br.0 - bl.0).hypot(br.1 - bl.1);
    let left_h = (bl.0 - tl.0).hypot(bl.1 - tl.1);
    let right_h = (br.0 - tr.0).hypot(br.1 - tr.1);

    let mut est_w = top_w.max(bot_w).max(16.0);
    let mut est_h = left_h.max(right_h).max(16.0);
    let longest = est_w.max(est_h);
    let max_cap = f64::from(MAX_DOC_WARP_EDGE_PX);
    if longest > max_cap {
        let ratio = max_cap / longest;
        est_w *= ratio;
        est_h *= ratio;
    }

    let out_w = (est_w.round() as u32).clamp(2, MAX_DOC_WARP_EDGE_PX);
    let out_h = (est_h.round() as u32).clamp(2, MAX_DOC_WARP_EDGE_PX);

    let dst_pts = [
        (0.0, 0.0),
        (f64::from(out_w - 1), 0.0),
        (f64::from(out_w - 1), f64::from(out_h - 1)),
        (0.0, f64::from(out_h - 1)),
    ];
    let src_pts = [tl, tr, br, bl];
    let inv_h = solve_projective_3x3(dst_pts, src_pts);

    let mut out = vec![255u8; (out_w as usize) * (out_h as usize) * 4];
    let w_usize = width as usize;
    let h_usize = height as usize;

    if let Some(h) = inv_h {
        let mut dst_off = 0usize;
        for oy in 0..out_h {
            let dy = f64::from(oy);
            let row_x = h[1] * dy + h[2];
            let row_y = h[4] * dy + h[5];
            let row_d = h[7] * dy + h[8];
            for ox in 0..out_w {
                let dx = f64::from(ox);
                let denom = h[6] * dx + row_d;
                if denom.abs() < 1e-10 {
                    out[dst_off..dst_off + 4].copy_from_slice(&[255, 255, 255, 255]);
                } else {
                    let sx = (h[0] * dx + row_x) / denom;
                    let sy = (h[3] * dx + row_y) / denom;
                    let px = bilinear_sample_rgba(rgba, w_usize, h_usize, sx, sy);
                    out[dst_off..dst_off + 4].copy_from_slice(&px);
                }
                dst_off += 4;
            }
        }
    } else {
        // Fallback bilinear resize when quad corners are degenerate
        let mut dst_off = 0usize;
        for oy in 0..out_h {
            let sy = f64::from(oy) * sh / f64::from(out_h - 1).max(1.0);
            for ox in 0..out_w {
                let sx = f64::from(ox) * sw / f64::from(out_w - 1).max(1.0);
                let px = bilinear_sample_rgba(rgba, w_usize, h_usize, sx, sy);
                out[dst_off..dst_off + 4].copy_from_slice(&px);
                dst_off += 4;
            }
        }
    }

    Ok((out, out_w, out_h))
}

// =============================================================================
// 3. Document Enhancement & Exam Handwriting Eraser Filters
// =============================================================================

struct LocalPaperBg {
    cols: usize,
    rows: usize,
    width: usize,
    height: usize,
    luma: Vec<f32>,
    r: Vec<f32>,
    g: Vec<f32>,
    b: Vec<f32>,
}

impl LocalPaperBg {
    fn estimate(rgba: &[u8], width: usize, height: usize) -> Self {
        let total = width * height;
        let step_global = (total / 4096).max(1);
        let mut global_samples: Vec<(u16, f32, f32, f32)> = Vec::with_capacity(total.min(4200));
        let mut i = 0usize;
        while i < total {
            let o = i * 4;
            let r = u16::from(rgba[o]);
            let g = u16::from(rgba[o + 1]);
            let b = u16::from(rgba[o + 2]);
            let l = (r * 77 + g * 150 + b * 29) >> 8;
            global_samples.push((l, f32::from(rgba[o]), f32::from(rgba[o + 1]), f32::from(rgba[o + 2])));
            i += step_global;
        }
        global_samples.sort_by_key(|s| s.0);
        let (gr, gg, gb) = if global_samples.is_empty() {
            (240.0f32, 240.0f32, 240.0f32)
        } else {
            let start = ((global_samples.len() * 88) / 100).min(global_samples.len() - 1);
            let slice = &global_samples[start..];
            let cnt = slice.len().max(1) as f32;
            let (mut sr, mut sg, mut sb) = (0.0f32, 0.0f32, 0.0f32);
            for &(_, r, g, b) in slice {
                sr += r;
                sg += g;
                sb += b;
            }
            ((sr / cnt).max(64.0), (sg / cnt).max(64.0), (sb / cnt).max(64.0))
        };
        let gl = 0.299 * gr + 0.587 * gg + 0.114 * gb;

        let cols = (width / 8).clamp(3, 12);
        let rows = (((cols as f64 * height as f64) / width.max(1) as f64).round() as usize).clamp(3, 12);
        let mut grid_r = vec![gr; cols * rows];
        let mut grid_g = vec![gg; cols * rows];
        let mut grid_b = vec![gb; cols * rows];
        let min_paper_luma = gl * 0.52;

        let mut samples: Vec<(u16, f32, f32, f32)> = Vec::with_capacity(144);
        for gy in 0..rows {
            let y0 = (gy * height) / rows;
            let y1 = (((gy + 1) * height) / rows).max(y0 + 1).min(height);
            let step_y = ((y1 - y0) / 10).max(1);
            for gx in 0..cols {
                let x0 = (gx * width) / cols;
                let x1 = (((gx + 1) * width) / cols).max(x0 + 1).min(width);
                let step_x = ((x1 - x0) / 10).max(1);
                samples.clear();
                let mut y = y0;
                while y < y1 {
                    let mut x = x0;
                    while x < x1 {
                        let o = (y * width + x) * 4;
                        let r = u16::from(rgba[o]);
                        let g = u16::from(rgba[o + 1]);
                        let b = u16::from(rgba[o + 2]);
                        let l = (r * 77 + g * 150 + b * 29) >> 8;
                        samples.push((l, f32::from(rgba[o]), f32::from(rgba[o + 1]), f32::from(rgba[o + 2])));
                        x += step_x;
                    }
                    y += step_y;
                }
                if !samples.is_empty() {
                    samples.sort_by_key(|s| s.0);
                    let p_start = ((samples.len() * 88) / 100).min(samples.len() - 1);
                    let top = &samples[p_start..];
                    let cnt = top.len().max(1) as f32;
                    let (mut sr, mut sg, mut sb) = (0.0f32, 0.0f32, 0.0f32);
                    for &(_, r, g, b) in top {
                        sr += r;
                        sg += g;
                        sb += b;
                    }
                    let tr = sr / cnt;
                    let tg = sg / cnt;
                    let tb = sb / cnt;
                    let tl = 0.299 * tr + 0.587 * tg + 0.114 * tb;
                    let idx = gy * cols + gx;
                    if tl >= min_paper_luma {
                        grid_r[idx] = tr.max(36.0);
                        grid_g[idx] = tg.max(36.0);
                        grid_b[idx] = tb.max(36.0);
                    }
                }
            }
        }

        // Smooth 3x3 across tile grid
        let mut sm_r = grid_r.clone();
        let mut sm_g = grid_g.clone();
        let mut sm_b = grid_b.clone();
        let mut sm_l = vec![gl; cols * rows];
        for gy in 0..rows {
            for gx in 0..cols {
                let (mut sr, mut sg, mut sb, mut wsum) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
                for dy in -1i32..=1 {
                    let ny = gy as i32 + dy;
                    if ny < 0 || ny >= rows as i32 {
                        continue;
                    }
                    for dx in -1i32..=1 {
                        let nx = gx as i32 + dx;
                        if nx < 0 || nx >= cols as i32 {
                            continue;
                        }
                        let weight = if dx == 0 && dy == 0 { 4.0 } else { 1.0 };
                        let idx = (ny as usize) * cols + (nx as usize);
                        sr += grid_r[idx] * weight;
                        sg += grid_g[idx] * weight;
                        sb += grid_b[idx] * weight;
                        wsum += weight;
                    }
                }
                let idx = gy * cols + gx;
                sm_r[idx] = sr / wsum;
                sm_g[idx] = sg / wsum;
                sm_b[idx] = sb / wsum;
                sm_l[idx] = (0.299 * sm_r[idx] + 0.587 * sm_g[idx] + 0.114 * sm_b[idx]).max(36.0);
            }
        }

        Self {
            cols,
            rows,
            width,
            height,
            luma: sm_l,
            r: sm_r,
            g: sm_g,
            b: sm_b,
        }
    }

    fn sample_rgb(&self, x: usize, y: usize) -> (f32, f32, f32, f32) {
        let fx = (x as f32) * (self.cols - 1) as f32 / (self.width - 1).max(1) as f32;
        let fy = (y as f32) * (self.rows - 1) as f32 / (self.height - 1).max(1) as f32;
        let c0 = (fx.floor() as usize).min(self.cols - 1);
        let r0 = (fy.floor() as usize).min(self.rows - 1);
        let c1 = (c0 + 1).min(self.cols - 1);
        let r1 = (r0 + 1).min(self.rows - 1);
        let tx = fx - c0 as f32;
        let ty = fy - r0 as f32;
        let w00 = (1.0 - tx) * (1.0 - ty);
        let w10 = tx * (1.0 - ty);
        let w01 = (1.0 - tx) * ty;
        let w11 = tx * ty;
        let i00 = r0 * self.cols + c0;
        let i10 = r0 * self.cols + c1;
        let i01 = r1 * self.cols + c0;
        let i11 = r1 * self.cols + c1;
        let r = self.r[i00] * w00 + self.r[i10] * w10 + self.r[i01] * w01 + self.r[i11] * w11;
        let g = self.g[i00] * w00 + self.g[i10] * w10 + self.g[i01] * w01 + self.g[i11] * w11;
        let b = self.b[i00] * w00 + self.b[i10] * w10 + self.b[i01] * w01 + self.b[i11] * w11;
        let l = self.luma[i00] * w00
            + self.luma[i10] * w10
            + self.luma[i01] * w01
            + self.luma[i11] * w11;
        (r.max(30.0), g.max(30.0), b.max(30.0), l.max(30.0))
    }
}

#[inline]
fn is_chromatic_handwriting_ink(r: i32, g: i32, b: i32) -> bool {
    let max_c = r.max(g).max(b);
    let min_c = r.min(g).min(b);
    let chroma = max_c - min_c;
    if chroma <= 22 {
        return false;
    }
    let is_blue_cyan = (b - r >= 18 && b >= g - 12) || (g - r >= 22 && b - r >= 18);
    let is_red_magenta = r - g >= 22 && r - b >= 20;
    let is_purple = r - g >= 16 && b - g >= 16;
    let is_strong_color = chroma > 28 && (chroma * 100 >= max_c.max(1) * 18);
    is_blue_cyan || is_red_magenta || is_purple || is_strong_color
}

fn build_chromatic_ink_mask(rgba: &[u8], width: usize, height: usize) -> Vec<bool> {
    let total = width * height;
    let mut core = vec![false; total];
    for (i, slot) in core.iter_mut().enumerate() {
        let o = i * 4;
        *slot = is_chromatic_handwriting_ink(
            i32::from(rgba[o]),
            i32::from(rgba[o + 1]),
            i32::from(rgba[o + 2]),
        );
    }
    // 1-pixel anti-aliased ink halo cleanup around colored strokes (without harming dense black text)
    let mut expanded = core.clone();
    for y in 0..height {
        for x in 0..width {
            let idx = y * width + x;
            if core[idx] {
                continue;
            }
            let o = idx * 4;
            let r = i32::from(rgba[o]);
            let g = i32::from(rgba[o + 1]);
            let b = i32::from(rgba[o + 2]);
            let chroma = r.max(g).max(b) - r.min(g).min(b);
            let luma = (r * 77 + g * 150 + b * 29) >> 8;
            if chroma >= 12 && luma > 68 {
                let mut near = false;
                'search: for dy in -1i32..=1 {
                    let ny = y as i32 + dy;
                    if ny < 0 || ny >= height as i32 {
                        continue;
                    }
                    for dx in -1i32..=1 {
                        let nx = x as i32 + dx;
                        if nx < 0 || nx >= width as i32 {
                            continue;
                        }
                        if core[(ny as usize) * width + (nx as usize)] {
                            near = true;
                            break 'search;
                        }
                    }
                }
                if near {
                    expanded[idx] = true;
                }
            }
        }
    }
    expanded
}

/// Applies one of the 8 document scan enhancement / handwriting erasure filters in-place on RGBA8 pixels.
pub fn apply_doc_scan_filter_rgba(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    filter: DocScanFilter,
) {
    let w = width as usize;
    let h = height as usize;
    let total = w.saturating_mul(h);
    if w < 2 || h < 2 || rgba.len() < total.saturating_mul(4) {
        return;
    }

    match filter {
        DocScanFilter::Original => {}

        DocScanFilter::BrightDoc => {
            let mut hist = [0usize; 256];
            for px in rgba[..total * 4].chunks_exact(4) {
                let l = ((u16::from(px[0]) * 77 + u16::from(px[1]) * 150 + u16::from(px[2]) * 29)
                    >> 8)
                    .min(255) as usize;
                hist[l] += 1;
            }
            let lo_target = (total / 50).max(1);
            let hi_target = ((total * 97) / 100).max(1);
            let mut acc = 0usize;
            let mut lo = 0u8;
            for (v, &c) in hist.iter().enumerate() {
                acc += c;
                if acc >= lo_target {
                    lo = v as u8;
                    break;
                }
            }
            acc = 0;
            let mut hi = 255u8;
            for (v, &c) in hist.iter().enumerate() {
                acc += c;
                if acc >= hi_target {
                    hi = v as u8;
                    break;
                }
            }
            let span = f32::from(hi.saturating_sub(lo).max(24));
            let lo_f = f32::from(lo);
            let mut balanced = vec![255u8; total * 4];
            for (src, dst) in rgba[..total * 4]
                .chunks_exact(4)
                .zip(balanced.chunks_exact_mut(4))
            {
                let r = ((f32::from(src[0]) - lo_f) * 255.0 / span).clamp(0.0, 255.0);
                let g = ((f32::from(src[1]) - lo_f) * 255.0 / span).clamp(0.0, 255.0);
                let b = ((f32::from(src[2]) - lo_f) * 255.0 / span).clamp(0.0, 255.0);
                let avg = (r + g + b) / 3.0;
                dst[0] = clamp_u8(avg + (r - avg) * 1.12 + 5.0);
                dst[1] = clamp_u8(avg + (g - avg) * 1.12 + 5.0);
                dst[2] = clamp_u8(avg + (b - avg) * 1.12 + 5.0);
                dst[3] = src[3];
            }
            // 3x3 unsharp mask
            for y in 0..h {
                let ym = y.saturating_sub(1);
                let yp = (y + 1).min(h - 1);
                for x in 0..w {
                    let xm = x.saturating_sub(1);
                    let xp = (x + 1).min(w - 1);
                    let o = (y * w + x) * 4;
                    let o_u = (ym * w + x) * 4;
                    let o_d = (yp * w + x) * 4;
                    let o_l = (y * w + xm) * 4;
                    let o_r = (y * w + xp) * 4;
                    for c in 0..3 {
                        let center = f32::from(balanced[o + c]);
                        let blur = (f32::from(balanced[o_u + c])
                            + f32::from(balanced[o_d + c])
                            + f32::from(balanced[o_l + c])
                            + f32::from(balanced[o_r + c]))
                            * 0.25;
                        rgba[o + c] = clamp_u8(center + (center - blur) * 0.55);
                    }
                    rgba[o + 3] = balanced[o + 3];
                }
            }
        }

        DocScanFilter::ShadowRemove => {
            let bg = LocalPaperBg::estimate(rgba, w, h);
            for y in 0..h {
                for x in 0..w {
                    let o = (y * w + x) * 4;
                    let (br, bg_g, bb, _) = bg.sample_rgb(x, y);
                    let mut nr = f32::from(rgba[o]) / br;
                    let mut ng = f32::from(rgba[o + 1]) / bg_g;
                    let mut nb = f32::from(rgba[o + 2]) / bb;
                    nr = if nr >= 0.87 { 1.0 } else { (nr / 0.87).clamp(0.0, 1.0).powf(1.28) };
                    ng = if ng >= 0.87 { 1.0 } else { (ng / 0.87).clamp(0.0, 1.0).powf(1.28) };
                    nb = if nb >= 0.87 { 1.0 } else { (nb / 0.87).clamp(0.0, 1.0).powf(1.28) };
                    rgba[o] = clamp_u8(nr * 255.0);
                    rgba[o + 1] = clamp_u8(ng * 255.0);
                    rgba[o + 2] = clamp_u8(nb * 255.0);
                }
            }
        }

        DocScanFilter::HighContrastBw => {
            let bg = LocalPaperBg::estimate(rgba, w, h);
            for y in 0..h {
                for x in 0..w {
                    let o = (y * w + x) * 4;
                    let luma = 0.299 * f32::from(rgba[o])
                        + 0.587 * f32::from(rgba[o + 1])
                        + 0.114 * f32::from(rgba[o + 2]);
                    let (_, _, _, bg_l) = bg.sample_rgb(x, y);
                    let ratio = luma / bg_l;
                    let v = if ratio <= 0.72 {
                        0u8
                    } else if ratio >= 0.83 {
                        255u8
                    } else {
                        clamp_u8(((ratio - 0.72) / 0.11) * 255.0)
                    };
                    rgba[o] = v;
                    rgba[o + 1] = v;
                    rgba[o + 2] = v;
                }
            }
        }

        DocScanFilter::Grayscale => {
            let bg = LocalPaperBg::estimate(rgba, w, h);
            for y in 0..h {
                for x in 0..w {
                    let o = (y * w + x) * 4;
                    let luma = 0.299 * f32::from(rgba[o])
                        + 0.587 * f32::from(rgba[o + 1])
                        + 0.114 * f32::from(rgba[o + 2]);
                    let (_, _, _, bg_l) = bg.sample_rgb(x, y);
                    let norm = (luma * 255.0 / bg_l).clamp(0.0, 255.0);
                    let v = clamp_u8(norm);
                    rgba[o] = v;
                    rgba[o + 1] = v;
                    rgba[o + 2] = v;
                }
            }
        }

        DocScanFilter::InkSaver => {
            let bg = LocalPaperBg::estimate(rgba, w, h);
            for y in 0..h {
                for x in 0..w {
                    let o = (y * w + x) * 4;
                    let luma = 0.299 * f32::from(rgba[o])
                        + 0.587 * f32::from(rgba[o + 1])
                        + 0.114 * f32::from(rgba[o + 2]);
                    let (_, _, _, bg_l) = bg.sample_rgb(x, y);
                    let ratio = luma / bg_l;
                    let v = if ratio >= 0.80 {
                        255u8
                    } else {
                        let t = (ratio / 0.80).clamp(0.0, 1.0);
                        clamp_u8(48.0 + t.powf(1.3) * 207.0)
                    };
                    rgba[o] = v;
                    rgba[o + 1] = v;
                    rgba[o + 2] = v;
                }
            }
        }

        DocScanFilter::EraseBlueRedInk => {
            let bg = LocalPaperBg::estimate(rgba, w, h);
            let ink_mask = build_chromatic_ink_mask(rgba, w, h);
            for y in 0..h {
                for x in 0..w {
                    let idx = y * w + x;
                    let o = idx * 4;
                    if ink_mask[idx] {
                        rgba[o] = 255;
                        rgba[o + 1] = 255;
                        rgba[o + 2] = 255;
                    } else {
                        let luma = 0.299 * f32::from(rgba[o])
                            + 0.587 * f32::from(rgba[o + 1])
                            + 0.114 * f32::from(rgba[o + 2]);
                        let (_, _, _, bg_l) = bg.sample_rgb(x, y);
                        let ratio = luma / bg_l;
                        let clean = if ratio >= 0.82 {
                            255.0
                        } else if ratio <= 0.45 {
                            ratio * 90.0
                        } else {
                            let t = ((ratio - 0.45) / 0.37).clamp(0.0, 1.0);
                            40.0 + t.powf(1.35) * 215.0
                        };
                        let v = clamp_u8(clean);
                        rgba[o] = v;
                        rgba[o + 1] = v;
                        rgba[o + 2] = v;
                    }
                }
            }
        }

        DocScanFilter::EraseHandwriting => {
            // Removes colored pen ink AND medium/light gray pencil handwriting while
            // keeping dense dark neutral printed text crisp on clean white paper.
            let bg = LocalPaperBg::estimate(rgba, w, h);
            let ink_mask = build_chromatic_ink_mask(rgba, w, h);
            for y in 0..h {
                for x in 0..w {
                    let idx = y * w + x;
                    let o = idx * 4;
                    if ink_mask[idx] {
                        rgba[o] = 255;
                        rgba[o + 1] = 255;
                        rgba[o + 2] = 255;
                    } else {
                        let luma = 0.299 * f32::from(rgba[o])
                            + 0.587 * f32::from(rgba[o + 1])
                            + 0.114 * f32::from(rgba[o + 2]);
                        let (_, _, _, bg_l) = bg.sample_rgb(x, y);
                        let ratio = luma / bg_l;
                        // Lift pencil/light-gray marks (ratio >= 0.58) cleanly to pure white
                        let clean = if ratio >= 0.58 {
                            255.0
                        } else if ratio <= 0.42 {
                            (ratio / 0.42) * 32.0
                        } else {
                            let t = ((ratio - 0.42) / 0.16).clamp(0.0, 1.0);
                            32.0 + t * t * 223.0
                        };
                        let v = clamp_u8(clean);
                        rgba[o] = v;
                        rgba[o + 1] = v;
                        rgba[o + 2] = v;
                    }
                }
            }
        }
    }
}

// =============================================================================
// 4. ID Card / Certificate 1:1 A4 (1240x1754 @ 150 DPI) Layout Composer
// =============================================================================

fn rounded_rect_cov(lx: f64, ly: f64, w: f64, h: f64, r: f64) -> f64 {
    if r <= 0.5 {
        return 1.0;
    }
    let rad = r.min(w * 0.5).min(h * 0.5);
    let qx = (lx - w * 0.5).abs() - (w * 0.5 - rad);
    let qy = (ly - h * 0.5).abs() - (h * 0.5 - rad);
    let dist = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rad;
    (0.75 - dist).clamp(0.0, 1.0)
}

#[allow(clippy::too_many_arguments)]
fn draw_card_slot(
    canvas: &mut [u8],
    canvas_w: usize,
    canvas_h: usize,
    src_rgba: &[u8],
    src_w: usize,
    src_h: usize,
    slot_x: usize,
    slot_y: usize,
    slot_w: usize,
    slot_h: usize,
) {
    let cw = slot_w as f64;
    let ch = slot_h as f64;
    let sw = src_w as f64;
    let sh = src_h as f64;
    let scale = (cw / sw).max(ch / sh);
    let crop_w = cw / scale;
    let crop_h = ch / scale;
    let crop_x0 = (sw - crop_w) * 0.5;
    let crop_y0 = (sh - crop_h) * 0.5;
    let radius = 14.0;
    let border_rgb = [180.0f64, 192.0, 208.0];

    let y_end = (slot_y + slot_h).min(canvas_h);
    let x_end = (slot_x + slot_w).min(canvas_w);
    for cy in slot_y..y_end {
        let ly = (cy - slot_y) as f64 + 0.5;
        let sy = crop_y0 + (ly / ch) * crop_h;
        for cx in slot_x..x_end {
            let lx = (cx - slot_x) as f64 + 0.5;
            let outer_cov = rounded_rect_cov(lx, ly, cw, ch, radius);
            if outer_cov <= 0.001 {
                continue;
            }
            let inner_cov = rounded_rect_cov(lx - 2.0, ly - 2.0, (cw - 4.0).max(1.0), (ch - 4.0).max(1.0), (radius - 2.0).max(0.0));
            let sx = crop_x0 + (lx / cw) * crop_w;
            let px = bilinear_sample_rgba(src_rgba, src_w, src_h, sx, sy);

            let dst_off = (cy * canvas_w + cx) * 4;
            let border_mix = (outer_cov - inner_cov).clamp(0.0, 1.0);
            let img_mix = inner_cov.clamp(0.0, 1.0);
            let bg_mix = (1.0 - outer_cov).clamp(0.0, 1.0);

            for (c, &b_col) in border_rgb.iter().enumerate() {
                let val = f64::from(px[c]) * img_mix
                    + b_col * border_mix
                    + f64::from(canvas[dst_off + c]) * bg_mix;
                canvas[dst_off + c] = clamp_u8_f64(val);
            }
            canvas[dst_off + 3] = 255;
        }
    }

    // Subtle corner cut guides around card slot
    let tick_len = 16usize;
    let margin = 10usize;
    let guide_rgb = [148u8, 163, 184];
    let mut plot = |px: isize, py: isize| {
        if px >= 0 && py >= 0 && (px as usize) < canvas_w && (py as usize) < canvas_h {
            let o = ((py as usize) * canvas_w + (px as usize)) * 4;
            canvas[o] = guide_rgb[0];
            canvas[o + 1] = guide_rgb[1];
            canvas[o + 2] = guide_rgb[2];
            canvas[o + 3] = 255;
        }
    };
    let x0 = slot_x as isize - margin as isize;
    let x1 = (slot_x + slot_w) as isize + margin as isize;
    let y0 = slot_y as isize - margin as isize;
    let y1 = (slot_y + slot_h) as isize + margin as isize;
    for d in 0..tick_len as isize {
        plot(x0 + d, y0);
        plot(x0, y0 + d);
        plot(x1 - d, y0);
        plot(x1, y0 + d);
        plot(x0 + d, y1);
        plot(x0, y1 - d);
        plot(x1 - d, y1);
        plot(x1, y1 - d);
    }
}

fn stamp_a4_slate_watermark(canvas: &mut [u8], width: u32, height: u32, text: &str) {
    let label = text.trim();
    if label.is_empty() {
        return;
    }
    let w = width as usize;
    let h = height as usize;
    let scale = 3usize;
    let chars: Vec<char> = label.chars().take(36).collect();
    let text_w = chars.len() * 6 * scale;
    let step_x = (text_w + 150).max(260);
    let step_y = 180usize;

    let glyph_for = |ch: char| -> [u8; 7] {
        match ch.to_ascii_uppercase() {
            'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
            'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
            'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
            'D' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
            'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
            'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
            'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
            'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
            'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
            'J' => [0x07, 0x02, 0x02, 0x02, 0x12, 0x12, 0x0C],
            'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
            'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
            'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
            'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
            'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
            'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
            'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
            'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
            'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
            'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
            'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
            'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
            'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
            'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
            'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
            'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
            '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
            '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
            '2' => [0x0E, 0x11, 0x01, 0x06, 0x08, 0x10, 0x1F],
            '3' => [0x1E, 0x01, 0x01, 0x0E, 0x01, 0x01, 0x1E],
            '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
            '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
            '6' => [0x0E, 0x10, 0x10, 0x1E, 0x11, 0x11, 0x0E],
            '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
            '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
            '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x01, 0x0E],
            '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
            '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
            ':' => [0x00, 0x0C, 0x0C, 0x00, 0x0C, 0x0C, 0x00],
            '/' => [0x01, 0x02, 0x02, 0x04, 0x08, 0x08, 0x10],
            ' ' => [0x00; 7],
            other => {
                let hash = (other as u32).wrapping_mul(2654435761) >> 24;
                let mid = 0x11 | ((hash as u8) & 0x0E);
                [0x1F, mid, 0x15, 0x1F, 0x15, mid, 0x1F]
            }
        }
    };

    let ink = [71.0f32, 85.0, 105.0];
    let alpha = 0.24f32;
    let inv = 1.0 - alpha;

    let mut row_num = 0usize;
    let mut base_y = 90isize;
    while base_y < h as isize {
        let shift = if row_num % 2 == 0 { 0 } else { (step_x / 2) as isize };
        let mut base_x = 60isize - shift;
        while base_x < w as isize {
            for (ci, &ch) in chars.iter().enumerate() {
                let glyph = glyph_for(ch);
                let cx = base_x + (ci * 6 * scale) as isize;
                for (r_idx, &bits) in glyph.iter().enumerate() {
                    for c_idx in 0..5usize {
                        if ((bits >> (4 - c_idx)) & 1) == 0 {
                            continue;
                        }
                        let gx = cx + (c_idx * scale) as isize;
                        let gy = base_y + (r_idx * scale) as isize;
                        for dy in 0..scale as isize {
                            let py = gy + dy;
                            if py < 0 || py >= h as isize {
                                continue;
                            }
                            for dx in 0..scale as isize {
                                let px = gx + dx;
                                if px < 0 || px >= w as isize {
                                    continue;
                                }
                                let o = ((py as usize) * w + (px as usize)) * 4;
                                canvas[o] = clamp_u8(ink[0] * alpha + f32::from(canvas[o]) * inv);
                                canvas[o + 1] = clamp_u8(ink[1] * alpha + f32::from(canvas[o + 1]) * inv);
                                canvas[o + 2] = clamp_u8(ink[2] * alpha + f32::from(canvas[o + 2]) * inv);
                            }
                        }
                    }
                }
            }
            base_x += step_x as isize;
        }
        base_y += step_y as isize;
        row_num += 1;
    }
}

/// Composes front (and optional back) certificate images onto a crisp 150-DPI A4 sheet (`1240x1754`)
/// at physical 1:1 card ratio with subtle cut frames and optional anti-counterfeit watermark.
pub fn compose_id_card_a4_rgba(
    front: (&[u8], u32, u32),
    back: Option<(&[u8], u32, u32)>,
    kind: IdCardLayoutKind,
    watermark_text: &str,
) -> Result<(Vec<u8>, u32, u32), String> {
    let (f_rgba, fw, fh) = front;
    if fw < 2 || fh < 2 || f_rgba.len() < (fw as usize).saturating_mul(fh as usize).saturating_mul(4) {
        return Err("证件正面图像数据无效".to_string());
    }
    if let Some((b_rgba, bw, bh)) = back {
        if bw < 2 || bh < 2 || b_rgba.len() < (bw as usize).saturating_mul(bh as usize).saturating_mul(4) {
            return Err("证件反面图像数据无效".to_string());
        }
    }

    let page_w = A4_150_DPI_WIDTH_PX;
    let page_h = A4_150_DPI_HEIGHT_PX;
    let mut canvas = vec![255u8; (page_w as usize) * (page_h as usize) * 4];

    let px_per_mm = page_w as f32 / 210.0;
    let (mm_w, mm_h) = kind.card_size_mm();
    let max_slot_w = (page_w - 180) as f32;
    let max_slot_h = if back.is_some() {
        (page_h - 360) as f32 * 0.5
    } else {
        (page_h - 240) as f32
    };

    let mut card_w = (mm_w * px_per_mm).min(max_slot_w);
    let mut card_h = card_w * (mm_h / mm_w.max(1.0));
    if card_h > max_slot_h {
        let ratio = max_slot_h / card_h.max(1.0);
        card_w *= ratio;
        card_h *= ratio;
    }

    let slot_w = (card_w.round() as usize).clamp(64, page_w as usize - 80);
    let slot_h = (card_h.round() as usize).clamp(64, page_h as usize - 80);
    let slot_x = (page_w as usize - slot_w) / 2;

    if let Some((b_rgba, bw, bh)) = back {
        let gap = 140usize;
        let total_h = slot_h * 2 + gap;
        let top1 = (page_h as usize).saturating_sub(total_h) / 2;
        let top2 = top1 + slot_h + gap;
        draw_card_slot(
            &mut canvas,
            page_w as usize,
            page_h as usize,
            f_rgba,
            fw as usize,
            fh as usize,
            slot_x,
            top1,
            slot_w,
            slot_h,
        );
        draw_card_slot(
            &mut canvas,
            page_w as usize,
            page_h as usize,
            b_rgba,
            bw as usize,
            bh as usize,
            slot_x,
            top2,
            slot_w,
            slot_h,
        );
    } else {
        let top = (page_h as usize - slot_h) / 2;
        draw_card_slot(
            &mut canvas,
            page_w as usize,
            page_h as usize,
            f_rgba,
            fw as usize,
            fh as usize,
            slot_x,
            top,
            slot_w,
            slot_h,
        );
    }

    if !watermark_text.trim().is_empty() {
        stamp_a4_slate_watermark(&mut canvas, page_w, page_h, watermark_text);
    }

    Ok((canvas, page_w, page_h))
}

// =============================================================================
// 5. Compact CRC32 + Stored ZIP Archive Writer & XML Escaping
// =============================================================================

fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

struct StoredZipEntry<'a> {
    path: String,
    data: &'a [u8],
}

fn build_stored_zip(entries: &[StoredZipEntry<'_>]) -> Result<Vec<u8>, String> {
    let estimated: usize = entries.iter().map(|e| e.data.len() + e.path.len() + 96).sum();
    let mut body = Vec::with_capacity(estimated + 256);
    let mut central = Vec::with_capacity(entries.len() * 96);

    let dos_time: u16 = 0x0000;
    let dos_date: u16 = 0x5C21; // 2026-01-01
    let utf8_flag: u16 = 0x0800;
    let mut count: u16 = 0;

    for entry in entries {
        let clean_path = entry.path.replace('\\', "/");
        let clean_path = clean_path.trim_start_matches('/');
        if clean_path.is_empty() {
            continue;
        }
        let name_bytes = clean_path.as_bytes();
        let name_len = u16::try_from(name_bytes.len())
            .map_err(|_| "归档条目路径过长".to_string())?;
        let data_len = u32::try_from(entry.data.len())
            .map_err(|_| "单个归档条目超出大小限制".to_string())?;
        let local_offset = u32::try_from(body.len())
            .map_err(|_| "归档总体积超出限制".to_string())?;
        let crc = crc32_ieee(entry.data);

        // Local file header (0x04034b50)
        body.extend_from_slice(&0x0403_4B50u32.to_le_bytes());
        body.extend_from_slice(&20u16.to_le_bytes());
        body.extend_from_slice(&utf8_flag.to_le_bytes());
        body.extend_from_slice(&0u16.to_le_bytes()); // method 0: stored
        body.extend_from_slice(&dos_time.to_le_bytes());
        body.extend_from_slice(&dos_date.to_le_bytes());
        body.extend_from_slice(&crc.to_le_bytes());
        body.extend_from_slice(&data_len.to_le_bytes());
        body.extend_from_slice(&data_len.to_le_bytes());
        body.extend_from_slice(&name_len.to_le_bytes());
        body.extend_from_slice(&0u16.to_le_bytes());
        body.extend_from_slice(name_bytes);
        body.extend_from_slice(entry.data);

        // Central directory header (0x02014b50)
        central.extend_from_slice(&0x0201_4B50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&utf8_flag.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&dos_time.to_le_bytes());
        central.extend_from_slice(&dos_date.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&data_len.to_le_bytes());
        central.extend_from_slice(&data_len.to_le_bytes());
        central.extend_from_slice(&name_len.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u32.to_le_bytes());
        central.extend_from_slice(&local_offset.to_le_bytes());
        central.extend_from_slice(name_bytes);

        count = count
            .checked_add(1)
            .ok_or_else(|| "归档文件数量超出上限".to_string())?;
    }

    let cd_offset = u32::try_from(body.len()).map_err(|_| "归档目录偏移溢出".to_string())?;
    let cd_size = u32::try_from(central.len()).map_err(|_| "归档目录体积溢出".to_string())?;
    body.extend_from_slice(&central);

    // End of central directory record (0x06054b50)
    body.extend_from_slice(&0x0605_4B50u32.to_le_bytes());
    body.extend_from_slice(&0u16.to_le_bytes());
    body.extend_from_slice(&0u16.to_le_bytes());
    body.extend_from_slice(&count.to_le_bytes());
    body.extend_from_slice(&count.to_le_bytes());
    body.extend_from_slice(&cd_size.to_le_bytes());
    body.extend_from_slice(&cd_offset.to_le_bytes());
    body.extend_from_slice(&0u16.to_le_bytes());

    Ok(body)
}

fn escape_xml(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 16);
    for ch in raw.chars() {
        let code = ch as u32;
        if code < 0x20 && ch != '\t' && ch != '\n' && ch != '\r' {
            continue;
        }
        if code == 0xFFFE || code == 0xFFFF {
            continue;
        }
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn validate_jpeg_slice(jpeg: &[u8], page_num: usize) -> Result<(), String> {
    if jpeg.len() < 4 || jpeg[0] != 0xFF || jpeg[1] != 0xD8 {
        return Err(format!("第 {page_num} 页图像不是有效的 JPEG 数据"));
    }
    Ok(())
}

/// Encodes an RGBA8 buffer to JPEG (alpha-composited onto white paper).
pub fn encode_rgba_to_jpeg(
    rgba: &[u8],
    width: u32,
    height: u32,
    quality: u8,
) -> Result<Vec<u8>, String> {
    if width == 0 || height == 0 {
        return Err("图像尺寸无效".to_string());
    }
    let pixels = (width as usize)
        .checked_mul(height as usize)
        .ok_or_else(|| "图像像素数溢出".to_string())?;
    let expected = pixels
        .checked_mul(4)
        .ok_or_else(|| "图像字节数溢出".to_string())?;
    if rgba.len() < expected {
        return Err("图像缓冲区长度不足".to_string());
    }

    let mut rgb = Vec::with_capacity(pixels * 3);
    for px in rgba[..expected].chunks_exact(4) {
        let a = u16::from(px[3]);
        if a == 255 {
            rgb.push(px[0]);
            rgb.push(px[1]);
            rgb.push(px[2]);
        } else {
            let inv = 255 - a;
            rgb.push(((u16::from(px[0]) * a + 255 * inv + 127) / 255) as u8);
            rgb.push(((u16::from(px[1]) * a + 255 * inv + 127) / 255) as u8);
            rgb.push(((u16::from(px[2]) * a + 255 * inv + 127) / 255) as u8);
        }
    }

    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, quality.clamp(40, 98))
        .encode(&rgb, width, height, ExtendedColorType::Rgb8)
        .map_err(|e| format!("JPEG 编码失败: {e}"))?;
    Ok(out)
}

// =============================================================================
// 6. Presentation (.pptx) Archive Builder
// =============================================================================

const PPTX_SLIDE_CX_EMU: i64 = 12_192_000; // 13.333 in (16:9 widescreen)
const PPTX_SLIDE_CY_EMU: i64 = 6_858_000; // 7.5 in

const PPTX_THEME_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="PinShot Theme">
  <a:themeElements>
    <a:clrScheme name="PinShot">
      <a:dk1><a:sysClr val="windowText" lastClr="000000"/></a:dk1>
      <a:lt1><a:sysClr val="window" lastClr="FFFFFF"/></a:lt1>
      <a:dk2><a:srgbClr val="1E293B"/></a:dk2>
      <a:lt2><a:srgbClr val="F8FAFC"/></a:lt2>
      <a:accent1><a:srgbClr val="004CCD"/></a:accent1>
      <a:accent2><a:srgbClr val="0F62FE"/></a:accent2>
      <a:accent3><a:srgbClr val="059669"/></a:accent3>
      <a:accent4><a:srgbClr val="D97706"/></a:accent4>
      <a:accent5><a:srgbClr val="7C3AED"/></a:accent5>
      <a:accent6><a:srgbClr val="DC2626"/></a:accent6>
      <a:hlink><a:srgbClr val="004CCD"/></a:hlink>
      <a:folHlink><a:srgbClr val="4F46E5"/></a:folHlink>
    </a:clrScheme>
    <a:fontScheme name="PinShot">
      <a:majorFont><a:latin typeface="Calibri"/><a:ea typeface="Microsoft YaHei"/><a:cs typeface=""/></a:majorFont>
      <a:minorFont><a:latin typeface="Calibri"/><a:ea typeface="Microsoft YaHei"/><a:cs typeface=""/></a:minorFont>
    </a:fontScheme>
    <a:fmtScheme name="PinShot">
      <a:fillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:fillStyleLst>
      <a:lnStyleLst><a:ln w="9525"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln><a:ln w="25400"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln><a:ln w="38100"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln></a:lnStyleLst>
      <a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst>
      <a:bgFillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:bgFillStyleLst>
    </a:fmtScheme>
  </a:themeElements>
</a:theme>"#;

const PPTX_SLIDE_MASTER_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sldMaster xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
  <p:cSld>
    <p:bg><p:bgPr><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill><a:effectLst/></p:bgPr></p:bg>
    <p:spTree>
      <p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>
      <p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>
    </p:spTree>
  </p:cSld>
  <p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>
  <p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst>
</p:sldMaster>"#;

const PPTX_SLIDE_MASTER_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="../theme/theme1.xml"/>
</Relationships>"#;

const PPTX_SLIDE_LAYOUT_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sldLayout xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" type="blank" preserve="1">
  <p:cSld name="Blank">
    <p:spTree>
      <p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>
      <p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>
    </p:spTree>
  </p:cSld>
  <p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>
</p:sldLayout>"#;

const PPTX_SLIDE_LAYOUT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="../slideMasters/slideMaster1.xml"/>
</Relationships>"#;

/// Builds a standards-compliant `.pptx` presentation archive containing one centered,
/// aspect-ratio-preserving image per slide.
pub fn build_pptx_from_jpegs(
    title: &str,
    slides: &[(&[u8], u32, u32)],
) -> Result<Vec<u8>, String> {
    if slides.is_empty() {
        return Err("导出演示文稿需要至少 1 张页面图像".to_string());
    }
    if slides.len() > MAX_DOC_EXPORT_PAGES {
        return Err(format!("单次最多支持导出 {MAX_DOC_EXPORT_PAGES} 页演示文稿"));
    }
    for (idx, &(jpg, w, h)) in slides.iter().enumerate() {
        if w == 0 || h == 0 {
            return Err(format!("第 {} 页图片尺寸无效", idx + 1));
        }
        validate_jpeg_slice(jpg, idx + 1)?;
    }

    let safe_title = escape_xml(if title.trim().is_empty() {
        "演示文稿"
    } else {
        title.trim()
    });

    let mut content_types = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\n\
  <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\n\
  <Default Extension=\"xml\" ContentType=\"application/xml\"/>\n\
  <Default Extension=\"jpg\" ContentType=\"image/jpeg\"/>\n\
  <Default Extension=\"jpeg\" ContentType=\"image/jpeg\"/>\n\
  <Override PartName=\"/ppt/presentation.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml\"/>\n\
  <Override PartName=\"/ppt/slideMasters/slideMaster1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml\"/>\n\
  <Override PartName=\"/ppt/slideLayouts/slideLayout1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml\"/>\n\
  <Override PartName=\"/ppt/theme/theme1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.theme+xml\"/>\n\
  <Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/>\n\
  <Override PartName=\"/docProps/app.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.extended-properties+xml\"/>\n",
    );
    for idx in 1..=slides.len() {
        let _ = writeln!(
            content_types,
            "  <Override PartName=\"/ppt/slides/slide{idx}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slide+xml\"/>"
        );
    }
    content_types.push_str("</Types>");

    let root_rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n\
  <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"ppt/presentation.xml\"/>\n\
  <Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/>\n\
  <Relationship Id=\"rId3\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties\" Target=\"docProps/app.xml\"/>\n\
</Relationships>";

    let core_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\n\
  <dc:title>{safe_title}</dc:title>\n\
  <dc:creator>PinShot</dc:creator>\n\
</cp:coreProperties>"
    );

    let app_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\">\n\
  <Application>PinShot</Application>\n\
  <Slides>{}</Slides>\n\
</Properties>",
        slides.len()
    );

    let mut pres_xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<p:presentation xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\">\n\
  <p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rIdMaster1\"/></p:sldMasterIdLst>\n\
  <p:sldIdLst>\n",
    );
    let mut pres_rels = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n\
  <Relationship Id=\"rIdMaster1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster\" Target=\"slideMasters/slideMaster1.xml\"/>\n",
    );

    for idx in 1..=slides.len() {
        let sld_id = 255 + idx;
        let _ = writeln!(
            pres_xml,
            "    <p:sldId id=\"{sld_id}\" r:id=\"rIdSlide{idx}\"/>"
        );
        let _ = writeln!(
            pres_rels,
            "  <Relationship Id=\"rIdSlide{idx}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slides/slide{idx}.xml\"/>"
        );
    }
    let _ = writeln!(
        pres_xml,
        "  </p:sldIdLst>\n  <p:sldSz cx=\"{PPTX_SLIDE_CX_EMU}\" cy=\"{PPTX_SLIDE_CY_EMU}\"/>\n  <p:notesSz cx=\"{PPTX_SLIDE_CY_EMU}\" cy=\"9144000\"/>\n</p:presentation>"
    );
    pres_rels.push_str("</Relationships>");

    let mut slide_xmls: Vec<String> = Vec::with_capacity(slides.len());
    let mut slide_rels_xmls: Vec<String> = Vec::with_capacity(slides.len());

    let margin_emu = 180_000.0;
    let avail_w = (PPTX_SLIDE_CX_EMU as f64) - margin_emu * 2.0;
    let avail_h = (PPTX_SLIDE_CY_EMU as f64) - margin_emu * 2.0;

    for (idx, &(_, w, h)) in slides.iter().enumerate() {
        let num = idx + 1;
        let pw = f64::from(w.max(1));
        let ph = f64::from(h.max(1));
        let scale = (avail_w / pw).min(avail_h / ph);
        let cx = ((pw * scale).round() as i64).clamp(914_400, PPTX_SLIDE_CX_EMU);
        let cy = ((ph * scale).round() as i64).clamp(914_400, PPTX_SLIDE_CY_EMU);
        let off_x = (PPTX_SLIDE_CX_EMU - cx) / 2;
        let off_y = (PPTX_SLIDE_CY_EMU - cy) / 2;

        slide_xmls.push(format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<p:sld xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\">\n\
  <p:cSld>\n\
    <p:spTree>\n\
      <p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>\n\
      <p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr>\n\
      <p:pic>\n\
        <p:nvPicPr>\n\
          <p:cNvPr id=\"2\" name=\"SlideImage{num}\"/>\n\
          <p:cNvPicPr><a:picLocks noChangeAspect=\"1\"/></p:cNvPicPr>\n\
          <p:nvPr/>\n\
        </p:nvPicPr>\n\
        <p:blipFill>\n\
          <a:blip r:embed=\"rIdImg1\"/>\n\
          <a:stretch><a:fillRect/></a:stretch>\n\
        </p:blipFill>\n\
        <p:spPr>\n\
          <a:xfrm><a:off x=\"{off_x}\" y=\"{off_y}\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm>\n\
          <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>\n\
        </p:spPr>\n\
      </p:pic>\n\
    </p:spTree>\n\
  </p:cSld>\n\
  <p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>\n\
</p:sld>"
        ));

        slide_rels_xmls.push(format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n\
  <Relationship Id=\"rIdLayout\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout\" Target=\"../slideLayouts/slideLayout1.xml\"/>\n\
  <Relationship Id=\"rIdImg1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"../media/image{num}.jpg\"/>\n\
</Relationships>"
        ));
    }

    let mut entries: Vec<StoredZipEntry<'_>> = Vec::with_capacity(11 + slides.len() * 3);
    entries.push(StoredZipEntry {
        path: "[Content_Types].xml".to_string(),
        data: content_types.as_bytes(),
    });
    entries.push(StoredZipEntry {
        path: "_rels/.rels".to_string(),
        data: root_rels.as_bytes(),
    });
    entries.push(StoredZipEntry {
        path: "docProps/core.xml".to_string(),
        data: core_xml.as_bytes(),
    });
    entries.push(StoredZipEntry {
        path: "docProps/app.xml".to_string(),
        data: app_xml.as_bytes(),
    });
    entries.push(StoredZipEntry {
        path: "ppt/presentation.xml".to_string(),
        data: pres_xml.as_bytes(),
    });
    entries.push(StoredZipEntry {
        path: "ppt/_rels/presentation.xml.rels".to_string(),
        data: pres_rels.as_bytes(),
    });
    entries.push(StoredZipEntry {
        path: "ppt/slideMasters/slideMaster1.xml".to_string(),
        data: PPTX_SLIDE_MASTER_XML.as_bytes(),
    });
    entries.push(StoredZipEntry {
        path: "ppt/slideMasters/_rels/slideMaster1.xml.rels".to_string(),
        data: PPTX_SLIDE_MASTER_RELS.as_bytes(),
    });
    entries.push(StoredZipEntry {
        path: "ppt/slideLayouts/slideLayout1.xml".to_string(),
        data: PPTX_SLIDE_LAYOUT_XML.as_bytes(),
    });
    entries.push(StoredZipEntry {
        path: "ppt/slideLayouts/_rels/slideLayout1.xml.rels".to_string(),
        data: PPTX_SLIDE_LAYOUT_RELS.as_bytes(),
    });
    entries.push(StoredZipEntry {
        path: "ppt/theme/theme1.xml".to_string(),
        data: PPTX_THEME_XML.as_bytes(),
    });

    for (idx, &(jpg, _, _)) in slides.iter().enumerate() {
        let num = idx + 1;
        entries.push(StoredZipEntry {
            path: format!("ppt/slides/slide{num}.xml"),
            data: slide_xmls[idx].as_bytes(),
        });
        entries.push(StoredZipEntry {
            path: format!("ppt/slides/_rels/slide{num}.xml.rels"),
            data: slide_rels_xmls[idx].as_bytes(),
        });
        entries.push(StoredZipEntry {
            path: format!("ppt/media/image{num}.jpg"),
            data: jpg,
        });
    }

    build_stored_zip(&entries)
}

// =============================================================================
// 7. Word Document (.docx) Archive Builder
// =============================================================================

/// Builds a standards-compliant `.docx` archive with optional heading, text paragraphs,
/// and inline A4-fitted scanned page JPEGs.
pub fn build_docx_from_pages(
    title: &str,
    paragraphs: &[String],
    page_jpegs: &[(&[u8], u32, u32)],
) -> Result<Vec<u8>, String> {
    if title.trim().is_empty() && paragraphs.is_empty() && page_jpegs.is_empty() {
        return Err("导出 Word 文档需要至少包含文本或页面图片".to_string());
    }
    if page_jpegs.len() > MAX_DOC_EXPORT_PAGES {
        return Err(format!("单次最多支持嵌入 {MAX_DOC_EXPORT_PAGES} 页图片"));
    }
    for (idx, &(jpg, w, h)) in page_jpegs.iter().enumerate() {
        if w == 0 || h == 0 {
            return Err(format!("第 {} 页图片尺寸无效", idx + 1));
        }
        validate_jpeg_slice(jpg, idx + 1)?;
    }

    let content_types = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\n\
  <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\n\
  <Default Extension=\"xml\" ContentType=\"application/xml\"/>\n\
  <Default Extension=\"jpg\" ContentType=\"image/jpeg\"/>\n\
  <Default Extension=\"jpeg\" ContentType=\"image/jpeg\"/>\n\
  <Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/>\n\
  <Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/>\n\
</Types>";

    let root_rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n\
  <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/>\n\
</Relationships>";

    let mut doc_rels = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n\
  <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/>\n",
    );
    for idx in 1..=page_jpegs.len() {
        let _ = writeln!(
            doc_rels,
            "  <Relationship Id=\"rIdImg{idx}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"media/image{idx}.jpg\"/>"
        );
    }
    doc_rels.push_str("</Relationships>");

    let styles_xml = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<w:styles xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">\n\
  <w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"Calibri\" w:hAnsi=\"Calibri\" w:eastAsia=\"Microsoft YaHei\"/><w:sz w:val=\"22\"/><w:szCs w:val=\"22\"/></w:rPr></w:rPrDefault></w:docDefaults>\n\
  <w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/><w:pPr><w:spacing w:after=\"120\" w:line=\"320\" w:lineRule=\"auto\"/></w:pPr></w:style>\n\
</w:styles>";

    let mut doc_xml = String::with_capacity(4096);
    doc_xml.push_str(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" \
xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" \
xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\">\n\
  <w:body>\n",
    );

    if !title.trim().is_empty() {
        let _ = writeln!(
            doc_xml,
            "    <w:p><w:pPr><w:spacing w:before=\"60\" w:after=\"200\"/></w:pPr><w:r><w:rPr><w:b/><w:sz w:val=\"36\"/><w:szCs w:val=\"36\"/></w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>",
            escape_xml(title.trim())
        );
    }

    for para in paragraphs {
        doc_xml.push_str("    <w:p><w:pPr><w:spacing w:after=\"120\" w:line=\"320\" w:lineRule=\"auto\"/></w:pPr>");
        for (l_idx, seg) in para.replace("\r\n", "\n").split('\n').enumerate() {
            if l_idx > 0 {
                doc_xml.push_str("<w:r><w:br/></w:r>");
            }
            let _ = write!(
                doc_xml,
                "<w:r><w:t xml:space=\"preserve\">{}</w:t></w:r>",
                escape_xml(seg)
            );
        }
        doc_xml.push_str("</w:p>\n");
    }

    let max_emu_w = 5_733_000.0f64;
    let max_emu_h = 8_229_000.0f64;
    for (idx, &(_, raw_w, raw_h)) in page_jpegs.iter().enumerate() {
        let num = idx + 1;
        let pw = f64::from(raw_w.max(1));
        let ph = f64::from(raw_h.max(1));
        let scale = (max_emu_w / pw).min(max_emu_h / ph);
        let cx = ((pw * scale).round() as i64).max(914_400);
        let cy = ((ph * scale).round() as i64).max(914_400);
        let _ = writeln!(
            doc_xml,
            "    <w:p><w:r><w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\">\
<wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:docPr id=\"{num}\" name=\"Page{num}\"/>\
<wp:cNvGraphicFramePr><a:graphicFrameLocks xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" noChangeAspect=\"1\"/></wp:cNvGraphicFramePr>\
<a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\">\
<pic:pic><pic:nvPicPr><pic:cNvPr id=\"{num}\" name=\"image{num}.jpg\"/><pic:cNvPicPr/></pic:nvPicPr>\
<pic:blipFill><a:blip r:embed=\"rIdImg{num}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>\
<pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr>\
</pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"
        );
    }

    doc_xml.push_str(
        "    <w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1134\" w:right=\"1134\" w:bottom=\"1134\" w:left=\"1134\" w:header=\"708\" w:footer=\"708\" w:gutter=\"0\"/></w:sectPr>\n\
  </w:body>\n\
</w:document>",
    );

    let mut entries: Vec<StoredZipEntry<'_>> = Vec::with_capacity(5 + page_jpegs.len());
    entries.push(StoredZipEntry {
        path: "[Content_Types].xml".to_string(),
        data: content_types.as_bytes(),
    });
    entries.push(StoredZipEntry {
        path: "_rels/.rels".to_string(),
        data: root_rels.as_bytes(),
    });
    entries.push(StoredZipEntry {
        path: "word/_rels/document.xml.rels".to_string(),
        data: doc_rels.as_bytes(),
    });
    entries.push(StoredZipEntry {
        path: "word/styles.xml".to_string(),
        data: styles_xml.as_bytes(),
    });
    entries.push(StoredZipEntry {
        path: "word/document.xml".to_string(),
        data: doc_xml.as_bytes(),
    });
    for (idx, &(jpg, _, _)) in page_jpegs.iter().enumerate() {
        entries.push(StoredZipEntry {
            path: format!("word/media/image{}.jpg", idx + 1),
            data: jpg,
        });
    }

    build_stored_zip(&entries)
}

// =============================================================================
// 8. Multi-Page PDF 1.4 Export with Optional Standard Password Encryption
// =============================================================================

const PDF_PASSWORD_PADDING: [u8; 32] = [
    0x28, 0xBF, 0x4E, 0x5E, 0x4E, 0x75, 0x8A, 0x41, 0x64, 0x00, 0x4E, 0x56, 0xFF, 0xFA, 0x01,
    0x08, 0x2E, 0x2E, 0x00, 0xB6, 0xD0, 0x68, 0x3E, 0x80, 0x2F, 0x0C, 0xA9, 0xFE, 0x64, 0x53,
    0x69, 0x7A,
];

fn md5_digest(input: &[u8]) -> [u8; 16] {
    const SHIFTS: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5,
        9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10,
        15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76a_a478, 0xe8c7_b756, 0x2420_70db, 0xc1bd_ceee, 0xf57c_0faf, 0x4787_c62a, 0xa830_4613,
        0xfd46_9501, 0x6980_98d8, 0x8b44_f7af, 0xffff_5bb1, 0x895c_d7be, 0x6b90_1122, 0xfd98_7193,
        0xa679_438e, 0x49b4_0821, 0xf61e_2562, 0xc040_b340, 0x265e_5a51, 0xe9b6_c7aa, 0xd62f_105d,
        0x0244_1453, 0xd8a1_e681, 0xe7d3_fbc8, 0x21e1_cde6, 0xc337_07d6, 0xf4d5_0d87, 0x455a_14ed,
        0xa9e3_e905, 0xfcef_a3f8, 0x676f_02d9, 0x8d2a_4c8a, 0xfffa_3942, 0x8771_f681, 0x6d9d_6122,
        0xfde5_380c, 0xa4be_ea44, 0x4bde_cfa9, 0xf6bb_4b60, 0xbebf_bc70, 0x289b_7ec6, 0xeaa1_27fa,
        0xd4ef_3085, 0x0488_1d05, 0xd9d4_d039, 0xe6db_99e5, 0x1fa2_7cf8, 0xc4ac_5665, 0xf429_2244,
        0x432a_ff97, 0xab94_23a7, 0xfc93_a039, 0x655b_59c3, 0x8f0c_cc92, 0xffef_f47d, 0x8584_5dd1,
        0x6fa8_7e4f, 0xfe2c_e6e0, 0xa301_4314, 0x4e08_11a1, 0xf753_7e82, 0xbd3a_f235, 0x2ad7_d2bb,
        0xeb86_d391,
    ];

    let bit_len = (input.len() as u64).wrapping_mul(8);
    let mut msg = input.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());

    let mut a0: u32 = 0x6745_2301;
    let mut b0: u32 = 0xefcd_ab89;
    let mut c0: u32 = 0x98ba_dcfe;
    let mut d0: u32 = 0x1032_5476;

    for chunk in msg.chunks_exact(64) {
        let mut m = [0u32; 16];
        for (idx, word) in chunk.chunks_exact(4).enumerate() {
            m[idx] = u32::from_le_bytes([word[0], word[1], word[2], word[3]]);
        }
        let mut a = a0;
        let mut b = b0;
        let mut c = c0;
        let mut d = d0;
        for (i, (&k_val, &shift)) in K.iter().zip(SHIFTS.iter()).enumerate() {
            let (f, g) = match i {
                0..=15 => ((b & c) | (!b & d), i),
                16..=31 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let temp = d;
            d = c;
            c = b;
            let sum = a.wrapping_add(f).wrapping_add(k_val).wrapping_add(m[g]);
            b = b.wrapping_add(sum.rotate_left(shift));
            a = temp;
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }

    let mut out = [0u8; 16];
    out[0..4].copy_from_slice(&a0.to_le_bytes());
    out[4..8].copy_from_slice(&b0.to_le_bytes());
    out[8..12].copy_from_slice(&c0.to_le_bytes());
    out[12..16].copy_from_slice(&d0.to_le_bytes());
    out
}

fn stream_cipher_transform(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut s = [0u8; 256];
    for (idx, slot) in s.iter_mut().enumerate() {
        *slot = idx as u8;
    }
    let key_len = key.len().max(1);
    let mut j = 0u8;
    for i in 0..256 {
        j = j.wrapping_add(s[i]).wrapping_add(key[i % key_len]);
        s.swap(i, usize::from(j));
    }
    let mut out = Vec::with_capacity(data.len());
    let mut i = 0u8;
    let mut k = 0u8;
    for &byte in data {
        i = i.wrapping_add(1);
        k = k.wrapping_add(s[usize::from(i)]);
        s.swap(usize::from(i), usize::from(k));
        let ks = s[usize::from(s[usize::from(i)].wrapping_add(s[usize::from(k)]))];
        out.push(byte ^ ks);
    }
    out
}

fn pad_pdf_password(pwd: &[u8]) -> [u8; 32] {
    let mut out = [0u8; 32];
    let take = pwd.len().min(32);
    out[..take].copy_from_slice(&pwd[..take]);
    if take < 32 {
        out[take..].copy_from_slice(&PDF_PASSWORD_PADDING[..(32 - take)]);
    }
    out
}

fn hex_upper(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        let _ = write!(s, "{b:02X}");
    }
    s
}

struct PdfStandardSecurity {
    file_id: [u8; 16],
    file_key: [u8; 16],
    o_entry: [u8; 32],
    u_entry: [u8; 32],
    permissions: i32,
}

impl PdfStandardSecurity {
    fn derive_rev3_128(user_password: &str, file_id: [u8; 16]) -> Self {
        let permissions: i32 = -4; // Allow printing & copying after password unlock
        let user_padded = pad_pdf_password(user_password.as_bytes());
        let owner_padded = user_padded;

        // Algorithm 3.3: compute /O (32 bytes)
        let mut o_hash = md5_digest(&owner_padded);
        for _ in 0..50 {
            o_hash = md5_digest(&o_hash);
        }
        let mut o_val = stream_cipher_transform(&o_hash, &user_padded);
        for round in 1u8..=19 {
            let mut rkey = [0u8; 16];
            for (dst, &src) in rkey.iter_mut().zip(o_hash.iter()) {
                *dst = src ^ round;
            }
            o_val = stream_cipher_transform(&rkey, &o_val);
        }
        let mut o_entry = [0u8; 32];
        o_entry.copy_from_slice(&o_val[..32]);

        // Algorithm 3.2: compute 16-byte file encryption key
        let mut key_buf = Vec::with_capacity(32 + 32 + 4 + 16);
        key_buf.extend_from_slice(&user_padded);
        key_buf.extend_from_slice(&o_entry);
        key_buf.extend_from_slice(&permissions.to_le_bytes());
        key_buf.extend_from_slice(&file_id);
        let mut file_key = md5_digest(&key_buf);
        for _ in 0..50 {
            file_key = md5_digest(&file_key);
        }

        // Algorithm 3.5: compute /U (32 bytes)
        let mut u_seed = Vec::with_capacity(48);
        u_seed.extend_from_slice(&PDF_PASSWORD_PADDING);
        u_seed.extend_from_slice(&file_id);
        let u_hash = md5_digest(&u_seed);
        let mut u_enc = stream_cipher_transform(&file_key, &u_hash);
        for round in 1u8..=19 {
            let mut rkey = [0u8; 16];
            for (dst, &src) in rkey.iter_mut().zip(file_key.iter()) {
                *dst = src ^ round;
            }
            u_enc = stream_cipher_transform(&rkey, &u_enc);
        }
        let mut u_entry = [0u8; 32];
        u_entry[..16].copy_from_slice(&u_enc[..16]);
        u_entry[16..].copy_from_slice(&PDF_PASSWORD_PADDING[..16]);

        Self {
            file_id,
            file_key,
            o_entry,
            u_entry,
            permissions,
        }
    }

    fn encrypt_object_stream(&self, obj_num: usize, raw: &[u8]) -> Vec<u8> {
        let mut seed = [0u8; 21];
        seed[..16].copy_from_slice(&self.file_key);
        seed[16] = (obj_num & 0xFF) as u8;
        seed[17] = ((obj_num >> 8) & 0xFF) as u8;
        seed[18] = ((obj_num >> 16) & 0xFF) as u8;
        seed[19] = 0;
        seed[20] = 0;
        let obj_key = md5_digest(&seed);
        stream_cipher_transform(&obj_key, raw)
    }
}

/// Builds a multi-page PDF 1.4 document from JPEG page streams (`(jpeg_bytes, width, height)`).
/// When `user_password` is `Some` and non-empty, applies PDF 1.4 Standard 128-bit password encryption
/// (`/Filter /Standard /V 2 /R 3 /Length 128`) so any compliant PDF viewer prompts for the password.
pub fn build_pdf_from_jpegs(
    pages: &[(&[u8], u32, u32)],
    user_password: Option<&str>,
) -> Result<Vec<u8>, String> {
    if pages.is_empty() {
        return Err("导出 PDF 需要至少 1 页图像".to_string());
    }
    if pages.len() > MAX_DOC_EXPORT_PAGES {
        return Err(format!("单次最多支持导出 {MAX_DOC_EXPORT_PAGES} 页 PDF"));
    }

    let mut id_seed = Vec::with_capacity(64);
    id_seed.extend_from_slice(b"PinShotDocPDF14:");
    id_seed.extend_from_slice(&(pages.len() as u32).to_le_bytes());

    let mut est_bytes = 2048usize;
    for (idx, &(jpg, w, h)) in pages.iter().enumerate() {
        if w == 0 || h == 0 {
            return Err(format!("第 {} 页图片尺寸无效", idx + 1));
        }
        validate_jpeg_slice(jpg, idx + 1)?;
        est_bytes = est_bytes.saturating_add(jpg.len() + 512);
        if idx == 0 {
            let take = jpg.len().min(32);
            id_seed.extend_from_slice(&jpg[..take]);
        }
        id_seed.extend_from_slice(&w.to_le_bytes());
        id_seed.extend_from_slice(&h.to_le_bytes());
    }
    let file_id = md5_digest(&id_seed);

    let security = user_password
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|pwd| PdfStandardSecurity::derive_rev3_128(pwd, file_id));

    let base_objects = 2 + pages.len() * 3;
    let encrypt_obj_id = security.as_ref().map(|_| base_objects + 1);
    let total_objects = encrypt_obj_id.unwrap_or(base_objects);

    let mut offsets = vec![0usize; total_objects + 1];
    let mut out = Vec::with_capacity(est_bytes);

    out.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");

    // 1: Catalog
    offsets[1] = out.len();
    out.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");

    // 2: Pages tree
    offsets[2] = out.len();
    let _ = write!(out, "2 0 obj\n<< /Type /Pages /Kids [");
    for idx in 0..pages.len() {
        let page_id = 3 + idx * 3;
        if idx > 0 {
            out.push(b' ');
        }
        let _ = write!(out, "{page_id} 0 R");
    }
    let _ = writeln!(out, "] /Count {} >>\nendobj", pages.len());

    // Fit each page onto A4 portrait (595.28 x 841.89 pt) with clean margins
    const A4_W_PT: f64 = 595.28;
    const A4_H_PT: f64 = 841.89;
    const MARGIN_PT: f64 = 20.0;

    for (idx, &(jpg, w, h)) in pages.iter().enumerate() {
        let page_id = 3 + idx * 3;
        let img_id = page_id + 1;
        let content_id = page_id + 2;

        let avail_w = A4_W_PT - MARGIN_PT * 2.0;
        let avail_h = A4_H_PT - MARGIN_PT * 2.0;
        let scale = (avail_w / f64::from(w)).min(avail_h / f64::from(h));
        let draw_w = (f64::from(w) * scale).max(1.0);
        let draw_h = (f64::from(h) * scale).max(1.0);
        let draw_x = (A4_W_PT - draw_w) * 0.5;
        let draw_y = (A4_H_PT - draw_h) * 0.5;

        offsets[page_id] = out.len();
        let _ = write!(
            out,
            "{page_id} 0 obj\n\
<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {A4_W_PT:.2} {A4_H_PT:.2}] \
/Resources << /XObject << /Im0 {img_id} 0 R >> /ProcSet [/PDF /ImageC] >> \
/Contents {content_id} 0 R >>\n\
endobj\n"
        );

        let img_stream_bytes: Vec<u8>;
        let img_payload: &[u8] = if let Some(ref sec) = security {
            img_stream_bytes = sec.encrypt_object_stream(img_id, jpg);
            &img_stream_bytes
        } else {
            jpg
        };

        offsets[img_id] = out.len();
        let _ = write!(
            out,
            "{img_id} 0 obj\n\
<< /Type /XObject /Subtype /Image /Width {w} /Height {h} \
/ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\n\
stream\n",
            img_payload.len()
        );
        out.extend_from_slice(img_payload);
        out.extend_from_slice(b"\nendstream\nendobj\n");

        let raw_content = format!(
            "q\n{draw_w:.2} 0 0 {draw_h:.2} {draw_x:.2} {draw_y:.2} cm\n/Im0 Do\nQ\n"
        );
        let enc_content_bytes: Vec<u8>;
        let content_payload: &[u8] = if let Some(ref sec) = security {
            enc_content_bytes = sec.encrypt_object_stream(content_id, raw_content.as_bytes());
            &enc_content_bytes
        } else {
            raw_content.as_bytes()
        };

        offsets[content_id] = out.len();
        let _ = write!(
            out,
            "{content_id} 0 obj\n<< /Length {} >>\nstream\n",
            content_payload.len()
        );
        out.extend_from_slice(content_payload);
        out.extend_from_slice(b"\nendstream\nendobj\n");
    }

    if let (Some(enc_id), Some(ref sec)) = (encrypt_obj_id, &security) {
        offsets[enc_id] = out.len();
        let _ = write!(
            out,
            "{enc_id} 0 obj\n\
<< /Filter /Standard /V 2 /R 3 /Length 128 /P {} /O <{}> /U <{}> >>\n\
endobj\n",
            sec.permissions,
            hex_upper(&sec.o_entry),
            hex_upper(&sec.u_entry)
        );
    }

    let xref_offset = out.len();
    let _ = writeln!(out, "xref\n0 {}", total_objects + 1);
    out.extend_from_slice(b"0000000000 65535 f \n");
    for &offset in offsets.iter().skip(1) {
        let _ = writeln!(out, "{offset:010} 00000 n ");
    }

    let id_hex = hex_upper(&file_id);
    if let Some(enc_id) = encrypt_obj_id {
        let _ = write!(
            out,
            "trailer\n<< /Size {} /Root 1 0 R /Encrypt {enc_id} 0 R /ID [<{id_hex}> <{id_hex}>] >>\n\
startxref\n{xref_offset}\n%%EOF\n",
            total_objects + 1
        );
    } else {
        let _ = write!(
            out,
            "trailer\n<< /Size {} /Root 1 0 R /ID [<{id_hex}> <{id_hex}>] >>\n\
startxref\n{xref_offset}\n%%EOF\n",
            total_objects + 1
        );
    }

    Ok(out)
}

// =============================================================================
// Unit Tests
// =============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn make_rgba(width: u32, height: u32, color: [u8; 4]) -> Vec<u8> {
        let mut buf = vec![0u8; (width as usize) * (height as usize) * 4];
        for px in buf.chunks_exact_mut(4) {
            px.copy_from_slice(&color);
        }
        buf
    }

    fn fill_rect(rgba: &mut [u8], width: u32, x0: u32, y0: u32, x1: u32, y1: u32, color: [u8; 4]) {
        for y in y0..y1 {
            for x in x0..x1 {
                let o = ((y as usize) * (width as usize) + (x as usize)) * 4;
                rgba[o..o + 4].copy_from_slice(&color);
            }
        }
    }

    fn sample_jpeg() -> Vec<u8> {
        let img = make_rgba(40, 30, [235, 240, 248, 255]);
        encode_rgba_to_jpeg(&img, 40, 30, 85).expect("encode sample jpeg")
    }

    #[test]
    fn crc32_md5_and_stream_cipher_match_standard_vectors() {
        assert_eq!(crc32_ieee(b"123456789"), 0xCBF4_3926);
        assert_eq!(
            hex_upper(&md5_digest(b"")).to_ascii_lowercase(),
            "d41d8cd98f00b204e9800998ecf8427e"
        );
        assert_eq!(
            hex_upper(&md5_digest(b"abc")).to_ascii_lowercase(),
            "900150983cd24fb0d6963f7d28e17f72"
        );
        assert_eq!(
            hex_upper(&md5_digest(b"message digest")).to_ascii_lowercase(),
            "f96b697d7cb7938d525a2f31aaf161d0"
        );
        let cipher = stream_cipher_transform(b"Key", b"Plaintext");
        assert_eq!(cipher, vec![0xBB, 0xF3, 0x16, 0xE8, 0xD9, 0x40, 0xAF, 0x0A, 0xD3]);
    }

    #[test]
    fn detect_document_quad_locates_bright_sheet_on_dark_desk() {
        let (w, h) = (120u32, 160u32);
        let mut rgba = make_rgba(w, h, [28, 34, 46, 255]);
        fill_rect(&mut rgba, w, 24, 24, 96, 136, [244, 242, 238, 255]);

        let quad = detect_document_quad_rgba(&rgba, w, h);
        assert!((quad.tl.x - 0.20).abs() < 0.06, "tl.x={}", quad.tl.x);
        assert!((quad.tl.y - 0.15).abs() < 0.06, "tl.y={}", quad.tl.y);
        assert!((quad.br.x - 0.80).abs() < 0.06, "br.x={}", quad.br.x);
        assert!((quad.br.y - 0.85).abs() < 0.06, "br.y={}", quad.br.y);

        let flat = make_rgba(48, 48, [180, 180, 180, 255]);
        assert_eq!(detect_document_quad_rgba(&flat, 48, 48), DocQuad::full());
    }

    #[test]
    fn perspective_warp_extracts_inner_document_cleanly() {
        let (w, h) = (100u32, 100u32);
        let mut rgba = make_rgba(w, h, [20, 20, 20, 255]);
        fill_rect(&mut rgba, w, 20, 20, 80, 80, [242, 244, 248, 255]);
        fill_rect(&mut rgba, w, 20, 20, 50, 50, [235, 60, 45, 255]);

        let quad = DocQuad {
            tl: DocPoint { x: 0.20, y: 0.20 },
            tr: DocPoint { x: 0.79, y: 0.20 },
            br: DocPoint { x: 0.79, y: 0.79 },
            bl: DocPoint { x: 0.20, y: 0.79 },
        };
        let (warped, ow, oh) = perspective_warp_rgba(&rgba, w, h, &quad).expect("warp ok");
        assert!(ow <= MAX_DOC_WARP_EDGE_PX && oh <= MAX_DOC_WARP_EDGE_PX);
        assert!(ow >= 50 && oh >= 50);
        // Top-left quadrant should contain the red region
        let tl_off = ((4 * ow + 4) * 4) as usize;
        assert!(warped[tl_off] > 200);
        assert!(warped[tl_off + 2] < 80);
        // Bottom-right quadrant should contain bright white sheet
        let br_off = (((oh - 5) * ow + (ow - 5)) * 4) as usize;
        assert!(warped[br_off] > 220);
        assert!(warped[br_off + 2] > 220);
    }

    #[test]
    fn erase_blue_red_ink_and_handwriting_preserve_black_printed_text() {
        let (w, h) = (64u32, 64u32);
        let mut base = make_rgba(w, h, [238, 236, 230, 255]);
        // Black printed text block
        fill_rect(&mut base, w, 6, 8, 16, 18, [22, 22, 22, 255]);
        // Blue pen handwritten block
        fill_rect(&mut base, w, 22, 8, 32, 18, [24, 68, 218, 255]);
        // Red pen grading mark
        fill_rect(&mut base, w, 38, 8, 48, 18, [220, 36, 42, 255]);
        // Gray pencil stroke block
        fill_rect(&mut base, w, 22, 28, 32, 38, [166, 166, 166, 255]);

        let black_off = ((12 * w + 10) * 4) as usize;
        let blue_off = ((12 * w + 26) * 4) as usize;
        let red_off = ((12 * w + 42) * 4) as usize;
        let pencil_off = ((32 * w + 26) * 4) as usize;

        let mut blue_red = base.clone();
        apply_doc_scan_filter_rgba(&mut blue_red, w, h, DocScanFilter::EraseBlueRedInk);
        assert!(blue_red[blue_off] >= 245 && blue_red[blue_off + 1] >= 245 && blue_red[blue_off + 2] >= 245);
        assert!(blue_red[red_off] >= 245 && blue_red[red_off + 1] >= 245 && blue_red[red_off + 2] >= 245);
        assert!(blue_red[black_off] < 50, "black text must remain dark");

        let mut full_erase = base.clone();
        apply_doc_scan_filter_rgba(&mut full_erase, w, h, DocScanFilter::EraseHandwriting);
        assert!(full_erase[blue_off] >= 245);
        assert!(full_erase[red_off] >= 245);
        assert!(full_erase[pencil_off] >= 245, "gray pencil must be lifted to white");
        assert!(full_erase[black_off] < 50, "printed black text must remain dark");
    }

    #[test]
    fn compose_id_card_a4_produces_standard_150dpi_sheet() {
        let front = make_rgba(120, 80, [40, 120, 210, 255]);
        let back = make_rgba(120, 80, [210, 120, 40, 255]);
        let (sheet, w, h) = compose_id_card_a4_rgba(
            (&front, 120, 80),
            Some((&back, 120, 80)),
            IdCardLayoutKind::IdCard,
            "ONLY FOR VERIFICATION",
        )
        .expect("compose A4 ok");
        assert_eq!(w, A4_150_DPI_WIDTH_PX);
        assert_eq!(h, A4_150_DPI_HEIGHT_PX);
        assert_eq!(sheet.len(), (w as usize) * (h as usize) * 4);
        // Top corner margin remains crisp white paper
        assert_eq!(&sheet[0..4], &[255, 255, 255, 255]);
    }

    #[test]
    fn build_pptx_and_docx_produce_valid_zip_archives() {
        let jpg = sample_jpeg();
        let pptx = build_pptx_from_jpegs("测试演示 <2026> & 汇总", &[(&jpg, 1280, 720), (&jpg, 800, 1200)])
            .expect("pptx ok");
        assert!(pptx.starts_with(b"PK\x03\x04"), "pptx must start with ZIP header");
        let pptx_lossy = String::from_utf8_lossy(&pptx);
        assert!(pptx_lossy.contains("[Content_Types].xml"));
        assert!(pptx_lossy.contains("ppt/presentation.xml"));
        assert!(pptx_lossy.contains("ppt/slides/slide1.xml"));
        assert!(pptx_lossy.contains("ppt/slides/slide2.xml"));
        assert!(pptx_lossy.contains("ppt/media/image1.jpg"));
        assert!(pptx_lossy.contains("测试演示 &lt;2026&gt; &amp; 汇总"));

        let docx = build_docx_from_pages(
            "扫描归档 <报告>",
            &["第一段正文内容 & 汇总".to_string()],
            &[(&jpg, 1200, 1600)],
        )
        .expect("docx ok");
        assert!(docx.starts_with(b"PK\x03\x04"), "docx must start with ZIP header");
        let docx_lossy = String::from_utf8_lossy(&docx);
        assert!(docx_lossy.contains("word/document.xml"));
        assert!(docx_lossy.contains("word/media/image1.jpg"));
        assert!(docx_lossy.contains("第一段正文内容 &amp; 汇总"));
    }

    #[test]
    fn build_pdf_supports_unencrypted_and_password_encrypted_modes() {
        let jpg = sample_jpeg();
        let plain = build_pdf_from_jpegs(&[(&jpg, 800, 600)], None).expect("plain pdf");
        assert!(plain.starts_with(b"%PDF-1.4\n"));
        assert!(plain.ends_with(b"%%EOF\n"));
        let plain_str = String::from_utf8_lossy(&plain);
        assert!(!plain_str.contains("/Encrypt"));
        assert!(plain_str.contains("/Filter /DCTDecode"));

        let locked = build_pdf_from_jpegs(&[(&jpg, 800, 600)], Some("Pass@2026")).expect("encrypted pdf");
        assert!(locked.starts_with(b"%PDF-1.4\n"));
        assert!(locked.ends_with(b"%%EOF\n"));
        let locked_str = String::from_utf8_lossy(&locked);
        assert!(locked_str.contains("/Encrypt"));
        assert!(locked_str.contains("/Filter /Standard /V 2 /R 3 /Length 128"));
        assert!(locked_str.contains("/O <"));
        assert!(locked_str.contains("/U <"));
        // Verify raw unencrypted JPEG header bytes are not exposed in encrypted image stream
        assert!(
            !locked.windows(jpg.len()).any(|w| w == jpg.as_slice()),
            "encrypted PDF image stream must be transformed"
        );
    }
}
