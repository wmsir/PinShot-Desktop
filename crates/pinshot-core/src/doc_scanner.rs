//! Cross-platform document scanning, handwriting erasure, A4 ID layout,
//! office document packaging (`.pptx`, `.docx`), and password-protected PDF 1.4 export.

use image::codecs::jpeg::JpegEncoder;
use image::ExtendedColorType;
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
use std::io::Write as _;

#[path = "doc_pro_suite.rs"]
pub mod doc_pro_suite;
pub use doc_pro_suite::*;

#[path = "doc_ultimate_suite.rs"]
pub mod doc_ultimate_suite;
pub use doc_ultimate_suite::*;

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
    RemoveScreenMoire,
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

pub(crate) fn clamp01_f32(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

pub(crate) fn clamp_u8(v: f32) -> u8 {
    if !v.is_finite() || v <= 0.0 {
        0
    } else if v >= 255.0 {
        255
    } else {
        v.round() as u8
    }
}

pub(crate) fn clamp_u8_f64(v: f64) -> u8 {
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
    let enqueue_bg = |idx: usize, is_bg: &mut [bool], queue: &mut Vec<usize>| {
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

pub(crate) fn bilinear_sample_rgba(rgba: &[u8], width: usize, height: usize, sx: f64, sy: f64) -> [u8; 4] {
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

pub(crate) struct LocalPaperBg {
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
    pub(crate) fn estimate(rgba: &[u8], width: usize, height: usize) -> Self {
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

    pub(crate) fn sample_rgb(&self, x: usize, y: usize) -> (f32, f32, f32, f32) {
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
            for px in rgba[..total * 4].as_chunks::<4>().0 {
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
                .as_chunks::<4>()
                .0
                .iter()
                .zip(balanced.as_chunks_mut::<4>().0.iter_mut())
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

        DocScanFilter::RemoveScreenMoire => {
            remove_screen_moire_rgba(rgba, width, height);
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
        let shift = if row_num.is_multiple_of(2) {
            0
        } else {
            (step_x / 2) as isize
        };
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

pub(crate) struct StoredZipEntry<'a> {
    pub(crate) path: String,
    pub(crate) data: &'a [u8],
}

pub(crate) fn build_stored_zip(entries: &[StoredZipEntry<'_>]) -> Result<Vec<u8>, String> {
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

pub(crate) fn escape_xml(raw: &str) -> String {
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
    for px in rgba[..expected].as_chunks::<4>().0 {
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
    JpegEncoder::new_with_quality(&mut out, quality.clamp(25, 98))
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

pub(crate) fn md5_digest(input: &[u8]) -> [u8; 16] {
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

    for chunk in msg.as_chunks::<64>().0 {
        let mut m = [0u32; 16];
        for (idx, word) in chunk.as_chunks::<4>().0.iter().enumerate() {
            m[idx] = u32::from_le_bytes(*word);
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
// 9. Hash Helpers (MD5 / SHA-1) & OCR Structured Post-Processing + .xlsx Builder
// =============================================================================

/// Computes lowercase hex MD5 digest (used for cloud chunk hashing and PDF IDs).
pub fn md5_hex_bytes(data: &[u8]) -> String {
    let digest = md5_digest(data);
    let mut s = String::with_capacity(32);
    for b in digest {
        let _ = write!(s, "{b:02x}");
    }
    s
}

/// Computes lowercase hex SHA-1 digest (RFC 3174, used for cloud file integrity).
pub fn sha1_hex_bytes(data: &[u8]) -> String {
    let mut h0: u32 = 0x6745_2301;
    let mut h1: u32 = 0xEFCD_AB89;
    let mut h2: u32 = 0x98BA_DCFE;
    let mut h3: u32 = 0x1032_5476;
    let mut h4: u32 = 0xC3D2_E1F0;

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 80];
        for (idx, word) in chunk.as_chunks::<4>().0.iter().enumerate() {
            w[idx] = u32::from_be_bytes(*word);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }

        let mut a = h0;
        let mut b = h1;
        let mut c = h2;
        let mut d = h3;
        let mut e = h4;

        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A82_7999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1u32),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                _ => (b ^ c ^ d, 0xCA62_C1D6),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }

        h0 = h0.wrapping_add(a);
        h1 = h1.wrapping_add(b);
        h2 = h2.wrapping_add(c);
        h3 = h3.wrapping_add(d);
        h4 = h4.wrapping_add(e);
    }

    let mut out = String::with_capacity(40);
    for word in [h0, h1, h2, h3, h4] {
        let _ = write!(out, "{word:08x}");
    }
    out
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct DocOcrLineBox {
    pub text: String,
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct DocMergedCellRange {
    pub start_row: usize,
    pub start_col: usize,
    pub row_span: usize,
    pub col_span: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct DocRecognizedTable {
    pub rows: Vec<Vec<String>>,
    pub column_count: usize,
    #[serde(default)]
    pub merged_cells: Vec<DocMergedCellRange>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct DocStructuredField {
    pub id: String,
    pub label: String,
    pub value: String,
    pub category: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct DocOcrStructuredResult {
    pub raw_text: String,
    pub formatted_text: String,
    pub lines: Vec<DocOcrLineBox>,
    pub table: Option<DocRecognizedTable>,
    pub extracted_fields: Vec<DocStructuredField>,
    pub char_count: usize,
}

fn is_doc_cjk_char(ch: char) -> bool {
    let v = ch as u32;
    (0x4E00..=0x9FFF).contains(&v)
        || (0x3400..=0x4DBF).contains(&v)
        || (0x3000..=0x303F).contains(&v)
        || (0xFF00..=0xFFEF).contains(&v)
}

fn is_doc_han_char(ch: char) -> bool {
    let v = ch as u32;
    (0x4E00..=0x9FFF).contains(&v) || (0x3400..=0x4DBF).contains(&v)
}

fn looks_like_list_or_heading(text: &str) -> bool {
    let t = text.trim();
    if t.is_empty() {
        return false;
    }
    if t.starts_with("- ") || t.starts_with('•') || t.starts_with('·') || t.starts_with('#') {
        return true;
    }
    let chars: Vec<char> = t.chars().collect();
    if chars.len() >= 3
        && (chars[0] == '（' || chars[0] == '(')
        && chars[1].is_ascii_digit()
        && (chars.get(2) == Some(&'）')
            || chars.get(2) == Some(&')')
            || (chars.get(2).is_some_and(char::is_ascii_digit)
                && matches!(chars.get(3), Some('）') | Some(')'))))
    {
        return true;
    }
    if chars.first() == Some(&'第') {
        for &c in chars.iter().skip(1).take(6) {
            if matches!(c, '章' | '节' | '条' | '款' | '项') {
                return true;
            }
        }
    }
    let mut idx = 0usize;
    while idx < chars.len() && idx < 2 && chars[idx].is_ascii_digit() {
        idx += 1;
    }
    if idx > 0 && matches!(chars.get(idx), Some('.') | Some('、') | Some(')') | Some('）')) {
        return true;
    }
    let mut cn_idx = 0usize;
    while cn_idx < chars.len()
        && cn_idx < 4
        && "一二三四五六七八九十".contains(chars[cn_idx])
    {
        cn_idx += 1;
    }
    cn_idx > 0 && matches!(chars.get(cn_idx), Some('、') | Some('.'))
}

fn group_ocr_boxes_into_visual_rows(boxes: &[DocOcrLineBox]) -> Vec<Vec<DocOcrLineBox>> {
    let mut sorted: Vec<DocOcrLineBox> = boxes
        .iter()
        .filter(|b| !b.text.trim().is_empty())
        .cloned()
        .collect();
    sorted.sort_by(|a, b| {
        let ay = f64::from(a.top + a.bottom) * 0.5;
        let by = f64::from(b.top + b.bottom) * 0.5;
        if (ay - by).abs() < 1e-6 {
            a.left.total_cmp(&b.left)
        } else {
            ay.total_cmp(&by)
        }
    });

    struct RowCluster {
        avg_y: f64,
        avg_h: f64,
        items: Vec<DocOcrLineBox>,
    }

    let mut clusters: Vec<RowCluster> = Vec::new();
    for b in sorted {
        let h = f64::from(b.bottom - b.top).max(0.002);
        let cy = f64::from(b.top + b.bottom) * 0.5;
        let mut best_idx: Option<usize> = None;
        let mut best_dist = f64::MAX;
        for (idx, cl) in clusters.iter().enumerate() {
            let d = (cy - cl.avg_y).abs();
            if d < best_dist {
                best_dist = d;
                best_idx = Some(idx);
            }
        }
        if let Some(idx) = best_idx {
            let tol = (clusters[idx].avg_h.min(h) * 0.58).max(0.006);
            if best_dist <= tol {
                let n = clusters[idx].items.len() as f64;
                clusters[idx].avg_y = (clusters[idx].avg_y * n + cy) / (n + 1.0);
                clusters[idx].avg_h = (clusters[idx].avg_h * n + h) / (n + 1.0);
                clusters[idx].items.push(b);
                continue;
            }
        }
        clusters.push(RowCluster {
            avg_y: cy,
            avg_h: h,
            items: vec![b],
        });
    }

    clusters.sort_by(|a, b| a.avg_y.total_cmp(&b.avg_y));
    clusters
        .into_iter()
        .map(|mut cl| {
            cl.items.sort_by(|a, b| a.left.total_cmp(&b.left));
            cl.items
        })
        .collect()
}

/// Reconstructs natural reading paragraphs from normalized OCR line boxes.
pub fn reconstruct_paragraphs(lines: &[DocOcrLineBox]) -> String {
    let rows = group_ocr_boxes_into_visual_rows(lines);
    if rows.is_empty() {
        return String::new();
    }

    struct MergedLine {
        text: String,
        left: f64,
        top: f64,
        right: f64,
        bottom: f64,
    }
    impl MergedLine {
        fn height(&self) -> f64 {
            (self.bottom - self.top).max(0.001)
        }
    }

    let mut merged: Vec<MergedLine> = Vec::with_capacity(rows.len());
    for row in rows {
        let mut line_text = String::new();
        let mut prev_box: Option<&DocOcrLineBox> = None;
        let mut min_l = f64::MAX;
        let mut min_t = f64::MAX;
        let mut max_r = f64::MIN;
        let mut max_b = f64::MIN;
        for b in &row {
            let piece = b.text.trim();
            if piece.is_empty() {
                continue;
            }
            if let Some(prev) = prev_box {
                if let (Some(last_ch), Some(first_ch)) =
                    (line_text.chars().last(), piece.chars().next())
                {
                    let avg_h =
                        f64::from((prev.bottom - prev.top) + (b.bottom - b.top)).max(0.002) * 0.5;
                    let gap = f64::from(b.left - prev.right);
                    if !(is_doc_cjk_char(last_ch) && is_doc_cjk_char(first_ch) && gap < avg_h * 0.65)
                    {
                        line_text.push(' ');
                    }
                }
            }
            line_text.push_str(piece);
            prev_box = Some(b);
            min_l = min_l.min(f64::from(b.left));
            min_t = min_t.min(f64::from(b.top));
            max_r = max_r.max(f64::from(b.right));
            max_b = max_b.max(f64::from(b.bottom));
        }
        if !line_text.is_empty() {
            merged.push(MergedLine {
                text: line_text,
                left: min_l,
                top: min_t,
                right: max_r,
                bottom: max_b,
            });
        }
    }

    if merged.is_empty() {
        return String::new();
    }
    if merged.len() == 1 {
        return merged[0].text.clone();
    }

    let mut heights: Vec<f64> = merged.iter().map(MergedLine::height).collect();
    heights.sort_by(f64::total_cmp);
    let median_h = heights[heights.len() / 2];

    let mut gaps: Vec<f64> = Vec::new();
    for pair in merged.windows(2) {
        let g = pair[1].top - pair[0].bottom;
        if g >= 0.0 {
            gaps.push(g);
        }
    }
    gaps.sort_by(f64::total_cmp);
    let median_gap = if gaps.is_empty() {
        median_h * 0.35
    } else {
        gaps[gaps.len() / 2]
    };

    let min_left = merged.iter().map(|m| m.left).fold(f64::MAX, f64::min);
    let max_right = merged.iter().map(|m| m.right).fold(f64::MIN, f64::max);
    let page_w = (max_right - min_left).max(0.05);

    let mut paragraphs: Vec<String> = vec![merged[0].text.clone()];
    for pair in merged.windows(2) {
        let prev = &pair[0];
        let curr = &pair[1];
        let v_gap = curr.top - prev.bottom;
        let large_gap = v_gap > (median_h * 0.65).max(median_gap * 1.55);
        let ends_sentence = prev
            .text
            .chars()
            .last()
            .is_some_and(|ch| "。！？.!?：:；;".contains(ch));
        let short_prev_line = prev.right < (max_right - page_w * 0.14);
        let indent_thresh = (median_h * 1.15).max(page_w * 0.04);
        let curr_indented = (curr.left - min_left) > indent_thresh;
        let prev_indented = (prev.left - min_left) > indent_thresh;
        let starts_list = looks_like_list_or_heading(&curr.text);

        if large_gap
            || (ends_sentence && short_prev_line)
            || (curr_indented && !prev_indented)
            || starts_list
        {
            paragraphs.push(curr.text.clone());
        } else if let Some(last_para) = paragraphs.last_mut() {
            let l_ch = last_para.chars().last();
            let f_ch = curr.text.chars().next();
            if let (Some(lc), Some(fc)) = (l_ch, f_ch) {
                if lc == '-' && last_para.chars().count() >= 2 && fc.is_ascii_lowercase() {
                    last_para.pop();
                } else if !(is_doc_cjk_char(lc) && is_doc_cjk_char(fc)) {
                    last_para.push(' ');
                }
            }
            last_para.push_str(&curr.text);
        }
    }

    paragraphs.join("\n")
}

/// Cleans and formats OCR text: collapses duplicate spaces and inserts subtle spacing
/// between Han characters and ASCII alphanumeric tokens.
pub fn clean_and_format_ocr_text(raw: &str) -> String {
    let unified = raw.replace("\r\n", "\n").replace('\r', "\n");
    let mut out_lines = Vec::new();
    for line in unified.split('\n') {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut collapsed = String::with_capacity(trimmed.len());
        let mut prev_space = false;
        for ch in trimmed.chars() {
            if ch == ' ' || ch == '\t' {
                if !prev_space {
                    collapsed.push(' ');
                }
                prev_space = true;
            } else {
                collapsed.push(ch);
                prev_space = false;
            }
        }
        let chars: Vec<char> = collapsed.chars().collect();
        let mut formatted = String::with_capacity(collapsed.len() + 8);
        for (i, &ch) in chars.iter().enumerate() {
            if i > 0 {
                let prev = chars[i - 1];
                let prev_han = is_doc_han_char(prev);
                let curr_han = is_doc_han_char(ch);
                if (prev_han && ch.is_ascii_alphanumeric())
                    || (prev.is_ascii_alphanumeric() && curr_han)
                {
                    formatted.push(' ');
                }
            }
            formatted.push(ch);
        }
        out_lines.push(formatted.trim().to_string());
    }
    out_lines.join("\n")
}

/// Reconstructs a 2D structured table (including `colSpan` / `rowSpan` merged cells)
/// from normalized OCR bounding boxes when tabular alignment exists.
pub fn reconstruct_table_from_boxes(lines: &[DocOcrLineBox]) -> Option<DocRecognizedTable> {
    let valid: Vec<DocOcrLineBox> = lines
        .iter()
        .filter(|b| !b.text.trim().is_empty())
        .cloned()
        .collect();
    if valid.len() < 4 {
        return None;
    }

    // Separate extra-tall row-spanning boxes from normal single-row boxes so tall boxes don't fuse rows
    let mut heights: Vec<f32> = valid
        .iter()
        .map(|b| (b.bottom - b.top).max(0.004))
        .collect();
    heights.sort_by(f32::total_cmp);
    let median_h = heights[heights.len() / 2];

    let mut single_row_boxes = Vec::with_capacity(valid.len());
    let mut tall_boxes = Vec::new();
    for b in &valid {
        if (b.bottom - b.top) > median_h * 1.75 && valid.len() >= 5 {
            tall_boxes.push(b.clone());
        } else {
            single_row_boxes.push(b.clone());
        }
    }
    if single_row_boxes.len() < 3 {
        single_row_boxes = valid.clone();
        tall_boxes.clear();
    }

    let grouped_rows = group_ocr_boxes_into_visual_rows(&single_row_boxes);
    if grouped_rows.len() < 2 {
        return None;
    }
    let multi_cell_rows = grouped_rows.iter().filter(|r| r.len() >= 2).count();
    if multi_cell_rows < 2 {
        return None;
    }

    let all_left = valid.iter().map(|b| f64::from(b.left)).fold(f64::MAX, f64::min);
    let all_right = valid.iter().map(|b| f64::from(b.right)).fold(f64::MIN, f64::max);
    let total_span = (all_right - all_left).max(0.05);

    struct ColAnchor {
        min_left: f64,
        max_right: f64,
        avg_cx: f64,
        count: usize,
    }

    let mut seed_indices: Vec<usize> = (0..grouped_rows.len()).collect();
    seed_indices.sort_by(|&a, &b| grouped_rows[b].len().cmp(&grouped_rows[a].len()));

    let mut anchors: Vec<ColAnchor> = Vec::new();
    for row_idx in seed_indices {
        let row = &grouped_rows[row_idx];
        // Once >=2 columns are seeded, do not let a 1-box spanning banner row stretch narrow column bounds
        if anchors.len() >= 2 && row.len() == 1 {
            let bw = f64::from(row[0].right - row[0].left);
            if bw > total_span * 0.48 {
                continue;
            }
        }
        let mut used = vec![false; anchors.len()];
        for b in row {
            let bl = f64::from(b.left);
            let br = f64::from(b.right);
            let bw = br - bl;
            if anchors.len() >= 2 && bw > total_span * 0.55 {
                continue;
            }
            let cx = (bl + br) * 0.5;
            let mut best_idx: Option<usize> = None;
            let mut best_score = f64::MAX;
            for (idx, col) in anchors.iter().enumerate() {
                if idx < used.len() && used[idx] {
                    continue;
                }
                let overlap = br.min(col.max_right) - bl.max(col.min_left);
                let center_dist = (cx - col.avg_cx).abs();
                let col_span = (col.max_right - col.min_left).max(0.04 * total_span);
                if overlap > 0.0 || center_dist <= (col_span * 0.65).max(total_span * 0.055) {
                    let score = if overlap > 0.0 {
                        center_dist * 0.5
                    } else {
                        center_dist
                    };
                    if score < best_score {
                        best_score = score;
                        best_idx = Some(idx);
                    }
                }
            }
            if let Some(idx) = best_idx {
                if idx < used.len() {
                    used[idx] = true;
                }
                let n = anchors[idx].count as f64;
                anchors[idx].min_left = anchors[idx].min_left.min(bl);
                anchors[idx].max_right = anchors[idx].max_right.max(br);
                anchors[idx].avg_cx = (anchors[idx].avg_cx * n + cx) / (n + 1.0);
                anchors[idx].count += 1;
            } else {
                anchors.push(ColAnchor {
                    min_left: bl,
                    max_right: br,
                    avg_cx: cx,
                    count: 1,
                });
                used.push(true);
            }
        }
    }

    anchors.sort_by(|a, b| {
        if (a.min_left - b.min_left).abs() > 0.005 * total_span {
            a.min_left.total_cmp(&b.min_left)
        } else {
            a.avg_cx.total_cmp(&b.avg_cx)
        }
    });

    let col_count = anchors.len();
    if col_count < 2 {
        return None;
    }

    let row_count = grouped_rows.len();
    let row_bands: Vec<(f64, f64, f64)> = grouped_rows
        .iter()
        .map(|r| {
            let mt = r.iter().map(|b| f64::from(b.top)).fold(f64::MAX, f64::min);
            let mb = r.iter().map(|b| f64::from(b.bottom)).fold(f64::MIN, f64::max);
            (mt, mb, (mt + mb) * 0.5)
        })
        .collect();

    let match_col_span = |bl: f64, br: f64| -> (usize, usize) {
        let mut overlapped: Vec<usize> = Vec::new();
        for (c, col) in anchors.iter().enumerate() {
            let cw = (col.max_right - col.min_left).max(0.02 * total_span);
            let ov = br.min(col.max_right) - bl.max(col.min_left);
            if ov >= cw * 0.30 || (bl <= col.avg_cx && br >= col.avg_cx) {
                overlapped.push(c);
            }
        }
        if let (Some(&first), Some(&last)) = (overlapped.first(), overlapped.last()) {
            (first, (last - first + 1).max(1))
        } else {
            let cx = (bl + br) * 0.5;
            let mut best_c = 0usize;
            let mut best_d = f64::MAX;
            for (c, col) in anchors.iter().enumerate() {
                let d = (cx - col.avg_cx).abs();
                if d < best_d {
                    best_d = d;
                    best_c = c;
                }
            }
            (best_c, 1)
        }
    };

    let mut matrix = vec![vec![String::new(); col_count]; row_count];
    let mut covered = vec![vec![false; col_count]; row_count];
    let mut raw_merges: Vec<DocMergedCellRange> = Vec::new();

    // Place tall row-spanning boxes first
    for tb in &tall_boxes {
        let text = tb.text.trim();
        if text.is_empty() {
            continue;
        }
        let bt = f64::from(tb.top);
        let bb = f64::from(tb.bottom);
        let mut r_hits: Vec<usize> = Vec::new();
        for (r_idx, &(rt, rb, rcy)) in row_bands.iter().enumerate() {
            let rh = (rb - rt).max(0.008);
            let ov = bb.min(rb) - bt.max(rt);
            if ov >= rh * 0.30 || (bt <= rcy && bb >= rcy) {
                r_hits.push(r_idx);
            }
        }
        if let (Some(&r0), Some(&r1)) = (r_hits.first(), r_hits.last()) {
            let (c0, c_span) = match_col_span(f64::from(tb.left), f64::from(tb.right));
            let r_span = r1 - r0 + 1;
            matrix[r0][c0] = text.to_string();
            for slots in covered.iter_mut().take(r0 + r_span).skip(r0) {
                for slot in slots.iter_mut().take((c0 + c_span).min(col_count)).skip(c0) {
                    *slot = true;
                }
            }
            if r_span > 1 || c_span > 1 {
                raw_merges.push(DocMergedCellRange {
                    start_row: r0,
                    start_col: c0,
                    row_span: r_span,
                    col_span: c_span.min(col_count - c0),
                });
            }
        }
    }

    // Place regular row boxes (detecting horizontal `col_span > 1` merges)
    for (r_idx, row) in grouped_rows.iter().enumerate() {
        let mut min_col_allowed = 0usize;
        for b in row {
            let text = b.text.trim();
            if text.is_empty() {
                continue;
            }
            let (mut c0, mut c_span) = match_col_span(f64::from(b.left), f64::from(b.right));
            if c0 < min_col_allowed && c_span == 1 {
                c0 = min_col_allowed.min(col_count - 1);
            }
            c_span = c_span.min(col_count - c0);

            if c_span > 1 && !covered[r_idx][c0..c0 + c_span].iter().any(|&x| x) {
                matrix[r_idx][c0] = text.to_string();
                for slot in covered[r_idx].iter_mut().take(c0 + c_span).skip(c0) {
                    *slot = true;
                }
                raw_merges.push(DocMergedCellRange {
                    start_row: r_idx,
                    start_col: c0,
                    row_span: 1,
                    col_span: c_span,
                });
                min_col_allowed = (c0 + c_span).min(col_count - 1);
            } else {
                while c0 + 1 < col_count && covered[r_idx][c0] {
                    c0 += 1;
                }
                if matrix[r_idx][c0].is_empty() {
                    matrix[r_idx][c0] = text.to_string();
                } else if c0 + 1 < col_count && matrix[r_idx][c0 + 1].is_empty() && !covered[r_idx][c0 + 1] {
                    c0 += 1;
                    matrix[r_idx][c0] = text.to_string();
                } else {
                    matrix[r_idx][c0].push(' ');
                    matrix[r_idx][c0].push_str(text);
                }
                covered[r_idx][c0] = true;
                min_col_allowed = (c0 + 1).min(col_count - 1);
            }
        }
    }

    let keep_cols: Vec<usize> = (0..col_count)
        .filter(|&c| {
            matrix.iter().any(|r| !r[c].is_empty())
                || raw_merges
                    .iter()
                    .any(|m| c >= m.start_col && c < m.start_col + m.col_span)
        })
        .collect();
    if keep_cols.len() < 2 {
        return None;
    }

    let mut col_remap = vec![None; col_count];
    for (new_c, &old_c) in keep_cols.iter().enumerate() {
        col_remap[old_c] = Some(new_c);
    }

    let cleaned_rows: Vec<Vec<String>> = matrix
        .into_iter()
        .map(|row| keep_cols.iter().map(|&c| row[c].clone()).collect())
        .collect();

    let merged_cells: Vec<DocMergedCellRange> = raw_merges
        .into_iter()
        .filter_map(|m| {
            let new_start = col_remap.get(m.start_col).and_then(|&x| x)?;
            let mut new_end = new_start;
            for &nc in col_remap
                .iter()
                .take((m.start_col + m.col_span).min(col_count))
                .skip(m.start_col)
                .flatten()
            {
                new_end = new_end.max(nc);
            }
            let new_cspan = new_end - new_start + 1;
            if m.row_span > 1 || new_cspan > 1 {
                Some(DocMergedCellRange {
                    start_row: m.start_row,
                    start_col: new_start,
                    row_span: m.row_span,
                    col_span: new_cspan,
                })
            } else {
                None
            }
        })
        .collect();

    Some(DocRecognizedTable {
        column_count: keep_cols.len(),
        rows: cleaned_rows,
        merged_cells,
    })
}

fn trim_field_value(raw: &str) -> String {
    raw.trim()
        .trim_matches(|c: char| matches!(c, '：' | ':' | '，' | ',' | ';' | '；'))
        .trim()
        .to_string()
}

fn extract_after_labels(line: &str, labels: &[&str]) -> Option<String> {
    for &lbl in labels {
        if let Some(pos) = line.find(lbl) {
            let rest = &line[pos + lbl.len()..];
            let trimmed = rest.trim_start_matches(|c: char| {
                c.is_whitespace() || matches!(c, '：' | ':' | '（' | '(')
            });
            let value = trimmed.split(['\n', '\r']).next().unwrap_or("").trim();
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

fn take_digits_run(s: &str, min_len: usize, max_len: usize) -> Option<String> {
    let mut digits = String::new();
    for ch in s.chars() {
        if ch.is_ascii_digit() {
            digits.push(ch);
            if digits.len() == max_len {
                break;
            }
        } else if !digits.is_empty() {
            break;
        }
    }
    if (min_len..=max_len).contains(&digits.len()) {
        Some(digits)
    } else {
        None
    }
}

fn take_tax_id_run(s: &str) -> Option<String> {
    let mut out = String::new();
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_uppercase());
            if out.len() == 20 {
                break;
            }
        } else if !out.is_empty() {
            break;
        }
    }
    if (15..=20).contains(&out.len()) {
        Some(out)
    } else {
        None
    }
}

fn take_currency_amount(s: &str) -> Option<String> {
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        if matches!(chars[i], '¥' | '￥' | '$') || chars[i].is_ascii_digit() {
            let mut out = String::new();
            let mut has_digit = false;
            let mut dots = 0u8;
            if matches!(chars[i], '¥' | '￥' | '$') {
                out.push(chars[i]);
                i += 1;
                while i < chars.len() && chars[i] == ' ' {
                    i += 1;
                }
            }
            while i < chars.len() {
                let c = chars[i];
                if c.is_ascii_digit() {
                    has_digit = true;
                    out.push(c);
                } else if c == ',' && has_digit {
                    out.push(c);
                } else if c == '.' && has_digit && dots == 0 {
                    dots = 1;
                    out.push(c);
                } else {
                    break;
                }
                i += 1;
            }
            if has_digit {
                return Some(out);
            }
        }
        i += 1;
    }
    None
}

fn take_date_token(s: &str) -> Option<String> {
    let chars: Vec<char> = s.chars().collect();
    for start in 0..chars.len() {
        if start + 8 > chars.len() {
            break;
        }
        if !chars[start..start + 4].iter().all(char::is_ascii_digit) {
            continue;
        }
        if !matches!(
            chars.get(start + 4),
            Some('-') | Some('/') | Some('.') | Some('年')
        ) {
            continue;
        }
        let mut end = start + 5;
        let mut m_digits = 0usize;
        while end < chars.len() && m_digits < 2 && chars[end].is_ascii_digit() {
            end += 1;
            m_digits += 1;
        }
        if m_digits == 0
            || !matches!(
                chars.get(end),
                Some('-') | Some('/') | Some('.') | Some('月')
            )
        {
            continue;
        }
        end += 1;
        let mut d_digits = 0usize;
        while end < chars.len() && d_digits < 2 && chars[end].is_ascii_digit() {
            end += 1;
            d_digits += 1;
        }
        if d_digits == 0 {
            continue;
        }
        if chars.get(end) == Some(&'日') {
            end += 1;
        }
        let tok: String = chars[start..end].iter().collect();
        return Some(tok);
    }
    None
}

/// Extracts key structured fields (invoice codes, amounts, dates, tax IDs, CN ID cards,
/// Luhn-verified bank cards, phones, emails, URLs) from recognized document text.
pub fn extract_structured_fields(text: &str) -> Vec<DocStructuredField> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    let mut results: Vec<DocStructuredField> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut has_total_amount = false;

    let mut push_field = |label: &str, value: &str, category: &str| {
        let clean = trim_field_value(value);
        if clean.is_empty() {
            return;
        }
        let key = format!("{label}|{clean}");
        if seen.insert(key) {
            results.push(DocStructuredField {
                id: format!("field_{}_{label}", results.len() + 1),
                label: label.to_string(),
                value: clean,
                category: category.to_string(),
            });
        }
    };

    for raw_line in trimmed.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = extract_after_labels(line, &["发票代码"]) {
            if let Some(code) = take_digits_run(&rest, 10, 12) {
                push_field("发票代码", &code, "发票");
            }
        }
        if let Some(rest) = extract_after_labels(line, &["发票号码"]) {
            if let Some(num) = take_digits_run(&rest, 8, 20) {
                push_field("发票号码", &num, "发票");
            }
        }
        if let Some(rest) = extract_after_labels(line, &["开票日期", "日期"]) {
            if let Some(dt) = take_date_token(&rest) {
                push_field("开票日期", &dt, "发票");
            }
        }
        if let Some(rest) = extract_after_labels(line, &["纳税人识别号", "统一社会信用代码", "税号"]) {
            if let Some(tax) = take_tax_id_run(&rest) {
                push_field("纳税人识别号", &tax, "发票");
            }
        }
        if let Some(rest) = extract_after_labels(line, &["购买方名称", "购买方"]) {
            let val: String = rest.chars().take(45).collect();
            if val.chars().count() >= 2 && !val.starts_with("纳税人") {
                push_field("购买方", &val, "发票");
            }
        }
        if let Some(rest) = extract_after_labels(line, &["销售方名称", "销售方"]) {
            let val: String = rest.chars().take(45).collect();
            if val.chars().count() >= 2 && !val.starts_with("纳税人") {
                push_field("销售方", &val, "发票");
            }
        }
        if let Some(rest) = extract_after_labels(line, &["公司名称", "单位名称"]) {
            let val: String = rest.chars().take(45).collect();
            if val.chars().count() >= 2 {
                push_field("单位名称", &val, "发票");
            }
        }
        if let Some(rest) = extract_after_labels(
            line,
            &[
                "价税合计（小写）",
                "价税合计(小写)",
                "价税合计",
                "合计金额",
                "总金额",
                "实付金额",
            ],
        ) {
            if let Some(amt) = take_currency_amount(&rest) {
                push_field("合计金额", &amt, "财务");
                has_total_amount = true;
            }
        }
        if let Some(rest) = extract_after_labels(line, &["姓名", "姓 名", "持卡人", "法定代表人"]) {
            let val: String = rest
                .split_whitespace()
                .next()
                .unwrap_or("")
                .chars()
                .take(20)
                .collect();
            if val.chars().count() >= 2 {
                push_field("姓名", &val, "证件");
            }
        }
        if let Some(rest) = extract_after_labels(line, &["住址", "住 址", "地址", "地 址"]) {
            let val: String = rest.chars().take(60).collect();
            if val.chars().count() >= 4 {
                push_field("地址", &val, "证件");
            }
        }
    }

    if !has_total_amount {
        let chars: Vec<char> = trimmed.chars().collect();
        for (idx, &ch) in chars.iter().enumerate() {
            if matches!(ch, '¥' | '￥' | '$') {
                let tail: String = chars[idx..chars.len().min(idx + 24)].iter().collect();
                if let Some(amt) = take_currency_amount(&tail) {
                    if amt.len() >= 2 {
                        push_field("金额", &amt, "财务");
                        break;
                    }
                }
            }
        }
    }

    let chars: Vec<char> = trimmed.chars().collect();
    let n = chars.len();

    if n >= 18 {
        for i in 0..=(n - 18) {
            if i > 0 && chars[i - 1].is_ascii_alphanumeric() {
                continue;
            }
            if i + 18 < n && chars[i + 18].is_ascii_alphanumeric() {
                continue;
            }
            let cand: String = chars[i..i + 18].iter().collect();
            if crate::pii_redact::is_valid_cn_id_card(&cand) {
                push_field("身份证号", &cand.to_ascii_uppercase(), "证件");
            }
        }
    }

    let mut i = 0usize;
    while i < n {
        if !chars[i].is_ascii_digit() || (i > 0 && chars[i - 1].is_ascii_alphanumeric()) {
            i += 1;
            continue;
        }
        let mut j = i;
        let mut digits = String::new();
        while j < n {
            let c = chars[j];
            if c.is_ascii_digit() {
                digits.push(c);
                j += 1;
            } else if (c == ' ' || c == '-') && j + 1 < n && chars[j + 1].is_ascii_digit() {
                j += 1;
            } else {
                break;
            }
            if digits.len() > 19 {
                break;
            }
        }
        let end_ok = j == n || !chars[j].is_ascii_alphanumeric();
        if end_ok && crate::pii_redact::is_valid_luhn_card(&digits) {
            push_field("银行卡号", &digits, "财务");
            i = j;
        } else {
            i += 1;
        }
    }

    let mut pi = 0usize;
    while pi < n {
        if chars[pi] == '1'
            && (pi == 0 || !chars[pi - 1].is_ascii_alphanumeric())
            && pi + 11 <= n
            && (pi + 11 == n || !chars[pi + 11].is_ascii_alphanumeric())
        {
            let slice = &chars[pi..pi + 11];
            if slice[1..].iter().all(char::is_ascii_digit) && ('3'..='9').contains(&slice[1]) {
                let phone: String = slice.iter().collect();
                push_field("手机号", &phone, "联系方式");
                pi += 11;
                continue;
            }
        }
        pi += 1;
    }

    for at in 1..n.saturating_sub(3) {
        if chars[at] != '@' {
            continue;
        }
        let mut start = at;
        while start > 0
            && (chars[start - 1].is_ascii_alphanumeric()
                || matches!(chars[start - 1], '.' | '_' | '%' | '+' | '-'))
        {
            start -= 1;
        }
        let mut end = at + 1;
        while end < n
            && (chars[end].is_ascii_alphanumeric() || matches!(chars[end], '.' | '-'))
        {
            end += 1;
        }
        if at > start && end > at + 4 {
            let domain: String = chars[at + 1..end].iter().collect();
            if let Some(dot) = domain.rfind('.') {
                let tld = &domain[dot + 1..];
                if dot >= 1 && tld.len() >= 2 && tld.chars().all(|c| c.is_ascii_alphabetic()) {
                    let email: String = chars[start..end].iter().collect();
                    push_field("电子邮箱", &email, "联系方式");
                }
            }
        }
    }

    let mut search_from = 0usize;
    while search_from < trimmed.len() {
        let next_https = trimmed[search_from..].find("https://");
        let next_http = trimmed[search_from..].find("http://");
        let rel = match (next_https, next_http) {
            (Some(a), Some(b)) => a.min(b),
            (Some(a), None) => a,
            (None, Some(b)) => b,
            (None, None) => break,
        };
        let start = search_from + rel;
        let tail = &trimmed[start..];
        let mut end_rel = 0usize;
        for (off, ch) in tail.char_indices() {
            if ch.is_ascii()
                && !ch.is_ascii_whitespace()
                && !matches!(ch, '<' | '>' | '"' | '\'' | ')' | ']' | '}')
            {
                end_rel = off + ch.len_utf8();
            } else {
                break;
            }
        }
        if end_rel > 10 {
            let url = tail[..end_rel].trim_end_matches(['.', ',', ';']);
            push_field("网址", url, "联系方式");
        }
        search_from = start + end_rel.max(7);
    }

    results
}

/// Serializes a recognized 2D table to UTF-8 BOM CSV bytes compatible with Excel & WPS.
pub fn table_to_csv_bytes(table: &DocRecognizedTable) -> Vec<u8> {
    let mut out = vec![0xEF, 0xBB, 0xBF];
    if table.rows.is_empty() {
        return out;
    }
    let cols = table
        .column_count
        .max(table.rows.iter().map(Vec::len).max().unwrap_or(0));
    for (r_idx, row) in table.rows.iter().enumerate() {
        if r_idx > 0 {
            out.extend_from_slice(b"\r\n");
        }
        for c in 0..cols {
            if c > 0 {
                out.push(b',');
            }
            let cell = row.get(c).map(String::as_str).unwrap_or("");
            if cell.contains(',') || cell.contains('"') || cell.contains('\n') || cell.contains('\r')
            {
                out.push(b'"');
                out.extend_from_slice(cell.replace('"', "\"\"").as_bytes());
                out.push(b'"');
            } else {
                out.extend_from_slice(cell.as_bytes());
            }
        }
    }
    out
}

/// Serializes a recognized 2D table to standard GitHub-Flavored Markdown table text.
pub fn table_to_markdown(table: &DocRecognizedTable) -> String {
    if table.rows.is_empty() {
        return String::new();
    }
    let cols = table
        .column_count
        .max(table.rows.iter().map(Vec::len).max().unwrap_or(1))
        .max(1);
    let fmt_row = |row: &[String]| -> String {
        let mut s = String::from("|");
        for c in 0..cols {
            let cell = row
                .get(c)
                .map(String::as_str)
                .unwrap_or("")
                .replace('|', "\\|")
                .replace("\r\n", "<br>")
                .replace('\n', "<br>");
            let _ = write!(s, " {} |", cell.trim());
        }
        s
    };

    let mut lines = Vec::with_capacity(table.rows.len() + 1);
    lines.push(fmt_row(&table.rows[0]));
    let mut sep = String::from("|");
    for _ in 0..cols {
        sep.push_str(" --- |");
    }
    lines.push(sep);
    for row in table.rows.iter().skip(1) {
        lines.push(fmt_row(row));
    }
    lines.join("\n")
}

pub(crate) fn excel_column_name(zero_based: usize) -> String {
    let mut n = zero_based + 1;
    let mut chars = Vec::new();
    while n > 0 {
        let rem = (n - 1) % 26;
        chars.push((b'A' + rem as u8) as char);
        n = (n - 1) / 26;
    }
    chars.into_iter().rev().collect()
}

pub(crate) fn sanitize_xlsx_sheet_name(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if matches!(c, '\\' | '/' | '?' | '*' | '[' | ']' | ':') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "识别表格".to_string()
    } else {
        trimmed.chars().take(31).collect()
    }
}

fn parse_excel_numeric_cell(raw: &str) -> Option<String> {
    if raw.is_empty() || raw.len() > 15 {
        return None;
    }
    let cleaned = raw.replace(',', "");
    if cleaned.len() > 1 && cleaned.starts_with('0') && !cleaned.starts_with("0.") {
        return None;
    }
    if cleaned.len() >= 11 && !cleaned.contains('.') {
        return None;
    }
    let v = cleaned.parse::<f64>().ok()?;
    if v.is_finite() {
        Some(cleaned)
    } else {
        None
    }
}

/// Builds a standards-compliant Excel `.xlsx` workbook archive from a `DocRecognizedTable`.
pub fn build_xlsx_from_table(
    sheet_name: &str,
    table: &DocRecognizedTable,
) -> Result<Vec<u8>, String> {
    let safe_sheet = sanitize_xlsx_sheet_name(sheet_name);
    let fallback_rows = vec![vec![String::new()]];
    let rows: &[Vec<String>] = if table.rows.is_empty() {
        &fallback_rows
    } else {
        &table.rows
    };
    let col_count = table
        .column_count
        .max(rows.iter().map(Vec::len).max().unwrap_or(1))
        .max(1);

    let mut shared_strings: Vec<String> = Vec::new();
    let mut str_map: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut total_refs = 0usize;
    let mut col_widths = vec![10usize; col_count];

    let mut intern = |text: &str| -> usize {
        total_refs += 1;
        if let Some(&idx) = str_map.get(text) {
            return idx;
        }
        let idx = shared_strings.len();
        shared_strings.push(text.to_string());
        str_map.insert(text.to_string(), idx);
        idx
    };

    let mut sheet_rows_xml = String::with_capacity(rows.len() * col_count * 48);
    for (r_idx, row) in rows.iter().enumerate() {
        let row_num = r_idx + 1;
        let style_id = if r_idx == 0 { 2 } else { 1 };
        let _ = write!(sheet_rows_xml, "<row r=\"{row_num}\">");
        for (c_idx, w_slot) in col_widths.iter_mut().enumerate() {
            let cell = row.get(c_idx).map(|s| s.trim()).unwrap_or("");
            let est_w = (cell.chars().count() * 2 + 4).min(48);
            if est_w > *w_slot {
                *w_slot = est_w;
            }
            let cell_ref = format!("{}{row_num}", excel_column_name(c_idx));
            if r_idx > 0 {
                if let Some(num_str) = parse_excel_numeric_cell(cell) {
                    let _ = write!(
                        sheet_rows_xml,
                        "<c r=\"{cell_ref}\" s=\"{style_id}\"><v>{num_str}</v></c>"
                    );
                    continue;
                }
            }
            let s_idx = intern(cell);
            let _ = write!(
                sheet_rows_xml,
                "<c r=\"{cell_ref}\" t=\"s\" s=\"{style_id}\"><v>{s_idx}</v></c>"
            );
        }
        sheet_rows_xml.push_str("</row>\n");
    }

    let mut cols_xml = String::from("<cols>");
    for (idx, &w) in col_widths.iter().enumerate() {
        let col_num = idx + 1;
        let _ = write!(
            cols_xml,
            "<col min=\"{col_num}\" max=\"{col_num}\" width=\"{w}\" customWidth=\"1\"/>"
        );
    }
    cols_xml.push_str("</cols>");

    let content_types = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\n\
  <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\n\
  <Default Extension=\"xml\" ContentType=\"application/xml\"/>\n\
  <Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/>\n\
  <Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>\n\
  <Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/>\n\
  <Override PartName=\"/xl/sharedStrings.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml\"/>\n\
</Types>";

    let root_rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n\
  <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/>\n\
</Relationships>";

    let workbook_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\n\
  <sheets><sheet name=\"{}\" sheetId=\"1\" r:id=\"rId1\"/></sheets>\n\
</workbook>",
        escape_xml(&safe_sheet)
    );

    let workbook_rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n\
  <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet1.xml\"/>\n\
  <Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/>\n\
  <Relationship Id=\"rId3\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings\" Target=\"sharedStrings.xml\"/>\n\
</Relationships>";

    let styles_xml = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\n\
  <fonts count=\"2\">\n\
    <font><sz val=\"11\"/><name val=\"Calibri\"/></font>\n\
    <font><b/><sz val=\"11\"/><name val=\"Calibri\"/></font>\n\
  </fonts>\n\
  <fills count=\"3\">\n\
    <fill><patternFill patternType=\"none\"/></fill>\n\
    <fill><patternFill patternType=\"gray125\"/></fill>\n\
    <fill><patternFill patternType=\"solid\"><fgColor rgb=\"FFE2E8F0\"/><bgColor indexed=\"64\"/></patternFill></fill>\n\
  </fills>\n\
  <borders count=\"2\">\n\
    <border><left/><right/><top/><bottom/><diagonal/></border>\n\
    <border>\n\
      <left style=\"thin\"><color rgb=\"FFCBD5E1\"/></left>\n\
      <right style=\"thin\"><color rgb=\"FFCBD5E1\"/></right>\n\
      <top style=\"thin\"><color rgb=\"FFCBD5E1\"/></top>\n\
      <bottom style=\"thin\"><color rgb=\"FFCBD5E1\"/></bottom>\n\
      <diagonal/>\n\
    </border>\n\
  </borders>\n\
  <cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs>\n\
  <cellXfs count=\"3\">\n\
    <xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/>\n\
    <xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"1\" xfId=\"0\" applyBorder=\"1\"/>\n\
    <xf numFmtId=\"0\" fontId=\"1\" fillId=\"2\" borderId=\"1\" xfId=\"0\" applyFont=\"1\" applyFill=\"1\" applyBorder=\"1\"/>\n\
  </cellXfs>\n\
</styleSheet>";

    let mut sst_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<sst xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" count=\"{total_refs}\" uniqueCount=\"{}\">",
        shared_strings.len()
    );
    for s in &shared_strings {
        let _ = write!(sst_xml, "<si><t xml:space=\"preserve\">{}</t></si>", escape_xml(s));
    }
    sst_xml.push_str("</sst>");

    let mut merge_refs: Vec<String> = Vec::new();
    for m in &table.merged_cells {
        let r_span = m.row_span.max(1);
        let c_span = m.col_span.max(1);
        if (r_span > 1 || c_span > 1) && m.start_row < rows.len() && m.start_col < col_count {
            let end_r = (m.start_row + r_span).min(rows.len());
            let end_c = (m.start_col + c_span).min(col_count);
            if end_r > m.start_row + 1 || end_c > m.start_col + 1 {
                merge_refs.push(format!(
                    "{}{}:{}{}",
                    excel_column_name(m.start_col),
                    m.start_row + 1,
                    excel_column_name(end_c - 1),
                    end_r
                ));
            }
        }
    }
    let merge_xml = if merge_refs.is_empty() {
        String::new()
    } else {
        let mut s = format!("  <mergeCells count=\"{}\">", merge_refs.len());
        for mr in &merge_refs {
            let _ = write!(s, "<mergeCell ref=\"{mr}\"/>");
        }
        s.push_str("</mergeCells>\n");
        s
    };

    let sheet_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\n\
  {cols_xml}\n\
  <sheetData>\n\
    {sheet_rows_xml}\n\
  </sheetData>\n\
{merge_xml}</worksheet>"
    );

    let entries = [
        StoredZipEntry {
            path: "[Content_Types].xml".to_string(),
            data: content_types.as_bytes(),
        },
        StoredZipEntry {
            path: "_rels/.rels".to_string(),
            data: root_rels.as_bytes(),
        },
        StoredZipEntry {
            path: "xl/workbook.xml".to_string(),
            data: workbook_xml.as_bytes(),
        },
        StoredZipEntry {
            path: "xl/_rels/workbook.xml.rels".to_string(),
            data: workbook_rels.as_bytes(),
        },
        StoredZipEntry {
            path: "xl/styles.xml".to_string(),
            data: styles_xml.as_bytes(),
        },
        StoredZipEntry {
            path: "xl/sharedStrings.xml".to_string(),
            data: sst_xml.as_bytes(),
        },
        StoredZipEntry {
            path: "xl/worksheets/sheet1.xml".to_string(),
            data: sheet_xml.as_bytes(),
        },
    ];
    build_stored_zip(&entries)
}

// =============================================================================
// 10. Editable PPTX Native TextBox Shapes & Rich DOCX Native Tables
// =============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PptxLayoutMode {
    #[default]
    EditableOverlay,
    EditableTextOnly,
    ImageOnly,
}

impl PptxLayoutMode {
    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "editabletextonly" | "editable_text_only" | "text_only" | "textonly" | "text" => {
                Self::EditableTextOnly
            }
            "imageonly" | "image_only" | "image" => Self::ImageOnly,
            _ => Self::EditableOverlay,
        }
    }
}

/// Builds a standards-compliant `.pptx` presentation with genuine native editable `<p:sp>`
/// TextBox shapes positioned accurately in EMUs from normalized `DocOcrLineBox` coordinates.
pub fn build_pptx_from_pages(
    title: &str,
    pages: &[(&[u8], u32, u32)],
    page_ocr_boxes: &[Vec<DocOcrLineBox>],
    mode: PptxLayoutMode,
) -> Result<Vec<u8>, String> {
    let slide_count = if pages.is_empty() {
        page_ocr_boxes.len()
    } else {
        pages.len()
    };
    if slide_count == 0 {
        return Err("导出演示文稿需要至少 1 页内容".to_string());
    }
    if slide_count > MAX_DOC_EXPORT_PAGES {
        return Err(format!("单次最多支持导出 {MAX_DOC_EXPORT_PAGES} 页演示文稿"));
    }

    let embed_images = mode != PptxLayoutMode::EditableTextOnly && !pages.is_empty();
    if embed_images {
        for (idx, &(jpg, w, h)) in pages.iter().enumerate() {
            if w == 0 || h == 0 {
                return Err(format!("第 {} 页图片尺寸无效", idx + 1));
            }
            validate_jpeg_slice(jpg, idx + 1)?;
        }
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
  <Default Extension=\"xml\" ContentType=\"application/xml\"/>\n",
    );
    if embed_images {
        content_types.push_str(
            "  <Default Extension=\"jpg\" ContentType=\"image/jpeg\"/>\n\
  <Default Extension=\"jpeg\" ContentType=\"image/jpeg\"/>\n",
        );
    }
    content_types.push_str(
        "  <Override PartName=\"/ppt/presentation.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml\"/>\n\
  <Override PartName=\"/ppt/slideMasters/slideMaster1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml\"/>\n\
  <Override PartName=\"/ppt/slideLayouts/slideLayout1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml\"/>\n\
  <Override PartName=\"/ppt/theme/theme1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.theme+xml\"/>\n\
  <Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/>\n\
  <Override PartName=\"/docProps/app.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.extended-properties+xml\"/>\n",
    );
    for idx in 1..=slide_count {
        let _ = writeln!(
            content_types,
            "  <Override PartName=\"/ppt/slides/slide{idx}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slide+xml\"/>"
        );
    }
    content_types.push_str("</Types>");

    let root_rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n\
  <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"ppt/presentation.xml\"/>\n\
  <Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/>\n\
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
  <Slides>{slide_count}</Slides>\n\
</Properties>"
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

    for idx in 1..=slide_count {
        let sld_id = 255 + idx;
        let _ = writeln!(pres_xml, "    <p:sldId id=\"{sld_id}\" r:id=\"rIdSlide{idx}\"/>");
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

    let margin_emu = 180_000.0;
    let avail_w = (PPTX_SLIDE_CX_EMU as f64) - margin_emu * 2.0;
    let avail_h = (PPTX_SLIDE_CY_EMU as f64) - margin_emu * 2.0;

    let mut slide_xmls: Vec<String> = Vec::with_capacity(slide_count);
    let mut slide_rels_xmls: Vec<String> = Vec::with_capacity(slide_count);

    for idx in 0..slide_count {
        let num = idx + 1;
        let (pw, ph) = pages
            .get(idx)
            .map(|&(_, w, h)| (f64::from(w.max(1)), f64::from(h.max(1))))
            .unwrap_or((1240.0, 1754.0));
        let scale = (avail_w / pw).min(avail_h / ph);
        let cx = ((pw * scale).round() as i64).clamp(914_400, PPTX_SLIDE_CX_EMU);
        let cy = ((ph * scale).round() as i64).clamp(914_400, PPTX_SLIDE_CY_EMU);
        let off_x = (PPTX_SLIDE_CX_EMU - cx) / 2;
        let off_y = (PPTX_SLIDE_CY_EMU - cy) / 2;

        let mut sp_tree_body = String::with_capacity(2048);

        if embed_images {
            let _ = write!(
                sp_tree_body,
                "      <p:pic>\n\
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
      </p:pic>\n"
            );
        }

        if mode != PptxLayoutMode::ImageOnly {
            let boxes = page_ocr_boxes.get(idx).map(Vec::as_slice).unwrap_or(&[]);
            let mut shape_id = 3usize;
            let fill_xml = if mode == PptxLayoutMode::EditableOverlay {
                "<a:solidFill><a:srgbClr val=\"FFFFFF\"><a:alpha val=\"86000\"/></a:srgbClr></a:solidFill>"
            } else {
                "<a:noFill/>"
            };
            let mut emitted_any = false;

            for bx in boxes {
                let text = bx.text.trim();
                if text.is_empty() {
                    continue;
                }
                let nl = f64::from(bx.left).clamp(0.0, 0.98);
                let nt = f64::from(bx.top).clamp(0.0, 0.98);
                let nw = f64::from(bx.right - bx.left).clamp(0.03, 1.0 - nl);
                let nh = f64::from(bx.bottom - bx.top).clamp(0.018, 1.0 - nt);

                let sx = (off_x + (nl * cx as f64).round() as i64)
                    .clamp(0, PPTX_SLIDE_CX_EMU - 180_000);
                let sy = (off_y + (nt * cy as f64).round() as i64)
                    .clamp(0, PPTX_SLIDE_CY_EMU - 140_000);
                let sw = ((nw * cx as f64).round() as i64)
                    .max(220_000)
                    .min(PPTX_SLIDE_CX_EMU - sx);
                let sh = ((nh * cy as f64).round() as i64)
                    .max(180_000)
                    .min(PPTX_SLIDE_CY_EMU - sy);

                let height_pt = (sh as f64) / 12_700.0;
                let font_pt = (height_pt * 0.68).clamp(9.0, 44.0);
                let sz = (font_pt * 100.0).round() as i64;
                let escaped = escape_xml(text);

                let _ = write!(
                    sp_tree_body,
                    "      <p:sp>\n\
        <p:nvSpPr>\n\
          <p:cNvPr id=\"{shape_id}\" name=\"TextBox{shape_id}\"/>\n\
          <p:cNvSpPr txBox=\"1\"/>\n\
          <p:nvPr/>\n\
        </p:nvSpPr>\n\
        <p:spPr>\n\
          <a:xfrm><a:off x=\"{sx}\" y=\"{sy}\"/><a:ext cx=\"{sw}\" cy=\"{sh}\"/></a:xfrm>\n\
          <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>\n\
          {fill_xml}\n\
          <a:ln><a:noFill/></a:ln>\n\
        </p:spPr>\n\
        <p:txBody>\n\
          <a:bodyPr wrap=\"square\" lIns=\"18000\" tIns=\"9000\" rIns=\"18000\" bIns=\"9000\" anchor=\"ctr\"><a:normAutofit/></a:bodyPr>\n\
          <a:lstStyle/>\n\
          <a:p>\n\
            <a:r>\n\
              <a:rPr lang=\"zh-CN\" altLang=\"en-US\" sz=\"{sz}\" dirty=\"0\">\n\
                <a:solidFill><a:srgbClr val=\"1E293B\"/></a:solidFill>\n\
                <a:latin typeface=\"Calibri\"/><a:ea typeface=\"Microsoft YaHei\"/>\n\
              </a:rPr>\n\
              <a:t>{escaped}</a:t>\n\
            </a:r>\n\
          </a:p>\n\
        </p:txBody>\n\
      </p:sp>\n"
                );
                shape_id += 1;
                emitted_any = true;
            }

            if !emitted_any && mode == PptxLayoutMode::EditableTextOnly {
                let placeholder = escape_xml(&format!("第 {num} 页"));
                let _ = write!(
                    sp_tree_body,
                    "      <p:sp>\n\
        <p:nvSpPr><p:cNvPr id=\"3\" name=\"SlidePlaceholder{num}\"/><p:cNvSpPr txBox=\"1\"/><p:nvPr/></p:nvSpPr>\n\
        <p:spPr><a:xfrm><a:off x=\"914400\" y=\"914400\"/><a:ext cx=\"10363200\" cy=\"914400\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:noFill/><a:ln><a:noFill/></a:ln></p:spPr>\n\
        <p:txBody><a:bodyPr wrap=\"square\"/><a:lstStyle/><a:p><a:r><a:rPr lang=\"zh-CN\" sz=\"2400\"><a:solidFill><a:srgbClr val=\"475569\"/></a:solidFill></a:rPr><a:t>{placeholder}</a:t></a:r></a:p></p:txBody>\n\
      </p:sp>\n"
                );
            }
        }

        slide_xmls.push(format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<p:sld xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\">\n\
  <p:cSld>\n\
    <p:spTree>\n\
      <p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>\n\
      <p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr>\n\
{sp_tree_body}    </p:spTree>\n\
  </p:cSld>\n\
  <p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>\n\
</p:sld>"
        ));

        let mut rels = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n\
  <Relationship Id=\"rIdLayout\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout\" Target=\"../slideLayouts/slideLayout1.xml\"/>\n",
        );
        if embed_images {
            let _ = writeln!(
                rels,
                "  <Relationship Id=\"rIdImg1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"../media/image{num}.jpg\"/>"
            );
        }
        rels.push_str("</Relationships>");
        slide_rels_xmls.push(rels);
    }

    let mut entries: Vec<StoredZipEntry<'_>> = Vec::with_capacity(11 + slide_count * 3);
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

    for idx in 0..slide_count {
        let num = idx + 1;
        entries.push(StoredZipEntry {
            path: format!("ppt/slides/slide{num}.xml"),
            data: slide_xmls[idx].as_bytes(),
        });
        entries.push(StoredZipEntry {
            path: format!("ppt/slides/_rels/slide{num}.xml.rels"),
            data: slide_rels_xmls[idx].as_bytes(),
        });
        if embed_images {
            entries.push(StoredZipEntry {
                path: format!("ppt/media/image{num}.jpg"),
                data: pages[idx].0,
            });
        }
    }

    build_stored_zip(&entries)
}

/// Builds a rich editable `.docx` archive with structured headings, native Word `<w:tbl>`
/// tables (with `<w:gridSpan>` / `<w:vMerge>` merged cells), native Microsoft Word `<m:oMathPara>`
/// formulas, optional 2-column `<w:cols w:num="2"/>` layout, cropped inline figures, and page JPEGs.
pub fn build_docx_from_pages_rich(
    title: &str,
    paragraphs: &[String],
    tables: &[DocRecognizedTable],
    pages: &[(&[u8], u32, u32)],
    include_images: bool,
) -> Result<Vec<u8>, String> {
    build_docx_from_pages_pro(title, paragraphs, tables, pages, include_images, false, &[])
}

/// Extended rich `.docx` builder with explicit 2-column layout toggle and cropped inline illustrations.
pub fn build_docx_from_pages_pro(
    title: &str,
    paragraphs: &[String],
    tables: &[DocRecognizedTable],
    pages: &[(&[u8], u32, u32)],
    include_images: bool,
    two_column: bool,
    inline_figures: &[(&[u8], u32, u32)],
) -> Result<Vec<u8>, String> {
    let embedded: &[(&[u8], u32, u32)] = if include_images { pages } else { &[] };
    let has_non_empty_table = tables.iter().any(|t| !t.rows.is_empty());
    if title.trim().is_empty()
        && paragraphs.is_empty()
        && !has_non_empty_table
        && embedded.is_empty()
        && inline_figures.is_empty()
    {
        return Err("导出 Word 文档需要至少包含正文、表格或页面图片".to_string());
    }
    if embedded.len() > MAX_DOC_EXPORT_PAGES {
        return Err(format!("单次最多支持嵌入 {MAX_DOC_EXPORT_PAGES} 页图片"));
    }
    for (idx, &(jpg, w, h)) in embedded.iter().enumerate() {
        if w == 0 || h == 0 {
            return Err(format!("第 {} 页图片尺寸无效", idx + 1));
        }
        validate_jpeg_slice(jpg, idx + 1)?;
    }
    for (idx, &(jpg, w, h)) in inline_figures.iter().enumerate() {
        if w == 0 || h == 0 {
            return Err(format!("第 {} 张插图尺寸无效", idx + 1));
        }
        validate_jpeg_slice(jpg, idx + 1)?;
    }

    let mut content_types = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\n\
  <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\n\
  <Default Extension=\"xml\" ContentType=\"application/xml\"/>\n",
    );
    if !embedded.is_empty() || !inline_figures.is_empty() {
        content_types.push_str(
            "  <Default Extension=\"jpg\" ContentType=\"image/jpeg\"/>\n\
  <Default Extension=\"jpeg\" ContentType=\"image/jpeg\"/>\n",
        );
    }
    content_types.push_str(
        "  <Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/>\n\
  <Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/>\n\
</Types>",
    );

    let root_rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n\
  <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/>\n\
</Relationships>";

    let mut doc_rels = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n\
  <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/>\n",
    );
    for idx in 1..=inline_figures.len() {
        let _ = writeln!(
            doc_rels,
            "  <Relationship Id=\"rIdFig{idx}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"media/fig{idx}.jpg\"/>"
        );
    }
    for idx in 1..=embedded.len() {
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
  <w:style w:type=\"paragraph\" w:styleId=\"Heading1\"><w:name w:val=\"heading 1\"/><w:basedOn w:val=\"Normal\"/><w:pPr><w:spacing w:before=\"200\" w:after=\"160\"/></w:pPr><w:rPr><w:b/><w:color w:val=\"0F172A\"/><w:sz w:val=\"36\"/><w:szCs w:val=\"36\"/></w:rPr></w:style>\n\
  <w:style w:type=\"paragraph\" w:styleId=\"Heading2\"><w:name w:val=\"heading 2\"/><w:basedOn w:val=\"Normal\"/><w:pPr><w:spacing w:before=\"180\" w:after=\"100\"/></w:pPr><w:rPr><w:b/><w:color w:val=\"1E3A8A\"/><w:sz w:val=\"28\"/><w:szCs w:val=\"28\"/></w:rPr></w:style>\n\
</w:styles>";

    let mut doc_xml = String::with_capacity(4096);
    doc_xml.push_str(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" \
xmlns:m=\"http://schemas.openxmlformats.org/officeDocument/2006/math\" \
xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" \
xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\">\n\
  <w:body>\n",
    );

    if !title.trim().is_empty() {
        let _ = writeln!(
            doc_xml,
            "    <w:p><w:pPr><w:pStyle w:val=\"Heading1\"/></w:pPr><w:r><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>",
            escape_xml(title.trim())
        );
    }

    for para in paragraphs {
        let trimmed = para.trim();
        if let Some(h2) = trimmed
            .strip_prefix("## ")
            .or_else(|| trimmed.strip_prefix("--- ").and_then(|s| s.strip_suffix(" ---")))
        {
            let _ = writeln!(
                doc_xml,
                "    <w:p><w:pPr><w:pStyle w:val=\"Heading2\"/></w:pPr><w:r><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>",
                escape_xml(h2.trim())
            );
            continue;
        }
        if let Some(h1) = trimmed.strip_prefix("# ") {
            let _ = writeln!(
                doc_xml,
                "    <w:p><w:pPr><w:pStyle w:val=\"Heading1\"/></w:pPr><w:r><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>",
                escape_xml(h1.trim())
            );
            continue;
        }
        // Automatically embed native Microsoft Word `<m:oMathPara>` when the line is a math/chem formula!
        if let Some(omml) = try_convert_paragraph_to_word_omml(trimmed) {
            let _ = writeln!(
                doc_xml,
                "    <w:p><w:pPr><w:spacing w:after=\"120\"/></w:pPr>{omml}</w:p>"
            );
            continue;
        }
        doc_xml.push_str(
            "    <w:p><w:pPr><w:spacing w:after=\"120\" w:line=\"320\" w:lineRule=\"auto\"/></w:pPr>",
        );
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

    for table in tables {
        if table.rows.is_empty() {
            continue;
        }
        let rows_n = table.rows.len();
        let cols = table
            .column_count
            .max(table.rows.iter().map(Vec::len).max().unwrap_or(1))
            .max(1);
        let col_w = (9000usize / cols).max(900);
        doc_xml.push_str(
            "    <w:tbl>\n\
      <w:tblPr>\n\
        <w:tblW w:w=\"9000\" w:type=\"dxa\"/>\n\
        <w:tblBorders>\n\
          <w:top w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"CBD5E1\"/>\n\
          <w:left w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"CBD5E1\"/>\n\
          <w:bottom w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"CBD5E1\"/>\n\
          <w:right w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"CBD5E1\"/>\n\
          <w:insideH w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"CBD5E1\"/>\n\
          <w:insideV w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"CBD5E1\"/>\n\
        </w:tblBorders>\n\
        <w:tblCellMar>\n\
          <w:top w:w=\"80\" w:type=\"dxa\"/><w:left w:w=\"120\" w:type=\"dxa\"/>\n\
          <w:bottom w:w=\"80\" w:type=\"dxa\"/><w:right w:w=\"120\" w:type=\"dxa\"/>\n\
        </w:tblCellMar>\n\
      </w:tblPr>\n\
      <w:tblGrid>",
        );
        for _ in 0..cols {
            let _ = write!(doc_xml, "<w:gridCol w:w=\"{col_w}\"/>");
        }
        doc_xml.push_str("</w:tblGrid>\n");

        for (r_idx, row) in table.rows.iter().enumerate() {
            let is_header = r_idx == 0;
            doc_xml.push_str("      <w:tr>");
            if is_header {
                doc_xml.push_str("<w:trPr><w:tblHeader/></w:trPr>");
            }
            let mut c_idx = 0usize;
            while c_idx < cols {
                let active_merge = table.merged_cells.iter().find(|m| {
                    let r_end = (m.start_row + m.row_span.max(1)).min(rows_n);
                    let c_end = (m.start_col + m.col_span.max(1)).min(cols);
                    r_idx >= m.start_row && r_idx < r_end && c_idx >= m.start_col && c_idx < c_end
                });

                if let Some(m) = active_merge {
                    if c_idx > m.start_col {
                        c_idx += 1;
                        continue;
                    }
                    let eff_cspan = m.col_span.max(1).min(cols - c_idx);
                    let eff_rspan = m.row_span.max(1).min(rows_n - m.start_row);
                    let cell_w = col_w * eff_cspan;
                    let gspan_xml = if eff_cspan > 1 {
                        format!("<w:gridSpan w:val=\"{eff_cspan}\"/>")
                    } else {
                        String::new()
                    };
                    let shd = if is_header {
                        "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"F1F5F9\"/>"
                    } else {
                        ""
                    };
                    if r_idx == m.start_row {
                        let vmerge_xml = if eff_rspan > 1 {
                            "<w:vMerge w:val=\"restart\"/>"
                        } else {
                            ""
                        };
                        let bold = if is_header { "<w:b/>" } else { "" };
                        let cell_text = row.get(c_idx).map(String::as_str).unwrap_or("");
                        let _ = write!(
                            doc_xml,
                            "<w:tc><w:tcPr><w:tcW w:w=\"{cell_w}\" w:type=\"dxa\"/>{gspan_xml}{vmerge_xml}{shd}</w:tcPr>\
<w:p><w:pPr><w:spacing w:after=\"40\"/></w:pPr><w:r><w:rPr>{bold}<w:sz w:val=\"20\"/><w:szCs w:val=\"20\"/></w:rPr>\
<w:t xml:space=\"preserve\">{}</w:t></w:r></w:p></w:tc>",
                            escape_xml(cell_text)
                        );
                    } else {
                        let _ = write!(
                            doc_xml,
                            "<w:tc><w:tcPr><w:tcW w:w=\"{cell_w}\" w:type=\"dxa\"/>{gspan_xml}<w:vMerge/></w:tcPr><w:p/></w:tc>"
                        );
                    }
                    c_idx += eff_cspan;
                    continue;
                }

                let cell_text = row.get(c_idx).map(String::as_str).unwrap_or("");
                let shd = if is_header {
                    "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"F1F5F9\"/>"
                } else {
                    ""
                };
                let bold = if is_header { "<w:b/>" } else { "" };
                let _ = write!(
                    doc_xml,
                    "<w:tc><w:tcPr><w:tcW w:w=\"{col_w}\" w:type=\"dxa\"/>{shd}</w:tcPr>\
<w:p><w:pPr><w:spacing w:after=\"40\"/></w:pPr><w:r><w:rPr>{bold}<w:sz w:val=\"20\"/><w:szCs w:val=\"20\"/></w:rPr>\
<w:t xml:space=\"preserve\">{}</w:t></w:r></w:p></w:tc>",
                    escape_xml(cell_text)
                );
                c_idx += 1;
            }
            doc_xml.push_str("</w:tr>\n");
        }
        doc_xml.push_str("    </w:tbl>\n    <w:p/>\n");
    }

    let fig_max_w = if two_column { 2_600_000.0f64 } else { 4_600_000.0f64 };
    let fig_max_h = 3_600_000.0f64;
    for (idx, &(_, raw_w, raw_h)) in inline_figures.iter().enumerate() {
        let num = idx + 1;
        let doc_id = 1000 + num;
        let pw = f64::from(raw_w.max(1));
        let ph = f64::from(raw_h.max(1));
        let scale = (fig_max_w / pw).min(fig_max_h / ph);
        let cx = ((pw * scale).round() as i64).max(600_000);
        let cy = ((ph * scale).round() as i64).max(600_000);
        let _ = writeln!(
            doc_xml,
            "    <w:p><w:r><w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\">\
<wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:docPr id=\"{doc_id}\" name=\"Figure{num}\"/>\
<wp:cNvGraphicFramePr><a:graphicFrameLocks xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" noChangeAspect=\"1\"/></wp:cNvGraphicFramePr>\
<a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\">\
<pic:pic><pic:nvPicPr><pic:cNvPr id=\"{doc_id}\" name=\"fig{num}.jpg\"/><pic:cNvPicPr/></pic:nvPicPr>\
<pic:blipFill><a:blip r:embed=\"rIdFig{num}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>\
<pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr>\
</pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"
        );
    }

    let max_emu_w = 5_733_000.0f64;
    let max_emu_h = 8_229_000.0f64;
    for (idx, &(_, raw_w, raw_h)) in embedded.iter().enumerate() {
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

    let cols_sect_xml = if two_column {
        "<w:cols w:num=\"2\" w:space=\"720\"/>"
    } else {
        ""
    };
    let _ = write!(
        doc_xml,
        "    <w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1134\" w:right=\"1134\" w:bottom=\"1134\" w:left=\"1134\" w:header=\"708\" w:footer=\"708\" w:gutter=\"0\"/>{cols_sect_xml}</w:sectPr>\n\
  </w:body>\n\
</w:document>"
    );

    let mut entries: Vec<StoredZipEntry<'_>> =
        Vec::with_capacity(5 + embedded.len() + inline_figures.len());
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
    for (idx, &(jpg, _, _)) in inline_figures.iter().enumerate() {
        entries.push(StoredZipEntry {
            path: format!("word/media/fig{}.jpg", idx + 1),
            data: jpg,
        });
    }
    for (idx, &(jpg, _, _)) in embedded.iter().enumerate() {
        entries.push(StoredZipEntry {
            path: format!("word/media/image{}.jpg", idx + 1),
            data: jpg,
        });
    }

    build_stored_zip(&entries)
}

// =============================================================================
// 11. Hand-Drawn Signature Strokes & Diagonal Anti-Theft Watermark
// =============================================================================

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_antialiased_segment_rgba(
    rgba: &mut [u8],
    w: usize,
    h: usize,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    radius: f32,
    ink_rgb: [f32; 3],
    opacity: f32,
) {
    let min_x = ((x0.min(x1) - radius - 1.5).floor() as isize).max(0) as usize;
    let max_x = ((x0.max(x1) + radius + 1.5).ceil() as isize).min(w as isize - 1) as usize;
    let min_y = ((y0.min(y1) - radius - 1.5).floor() as isize).max(0) as usize;
    let max_y = ((y0.max(y1) + radius + 1.5).ceil() as isize).min(h as isize - 1) as usize;
    if min_x > max_x || min_y > max_y {
        return;
    }

    let dx = x1 - x0;
    let dy = y1 - y0;
    let len_sq = dx * dx + dy * dy;

    for py in min_y..=max_y {
        let fy = py as f32 + 0.5;
        for px in min_x..=max_x {
            let fx = px as f32 + 0.5;
            let t = if len_sq <= 1e-6 {
                0.0
            } else {
                (((fx - x0) * dx + (fy - y0) * dy) / len_sq).clamp(0.0, 1.0)
            };
            let cx = x0 + dx * t;
            let cy = y0 + dy * t;
            let dist = (fx - cx).hypot(fy - cy);
            let cov = (radius + 0.75 - dist).clamp(0.0, 1.0);
            if cov <= 0.001 {
                continue;
            }
            let alpha = cov * opacity;
            let inv = 1.0 - alpha;
            let o = (py * w + px) * 4;
            rgba[o] = clamp_u8(ink_rgb[0] * alpha + f32::from(rgba[o]) * inv);
            rgba[o + 1] = clamp_u8(ink_rgb[1] * alpha + f32::from(rgba[o + 1]) * inv);
            rgba[o + 2] = clamp_u8(ink_rgb[2] * alpha + f32::from(rgba[o + 2]) * inv);
            rgba[o + 3] = 255;
        }
    }
}

pub(crate) fn glyph_5x7(ch: char) -> [u8; 7] {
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
            let hash = (other as u32).wrapping_mul(2_654_435_761) >> 24;
            let mid = 0x11 | ((hash as u8) & 0x0E);
            [0x1F, mid, 0x15, 0x1F, 0x15, mid, 0x1F]
        }
    }
}

fn stamp_diagonal_watermark_rgba(rgba: &mut [u8], w: usize, h: usize, text: &str) {
    let label = text.trim();
    if label.is_empty() || w < 8 || h < 8 {
        return;
    }
    let chars: Vec<char> = label.chars().take(36).collect();
    let scale = ((w.min(h) as f32 / 360.0).round() as usize).clamp(2, 5);
    let glyph_w = 6 * scale;
    let stamp_w = chars.len() * glyph_w;
    let stamp_h = 7 * scale;
    let tile_x = (stamp_w + 110 * scale / 3).max(160);
    let tile_y = (stamp_h + 100 * scale / 3).max(120);

    let mut mask = vec![false; stamp_w * stamp_h];
    for (ci, &ch) in chars.iter().enumerate() {
        let glyph = glyph_5x7(ch);
        let x_base = ci * glyph_w;
        for (r_idx, &bits) in glyph.iter().enumerate() {
            for c_idx in 0..5usize {
                if ((bits >> (4 - c_idx)) & 1) == 0 {
                    continue;
                }
                for dy in 0..scale {
                    let py = r_idx * scale + dy;
                    for dx in 0..scale {
                        let px = x_base + c_idx * scale + dx;
                        if px < stamp_w && py < stamp_h {
                            mask[py * stamp_w + px] = true;
                        }
                    }
                }
            }
        }
    }

    let angle = 28.0_f32.to_radians();
    let cos_a = angle.cos();
    let sin_a = angle.sin();
    let ink = [71.0f32, 85.0, 105.0];
    let alpha = 0.22f32;
    let inv = 1.0 - alpha;

    for y in 0..h {
        let fy = y as f32;
        for x in 0..w {
            let fx = x as f32;
            let u = fx * cos_a - fy * sin_a;
            let v = fx * sin_a + fy * cos_a;
            let row_idx = (v / tile_y as f32).floor() as i64;
            let u_shifted = if row_idx.rem_euclid(2) == 0 {
                u
            } else {
                u + (tile_x as f32) * 0.5
            };
            let lu = u_shifted.rem_euclid(tile_x as f32) as usize;
            let lv = v.rem_euclid(tile_y as f32) as usize;
            if lu < stamp_w && lv < stamp_h && mask[lv * stamp_w + lu] {
                let o = (y * w + x) * 4;
                rgba[o] = clamp_u8(ink[0] * alpha + f32::from(rgba[o]) * inv);
                rgba[o + 1] = clamp_u8(ink[1] * alpha + f32::from(rgba[o + 1]) * inv);
                rgba[o + 2] = clamp_u8(ink[2] * alpha + f32::from(rgba[o + 2]) * inv);
            }
        }
    }
}

/// Burns hand-drawn normalized signature strokes (`[0.0, 1.0]`) and an optional diagonal
/// anti-theft watermark cleanly onto an RGBA8 page buffer in-place.
pub fn apply_signature_and_watermark_rgba(
    rgba: &mut [u8],
    w: u32,
    h: u32,
    strokes: &[Vec<DocPoint>],
    watermark_text: &str,
) {
    let wu = w as usize;
    let hu = h as usize;
    let expected = wu.saturating_mul(hu).saturating_mul(4);
    if wu < 2 || hu < 2 || rgba.len() < expected {
        return;
    }

    if !watermark_text.trim().is_empty() {
        stamp_diagonal_watermark_rgba(rgba, wu, hu, watermark_text);
    }

    if !strokes.is_empty() {
        let radius = (wu.min(hu) as f32 * 0.0042).clamp(1.8, 7.5);
        let ink_rgb = [15.0f32, 23.0, 42.0];
        let wf = (wu - 1) as f32;
        let hf = (hu - 1) as f32;

        for stroke in strokes {
            if stroke.is_empty() {
                continue;
            }
            if stroke.len() == 1 {
                let p = stroke[0];
                let x = clamp01_f32(p.x) * wf;
                let y = clamp01_f32(p.y) * hf;
                draw_antialiased_segment_rgba(rgba, wu, hu, x, y, x, y, radius, ink_rgb, 0.94);
                continue;
            }
            for seg in stroke.windows(2) {
                let x0 = clamp01_f32(seg[0].x) * wf;
                let y0 = clamp01_f32(seg[0].y) * hf;
                let x1 = clamp01_f32(seg[1].x) * wf;
                let y1 = clamp01_f32(seg[1].y) * hf;
                draw_antialiased_segment_rgba(rgba, wu, hu, x0, y0, x1, y1, radius, ink_rgb, 0.94);
            }
        }
    }
}

// =============================================================================
// 12. PDF 1.4 Full Toolkit (Inspect / Decrypt / Encrypt / Split / Merge / Compress)
// =============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct PdfSecuritySummary {
    pub page_count: u32,
    pub encrypted: bool,
    pub pdf_version: String,
    pub title: String,
    pub embedded_image_count: u32,
}

/// Parses a human-friendly page range expression (e.g. `"1-3, 5, 8-"`) into deduplicated
/// 0-based page indices bounded by `total_pages`.
pub fn parse_pdf_page_range(spec: &str, total_pages: usize) -> Vec<usize> {
    if total_pages == 0 {
        return Vec::new();
    }
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return (0..total_pages).collect();
    }

    let normalized = trimmed
        .replace(['，', '；', ';', '、'], ",")
        .replace(['～', '~', '—', '–'], "-");

    let mut result = Vec::new();
    let mut seen = std::collections::HashSet::new();

    for raw_tok in normalized.split(',') {
        let tok = raw_tok.trim();
        if tok.is_empty() {
            continue;
        }
        if let Some((a_raw, b_raw)) = tok.split_once('-') {
            let a_s = a_raw.trim();
            let b_s = b_raw.trim();
            let (start_p, end_p) = match (a_s.is_empty(), b_s.is_empty()) {
                (true, false) => {
                    let Ok(e) = b_s.parse::<usize>() else {
                        continue;
                    };
                    (1usize, e)
                }
                (false, true) => {
                    let Ok(s) = a_s.parse::<usize>() else {
                        continue;
                    };
                    (s, total_pages)
                }
                (false, false) => {
                    let (Ok(s), Ok(e)) = (a_s.parse::<usize>(), b_s.parse::<usize>()) else {
                        continue;
                    };
                    (s, e)
                }
                (true, true) => continue,
            };
            let lo = start_p.min(end_p).max(1);
            let hi = start_p.max(end_p).min(total_pages);
            if lo <= hi {
                for p in lo..=hi {
                    let idx = p - 1;
                    if seen.insert(idx) {
                        result.push(idx);
                    }
                }
            }
        } else if let Ok(p) = tok.parse::<usize>() {
            if (1..=total_pages).contains(&p) {
                let idx = p - 1;
                if seen.insert(idx) {
                    result.push(idx);
                }
            }
        }
    }

    result
}

/// Parses width and height from a JPEG stream's SOF marker.
pub fn parse_jpeg_dimensions(jpeg: &[u8]) -> Option<(u32, u32)> {
    if jpeg.len() < 4 || jpeg[0] != 0xFF || jpeg[1] != 0xD8 {
        return None;
    }
    let mut i = 2usize;
    while i + 3 < jpeg.len() {
        if jpeg[i] != 0xFF {
            i += 1;
            continue;
        }
        while i < jpeg.len() && jpeg[i] == 0xFF {
            i += 1;
        }
        if i >= jpeg.len() {
            break;
        }
        let marker = jpeg[i];
        i += 1;
        if marker == 0xD9 || marker == 0xDA {
            break;
        }
        if matches!(marker, 0x01 | 0xD0..=0xD8) {
            continue;
        }
        if i + 2 > jpeg.len() {
            break;
        }
        let seg_len = u16::from_be_bytes([jpeg[i], jpeg[i + 1]]) as usize;
        if seg_len < 2 || i + seg_len > jpeg.len() {
            break;
        }
        if matches!(
            marker,
            0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF
        ) && seg_len >= 7
        {
            let h = u16::from_be_bytes([jpeg[i + 3], jpeg[i + 4]]) as u32;
            let w = u16::from_be_bytes([jpeg[i + 5], jpeg[i + 6]]) as u32;
            if w > 0 && h > 0 {
                return Some((w, h));
            }
        }
        i += seg_len;
    }
    None
}

fn find_jpeg_end_offset(bytes: &[u8], start: usize) -> Option<usize> {
    if start + 4 > bytes.len() || bytes[start] != 0xFF || bytes[start + 1] != 0xD8 {
        return None;
    }
    let limit = (start + 24 * 1024 * 1024).min(bytes.len());
    let mut i = start + 2;
    let mut in_entropy_scan = false;

    while i + 1 < limit {
        if !in_entropy_scan {
            if bytes[i] != 0xFF {
                i += 1;
                continue;
            }
            while i < limit && bytes[i] == 0xFF {
                i += 1;
            }
            if i >= limit {
                return None;
            }
            let marker = bytes[i];
            i += 1;
            if marker == 0xD9 {
                return Some(i);
            }
            if matches!(marker, 0x01 | 0xD0..=0xD8) {
                continue;
            }
            if i + 2 > limit {
                return None;
            }
            let seg_len = u16::from_be_bytes([bytes[i], bytes[i + 1]]) as usize;
            if seg_len < 2 || i + seg_len > limit {
                return None;
            }
            i += seg_len;
            if marker == 0xDA {
                in_entropy_scan = true;
            }
        } else if bytes[i] == 0xFF {
            let next = bytes[i + 1];
            if next == 0x00 || (0xD0..=0xD7).contains(&next) {
                i += 2;
            } else if next == 0xFF {
                i += 1;
            } else if next == 0xD9 {
                return Some(i + 2);
            } else {
                in_entropy_scan = false;
            }
        } else {
            i += 1;
        }
    }
    None
}

/// Extracts embedded JPEG streams and their pixel dimensions directly from an unencrypted PDF.
pub fn extract_jpegs_with_dims_from_pdf(
    bytes: &[u8],
    max_images: usize,
) -> Vec<(Vec<u8>, u32, u32)> {
    let mut out = Vec::new();
    let cap = max_images.clamp(1, 200);
    let mut i = 0usize;
    while i + 4 < bytes.len() && out.len() < cap {
        if bytes[i] == 0xFF && bytes[i + 1] == 0xD8 && bytes[i + 2] == 0xFF {
            if let Some(end) = find_jpeg_end_offset(bytes, i) {
                let slice = &bytes[i..end];
                if slice.len() >= 128 {
                    if let Some((w, h)) = parse_jpeg_dimensions(slice) {
                        out.push((slice.to_vec(), w, h));
                        i = end;
                        continue;
                    }
                }
            }
        }
        i += 1;
    }
    out
}

#[derive(Debug, Clone)]
struct PdfIndirectObj {
    num: u32,
    gen: u16,
    dict_bytes: Vec<u8>,
    stream_bytes: Option<Vec<u8>>,
}

#[derive(Debug, Clone)]
struct ParsedPdfDoc {
    objects: std::collections::BTreeMap<u32, PdfIndirectObj>,
    root_num: Option<u32>,
    encrypt_num: Option<u32>,
    info_num: Option<u32>,
    file_id: Vec<u8>,
    trailer_raw: Vec<u8>,
}

fn is_pdf_ws(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\r' | b'\n' | 0x0C | 0x00)
}

fn is_pdf_delim(b: u8) -> bool {
    is_pdf_ws(b)
        || matches!(
            b,
            b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%'
        )
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn skip_pdf_ws_and_comments(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() {
        if is_pdf_ws(bytes[i]) {
            i += 1;
        } else if bytes[i] == b'%' {
            while i < bytes.len() && bytes[i] != b'\n' && bytes[i] != b'\r' {
                i += 1;
            }
        } else {
            break;
        }
    }
    i
}

fn parse_pdf_uint(bytes: &[u8], start: usize) -> Option<(u64, usize)> {
    let mut i = start;
    if i >= bytes.len() || !bytes[i].is_ascii_digit() {
        return None;
    }
    let mut val = 0u64;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        val = val
            .saturating_mul(10)
            .saturating_add(u64::from(bytes[i] - b'0'));
        i += 1;
    }
    Some((val, i))
}

fn parse_pdf_int(bytes: &[u8], start: usize) -> Option<(i64, usize)> {
    let mut i = skip_pdf_ws_and_comments(bytes, start);
    let mut neg = false;
    if i < bytes.len() && bytes[i] == b'-' {
        neg = true;
        i += 1;
    } else if i < bytes.len() && bytes[i] == b'+' {
        i += 1;
    }
    let (u, end) = parse_pdf_uint(bytes, i)?;
    let v = i64::try_from(u).ok()?;
    Some((if neg { -v } else { v }, end))
}

fn parse_pdf_hex_string(bytes: &[u8], start: usize) -> Option<(Vec<u8>, usize)> {
    if bytes.get(start) != Some(&b'<') || bytes.get(start + 1) == Some(&b'<') {
        return None;
    }
    let mut i = start + 1;
    let mut nibbles: Vec<u8> = Vec::new();
    while i < bytes.len() && bytes[i] != b'>' {
        let b = bytes[i];
        if !is_pdf_ws(b) {
            let v = match b {
                b'0'..=b'9' => b - b'0',
                b'a'..=b'f' => b - b'a' + 10,
                b'A'..=b'F' => b - b'A' + 10,
                _ => return None,
            };
            nibbles.push(v);
        }
        i += 1;
    }
    if bytes.get(i) != Some(&b'>') {
        return None;
    }
    if !nibbles.len().is_multiple_of(2) {
        nibbles.push(0);
    }
    let mut out = Vec::with_capacity(nibbles.len() / 2);
    for pair in nibbles.as_chunks::<2>().0 {
        out.push((pair[0] << 4) | pair[1]);
    }
    Some((out, i + 1))
}

fn parse_pdf_literal_string(bytes: &[u8], start: usize) -> Option<(Vec<u8>, usize)> {
    if bytes.get(start) != Some(&b'(') {
        return None;
    }
    let mut i = start + 1;
    let mut depth = 1usize;
    let mut out = Vec::new();
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\\' {
            i += 1;
            if i >= bytes.len() {
                break;
            }
            match bytes[i] {
                b'n' => {
                    out.push(b'\n');
                    i += 1;
                }
                b'r' => {
                    out.push(b'\r');
                    i += 1;
                }
                b't' => {
                    out.push(b'\t');
                    i += 1;
                }
                b'b' => {
                    out.push(0x08);
                    i += 1;
                }
                b'f' => {
                    out.push(0x0C);
                    i += 1;
                }
                b'\r' => {
                    i += 1;
                    if bytes.get(i) == Some(&b'\n') {
                        i += 1;
                    }
                }
                b'\n' => {
                    i += 1;
                }
                b'0'..=b'7' => {
                    let mut oct = u16::from(bytes[i] - b'0');
                    i += 1;
                    for _ in 0..2 {
                        if let Some(&d) = bytes.get(i) {
                            if (b'0'..=b'7').contains(&d) {
                                oct = (oct << 3) | u16::from(d - b'0');
                                i += 1;
                                continue;
                            }
                        }
                        break;
                    }
                    out.push((oct & 0xFF) as u8);
                }
                other => {
                    out.push(other);
                    i += 1;
                }
            }
        } else if b == b'(' {
            depth += 1;
            out.push(b);
            i += 1;
        } else if b == b')' {
            depth -= 1;
            i += 1;
            if depth == 0 {
                return Some((out, i));
            }
            out.push(b);
        } else {
            out.push(b);
            i += 1;
        }
    }
    None
}

