use crate::types::DEFAULT_MAX_SCROLL_HEIGHT_PX;

pub const SCROLL_STATUS_STATIC: u8 = 0;
pub const SCROLL_STATUS_MATCHED: u8 = 1;
pub const SCROLL_STATUS_BLANK: u8 = 2;
pub const SCROLL_STATUS_ROLLED_BACK: u8 = 3;
pub const SCROLL_STATUS_UNMATCHED: u8 = 4;

const SIGNATURE_COLS: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollMatchResult {
    pub status_code: u8,
    pub delta_y: i32,
    pub sticky_header_px: u32,
    pub sticky_footer_px: u32,
    pub confidence: f32,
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

    let prev_sig = build_row_signatures(prev_rgba, w, h);
    let curr_sig = build_row_signatures(curr_rgba, w, h);

    if signature_variance(&curr_sig) < 12.0 || signature_variance(&prev_sig) < 12.0 {
        return ScrollMatchResult {
            status_code: SCROLL_STATUS_BLANK,
            delta_y: 0,
            sticky_header_px: 0,
            sticky_footer_px: 0,
            confidence: 0.0,
        };
    }

    // Per-row difference to detect static frame + sticky header/footer bands.
    let mut row_diffs = vec![0.0f32; h];
    let mut total_diff = 0.0f32;
    for (y, diff_slot) in row_diffs.iter_mut().enumerate() {
        let d = row_sad(&prev_sig[y], &curr_sig[y]);
        *diff_slot = d;
        total_diff += d;
    }
    let avg_diff = total_diff / (h as f32);
    if avg_diff < 1.2 {
        return ScrollMatchResult {
            status_code: SCROLL_STATUS_STATIC,
            delta_y: 0,
            sticky_header_px: 0,
            sticky_footer_px: 0,
            confidence: 1.0,
        };
    }

    let max_header = (h * 30) / 100;
    let mut sticky_header = 0usize;
    while sticky_header < max_header && row_diffs[sticky_header] < 1.5 {
        sticky_header += 1;
    }
    // Ignore trivial 1-3px coincidental matches at the top edge.
    if sticky_header < 8 {
        sticky_header = 0;
    }

    let max_footer = (h * 25) / 100;
    let mut sticky_footer = 0usize;
    while sticky_footer < max_footer && row_diffs[h - 1 - sticky_footer] < 1.5 {
        sticky_footer += 1;
    }
    if sticky_footer < 8 {
        sticky_footer = 0;
    }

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

    let (best_down_dy, best_down_score) =
        search_best_shift(&prev_sig[top..bottom], &curr_sig[top..bottom], min_dy, max_dy, true);
    let (_best_up_dy, best_up_score) =
        search_best_shift(&prev_sig[top..bottom], &curr_sig[top..bottom], min_dy, max_dy, false);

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

    let sh = (sticky_header_px as usize).min(fh / 3);
    let sf = (sticky_footer_px as usize).min(fh / 4);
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

fn build_row_signatures(rgba: &[u8], w: usize, h: usize) -> Vec<[f32; SIGNATURE_COLS]> {
    let mut sigs = vec![[0.0f32; SIGNATURE_COLS]; h];
    for (y, row_sig) in sigs.iter_mut().enumerate() {
        let row_off = y * w * 4;
        for (c, slot) in row_sig.iter_mut().enumerate() {
            let x = (c * w) / SIGNATURE_COLS;
            let idx = row_off + x * 4;
            *slot = 0.299 * f32::from(rgba[idx])
                + 0.587 * f32::from(rgba[idx + 1])
                + 0.114 * f32::from(rgba[idx + 2]);
        }
    }
    sigs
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
}
