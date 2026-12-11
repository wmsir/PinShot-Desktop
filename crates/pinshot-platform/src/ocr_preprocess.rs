use crate::common::RgbaFrame;
use image::{imageops::FilterType, RgbaImage};
use pinshot_core::types::RectArea;

/// Prepared OCR canvas plus the exact inverse transform needed to map detected bounding boxes
/// back into original unpadded, unscaled pixel coordinates.
#[derive(Debug, Clone)]
pub struct PreparedOcrFrame {
    pub frame: RgbaFrame,
    pub pad_px: u32,
    pub scale_factor: f64,
    pub is_dark_background: bool,
    pub was_upscaled: bool,
}

impl PreparedOcrFrame {
    /// Maps a bounding box from the prepared (padded + scaled) OCR image back into the original
    /// source image coordinate space `(0..src_w, 0..src_h)`.
    pub fn unmap_bounds(&self, rect: RectArea, src_w: u32, src_h: u32) -> RectArea {
        let inv = if self.scale_factor > 0.0 {
            1.0 / self.scale_factor
        } else {
            1.0
        };
        let pad = f64::from(self.pad_px);
        let x0 = (f64::from(rect.x) * inv - pad).round();
        let y0 = (f64::from(rect.y) * inv - pad).round();
        let x1 = (f64::from(rect.x + rect.width as i32) * inv - pad).round();
        let y1 = (f64::from(rect.y + rect.height as i32) * inv - pad).round();

        let max_x = f64::from(src_w.saturating_sub(1));
        let max_y = f64::from(src_h.saturating_sub(1));
        let cx0 = x0.clamp(0.0, max_x) as i32;
        let cy0 = y0.clamp(0.0, max_y) as i32;
        let cx1 = x1.clamp(f64::from(cx0 + 1), f64::from(src_w.max(1))) as i32;
        let cy1 = y1.clamp(f64::from(cy0 + 1), f64::from(src_h.max(1))) as i32;

        RectArea {
            x: cx0,
            y: cy0,
            width: (cx1 - cx0).max(1) as u32,
            height: (cy1 - cy0).max(1) as u32,
        }
    }
}

#[inline]
fn rgba_luma(r: u8, g: u8, b: u8) -> u8 {
    ((u32::from(r) * 77 + u32::from(g) * 150 + u32::from(b) * 29) >> 8) as u8
}

/// Samples pixels along the 4 image edges and computes the median background RGBA + luminance.
pub fn sample_edge_background_rgba(frame: &RgbaFrame) -> ([u8; 4], u8) {
    if frame.width == 0 || frame.height == 0 || frame.rgba.len() < 4 {
        return ([255, 255, 255, 255], 255);
    }
    let w = frame.width as usize;
    let h = frame.height as usize;
    let step_x = (w / 48).max(1);
    let step_y = (h / 48).max(1);

    let mut rs = Vec::with_capacity(200);
    let mut gs = Vec::with_capacity(200);
    let mut bs = Vec::with_capacity(200);

    let mut push_px = |x: usize, y: usize| {
        let idx = (y * w + x) * 4;
        if idx + 3 < frame.rgba.len() {
            rs.push(frame.rgba[idx]);
            gs.push(frame.rgba[idx + 1]);
            bs.push(frame.rgba[idx + 2]);
        }
    };

    for x in (0..w).step_by(step_x) {
        push_px(x, 0);
        if h > 1 {
            push_px(x, h - 1);
        }
    }
    for y in (0..h).step_by(step_y) {
        push_px(0, y);
        if w > 1 {
            push_px(w - 1, y);
        }
    }

    if rs.is_empty() {
        return ([255, 255, 255, 255], 255);
    }
    rs.sort_unstable();
    gs.sort_unstable();
    bs.sort_unstable();
    let mid = rs.len() / 2;
    let bg = [rs[mid], gs[mid], bs[mid], 255];
    let luma = rgba_luma(bg[0], bg[1], bg[2]);
    (bg, luma)
}