fn find_dict_key_value_pos(dict: &[u8], key: &[u8]) -> Option<usize> {
    let mut i = 0usize;
    while i < dict.len() {
        let b = dict[i];
        if b == b'(' {
            if let Some((_, end)) = parse_pdf_literal_string(dict, i) {
                i = end;
                continue;
            }
        } else if b == b'<' && dict.get(i + 1) != Some(&b'<') {
            if let Some((_, end)) = parse_pdf_hex_string(dict, i) {
                i = end;
                continue;
            }
        } else if b == b'%' {
            while i < dict.len() && dict[i] != b'\n' && dict[i] != b'\r' {
                i += 1;
            }
            continue;
        } else if b == b'/' {
            let mut end = i + 1;
            while end < dict.len() && !is_pdf_delim(dict[end]) {
                end += 1;
            }
            if &dict[i..end] == key {
                return Some(skip_pdf_ws_and_comments(dict, end));
            }
            i = end;
            continue;
        }
        i += 1;
    }
    None
}

fn find_dict_ref(dict: &[u8], key: &[u8]) -> Option<u32> {
    let pos = find_dict_key_value_pos(dict, key)?;
    let (num, p1) = parse_pdf_uint(dict, pos)?;
    let p2 = skip_pdf_ws_and_comments(dict, p1);
    let (_gen, p3) = parse_pdf_uint(dict, p2)?;
    let p4 = skip_pdf_ws_and_comments(dict, p3);
    if dict.get(p4) == Some(&b'R') && (p4 + 1 >= dict.len() || is_pdf_delim(dict[p4 + 1])) {
        u32::try_from(num).ok()
    } else {
        None
    }
}

