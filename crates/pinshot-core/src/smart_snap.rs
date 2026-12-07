use crate::types::{RectArea, SmartSnapCandidate};

const MAX_ANALYSIS_DIM: usize = 960;
const MIN_CANDIDATE_WIDTH_PX: u32 = 64;
const MIN_CANDIDATE_HEIGHT_PX: u32 = 44;
const MAX_CANDIDATES: usize = 24;

/// Detects rectangular desktop UI regions (windows, panels, cards, dialogs) directly
/// from screenshot RGBA pixels using Sobel/gradient edge projections with dark-mode
/// adaptive thresholds and IoU Non-Maximum Suppression.
pub fn detect_smart_snap_regions(
    rgba: &[u8],
    width: u32,
    height: u32,
) -> Vec<SmartSnapCandidate> {
    let w = width as usize;
    let h = height as usize;
    if w < MIN_CANDIDATE_WIDTH_PX as usize
        || h < MIN_CANDIDATE_HEIGHT_PX as usize
        || rgba.len() < w.saturating_mul(h).saturating_mul(4)
    {
        return Vec::new();
    }

    let step = ((w.max(h) as f64) / (MAX_ANALYSIS_DIM as f64))
        .ceil()
        .max(1.0) as usize;
    let dw = (w / step).max(1);
    let dh = (h / step).max(1);
    if dw < 16 || dh < 16 {
        return Vec::new();
    }

    // Build max-contrast luma grid so 1-2px thin borders on 4K/Retina displays survive downsampling.
    let mut luma = vec![0u8; dw * dh];
    let mut sum_luma: u64 = 0;
    for dy in 0..dh {
        let sy0 = dy * step;
        let sy1 = (sy0 + step).min(h);
        for dx in 0..dw {
            let sx0 = dx * step;
            let sx1 = (sx0 + step).min(w);
            let mut min_v = 255u8;
            let mut max_v = 0u8;
            let mut center_v = 0u8;
            let cy = (sy0 + sy1) / 2;
            let cx = (sx0 + sx1) / 2;
            for sy in sy0..sy1 {
                for sx in sx0..sx1 {
                    let idx = (sy * w + sx) * 4;
                    let lv = rgb_to_luma(rgba[idx], rgba[idx + 1], rgba[idx + 2]);
                    if lv < min_v {
                        min_v = lv;
                    }
                    if lv > max_v {
                        max_v = lv;
                    }
                    if sy == cy && sx == cx {
                        center_v = lv;
                    }
                }
            }
            // Pick extremal edge value if cell spans a thin border, else center luminance.
            let val = if max_v.saturating_sub(min_v) >= 10 {
                if max_v.saturating_sub(center_v) >= center_v.saturating_sub(min_v) {
                    max_v
                } else {
                    min_v
                }
            } else {
                center_v
            };
            luma[dy * dw + dx] = val;
            sum_luma += val as u64;
        }
    }

    let mean_luma = (sum_luma as f64) / ((dw * dh) as f64);
    // Lower edge sensitivity on dark-mode screens (#1E293B on #0F172A has ~14 luma delta).
    let edge_threshold: i32 = if mean_luma < 64.0 { 7 } else { 14 };

    let mut horiz_edges = vec![0u8; dw * dh];
    let mut vert_edges = vec![0u8; dw * dh];
    let mut row_counts = vec![0usize; dh];
    let mut col_counts = vec![0usize; dw];

    for (y, row_count) in row_counts.iter_mut().enumerate().take(dh - 1).skip(1) {
        let row_off = y * dw;
        for (x, col_count) in col_counts.iter_mut().enumerate().take(dw - 1).skip(1) {
            let gy = (luma[row_off + dw + x] as i32 - luma[row_off - dw + x] as i32).abs();
            let gx = (luma[row_off + x + 1] as i32 - luma[row_off + x - 1] as i32).abs();
            if gy >= edge_threshold {
                horiz_edges[row_off + x] = 1;
                *row_count += 1;
            }
            if gx >= edge_threshold {
                vert_edges[row_off + x] = 1;
                *col_count += 1;
            }
        }
    }

    let min_row_hits = ((dw as f64) * 0.08).max(8.0) as usize;
    let min_col_hits = ((dh as f64) * 0.08).max(8.0) as usize;

    let strong_rows = collect_peaks(&row_counts, min_row_hits, 3, 28);
    let strong_cols = collect_peaks(&col_counts, min_col_hits, 3, 28);

    if strong_rows.len() < 2 || strong_cols.len() < 2 {
        return Vec::new();
    }

    let min_dw = (MIN_CANDIDATE_WIDTH_PX as usize / step).max(8);
    let min_dh = (MIN_CANDIDATE_HEIGHT_PX as usize / step).max(6);
    let max_area = ((dw * dh) as f64) * 0.94;

    let mut raw_candidates: Vec<SmartSnapCandidate> = Vec::new();
    for (ri, &y0) in strong_rows.iter().enumerate() {
        for &y1 in &strong_rows[(ri + 1)..] {
            let bh = y1.saturating_sub(y0);
            if bh < min_dh {
                continue;
            }
            for (ci, &x0) in strong_cols.iter().enumerate() {
                for &x1 in &strong_cols[(ci + 1)..] {
                    let bw = x1.saturating_sub(x0);
                    if bw < min_dw {
                        continue;
                    }
                    if (bw * bh) as f64 > max_area {
                        continue;
                    }

                    let top_cov = horizontal_coverage(&horiz_edges, dw, y0, x0, x1);
                    let bot_cov = horizontal_coverage(&horiz_edges, dw, y1, x0, x1);
                    let left_cov = vertical_coverage(&vert_edges, dw, x0, y0, y1);
                    let right_cov = vertical_coverage(&vert_edges, dw, x1, y0, y1);

                    let min_side = top_cov.min(bot_cov).min(left_cov).min(right_cov);
                    let avg_cov = (top_cov + bot_cov + left_cov + right_cov) * 0.25;
                    if min_side >= 0.45 && avg_cov >= 0.62 {
                        let rx = (x0 * step) as i32;
                        let ry = (y0 * step) as i32;
                        let rw = ((x1 - x0) * step).min(w.saturating_sub(x0 * step)) as u32;
                        let rh = ((y1 - y0) * step).min(h.saturating_sub(y0 * step)) as u32;
                        if rw >= MIN_CANDIDATE_WIDTH_PX && rh >= MIN_CANDIDATE_HEIGHT_PX {
                            raw_candidates.push(SmartSnapCandidate {
                                rect: RectArea {
                                    x: rx,
                                    y: ry,
                                    width: rw,
                                    height: rh,
                                },
                                confidence: avg_cov.clamp(0.0, 1.0),
                            });
                        }
                    }
                }
            }
        }
    }

    // Sort highest confidence first, then larger area for tie-break.
    raw_candidates.sort_by(|a, b| {
        b.confidence
            .partial_cmp(&a.confidence)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                let aa = u64::from(a.rect.width) * u64::from(a.rect.height);
                let ba = u64::from(b.rect.width) * u64::from(b.rect.height);
                ba.cmp(&aa)
            })
    });

    // NMS deduplication for overlapping/near-identical border rectangles.
    let mut kept: Vec<SmartSnapCandidate> = Vec::new();
    for cand in raw_candidates {
        let duplicate = kept.iter().any(|k| rect_iou(k.rect, cand.rect) >= 0.80);
        if !duplicate {
            kept.push(cand);
            if kept.len() >= MAX_CANDIDATES {
                break;
            }
        }
    }

    kept
}

