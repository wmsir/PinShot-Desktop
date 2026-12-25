use crate::types::DEFAULT_MAX_SCROLL_HEIGHT_PX;

pub const SCROLL_STATUS_STATIC: u8 = 0;
pub const SCROLL_STATUS_MATCHED: u8 = 1;
pub const SCROLL_STATUS_BLANK: u8 = 2;
pub const SCROLL_STATUS_ROLLED_BACK: u8 = 3;
pub const SCROLL_STATUS_UNMATCHED: u8 = 4;

const SIGNATURE_COLS: usize = 64;
const GRADIENT_BANDS: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollMatchResult {
    pub status_code: u8,
    pub delta_y: i32,
    pub sticky_header_px: u32,
    pub sticky_footer_px: u32,
    pub confidence: f32,
}

/// Detected active scrolling inner viewport within a complex nested desktop window
/// (excluding stationary top toolbars, bottom chat input boxes, left sidebars, and right scrollbar tracks).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScrollSubViewport {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub top_stationary_px: u32,
    pub bottom_stationary_px: u32,
    pub left_stationary_px: u32,
    pub right_stationary_px: u32,
}

/// Automatically detects the active scrollable sub-viewport between two consecutive RGBA frames,
/// cropping out stationary left sidebars, right sidebars / counter-moving scrollbar tracks,
/// top toolbars, and bottom chat input boxes before vertical template matching.
pub fn detect_active_scroll_subviewport(
    prev_rgba: &[u8],
    curr_rgba: &[u8],
    width: u32,
    height: u32,
) -> ScrollSubViewport {
    let w = width as usize;
    let h = height as usize;
    let expected = w.saturating_mul(h).saturating_mul(4);
    if w < 16 || h < 32 || prev_rgba.len() < expected || curr_rgba.len() < expected {
        return ScrollSubViewport {
            x: 0,
            y: 0,
            width,
            height,
            top_stationary_px: 0,
            bottom_stationary_px: 0,
            left_stationary_px: 0,
            right_stationary_px: 0,
        };
    }

    // 1. Sample per-column temporal motion across interior rows [12%..88%] to locate sidebars & scrollbar tracks
    let y_probe_start = (h * 12) / 100;
    let y_probe_end = ((h * 88) / 100).max(y_probe_start + 1);
    let y_step = ((y_probe_end - y_probe_start) / 64).max(1);
    let mut col_motion = vec![0.0_f32; w];
    for (x, col_slot) in col_motion.iter_mut().enumerate() {
        let mut diff_sum = 0.0_f32;
        let mut samples = 0_u32;
        let mut y = y_probe_start;
        while y < y_probe_end {
            let idx = (y * w + x) * 4;
            let lp = 0.299 * f32::from(prev_rgba[idx])
                + 0.587 * f32::from(prev_rgba[idx + 1])
                + 0.114 * f32::from(prev_rgba[idx + 2]);
            let lc = 0.299 * f32::from(curr_rgba[idx])
                + 0.587 * f32::from(curr_rgba[idx + 1])
                + 0.114 * f32::from(curr_rgba[idx + 2]);
            diff_sum += (lp - lc).abs();
            samples += 1;
            y += y_step;
        }
        *col_slot = diff_sum / (samples.max(1) as f32);
    }

    // Smooth column motion with a 5-px box window so 1px divider lines don't split active panes
    let mut smooth_col = vec![0.0_f32; w];
    for (x, out_slot) in smooth_col.iter_mut().enumerate() {
        let c0 = x.saturating_sub(2);
        let c1 = (x + 3).min(w);
        let sum: f32 = col_motion[c0..c1].iter().sum();
        *out_slot = sum / ((c1 - c0) as f32);
    }

    let max_left = (w * 58) / 100;
    let mut left_px = 0_usize;
    let mut spike_budget = 3_usize;
    while left_px < max_left {
        if smooth_col[left_px] < 1.65 {
            left_px += 1;
        } else if spike_budget > 0 && left_px + 3 < max_left && smooth_col[left_px + 3] < 1.65 {
            spike_budget -= 1;
            left_px += 1;
        } else {
            break;
        }
    }
    if left_px < 8 {
        left_px = 0;
    }

    // Always strip stationary right panel (up to 45% width) AND narrow right scrollbar track (up to 20px)
    let scrollbar_guard = if w >= 120 { (w / 16).clamp(10, 20) } else { 0 };
    let max_right = (w * 45) / 100;
    let mut right_px = 0_usize;
    while right_px < max_right && smooth_col[w - 1 - right_px] < 1.65 {
        right_px += 1;
    }
    // If a moving scrollbar thumb occupies the outermost 4..20px followed by a static gutter, strip past it
    if right_px < scrollbar_guard {
        right_px = scrollbar_guard;
    }
    while right_px < max_right && w > right_px && smooth_col[w - 1 - right_px] < 1.55 {
        right_px += 1;
    }

    if left_px + right_px + 32 > w {
        // Fallback when entire frame is nearly stationary: keep full horizontal span minus scrollbar guard
        left_px = 0;
        right_px = scrollbar_guard.min(w / 6);
    }

    let x0 = left_px;
    let x1 = w.saturating_sub(right_px).max(x0 + 16).min(w);
    let sub_w = x1 - x0;

    // 2. Measure per-row temporal difference ONLY within active horizontal span [x0..x1)
    let x_step = (sub_w / 64).max(1);
    let mut row_diffs = vec![0.0_f32; h];
    for (y, row_slot) in row_diffs.iter_mut().enumerate() {
        let row_off = y * w * 4;
        let mut diff_sum = 0.0_f32;
        let mut cnt = 0_u32;
        let mut x = x0;
        while x < x1 {
            let idx = row_off + x * 4;
            let lp = 0.299 * f32::from(prev_rgba[idx])
                + 0.587 * f32::from(prev_rgba[idx + 1])
                + 0.114 * f32::from(prev_rgba[idx + 2]);
            let lc = 0.299 * f32::from(curr_rgba[idx])
                + 0.587 * f32::from(curr_rgba[idx + 1])
                + 0.114 * f32::from(curr_rgba[idx + 2]);
            diff_sum += (lp - lc).abs();
            cnt += 1;
            x += x_step;
        }
        *row_slot = diff_sum / (cnt.max(1) as f32);
    }

    // Top stationary toolbar (up to 40% height) & bottom stationary chat input box (up to 45% height)
    let max_top = (h * 40) / 100;
    let mut top_px = 0_usize;
    while top_px < max_top && row_diffs[top_px] < 1.65 {
        top_px += 1;
    }
    if top_px < 8 {
        top_px = 0;
    }

    let max_bottom = (h * 45) / 100;
    let mut bottom_px = 0_usize;
    while bottom_px < max_bottom && row_diffs[h - 1 - bottom_px] < 1.65 {
        bottom_px += 1;
    }
    if bottom_px < 8 {
        bottom_px = 0;
    }

    if top_px + bottom_px + 24 >= h {
        top_px = 0;
        bottom_px = 0;
    }

    let active_h = h.saturating_sub(top_px).saturating_sub(bottom_px).max(16);
    ScrollSubViewport {
        x: x0 as u32,
        y: top_px as u32,
        width: sub_w as u32,
        height: active_h as u32,
        top_stationary_px: top_px as u32,
        bottom_stationary_px: bottom_px as u32,
        left_stationary_px: x0 as u32,
        right_stationary_px: (w - x1) as u32,
    }
}