fn find_dict_direct_int(dict: &[u8], key: &[u8]) -> Option<i64> {
    let pos = find_dict_key_value_pos(dict, key)?;
    let (val, p1) = parse_pdf_int(dict, pos)?;
    let p2 = skip_pdf_ws_and_comments(dict, p1);
    if let Some((_, p3)) = parse_pdf_uint(dict, p2) {
        let p4 = skip_pdf_ws_and_comments(dict, p3);
        if dict.get(p4) == Some(&b'R') {
            return None;
        }
    }
    Some(val)
}

fn find_dict_string_bytes(dict: &[u8], key: &[u8]) -> Option<Vec<u8>> {
    let mut cursor = 0usize;
    while cursor < dict.len() {
        let rel_pos = find_dict_key_value_pos(&dict[cursor..], key)?;
        let pos = cursor + rel_pos;
        match dict.get(pos) {
            Some(b'<') if dict.get(pos + 1) != Some(&b'<') => {
                if let Some((v, _)) = parse_pdf_hex_string(dict, pos) {
                    return Some(v);
                }
            }
            Some(b'(') => {
                if let Some((v, _)) = parse_pdf_literal_string(dict, pos) {
                    return Some(v);
                }
            }
            _ => {}
        }
        cursor = pos;
    }
    None
}

