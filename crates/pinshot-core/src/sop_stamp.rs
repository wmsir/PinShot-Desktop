//! Pure-Rust click-callout overlay stamper and vertical SOP long-image composer.
//!
//! Draws high-contrast crimson focus rings, highlight frames, and numbered step badges
//! directly into RGBA framebuffers without external font dependencies, and stitches
//! multi-step SOP screenshots into a bounded vertical studio long-image PNG.

use crate::beautifier::{MAX_OUTPUT_DIMENSION_PX, MAX_OUTPUT_PIXELS};

#[derive(Debug, Clone, Copy)]
pub struct SopLongImageStep<'a> {
    pub step_number: u32,
    pub width: u32,
    pub height: u32,
    pub rgba: &'a [u8],
}

/// Stamps a high-contrast crimson focus box, click ring, and crisp numbered badge
/// onto an RGBA image buffer in place. All coordinates are clamped safely so out-of-bounds
/// or near-edge clicks never panic.
pub fn stamp_sop_click_callout(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    click_x: i32,
    click_y: i32,
    step_number: u32,
) {
    if width == 0 || height == 0 {
        return;
    }
    let expected = (width as usize)
        .saturating_mul(height as usize)
        .saturating_mul(4);
    if rgba.len() < expected {
        return;
    }

    let w = width as i32;
    let h = height as i32;
    let cx = click_x.clamp(0, w - 1);
    let cy = click_y.clamp(0, h - 1);

    let min_side = width.min(height) as f32;
    let scale = (min_side / 900.0).clamp(0.85, 1.85);

    // 1. Subtle crimson highlight frame centered around the click point
    let box_half_w = (72.0 * scale).round() as i32;
    let box_half_h = (28.0 * scale).round() as i32;
    let bx0 = (cx - box_half_w).clamp(2, (w - 4).max(2));
    let by0 = (cy - box_half_h).clamp(2, (h - 4).max(2));
    let bx1 = (cx + box_half_w).clamp(bx0 + 4, (w - 2).max(bx0 + 4).min(w - 1));
    let by1 = (cy + box_half_h).clamp(by0 + 4, (h - 2).max(by0 + 4).min(h - 1));

    fill_rect_blend(rgba, width, height, bx0, by0, bx1, by1, [239, 68, 68, 22]);
    let frame_thick = (2.0 * scale).round().clamp(2.0, 4.0) as i32;
    stroke_rect_blend(
        rgba,
        width,
        height,
        bx0 - 1,
        by0 - 1,
        bx1 + 1,
        by1 + 1,
        1,
        [255, 255, 255, 175],
    );
    stroke_rect_blend(
        rgba,
        width,
        height,
        bx0,
        by0,
        bx1,
        by1,
        frame_thick,
        [239, 68, 68, 235],
    );

    // 2. Concentric click ripple halo + crisp white-rimmed crimson focus circle + center dot
    let outer_r = 26.0 * scale;
    let ring_r = 16.0 * scale;
    let ring_thick = (3.0 * scale).clamp(2.5, 5.0);
    draw_circle_fill(rgba, width, height, cx as f32, cy as f32, outer_r, [239, 68, 68, 42]);
    draw_circle_ring(
        rgba,
        width,
        height,
        cx as f32,
        cy as f32,
        ring_r + 1.5,
        ring_thick + 2.2,
        [255, 255, 255, 230],
    );
    draw_circle_ring(
        rgba,
        width,
        height,
        cx as f32,
        cy as f32,
        ring_r,
        ring_thick,
        [220, 38, 38, 250],
    );
    draw_circle_fill(
        rgba,
        width,
        height,
        cx as f32,
        cy as f32,
        (4.5 * scale).clamp(3.0, 7.0),
        [220, 38, 38, 255],
    );

    // 3. Numbered step badge near the top-left corner of the highlight frame
    let badge_r = (16.0 * scale).clamp(13.0, 26.0);
    let badge_margin = (badge_r.ceil() as i32) + 4;
    let preferred_bx = bx0 - (badge_r * 0.25) as i32;
    let preferred_by = by0 - (badge_r * 0.45) as i32;
    let badge_cx = if preferred_bx < badge_margin {
        (bx1 + (badge_r * 0.25) as i32).clamp(badge_margin, (w - badge_margin).max(badge_margin))
    } else {
        preferred_bx.clamp(badge_margin, (w - badge_margin).max(badge_margin))
    };
    let badge_cy = if preferred_by < badge_margin {
        (by1 + (badge_r * 0.45) as i32).clamp(badge_margin, (h - badge_margin).max(badge_margin))
    } else {
        preferred_by.clamp(badge_margin, (h - badge_margin).max(badge_margin))
    };

    draw_step_badge(
        rgba,
        width,
        height,
        badge_cx as f32,
        badge_cy as f32,
        badge_r,
        step_number.max(1),
        [220, 38, 38, 255],
    );
}