/// Analyzes two consecutive RGBA8888 frames captured during a long screenshot.
/// - Rejects blank / uniform pages (`SCROLL_STATUS_BLANK`)
/// - Rejects static / unmoved frames (`SCROLL_STATUS_STATIC`)
/// - Automatically detects and excludes static Sticky Header & Sticky Footer bands
/// - Detects and rejects upward scroll rollback (`SCROLL_STATUS_ROLLED_BACK`)
/// - Returns exact pixel scroll delta `delta_y` via combined NCC + SAD row-signature matching.
pub fn analyze_scroll_frame(
    prev_rgba: &[u8],
    curr_rgba: &[u8],
    width: u32,
    height: u32,
    min_scroll_delta_px: u32,
) -> ScrollMatchResult {
    let w = width as usize;
    let h = height as usize;
    let expected = w.saturating_mul(h).saturating_mul(4);
    if w < 16 || h < 32 || prev_rgba.len() < expected || curr_rgba.len() < expected {
        return ScrollMatchResult {
            status_code: SCROLL_STATUS_UNMATCHED,
            delta_y: 0,
            sticky_header_px: 0,
            sticky_footer_px: 0,
            confidence: 0.0,
        };
    }

    let full_prev_sig = build_row_signatures_in_span(prev_rgba, w, h, 0, w);
    let full_curr_sig = build_row_signatures_in_span(curr_rgba, w, h, 0, w);

    if signature_variance(&full_curr_sig) < 12.0 || signature_variance(&full_prev_sig) < 12.0 {
        return ScrollMatchResult {
            status_code: SCROLL_STATUS_BLANK,
            delta_y: 0,
            sticky_header_px: 0,
            sticky_footer_px: 0,
            confidence: 0.0,
        };
    }

    // Detect inner scrolling sub-viewport (excluding stationary left sidebar, right scrollbar, top toolbar & bottom input box)
    let sub = detect_active_scroll_subviewport(prev_rgba, curr_rgba, width, height);
    let x0 = sub.x as usize;
    let x1 = (sub.x + sub.width).min(width) as usize;
    let prev_sig = build_row_signatures_in_span(prev_rgba, w, h, x0, x1);
    let curr_sig = build_row_signatures_in_span(curr_rgba, w, h, x0, x1);

    let mut total_diff = 0.0_f32;
    for y in 0..h {
        total_diff += row_sad(&prev_sig[y], &curr_sig[y]);
    }
    let avg_diff = total_diff / (h as f32);
    if avg_diff < 1.15 {
        return ScrollMatchResult {
            status_code: SCROLL_STATUS_STATIC,
            delta_y: 0,
            sticky_header_px: 0,
            sticky_footer_px: 0,
            confidence: 1.0,
        };
    }

    let sticky_header = sub.top_stationary_px as usize;
    let sticky_footer = sub.bottom_stationary_px as usize;
    let top = sticky_header;
    let bottom = h.saturating_sub(sticky_footer);
    if bottom <= top + 24 {
        return ScrollMatchResult {
            status_code: SCROLL_STATUS_STATIC,
            delta_y: 0,
            sticky_header_px: sticky_header as u32,
            sticky_footer_px: sticky_footer as u32,
            confidence: 0.0,
        };
    }

    let active_h = bottom - top;
    let min_dy = (min_scroll_delta_px as usize).clamp(4, active_h / 2);
    let max_dy = ((active_h * 82) / 100).max(min_dy + 1);

    let (mut best_down_dy, mut best_down_score) = search_best_shift(
        &prev_sig[top..bottom],
        &curr_sig[top..bottom],
        min_dy,
        max_dy,
        true,
    );
    let (_best_up_dy, mut best_up_score) = search_best_shift(
        &prev_sig[top..bottom],
        &curr_sig[top..bottom],
        min_dy,
        max_dy,
        false,
    );

    // Multi-band vertical/horizontal edge-gradient correlation fallback for custom-rendered
    // canvases and virtualized lists with dynamic hover tints or background gradients.
    if best_down_score < 0.78 && best_up_score < 0.82 {
        let prev_grad = build_multiband_gradient_signatures(prev_rgba, w, top, bottom, x0, x1);
        let curr_grad = build_multiband_gradient_signatures(curr_rgba, w, top, bottom, x0, x1);
        let (g_down_dy, g_down_score) =
            search_best_shift_multiband_gradient(&prev_grad, &curr_grad, min_dy, max_dy, true);
        let (_g_up_dy, g_up_score) =
            search_best_shift_multiband_gradient(&prev_grad, &curr_grad, min_dy, max_dy, false);
        if g_up_score > best_up_score {
            best_up_score = g_up_score;
        }
        if g_down_score >= 0.76 && g_down_score > best_down_score {
            best_down_dy = g_down_dy;
            best_down_score = g_down_score.max(0.78);
        }
    }

    if best_up_score >= 0.82 && best_up_score > best_down_score + 0.05 {
        return ScrollMatchResult {
            status_code: SCROLL_STATUS_ROLLED_BACK,
            delta_y: 0,
            sticky_header_px: sticky_header as u32,
            sticky_footer_px: sticky_footer as u32,
            confidence: best_up_score,
        };
    }

    if best_down_dy >= min_dy && best_down_score >= 0.78 {
        return ScrollMatchResult {
            status_code: SCROLL_STATUS_MATCHED,
            delta_y: best_down_dy as i32,
            sticky_header_px: sticky_header as u32,
            sticky_footer_px: sticky_footer as u32,
            confidence: best_down_score,
        };
    }

    ScrollMatchResult {
        status_code: SCROLL_STATUS_UNMATCHED,
        delta_y: 0,
        sticky_header_px: sticky_header as u32,
        sticky_footer_px: sticky_footer as u32,
        confidence: best_down_score,
    }
}