fn find_dict_name(dict: &[u8], key: &[u8]) -> Option<Vec<u8>> {
    let pos = find_dict_key_value_pos(dict, key)?;
    if dict.get(pos) != Some(&b'/') {
        return None;
    }
    let mut end = pos + 1;
    while end < dict.len() && !is_pdf_delim(dict[end]) {
        end += 1;
    }
    Some(dict[pos..end].to_vec())
}

fn find_stream_keyword(body: &[u8]) -> Option<(usize, usize)> {
    let mut i = 0usize;
    while i + 6 <= body.len() {
        let b = body[i];
        if b == b'(' {
            if let Some((_, end)) = parse_pdf_literal_string(body, i) {
                i = end;
                continue;
            }
        } else if b == b'<' && body.get(i + 1) != Some(&b'<') {
            if let Some((_, end)) = parse_pdf_hex_string(body, i) {
                i = end;
                continue;
            }
        } else if b == b'%' {
            while i < body.len() && body[i] != b'\n' && body[i] != b'\r' {
                i += 1;
            }
            continue;
        } else if &body[i..i + 6] == b"stream" {
            let prev_ok = i == 0 || is_pdf_delim(body[i - 1]);
            if prev_ok {
                let after = i + 6;
                if body.get(after) == Some(&b'\r') && body.get(after + 1) == Some(&b'\n') {
                    return Some((i, after + 2));
                }
                if body.get(after) == Some(&b'\n') || body.get(after) == Some(&b'\r') {
                    return Some((i, after + 1));
                }
            }
        }
        i += 1;
    }
    None
}

fn parse_pdf_doc(bytes: &[u8]) -> Result<ParsedPdfDoc, String> {
    let header_window = &bytes[..bytes.len().min(1024)];
    if find_subslice(header_window, b"%PDF-").is_none() {
        return Err("无效的 PDF 文件：缺少标准 %PDF- 文件头".to_string());
    }

    let mut objects: std::collections::BTreeMap<u32, PdfIndirectObj> =
        std::collections::BTreeMap::new();
    let mut i = 0usize;

    while i < bytes.len() {
        if bytes[i].is_ascii_digit() && (i == 0 || is_pdf_ws(bytes[i - 1])) {
            if let Some((num_u64, p1)) = parse_pdf_uint(bytes, i) {
                if p1 < bytes.len() && is_pdf_ws(bytes[p1]) {
                    let p2 = skip_pdf_ws_and_comments(bytes, p1);
                    if let Some((gen_u64, p3)) = parse_pdf_uint(bytes, p2) {
                        let p4 = skip_pdf_ws_and_comments(bytes, p3);
                        if bytes.get(p4..p4 + 3) == Some(b"obj")
                            && (p4 + 3 >= bytes.len() || is_pdf_delim(bytes[p4 + 3]))
                        {
                            let body_start = p4 + 3;
                            let scan_slice = &bytes[body_start..];
                            let next_endobj = find_subslice(scan_slice, b"endobj");
                            let stream_pos = find_stream_keyword(
                                &scan_slice
                                    [..next_endobj.unwrap_or(scan_slice.len()).min(scan_slice.len())],
                            );

                            if let Some((kw_off, data_rel)) = stream_pos {
                                let dict_part = &scan_slice[..kw_off];
                                let data_abs = body_start + data_rel;
                                let mut stream_end_abs: Option<usize> = None;

                                if let Some(direct_len) =
                                    find_dict_direct_int(dict_part, b"/Length")
                                {
                                    if direct_len >= 0 {
                                        let cand_end = data_abs.saturating_add(direct_len as usize);
                                        if cand_end <= bytes.len() {
                                            let tail_check =
                                                skip_pdf_ws_and_comments(bytes, cand_end);
                                            if bytes.get(tail_check..tail_check + 9)
                                                == Some(b"endstream")
                                            {
                                                stream_end_abs = Some(cand_end);
                                            }
                                        }
                                    }
                                }
                                let (stream_data_end, after_endstream) =
                                    if let Some(se) = stream_end_abs {
                                        let es = skip_pdf_ws_and_comments(bytes, se);
                                        (se, es + 9)
                                    } else if let Some(rel_es) =
                                        find_subslice(&bytes[data_abs..], b"endstream")
                                    {
                                        let mut se = data_abs + rel_es;
                                        if se >= data_abs + 2
                                            && bytes[se - 2] == b'\r'
                                            && bytes[se - 1] == b'\n'
                                        {
                                            se -= 2;
                                        } else if se > data_abs
                                            && (bytes[se - 1] == b'\n' || bytes[se - 1] == b'\r')
                                        {
                                            se -= 1;
                                        }
                                        (se, data_abs + rel_es + 9)
                                    } else {
                                        i = body_start;
                                        continue;
                                    };

                                let endobj_abs =
                                    find_subslice(&bytes[after_endstream..], b"endobj")
                                        .map(|rel| after_endstream + rel + 6)
                                        .unwrap_or(after_endstream);
                                if let (Ok(num), Ok(gen)) =
                                    (u32::try_from(num_u64), u16::try_from(gen_u64))
                                {
                                    objects.insert(
                                        num,
                                        PdfIndirectObj {
                                            num,
                                            gen,
                                            dict_bytes: dict_part.to_vec(),
                                            stream_bytes: Some(
                                                bytes[data_abs..stream_data_end].to_vec(),
                                            ),
                                        },
                                    );
                                }
                                i = endobj_abs;
                                continue;
                            } else if let Some(rel_eo) = next_endobj {
                                let obj_body = &scan_slice[..rel_eo];
                                if let (Ok(num), Ok(gen)) =
                                    (u32::try_from(num_u64), u16::try_from(gen_u64))
                                {
                                    objects.insert(
                                        num,
                                        PdfIndirectObj {
                                            num,
                                            gen,
                                            dict_bytes: obj_body.to_vec(),
                                            stream_bytes: None,
                                        },
                                    );
                                }
                                i = body_start + rel_eo + 6;
                                continue;
                            }
                        }
                    }
                }
            }
        }
        i += 1;
    }

    let mut root_num: Option<u32> = None;
    let mut encrypt_num: Option<u32> = None;
    let mut info_num: Option<u32> = None;
    let mut file_id: Vec<u8> = Vec::new();
    let mut trailer_raw: Vec<u8> = Vec::new();

    let mut search_pos = 0usize;
    while let Some(rel) = find_subslice(&bytes[search_pos..], b"trailer") {
        let pos = search_pos + rel + 7;
        let dict_start = skip_pdf_ws_and_comments(bytes, pos);
        if bytes.get(dict_start..dict_start + 2) == Some(b"<<") {
            let slice_end = find_subslice(&bytes[dict_start..], b"startxref")
                .map(|r| dict_start + r)
                .unwrap_or(bytes.len());
            let td = &bytes[dict_start..slice_end];
            trailer_raw = td.to_vec();
            if let Some(r) = find_dict_ref(td, b"/Root") {
                root_num = Some(r);
            }
            if let Some(e) = find_dict_ref(td, b"/Encrypt") {
                encrypt_num = Some(e);
            }
            if let Some(inf) = find_dict_ref(td, b"/Info") {
                info_num = Some(inf);
            }
            if let Some(id_pos) = find_dict_key_value_pos(td, b"/ID") {
                if td.get(id_pos) == Some(&b'[') {
                    let first_pos = skip_pdf_ws_and_comments(td, id_pos + 1);
                    if let Some((id_b, _)) = parse_pdf_hex_string(td, first_pos)
                        .or_else(|| parse_pdf_literal_string(td, first_pos))
                    {
                        file_id = id_b;
                    }
                }
            }
        }
        search_pos = pos;
    }

    for obj in objects.values() {
        if find_dict_name(&obj.dict_bytes, b"/Type").as_deref() == Some(b"/XRef") {
            if root_num.is_none() {
                root_num = find_dict_ref(&obj.dict_bytes, b"/Root");
            }
            if encrypt_num.is_none() {
                encrypt_num = find_dict_ref(&obj.dict_bytes, b"/Encrypt");
            }
            if info_num.is_none() {
                info_num = find_dict_ref(&obj.dict_bytes, b"/Info");
            }
            if file_id.is_empty() {
                if let Some(id_pos) = find_dict_key_value_pos(&obj.dict_bytes, b"/ID") {
                    if obj.dict_bytes.get(id_pos) == Some(&b'[') {
                        let first_pos = skip_pdf_ws_and_comments(&obj.dict_bytes, id_pos + 1);
                        if let Some((id_b, _)) = parse_pdf_hex_string(&obj.dict_bytes, first_pos)
                            .or_else(|| parse_pdf_literal_string(&obj.dict_bytes, first_pos))
                        {
                            file_id = id_b;
                        }
                    }
                }
            }
        }
    }

    Ok(ParsedPdfDoc {
        objects,
        root_num,
        encrypt_num,
        info_num,
        file_id,
        trailer_raw,
    })
}

fn decode_pdf_title_string(raw: &[u8]) -> String {
    if raw.len() >= 2 && raw[0] == 0xFE && raw[1] == 0xFF {
        let mut units = Vec::with_capacity((raw.len() - 2) / 2);
        for pair in raw[2..].as_chunks::<2>().0 {
            units.push(u16::from_be_bytes(*pair));
        }
        return String::from_utf16_lossy(&units).trim().to_string();
    }
    String::from_utf8_lossy(raw)
        .chars()
        .filter(|c| !c.is_control())
        .take(160)
        .collect::<String>()
        .trim()
        .to_string()
}

/// Inspects PDF metadata, page count, encryption flag, PDF version, and embedded image count.
pub fn inspect_pdf_security(bytes: &[u8]) -> Result<PdfSecuritySummary, String> {
    let header_window = &bytes[..bytes.len().min(1024)];
    let pdf_pos = find_subslice(header_window, b"%PDF-")
        .ok_or_else(|| "文件不是有效的 PDF 文档".to_string())?;
    let ver_slice = bytes.get(pdf_pos + 5..pdf_pos + 8).unwrap_or(b"1.4");
    let pdf_version = String::from_utf8_lossy(ver_slice).trim().to_string();

    let parsed = parse_pdf_doc(bytes)?;
    let encrypted = parsed.encrypt_num.is_some()
        || find_dict_key_value_pos(&parsed.trailer_raw, b"/Encrypt").is_some();

    let mut page_count = 0u32;
    let mut max_tree_count = 0u32;
    let mut img_obj_count = 0u32;
    for obj in parsed.objects.values() {
        let ty = find_dict_name(&obj.dict_bytes, b"/Type");
        if ty.as_deref() == Some(b"/Page") {
            page_count = page_count.saturating_add(1);
        } else if ty.as_deref() == Some(b"/Pages") {
            if let Some(c) = find_dict_direct_int(&obj.dict_bytes, b"/Count") {
                if c > 0 {
                    max_tree_count = max_tree_count.max(c as u32);
                }
            }
        }
        if find_dict_name(&obj.dict_bytes, b"/Subtype").as_deref() == Some(b"/Image") {
            img_obj_count = img_obj_count.saturating_add(1);
        }
    }

    if page_count == 0 {
        page_count = max_tree_count;
    }
    if page_count == 0 {
        let lossy = String::from_utf8_lossy(bytes);
        if let Some(pos) = lossy.find("/Count ") {
            let digits: String = lossy[pos + 7..]
                .trim_start()
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            if let Ok(n) = digits.parse::<u32>() {
                page_count = n;
            }
        }
    }

    let title = if encrypted {
        String::new()
    } else if let Some(info_id) = parsed.info_num {
        parsed
            .objects
            .get(&info_id)
            .and_then(|o| find_dict_string_bytes(&o.dict_bytes, b"/Title"))
            .map(|b| decode_pdf_title_string(&b))
            .unwrap_or_default()
    } else {
        parsed
            .objects
            .values()
            .find_map(|o| find_dict_string_bytes(&o.dict_bytes, b"/Title"))
            .map(|b| decode_pdf_title_string(&b))
            .unwrap_or_default()
    };

    let embedded_image_count = if encrypted {
        img_obj_count
    } else {
        img_obj_count.max(extract_jpegs_with_dims_from_pdf(bytes, 120).len() as u32)
    };

    Ok(PdfSecuritySummary {
        page_count: page_count.max(1),
        encrypted,
        pdf_version,
        title,
        embedded_image_count,
    })
}

fn derive_pdf_rc4_file_key(
    password: &[u8],
    o_entry: &[u8],
    permissions: i32,
    file_id: &[u8],
    revision: i64,
    key_len: usize,
    encrypt_metadata: bool,
) -> Vec<u8> {
    let padded = pad_pdf_password(password);
    let mut buf = Vec::with_capacity(32 + o_entry.len() + 4 + file_id.len() + 4);
    buf.extend_from_slice(&padded);
    buf.extend_from_slice(o_entry);
    buf.extend_from_slice(&permissions.to_le_bytes());
    buf.extend_from_slice(file_id);
    if revision >= 4 && !encrypt_metadata {
        buf.extend_from_slice(&[0xFF, 0xFF, 0xFF, 0xFF]);
    }
    let mut digest = md5_digest(&buf);
    if revision >= 3 {
        for _ in 0..50 {
            digest = md5_digest(&digest[..key_len]);
        }
    }
    digest[..key_len].to_vec()
}

fn verify_pdf_user_key(file_key: &[u8], u_entry: &[u8], file_id: &[u8], revision: i64) -> bool {
    if revision == 2 {
        let computed = stream_cipher_transform(file_key, &PDF_PASSWORD_PADDING);
        u_entry.len() >= 32 && computed[..32] == u_entry[..32]
    } else {
        let mut seed = Vec::with_capacity(32 + file_id.len());
        seed.extend_from_slice(&PDF_PASSWORD_PADDING);
        seed.extend_from_slice(file_id);
        let u_hash = md5_digest(&seed);
        let mut enc = stream_cipher_transform(file_key, &u_hash);
        for round in 1u8..=19 {
            let rkey: Vec<u8> = file_key.iter().map(|&b| b ^ round).collect();
            enc = stream_cipher_transform(&rkey, &enc);
        }
        u_entry.len() >= 16 && enc[..16] == u_entry[..16]
    }
}

fn recover_user_pwd_from_owner(
    owner_pwd: &[u8],
    o_entry: &[u8],
    revision: i64,
    key_len: usize,
) -> Vec<u8> {
    let padded = pad_pdf_password(owner_pwd);
    let mut digest = md5_digest(&padded);
    if revision >= 3 {
        for _ in 0..50 {
            digest = md5_digest(&digest);
        }
    }
    let owner_key = &digest[..key_len];
    if revision == 2 {
        stream_cipher_transform(owner_key, o_entry)
    } else {
        let mut cur = o_entry.to_vec();
        for round in (0u8..=19).rev() {
            let rkey: Vec<u8> = owner_key.iter().map(|&b| b ^ round).collect();
            cur = stream_cipher_transform(&rkey, &cur);
        }
        cur
    }
}

fn derive_pdf_object_key(file_key: &[u8], obj_num: u32, gen_num: u16) -> Vec<u8> {
    let mut seed = Vec::with_capacity(file_key.len() + 5);
    seed.extend_from_slice(file_key);
    seed.push((obj_num & 0xFF) as u8);
    seed.push(((obj_num >> 8) & 0xFF) as u8);
    seed.push(((obj_num >> 16) & 0xFF) as u8);
    seed.push((gen_num & 0xFF) as u8);
    seed.push(((gen_num >> 8) & 0xFF) as u8);
    let hash = md5_digest(&seed);
    let obj_key_len = (file_key.len() + 5).min(16);
    hash[..obj_key_len].to_vec()
}

fn transform_pdf_dict_strings(dict: &[u8], obj_key: &[u8], hex_only: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(dict.len() + 32);
    let mut i = 0usize;
    while i < dict.len() {
        let b = dict[i];
        if b == b'%' {
            let start = i;
            while i < dict.len() && dict[i] != b'\n' && dict[i] != b'\r' {
                i += 1;
            }
            out.extend_from_slice(&dict[start..i]);
        } else if b == b'(' {
            if let Some((raw, end)) = parse_pdf_literal_string(dict, i) {
                let transformed = stream_cipher_transform(obj_key, &raw);
                write_pdf_encoded_string(&mut out, &transformed, hex_only);
                i = end;
            } else {
                out.push(b);
                i += 1;
            }
        } else if b == b'<' && dict.get(i + 1) != Some(&b'<') {
            if let Some((raw, end)) = parse_pdf_hex_string(dict, i) {
                let transformed = stream_cipher_transform(obj_key, &raw);
                write_pdf_encoded_string(&mut out, &transformed, hex_only);
                i = end;
            } else {
                out.push(b);
                i += 1;
            }
        } else {
            out.push(b);
            i += 1;
        }
    }
    out
}

fn write_pdf_encoded_string(out: &mut Vec<u8>, bytes: &[u8], force_hex: bool) {
    if !force_hex
        && bytes
            .iter()
            .all(|&b| (0x20..=0x7E).contains(&b) && b != b'\\' && b != b'(' && b != b')')
    {
        out.push(b'(');
        out.extend_from_slice(bytes);
        out.push(b')');
    } else {
        out.push(b'<');
        out.extend_from_slice(hex_upper(bytes).as_bytes());
        out.push(b'>');
    }
}