/// Adds a uniform solid border around `frame` so tightly cropped edge glyphs are never clipped.
pub fn pad_rgba_frame(frame: &RgbaFrame, pad_px: u32, fill_rgba: [u8; 4]) -> RgbaFrame {
    if pad_px == 0 || frame.width == 0 || frame.height == 0 {
        return frame.clone();
    }
    let out_w = frame.width.saturating_add(pad_px.saturating_mul(2));
    let out_h = frame.height.saturating_add(pad_px.saturating_mul(2));
    let mut out = vec![0u8; (out_w as usize) * (out_h as usize) * 4];
    for chunk in out.as_chunks_mut::<4>().0 {
        chunk.copy_from_slice(&fill_rgba);
    }

    let src_stride = (frame.width as usize) * 4;
    let dst_stride = (out_w as usize) * 4;
    let pad_u = pad_px as usize;
    for row in 0..(frame.height as usize) {
        let src_start = row * src_stride;
        let dst_start = (row + pad_u) * dst_stride + pad_u * 4;
        out[dst_start..dst_start + src_stride]
            .copy_from_slice(&frame.rgba[src_start..src_start + src_stride]);
    }

    RgbaFrame {
        width: out_w,
        height: out_h,
        rgba: out,
    }
}

/// Resizes an `RgbaFrame` using CatmullRom bicubic filtering for crisp typography edges.
pub fn resize_rgba_bicubic(frame: &RgbaFrame, dst_w: u32, dst_h: u32) -> RgbaFrame {
    let target_w = dst_w.max(1);
    let target_h = dst_h.max(1);
    if frame.width == target_w && frame.height == target_h {
        return frame.clone();
    }
    let Some(img) = RgbaImage::from_raw(frame.width, frame.height, frame.rgba.clone()) else {
        return frame.clone();
    };
    let resized = image::imageops::resize(&img, target_w, target_h, FilterType::CatmullRom);
    RgbaFrame {
        width: target_w,
        height: target_h,
        rgba: resized.into_raw(),
    }
}

/// Applies a fast 3×3 unsharp mask directly on RGBA pixels to restore crisp stroke edges after
/// upscaling small UI/code screenshots.
pub fn sharpen_rgba_mild(frame: &RgbaFrame, amount: f32) -> RgbaFrame {
    let w = frame.width as usize;
    let h = frame.height as usize;
    if w < 3 || h < 3 || amount <= 0.0 {
        return frame.clone();
    }
    let src = &frame.rgba;
    let mut dst = src.clone();
    let stride = w * 4;

    for y in 1..(h - 1) {
        let row_prev = (y - 1) * stride;
        let row_cur = y * stride;
        let row_next = (y + 1) * stride;
        for x in 1..(w - 1) {
            let i = row_cur + x * 4;
            for c in 0..3 {
                let center = f32::from(src[i + c]);
                let blur = (f32::from(src[row_prev + x * 4 + c])
                    + f32::from(src[row_next + x * 4 + c])
                    + f32::from(src[i - 4 + c])
                    + f32::from(src[i + 4 + c]))
                    * 0.25;
                let sharp = center + amount * (center - blur);
                dst[i + c] = sharp.round().clamp(0.0, 255.0) as u8;
            }
            dst[i + 3] = 255;
        }
    }

    RgbaFrame {
        width: frame.width,
        height: frame.height,
        rgba: dst,
    }
}

