//! Pure-Rust high-speed photo studio algorithms for the PinShot Photo Viewer:
//! - Perceptual 8×8 dHash & Hamming distance for duplicate/similar image detection
//! - Creative multi-template grid collage composer (2/3/4/6/9-grid with cover-crop & rounded corners)
//! - Crisp bitmap text & tiled anti-counterfeit watermark stamper for batch processing
//! - Smart border-seeded foreground cutout & ID photo backdrop replacement

use serde::{Deserialize, Serialize};

// =============================================================================
// 1. Perceptual 8×8 Difference Hash (dHash) for Near-Duplicate Image Grouping
// =============================================================================

/// Computes a 64-bit perceptual difference hash (9×8 grayscale horizontal gradient).
/// Two visually identical or resized/recompressed photos typically have Hamming distance <= 8.
pub fn compute_rgba_dhash(rgba: &[u8], width: u32, height: u32) -> u64 {
    if width == 0 || height == 0 || rgba.len() < (width as usize).saturating_mul(height as usize).saturating_mul(4) {
        return 0;
    }
    const COLS: usize = 9;
    const ROWS: usize = 8;
    let mut luma = [0u16; COLS * ROWS];
    let w = width as usize;
    let h = height as usize;

    for row in 0..ROWS {
        let sy = ((row * h) / ROWS).min(h - 1);
        for col in 0..COLS {
            let sx = ((col * w) / COLS).min(w - 1);
            let off = (sy * w + sx) * 4;
            let r = u16::from(rgba[off]);
            let g = u16::from(rgba[off + 1]);
            let b = u16::from(rgba[off + 2]);
            // Standard BT.601 integer luminance
            luma[row * COLS + col] = (r * 77 + g * 150 + b * 29) >> 8;
        }
    }

    let mut hash = 0u64;
    let mut bit = 0u32;
    for row in 0..ROWS {
        for col in 0..8 {
            let left = luma[row * COLS + col];
            let right = luma[row * COLS + col + 1];
            if left > right {
                hash |= 1u64 << bit;
            }
            bit += 1;
        }
    }
    hash
}

/// Computes the bitwise Hamming distance (0..=64) between two 64-bit dHash values.
pub fn dhash_hamming_distance(a: u64, b: u64) -> u32 {
    (a ^ b).count_ones()
}

// =============================================================================
// 2. Creative Multi-Template Collage Grid Composer (2/3/4/6/9-cell Templates)
// =============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CollageTemplateId {
    Grid2H,
    Grid2V,
    Grid3Cols,
    Grid1Plus2,
    Grid2x2,
    Grid3x2,
    Grid3x3,
}