fn rewrite_stream_dict_length(dict: &[u8], new_len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(dict.len() + 24);
    let mut replaced = false;
    let mut i = 0usize;
    while i < dict.len() {
        let b = dict[i];
        if b == b'(' {
            if let Some((_, end)) = parse_pdf_literal_string(dict, i) {
                out.extend_from_slice(&dict[i..end]);
                i = end;
                continue;
            }
        } else if b == b'<' && dict.get(i + 1) != Some(&b'<') {
            if let Some((_, end)) = parse_pdf_hex_string(dict, i) {
                out.extend_from_slice(&dict[i..end]);
                i = end;
                continue;
            }
        } else if b == b'/' && !replaced {
            let mut end = i + 1;
            while end < dict.len() && !is_pdf_delim(dict[end]) {
                end += 1;
            }
            if &dict[i..end] == b"/Length" {
                let val_start = skip_pdf_ws_and_comments(dict, end);
                if let Some((_, p1)) = parse_pdf_int(dict, val_start) {
                    let p2 = skip_pdf_ws_and_comments(dict, p1);
                    let mut val_end = p1;
                    if let Some((_, p3)) = parse_pdf_uint(dict, p2) {
                        let p4 = skip_pdf_ws_and_comments(dict, p3);
                        if dict.get(p4) == Some(&b'R') {
                            val_end = p4 + 1;
                        }
                    }
                    let _ = write!(out, "/Length {new_len}");
                    i = val_end;
                    replaced = true;
                    continue;
                }
            }
            out.extend_from_slice(&dict[i..end]);
            i = end;
            continue;
        }
        out.push(b);
        i += 1;
    }
    out
}

fn serialize_pdf_objects(
    objects: &[PdfIndirectObj],
    root_num: u32,
    info_num: Option<u32>,
    encrypt_obj: Option<(u32, String)>,
    file_id: &[u8; 16],
) -> Vec<u8> {
    let max_id = objects
        .iter()
        .map(|o| o.num)
        .chain(encrypt_obj.as_ref().map(|(id, _)| *id))
        .max()
        .unwrap_or(1) as usize;
    let mut offsets: Vec<Option<usize>> = vec![None; max_id + 1];
    let mut out = Vec::with_capacity(4096);
    out.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");

    for obj in objects {
        offsets[obj.num as usize] = Some(out.len());
        let _ = writeln!(out, "{} 0 obj", obj.num);
        if let Some(ref stream) = obj.stream_bytes {
            let fixed_dict = rewrite_stream_dict_length(&obj.dict_bytes, stream.len());
            out.extend_from_slice(fixed_dict.trim_ascii());
            out.extend_from_slice(b"\nstream\n");
            out.extend_from_slice(stream);
            out.extend_from_slice(b"\nendstream\nendobj\n");
        } else {
            out.extend_from_slice(obj.dict_bytes.trim_ascii());
            out.extend_from_slice(b"\nendobj\n");
        }
    }

    if let Some((enc_id, ref enc_body)) = encrypt_obj {
        offsets[enc_id as usize] = Some(out.len());
        let _ = writeln!(out, "{enc_id} 0 obj\n{enc_body}\nendobj");
    }

    let xref_offset = out.len();
    let _ = writeln!(out, "xref\n0 {}", max_id + 1);
    out.extend_from_slice(b"0000000000 65535 f \n");
    for off_opt in offsets.iter().skip(1) {
        if let Some(off) = off_opt {
            let _ = writeln!(out, "{off:010} 00000 n ");
        } else {
            out.extend_from_slice(b"0000000000 65535 f \n");
        }
    }

    let id_hex = hex_upper(file_id);
    let _ = write!(
        out,
        "trailer\n<< /Size {} /Root {root_num} 0 R",
        max_id + 1
    );
    if let Some(inf) = info_num {
        if offsets.get(inf as usize).copied().flatten().is_some() {
            let _ = write!(out, " /Info {inf} 0 R");
        }
    }
    if let Some((enc_id, _)) = encrypt_obj {
        let _ = write!(out, " /Encrypt {enc_id} 0 R");
    }
    let _ = write!(
        out,
        " /ID [<{id_hex}> <{id_hex}>] >>\nstartxref\n{xref_offset}\n%%EOF\n"
    );
    out
}

/// Decrypts a password-protected PDF (Standard security handler: PDF 1.4 RC4 40/128-bit `R=2/3`,
/// PDF 1.6 `V=4 R=4` AESV2 / V2 crypt filters, PDF 1.7 Ext3 `V=5 R=5` and PDF 2.0 `V=5 R=6`
/// AES-256, inline or indirect `/Encrypt`) and returns a clean, unencrypted PDF. Compressed object
/// streams are expanded so documents using cross-reference streams stay fully readable.
pub fn decrypt_pdf_14_bytes(bytes: &[u8], password: &str) -> Result<Vec<u8>, String> {
    let parsed = parse_pdf_doc(bytes)?;
    let Some(ctx) = derive_crypt_from_parsed_v18(&parsed, password)? else {
        return Ok(bytes.to_vec());
    };

    let root_num = parsed
        .root_num
        .ok_or_else(|| "PDF 缺少 /Root 根目录对象".to_string())?;

    let mut out_objs: std::collections::BTreeMap<u32, PdfIndirectObj> =
        std::collections::BTreeMap::new();
    let mut compressed: Vec<(u32, Vec<u8>)> = Vec::new();
    for (&num, obj) in &parsed.objects {
        if Some(num) == ctx.encrypt_num {
            continue;
        }
        let ty = find_dict_name(&obj.dict_bytes, b"/Type");
        if ty.as_deref() == Some(b"/XRef") {
            continue;
        }
        let is_sig_dict = ty.as_deref() == Some(b"/Sig")
            && find_dict_key_value_pos(&obj.dict_bytes, b"/ByteRange").is_some();
        let dec_dict = if is_sig_dict {
            obj.dict_bytes.clone()
        } else {
            transform_pdf_strings_with_v18(&obj.dict_bytes, |raw| {
                ctx.decrypt_bytes(num, obj.gen, raw, false)
            })
        };
        let is_meta = ty.as_deref() == Some(b"/Metadata");
        let dec_stream = obj.stream_bytes.as_ref().map(|s| {
            if is_meta && !ctx.encrypt_metadata {
                s.clone()
            } else {
                ctx.decrypt_bytes(num, obj.gen, s, true)
            }
        });
        if ty.as_deref() == Some(b"/ObjStm") {
            if let Some(plain) = dec_stream.as_ref() {
                if let Ok(items) = expand_pdf_object_stream_v18(&dec_dict, plain) {
                    compressed.extend(items);
                    continue;
                }
            }
        }
        out_objs.insert(
            num,
            PdfIndirectObj {
                num,
                gen: 0,
                dict_bytes: dec_dict,
                stream_bytes: dec_stream,
            },
        );
    }
    for (num, body) in compressed {
        if Some(num) == ctx.encrypt_num {
            continue;
        }
        out_objs.entry(num).or_insert(PdfIndirectObj {
            num,
            gen: 0,
            dict_bytes: body,
            stream_bytes: None,
        });
    }
    let decrypted_objs: Vec<PdfIndirectObj> = out_objs.into_values().collect();

    let mut fid = [0u8; 16];
    let take = parsed.file_id.len().min(16);
    if take > 0 {
        fid[..take].copy_from_slice(&parsed.file_id[..take]);
    } else {
        fid = md5_digest(&bytes[..bytes.len().min(256)]);
    }

    Ok(serialize_pdf_objects(
        &decrypted_objs,
        root_num,
        parsed.info_num,
        None,
        &fid,
    ))
}

/// Applies standard 128-bit PDF 1.4 open-password encryption to an existing unencrypted PDF.
pub fn encrypt_existing_pdf_bytes(bytes: &[u8], password: &str) -> Result<Vec<u8>, String> {
    let pwd = password.trim();
    if pwd.is_empty() {
        return Err("请先输入要设置的 PDF 打开密码".to_string());
    }

    let parsed = parse_pdf_doc(bytes)?;
    if parsed.encrypt_num.is_some()
        || find_dict_key_value_pos(&parsed.trailer_raw, b"/Encrypt").is_some()
    {
        return Err("该 PDF 已处于密码保护状态，请先解锁后再重新加密".to_string());
    }

    let has_objstm = parsed
        .objects
        .values()
        .any(|o| find_dict_name(&o.dict_bytes, b"/Type").as_deref() == Some(b"/ObjStm"));

    if !has_objstm {
        if let Some(root_num) = parsed.root_num {
            let file_id = md5_digest(&bytes[..bytes.len().min(4096)]);
            let sec = PdfStandardSecurity::derive_rev3_128(pwd, file_id);
            let mut max_id = 0u32;
            let mut enc_objs = Vec::with_capacity(parsed.objects.len());
            for (&num, obj) in &parsed.objects {
                if find_dict_name(&obj.dict_bytes, b"/Type").as_deref() == Some(b"/XRef") {
                    continue;
                }
                max_id = max_id.max(num);
                let obj_key = derive_pdf_object_key(&sec.file_key, obj.num, 0);
                let enc_dict = transform_pdf_dict_strings(&obj.dict_bytes, &obj_key, true);
                let enc_stream = obj
                    .stream_bytes
                    .as_ref()
                    .map(|s| stream_cipher_transform(&obj_key, s));
                enc_objs.push(PdfIndirectObj {
                    num: obj.num,
                    gen: 0,
                    dict_bytes: enc_dict,
                    stream_bytes: enc_stream,
                });
            }
            let enc_id = max_id + 1;
            let enc_dict_body = format!(
                "<< /Filter /Standard /V 2 /R 3 /Length 128 /P {} /O <{}> /U <{}> >>",
                sec.permissions,
                hex_upper(&sec.o_entry),
                hex_upper(&sec.u_entry)
            );
            return Ok(serialize_pdf_objects(
                &enc_objs,
                root_num,
                parsed.info_num,
                Some((enc_id, enc_dict_body)),
                &file_id,
            ));
        }
    }

    let jpegs = extract_jpegs_with_dims_from_pdf(bytes, MAX_DOC_EXPORT_PAGES);
    if jpegs.is_empty() {
        return Err("暂无法直接加密此压缩对象流 PDF，请先转为图片后再加密导出".to_string());
    }
    let refs: Vec<(&[u8], u32, u32)> = jpegs
        .iter()
        .map(|(b, w, h)| (b.as_slice(), *w, *h))
        .collect();
    build_pdf_from_jpegs(&refs, Some(pwd))
}

fn extract_refs_in_bytes(bytes: &[u8], skip_parent_key: bool) -> Vec<u32> {
    let mut refs = Vec::new();
    let mut i = 0usize;
    let mut last_key_is_parent = false;
    while i < bytes.len() {
        let b = bytes[i];
        if is_pdf_ws(b) {
            i += 1;
            continue;
        }
        if b == b'%' {
            while i < bytes.len() && bytes[i] != b'\n' && bytes[i] != b'\r' {
                i += 1;
            }
            continue;
        }
        if b == b'(' {
            if let Some((_, end)) = parse_pdf_literal_string(bytes, i) {
                i = end;
                last_key_is_parent = false;
                continue;
            }
        }
        if b == b'<' && bytes.get(i + 1) != Some(&b'<') {
            if let Some((_, end)) = parse_pdf_hex_string(bytes, i) {
                i = end;
                last_key_is_parent = false;
                continue;
            }
        }
        if b == b'/' {
            let mut end = i + 1;
            while end < bytes.len() && !is_pdf_delim(bytes[end]) {
                end += 1;
            }
            let name = &bytes[i..end];
            last_key_is_parent = skip_parent_key && (name == b"/Parent" || name == b"/P");
            i = end;
            continue;
        }
        if b.is_ascii_digit() {
            if let Some((num, p1)) = parse_pdf_uint(bytes, i) {
                let p2 = skip_pdf_ws_and_comments(bytes, p1);
                if let Some((_, p3)) = parse_pdf_uint(bytes, p2) {
                    let p4 = skip_pdf_ws_and_comments(bytes, p3);
                    if bytes.get(p4) == Some(&b'R')
                        && (p4 + 1 >= bytes.len() || is_pdf_delim(bytes[p4 + 1]))
                    {
                        if !last_key_is_parent {
                            if let Ok(n) = u32::try_from(num) {
                                refs.push(n);
                            }
                        }
                        last_key_is_parent = false;
                        i = p4 + 1;
                        continue;
                    }
                }
                i = p1;
                last_key_is_parent = false;
                continue;
            }
        }
        last_key_is_parent = false;
        i += 1;
    }
    refs
}

fn find_dict_array_refs(dict: &[u8], key: &[u8]) -> Vec<u32> {
    let Some(pos) = find_dict_key_value_pos(dict, key) else {
        return Vec::new();
    };
    if dict.get(pos) != Some(&b'[') {
        return Vec::new();
    }
    let mut depth = 0usize;
    let mut end = pos;
    while end < dict.len() {
        match dict[end] {
            b'[' => depth += 1,
            b']' => {
                depth -= 1;
                if depth == 0 {
                    return extract_refs_in_bytes(&dict[pos + 1..end], false);
                }
            }
            _ => {}
        }
        end += 1;
    }
    Vec::new()
}

fn extract_dict_value_slice(dict: &[u8], key: &[u8]) -> Option<Vec<u8>> {
    let pos = find_dict_key_value_pos(dict, key)?;
    match dict.get(pos) {
        Some(b'[') => {
            let mut depth = 0usize;
            let mut i = pos;
            while i < dict.len() {
                if dict[i] == b'[' {
                    depth += 1;
                } else if dict[i] == b']' {
                    depth -= 1;
                    if depth == 0 {
                        return Some(dict[pos..=i].to_vec());
                    }
                }
                i += 1;
            }
            None
        }
        Some(b'<') if dict.get(pos + 1) == Some(&b'<') => {
            let mut depth = 0usize;
            let mut i = pos;
            while i + 1 < dict.len() {
                if dict[i] == b'<' && dict[i + 1] == b'<' {
                    depth += 1;
                    i += 2;
                } else if dict[i] == b'>' && dict[i + 1] == b'>' {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        return Some(dict[pos..i].to_vec());
                    }
                } else {
                    i += 1;
                }
            }
            None
        }
        _ => {
            if let Some((_, p1)) = parse_pdf_uint(dict, pos) {
                let p2 = skip_pdf_ws_and_comments(dict, p1);
                if let Some((_, p3)) = parse_pdf_uint(dict, p2) {
                    let p4 = skip_pdf_ws_and_comments(dict, p3);
                    if dict.get(p4) == Some(&b'R') {
                        return Some(dict[pos..=p4].to_vec());
                    }
                }
            }
            None
        }
    }
}

type PdfPageRefEntry = (u32, Option<Vec<u8>>, Option<Vec<u8>>);

fn collect_ordered_page_ids(
    doc: &ParsedPdfDoc,
    node_id: u32,
    inherited_mediabox: Option<&[u8]>,
    inherited_resources: Option<&[u8]>,
    visited: &mut std::collections::HashSet<u32>,
    out: &mut Vec<PdfPageRefEntry>,
) {
    if !visited.insert(node_id) {
        return;
    }
    let Some(obj) = doc.objects.get(&node_id) else {
        return;
    };
    let own_mb = extract_dict_value_slice(&obj.dict_bytes, b"/MediaBox");
    let own_res = extract_dict_value_slice(&obj.dict_bytes, b"/Resources");
    let eff_mb = own_mb.as_deref().or(inherited_mediabox);
    let eff_res = own_res.as_deref().or(inherited_resources);

    let ty = find_dict_name(&obj.dict_bytes, b"/Type");
    if ty.as_deref() == Some(b"/Page") {
        out.push((
            node_id,
            if own_mb.is_none() {
                eff_mb.map(|s| s.to_vec())
            } else {
                None
            },
            if own_res.is_none() {
                eff_res.map(|s| s.to_vec())
            } else {
                None
            },
        ));
    } else {
        let kids = find_dict_array_refs(&obj.dict_bytes, b"/Kids");
        for kid in kids {
            collect_ordered_page_ids(doc, kid, eff_mb, eff_res, visited, out);
        }
    }
}

fn inject_page_inherited_entries(
    dict: &[u8],
    missing_mediabox: Option<&[u8]>,
    missing_resources: Option<&[u8]>,
) -> Vec<u8> {
    if missing_mediabox.is_none() && missing_resources.is_none() {
        return dict.to_vec();
    }
    let Some(pos) = dict.windows(2).rposition(|w| w == b">>") else {
        return dict.to_vec();
    };
    let mut out = Vec::with_capacity(dict.len() + 128);
    out.extend_from_slice(&dict[..pos]);
    if let Some(mb) = missing_mediabox {
        out.extend_from_slice(b" /MediaBox ");
        out.extend_from_slice(mb);
    }
    if let Some(res) = missing_resources {
        out.extend_from_slice(b" /Resources ");
        out.extend_from_slice(res);
    }
    out.extend_from_slice(&dict[pos..]);
    out
}

fn remap_pdf_dict_refs(
    dict: &[u8],
    id_map: &std::collections::HashMap<u32, u32>,
    force_parent_id: Option<u32>,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(dict.len() + 32);
    let mut i = 0usize;
    let mut in_parent_key = false;
    while i < dict.len() {
        let b = dict[i];
        if b == b'%' {
            let start = i;
            while i < dict.len() && dict[i] != b'\n' && dict[i] != b'\r' {
                i += 1;
            }
            out.extend_from_slice(&dict[start..i]);
            continue;
        }
        if b == b'(' {
            if let Some((_, end)) = parse_pdf_literal_string(dict, i) {
                out.extend_from_slice(&dict[i..end]);
                i = end;
                in_parent_key = false;
                continue;
            }
        }
        if b == b'<' && dict.get(i + 1) != Some(&b'<') {
            if let Some((_, end)) = parse_pdf_hex_string(dict, i) {
                out.extend_from_slice(&dict[i..end]);
                i = end;
                in_parent_key = false;
                continue;
            }
        }
        if b == b'/' {
            let mut end = i + 1;
            while end < dict.len() && !is_pdf_delim(dict[end]) {
                end += 1;
            }
            let name = &dict[i..end];
            in_parent_key = force_parent_id.is_some() && name == b"/Parent";
            out.extend_from_slice(name);
            i = end;
            continue;
        }
        if b.is_ascii_digit() && (i == 0 || is_pdf_delim(dict[i - 1])) {
            if let Some((num, p1)) = parse_pdf_uint(dict, i) {
                let p2 = skip_pdf_ws_and_comments(dict, p1);
                if let Some((_, p3)) = parse_pdf_uint(dict, p2) {
                    let p4 = skip_pdf_ws_and_comments(dict, p3);
                    if dict.get(p4) == Some(&b'R')
                        && (p4 + 1 >= dict.len() || is_pdf_delim(dict[p4 + 1]))
                    {
                        if in_parent_key {
                            if let Some(pid) = force_parent_id {
                                let _ = write!(out, "{pid} 0 R");
                            }
                        } else if let Ok(old_id) = u32::try_from(num) {
                            if let Some(&new_id) = id_map.get(&old_id) {
                                let _ = write!(out, "{new_id} 0 R");
                            } else {
                                out.extend_from_slice(b"null");
                            }
                        }
                        in_parent_key = false;
                        i = p4 + 1;
                        continue;
                    }
                }
                out.extend_from_slice(&dict[i..p1]);
                in_parent_key = false;
                i = p1;
                continue;
            }
        }
        if !is_pdf_ws(b) {
            in_parent_key = false;
        }
        out.push(b);
        i += 1;
    }
    out
}

type PdfPageOverrideMap = std::collections::HashMap<u32, (Option<Vec<u8>>, Option<Vec<u8>>)>;

fn assemble_pages_from_parsed_docs(
    selections: &[(&ParsedPdfDoc, Vec<PdfPageRefEntry>)],
) -> Result<Vec<u8>, String> {
    let mut next_id = 3u32;
    let mut final_objects: Vec<PdfIndirectObj> = Vec::new();
    let mut new_page_ids: Vec<u32> = Vec::new();

    for (doc, chosen_pages) in selections {
        let mut id_map: std::collections::HashMap<u32, u32> = std::collections::HashMap::new();
        let mut work_queue: std::collections::VecDeque<u32> = std::collections::VecDeque::new();
        let mut page_overrides: PdfPageOverrideMap = PdfPageOverrideMap::new();

        for (pid, mb, res) in chosen_pages {
            if !id_map.contains_key(pid) {
                let assigned = next_id;
                next_id += 1;
                id_map.insert(*pid, assigned);
                work_queue.push_back(*pid);
                page_overrides.insert(*pid, (mb.clone(), res.clone()));
            }
            if let Some(&mapped_pid) = id_map.get(pid) {
                new_page_ids.push(mapped_pid);
            }
        }

        let mut ordered_old_ids: Vec<u32> = Vec::new();
        let mut visited: std::collections::HashSet<u32> = std::collections::HashSet::new();
        while let Some(old_id) = work_queue.pop_front() {
            if !visited.insert(old_id) {
                continue;
            }
            ordered_old_ids.push(old_id);
            if let Some(obj) = doc.objects.get(&old_id) {
                let dict_with_inh = if let Some((mb, res)) = page_overrides.get(&old_id) {
                    inject_page_inherited_entries(&obj.dict_bytes, mb.as_deref(), res.as_deref())
                } else {
                    obj.dict_bytes.clone()
                };
                for ref_id in extract_refs_in_bytes(&dict_with_inh, true) {
                    if doc.objects.contains_key(&ref_id) && !id_map.contains_key(&ref_id) {
                        let assigned = next_id;
                        next_id += 1;
                        id_map.insert(ref_id, assigned);
                        work_queue.push_back(ref_id);
                    }
                }
            }
        }

        for old_id in ordered_old_ids {
            let Some(obj) = doc.objects.get(&old_id) else {
                continue;
            };
            let new_num = id_map[&old_id];
            let is_page = page_overrides.contains_key(&old_id);
            let base_dict = if let Some((mb, res)) = page_overrides.get(&old_id) {
                inject_page_inherited_entries(&obj.dict_bytes, mb.as_deref(), res.as_deref())
            } else {
                obj.dict_bytes.clone()
            };
            let remapped_dict = remap_pdf_dict_refs(
                &base_dict,
                &id_map,
                if is_page { Some(2) } else { None },
            );
            final_objects.push(PdfIndirectObj {
                num: new_num,
                gen: 0,
                dict_bytes: remapped_dict,
                stream_bytes: obj.stream_bytes.clone(),
            });
        }
    }

    if new_page_ids.is_empty() {
        return Err("未能提取到有效的 PDF 页面".to_string());
    }

    let mut kids_str = String::new();
    for (idx, pid) in new_page_ids.iter().enumerate() {
        if idx > 0 {
            kids_str.push(' ');
        }
        let _ = write!(kids_str, "{pid} 0 R");
    }

    let mut all_objs = Vec::with_capacity(final_objects.len() + 2);
    all_objs.push(PdfIndirectObj {
        num: 1,
        gen: 0,
        dict_bytes: b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        stream_bytes: None,
    });
    all_objs.push(PdfIndirectObj {
        num: 2,
        gen: 0,
        dict_bytes: format!(
            "<< /Type /Pages /Kids [{kids_str}] /Count {} >>",
            new_page_ids.len()
        )
        .into_bytes(),
        stream_bytes: None,
    });
    all_objs.extend(final_objects);

    let file_id = md5_digest(format!("PinShotPdfAsm:{}", new_page_ids.len()).as_bytes());
    Ok(serialize_pdf_objects(&all_objs, 1, None, None, &file_id))
}

fn extract_pages_for_doc(doc: &ParsedPdfDoc) -> Vec<PdfPageRefEntry> {
    let mut pages = Vec::new();
    if let Some(root_id) = doc.root_num {
        if let Some(root_obj) = doc.objects.get(&root_id) {
            if let Some(pages_root_id) = find_dict_ref(&root_obj.dict_bytes, b"/Pages") {
                let mut visited = std::collections::HashSet::new();
                collect_ordered_page_ids(doc, pages_root_id, None, None, &mut visited, &mut pages);
            }
        }
    }
    if pages.is_empty() {
        for (&num, obj) in &doc.objects {
            if find_dict_name(&obj.dict_bytes, b"/Type").as_deref() == Some(b"/Page") {
                pages.push((num, None, None));
            }
        }
    }
    pages
}

/// Splits a PDF document by a human-readable page range expression (e.g. `"1-3, 5"`).
pub fn split_pdf_by_range_bytes(bytes: &[u8], page_range_spec: &str) -> Result<Vec<u8>, String> {
    let parsed = parse_pdf_doc(bytes)?;
    if parsed.encrypt_num.is_some()
        || find_dict_key_value_pos(&parsed.trailer_raw, b"/Encrypt").is_some()
    {
        return Err("该 PDF 已加密，请先使用「PDF 解锁」后再执行拆分".to_string());
    }

    let pages = extract_pages_for_doc(&parsed);
    if !pages.is_empty() {
        let selected_indices = parse_pdf_page_range(page_range_spec, pages.len());
        if selected_indices.is_empty() {
            return Err(format!(
                "页码范围「{page_range_spec}」无效或超出总页数（共 {} 页）",
                pages.len()
            ));
        }
        let chosen: Vec<PdfPageRefEntry> =
            selected_indices.into_iter().map(|i| pages[i].clone()).collect();
        return assemble_pages_from_parsed_docs(&[(&parsed, chosen)]);
    }

    let jpegs = extract_jpegs_with_dims_from_pdf(bytes, MAX_DOC_EXPORT_PAGES);
    if jpegs.is_empty() {
        return Err("未能识别到可拆分的 PDF 页面结构".to_string());
    }
    let selected = parse_pdf_page_range(page_range_spec, jpegs.len());
    if selected.is_empty() {
        return Err(format!(
            "页码范围「{page_range_spec}」无效或超出总页数（共 {} 页）",
            jpegs.len()
        ));
    }
    let refs: Vec<(&[u8], u32, u32)> = selected
        .into_iter()
        .map(|i| (jpegs[i].0.as_slice(), jpegs[i].1, jpegs[i].2))
        .collect();
    build_pdf_from_jpegs(&refs, None)
}

/// Merges multiple PDF documents into a single clean PDF 1.4 file preserving page order.
pub fn merge_pdfs_bytes(pdf_slices: &[&[u8]]) -> Result<Vec<u8>, String> {
    if pdf_slices.is_empty() {
        return Err("请至少选择 1 份 PDF 文档进行合并".to_string());
    }
    let mut parsed_docs = Vec::with_capacity(pdf_slices.len());
    let mut all_have_pages = true;

    for (idx, &slice) in pdf_slices.iter().enumerate() {
        let doc = parse_pdf_doc(slice)
            .map_err(|e| format!("第 {} 份 PDF 解析失败：{e}", idx + 1))?;
        if doc.encrypt_num.is_some()
            || find_dict_key_value_pos(&doc.trailer_raw, b"/Encrypt").is_some()
        {
            return Err(format!(
                "第 {} 份 PDF 已设置打开密码，请先解锁后再合并",
                idx + 1
            ));
        }
        let pages = extract_pages_for_doc(&doc);
        if pages.is_empty() {
            all_have_pages = false;
        }
        parsed_docs.push((doc, pages));
    }

    if all_have_pages {
        let selections: Vec<(&ParsedPdfDoc, Vec<PdfPageRefEntry>)> = parsed_docs
            .iter()
            .map(|(doc, pages)| (doc, pages.clone()))
            .collect();
        return assemble_pages_from_parsed_docs(&selections);
    }

    let mut all_jpegs = Vec::new();
    for &slice in pdf_slices {
        all_jpegs.extend(extract_jpegs_with_dims_from_pdf(slice, MAX_DOC_EXPORT_PAGES));
    }
    if all_jpegs.is_empty() {
        return Err("未能从待合并 PDF 中读取有效页面".to_string());
    }
    let capped = all_jpegs.len().min(MAX_DOC_EXPORT_PAGES);
    let refs: Vec<(&[u8], u32, u32)> = all_jpegs[..capped]
        .iter()
        .map(|(b, w, h)| (b.as_slice(), *w, *h))
        .collect();
    build_pdf_from_jpegs(&refs, None)
}