/// Prepares an RGBA frame for native OCR (Stage 1):
/// 1. Samples edge background color and adds uniform 24px padding so tight crops keep edge letters.
/// 2. Automatically upscales small/tight crops (2× or 3×, bounded by `max_dim`) via CatmullRom
///    + mild unsharp mask so 11px–14px UI/code fonts become razor-sharp for WinRT / Vision.
/// 3. Downscales oversized frames cleanly within `max_dim`.
pub fn prepare_frame_for_native_ocr(
    frame: &RgbaFrame,
    max_dim: u32,
    enhance: bool,
) -> PreparedOcrFrame {
    let limit = max_dim.max(256);
    let (bg_rgba, bg_luma) = sample_edge_background_rgba(frame);
    let is_dark_background = bg_luma < 115;

    if !enhance {
        let long_edge = frame.width.max(frame.height).max(1);
        let scale_factor = if long_edge > limit {
            f64::from(limit) / f64::from(long_edge)
        } else {
            1.0
        };
        let dst_w = ((f64::from(frame.width) * scale_factor).floor() as u32).clamp(1, limit);
        let dst_h = ((f64::from(frame.height) * scale_factor).floor() as u32).clamp(1, limit);
        let out = if dst_w != frame.width || dst_h != frame.height {
            resize_rgba_bicubic(frame, dst_w, dst_h)
        } else {
            frame.clone()
        };
        return PreparedOcrFrame {
            frame: out,
            pad_px: 0,
            scale_factor,
            is_dark_background,
            was_upscaled: false,
        };
    }

    let pad_px = if frame.width.min(frame.height) < 600 {
        24
    } else {
        16
    };
    let padded = pad_rgba_frame(frame, pad_px, bg_rgba);

    let short_edge = frame.width.min(frame.height);
    let long_edge = padded.width.max(padded.height).max(1);

    let desired_scale = if long_edge > limit {
        f64::from(limit) / f64::from(long_edge)
    } else if short_edge < 140 && long_edge.saturating_mul(3) <= limit {
        3.0
    } else if (short_edge < 460 || long_edge < 1050) && long_edge.saturating_mul(2) <= limit {
        2.0
    } else if long_edge < 1500 && ((f64::from(long_edge) * 1.5) as u32) <= limit {
        1.5
    } else {
        1.0
    };

    let dst_w = ((f64::from(padded.width) * desired_scale).round() as u32).clamp(1, limit);
    let dst_h = ((f64::from(padded.height) * desired_scale).round() as u32).clamp(1, limit);
    let actual_scale = f64::from(dst_w) / f64::from(padded.width.max(1));
    let was_upscaled = desired_scale > 1.05;

    let scaled = if dst_w != padded.width || dst_h != padded.height {
        resize_rgba_bicubic(&padded, dst_w, dst_h)
    } else {
        padded
    };

    let final_frame = if was_upscaled {
        sharpen_rgba_mild(&scaled, 0.42)
    } else {
        scaled
    };

    PreparedOcrFrame {
        frame: final_frame,
        pad_px,
        scale_factor: actual_scale,
        is_dark_background,
        was_upscaled,
    }
}

/// Produces a high-contrast grayscale dark-text-on-white frame from `frame` (inverting dark
/// backgrounds and stripping Windows ClearType RGB color fringes) for dual-pass OCR accuracy.
pub fn build_high_contrast_light_ocr_frame(
    frame: &RgbaFrame,
    invert_dark_bg: bool,
) -> RgbaFrame {
    let pixel_count = (frame.width as usize).saturating_mul(frame.height as usize);
    if pixel_count == 0 || frame.rgba.len() < pixel_count * 4 {
        return frame.clone();
    }

    let mut lumas = vec![0u8; pixel_count];
    let mut hist = [0u32; 256];
    for (idx, px) in frame.rgba.as_chunks::<4>().0.iter().enumerate() {
        let mut l = rgba_luma(px[0], px[1], px[2]);
        if invert_dark_bg {
            l = 255 - l;
        }
        lumas[idx] = l;
        hist[usize::from(l)] = hist[usize::from(l)].saturating_add(1);
    }

    // 2nd and 98th percentile contrast stretch so faint grey text becomes crisp ink on white
    let total = pixel_count as u32;
    let lo_target = (total / 50).max(1);
    let hi_target = total.saturating_sub((total / 50).max(1));
    let mut acc = 0u32;
    let mut lo = 0u8;
    let mut hi = 255u8;
    for (val, &cnt) in hist.iter().enumerate() {
        acc = acc.saturating_add(cnt);
        if acc >= lo_target {
            lo = val as u8;
            break;
        }
    }
    acc = 0;
    for (val, &cnt) in hist.iter().enumerate() {
        acc = acc.saturating_add(cnt);
        if acc >= hi_target {
            hi = val as u8;
            break;
        }
    }

    let span = f32::from(hi.saturating_sub(lo));
    let mut out = vec![255u8; pixel_count * 4];
    for (idx, &l) in lumas.iter().enumerate() {
        let stretched = if span >= 20.0 {
            ((f32::from(l.saturating_sub(lo)) / span) * 255.0)
                .round()
                .clamp(0.0, 255.0) as u8
        } else {
            l
        };
        let o = idx * 4;
        out[o] = stretched;
        out[o + 1] = stretched;
        out[o + 2] = stretched;
        out[o + 3] = 255;
    }

    let normalized = RgbaFrame {
        width: frame.width,
        height: frame.height,
        rgba: out,
    };
    sharpen_rgba_mild(&normalized, 0.35)
}