#[inline]
fn rgb_to_luma(r: u8, g: u8, b: u8) -> u8 {
    ((u32::from(r) * 77 + u32::from(g) * 150 + u32::from(b) * 29) >> 8) as u8
}

fn collect_peaks(counts: &[usize], min_val: usize, merge_dist: usize, limit: usize) -> Vec<usize> {
    let mut peaks: Vec<(usize, usize)> = Vec::new();
    let mut i = 1;
    while i + 1 < counts.len() {
        let c = counts[i];
        if c >= min_val && c >= counts[i - 1] && c >= counts[i + 1] {
            if let Some(last) = peaks.last_mut() {
                if i.saturating_sub(last.0) <= merge_dist {
                    if c > last.1 {
                        *last = (i, c);
                    }
                    i += 1;
                    continue;
                }
            }
            peaks.push((i, c));
        }
        i += 1;
    }

    peaks.sort_by_key(|a| std::cmp::Reverse(a.1));
    peaks.truncate(limit);
    let mut indices: Vec<usize> = peaks.into_iter().map(|(idx, _)| idx).collect();
    indices.sort_unstable();
    indices
}

fn horizontal_coverage(edges: &[u8], dw: usize, y: usize, x0: usize, x1: usize) -> f32 {
    if x1 <= x0 {
        return 0.0;
    }
    let span = x1 - x0;
    let y_start = y.saturating_sub(1);
    let y_end = (y + 1).min((edges.len() / dw).saturating_sub(1));
    let mut hits = 0usize;
    for x in x0..x1 {
        let mut found = false;
        for yy in y_start..=y_end {
            if edges[yy * dw + x] != 0 {
                found = true;
                break;
            }
        }
        if found {
            hits += 1;
        }
    }
    (hits as f32) / (span as f32)
}