impl CollageTemplateId {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "grid_2_h" | "2h" => Self::Grid2H,
            "grid_2_v" | "2v" => Self::Grid2V,
            "grid_3_cols" | "3cols" => Self::Grid3Cols,
            "grid_1_plus_2" | "1plus2" => Self::Grid1Plus2,
            "grid_2x2" | "2x2" => Self::Grid2x2,
            "grid_3x2" | "3x2" => Self::Grid3x2,
            "grid_3x3" | "3x3" => Self::Grid3x3,
            _ => Self::Grid2x2,
        }
    }

    /// Returns normalized `(x, y, w, h)` cell slots in `[0.0, 1.0]` plus default canvas aspect ratio `(w / h)`.
    pub fn layout_slots(self) -> (Vec<(f64, f64, f64, f64)>, f64) {
        match self {
            Self::Grid2H => (vec![(0.0, 0.0, 0.5, 1.0), (0.5, 0.0, 0.5, 1.0)], 1.6),
            Self::Grid2V => (vec![(0.0, 0.0, 1.0, 0.5), (0.0, 0.5, 1.0, 0.5)], 0.75),
            Self::Grid3Cols => (
                vec![
                    (0.0, 0.0, 1.0 / 3.0, 1.0),
                    (1.0 / 3.0, 0.0, 1.0 / 3.0, 1.0),
                    (2.0 / 3.0, 0.0, 1.0 / 3.0, 1.0),
                ],
                1.8,
            ),
            Self::Grid1Plus2 => (
                vec![
                    (0.0, 0.0, 0.58, 1.0),
                    (0.58, 0.0, 0.42, 0.5),
                    (0.58, 0.5, 0.42, 0.5),
                ],
                1.45,
            ),
            Self::Grid2x2 => (
                vec![
                    (0.0, 0.0, 0.5, 0.5),
                    (0.5, 0.0, 0.5, 0.5),
                    (0.0, 0.5, 0.5, 0.5),
                    (0.5, 0.5, 0.5, 0.5),
                ],
                1.0,
            ),
            Self::Grid3x2 => (
                vec![
                    (0.0, 0.0, 1.0 / 3.0, 0.5),
                    (1.0 / 3.0, 0.0, 1.0 / 3.0, 0.5),
                    (2.0 / 3.0, 0.0, 1.0 / 3.0, 0.5),
                    (0.0, 0.5, 1.0 / 3.0, 0.5),
                    (1.0 / 3.0, 0.5, 1.0 / 3.0, 0.5),
                    (2.0 / 3.0, 0.5, 1.0 / 3.0, 0.5),
                ],
                1.5,
            ),
            Self::Grid3x3 => {
                let mut slots = Vec::with_capacity(9);
                for r in 0..3 {
                    for c in 0..3 {
                        slots.push((f64::from(c) / 3.0, f64::from(r) / 3.0, 1.0 / 3.0, 1.0 / 3.0));
                    }
                }
                (slots, 1.0)
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct CollageGridOptions {
    pub template: CollageTemplateId,
    pub canvas_width: u32,
    pub gap_px: u32,
    pub padding_px: u32,
    pub corner_radius_px: u32,
    pub background_hex: String,
}

impl Default for CollageGridOptions {
    fn default() -> Self {
        Self {
            template: CollageTemplateId::Grid2x2,
            canvas_width: 1800,
            gap_px: 16,
            padding_px: 24,
            corner_radius_px: 14,
            background_hex: "#FFFFFF".to_string(),
        }
    }
}

pub fn parse_hex_color_rgb(hex: &str, fallback: [u8; 3]) -> [u8; 3] {
    let cleaned = hex.trim().trim_start_matches('#');
    if cleaned.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&cleaned[0..2], 16),
            u8::from_str_radix(&cleaned[2..4], 16),
            u8::from_str_radix(&cleaned[4..6], 16),
        ) {
            return [r, g, b];
        }
    }
    fallback
}

fn rounded_rect_alpha(lx: f64, ly: f64, w: f64, h: f64, r: f64) -> f64 {
    if r <= 0.5 {
        return 1.0;
    }
    let rad = r.min(w * 0.5).min(h * 0.5);
    let qx = (lx - w * 0.5).abs() - (w * 0.5 - rad);
    let qy = (ly - h * 0.5).abs() - (h * 0.5 - rad);
    let dist = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rad;
    (0.75 - dist).clamp(0.0, 1.0)
}