/// Computes overlapping 2D tile rectangles `(x, y, w, h)` when either width OR height exceeds
/// `max_dim`, preventing ultra-wide spreadsheets or tall scroll screenshots from blurring down.
pub fn compute_ocr_2d_tiles(width: u32, height: u32, max_dim: u32) -> Vec<RectArea> {
    let limit = max_dim.max(256);
    if width == 0 || height == 0 {
        return Vec::new();
    }
    if width <= limit && height <= limit {
        return vec![RectArea {
            x: 0,
            y: 0,
            width,
            height,
        }];
    }

    let build_axis = |total: u32| -> Vec<(u32, u32)> {
        if total <= limit {
            return vec![(0, total)];
        }
        let tile = limit.min(total);
        let overlap = (tile / 10).clamp(64, 240).min(tile / 2);
        let step = tile.saturating_sub(overlap).max(1);
        let mut ranges = Vec::new();
        let mut pos = 0u32;
        while pos < total && ranges.len() < 24 {
            let cur = total.saturating_sub(pos).min(tile);
            ranges.push((pos, cur));
            if pos.saturating_add(cur) >= total {
                break;
            }
            pos = pos.saturating_add(step);
        }
        ranges
    };

    let xs = build_axis(width);
    let ys = build_axis(height);
    let mut tiles = Vec::with_capacity(xs.len() * ys.len());
    for (y, h) in ys {
        for &(x, w) in &xs {
            tiles.push(RectArea {
                x: i32::try_from(x).unwrap_or(0),
                y: i32::try_from(y).unwrap_or(0),
                width: w,
                height: h,
            });
        }
    }
    tiles
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_background_detection_and_inversion_produce_light_canvas() {
        // 40x20 dark IDE frame (#1E1E1E) with white text pixels in center
        let mut rgba = vec![0u8; 40 * 20 * 4];
        for px in rgba.as_chunks_mut::<4>().0 {
            px.copy_from_slice(&[30, 30, 30, 255]);
        }
        for y in 8..12 {
            for x in 10..30 {
                let i = (y * 40 + x) * 4;
                rgba[i..i + 4].copy_from_slice(&[240, 240, 240, 255]);
            }
        }
        let frame = RgbaFrame::new(40, 20, rgba).expect("frame");
        let prep = prepare_frame_for_native_ocr(&frame, 2600, true);
        assert!(prep.is_dark_background);
        assert!(prep.was_upscaled);
        assert!(prep.frame.width > frame.width * 2);

        let inverted = build_high_contrast_light_ocr_frame(&prep.frame, true);
        let (_, inv_bg_luma) = sample_edge_background_rgba(&inverted);
        assert!(inv_bg_luma > 220, "expected light background after inversion, got {inv_bg_luma}");

        // Coordinate unmap returns valid source rect inside original bounds
        let unmapped = prep.unmap_bounds(
            RectArea {
                x: (f64::from(prep.pad_px + 10) * prep.scale_factor).round() as i32,
                y: (f64::from(prep.pad_px + 8) * prep.scale_factor).round() as i32,
                width: (20.0 * prep.scale_factor).round() as u32,
                height: (4.0 * prep.scale_factor).round() as u32,
            },
            frame.width,
            frame.height,
        );
        assert!((unmapped.x - 10).abs() <= 1);
        assert!((unmapped.y - 8).abs() <= 1);
        assert!((unmapped.width as i32 - 20).abs() <= 2);
    }

    #[test]
    fn compute_ocr_2d_tiles_splits_both_wide_tables_and_tall_scrolls() {
        let wide = compute_ocr_2d_tiles(5000, 800, 2000);
        assert!(wide.len() >= 3);
        assert!(wide.iter().all(|t| t.width <= 2000 && t.height == 800));

        let tall = compute_ocr_2d_tiles(1000, 6000, 2000);
        assert!(tall.len() >= 3);
        assert!(tall.iter().all(|t| t.width == 1000 && t.height <= 2000));
    }
}