/// Re-compresses embedded PDF page images to `jpeg_quality` and applies an optional diagonal
/// anti-theft watermark. Also supports clean rewriting & lightweight watermark overlay for text PDFs.
pub fn compress_and_watermark_pdf_bytes(
    bytes: &[u8],
    jpeg_quality: u8,
    watermark_text: &str,
) -> Result<Vec<u8>, String> {
    let parsed = parse_pdf_doc(bytes)?;
    if parsed.encrypt_num.is_some()
        || find_dict_key_value_pos(&parsed.trailer_raw, b"/Encrypt").is_some()
    {
        return Err("该 PDF 已加密，请先解锁后再执行压缩或加水印".to_string());
    }

    let q = jpeg_quality.clamp(25, 95);
    let wm = watermark_text.trim();
    let jpegs = extract_jpegs_with_dims_from_pdf(bytes, MAX_DOC_EXPORT_PAGES);

    if !jpegs.is_empty() {
        let mut rebuilt: Vec<(Vec<u8>, u32, u32)> = Vec::with_capacity(jpegs.len());
        for (jpg, _, _) in &jpegs {
            let img = image::load_from_memory_with_format(jpg, image::ImageFormat::Jpeg)
                .map_err(|e| format!("解码 PDF 内嵌页面图像失败: {e}"))?;
            let rgba_img = img.to_rgba8();
            let (w, h) = (rgba_img.width(), rgba_img.height());
            let mut rgba = rgba_img.into_raw();
            if !wm.is_empty() {
                apply_signature_and_watermark_rgba(&mut rgba, w, h, &[], wm);
            }
            let compressed = encode_rgba_to_jpeg(&rgba, w, h, q)?;
            rebuilt.push((compressed, w, h));
        }
        let refs: Vec<(&[u8], u32, u32)> = rebuilt
            .iter()
            .map(|(b, w, h)| (b.as_slice(), *w, *h))
            .collect();
        return build_pdf_from_jpegs(&refs, None);
    }

    let pages = extract_pages_for_doc(&parsed);
    if pages.is_empty() {
        return Err("未在 PDF 中找到可处理的页面内容".to_string());
    }

    if wm.is_empty() {
        return assemble_pages_from_parsed_docs(&[(&parsed, pages)]);
    }

    let base_bytes = assemble_pages_from_parsed_docs(&[(&parsed, pages)])?;
    let mut clean_doc = parse_pdf_doc(&base_bytes)?;

    let mask_w = 296usize;
    let mask_h = 420usize;
    let mut wm_canvas = vec![255u8; mask_w * mask_h * 4];
    stamp_diagonal_watermark_rgba(&mut wm_canvas, mask_w, mask_h, wm);
    let row_bytes = mask_w.div_ceil(8);
    let mut mask_bits = vec![0xFFu8; row_bytes * mask_h];
    for y in 0..mask_h {
        for x in 0..mask_w {
            let o = (y * mask_w + x) * 4;
            if wm_canvas[o] < 245 {
                mask_bits[y * row_bytes + (x / 8)] &= !(1u8 << (7 - (x % 8)));
            }
        }
    }

    let max_id = clean_doc.objects.keys().copied().max().unwrap_or(2);
    let mask_obj_id = max_id + 1;
    let mut next_content_id = max_id + 2;

    clean_doc.objects.insert(
        mask_obj_id,
        PdfIndirectObj {
            num: mask_obj_id,
            gen: 0,
            dict_bytes: format!(
                "<< /Type /XObject /Subtype /Image /Width {mask_w} /Height {mask_h} /BitsPerComponent 1 /ImageMask true /Length {} >>",
                mask_bits.len()
            )
            .into_bytes(),
            stream_bytes: Some(mask_bits),
        },
    );

    let page_ids: Vec<u32> = clean_doc
        .objects
        .iter()
        .filter(|(_, o)| find_dict_name(&o.dict_bytes, b"/Type").as_deref() == Some(b"/Page"))
        .map(|(&id, _)| id)
        .collect();

    let mut extra_objs: Vec<PdfIndirectObj> = Vec::new();
    for pid in page_ids {
        let Some(page_obj) = clean_doc.objects.get_mut(&pid) else {
            continue;
        };
        let wm_stream_id = next_content_id;
        next_content_id += 1;
        let wm_cmd =
            b"q\n0.52 0.58 0.66 rg\n595.28 0 0 841.89 0 0 cm\n/PinWm Do\nQ\n".to_vec();
        extra_objs.push(PdfIndirectObj {
            num: wm_stream_id,
            gen: 0,
            dict_bytes: format!("<< /Length {} >>", wm_cmd.len()).into_bytes(),
            stream_bytes: Some(wm_cmd),
        });

        let mut dict_str = String::from_utf8_lossy(&page_obj.dict_bytes).into_owned();
        if let Some(xo_pos) = dict_str.find("/XObject") {
            if let Some(open_rel) = dict_str[xo_pos..].find("<<") {
                let ins = xo_pos + open_rel + 2;
                dict_str.insert_str(ins, &format!(" /PinWm {mask_obj_id} 0 R "));
            }
        } else if let Some(res_pos) = dict_str.find("/Resources") {
            if let Some(open_rel) = dict_str[res_pos..].find("<<") {
                let ins = res_pos + open_rel + 2;
                dict_str.insert_str(ins, &format!(" /XObject << /PinWm {mask_obj_id} 0 R >> "));
            }
        } else if let Some(close_pos) = dict_str.rfind(">>") {
            dict_str.insert_str(
                close_pos,
                &format!(" /Resources << /XObject << /PinWm {mask_obj_id} 0 R >> >> "),
            );
        }

        if let Some(old_c) = find_dict_ref(&page_obj.dict_bytes, b"/Contents") {
            let needle = format!("{old_c} 0 R");
            if let Some(c_pos) = dict_str.find(&needle) {
                dict_str.replace_range(
                    c_pos..c_pos + needle.len(),
                    &format!("[{old_c} 0 R {wm_stream_id} 0 R]"),
                );
            }
        } else if let Some(c_key) = dict_str.find("/Contents") {
            if let Some(br_rel) = dict_str[c_key..].find(']') {
                let ins = c_key + br_rel;
                dict_str.insert_str(ins, &format!(" {wm_stream_id} 0 R"));
            }
        }
        page_obj.dict_bytes = dict_str.into_bytes();
    }

    for eo in extra_objs {
        clean_doc.objects.insert(eo.num, eo);
    }

    let ordered: Vec<PdfIndirectObj> = clean_doc.objects.into_values().collect();
    let fid = md5_digest(b"PinShotPdfWm");
    Ok(serialize_pdf_objects(&ordered, 1, None, None, &fid))
}

// =============================================================================
// v1.18 Item 11 — Modern PDF Standard Security (RC4 / AESV2 / AESV3 R5 & R6)
// =============================================================================

/// Per-object cipher resolved from the standard security handler crypt filters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PdfCryptMethodV18 {
    Identity,
    Rc4,
    AesV2,
    AesV3,
}

/// Unlocked PDF standard-security context able to decrypt / encrypt individual object
/// strings and streams (ISO 32000-1 §7.6 and ISO 32000-2 §7.6.4).
#[derive(Debug, Clone)]
pub struct PdfCryptContextV18 {
    pub file_key: Vec<u8>,
    pub v: i64,
    pub r: i64,
    pub stream_method: PdfCryptMethodV18,
    pub string_method: PdfCryptMethodV18,
    pub encrypt_num: Option<u32>,
    pub encrypt_metadata: bool,
}

static PDF_V18_IV_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn derive_pdf_aes_iv_v18(key: &[u8], obj_num: u32, gen: u16, data: &[u8]) -> [u8; 16] {
    use sha2::{Digest, Sha256};
    let counter = PDF_V18_IV_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut h = Sha256::new();
    h.update(b"PinShotPdfAesIvV18");
    h.update(key);
    h.update(obj_num.to_le_bytes());
    h.update(gen.to_le_bytes());
    h.update(counter.to_le_bytes());
    h.update(nanos.to_le_bytes());
    h.update(Sha256::digest(data));
    let digest = h.finalize();
    let mut iv = [0u8; 16];
    iv.copy_from_slice(&digest[..16]);
    iv
}

impl PdfCryptContextV18 {
    fn method_for(&self, is_stream: bool) -> PdfCryptMethodV18 {
        if is_stream {
            self.stream_method
        } else {
            self.string_method
        }
    }

    fn object_key(&self, obj_num: u32, gen: u16, method: PdfCryptMethodV18) -> Vec<u8> {
        if method == PdfCryptMethodV18::AesV3 {
            return self.file_key.clone();
        }
        let mut seed = Vec::with_capacity(self.file_key.len() + 9);
        seed.extend_from_slice(&self.file_key);
        seed.push((obj_num & 0xFF) as u8);
        seed.push(((obj_num >> 8) & 0xFF) as u8);
        seed.push(((obj_num >> 16) & 0xFF) as u8);
        seed.push((gen & 0xFF) as u8);
        seed.push(((gen >> 8) & 0xFF) as u8);
        if method == PdfCryptMethodV18::AesV2 {
            seed.extend_from_slice(b"sAlT");
        }
        let hash = md5_digest(&seed);
        let n = (self.file_key.len() + 5).min(16);
        hash[..n].to_vec()
    }

    /// Decrypts one string (`is_stream = false`) or stream payload of object `obj_num gen`.
    pub fn decrypt_bytes(&self, obj_num: u32, gen: u16, data: &[u8], is_stream: bool) -> Vec<u8> {
        let method = self.method_for(is_stream);
        match method {
            PdfCryptMethodV18::Identity => data.to_vec(),
            PdfCryptMethodV18::Rc4 => {
                stream_cipher_transform(&self.object_key(obj_num, gen, method), data)
            }
            PdfCryptMethodV18::AesV2 | PdfCryptMethodV18::AesV3 => {
                if data.len() < 32 {
                    return Vec::new();
                }
                let key = self.object_key(obj_num, gen, method);
                let (iv, body) = data.split_at(16);
                let usable = body.len() - body.len() % 16;
                crate::doc_v17_deep::aes_cbc_decrypt_pkcs7_lenient(&key, iv, &body[..usable])
                    .unwrap_or_default()
            }
        }
    }

    /// Encrypts one string (`is_stream = false`) or stream payload of object `obj_num gen`
    /// (AES variants prepend a fresh 16-byte IV and apply PKCS#7 padding).
    pub fn encrypt_bytes(&self, obj_num: u32, gen: u16, data: &[u8], is_stream: bool) -> Vec<u8> {
        let method = self.method_for(is_stream);
        match method {
            PdfCryptMethodV18::Identity => data.to_vec(),
            PdfCryptMethodV18::Rc4 => {
                stream_cipher_transform(&self.object_key(obj_num, gen, method), data)
            }
            PdfCryptMethodV18::AesV2 | PdfCryptMethodV18::AesV3 => {
                let key = self.object_key(obj_num, gen, method);
                let iv = derive_pdf_aes_iv_v18(&key, obj_num, gen, data);
                match crate::doc_v17_deep::aes_cbc_encrypt_pkcs7(&key, &iv, data) {
                    Ok(ct) => {
                        let mut out = Vec::with_capacity(ct.len() + 16);
                        out.extend_from_slice(&iv);
                        out.extend_from_slice(&ct);
                        out
                    }
                    Err(_) => data.to_vec(),
                }
            }
        }
    }
}

/// ISO 32000-2 Algorithm 2.B (R6) iterative SHA-256/384/512 + AES-128-CBC hardened hash,
/// or plain SHA-256 for Adobe Extension Level 3 (R5).
fn pdf_r6_hash_v18(password: &[u8], salt: &[u8], udata: &[u8], revision: i64) -> Result<[u8; 32], String> {
    use sha2::{Digest, Sha256, Sha384, Sha512};
    let mut h = Sha256::new();
    h.update(password);
    h.update(salt);
    h.update(udata);
    let mut k: Vec<u8> = h.finalize().to_vec();
    if revision >= 6 {
        let mut round = 0usize;
        let mut last_e = 0u8;
        while round < 64 || usize::from(last_e) + 32 > round {
            let mut k1 = Vec::with_capacity((password.len() + k.len() + udata.len()) * 64);
            for _ in 0..64 {
                k1.extend_from_slice(password);
                k1.extend_from_slice(&k);
                k1.extend_from_slice(udata);
            }
            let e = crate::doc_v17_deep::aes_cbc_encrypt_nopad(&k[..16], &k[16..32], &k1)?;
            let sum: u32 = e[..16].iter().map(|&b| u32::from(b)).sum();
            k = match sum % 3 {
                0 => Sha256::digest(&e).to_vec(),
                1 => Sha384::digest(&e).to_vec(),
                _ => Sha512::digest(&e).to_vec(),
            };
            last_e = e.last().copied().unwrap_or(0);
            round += 1;
            if round > 4096 {
                break;
            }
        }
    }
    let mut out = [0u8; 32];
    out.copy_from_slice(&k[..32]);
    Ok(out)
}

fn unlock_pdf_aes256_file_key_v18(
    pwd: &[u8],
    o_entry: &[u8],
    u_entry: &[u8],
    enc: &[u8],
    revision: i64,
) -> Result<Option<Vec<u8>>, String> {
    if o_entry.len() < 48 || u_entry.len() < 48 {
        return Err("PDF 高强度加密字典 /O 或 /U 长度无效".to_string());
    }
    let zero_iv = [0u8; 16];
    let owner_hash = pdf_r6_hash_v18(pwd, &o_entry[32..40], &u_entry[..48], revision)?;
    if owner_hash[..] == o_entry[..32] {
        if let Some(oe) = find_dict_string_bytes(enc, b"/OE").filter(|x| x.len() >= 32) {
            let ik = pdf_r6_hash_v18(pwd, &o_entry[40..48], &u_entry[..48], revision)?;
            return crate::doc_v17_deep::aes_cbc_decrypt_nopad(&ik, &zero_iv, &oe[..32]).map(Some);
        }
    }
    let user_hash = pdf_r6_hash_v18(pwd, &u_entry[32..40], &[], revision)?;
    if user_hash[..] == u_entry[..32] {
        if let Some(ue) = find_dict_string_bytes(enc, b"/UE").filter(|x| x.len() >= 32) {
            let ik = pdf_r6_hash_v18(pwd, &u_entry[40..48], &[], revision)?;
            return crate::doc_v17_deep::aes_cbc_decrypt_nopad(&ik, &zero_iv, &ue[..32]).map(Some);
        }
    }
    Ok(None)
}

fn resolve_pdf_crypt_filter_v18(
    enc: &[u8],
    key: &[u8],
    fallback: PdfCryptMethodV18,
) -> PdfCryptMethodV18 {
    let Some(name) = find_dict_name(enc, key) else {
        return PdfCryptMethodV18::Identity;
    };
    if name.as_slice() == b"/Identity" {
        return PdfCryptMethodV18::Identity;
    }
    let cfm = extract_dict_value_slice(enc, b"/CF")
        .and_then(|cf| extract_dict_value_slice(&cf, &name))
        .and_then(|sub| find_dict_name(&sub, b"/CFM"));
    match cfm.as_deref() {
        Some(b"/V2") => PdfCryptMethodV18::Rc4,
        Some(b"/AESV2") => PdfCryptMethodV18::AesV2,
        Some(b"/AESV3") => PdfCryptMethodV18::AesV3,
        Some(b"/None") => PdfCryptMethodV18::Identity,
        _ => fallback,
    }
}

fn locate_pdf_encrypt_dict_v18(parsed: &ParsedPdfDoc) -> Option<(Vec<u8>, Option<u32>)> {
    if let Some(id) = parsed.encrypt_num {
        if let Some(obj) = parsed.objects.get(&id) {
            return Some((obj.dict_bytes.clone(), Some(id)));
        }
    }
    if let Some(inline) = extract_dict_value_slice(&parsed.trailer_raw, b"/Encrypt") {
        if inline.starts_with(b"<<") {
            return Some((inline, None));
        }
    }
    for obj in parsed.objects.values() {
        if find_dict_name(&obj.dict_bytes, b"/Type").as_deref() == Some(b"/XRef") {
            if let Some(inline) = extract_dict_value_slice(&obj.dict_bytes, b"/Encrypt") {
                if inline.starts_with(b"<<") {
                    return Some((inline, None));
                }
            }
        }
    }
    None
}

fn derive_crypt_from_parsed_v18(
    parsed: &ParsedPdfDoc,
    password: &str,
) -> Result<Option<PdfCryptContextV18>, String> {
    let Some((enc, encrypt_num)) = locate_pdf_encrypt_dict_v18(parsed) else {
        return Ok(None);
    };
    if let Some(filter) = find_dict_name(&enc, b"/Filter") {
        if filter.as_slice() != b"/Standard" {
            return Err("该 PDF 使用数字证书或第三方安全插件加密，暂不支持使用密码解锁".to_string());
        }
    }
    let v = find_dict_direct_int(&enc, b"/V").unwrap_or(0);
    let r = find_dict_direct_int(&enc, b"/R").unwrap_or(0);
    let o_entry = find_dict_string_bytes(&enc, b"/O")
        .ok_or_else(|| "PDF 加密字典缺少 /O 字段".to_string())?;
    let u_entry = find_dict_string_bytes(&enc, b"/U")
        .ok_or_else(|| "PDF 加密字典缺少 /U 字段".to_string())?;
    let encrypt_metadata = find_dict_key_value_pos(&enc, b"/EncryptMetadata")
        .is_none_or(|pos| !enc[pos..].starts_with(b"false"));
    let pwd_bytes = password.as_bytes();

    let (file_key, default_method) = match r {
        2..=4 => {
            let key_len = if r == 2 {
                5
            } else if v >= 4 {
                16
            } else {
                usize::try_from(find_dict_direct_int(&enc, b"/Length").unwrap_or(40) / 8)
                    .unwrap_or(5)
                    .clamp(5, 16)
            };
            let permissions = find_dict_direct_int(&enc, b"/P").unwrap_or(-4) as i32;
            let try_user = |pwd: &[u8]| -> Option<Vec<u8>> {
                let k = derive_pdf_rc4_file_key(
                    pwd,
                    &o_entry,
                    permissions,
                    &parsed.file_id,
                    r,
                    key_len,
                    encrypt_metadata,
                );
                verify_pdf_user_key(&k, &u_entry, &parsed.file_id, r).then_some(k)
            };
            let found = try_user(pwd_bytes)
                .or_else(|| {
                    let recovered = recover_user_pwd_from_owner(pwd_bytes, &o_entry, r, key_len);
                    try_user(&recovered)
                })
                .or_else(|| try_user(b""));
            let key = found.ok_or_else(|| "PDF 密码不正确，无法解锁该文档".to_string())?;
            let method = if v >= 4 {
                PdfCryptMethodV18::AesV2
            } else {
                PdfCryptMethodV18::Rc4
            };
            (key, method)
        }
        5 | 6 => {
            let trunc = &pwd_bytes[..pwd_bytes.len().min(127)];
            let mut key = unlock_pdf_aes256_file_key_v18(trunc, &o_entry, &u_entry, &enc, r)?;
            if key.is_none() && !trunc.is_empty() {
                key = unlock_pdf_aes256_file_key_v18(b"", &o_entry, &u_entry, &enc, r)?;
            }
            let key = key.ok_or_else(|| "PDF 密码不正确，无法解锁该文档".to_string())?;
            (key, PdfCryptMethodV18::AesV3)
        }
        _ => {
            return Err(format!(
                "暂不支持该 PDF 加密修订版本（V={v}, R={r}），请先用原软件另存为标准加密格式"
            ))
        }
    };

    let (stream_method, string_method) = if v >= 4 {
        (
            resolve_pdf_crypt_filter_v18(&enc, b"/StmF", default_method),
            resolve_pdf_crypt_filter_v18(&enc, b"/StrF", default_method),
        )
    } else {
        (PdfCryptMethodV18::Rc4, PdfCryptMethodV18::Rc4)
    };

    Ok(Some(PdfCryptContextV18 {
        file_key,
        v,
        r,
        stream_method,
        string_method,
        encrypt_num,
        encrypt_metadata,
    }))
}

/// Derives the document file-encryption key for `bytes` with the user or owner `password`
/// (an empty password is tried automatically). Returns `Ok(None)` for unencrypted PDFs.
pub fn derive_pdf_crypt_context_v18(
    bytes: &[u8],
    password: &str,
) -> Result<Option<PdfCryptContextV18>, String> {
    let parsed = parse_pdf_doc(bytes)?;
    derive_crypt_from_parsed_v18(&parsed, password)
}

/// Decodes a FlateDecode (zlib-wrapped or raw deflate) PDF stream payload.
pub(crate) fn pdf_flate_decode_v18(data: &[u8]) -> Result<Vec<u8>, String> {
    const MAX_INFLATED_BYTES: usize = 160 * 1024 * 1024;
    let has_zlib_header = data.len() >= 2
        && (data[0] & 0x0F) == 8
        && ((u16::from(data[0]) << 8) | u16::from(data[1])).is_multiple_of(31);
    let body = if has_zlib_header { &data[2..] } else { data };
    doc_pro_suite::inflate_raw_deflate(body, MAX_INFLATED_BYTES)
}

/// Reverses PNG row predictors (`/Predictor 10..15`, 1 colour component, 8 bits) used by
/// cross-reference and object streams.
pub(crate) fn pdf_png_predictor_decode_v18(data: &[u8], columns: usize) -> Result<Vec<u8>, String> {
    let cols = columns.max(1);
    let row_len = cols + 1;
    if data.len() < row_len {
        return Err("预测编码数据长度不足".to_string());
    }
    let mut out = Vec::with_capacity(data.len());
    let mut prev = vec![0u8; cols];
    for row in data.chunks(row_len) {
        if row.len() < row_len {
            break;
        }
        let filter = row[0];
        let mut cur = row[1..].to_vec();
        let mut i = 0usize;
        while i < cols {
            let left = if i > 0 { cur[i - 1] } else { 0 };
            let up = prev[i];
            let up_left = if i > 0 { prev[i - 1] } else { 0 };
            let pred = match filter {
                0 => 0u8,
                1 => left,
                2 => up,
                3 => ((u16::from(left) + u16::from(up)) / 2) as u8,
                4 => {
                    let p = i16::from(left) + i16::from(up) - i16::from(up_left);
                    let pa = (p - i16::from(left)).abs();
                    let pb = (p - i16::from(up)).abs();
                    let pc = (p - i16::from(up_left)).abs();
                    if pa <= pb && pa <= pc {
                        left
                    } else if pb <= pc {
                        up
                    } else {
                        up_left
                    }
                }
                _ => return Err(format!("不支持的预测编码类型 {filter}")),
            };
            cur[i] = cur[i].wrapping_add(pred);
            i += 1;
        }
        out.extend_from_slice(&cur);
        prev = cur;
    }
    Ok(out)
}

fn expand_pdf_object_stream_v18(dict: &[u8], stream: &[u8]) -> Result<Vec<(u32, Vec<u8>)>, String> {
    let data = if find_subslice(dict, b"/FlateDecode").is_some() {
        pdf_flate_decode_v18(stream)?
    } else {
        stream.to_vec()
    };
    let n = usize::try_from(find_dict_direct_int(dict, b"/N").unwrap_or(0).max(0))
        .unwrap_or(0)
        .min(200_000);
    let first = usize::try_from(find_dict_direct_int(dict, b"/First").unwrap_or(0).max(0)).unwrap_or(0);
    if first == 0 || first > data.len() {
        return Err("对象流头部无效".to_string());
    }
    let header = &data[..first];
    let mut pairs: Vec<(u32, usize)> = Vec::with_capacity(n);
    let mut pos = 0usize;
    while pairs.len() < n {
        pos = skip_pdf_ws_and_comments(header, pos);
        let Some((num, p1)) = parse_pdf_uint(header, pos) else {
            break;
        };
        let p2 = skip_pdf_ws_and_comments(header, p1);
        let Some((off, p3)) = parse_pdf_uint(header, p2) else {
            break;
        };
        if let (Ok(num_u32), Ok(off_us)) = (u32::try_from(num), usize::try_from(off)) {
            pairs.push((num_u32, off_us));
        }
        pos = p3;
    }
    let mut out = Vec::with_capacity(pairs.len());
    for (idx, &(num, off)) in pairs.iter().enumerate() {
        let start = first.saturating_add(off).min(data.len());
        let end = pairs
            .get(idx + 1)
            .map_or(data.len(), |&(_, next)| first.saturating_add(next).min(data.len()));
        if end > start {
            out.push((num, data[start..end].trim_ascii().to_vec()));
        }
    }
    Ok(out)
}

fn transform_pdf_strings_with_v18<F: Fn(&[u8]) -> Vec<u8>>(dict: &[u8], f: F) -> Vec<u8> {
    let mut out = Vec::with_capacity(dict.len() + 32);
    let mut i = 0usize;
    while i < dict.len() {
        let b = dict[i];
        if b == b'(' {
            if let Some((raw, end)) = parse_pdf_literal_string(dict, i) {
                write_pdf_encoded_string(&mut out, &f(raw.as_slice()), false);
                i = end;
                continue;
            }
        } else if b == b'<' && dict.get(i + 1) != Some(&b'<') {
            if let Some((raw, end)) = parse_pdf_hex_string(dict, i) {
                write_pdf_encoded_string(&mut out, &f(raw.as_slice()), false);
                i = end;
                continue;
            }
        } else if b == b'<' {
            out.extend_from_slice(b"<<");
            i += 2;
            continue;
        }
        out.push(b);
        i += 1;
    }
    out
}