fn vertical_coverage(edges: &[u8], dw: usize, x: usize, y0: usize, y1: usize) -> f32 {
    if y1 <= y0 {
        return 0.0;
    }
    let span = y1 - y0;
    let x_start = x.saturating_sub(1);
    let x_end = (x + 1).min(dw.saturating_sub(1));
    let mut hits = 0usize;
    for y in y0..y1 {
        let row_off = y * dw;
        let mut found = false;
        for xx in x_start..=x_end {
            if edges[row_off + xx] != 0 {
                found = true;
                break;
            }
        }
        if found {
            hits += 1;
        }
    }
    (hits as f32) / (span as f32)
}

fn rect_iou(a: RectArea, b: RectArea) -> f32 {
    let ax2 = a.x + a.width as i32;
    let ay2 = a.y + a.height as i32;
    let bx2 = b.x + b.width as i32;
    let by2 = b.y + b.height as i32;

    let ix1 = a.x.max(b.x);
    let iy1 = a.y.max(b.y);
    let ix2 = ax2.min(bx2);
    let iy2 = ay2.min(by2);
    if ix2 <= ix1 || iy2 <= iy1 {
        return 0.0;
    }
    let inter = (ix2 - ix1) as f64 * (iy2 - iy1) as f64;
    let area_a = f64::from(a.width) * f64::from(a.height);
    let area_b = f64::from(b.width) * f64::from(b.height);
    let union = area_a + area_b - inter;
    if union <= 0.0 {
        0.0
    } else {
        (inter / union) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fill_rect(buf: &mut [u8], w: u32, x0: u32, y0: u32, rw: u32, rh: u32, color: [u8; 4]) {
        for y in y0..(y0 + rh) {
            for x in x0..(x0 + rw) {
                let idx = ((y * w + x) * 4) as usize;
                buf[idx..idx + 4].copy_from_slice(&color);
            }
        }
    }

    #[test]
    fn detects_bright_and_dark_ui_panels() {
        let (w, h) = (640u32, 400u32);
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        // Dark mode canvas #0F172A with low-contrast card #1E293B
        fill_rect(&mut rgba, w, 0, 0, w, h, [0x0F, 0x17, 0x2A, 255]);
        fill_rect(&mut rgba, w, 120, 80, 320, 200, [0x1E, 0x29, 0x3B, 255]);

        let cands = detect_smart_snap_regions(&rgba, w, h);
        assert!(!cands.is_empty(), "should detect dark-theme card");
        let matched = cands.iter().any(|c| {
            (c.rect.x - 120).abs() <= 8
                && (c.rect.y - 80).abs() <= 8
                && (c.rect.width as i32 - 320).abs() <= 16
                && (c.rect.height as i32 - 200).abs() <= 16
        });
        assert!(matched, "expected rect near (120,80,320,200), got {cands:?}");
    }

    #[test]
    fn returns_empty_for_uniform_canvas_and_undersized_input() {
        let uniform = vec![240u8; 320 * 240 * 4];
        assert!(detect_smart_snap_regions(&uniform, 320, 240).is_empty());
        assert!(detect_smart_snap_regions(&[0u8; 16], 2, 2).is_empty());
    }
}