/// Vertically composes captured RGBA frames using matched scroll deltas while excluding
/// repeated sticky headers/footers and enforcing the `max_height_px` OOM cap.
pub fn compose_scroll_rgba(
    frames: &[(&[u8], u32)],
    width: u32,
    frame_height: u32,
    sticky_header_px: u32,
    sticky_footer_px: u32,
    max_height_px: u32,
) -> Result<(Vec<u8>, u32, u32), String> {
    if frames.is_empty() || width == 0 || frame_height == 0 {
        return Err("没有可拼接的帧数据".to_string());
    }
    let w = width as usize;
    let fh = frame_height as usize;
    let row_bytes = w * 4;
    let frame_bytes = row_bytes * fh;
    let cap_h = (if max_height_px == 0 {
        DEFAULT_MAX_SCROLL_HEIGHT_PX
    } else {
        max_height_px
    }) as usize;

    let sh = (sticky_header_px as usize).min((fh * 42) / 100);
    let sf = (sticky_footer_px as usize).min((fh * 45) / 100);
    let content_end = fh.saturating_sub(sf);
    if content_end <= sh {
        return Err("有效滚动内容高度不足".to_string());
    }

    for (rgba, _) in frames {
        if rgba.len() < frame_bytes {
            return Err("帧缓冲区字节长度不匹配".to_string());
        }
    }

    let mut out_rows: Vec<u8> = Vec::new();
    // Base frame: header + initial scrollable body
    let base_rows = content_end.min(cap_h);
    out_rows.extend_from_slice(&frames[0].0[..(base_rows * row_bytes)]);
    let mut current_h = base_rows;

    // Append newly revealed bottom strips from subsequent frames.
    for (rgba, delta_y) in frames.iter().skip(1) {
        let dy = (*delta_y as usize).min(content_end.saturating_sub(sh));
        if dy == 0 {
            continue;
        }
        let avail = cap_h.saturating_sub(sf).saturating_sub(current_h);
        let take = dy.min(avail);
        if take == 0 {
            break;
        }
        let src_start_row = content_end.saturating_sub(dy);
        let byte_start = src_start_row * row_bytes;
        let byte_end = (src_start_row + take) * row_bytes;
        out_rows.extend_from_slice(&rgba[byte_start..byte_end]);
        current_h += take;
    }

    // Append sticky footer once from the last frame.
    if sf > 0 && current_h < cap_h {
        let take_sf = sf.min(cap_h - current_h);
        let last_rgba = frames[frames.len() - 1].0;
        let start = (fh - take_sf) * row_bytes;
        out_rows.extend_from_slice(&last_rgba[start..frame_bytes]);
        current_h += take_sf;
    }

    Ok((out_rows, width, current_h as u32))
}