// =============================================================================
// v1.18 Item 15 — 3D Book Curve Mesh Dewarp & Automatic Edge Finger Removal
// =============================================================================

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct BookDewarpReportV18 {
    pub applied: bool,
    pub top_curve: [f32; 4],
    pub bottom_curve: [f32; 4],
    pub max_bend_ratio: f32,
    pub sampled_columns: usize,
    pub output_width: u32,
    pub output_height: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct FingerRemovalReportV18 {
    pub regions_removed: usize,
    pub pixels_inpainted: usize,
}

fn otsu_threshold_v18(gray: &[u8]) -> u8 {
    let mut hist = [0u64; 256];
    for &g in gray {
        hist[usize::from(g)] += 1;
    }
    let total = gray.len() as f64;
    if total <= 0.0 {
        return 128;
    }
    let sum_all: f64 = hist.iter().enumerate().map(|(i, &c)| i as f64 * c as f64).sum();
    let mut sum_b = 0.0f64;
    let mut w_b = 0.0f64;
    let mut best = 0.0f64;
    let mut best_first = 128u32;
    let mut best_last = 128u32;
    for (t, &c) in hist.iter().enumerate() {
        w_b += c as f64;
        if w_b <= 0.0 {
            continue;
        }
        let w_f = total - w_b;
        if w_f <= 0.0 {
            break;
        }
        sum_b += t as f64 * c as f64;
        let m_b = sum_b / w_b;
        let m_f = (sum_all - sum_b) / w_f;
        let between = w_b * w_f * (m_b - m_f) * (m_b - m_f);
        if between > best + 1e-9 {
            best = between;
            best_first = t as u32;
            best_last = t as u32;
        } else if best > 0.0 && (between - best).abs() <= 1e-9 {
            best_last = t as u32;
        }
    }
    ((best_first + best_last) / 2) as u8
}

/// Solves a 4x4 linear system with partial pivoting.
fn solve_4x4_v18(mut a: [[f64; 4]; 4], mut b: [f64; 4]) -> Option<[f64; 4]> {
    for col in 0..4 {
        let piv = (col..4)
            .max_by(|&i, &j| {
                a[i][col]
                    .abs()
                    .partial_cmp(&a[j][col].abs())
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .unwrap_or(col);
        if a[piv][col].abs() < 1e-12 {
            return None;
        }
        a.swap(col, piv);
        b.swap(col, piv);
        for row in 0..4 {
            if row == col {
                continue;
            }
            let factor = a[row][col] / a[col][col];
            if factor == 0.0 {
                continue;
            }
            let pivot_row = a[col];
            for (dst, &src) in a[row].iter_mut().zip(pivot_row.iter()) {
                *dst -= factor * src;
            }
            b[row] -= factor * b[col];
        }
    }
    Some([b[0] / a[0][0], b[1] / a[1][1], b[2] / a[2][2], b[3] / a[3][3]])
}

fn fit_cubic_v18(points: &[(f64, f64)]) -> Option<[f64; 4]> {
    if points.len() < 5 {
        return None;
    }
    let mut ata = [[0.0f64; 4]; 4];
    let mut atb = [0.0f64; 4];
    for &(u, v) in points {
        let basis = [1.0, u, u * u, u * u * u];
        for (r, &br) in basis.iter().enumerate() {
            for (c, &bc) in basis.iter().enumerate() {
                ata[r][c] += br * bc;
            }
            atb[r] += br * v;
        }
    }
    solve_4x4_v18(ata, atb)
}

fn eval_cubic_v18(c: &[f64; 4], u: f64) -> f64 {
    c[0] + u * (c[1] + u * (c[2] + u * c[3]))
}

fn robust_fit_cubic_v18(points: &[(f64, f64)]) -> Option<[f64; 4]> {
    let first = fit_cubic_v18(points)?;
    let mut residuals: Vec<f64> = points
        .iter()
        .map(|&(u, v)| (v - eval_cubic_v18(&first, u)).abs())
        .collect();
    let mut sorted = residuals.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let median = sorted[sorted.len() / 2];
    let limit = median * 3.0 + 0.004;
    let kept: Vec<(f64, f64)> = points
        .iter()
        .zip(residuals.iter_mut())
        .filter(|(_, r)| **r <= limit)
        .map(|(p, _)| *p)
        .collect();
    if kept.len() >= 5 && kept.len() < points.len() {
        fit_cubic_v18(&kept).or(Some(first))
    } else {
        Some(first)
    }
}

fn cubic_bend_ratio_v18(c: &[f64; 4], u0: f64, u1: f64) -> f64 {
    let y0 = eval_cubic_v18(c, u0);
    let y1 = eval_cubic_v18(c, u1);
    let span = (u1 - u0).max(1e-6);
    let mut max_dev = 0.0f64;
    for step in 0..=48 {
        let u = u0 + span * f64::from(step) / 48.0;
        let chord = y0 + (y1 - y0) * (u - u0) / span;
        max_dev = max_dev.max((eval_cubic_v18(c, u) - chord).abs());
    }
    max_dev
}

/// Flattens a curved book page: estimates the top and bottom text-block boundary curves as
/// cubic polynomials across X columns and resamples the page through a smooth 2D inverse mesh
/// (vertical rectification + arc-length horizontal stretch near the spine). Returns the
/// original pixels with `applied = false` when no meaningful curvature is detected.
pub fn dewarp_curved_book_page_v18(
    rgba: &[u8],
    width: u32,
    height: u32,
) -> (Vec<u8>, u32, u32, BookDewarpReportV18) {
    let w = width as usize;
    let h = height as usize;
    let mut report = BookDewarpReportV18 {
        output_width: width,
        output_height: height,
        ..BookDewarpReportV18::default()
    };
    if w < 64 || h < 64 || rgba.len() < w * h * 4 {
        return (rgba.to_vec(), width, height, report);
    }

    // 1. Downsampled grayscale analysis grid
    let step = (w.max(h) / 900).max(1);
    let aw = w / step;
    let ah = h / step;
    let mut gray = vec![0u8; aw * ah];
    for ay in 0..ah {
        let sy = ay * step;
        for ax in 0..aw {
            let o = (sy * w + ax * step) * 4;
            let l = (u32::from(rgba[o]) * 299 + u32::from(rgba[o + 1]) * 587 + u32::from(rgba[o + 2]) * 114) / 1000;
            gray[ay * aw + ax] = l as u8;
        }
    }
    let thr = otsu_threshold_v18(&gray).min(170);

    // 2. Per column band: first / last text row (ink density between 1.5% and 85%)
    let bands = 22usize;
    let x_lo = aw * 4 / 100;
    let x_hi = aw - aw * 4 / 100;
    let band_w = ((x_hi - x_lo) / bands).max(1);
    let mut top_pts: Vec<(f64, f64)> = Vec::with_capacity(bands);
    let mut bot_pts: Vec<(f64, f64)> = Vec::with_capacity(bands);
    for b in 0..bands {
        let bx0 = x_lo + b * band_w;
        let bx1 = (bx0 + band_w).min(aw);
        if bx1 <= bx0 {
            continue;
        }
        let bw = (bx1 - bx0) as f64;
        let dens: Vec<f64> = (0..ah)
            .map(|ay| {
                let row = &gray[ay * aw + bx0..ay * aw + bx1];
                row.iter().filter(|&&g| g <= thr).count() as f64 / bw
            })
            .collect();
        let is_text = |ay: usize| -> bool {
            let lo = ay.saturating_sub(1);
            let hi = (ay + 2).min(ah);
            let avg = dens[lo..hi].iter().sum::<f64>() / (hi - lo) as f64;
            avg > 0.015 && avg < 0.85
        };
        let margin = ah * 3 / 100;
        let top = (margin..ah - margin).find(|&ay| is_text(ay));
        let bot = (margin..ah - margin).rev().find(|&ay| is_text(ay));
        if let (Some(t), Some(bm)) = (top, bot) {
            if bm > t && (bm - t) as f64 > ah as f64 * 0.2 {
                let u = ((bx0 + bx1) as f64 * 0.5) / aw as f64;
                top_pts.push((u, t as f64 / ah as f64));
                bot_pts.push((u, bm as f64 / ah as f64));
            }
        }
    }
    report.sampled_columns = top_pts.len();
    if top_pts.len() < 7 {
        return (rgba.to_vec(), width, height, report);
    }
    let (Some(top_c), Some(bot_c)) = (robust_fit_cubic_v18(&top_pts), robust_fit_cubic_v18(&bot_pts)) else {
        return (rgba.to_vec(), width, height, report);
    };
    let u0 = top_pts.first().map_or(0.05, |p| p.0);
    let u1 = top_pts.last().map_or(0.95, |p| p.0);
    let bend = cubic_bend_ratio_v18(&top_c, u0, u1).max(cubic_bend_ratio_v18(&bot_c, u0, u1));
    report.max_bend_ratio = bend as f32;
    report.top_curve = [top_c[0] as f32, top_c[1] as f32, top_c[2] as f32, top_c[3] as f32];
    report.bottom_curve = [bot_c[0] as f32, bot_c[1] as f32, bot_c[2] as f32, bot_c[3] as f32];
    if !(0.006..=0.25).contains(&bend) {
        return (rgba.to_vec(), width, height, report);
    }

    // 3. Per source column curve positions (pixels) and sanity checks
    let wf = w as f64;
    let hf = h as f64;
    let mut top_px = vec![0.0f64; w];
    let mut bot_px = vec![0.0f64; w];
    for x in 0..w {
        let u = (x as f64 + 0.5) / wf;
        top_px[x] = eval_cubic_v18(&top_c, u).clamp(-0.2, 1.2) * hf;
        bot_px[x] = eval_cubic_v18(&bot_c, u).clamp(-0.2, 1.2) * hf;
        if bot_px[x] - top_px[x] < hf * 0.12 {
            return (rgba.to_vec(), width, height, report);
        }
    }
    let mut tops_sorted = top_px.clone();
    tops_sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mut bots_sorted = bot_px.clone();
    bots_sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let target_top = tops_sorted[w / 2];
    let target_bot = bots_sorted[w / 2];
    let target_span = (target_bot - target_top).max(1.0);

    // 4. Arc-length horizontal correction along the mid curve
    let mut arc = vec![0.0f64; w + 1];
    for x in 0..w {
        let x_next = (x + 1).min(w - 1);
        let mid_a = (top_px[x] + bot_px[x]) * 0.5;
        let mid_b = (top_px[x_next] + bot_px[x_next]) * 0.5;
        let slope = mid_b - mid_a;
        arc[x + 1] = arc[x] + (1.0 + slope * slope).sqrt();
    }
    let total_arc = arc[w].max(wf);
    let out_w = (total_arc.round() as usize).clamp(w, w + w / 4);
    let out_h = h;
    let mut src_x_of_out = vec![0.0f64; out_w];
    let mut cursor = 0usize;
    for (ox, slot) in src_x_of_out.iter_mut().enumerate() {
        let target = (ox as f64 + 0.5) / out_w as f64 * arc[w];
        while cursor + 1 < w && arc[cursor + 1] < target {
            cursor += 1;
        }
        let seg = (arc[cursor + 1] - arc[cursor]).max(1e-9);
        *slot = cursor as f64 + ((target - arc[cursor]) / seg).clamp(0.0, 1.0);
    }

    // 5. Inverse mesh resampling
    let mut out = vec![255u8; out_w * out_h * 4];
    for (ox, &sx) in src_x_of_out.iter().enumerate() {
        let xi = (sx.floor() as usize).min(w - 1);
        let xn = (xi + 1).min(w - 1);
        let fx = sx - xi as f64;
        let col_top = top_px[xi] * (1.0 - fx) + top_px[xn] * fx;
        let col_bot = bot_px[xi] * (1.0 - fx) + bot_px[xn] * fx;
        let scale = (col_bot - col_top) / target_span;
        for oy in 0..out_h {
            let sy = col_top + (oy as f64 + 0.5 - target_top) * scale - 0.5;
            if sy < -0.5 || sy > hf - 0.5 {
                continue;
            }
            let px = bilinear_sample_rgba(rgba, w, h, sx - 0.5, sy);
            let o = (oy * out_w + ox) * 4;
            out[o..o + 4].copy_from_slice(&px);
        }
    }
    report.applied = true;
    report.output_width = out_w as u32;
    report.output_height = out_h as u32;
    (out, out_w as u32, out_h as u32, report)
}

fn is_skin_rgb_v18(r: u8, g: u8, b: u8) -> bool {
    let (ri, gi, bi) = (i32::from(r), i32::from(g), i32::from(b));
    let max_c = ri.max(gi).max(bi);
    let min_c = ri.min(gi).min(bi);
    let cr = 128.0 + 0.5 * f64::from(ri) - 0.418_688 * f64::from(gi) - 0.081_312 * f64::from(bi);
    let cb = 128.0 - 0.168_736 * f64::from(ri) - 0.331_264 * f64::from(gi) + 0.5 * f64::from(bi);
    ri > 95
        && gi > 40
        && bi > 20
        && max_c - min_c > 15
        && (ri - gi).abs() > 15
        && ri > gi
        && ri > bi
        && (133.0..=180.0).contains(&cr)
        && (77.0..=135.0).contains(&cb)
}

fn dilate_mask_v18(mask: &[bool], w: usize, h: usize, radius: usize) -> Vec<bool> {
    if radius == 0 {
        return mask.to_vec();
    }
    let mut horiz = vec![false; w * h];
    for y in 0..h {
        let row = &mask[y * w..(y + 1) * w];
        let mut prefix = vec![0u32; w + 1];
        for x in 0..w {
            prefix[x + 1] = prefix[x] + u32::from(row[x]);
        }
        for x in 0..w {
            let lo = x.saturating_sub(radius);
            let hi = (x + radius + 1).min(w);
            horiz[y * w + x] = prefix[hi] > prefix[lo];
        }
    }
    let mut out = vec![false; w * h];
    let mut prefix = vec![0u32; h + 1];
    for x in 0..w {
        for y in 0..h {
            prefix[y + 1] = prefix[y] + u32::from(horiz[y * w + x]);
        }
        for y in 0..h {
            let lo = y.saturating_sub(radius);
            let hi = (y + radius + 1).min(h);
            out[y * w + x] = prefix[hi] > prefix[lo];
        }
    }
    out
}

/// Detects border-anchored skin-tone intrusions (fingers / thumbs holding the page) inside the
/// outer 16% margin and inpaints them from the surrounding paper gradient plus a fine luminance
/// texture so the margin looks like clean paper.
pub fn remove_edge_fingers_v18(
    rgba: &[u8],
    width: u32,
    height: u32,
) -> (Vec<u8>, FingerRemovalReportV18) {
    let w = width as usize;
    let h = height as usize;
    let mut out = rgba.to_vec();
    let mut report = FingerRemovalReportV18::default();
    if w < 48 || h < 48 || rgba.len() < w * h * 4 {
        return (out, report);
    }

    // 1. Skin mask on an analysis grid
    let step = (w.max(h) / 1000).max(1);
    let aw = w / step;
    let ah = h / step;
    let mut skin = vec![false; aw * ah];
    for ay in 0..ah {
        for ax in 0..aw {
            let o = ((ay * step) * w + ax * step) * 4;
            skin[ay * aw + ax] = is_skin_rgb_v18(rgba[o], rgba[o + 1], rgba[o + 2]);
        }
    }

    // 2. Border-anchored connected components inside the 16% margin band
    let margin_x = (aw as f64 * 0.16).ceil() as usize;
    let margin_y = (ah as f64 * 0.16).ceil() as usize;
    let total_a = aw * ah;
    let mut labels = vec![0u32; total_a];
    let mut accepted: Vec<u32> = Vec::new();
    let mut next_label = 1u32;
    let mut stack: Vec<usize> = Vec::new();
    for start in 0..total_a {
        if !skin[start] || labels[start] != 0 {
            continue;
        }
        let label = next_label;
        next_label = next_label.saturating_add(1);
        labels[start] = label;
        stack.clear();
        stack.push(start);
        let mut area = 0usize;
        let mut in_margin = 0usize;
        let mut touches_border = false;
        while let Some(idx) = stack.pop() {
            area += 1;
            let x = idx % aw;
            let y = idx / aw;
            if x <= 1 || y <= 1 || x + 2 >= aw || y + 2 >= ah {
                touches_border = true;
            }
            if x.min(aw - 1 - x) <= margin_x || y.min(ah - 1 - y) <= margin_y {
                in_margin += 1;
            }
            let mut push = |n: usize| {
                if skin[n] && labels[n] == 0 {
                    labels[n] = label;
                    stack.push(n);
                }
            };
            if x > 0 {
                push(idx - 1);
            }
            if x + 1 < aw {
                push(idx + 1);
            }
            if y > 0 {
                push(idx - aw);
            }
            if y + 1 < ah {
                push(idx + aw);
            }
        }
        let area_ratio = area as f64 / total_a as f64;
        if touches_border
            && (0.0015..=0.12).contains(&area_ratio)
            && in_margin as f64 >= area as f64 * 0.7
        {
            accepted.push(label);
        }
    }
    if accepted.is_empty() {
        return (out, report);
    }
    report.regions_removed = accepted.len();

    // 3. Full-resolution dilated mask
    let mut mask = vec![false; w * h];
    for y in 0..h {
        let ay = (y / step).min(ah - 1);
        for x in 0..w {
            let ax = (x / step).min(aw - 1);
            let l = labels[ay * aw + ax];
            if l != 0 && accepted.contains(&l) {
                mask[y * w + x] = true;
            }
        }
    }
    let radius = (w.min(h) / 160).max(2);
    let mask = dilate_mask_v18(&mask, w, h, radius);

    // 4. Paper-gradient inpainting from the brightest nearby anchors along rows & columns
    let lum_at = |o: usize| -> u32 {
        u32::from(rgba[o]) * 299 + u32::from(rgba[o + 1]) * 587 + u32::from(rgba[o + 2]) * 114
    };
    let bright_anchor = |x: usize, y: usize, dx: isize, dy: isize| -> [f32; 3] {
        let mut best_o = (y * w + x) * 4;
        let mut best_l = lum_at(best_o);
        let mut cx = x as isize;
        let mut cy = y as isize;
        for _ in 0..6 {
            cx += dx;
            cy += dy;
            if cx < 0 || cy < 0 || cx >= w as isize || cy >= h as isize {
                break;
            }
            let o = (cy as usize * w + cx as usize) * 4;
            if mask[cy as usize * w + cx as usize] {
                break;
            }
            let l = lum_at(o);
            if l > best_l {
                best_l = l;
                best_o = o;
            }
        }
        [f32::from(rgba[best_o]), f32::from(rgba[best_o + 1]), f32::from(rgba[best_o + 2])]
    };
    let mut acc: Vec<[f32; 4]> = Vec::new();
    let mut acc_index: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
    let mut add_sample = |idx: usize, color: [f32; 3], weight: f32| {
        let slot = *acc_index.entry(idx).or_insert_with(|| {
            acc.push([0.0; 4]);
            acc.len() - 1
        });
        let a = &mut acc[slot];
        a[0] += color[0] * weight;
        a[1] += color[1] * weight;
        a[2] += color[2] * weight;
        a[3] += weight;
    };
    for y in 0..h {
        let mut x = 0usize;
        while x < w {
            if !mask[y * w + x] {
                x += 1;
                continue;
            }
            let run_start = x;
            while x < w && mask[y * w + x] {
                x += 1;
            }
            let run_end = x; // exclusive
            let left = (run_start > 0).then(|| bright_anchor(run_start - 1, y, -1, 0));
            let right = (run_end < w).then(|| bright_anchor(run_end, y, 1, 0));
            for px in run_start..run_end {
                if let Some(c) = left {
                    add_sample(y * w + px, c, 1.0 / ((px + 1 - run_start) as f32));
                }
                if let Some(c) = right {
                    add_sample(y * w + px, c, 1.0 / ((run_end - px) as f32));
                }
            }
        }
    }
    for x in 0..w {
        let mut y = 0usize;
        while y < h {
            if !mask[y * w + x] {
                y += 1;
                continue;
            }
            let run_start = y;
            while y < h && mask[y * w + x] {
                y += 1;
            }
            let run_end = y;
            let up = (run_start > 0).then(|| bright_anchor(x, run_start - 1, 0, -1));
            let down = (run_end < h).then(|| bright_anchor(x, run_end, 0, 1));
            for py in run_start..run_end {
                if let Some(c) = up {
                    add_sample(py * w + x, c, 1.0 / ((py + 1 - run_start) as f32));
                }
                if let Some(c) = down {
                    add_sample(py * w + x, c, 1.0 / ((run_end - py) as f32));
                }
            }
        }
    }
    for (&idx, &slot) in &acc_index {
        let a = acc[slot];
        if a[3] <= 0.0 {
            continue;
        }
        let x = idx % w;
        let y = idx / w;
        let hash = (x as u32)
            .wrapping_mul(0x9E37_79B1)
            .wrapping_add((y as u32).wrapping_mul(0x85EB_CA77))
            .rotate_left(13)
            .wrapping_mul(0xC2B2_AE3D);
        let noise = ((hash >> 24) as f32 / 255.0 - 0.5) * 4.0;
        let o = idx * 4;
        out[o] = clamp_u8(a[0] / a[3] + noise);
        out[o + 1] = clamp_u8(a[1] / a[3] + noise);
        out[o + 2] = clamp_u8(a[2] / a[3] + noise);
        out[o + 3] = 255;
        report.pixels_inpainted += 1;
    }
    (out, report)
}

// =============================================================================
// v1.18 Item 16 — Multi-Table Single .xlsx Workbook Merge
// =============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MergedXlsxModeV18 {
    #[default]
    MultiSheet,
    AppendSameHeader,
}

impl MergedXlsxModeV18 {
    pub fn from_str_lossy(raw: &str) -> Self {
        let norm: String = raw
            .trim()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect::<String>()
            .to_ascii_lowercase();
        match norm.as_str() {
            "appendsameheader" | "append" | "appendheader" | "vertical" => Self::AppendSameHeader,
            _ => Self::MultiSheet,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct MergedXlsxExportStatsV18 {
    pub sheet_count: usize,
    pub total_rows: usize,
    pub deduped_header_rows: usize,
}

fn normalize_header_cell_v18(cell: &str) -> String {
    cell.chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, ':' | '：' | '*'))
        .flat_map(char::to_lowercase)
        .collect()
}

fn table_col_count_v18(t: &DocRecognizedTable) -> usize {
    t.column_count
        .max(t.rows.iter().map(Vec::len).max().unwrap_or(0))
}

/// Merges several recognized tables into one `.xlsx` workbook: `MultiSheet` writes every table
/// to its own worksheet; `AppendSameHeader` aligns columns by header name, drops repeated header
/// rows, and vertically concatenates all data rows into a single master worksheet.
pub fn export_merged_tables_to_xlsx_v18(
    tables: &[DocRecognizedTable],
    mode: MergedXlsxModeV18,
    sheet_names: &[String],
) -> Result<(Vec<u8>, MergedXlsxExportStatsV18), String> {
    let non_empty: Vec<(usize, &DocRecognizedTable)> = tables
        .iter()
        .enumerate()
        .filter(|(_, t)| t.rows.iter().any(|r| r.iter().any(|c| !c.trim().is_empty())))
        .collect();
    if non_empty.is_empty() {
        return Err("没有可合并导出的表格数据".to_string());
    }
    let mut stats = MergedXlsxExportStatsV18::default();
    let mut sheets: Vec<(String, DocRecognizedTable)> = Vec::new();

    match mode {
        MergedXlsxModeV18::MultiSheet => {
            let mut used: std::collections::HashSet<String> = std::collections::HashSet::new();
            for (pos, (orig_idx, t)) in non_empty.iter().enumerate() {
                let base = sheet_names
                    .get(*orig_idx)
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .map(sanitize_xlsx_sheet_name)
                    .unwrap_or_else(|| format!("Sheet{}", pos + 1));
                let mut name = base.clone();
                let mut dup = 2usize;
                while used.contains(&name.to_lowercase()) {
                    let suffix = format!(" ({dup})");
                    let keep: String = base.chars().take(31 - suffix.chars().count()).collect();
                    name = format!("{keep}{suffix}");
                    dup += 1;
                }
                used.insert(name.to_lowercase());
                stats.total_rows += t.rows.len();
                sheets.push((name, (*t).clone()));
            }
        }
        MergedXlsxModeV18::AppendSameHeader => {
            let (_, first) = non_empty[0];
            let mut header: Vec<String> = first.rows[0].iter().map(|c| c.trim().to_string()).collect();
            header.resize(table_col_count_v18(first).max(header.len()), String::new());
            let mut header_norm: Vec<String> = header.iter().map(|c| normalize_header_cell_v18(c)).collect();
            let mut body: Vec<Vec<String>> = Vec::new();
            for (t_pos, (_, t)) in non_empty.iter().enumerate() {
                let rows: &[Vec<String>] = if t_pos == 0 { &t.rows[1..] } else { &t.rows };
                let mut col_map: Vec<usize> = (0..table_col_count_v18(t)).collect();
                let mut data_rows = rows;
                if t_pos > 0 {
                    if let Some(first_row) = t.rows.first() {
                        let incoming: Vec<String> = first_row.iter().map(|c| normalize_header_cell_v18(c)).collect();
                        let non_blank = incoming.iter().filter(|c| !c.is_empty()).count().max(1);
                        let matched = incoming
                            .iter()
                            .filter(|c| !c.is_empty() && header_norm.contains(c))
                            .count();
                        if matched * 10 >= non_blank * 6 {
                            stats.deduped_header_rows += 1;
                            data_rows = &t.rows[1..];
                            col_map = incoming
                                .iter()
                                .enumerate()
                                .map(|(ci, name)| {
                                    if name.is_empty() {
                                        return ci.min(header.len().saturating_sub(1));
                                    }
                                    if let Some(pos) = header_norm.iter().position(|h| h == name) {
                                        pos
                                    } else {
                                        header.push(first_row[ci].trim().to_string());
                                        header_norm.push(name.clone());
                                        header.len() - 1
                                    }
                                })
                                .collect();
                        }
                    }
                }
                for row in data_rows {
                    let row_norm: Vec<String> = row.iter().map(|c| normalize_header_cell_v18(c)).collect();
                    if !row_norm.iter().all(String::is_empty)
                        && row_norm.iter().zip(header_norm.iter()).all(|(a, b)| a == b)
                        && row_norm.len() <= header_norm.len()
                    {
                        stats.deduped_header_rows += 1;
                        continue;
                    }
                    if row.iter().all(|c| c.trim().is_empty()) {
                        continue;
                    }
                    let mut aligned = vec![String::new(); header.len()];
                    for (ci, cell) in row.iter().enumerate() {
                        let dst = col_map.get(ci).copied().unwrap_or(ci);
                        if dst >= aligned.len() {
                            aligned.resize(dst + 1, String::new());
                        }
                        if aligned[dst].is_empty() {
                            aligned[dst] = cell.trim().to_string();
                        } else if !cell.trim().is_empty() {
                            aligned[dst].push(' ');
                            aligned[dst].push_str(cell.trim());
                        }
                    }
                    body.push(aligned);
                }
            }
            let col_count = body.iter().map(Vec::len).max().unwrap_or(0).max(header.len());
            header.resize(col_count, String::new());
            let mut rows = Vec::with_capacity(body.len() + 1);
            rows.push(header);
            for mut r in body {
                r.resize(col_count, String::new());
                rows.push(r);
            }
            stats.total_rows = rows.len();
            let name = sheet_names
                .first()
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .map(sanitize_xlsx_sheet_name)
                .unwrap_or_else(|| "合并表格".to_string());
            sheets.push((
                name,
                DocRecognizedTable {
                    rows,
                    column_count: col_count,
                    merged_cells: Vec::new(),
                },
            ));
        }
    }
    stats.sheet_count = sheets.len();
    let bytes = build_multi_sheet_xlsx_v18(&sheets)?;
    Ok((bytes, stats))
}

fn build_multi_sheet_xlsx_v18(sheets: &[(String, DocRecognizedTable)]) -> Result<Vec<u8>, String> {
    let mut shared: Vec<String> = Vec::new();
    let mut shared_map: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut total_refs = 0usize;
    let mut sheet_xmls: Vec<String> = Vec::with_capacity(sheets.len());

    for (_, table) in sheets {
        let fallback_rows = vec![vec![String::new()]];
        let rows: &[Vec<String>] = if table.rows.is_empty() { &fallback_rows } else { &table.rows };
        let col_count = table_col_count_v18(table).max(1);
        let mut col_widths = vec![10usize; col_count];
        let mut rows_xml = String::with_capacity(rows.len() * col_count * 48);
        for (r_idx, row) in rows.iter().enumerate() {
            let row_num = r_idx + 1;
            let style_id = if r_idx == 0 { 2 } else { 1 };
            let _ = write!(rows_xml, "<row r=\"{row_num}\">");
            for (c_idx, w_slot) in col_widths.iter_mut().enumerate() {
                let cell = row.get(c_idx).map(|s| s.trim()).unwrap_or("");
                let est_w = (cell.chars().count() * 2 + 4).min(48);
                if est_w > *w_slot {
                    *w_slot = est_w;
                }
                let cell_ref = format!("{}{row_num}", excel_column_name(c_idx));
                if r_idx > 0 {
                    if let Some(num_str) = parse_excel_numeric_cell(cell) {
                        let _ = write!(rows_xml, "<c r=\"{cell_ref}\" s=\"{style_id}\"><v>{num_str}</v></c>");
                        continue;
                    }
                }
                total_refs += 1;
                let s_idx = if let Some(&idx) = shared_map.get(cell) {
                    idx
                } else {
                    let idx = shared.len();
                    shared.push(cell.to_string());
                    shared_map.insert(cell.to_string(), idx);
                    idx
                };
                let _ = write!(rows_xml, "<c r=\"{cell_ref}\" t=\"s\" s=\"{style_id}\"><v>{s_idx}</v></c>");
            }
            rows_xml.push_str("</row>");
        }
        let mut cols_xml = String::from("<cols>");
        for (idx, &w) in col_widths.iter().enumerate() {
            let n = idx + 1;
            let _ = write!(cols_xml, "<col min=\"{n}\" max=\"{n}\" width=\"{w}\" customWidth=\"1\"/>");
        }
        cols_xml.push_str("</cols>");
        let last_ref = format!("{}{}", excel_column_name(col_count - 1), rows.len());
        let mut merge_refs: Vec<String> = Vec::new();
        for m in &table.merged_cells {
            let end_r = (m.start_row + m.row_span.max(1)).min(rows.len());
            let end_c = (m.start_col + m.col_span.max(1)).min(col_count);
            if m.start_row < rows.len()
                && m.start_col < col_count
                && (end_r > m.start_row + 1 || end_c > m.start_col + 1)
            {
                merge_refs.push(format!(
                    "{}{}:{}{}",
                    excel_column_name(m.start_col),
                    m.start_row + 1,
                    excel_column_name(end_c - 1),
                    end_r
                ));
            }
        }
        let merge_xml = if merge_refs.is_empty() {
            String::new()
        } else {
            let mut s = format!("<mergeCells count=\"{}\">", merge_refs.len());
            for mr in &merge_refs {
                let _ = write!(s, "<mergeCell ref=\"{mr}\"/>");
            }
            s.push_str("</mergeCells>");
            s
        };
        sheet_xmls.push(format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><dimension ref=\"A1:{last_ref}\"/><sheetViews><sheetView workbookViewId=\"0\"><pane ySplit=\"1\" topLeftCell=\"A2\" activePane=\"bottomLeft\" state=\"frozen\"/></sheetView></sheetViews>{cols_xml}<sheetData>{rows_xml}</sheetData><autoFilter ref=\"A1:{last_ref}\"/>{merge_xml}</worksheet>"
        ));
    }

    let mut content_types = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/><Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/><Override PartName=\"/xl/sharedStrings.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml\"/>",
    );
    let mut sheets_xml = String::new();
    let mut wb_rels = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
    );
    for (idx, (name, _)) in sheets.iter().enumerate() {
        let n = idx + 1;
        let _ = write!(
            content_types,
            "<Override PartName=\"/xl/worksheets/sheet{n}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>"
        );
        let _ = write!(
            sheets_xml,
            "<sheet name=\"{}\" sheetId=\"{n}\" r:id=\"rId{n}\"/>",
            escape_xml(name)
        );
        let _ = write!(
            wb_rels,
            "<Relationship Id=\"rId{n}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet{n}.xml\"/>"
        );
    }
    content_types.push_str("</Types>");
    let styles_rid = sheets.len() + 1;
    let sst_rid = sheets.len() + 2;
    let _ = write!(
        wb_rels,
        "<Relationship Id=\"rId{styles_rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/><Relationship Id=\"rId{sst_rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings\" Target=\"sharedStrings.xml\"/></Relationships>"
    );
    let workbook_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><sheets>{sheets_xml}</sheets></workbook>"
    );
    let root_rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>";
    let styles_xml = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><fonts count=\"2\"><font><sz val=\"11\"/><name val=\"Calibri\"/></font><font><b/><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts><fills count=\"3\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill><fill><patternFill patternType=\"solid\"><fgColor rgb=\"FFE2E8F0\"/><bgColor indexed=\"64\"/></patternFill></fill></fills><borders count=\"2\"><border><left/><right/><top/><bottom/><diagonal/></border><border><left style=\"thin\"><color rgb=\"FFCBD5E1\"/></left><right style=\"thin\"><color rgb=\"FFCBD5E1\"/></right><top style=\"thin\"><color rgb=\"FFCBD5E1\"/></top><bottom style=\"thin\"><color rgb=\"FFCBD5E1\"/></bottom><diagonal/></border></borders><cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs><cellXfs count=\"3\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"1\" xfId=\"0\" applyBorder=\"1\"/><xf numFmtId=\"0\" fontId=\"1\" fillId=\"2\" borderId=\"1\" xfId=\"0\" applyFont=\"1\" applyFill=\"1\" applyBorder=\"1\"/></cellXfs></styleSheet>";
    let mut sst_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<sst xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" count=\"{total_refs}\" uniqueCount=\"{}\">",
        shared.len()
    );
    for s in &shared {
        let _ = write!(sst_xml, "<si><t xml:space=\"preserve\">{}</t></si>", escape_xml(s));
    }
    sst_xml.push_str("</sst>");

    let sheet_paths: Vec<String> = (1..=sheets.len())
        .map(|n| format!("xl/worksheets/sheet{n}.xml"))
        .collect();
    let mut entries = vec![
        StoredZipEntry {
            path: "[Content_Types].xml".to_string(),
            data: content_types.as_bytes(),
        },
        StoredZipEntry {
            path: "_rels/.rels".to_string(),
            data: root_rels.as_bytes(),
        },
        StoredZipEntry {
            path: "xl/workbook.xml".to_string(),
            data: workbook_xml.as_bytes(),
        },
        StoredZipEntry {
            path: "xl/_rels/workbook.xml.rels".to_string(),
            data: wb_rels.as_bytes(),
        },
        StoredZipEntry {
            path: "xl/styles.xml".to_string(),
            data: styles_xml.as_bytes(),
        },
        StoredZipEntry {
            path: "xl/sharedStrings.xml".to_string(),
            data: sst_xml.as_bytes(),
        },
    ];
    for (path, xml) in sheet_paths.iter().zip(sheet_xmls.iter()) {
        entries.push(StoredZipEntry {
            path: path.clone(),
            data: xml.as_bytes(),
        });
    }
    build_stored_zip(&entries)
}