/// Composes 1..=9 RGBA source images into a creative grid collage using center-fill cover cropping
/// and anti-aliased rounded corners.
pub fn compose_collage_grid_rgba(
    frames: &[(&[u8], u32, u32)],
    opts: &CollageGridOptions,
) -> Result<(Vec<u8>, u32, u32), String> {
    if frames.is_empty() {
        return Err("创意拼图需要至少 1 张图片".to_string());
    }
    let (slots, aspect) = opts.template.layout_slots();
    let canvas_w = opts.canvas_width.clamp(400, 4096);
    let canvas_h = ((f64::from(canvas_w) / aspect).round() as u32).clamp(400, 4096);
    let pad = opts.padding_px.min(canvas_w / 8).min(canvas_h / 8);
    let gap = opts.gap_px.min(80);
    let radius = f64::from(opts.corner_radius_px.min(64));
    let bg = parse_hex_color_rgb(&opts.background_hex, [255, 255, 255]);

    let mut out = vec![0u8; (canvas_w as usize) * (canvas_h as usize) * 4];
    for px in out.as_chunks_mut::<4>().0 {
        px[0] = bg[0];
        px[1] = bg[1];
        px[2] = bg[2];
        px[3] = 255;
    }

    let inner_w = f64::from(canvas_w.saturating_sub(pad * 2).max(16));
    let inner_h = f64::from(canvas_h.saturating_sub(pad * 2).max(16));
    let half_gap = f64::from(gap) * 0.5;

    for (idx, &(nx, ny, nw, nh)) in slots.iter().enumerate() {
        let Some(&(src_rgba, sw, sh)) = frames.get(idx) else {
            break;
        };
        if sw == 0 || sh == 0 || src_rgba.len() < (sw as usize) * (sh as usize) * 4 {
            continue;
        }
        let raw_x0 = f64::from(pad) + nx * inner_w + if nx > 0.001 { half_gap } else { 0.0 };
        let raw_y0 = f64::from(pad) + ny * inner_h + if ny > 0.001 { half_gap } else { 0.0 };
        let raw_x1 =
            f64::from(pad) + (nx + nw) * inner_w - if nx + nw < 0.999 { half_gap } else { 0.0 };
        let raw_y1 =
            f64::from(pad) + (ny + nh) * inner_h - if ny + nh < 0.999 { half_gap } else { 0.0 };

        let x0 = (raw_x0.round() as u32).min(canvas_w.saturating_sub(1));
        let y0 = (raw_y0.round() as u32).min(canvas_h.saturating_sub(1));
        let x1 = (raw_x1.round() as u32).clamp(x0 + 1, canvas_w);
        let y1 = (raw_y1.round() as u32).clamp(y0 + 1, canvas_h);
        let cell_w = (x1 - x0) as f64;
        let cell_h = (y1 - y0) as f64;

        // Cover-crop: fill entire cell cleanly without distortion
        let scale = (cell_w / f64::from(sw)).max(cell_h / f64::from(sh));
        let crop_w = cell_w / scale;
        let crop_h = cell_h / scale;
        let crop_x0 = (f64::from(sw) - crop_w) * 0.5;
        let crop_y0 = (f64::from(sh) - crop_h) * 0.5;

        for cy in y0..y1 {
            let ly = f64::from(cy - y0) + 0.5;
            let sy_f = (crop_y0 + (ly / cell_h) * crop_h).clamp(0.0, f64::from(sh - 1));
            let sy0 = sy_f.floor() as u32;
            let sy1 = (sy0 + 1).min(sh - 1);
            let fy = sy_f - f64::from(sy0);

            for cx in x0..x1 {
                let lx = f64::from(cx - x0) + 0.5;
                let cov = rounded_rect_alpha(lx, ly, cell_w, cell_h, radius);
                if cov <= 0.001 {
                    continue;
                }
                let sx_f = (crop_x0 + (lx / cell_w) * crop_w).clamp(0.0, f64::from(sw - 1));
                let sx0 = sx_f.floor() as u32;
                let sx1 = (sx0 + 1).min(sw - 1);
                let fx = sx_f - f64::from(sx0);

                let i00 = ((sy0 as usize) * (sw as usize) + (sx0 as usize)) * 4;
                let i10 = ((sy0 as usize) * (sw as usize) + (sx1 as usize)) * 4;
                let i01 = ((sy1 as usize) * (sw as usize) + (sx0 as usize)) * 4;
                let i11 = ((sy1 as usize) * (sw as usize) + (sx1 as usize)) * 4;

                let w00 = (1.0 - fx) * (1.0 - fy);
                let w10 = fx * (1.0 - fy);
                let w01 = (1.0 - fx) * fy;
                let w11 = fx * fy;

                let sr = f64::from(src_rgba[i00]) * w00
                    + f64::from(src_rgba[i10]) * w10
                    + f64::from(src_rgba[i01]) * w01
                    + f64::from(src_rgba[i11]) * w11;
                let sg = f64::from(src_rgba[i00 + 1]) * w00
                    + f64::from(src_rgba[i10 + 1]) * w10
                    + f64::from(src_rgba[i01 + 1]) * w01
                    + f64::from(src_rgba[i11 + 1]) * w11;
                let sb = f64::from(src_rgba[i00 + 2]) * w00
                    + f64::from(src_rgba[i10 + 2]) * w10
                    + f64::from(src_rgba[i01 + 2]) * w01
                    + f64::from(src_rgba[i11 + 2]) * w11;
                let sa = (f64::from(src_rgba[i00 + 3]) * w00
                    + f64::from(src_rgba[i10 + 3]) * w10
                    + f64::from(src_rgba[i01 + 3]) * w01
                    + f64::from(src_rgba[i11 + 3]) * w11)
                    / 255.0;

                let alpha = (sa * cov).clamp(0.0, 1.0);
                let dst_off = ((cy as usize) * (canvas_w as usize) + (cx as usize)) * 4;
                let inv = 1.0 - alpha;
                out[dst_off] = (sr * alpha + f64::from(out[dst_off]) * inv).round() as u8;
                out[dst_off + 1] = (sg * alpha + f64::from(out[dst_off + 1]) * inv).round() as u8;
                out[dst_off + 2] = (sb * alpha + f64::from(out[dst_off + 2]) * inv).round() as u8;
                out[dst_off + 3] = 255;
            }
        }
    }

    Ok((out, canvas_w, canvas_h))
}