fn build_row_signatures_in_span(
    rgba: &[u8],
    w: usize,
    h: usize,
    x0: usize,
    x1: usize,
) -> Vec<[f32; SIGNATURE_COLS]> {
    let span = x1.saturating_sub(x0).max(1);
    let mut sigs = vec![[0.0f32; SIGNATURE_COLS]; h];
    for (y, row_sig) in sigs.iter_mut().enumerate() {
        let row_off = y * w * 4;
        for (c, slot) in row_sig.iter_mut().enumerate() {
            let x = (x0 + (c * span) / SIGNATURE_COLS).min(w.saturating_sub(1));
            let idx = row_off + x * 4;
            *slot = 0.299 * f32::from(rgba[idx])
                + 0.587 * f32::from(rgba[idx + 1])
                + 0.114 * f32::from(rgba[idx + 2]);
        }
    }
    sigs
}

fn build_multiband_gradient_signatures(
    rgba: &[u8],
    w: usize,
    top: usize,
    bottom: usize,
    x0: usize,
    x1: usize,
) -> Vec<[f32; GRADIENT_BANDS]> {
    let rows = bottom.saturating_sub(top);
    let span = x1.saturating_sub(x0).max(GRADIENT_BANDS);
    let band_w = (span / GRADIENT_BANDS).max(1);
    let mut out = vec![[0.0_f32; GRADIENT_BANDS]; rows];
    let luma = |px: usize, py: usize| -> f32 {
        let off = (py * w + px) * 4;
        0.299 * f32::from(rgba[off])
            + 0.587 * f32::from(rgba[off + 1])
            + 0.114 * f32::from(rgba[off + 2])
    };

    for (r_idx, band_arr) in out.iter_mut().enumerate() {
        let y = top + r_idx;
        let ym = y.saturating_sub(1);
        let yp = (y + 1).min(bottom.saturating_sub(1));
        for (b, slot) in band_arr.iter_mut().enumerate() {
            let bx0 = x0 + b * band_w;
            let bx1 = if b + 1 == GRADIENT_BANDS {
                x1
            } else {
                (bx0 + band_w).min(x1)
            };
            let step = ((bx1.saturating_sub(bx0)) / 12).max(1);
            let mut grad_sum = 0.0_f32;
            let mut cnt = 0_u32;
            let mut x = bx0;
            while x < bx1 {
                let xm = x.saturating_sub(1);
                let xp = (x + 1).min(w.saturating_sub(1));
                let gy = (luma(x, yp) - luma(x, ym)).abs();
                let gx = (luma(xp, y) - luma(xm, y)).abs();
                grad_sum += gy + 0.5 * gx;
                cnt += 1;
                x += step;
            }
            *slot = grad_sum / (cnt.max(1) as f32);
        }
    }
    out
}