// =============================================================================
// Unit Tests
// =============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn make_rgba(width: u32, height: u32, color: [u8; 4]) -> Vec<u8> {
        let mut buf = vec![0u8; (width as usize) * (height as usize) * 4];
        for px in buf.as_chunks_mut::<4>().0 {
            *px = color;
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

    #[test]
    fn ocr_paragraph_table_fields_and_xlsx_export_work_end_to_end() {
        let boxes = vec![
            DocOcrLineBox {
                text: "项目".into(),
                left: 0.05,
                top: 0.05,
                right: 0.25,
                bottom: 0.10,
            },
            DocOcrLineBox {
                text: "数量".into(),
                left: 0.40,
                top: 0.05,
                right: 0.55,
                bottom: 0.10,
            },
            DocOcrLineBox {
                text: "金额".into(),
                left: 0.70,
                top: 0.05,
                right: 0.90,
                bottom: 0.10,
            },
            DocOcrLineBox {
                text: "办公电脑".into(),
                left: 0.05,
                top: 0.14,
                right: 0.28,
                bottom: 0.19,
            },
            DocOcrLineBox {
                text: "2".into(),
                left: 0.41,
                top: 0.14,
                right: 0.50,
                bottom: 0.19,
            },
            DocOcrLineBox {
                text: "12800.50".into(),
                left: 0.70,
                top: 0.14,
                right: 0.90,
                bottom: 0.19,
            },
            DocOcrLineBox {
                text: "打印耗材".into(),
                left: 0.05,
                top: 0.23,
                right: 0.26,
                bottom: 0.28,
            },
            DocOcrLineBox {
                text: "005".into(),
                left: 0.41,
                top: 0.23,
                right: 0.50,
                bottom: 0.28,
            },
            DocOcrLineBox {
                text: "320.00".into(),
                left: 0.70,
                top: 0.23,
                right: 0.88,
                bottom: 0.28,
            },
        ];

        let para_text = reconstruct_paragraphs(&boxes);
        assert!(para_text.contains("办公电脑"));

        let table = reconstruct_table_from_boxes(&boxes).expect("should detect 3x3 table");
        assert_eq!(table.column_count, 3);
        assert_eq!(table.rows.len(), 3);
        assert_eq!(table.rows[0], vec!["项目", "数量", "金额"]);
        assert_eq!(table.rows[1][0], "办公电脑");
        assert_eq!(table.rows[1][2], "12800.50");

        let csv = table_to_csv_bytes(&table);
        assert!(csv.starts_with(&[0xEF, 0xBB, 0xBF]));
        let csv_str = String::from_utf8_lossy(&csv[3..]);
        assert!(csv_str.contains("办公电脑,2,12800.50"));

        let md = table_to_markdown(&table);
        assert!(md.contains("| 项目 | 数量 | 金额 |"));
        assert!(md.contains("| --- | --- | --- |"));

        let xlsx = build_xlsx_from_table("报销明细/2026", &table).expect("xlsx ok");
        assert!(xlsx.starts_with(b"PK\x03\x04"));
        let xlsx_str = String::from_utf8_lossy(&xlsx);
        assert!(xlsx_str.contains("xl/worksheets/sheet1.xml"));
        assert!(xlsx_str.contains("xl/sharedStrings.xml"));
        assert!(xlsx_str.contains("<v>12800.50</v>"));
        assert!(xlsx_str.contains("005"));

        let sample_doc = "\
发票代码：011002300111\n\
发票号码：202608881234\n\
开票日期：2026-08-18\n\
纳税人识别号：91110105MA01ABC123\n\
购买方名称：西安风物科技有限公司\n\
价税合计（小写）：¥13,120.50\n\
姓名：张三\n\
身份证号：11010519491231002X\n\
银行卡：6222021234567890128\n\
联系手机：13812345678 邮箱：finance@fwpt.cn https://fwpt.cn/doc";
        let fields = extract_structured_fields(sample_doc);
        assert!(fields
            .iter()
            .any(|f| f.label == "发票代码" && f.value == "011002300111"));
        assert!(fields
            .iter()
            .any(|f| f.label == "发票号码" && f.value == "202608881234"));
        assert!(fields
            .iter()
            .any(|f| f.label == "开票日期" && f.value == "2026-08-18"));
        assert!(fields
            .iter()
            .any(|f| f.label == "合计金额" && f.value == "¥13,120.50"));
        assert!(fields
            .iter()
            .any(|f| f.label == "身份证号" && f.value == "11010519491231002X"));
        assert!(fields
            .iter()
            .any(|f| f.label == "银行卡号" && f.value == "6222021234567890128"));
        assert!(fields
            .iter()
            .any(|f| f.label == "手机号" && f.value == "13812345678"));
        assert!(fields
            .iter()
            .any(|f| f.label == "电子邮箱" && f.value == "finance@fwpt.cn"));
        assert!(fields
            .iter()
            .any(|f| f.label == "网址" && f.value == "https://fwpt.cn/doc"));
    }

    #[test]
    fn editable_pptx_textboxes_and_rich_docx_native_tables_emit_valid_xml() {
        let jpg = sample_jpeg();
        let boxes = vec![vec![
            DocOcrLineBox {
                text: "季度经营复盘 <Q3>".into(),
                left: 0.1,
                top: 0.08,
                right: 0.75,
                bottom: 0.16,
            },
            DocOcrLineBox {
                text: "营收同比增长 38%".into(),
                left: 0.1,
                top: 0.24,
                right: 0.65,
                bottom: 0.30,
            },
        ]];

        let pptx_overlay = build_pptx_from_pages(
            "经营复盘",
            &[(&jpg, 1280, 720)],
            &boxes,
            PptxLayoutMode::EditableOverlay,
        )
        .expect("pptx overlay");
        let overlay_s = String::from_utf8_lossy(&pptx_overlay);
        assert!(overlay_s.contains("<p:pic>"));
        assert!(overlay_s.contains("<p:sp>"));
        assert!(overlay_s.contains("txBox=\"1\""));
        assert!(overlay_s.contains("<p:txBody>"));
        assert!(overlay_s.contains("季度经营复盘 &lt;Q3&gt;"));

        let pptx_text_only = build_pptx_from_pages(
            "纯文本演示",
            &[(&jpg, 1280, 720)],
            &boxes,
            PptxLayoutMode::EditableTextOnly,
        )
        .expect("pptx text only");
        let text_only_s = String::from_utf8_lossy(&pptx_text_only);
        assert!(!text_only_s.contains("<p:pic>"));
        assert!(text_only_s.contains("<p:sp>"));
        assert!(text_only_s.contains("营收同比增长 38%"));

        let table = DocRecognizedTable {
            rows: vec![
                vec!["指标".into(), "数值".into()],
                vec!["完成率".into(), "98.5%".into()],
            ],
            column_count: 2,
            merged_cells: Vec::new(),
        };
        let docx_rich = build_docx_from_pages_rich(
            "年度报告",
            &["## 概览".into(), "以下为原生可编辑表格：".into()],
            &[table],
            &[(&jpg, 1200, 1600)],
            false,
        )
        .expect("docx rich");
        let docx_s = String::from_utf8_lossy(&docx_rich);
        assert!(docx_s.contains("<w:tbl>"));
        assert!(docx_s.contains("<w:tblBorders>"));
        assert!(docx_s.contains("w:fill=\"F1F5F9\""));
        assert!(docx_s.contains("w:val=\"Heading2\""));
        assert!(docx_s.contains("完成率"));
        assert!(!docx_s.contains("word/media/image1.jpg"));
    }

    #[test]
    fn signature_strokes_and_diagonal_watermark_render_onto_rgba() {
        let (w, h) = (200u32, 200u32);
        let mut rgba = make_rgba(w, h, [255, 255, 255, 255]);
        let strokes = vec![vec![
            DocPoint { x: 0.2, y: 0.5 },
            DocPoint { x: 0.8, y: 0.5 },
        ]];
        apply_signature_and_watermark_rgba(&mut rgba, w, h, &strokes, "CONFIDENTIAL");
        let mid_off = ((100 * w + 100) * 4) as usize;
        assert!(rgba[mid_off] < 40 && rgba[mid_off + 1] < 50);
        let wm_hits = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[0] > 150 && px[0] < 245)
            .count();
        assert!(wm_hits > 50, "expected diagonal watermark pixels, got {wm_hits}");
    }

    #[test]
    fn pdf_toolkit_inspect_encrypt_decrypt_split_merge_and_compress_roundtrip() {
        assert_eq!(
            parse_pdf_page_range("1-3, 5，8-", 10),
            vec![0, 1, 2, 4, 7, 8, 9]
        );
        assert_eq!(parse_pdf_page_range("", 3), vec![0, 1, 2]);

        let jpg1 = sample_jpeg();
        let img2 = make_rgba(64, 48, [180, 210, 240, 255]);
        let jpg2 = encode_rgba_to_jpeg(&img2, 64, 48, 92).expect("jpg2");
        let img3 = make_rgba(64, 48, [240, 210, 180, 255]);
        let jpg3 = encode_rgba_to_jpeg(&img3, 64, 48, 92).expect("jpg3");

        let pdf3 = build_pdf_from_jpegs(
            &[(&jpg1, 40, 30), (&jpg2, 64, 48), (&jpg3, 64, 48)],
            None,
        )
        .expect("pdf3");

        let sum = inspect_pdf_security(&pdf3).expect("inspect");
        assert_eq!(sum.page_count, 3);
        assert!(!sum.encrypted);
        assert_eq!(sum.embedded_image_count, 3);

        let encrypted = encrypt_existing_pdf_bytes(&pdf3, "Secret#99").expect("encrypt");
        let enc_sum = inspect_pdf_security(&encrypted).expect("inspect enc");
        assert!(enc_sum.encrypted);
        assert_eq!(enc_sum.page_count, 3);
        assert!(decrypt_pdf_14_bytes(&encrypted, "WrongPwd").is_err());

        let unlocked = decrypt_pdf_14_bytes(&encrypted, "Secret#99").expect("decrypt");
        let unl_sum = inspect_pdf_security(&unlocked).expect("inspect unlocked");
        assert!(!unl_sum.encrypted);
        assert_eq!(unl_sum.page_count, 3);
        let extracted_jpegs = extract_jpegs_with_dims_from_pdf(&unlocked, 10);
        assert_eq!(extracted_jpegs.len(), 3);
        assert_eq!(extracted_jpegs[0].0, jpg1);

        let split = split_pdf_by_range_bytes(&unlocked, "1, 3").expect("split");
        let split_sum = inspect_pdf_security(&split).expect("inspect split");
        assert_eq!(split_sum.page_count, 2);

        let merged = merge_pdfs_bytes(&[&split, &pdf3]).expect("merge");
        let merged_sum = inspect_pdf_security(&merged).expect("inspect merged");
        assert_eq!(merged_sum.page_count, 5);

        let comp = compress_and_watermark_pdf_bytes(&split, 55, "INTERNAL").expect("compress");
        let comp_sum = inspect_pdf_security(&comp).expect("inspect comp");
        assert_eq!(comp_sum.page_count, 2);
        assert!(!comp_sum.encrypted);

        assert_eq!(
            sha1_hex_bytes(b"abc"),
            "a9993e364706816aba3e25717850c26c9cd0d89d"
        );
    }

    #[test]
    fn v18_pdf_aes128_v4_aes256_r6_and_inline_encrypt_unlock() {
        let fid = [0x11u8; 16];
        let pwd = b"Pass2026!";
        let permissions: i32 = -4;
        // 1. Inline /Encrypt V=4 R=4 AESV2
        let sec = PdfStandardSecurity::derive_rev3_128("Pass2026!", fid);
        let ctx_v4 = PdfCryptContextV18 {
            file_key: sec.file_key.to_vec(),
            v: 4,
            r: 4,
            stream_method: PdfCryptMethodV18::AesV2,
            string_method: PdfCryptMethodV18::AesV2,
            encrypt_num: None,
            encrypt_metadata: true,
        };
        let enc_title = hex_upper(&ctx_v4.encrypt_bytes(2, 0, b"AES128-Title", false));
        let enc_stream = ctx_v4.encrypt_bytes(3, 0, b"BT /F1 12 Tf (Hi) Tj ET", true);
        let mut pdf_v4 = Vec::new();
        pdf_v4.extend_from_slice(b"%PDF-1.6\n");
        let o1 = pdf_v4.len();
        pdf_v4.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 4 0 R >>\nendobj\n");
        let o2 = pdf_v4.len();
        let _ = writeln!(pdf_v4, "2 0 obj\n<< /Title <{enc_title}> >>\nendobj");
        let o3 = pdf_v4.len();
        let _ = writeln!(pdf_v4, "3 0 obj\n<< /Length {} >>\nstream", enc_stream.len());
        pdf_v4.extend_from_slice(&enc_stream);
        pdf_v4.extend_from_slice(b"\nendstream\nendobj\n");
        let o4 = pdf_v4.len();
        pdf_v4.extend_from_slice(b"4 0 obj\n<< /Type /Pages /Kids [] /Count 0 >>\nendobj\n");
        let xref = pdf_v4.len();
        let _ = write!(
            pdf_v4,
            "xref\n0 5\n0000000000 65535 f \n{o1:010} 00000 n \n{o2:010} 00000 n \n{o3:010} 00000 n \n{o4:010} 00000 n \ntrailer\n<< /Size 5 /Root 1 0 R /Info 2 0 R /ID [<{fid_hex}> <{fid_hex}>] /Encrypt << /Filter /Standard /V 4 /R 4 /Length 128 /P {permissions} /O <{o_hex}> /U <{u_hex}> /CF << /StdCF << /CFM /AESV2 /Length 16 >> >> /StmF /StdCF /StrF /StdCF >> >>\nstartxref\n{xref}\n%%EOF\n",
            fid_hex = hex_upper(&fid),
            o_hex = hex_upper(&sec.o_entry),
            u_hex = hex_upper(&sec.u_entry),
        );
        assert!(decrypt_pdf_14_bytes(&pdf_v4, "wrong").is_err());
        let dec_v4 = decrypt_pdf_14_bytes(&pdf_v4, "Pass2026!").expect("v4 aes128 unlock");
        assert!(find_subslice(&dec_v4, b"AES128-Title").is_some());

        // 2. PDF 2.0 V=5 R=6 AES-256 (AESV3)
        let file_key_256 = [0x5Au8; 32];
        let u_val_salt = [0xA1u8; 8];
        let u_key_salt = [0xB2u8; 8];
        let u_hash = pdf_r6_hash_v18(pwd, &u_val_salt, &[], 6).expect("r6 u hash");
        let mut u_entry = Vec::with_capacity(48);
        u_entry.extend_from_slice(&u_hash);
        u_entry.extend_from_slice(&u_val_salt);
        u_entry.extend_from_slice(&u_key_salt);
        let ik = pdf_r6_hash_v18(pwd, &u_key_salt, &[], 6).expect("r6 ik");
        let ue = crate::doc_v17_deep::aes_cbc_encrypt_nopad(&ik, &[0u8; 16], &file_key_256)
            .expect("ue");
        let o_entry = [0x33u8; 48];
        let ctx_r6 = PdfCryptContextV18 {
            file_key: file_key_256.to_vec(),
            v: 5,
            r: 6,
            stream_method: PdfCryptMethodV18::AesV3,
            string_method: PdfCryptMethodV18::AesV3,
            encrypt_num: Some(5),
            encrypt_metadata: true,
        };
        let enc_title_r6 = hex_upper(&ctx_r6.encrypt_bytes(2, 0, b"AES256-R6-OK", false));
        let mut pdf_r6 = Vec::new();
        pdf_r6.extend_from_slice(b"%PDF-2.0\n");
        let r1 = pdf_r6.len();
        pdf_r6.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 3 0 R >>\nendobj\n");
        let r2 = pdf_r6.len();
        let _ = writeln!(pdf_r6, "2 0 obj\n<< /Title <{enc_title_r6}> >>\nendobj");
        let r3 = pdf_r6.len();
        pdf_r6.extend_from_slice(b"3 0 obj\n<< /Type /Pages /Kids [] /Count 0 >>\nendobj\n");
        let r5 = pdf_r6.len();
        let _ = writeln!(
            pdf_r6,
            "5 0 obj\n<< /Filter /Standard /V 5 /R 6 /Length 256 /P -4 /O <{}> /U <{}> /UE <{}> /OE <{}> /CF << /StdCF << /CFM /AESV3 /Length 32 >> >> /StmF /StdCF /StrF /StdCF >>\nendobj",
            hex_upper(&o_entry),
            hex_upper(&u_entry),
            hex_upper(&ue),
            hex_upper(&ue),
        );
        let rx = pdf_r6.len();
        let _ = write!(
            pdf_r6,
            "xref\n0 6\n0000000000 65535 f \n{r1:010} 00000 n \n{r2:010} 00000 n \n{r3:010} 00000 n \n0000000000 65535 f \n{r5:010} 00000 n \ntrailer\n<< /Size 6 /Root 1 0 R /Info 2 0 R /Encrypt 5 0 R /ID [<{0}> <{0}>] >>\nstartxref\n{rx}\n%%EOF\n",
            hex_upper(&fid),
        );
        assert!(decrypt_pdf_14_bytes(&pdf_r6, "bad").is_err());
        let dec_r6 = decrypt_pdf_14_bytes(&pdf_r6, "Pass2026!").expect("r6 aes256 unlock");
        assert!(find_subslice(&dec_r6, b"AES256-R6-OK").is_some());
    }

    #[test]
    fn v18_book_dewarp_and_edge_finger_removal_work() {
        let mut page = make_rgba(240, 320, [248, 248, 245, 255]);
        // Skin-tone finger intrusion on the left margin
        fill_rect(&mut page, 240, 0, 120, 26, 175, [212, 152, 118, 255]);
        let (cleaned, f_rep) = remove_edge_fingers_v18(&page, 240, 320);
        assert!(f_rep.regions_removed >= 1);
        assert!(f_rep.pixels_inpainted > 100);
        let center_o = (145 * 240 + 10) * 4;
        assert!(cleaned[center_o] > 220 && cleaned[center_o + 1] > 220);

        // Curved horizontal text lines for mesh dewarp
        let mut curved = make_rgba(260, 200, [252, 252, 250, 255]);
        for line_idx in 0..8usize {
            let base_y = 32.0 + line_idx as f64 * 18.0;
            for x in 18..242usize {
                let u = (x as f64 - 130.0) / 130.0;
                let y = (base_y + 14.0 * u * u).round() as usize;
                if y + 2 < 200 {
                    for dy in 0..2 {
                        let o = ((y + dy) * 260 + x) * 4;
                        curved[o..o + 4].copy_from_slice(&[24, 24, 28, 255]);
                    }
                }
            }
        }
        let (_warped, ow, oh, d_rep) = dewarp_curved_book_page_v18(&curved, 260, 200);
        assert!(d_rep.applied);
        assert!(ow >= 260 && oh == 200);
    }

    #[test]
    fn v18_multi_table_xlsx_merge_multi_sheet_and_append_same_header() {
        let t1 = DocRecognizedTable {
            rows: vec![
                vec!["品名".into(), "金额".into()],
                vec!["交通费".into(), "120".into()],
            ],
            column_count: 2,
            merged_cells: Vec::new(),
        };
        let t2 = DocRecognizedTable {
            rows: vec![
                vec!["品名".into(), "金额".into()],
                vec!["住宿费".into(), "580".into()],
                vec!["餐补".into(), "90".into()],
            ],
            column_count: 2,
            merged_cells: Vec::new(),
        };
        let (multi_bytes, multi_stats) = export_merged_tables_to_xlsx_v18(
            &[t1.clone(), t2.clone()],
            MergedXlsxModeV18::MultiSheet,
            &["一月".into(), "二月".into()],
        )
        .expect("multi sheet");
        assert_eq!(multi_stats.sheet_count, 2);
        assert_eq!(multi_stats.total_rows, 5);
        let entries = doc_pro_suite::read_zip_archive_entries(&multi_bytes).expect("zip");
        assert!(entries.contains_key("xl/worksheets/sheet1.xml"));
        assert!(entries.contains_key("xl/worksheets/sheet2.xml"));

        let (_app_bytes, app_stats) = export_merged_tables_to_xlsx_v18(
            &[t1, t2],
            MergedXlsxModeV18::AppendSameHeader,
            &["全年汇总".into()],
        )
        .expect("append header");
        assert_eq!(app_stats.sheet_count, 1);
        assert_eq!(app_stats.deduped_header_rows, 1);
        assert_eq!(app_stats.total_rows, 4);
    }
}