/// Stamps a clean top-left numbered step badge and subtle crimson border onto an RGBA buffer
/// without drawing a cursor click ring (ideal for manual SOP step snapshots where the mouse
/// clicked the SOP toolbar rather than a target button).
pub fn stamp_sop_step_badge_only(rgba: &mut [u8], width: u32, height: u32, step_number: u32) {
    if width == 0 || height == 0 {
        return;
    }
    let expected = (width as usize)
        .saturating_mul(height as usize)
        .saturating_mul(4);
    if rgba.len() < expected {
        return;
    }

    let w = width as i32;
    let h = height as i32;
    let min_side = width.min(height) as f32;
    let scale = (min_side / 900.0).clamp(0.85, 1.85);
    let badge_r = (16.0 * scale).clamp(13.0, 26.0);

    if w >= 8 && h >= 8 {
        stroke_rect_blend(rgba, width, height, 1, 1, w - 2, h - 2, 2, [220, 38, 38, 190]);
    }

    let margin = (badge_r + 14.0).min((min_side * 0.5).max(badge_r));
    draw_step_badge(
        rgba,
        width,
        height,
        margin,
        margin,
        badge_r,
        step_number.max(1),
        [220, 38, 38, 255],
    );
}

/// Composes multi-step SOP screenshots into a clean vertical studio long image,
/// automatically scaling down if needed to respect `MAX_OUTPUT_DIMENSION_PX` and
/// `MAX_OUTPUT_PIXELS`.
pub fn render_sop_steps_long_rgba(
    steps: &[SopLongImageStep<'_>],
) -> Result<(Vec<u8>, u32, u32), String> {
    if steps.is_empty() {
        return Err("请至少包含 1 个步骤截图".to_string());
    }
    for (idx, step) in steps.iter().enumerate() {
        let expected = (step.width as usize)
            .saturating_mul(step.height as usize)
            .saturating_mul(4);
        if step.width == 0 || step.height == 0 || step.rgba.len() < expected {
            return Err(format!("步骤 {} 图像数据无效", idx + 1));
        }
    }

    let max_src_w = steps.iter().map(|s| s.width).max().unwrap_or(960);
    let mut card_inner_w = max_src_w.clamp(480, 1280);
    let outer_pad = 36u32;
    let card_pad = 20u32;
    let header_h = 46u32;
    let card_gap = 28u32;

    // First pass: estimate raw dimensions at card_inner_w, then uniformly scale down
    // if total height or total pixel budget exceeds MAX_OUTPUT_DIMENSION_PX / MAX_OUTPUT_PIXELS.
    let compute_layout = |inner_w: u32| -> (u32, u32, Vec<(u32, u32)>) {
        let card_w = inner_w.saturating_add(card_pad * 2);
        let canvas_w = card_w.saturating_add(outer_pad * 2);
        let mut draw_sizes = Vec::with_capacity(steps.len());
        let mut total_h = outer_pad * 2;
        for (idx, step) in steps.iter().enumerate() {
            let ratio = f64::from(inner_w) / f64::from(step.width.max(1));
            let draw_w = inner_w.min(step.width.max(inner_w));
            let draw_h = ((f64::from(step.height) * ratio).round() as u32).max(32);
            draw_sizes.push((draw_w, draw_h));
            total_h = total_h
                .saturating_add(header_h)
                .saturating_add(draw_h)
                .saturating_add(card_pad * 2);
            if idx + 1 < steps.len() {
                total_h = total_h.saturating_add(card_gap);
            }
        }
        (canvas_w, total_h, draw_sizes)
    };

    let (mut canvas_w, mut canvas_h, mut draw_sizes) = compute_layout(card_inner_w);
    let mut shrink = 1.0f64;
    if canvas_w > MAX_OUTPUT_DIMENSION_PX {
        shrink = shrink.min(f64::from(MAX_OUTPUT_DIMENSION_PX) / f64::from(canvas_w));
    }
    if canvas_h > MAX_OUTPUT_DIMENSION_PX {
        shrink = shrink.min(f64::from(MAX_OUTPUT_DIMENSION_PX) / f64::from(canvas_h));
    }
    let total_px = u64::from(canvas_w) * u64::from(canvas_h);
    if total_px > MAX_OUTPUT_PIXELS {
        shrink = shrink.min((MAX_OUTPUT_PIXELS as f64 / total_px as f64).sqrt());
    }

    if shrink < 0.999 {
        card_inner_w = ((f64::from(card_inner_w) * shrink).floor() as u32).max(240);
        let (nw, nh, ns) = compute_layout(card_inner_w);
        canvas_w = nw.min(MAX_OUTPUT_DIMENSION_PX);
        canvas_h = nh.min(MAX_OUTPUT_DIMENSION_PX);
        draw_sizes = ns;
    }

    // Final safety clamp on per-step height if step count is huge
    let fixed_overhead = outer_pad * 2
        + (steps.len() as u32) * (header_h + card_pad * 2)
        + (steps.len().saturating_sub(1) as u32) * card_gap;
    let sum_img_h: u32 = draw_sizes.iter().map(|(_, h)| *h).sum();
    if fixed_overhead.saturating_add(sum_img_h) > MAX_OUTPUT_DIMENSION_PX {
        let avail = MAX_OUTPUT_DIMENSION_PX
            .saturating_sub(fixed_overhead)
            .max(steps.len() as u32 * 24);
        let ratio = f64::from(avail) / f64::from(sum_img_h.max(1));
        for (w, h) in &mut draw_sizes {
            *w = ((f64::from(*w) * ratio).floor() as u32).max(32);
            *h = ((f64::from(*h) * ratio).floor() as u32).max(24);
        }
        canvas_h = fixed_overhead.saturating_add(draw_sizes.iter().map(|(_, h)| *h).sum());
        canvas_h = canvas_h.min(MAX_OUTPUT_DIMENSION_PX);
    }

    // Re-check pixel count after final clamp
    while u64::from(canvas_w) * u64::from(canvas_h) > MAX_OUTPUT_PIXELS && canvas_w > 320 {
        canvas_w = ((f64::from(canvas_w) * 0.9).floor() as u32).max(320);
        let max_inner = canvas_w.saturating_sub(outer_pad * 2 + card_pad * 2).max(160);
        for (w, _) in &mut draw_sizes {
            *w = (*w).min(max_inner);
        }
    }

    let pixel_bytes = (canvas_w as usize)
        .checked_mul(canvas_h as usize)
        .and_then(|px| px.checked_mul(4))
        .ok_or_else(|| "长图画布尺寸溢出".to_string())?;
    let mut canvas = vec![0u8; pixel_bytes];

    // Fill soft studio backdrop (#F1F5F9)
    for chunk in canvas.as_chunks_mut::<4>().0 {
        chunk[0] = 241;
        chunk[1] = 245;
        chunk[2] = 249;
        chunk[3] = 255;
    }

    let card_x = outer_pad as i32;
    let card_w = canvas_w.saturating_sub(outer_pad * 2) as i32;
    let mut cursor_y = outer_pad as i32;

    for (idx, (step, (draw_w, draw_h))) in steps.iter().zip(draw_sizes.iter()).enumerate() {
        let card_h = (header_h + card_pad * 2 + *draw_h) as i32;
        if cursor_y + card_h > canvas_h as i32 {
            break;
        }

        // Subtle drop shadow + white card + hairline border
        fill_rect_blend(
            &mut canvas,
            canvas_w,
            canvas_h,
            card_x + 2,
            cursor_y + 4,
            card_x + card_w + 2,
            cursor_y + card_h + 4,
            [15, 23, 42, 18],
        );
        fill_rect_blend(
            &mut canvas,
            canvas_w,
            canvas_h,
            card_x,
            cursor_y,
            card_x + card_w,
            cursor_y + card_h,
            [255, 255, 255, 255],
        );
        stroke_rect_blend(
            &mut canvas,
            canvas_w,
            canvas_h,
            card_x,
            cursor_y,
            card_x + card_w - 1,
            cursor_y + card_h - 1,
            1,
            [203, 213, 225, 255],
        );

        // Header bar tint (#F8FAFC) + bottom separator
        let hdr_bottom = cursor_y + header_h as i32;
        fill_rect_blend(
            &mut canvas,
            canvas_w,
            canvas_h,
            card_x + 1,
            cursor_y + 1,
            card_x + card_w - 1,
            hdr_bottom,
            [248, 250, 252, 255],
        );
        fill_rect_blend(
            &mut canvas,
            canvas_w,
            canvas_h,
            card_x + 1,
            hdr_bottom - 1,
            card_x + card_w - 1,
            hdr_bottom,
            [226, 232, 240, 255],
        );

        // Brand step number circle + "STEP 01" bitmap text in header
        let num = if step.step_number > 0 {
            step.step_number
        } else {
            (idx + 1) as u32
        };
        let badge_cx = (card_x + card_pad as i32 + 14) as f32;
        let badge_cy = (cursor_y + (header_h as i32) / 2) as f32;
        draw_step_badge(
            &mut canvas,
            canvas_w,
            canvas_h,
            badge_cx,
            badge_cy,
            13.0,
            num,
            [8, 80, 224, 255],
        );
        let label = format!("STEP {:02}", num);
        draw_bitmap_text(
            &mut canvas,
            canvas_w,
            canvas_h,
            card_x + card_pad as i32 + 38,
            cursor_y + (header_h as i32 - 14) / 2,
            &label,
            2,
            [30, 41, 59, 255],
        );

        // Centered resized step screenshot inside card body
        let img_x = card_x + ((card_w - *draw_w as i32) / 2).max(card_pad as i32);
        let img_y = hdr_bottom + card_pad as i32;
        blit_resized_bilinear(
            step.rgba,
            step.width,
            step.height,
            &mut canvas,
            canvas_w,
            canvas_h,
            img_x.max(0) as u32,
            img_y.max(0) as u32,
            *draw_w,
            *draw_h,
        );
        stroke_rect_blend(
            &mut canvas,
            canvas_w,
            canvas_h,
            img_x - 1,
            img_y - 1,
            img_x + *draw_w as i32,
            img_y + *draw_h as i32,
            1,
            [226, 232, 240, 255],
        );

        // Downward step connector dot/chevron between cards
        if idx + 1 < steps.len() {
            let mid_x = card_x + card_w / 2;
            let gap_top = cursor_y + card_h + 5;
            let gap_bot = cursor_y + card_h + card_gap as i32 - 6;
            if gap_bot > gap_top {
                fill_rect_blend(
                    &mut canvas,
                    canvas_w,
                    canvas_h,
                    mid_x - 1,
                    gap_top,
                    mid_x + 2,
                    gap_bot - 4,
                    [148, 163, 184, 220],
                );
                for dy in 0..6 {
                    let half = 6 - dy;
                    fill_rect_blend(
                        &mut canvas,
                        canvas_w,
                        canvas_h,
                        mid_x - half,
                        gap_bot - 6 + dy,
                        mid_x + half + 1,
                        gap_bot - 5 + dy,
                        [100, 116, 139, 230],
                    );
                }
            }
        }

        cursor_y += card_h + card_gap as i32;
    }

    Ok((canvas, canvas_w, canvas_h))
}

#[allow(clippy::too_many_arguments)]
fn draw_step_badge(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    cx: f32,
    cy: f32,
    radius: f32,
    step_number: u32,
    fill: [u8; 4],
) {
    // Soft drop shadow
    draw_circle_fill(rgba, width, height, cx + 1.0, cy + 2.0, radius + 1.5, [15, 23, 42, 70]);
    // White outer border + solid core
    draw_circle_fill(rgba, width, height, cx, cy, radius + 1.8, [255, 255, 255, 255]);
    draw_circle_fill(rgba, width, height, cx, cy, radius, fill);

    let text = step_number.to_string();
    let glyph_scale: i32 = if radius >= 20.0 {
        if text.len() >= 3 { 2 } else { 3 }
    } else if text.len() >= 3 {
        1
    } else {
        2
    };
    let char_w = 5 * glyph_scale;
    let gap = glyph_scale;
    let total_w = (text.len() as i32) * char_w + ((text.len().saturating_sub(1)) as i32) * gap;
    let total_h = 7 * glyph_scale;
    let start_x = cx.round() as i32 - total_w / 2;
    let start_y = cy.round() as i32 - total_h / 2;
    draw_bitmap_text(
        rgba,
        width,
        height,
        start_x,
        start_y,
        &text,
        glyph_scale,
        [255, 255, 255, 255],
    );
}

#[inline]
fn blend_pixel(rgba: &mut [u8], width: u32, height: u32, x: i32, y: i32, src: [u8; 4]) {
    if x < 0 || y < 0 || x >= width as i32 || y >= height as i32 || src[3] == 0 {
        return;
    }
    let idx = ((y as usize) * (width as usize) + (x as usize)) * 4;
    if idx + 3 >= rgba.len() {
        return;
    }
    if src[3] == 255 {
        rgba[idx] = src[0];
        rgba[idx + 1] = src[1];
        rgba[idx + 2] = src[2];
        rgba[idx + 3] = 255;
        return;
    }
    let sa = u32::from(src[3]);
    let inv = 255 - sa;
    rgba[idx] = ((u32::from(src[0]) * sa + u32::from(rgba[idx]) * inv) / 255) as u8;
    rgba[idx + 1] = ((u32::from(src[1]) * sa + u32::from(rgba[idx + 1]) * inv) / 255) as u8;
    rgba[idx + 2] = ((u32::from(src[2]) * sa + u32::from(rgba[idx + 2]) * inv) / 255) as u8;
    rgba[idx + 3] = (sa + (u32::from(rgba[idx + 3]) * inv) / 255).min(255) as u8;
}

#[allow(clippy::too_many_arguments)]
fn fill_rect_blend(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    color: [u8; 4],
) {
    let min_x = x0.max(0);
    let min_y = y0.max(0);
    let max_x = x1.min(width as i32);
    let max_y = y1.min(height as i32);
    for y in min_y..max_y {
        for x in min_x..max_x {
            blend_pixel(rgba, width, height, x, y, color);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn stroke_rect_blend(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    thickness: i32,
    color: [u8; 4],
) {
    let t = thickness.max(1);
    fill_rect_blend(rgba, width, height, x0, y0, x1 + 1, y0 + t, color);
    fill_rect_blend(rgba, width, height, x0, y1 - t + 1, x1 + 1, y1 + 1, color);
    fill_rect_blend(rgba, width, height, x0, y0 + t, x0 + t, y1 - t + 1, color);
    fill_rect_blend(rgba, width, height, x1 - t + 1, y0 + t, x1 + 1, y1 - t + 1, color);
}

fn draw_circle_fill(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    cx: f32,
    cy: f32,
    radius: f32,
    color: [u8; 4],
) {
    let min_x = (cx - radius - 1.5).floor() as i32;
    let max_x = (cx + radius + 1.5).ceil() as i32;
    let min_y = (cy - radius - 1.5).floor() as i32;
    let max_y = (cy + radius + 1.5).ceil() as i32;
    for y in min_y.max(0)..=max_y.min(height as i32 - 1) {
        for x in min_x.max(0)..=max_x.min(width as i32 - 1) {
            let dx = x as f32 + 0.5 - cx;
            let dy = y as f32 + 0.5 - cy;
            let dist = (dx * dx + dy * dy).sqrt();
            let cov = (radius + 0.5 - dist).clamp(0.0, 1.0);
            if cov > 0.0 {
                let a = (f32::from(color[3]) * cov).round() as u8;
                blend_pixel(rgba, width, height, x, y, [color[0], color[1], color[2], a]);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_circle_ring(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    cx: f32,
    cy: f32,
    radius: f32,
    thickness: f32,
    color: [u8; 4],
) {
    let half_t = (thickness * 0.5).max(0.5);
    let outer = radius + half_t;
    let min_x = (cx - outer - 1.5).floor() as i32;
    let max_x = (cx + outer + 1.5).ceil() as i32;
    let min_y = (cy - outer - 1.5).floor() as i32;
    let max_y = (cy + outer + 1.5).ceil() as i32;
    for y in min_y.max(0)..=max_y.min(height as i32 - 1) {
        for x in min_x.max(0)..=max_x.min(width as i32 - 1) {
            let dx = x as f32 + 0.5 - cx;
            let dy = y as f32 + 0.5 - cy;
            let dist = (dx * dx + dy * dy).sqrt();
            let edge = (dist - radius).abs();
            let cov = (half_t + 0.5 - edge).clamp(0.0, 1.0);
            if cov > 0.0 {
                let a = (f32::from(color[3]) * cov).round() as u8;
                blend_pixel(rgba, width, height, x, y, [color[0], color[1], color[2], a]);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_bitmap_text(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    start_x: i32,
    start_y: i32,
    text: &str,
    scale: i32,
    color: [u8; 4],
) {
    let sc = scale.max(1);
    let mut cursor_x = start_x;
    for ch in text.chars() {
        if let Some(rows) = bitmap_5x7(ch) {
            for (ry, bits) in rows.iter().enumerate() {
                for rx in 0..5 {
                    if (bits >> (4 - rx)) & 1 == 1 {
                        let px = cursor_x + rx * sc;
                        let py = start_y + (ry as i32) * sc;
                        fill_rect_blend(rgba, width, height, px, py, px + sc, py + sc, color);
                    }
                }
            }
        }
        cursor_x += 6 * sc;
    }
}

fn bitmap_5x7(ch: char) -> Option<[u8; 7]> {
    match ch.to_ascii_uppercase() {
        '0' => Some([0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110]),
        '1' => Some([0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110]),
        '2' => Some([0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111]),
        '3' => Some([0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110]),
        '4' => Some([0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010]),
        '5' => Some([0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110]),
        '6' => Some([0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110]),
        '7' => Some([0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000]),
        '8' => Some([0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110]),
        '9' => Some([0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100]),
        'S' => Some([0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110]),
        'T' => Some([0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100]),
        'E' => Some([0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111]),
        'P' => Some([0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000]),
        ' ' => Some([0; 7]),
        _ => None,
    }
}

#[allow(clippy::too_many_arguments)]
fn blit_resized_bilinear(
    src: &[u8],
    src_w: u32,
    src_h: u32,
    dst: &mut [u8],
    dst_w: u32,
    dst_h: u32,
    dx: u32,
    dy: u32,
    draw_w: u32,
    draw_h: u32,
) {
    if draw_w == 0 || draw_h == 0 || src_w == 0 || src_h == 0 {
        return;
    }
    let sx_ratio = f64::from(src_w) / f64::from(draw_w);
    let sy_ratio = f64::from(src_h) / f64::from(draw_h);

    for oy in 0..draw_h {
        let ty = dy + oy;
        if ty >= dst_h {
            break;
        }
        let fy = ((f64::from(oy) + 0.5) * sy_ratio - 0.5).clamp(0.0, f64::from(src_h - 1));
        let y0 = fy.floor() as u32;
        let y1 = (y0 + 1).min(src_h - 1);
        let wy = fy - f64::from(y0);

        for ox in 0..draw_w {
            let tx = dx + ox;
            if tx >= dst_w {
                break;
            }
            let fx = ((f64::from(ox) + 0.5) * sx_ratio - 0.5).clamp(0.0, f64::from(src_w - 1));
            let x0 = fx.floor() as u32;
            let x1 = (x0 + 1).min(src_w - 1);
            let wx = fx - f64::from(x0);

            let p00 = ((y0 as usize) * (src_w as usize) + (x0 as usize)) * 4;
            let p10 = ((y0 as usize) * (src_w as usize) + (x1 as usize)) * 4;
            let p01 = ((y1 as usize) * (src_w as usize) + (x0 as usize)) * 4;
            let p11 = ((y1 as usize) * (src_w as usize) + (x1 as usize)) * 4;
            let di = ((ty as usize) * (dst_w as usize) + (tx as usize)) * 4;

            for c in 0..4 {
                let top = f64::from(src[p00 + c]) * (1.0 - wx) + f64::from(src[p10 + c]) * wx;
                let bot = f64::from(src[p01 + c]) * (1.0 - wx) + f64::from(src[p11 + c]) * wx;
                dst[di + c] = (top * (1.0 - wy) + bot * wy).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stamps_click_callout_safely_at_center_and_edges() {
        let mut img = vec![240u8; 320 * 200 * 4];
        for px in img.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
        stamp_sop_click_callout(&mut img, 320, 200, 160, 100, 1);
        // Center pixel should now be crimson (#DC2626)
        let center_idx = (100 * 320 + 160) * 4;
        assert!(img[center_idx] > 180 && img[center_idx + 1] < 80);

        // Edge / out-of-bounds clicks must never panic
        stamp_sop_click_callout(&mut img, 320, 200, -40, -10, 12);
        stamp_sop_click_callout(&mut img, 320, 200, 9999, 9999, 99);

        // Manual step badge-only mode stamps top-left without touching center
        let mut manual_img = vec![240u8; 320 * 200 * 4];
        for px in manual_img.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
        stamp_sop_step_badge_only(&mut manual_img, 320, 200, 3);
        let manual_center = (100 * 320 + 160) * 4;
        assert_eq!(manual_img[manual_center], 240);
        assert_eq!(manual_img[manual_center + 1], 240);
    }

    #[test]
    fn renders_bounded_vertical_long_image_for_small_and_large_step_counts() {
        let step_a = vec![200u8; 640 * 360 * 4];
        let step_b = vec![120u8; 800 * 450 * 4];
        let (rgba, w, h) = render_sop_steps_long_rgba(&[
            SopLongImageStep {
                step_number: 1,
                width: 640,
                height: 360,
                rgba: &step_a,
            },
            SopLongImageStep {
                step_number: 2,
                width: 800,
                height: 450,
                rgba: &step_b,
            },
        ])
        .expect("render 2-step SOP long image");

        assert!((480..=MAX_OUTPUT_DIMENSION_PX).contains(&w));
        assert!((701..=MAX_OUTPUT_DIMENSION_PX).contains(&h));
        assert_eq!(rgba.len(), (w as usize) * (h as usize) * 4);
        assert!(u64::from(w) * u64::from(h) <= MAX_OUTPUT_PIXELS);

        // Stress test: 24 tall steps must stay strictly within MAX_OUTPUT_DIMENSION_PX & MAX_OUTPUT_PIXELS
        let tall = vec![180u8; 1000 * 800 * 4];
        let many: Vec<SopLongImageStep<'_>> = (1..=24)
            .map(|n| SopLongImageStep {
                step_number: n,
                width: 1000,
                height: 800,
                rgba: &tall,
            })
            .collect();
        let (big_rgba, bw, bh) =
            render_sop_steps_long_rgba(&many).expect("render 24-step SOP long image");
        assert!(bw <= MAX_OUTPUT_DIMENSION_PX);
        assert!(bh <= MAX_OUTPUT_DIMENSION_PX);
        assert!(u64::from(bw) * u64::from(bh) <= MAX_OUTPUT_PIXELS);
        assert_eq!(big_rgba.len(), (bw as usize) * (bh as usize) * 4);

        assert!(render_sop_steps_long_rgba(&[]).is_err());
    }
}