fn search_best_shift_multiband_gradient(
    prev: &[[f32; GRADIENT_BANDS]],
    curr: &[[f32; GRADIENT_BANDS]],
    min_dy: usize,
    max_dy: usize,
    downward: bool,
) -> (usize, f32) {
    let n = prev.len();
    let mut best_dy = 0_usize;
    let mut best_score = 0.0_f32;

    for dy in min_dy..=max_dy.min(n.saturating_sub(16)) {
        let overlap = n - dy;
        if overlap < 16 {
            break;
        }
        let step = (overlap / 64).max(1);
        let mut band_scores = [0.0_f32; GRADIENT_BANDS];
        let mut valid_bands = 0_u32;

        for (b, b_score) in band_scores.iter_mut().enumerate() {
            let mut sum_a = 0.0_f64;
            let mut sum_b = 0.0_f64;
            let mut sum_aa = 0.0_f64;
            let mut sum_bb = 0.0_f64;
            let mut sum_ab = 0.0_f64;
            let mut count = 0_u32;

            let mut r = 0_usize;
            while r < overlap {
                let (va, vb) = if downward {
                    (f64::from(prev[r + dy][b]), f64::from(curr[r][b]))
                } else {
                    (f64::from(prev[r][b]), f64::from(curr[r + dy][b]))
                };
                sum_a += va;
                sum_b += vb;
                sum_aa += va * va;
                sum_bb += vb * vb;
                sum_ab += va * vb;
                count += 1;
                r += step;
            }
            let samples = f64::from(count.max(1));
            let var_a = samples * sum_aa - sum_a * sum_a;
            let var_b = samples * sum_bb - sum_b * sum_b;
            if var_a > 1e-3 && var_b > 1e-3 {
                let num = samples * sum_ab - sum_a * sum_b;
                let ncc = (num / (var_a * var_b).sqrt()).clamp(0.0, 1.0) as f32;
                *b_score = ncc;
                valid_bands += 1;
            }
        }

        if valid_bands == 0 {
            continue;
        }
        let mut sorted = band_scores;
        sorted.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
        // Consensus of top active bands resists localized static overlays or hover badges
        let take = (valid_bands as usize).clamp(1, 3);
        let avg_top: f32 = sorted[..take].iter().sum::<f32>() / (take as f32);
        if avg_top > best_score {
            best_score = avg_top;
            best_dy = dy;
        }
    }

    (best_dy, best_score)
}