// =============================================================================
// 3. Batch Text & Anti-Counterfeit Tiled Watermark Stamper (Pure Rust)
// =============================================================================

fn watermark_glyph_5x7(ch: char) -> [u8; 7] {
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
        '_' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x1F],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        ':' => [0x00, 0x0C, 0x0C, 0x00, 0x0C, 0x0C, 0x00],
        '/' => [0x01, 0x02, 0x02, 0x04, 0x08, 0x08, 0x10],
        '@' => [0x0E, 0x11, 0x17, 0x15, 0x17, 0x10, 0x0E],
        ' ' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
        other => {
            // Deterministic stylized stamp block for non-ASCII / CJK glyphs
            let h = (other as u32).wrapping_mul(2654435761) >> 24;
            let mid = 0x11 | ((h as u8) & 0x0E);
            [0x1F, mid, 0x15, 0x1F, 0x15, mid, 0x1F]
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn blend_stamp_block(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    x0: i32,
    y0: i32,
    size: u32,
    rgb: [u8; 3],
    alpha: f32,
) {
    let a = alpha.clamp(0.0, 1.0);
    if a <= 0.001 {
        return;
    }
    let inv = 1.0 - a;
    for dy in 0..size as i32 {
        let py = y0 + dy;
        if py < 0 || py >= height as i32 {
            continue;
        }
        for dx in 0..size as i32 {
            let px = x0 + dx;
            if px < 0 || px >= width as i32 {
                continue;
            }
            let off = ((py as usize) * (width as usize) + (px as usize)) * 4;
            rgba[off] = (f32::from(rgb[0]) * a + f32::from(rgba[off]) * inv).round() as u8;
            rgba[off + 1] = (f32::from(rgb[1]) * a + f32::from(rgba[off + 1]) * inv).round() as u8;
            rgba[off + 2] = (f32::from(rgb[2]) * a + f32::from(rgba[off + 2]) * inv).round() as u8;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_watermark_string(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    start_x: i32,
    start_y: i32,
    scale: u32,
    text: &str,
    opacity: f32,
) {
    let mut cx = start_x;
    for ch in text.chars().take(48) {
        let glyph = watermark_glyph_5x7(ch);
        for (row_idx, &bits) in glyph.iter().enumerate() {
            for col_idx in 0..5u32 {
                if ((bits >> (4 - col_idx)) & 1) != 0 {
                    let gx = cx + (col_idx * scale) as i32;
                    let gy = start_y + (row_idx as u32 * scale) as i32;
                    // Subtle dark drop shadow for legibility on both light and dark photos
                    blend_stamp_block(
                        rgba,
                        width,
                        height,
                        gx + scale as i32 / 2 + 1,
                        gy + scale as i32 / 2 + 1,
                        scale,
                        [15, 23, 42],
                        opacity * 0.55,
                    );
                    blend_stamp_block(rgba, width, height, gx, gy, scale, [255, 255, 255], opacity);
                }
            }
        }
        cx += (6 * scale) as i32;
    }
}

/// Stamps a clean corner or tiled anti-counterfeit text watermark directly onto an RGBA buffer.
pub fn stamp_rgba_text_watermark(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    text: &str,
    position: &str,
    opacity_pct: u8,
) {
    let label = text.trim();
    if label.is_empty() || width < 32 || height < 32 {
        return;
    }
    let opacity = (f32::from(opacity_pct.clamp(8, 100)) / 100.0).clamp(0.08, 1.0);
    let scale = (width.min(height) / 260).clamp(2, 6);
    let char_count = label.chars().take(48).count() as u32;
    let text_w = char_count.saturating_mul(6 * scale);
    let text_h = 7 * scale;
    let pad = (width.min(height) / 28).clamp(16, 48) as i32;

    if position.eq_ignore_ascii_case("center_tile") {
        let step_x = (text_w + 96 * scale / 2).max(180) as i32;
        let step_y = (text_h + 72 * scale / 2).max(110) as i32;
        let mut row_idx = 0i32;
        let mut y = pad;
        while y < height as i32 {
            let offset_x = if row_idx % 2 == 0 { 0 } else { step_x / 2 };
            let mut x = pad - offset_x;
            while x < width as i32 {
                draw_watermark_string(rgba, width, height, x, y, scale, label, opacity * 0.72);
                x += step_x;
            }
            y += step_y;
            row_idx += 1;
        }
        return;
    }

    let (x, y) = match position.to_ascii_lowercase().as_str() {
        "top_left" => (pad, pad),
        "top_right" => ((width as i32 - text_w as i32 - pad).max(8), pad),
        "bottom_left" => (pad, (height as i32 - text_h as i32 - pad).max(8)),
        _ => (
            (width as i32 - text_w as i32 - pad).max(8),
            (height as i32 - text_h as i32 - pad).max(8),
        ),
    };
    draw_watermark_string(rgba, width, height, x, y, scale, label, opacity);
}

// =============================================================================
// 4. Smart Border-Seeded Background Cutout & ID Photo Backdrop Replacement
// =============================================================================

#[derive(Debug, Clone)]
pub struct SmartCutoutOptions {
    /// Color distance tolerance in RGB space (5..=140, typical 32..56).
    pub tolerance: u8,
    /// Soft alpha transition band above `tolerance` (0..=60).
    pub feather: u8,
    /// Optional solid RGB background replacement; `None` yields transparent PNG alpha.
    pub replace_bg_rgb: Option<[u8; 3]>,
}

impl Default for SmartCutoutOptions {
    fn default() -> Self {
        Self {
            tolerance: 42,
            feather: 18,
            replace_bg_rgb: None,
        }
    }
}

/// Performs fast offline border-seeded foreground segmentation (ideal for ID photos, product shots,
/// stamps, signatures, and portraits against studio/uniform backdrops) with soft feathered edges.
pub fn apply_smart_cutout_rgba(
    rgba: &[u8],
    width: u32,
    height: u32,
    opts: &SmartCutoutOptions,
) -> Vec<u8> {
    let total = (width as usize).saturating_mul(height as usize);
    if width < 2 || height < 2 || rgba.len() < total * 4 {
        return rgba.to_vec();
    }
    let w = width as usize;
    let h = height as usize;

    // Sample average backdrop RGB from the 4 corners & perimeter edges
    let mut sum_r = 0u64;
    let mut sum_g = 0u64;
    let mut sum_b = 0u64;
    let mut count = 0u64;
    let step_x = (w / 24).max(1);
    let step_y = (h / 24).max(1);
    for x in (0..w).step_by(step_x) {
        for &y in &[0usize, h - 1] {
            let o = (y * w + x) * 4;
            sum_r += u64::from(rgba[o]);
            sum_g += u64::from(rgba[o + 1]);
            sum_b += u64::from(rgba[o + 2]);
            count += 1;
        }
    }
    for y in (0..h).step_by(step_y) {
        for &x in &[0usize, w - 1] {
            let o = (y * w + x) * 4;
            sum_r += u64::from(rgba[o]);
            sum_g += u64::from(rgba[o + 1]);
            sum_b += u64::from(rgba[o + 2]);
            count += 1;
        }
    }
    let bg_r = (sum_r / count.max(1)) as i32;
    let bg_g = (sum_g / count.max(1)) as i32;
    let bg_b = (sum_b / count.max(1)) as i32;

    let tol = f64::from(opts.tolerance.clamp(5, 160));
    let feather = f64::from(opts.feather.min(80));
    let hard_cut = tol + feather;

    // Border-seeded BFS so interior pixels of the subject matching the backdrop color are preserved!
    let mut visited = vec![false; total];
    let mut bg_alpha = vec![1.0_f64; total]; // 1.0 = foreground, 0.0 = removed background
    let mut queue = std::collections::VecDeque::with_capacity((w + h) * 2);

    let pixel_dist = |idx: usize| -> f64 {
        let o = idx * 4;
        let dr = i32::from(rgba[o]) - bg_r;
        let dg = i32::from(rgba[o + 1]) - bg_g;
        let db = i32::from(rgba[o + 2]) - bg_b;
        f64::from(dr * dr + dg * dg + db * db).sqrt()
    };

    for x in 0..w {
        for &y in &[0usize, h - 1] {
            let idx = y * w + x;
            if !visited[idx] && pixel_dist(idx) <= hard_cut {
                visited[idx] = true;
                queue.push_back(idx);
            }
        }
    }
    for y in 0..h {
        for &x in &[0usize, w - 1] {
            let idx = y * w + x;
            if !visited[idx] && pixel_dist(idx) <= hard_cut {
                visited[idx] = true;
                queue.push_back(idx);
            }
        }
    }

    while let Some(idx) = queue.pop_front() {
        let dist = pixel_dist(idx);
        if dist <= tol {
            bg_alpha[idx] = 0.0;
        } else if feather > 0.5 && dist < hard_cut {
            bg_alpha[idx] = ((dist - tol) / feather).clamp(0.0, 1.0);
        }
        // Only expand BFS across true background / soft-edge pixels
        if dist <= tol + feather * 0.65 {
            let x = idx % w;
            let y = idx / w;
            if x > 0 {
                let n = idx - 1;
                if !visited[n] && pixel_dist(n) <= hard_cut {
                    visited[n] = true;
                    queue.push_back(n);
                }
            }
            if x + 1 < w {
                let n = idx + 1;
                if !visited[n] && pixel_dist(n) <= hard_cut {
                    visited[n] = true;
                    queue.push_back(n);
                }
            }
            if y > 0 {
                let n = idx - w;
                if !visited[n] && pixel_dist(n) <= hard_cut {
                    visited[n] = true;
                    queue.push_back(n);
                }
            }
            if y + 1 < h {
                let n = idx + w;
                if !visited[n] && pixel_dist(n) <= hard_cut {
                    visited[n] = true;
                    queue.push_back(n);
                }
            }
        }
    }

    let mut out = rgba[..total * 4].to_vec();
    for (idx, &keep) in bg_alpha.iter().enumerate() {
        let o = idx * 4;
        let orig_a = f64::from(out[o + 3]) / 255.0;
        let final_a = (orig_a * keep).clamp(0.0, 1.0);
        if let Some(rep) = opts.replace_bg_rgb {
            let inv = 1.0 - final_a;
            out[o] = (f64::from(out[o]) * final_a + f64::from(rep[0]) * inv).round() as u8;
            out[o + 1] = (f64::from(out[o + 1]) * final_a + f64::from(rep[1]) * inv).round() as u8;
            out[o + 2] = (f64::from(out[o + 2]) * final_a + f64::from(rep[2]) * inv).round() as u8;
            out[o + 3] = 255;
        } else {
            out[o + 3] = (final_a * 255.0).round() as u8;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dhash_matches_identical_and_separates_inverted_gradients() {
        let mut grad_lr = vec![0u8; 32 * 32 * 4];
        let mut grad_rl = vec![0u8; 32 * 32 * 4];
        for y in 0..32usize {
            for x in 0..32usize {
                let off = (y * 32 + x) * 4;
                let v = (x * 8) as u8;
                grad_lr[off..off + 4].copy_from_slice(&[v, v, v, 255]);
                let inv = 255 - v;
                grad_rl[off..off + 4].copy_from_slice(&[inv, inv, inv, 255]);
            }
        }
        let h1 = compute_rgba_dhash(&grad_lr, 32, 32);
        let h2 = compute_rgba_dhash(&grad_lr, 32, 32);
        let h3 = compute_rgba_dhash(&grad_rl, 32, 32);
        assert_eq!(dhash_hamming_distance(h1, h2), 0);
        assert!(dhash_hamming_distance(h1, h3) >= 48);
    }

    #[test]
    fn collage_grid_composes_2x2_with_exact_cell_colors() {
        let red = [240u8, 40, 40, 255].repeat(20 * 20);
        let green = [40u8, 220, 40, 255].repeat(20 * 20);
        let blue = [40u8, 80, 240, 255].repeat(20 * 20);
        let yellow = [240u8, 220, 40, 255].repeat(20 * 20);
        let frames = [
            (red.as_slice(), 20, 20),
            (green.as_slice(), 20, 20),
            (blue.as_slice(), 20, 20),
            (yellow.as_slice(), 20, 20),
        ];
        let opts = CollageGridOptions {
            template: CollageTemplateId::Grid2x2,
            canvas_width: 400,
            gap_px: 10,
            padding_px: 10,
            corner_radius_px: 0,
            background_hex: "#FFFFFF".to_string(),
        };
        let (rgba, w, h) = compose_collage_grid_rgba(&frames, &opts).expect("collage");
        assert_eq!((w, h), (400, 400));
        // Top-left cell center (100, 100) should be red
        let tl = (100 * 400 + 100) * 4;
        assert!(rgba[tl] > 200 && rgba[tl + 1] < 80);
        // Bottom-right cell center (300, 300) should be yellow
        let br = (300 * 400 + 300) * 4;
        assert!(rgba[br] > 200 && rgba[br + 1] > 180 && rgba[br + 2] < 80);
    }

    #[test]
    fn smart_cutout_removes_white_border_while_keeping_center_subject() {
        let mut img = vec![255u8; 40 * 40 * 4];
        // Draw dark blue subject in center 12..28
        for y in 12..28 {
            for x in 12..28 {
                let o = (y * 40 + x) * 4;
                img[o..o + 4].copy_from_slice(&[20, 60, 180, 255]);
            }
        }
        let cutout = apply_smart_cutout_rgba(&img, 40, 40, &SmartCutoutOptions::default());
        assert_eq!(cutout[3], 0, "corner background pixel should be transparent");
        let center_o = (20 * 40 + 20) * 4;
        assert_eq!(cutout[center_o + 3], 255, "center subject should remain opaque");

        // Replace with ID-photo red backdrop
        let id_photo = apply_smart_cutout_rgba(
            &img,
            40,
            40,
            &SmartCutoutOptions {
                tolerance: 40,
                feather: 10,
                replace_bg_rgb: Some([220, 38, 38]),
            },
        );
        assert_eq!(&id_photo[0..4], &[220, 38, 38, 255]);
        assert_eq!(&id_photo[center_o..center_o + 4], &[20, 60, 180, 255]);
    }

    #[test]
    fn batch_watermark_modifies_target_region() {
        let mut img = vec![40u8; 320 * 240 * 4];
        for px in img.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
        let before = img.clone();
        stamp_rgba_text_watermark(&mut img, 320, 240, "PINSHOT 2026", "bottom_right", 65);
        assert_ne!(img, before);
    }
}