fn signature_variance(sigs: &[[f32; SIGNATURE_COLS]]) -> f32 {
    let total = (sigs.len() * SIGNATURE_COLS) as f64;
    if total == 0.0 {
        return 0.0;
    }
    let mut sum = 0.0f64;
    let mut sum_sq = 0.0f64;
    for row in sigs {
        for &v in row {
            let vf = f64::from(v);
            sum += vf;
            sum_sq += vf * vf;
        }
    }
    let mean = sum / total;
    ((sum_sq / total) - mean * mean).max(0.0) as f32
}

fn row_sad(a: &[f32; SIGNATURE_COLS], b: &[f32; SIGNATURE_COLS]) -> f32 {
    let diff: f32 = a.iter().zip(b.iter()).map(|(x, y)| (x - y).abs()).sum();
    diff / (SIGNATURE_COLS as f32)
}

fn search_best_shift(
    prev: &[[f32; SIGNATURE_COLS]],
    curr: &[[f32; SIGNATURE_COLS]],
    min_dy: usize,
    max_dy: usize,
    downward: bool,
) -> (usize, f32) {
    let n = prev.len();
    let mut best_dy = 0usize;
    let mut best_score = 0.0f32;

    for dy in min_dy..=max_dy.min(n.saturating_sub(16)) {
        let overlap = n - dy;
        if overlap < 16 {
            break;
        }
        let step = (overlap / 48).max(1);
        let mut sad_sum = 0.0f32;
        let mut count = 0usize;
        let mut sum_a = 0.0f64;
        let mut sum_b = 0.0f64;
        let mut sum_aa = 0.0f64;
        let mut sum_bb = 0.0f64;
        let mut sum_ab = 0.0f64;

        let mut r = 0usize;
        while r < overlap {
            let (ra, rb) = if downward {
                (&prev[r + dy], &curr[r])
            } else {
                (&prev[r], &curr[r + dy])
            };
            sad_sum += row_sad(ra, rb);
            for (&va_raw, &vb_raw) in ra.iter().step_by(2).zip(rb.iter().step_by(2)) {
                let va = f64::from(va_raw);
                let vb = f64::from(vb_raw);
                sum_a += va;
                sum_b += vb;
                sum_aa += va * va;
                sum_bb += vb * vb;
                sum_ab += va * vb;
            }
            count += 1;
            r += step;
        }

        let mean_sad = sad_sum / (count.max(1) as f32);
        let sad_score = (1.0 - mean_sad / 64.0).clamp(0.0, 1.0);

        let samples = (count * (SIGNATURE_COLS / 2)) as f64;
        let num = samples * sum_ab - sum_a * sum_b;
        let den = ((samples * sum_aa - sum_a * sum_a) * (samples * sum_bb - sum_b * sum_b))
            .max(0.0)
            .sqrt();
        let ncc = if den > 1e-6 {
            ((num / den) as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };

        let score = 0.55 * ncc + 0.45 * sad_score;
        if score > best_score {
            best_score = score;
            best_dy = dy;
        }
    }

    (best_dy, best_score)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_textured_page(w: u32, total_h: u32) -> Vec<u8> {
        let mut buf = vec![255u8; (w * total_h * 4) as usize];
        for y in 0..total_h {
            // Deterministic varied horizontal content bands
            let band = ((y / 14).wrapping_mul(53).wrapping_add(17)) % 200;
            for x in 0..w {
                let stripe = ((x.wrapping_mul(3) + y.wrapping_mul(7)) % 45) as u8;
                let v = ((band as u8).saturating_add(stripe)).min(245);
                let idx = ((y * w + x) * 4) as usize;
                buf[idx] = v;
                buf[idx + 1] = v.wrapping_add(19) % 240;
                buf[idx + 2] = 240u8.saturating_sub(v / 2);
                buf[idx + 3] = 255;
            }
        }
        buf
    }

    fn slice_viewport(
        page: &[u8],
        w: u32,
        vh: u32,
        scroll_y: u32,
        sticky_hdr: u32,
        sticky_ftr: u32,
    ) -> Vec<u8> {
        let row_bytes = (w * 4) as usize;
        let mut out = vec![0u8; row_bytes * (vh as usize)];
        for y in 0..vh {
            let dst_off = (y as usize) * row_bytes;
            if y < sticky_hdr {
                for x in 0..w {
                    let i = dst_off + (x as usize) * 4;
                    out[i..i + 4].copy_from_slice(&[24, 34, 60, 255]);
                }
            } else if y >= vh - sticky_ftr {
                for x in 0..w {
                    let i = dst_off + (x as usize) * 4;
                    out[i..i + 4].copy_from_slice(&[40, 48, 66, 255]);
                }
            } else {
                let src_y = scroll_y + y;
                let src_off = (src_y as usize) * row_bytes;
                out[dst_off..(dst_off + row_bytes)]
                    .copy_from_slice(&page[src_off..(src_off + row_bytes)]);
            }
        }
        out
    }

    #[test]
    fn matches_scroll_delta_with_sticky_header_and_footer() {
        let (w, vh) = (240u32, 300u32);
        let page = make_textured_page(w, 800);
        let f1 = slice_viewport(&page, w, vh, 0, 40, 28);
        let f2 = slice_viewport(&page, w, vh, 72, 40, 28);

        let m = analyze_scroll_frame(&f1, &f2, w, vh, 12);
        assert_eq!(m.status_code, SCROLL_STATUS_MATCHED);
        assert!((m.delta_y - 72).abs() <= 2, "got delta_y={}", m.delta_y);
        assert!(m.sticky_header_px >= 36);
        assert!(m.sticky_footer_px >= 24);

        let (stitched, sw, sh) = compose_scroll_rgba(
            &[(&f1, 0), (&f2, m.delta_y as u32)],
            w,
            vh,
            m.sticky_header_px,
            m.sticky_footer_px,
            16000,
        )
        .expect("compose");
        assert_eq!(sw, w);
        assert_eq!(sh, vh + m.delta_y as u32);
        assert_eq!(stitched.len(), (sw * sh * 4) as usize);
    }

    #[test]
    fn rejects_static_blank_and_upward_rollback() {
        let (w, vh) = (200u32, 240u32);
        let page = make_textured_page(w, 600);
        let f1 = slice_viewport(&page, w, vh, 0, 0, 0);
        let f2 = slice_viewport(&page, w, vh, 60, 0, 0);

        assert_eq!(
            analyze_scroll_frame(&f1, &f1, w, vh, 12).status_code,
            SCROLL_STATUS_STATIC
        );
        assert_eq!(
            analyze_scroll_frame(&f2, &f1, w, vh, 12).status_code,
            SCROLL_STATUS_ROLLED_BACK
        );

        let blank = vec![255u8; (w * vh * 4) as usize];
        assert_eq!(
            analyze_scroll_frame(&blank, &blank, w, vh, 12).status_code,
            SCROLL_STATUS_BLANK
        );
    }

    #[test]
    fn nested_subviewport_crops_left_sidebar_top_toolbar_bottom_chat_input_and_scrollbar() {
        let (w, vh) = (360_u32, 320_u32);
        let left_sidebar_w = 130_u32;
        let top_toolbar_h = 48_u32;
        let bottom_chat_box_h = 96_u32; // 30% height tall chat input box
        let scrollbar_w = 14_u32;
        let page = make_textured_page(w, 960);

        let render_nested = |scroll_y: u32, thumb_y: u32| -> Vec<u8> {
            let mut out = vec![255_u8; (w * vh * 4) as usize];
            for y in 0..vh {
                for x in 0..w {
                    let dst = ((y * w + x) * 4) as usize;
                    if x < left_sidebar_w {
                        // Stationary textured left conversation list sidebar (would break naive full-width NCC!)
                        let avatar = (((y / 28) * 67 + x * 5) % 210) as u8;
                        out[dst..dst + 4].copy_from_slice(&[avatar, 60, 95, 255]);
                    } else if y < top_toolbar_h {
                        out[dst..dst + 4].copy_from_slice(&[28, 36, 54, 255]);
                    } else if y >= vh - bottom_chat_box_h {
                        let btn = if x > 280 && y > vh - 40 { 220 } else { 44 };
                        out[dst..dst + 4].copy_from_slice(&[btn, 52, 68, 255]);
                    } else if x >= w - scrollbar_w {
                        // Counter-moving right scrollbar thumb (moves DOWN while content scrolls UP)
                        let in_thumb = y >= thumb_y && y < thumb_y + 36;
                        let c = if in_thumb { 140 } else { 232 };
                        out[dst..dst + 4].copy_from_slice(&[c, c, c, 255]);
                    } else {
                        let src_y = scroll_y + y;
                        let src = ((src_y * w + x) * 4) as usize;
                        out[dst..dst + 4].copy_from_slice(&page[src..src + 4]);
                    }
                }
            }
            out
        };

        let f1 = render_nested(0, 60);
        let f2 = render_nested(64, 110);

        let sub = detect_active_scroll_subviewport(&f1, &f2, w, vh);
        assert!(sub.left_stationary_px >= 124, "got left={}", sub.left_stationary_px);
        assert!(sub.top_stationary_px >= 44, "got top={}", sub.top_stationary_px);
        assert!(sub.bottom_stationary_px >= 90, "got bottom={}", sub.bottom_stationary_px);
        assert!(sub.right_stationary_px >= 10, "got right={}", sub.right_stationary_px);

        let matched = analyze_scroll_frame(&f1, &f2, w, vh, 10);
        assert_eq!(matched.status_code, SCROLL_STATUS_MATCHED);
        assert!((matched.delta_y - 64).abs() <= 2, "got delta_y={}", matched.delta_y);
        assert!(matched.sticky_header_px >= 44);
        assert!(matched.sticky_footer_px >= 90);
    }

    #[test]
    fn multiband_gradient_fallback_matches_virtual_list_with_dynamic_brightness_shift() {
        let (w, vh) = (260_u32, 260_u32);
        let page = make_textured_page(w, 800);
        let f1 = slice_viewport(&page, w, vh, 0, 0, 0);
        let mut f2 = slice_viewport(&page, w, vh, 58, 0, 0);
        // Simulate a custom-rendered canvas / virtual list that shifts global brightness/contrast
        // across frames (degrading raw SAD while preserving edge gradient structure).
        for px in f2.as_chunks_mut::<4>().0 {
            px[0] = (px[0] / 3).saturating_add(150);
            px[1] = (px[1] / 3).saturating_add(145);
            px[2] = (px[2] / 3).saturating_add(155);
        }

        let matched = analyze_scroll_frame(&f1, &f2, w, vh, 10);
        assert_eq!(matched.status_code, SCROLL_STATUS_MATCHED);
        assert!((matched.delta_y - 58).abs() <= 2, "got delta_y={}", matched.delta_y);
    }
}
