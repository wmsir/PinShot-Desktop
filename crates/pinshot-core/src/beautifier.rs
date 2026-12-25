use crate::types::{
    BeautifyAlignment, BeautifyAspectRatio, BeautifyConfig, BeautifyFrameStyle,
    MultiStitchDirection, MultiStitchOptions,
};

pub const MAX_OUTPUT_PIXELS: u64 = 16_777_216; // 16 MP (4096 x 4096)
pub const MAX_OUTPUT_DIMENSION_PX: u32 = 8192;
const CHROME_BAR_HEIGHT_PX: u32 = 34;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BeautifyLayout {
    pub canvas_width: u32,
    pub canvas_height: u32,
    pub card_x: u32,
    pub card_y: u32,
    pub card_width: u32,
    pub card_height: u32,
    pub chrome_height: u32,
    pub image_x: u32,
    pub image_y: u32,
    pub image_width: u32,
    pub image_height: u32,
    pub inset_px: u32,
    pub downscaled: bool,
}

fn effective_frame_style(config: &BeautifyConfig) -> BeautifyFrameStyle {
    match config.frame_style {
        BeautifyFrameStyle::None => BeautifyFrameStyle::None,
        BeautifyFrameStyle::MacosDark if !config.show_window_chrome => BeautifyFrameStyle::None,
        other => other,
    }
}

/// Samples average border RGB of a screenshot for clean Auto-Balance / Smart Inset padding.
pub fn sample_edge_average_rgb(src_rgba: &[u8], src_width: u32, src_height: u32) -> [u8; 3] {
    let w = src_width as usize;
    let h = src_height as usize;
    if w == 0 || h == 0 || src_rgba.len() < w.saturating_mul(h).saturating_mul(4) {
        return [255, 255, 255];
    }
    let mut sum = [0u64; 3];
    let mut cnt = 0u64;
    let sx = (w / 48).max(1);
    let sy = (h / 48).max(1);
    for x in (0..w).step_by(sx) {
        for &y in &[0usize, h - 1] {
            let o = (y * w + x) * 4;
            sum[0] += u64::from(src_rgba[o]);
            sum[1] += u64::from(src_rgba[o + 1]);
            sum[2] += u64::from(src_rgba[o + 2]);
            cnt += 1;
        }
    }
    for y in (0..h).step_by(sy) {
        for &x in &[0usize, w - 1] {
            let o = (y * w + x) * 4;
            sum[0] += u64::from(src_rgba[o]);
            sum[1] += u64::from(src_rgba[o + 1]);
            sum[2] += u64::from(src_rgba[o + 2]);
            cnt += 1;
        }
    }
    let d = cnt.max(1);
    [
        (sum[0] / d).min(255) as u8,
        (sum[1] / d).min(255) as u8,
        (sum[2] / d).min(255) as u8,
    ]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StitchImageSize {
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StitchPlacement {
    pub src_index: usize,
    pub draw_x: u32,
    pub draw_y: u32,
    pub draw_w: u32,
    pub draw_h: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MultiStitchLayout {
    pub canvas_width: u32,
    pub canvas_height: u32,
    pub placements: Vec<StitchPlacement>,
    pub downscaled: bool,
}

pub fn compute_beautify_layout(
    src_width: u32,
    src_height: u32,
    config: &BeautifyConfig,
) -> BeautifyLayout {
    let sw = src_width.max(1);
    let sh = src_height.max(1);
    let pad = config.padding_px.min(240);
    let inset = config.inset_px.min(120);
    let frame_style = effective_frame_style(config);
    let has_titlebar = matches!(
        frame_style,
        BeautifyFrameStyle::MacosDark | BeautifyFrameStyle::MacosLight
    );
    let chrome = if has_titlebar && sh >= 24 {
        CHROME_BAR_HEIGHT_PX.min((sh / 2).max(20))
    } else {
        0
    };

    let raw_card_w = sw.saturating_add(inset.saturating_mul(2));
    let raw_card_h = sh.saturating_add(inset.saturating_mul(2)).saturating_add(chrome);
    let mut raw_canvas_w = raw_card_w.saturating_add(pad.saturating_mul(2));
    let mut raw_canvas_h = raw_card_h.saturating_add(pad.saturating_mul(2));

    // Apply optional social/presentation aspect ratio by expanding canvas padding smoothly
    let target_ratio = match config.aspect_ratio {
        BeautifyAspectRatio::Auto => None,
        BeautifyAspectRatio::Ratio16x9 => Some(16.0 / 9.0),
        BeautifyAspectRatio::Ratio4x3 => Some(4.0 / 3.0),
        BeautifyAspectRatio::Ratio3x4 => Some(3.0 / 4.0),
        BeautifyAspectRatio::Ratio1x1 => Some(1.0),
    };
    if let Some(ratio) = target_ratio {
        let cur_ratio = f64::from(raw_canvas_w) / f64::from(raw_canvas_h.max(1));
        if cur_ratio < ratio {
            raw_canvas_w = (f64::from(raw_canvas_h) * ratio).ceil() as u32;
        } else if cur_ratio > ratio {
            raw_canvas_h = (f64::from(raw_canvas_w) / ratio).ceil() as u32;
        }
    }

    let mut scale = 1.0f64;
    if raw_canvas_w > MAX_OUTPUT_DIMENSION_PX {
        scale = scale.min(f64::from(MAX_OUTPUT_DIMENSION_PX) / f64::from(raw_canvas_w));
    }
    if raw_canvas_h > MAX_OUTPUT_DIMENSION_PX {
        scale = scale.min(f64::from(MAX_OUTPUT_DIMENSION_PX) / f64::from(raw_canvas_h));
    }
    let raw_pixels = u64::from(raw_canvas_w) * u64::from(raw_canvas_h);
    if raw_pixels > MAX_OUTPUT_PIXELS {
        scale = scale.min((MAX_OUTPUT_PIXELS as f64 / raw_pixels as f64).sqrt());
    }

    let downscaled = scale < 0.9999;
    let scaled_chrome = if chrome > 0 {
        ((f64::from(chrome) * scale).round() as u32).max(16)
    } else {
        0
    };
    let scaled_inset = if inset > 0 {
        ((f64::from(inset) * scale).round() as u32).max(1)
    } else {
        0
    };
    let img_w = ((f64::from(sw) * scale).round() as u32).max(1);
    let img_h = ((f64::from(sh) * scale).round() as u32).max(1);
    let card_w = img_w.saturating_add(scaled_inset.saturating_mul(2));
    let card_h = img_h
        .saturating_add(scaled_inset.saturating_mul(2))
        .saturating_add(scaled_chrome);
    let canvas_w = ((f64::from(raw_canvas_w) * scale).round() as u32).max(card_w);
    let canvas_h = ((f64::from(raw_canvas_h) * scale).round() as u32).max(card_h);
    let card_x = (canvas_w - card_w) / 2;
    let card_y = match config.alignment {
        BeautifyAlignment::Center => (canvas_h - card_h) / 2,
        BeautifyAlignment::Top => ((f64::from(pad) * scale).round() as u32)
            .min(canvas_h.saturating_sub(card_h)),
        BeautifyAlignment::Bottom => canvas_h.saturating_sub(card_h),
    };

    BeautifyLayout {
        canvas_width: canvas_w,
        canvas_height: canvas_h,
        card_x,
        card_y,
        card_width: card_w,
        card_height: card_h,
        chrome_height: scaled_chrome,
        image_x: card_x + scaled_inset,
        image_y: card_y + scaled_chrome + scaled_inset,
        image_width: img_w,
        image_height: img_h,
        inset_px: scaled_inset,
        downscaled,
    }
}

/// Samples perimeter pixels of a screenshot to derive a smooth two-tone backdrop gradient
/// matching the screenshot's edge tone (auto-backdrop feature for social/report cards).
pub fn extract_edge_dominant_gradient(
    src_rgba: &[u8],
    src_width: u32,
    src_height: u32,
) -> ([u8; 3], [u8; 3]) {
    let w = src_width as usize;
    let h = src_height as usize;
    if w == 0 || h == 0 || src_rgba.len() < w.saturating_mul(h).saturating_mul(4) {
        return ([56, 189, 248], [37, 99, 235]);
    }
    let mut sum_tl = [0u64; 3];
    let mut cnt_tl = 0u64;
    let mut sum_br = [0u64; 3];
    let mut cnt_br = 0u64;
    let step_x = (w / 48).max(1);
    let step_y = (h / 48).max(1);

    for x in (0..w).step_by(step_x) {
        let top = x * 4;
        sum_tl[0] += u64::from(src_rgba[top]);
        sum_tl[1] += u64::from(src_rgba[top + 1]);
        sum_tl[2] += u64::from(src_rgba[top + 2]);
        cnt_tl += 1;

        let bot = ((h - 1) * w + x) * 4;
        sum_br[0] += u64::from(src_rgba[bot]);
        sum_br[1] += u64::from(src_rgba[bot + 1]);
        sum_br[2] += u64::from(src_rgba[bot + 2]);
        cnt_br += 1;
    }
    for y in (0..h).step_by(step_y) {
        let left = (y * w) * 4;
        sum_tl[0] += u64::from(src_rgba[left]);
        sum_tl[1] += u64::from(src_rgba[left + 1]);
        sum_tl[2] += u64::from(src_rgba[left + 2]);
        cnt_tl += 1;

        let right = (y * w + (w - 1)) * 4;
        sum_br[0] += u64::from(src_rgba[right]);
        sum_br[1] += u64::from(src_rgba[right + 1]);
        sum_br[2] += u64::from(src_rgba[right + 2]);
        cnt_br += 1;
    }

    let avg = |sum: [u64; 3], cnt: u64| -> [u8; 3] {
        let d = cnt.max(1);
        [
            (sum[0] / d).min(255) as u8,
            (sum[1] / d).min(255) as u8,
            (sum[2] / d).min(255) as u8,
        ]
    };
    let base1 = avg(sum_tl, cnt_tl);
    let base2 = avg(sum_br, cnt_br);
    // Slightly shift tones so flat single-color edges still yield a refined depth gradient
    let c1 = [
        base1[0].saturating_add(16).min(242),
        base1[1].saturating_add(14).min(242),
        base1[2].saturating_add(22).min(248),
    ];
    let c2 = [
        base2[0].saturating_sub(24).max(16),
        base2[1].saturating_sub(18).max(20),
        base2[2].saturating_add(10).min(235),
    ];
    (c1, c2)
}

/// Pure Rust RGBA8888 beautify compositor: renders angled linear gradient backdrop,
/// soft shadow, rounded corners, optional desktop window chrome bar, scaled screenshot,
/// and subtle watermark indicator while strictly respecting the 16 MP OOM cap.
pub fn render_beautified_rgba(
    src_rgba: &[u8],
    src_width: u32,
    src_height: u32,
    config: &BeautifyConfig,
) -> Result<(Vec<u8>, u32, u32), String> {
    let expected = (src_width as usize)
        .saturating_mul(src_height as usize)
        .saturating_mul(4);
    if src_width == 0 || src_height == 0 || src_rgba.len() < expected {
        return Err("无效源图像，无法生成美化导出".to_string());
    }

    let layout = compute_beautify_layout(src_width, src_height, config);
    let cw = layout.canvas_width as usize;
    let ch = layout.canvas_height as usize;
    let mut canvas = vec![0u8; cw * ch * 4];

    // 1. Background fill: transparent shadow-only PNG, solid color, auto edge gradient, or angled linear gradient
    if !config.transparent_bg {
        let (c1, c2) = if config.preset_id.eq_ignore_ascii_case("solid")
            && !config.solid_bg_color.trim().is_empty()
        {
            let solid = parse_hex_rgb(&config.solid_bg_color, [241, 245, 249]);
            (solid, solid)
        } else if config.auto_edge_gradient {
            extract_edge_dominant_gradient(src_rgba, src_width, src_height)
        } else {
            (
                parse_hex_rgb(&config.gradient_start, [56, 189, 248]),
                parse_hex_rgb(&config.gradient_end, [37, 99, 235]),
            )
        };
        let rad = f64::from(config.angle_deg).to_radians();
        let dx = rad.cos();
        let dy = rad.sin();
        for y in 0..ch {
            let ny = (y as f64) / (ch.max(1) as f64) - 0.5;
            for x in 0..cw {
                let nx = (x as f64) / (cw.max(1) as f64) - 0.5;
                let t = (nx * dx + ny * dy + 0.5).clamp(0.0, 1.0);
                let idx = (y * cw + x) * 4;
                canvas[idx] = lerp_u8(c1[0], c2[0], t);
                canvas[idx + 1] = lerp_u8(c1[1], c2[1], t);
                canvas[idx + 2] = lerp_u8(c1[2], c2[2], t);
                canvas[idx + 3] = 255;
            }
        }
    }

    // 2. Soft drop shadow beneath the card (proper alpha compositing when transparent_bg is enabled)
    let radius = config
        .corner_radius_px
        .min(layout.card_width / 2)
        .min(layout.card_height / 2);
    let blur = config.shadow_blur_px.min(64);
    if blur > 0 {
        let sy_offset = (blur / 4).max(4) as i32;
        let expand = blur as i32;
        let min_x = (layout.card_x as i32 - expand).max(0) as usize;
        let max_x = ((layout.card_x + layout.card_width) as i32 + expand).min(cw as i32) as usize;
        let min_y = (layout.card_y as i32 + sy_offset - expand).max(0) as usize;
        let max_y = ((layout.card_y + layout.card_height) as i32 + sy_offset + expand)
            .min(ch as i32) as usize;
        let cx0 = layout.card_x as f64;
        let cy0 = (layout.card_y as i32 + sy_offset) as f64;
        let cx1 = (layout.card_x + layout.card_width) as f64;
        let cy1 = ((layout.card_y + layout.card_height) as i32 + sy_offset) as f64;
        let rf = f64::from(radius);
        let bf = f64::from(blur).max(1.0);

        for y in min_y..max_y {
            for x in min_x..max_x {
                let dist = rounded_rect_sdf(x as f64 + 0.5, y as f64 + 0.5, cx0, cy0, cx1, cy1, rf);
                if dist < bf {
                    let falloff = (1.0 - (dist.max(0.0) / bf)).powi(2);
                    let alpha = (falloff * 0.34).clamp(0.0, 0.38);
                    blend_pixel_over(&mut canvas[(y * cw + x) * 4..][..4], [15, 23, 42], alpha);
                }
            }
        }
    }

    // 2.5 Optional frosted outer glass bezel for GlassFrame style
    let frame_style = effective_frame_style(config);
    if frame_style == BeautifyFrameStyle::GlassFrame {
        let bezel = 8.0f64;
        let bx0 = (layout.card_x as f64 - bezel).max(0.0);
        let by0 = (layout.card_y as f64 - bezel).max(0.0);
        let bx1 = ((layout.card_x + layout.card_width) as f64 + bezel).min(cw as f64);
        let by1 = ((layout.card_y + layout.card_height) as f64 + bezel).min(ch as f64);
        let brf = f64::from(radius) + bezel * 0.7;
        for y in (by0 as usize)..(by1.ceil() as usize).min(ch) {
            for x in (bx0 as usize)..(bx1.ceil() as usize).min(cw) {
                let dist = rounded_rect_sdf(x as f64 + 0.5, y as f64 + 0.5, bx0, by0, bx1, by1, brf);
                if dist <= 0.75 {
                    let cov = (0.75 - dist).clamp(0.0, 1.0);
                    let alpha = if dist > -1.4 { 0.48 * cov } else { 0.22 * cov };
                    blend_pixel_over(&mut canvas[(y * cw + x) * 4..][..4], [255, 255, 255], alpha);
                }
            }
        }
    }

    // 3. Optional desktop window chrome bar + smart inset + rounded screenshot body
    let card_x0 = layout.card_x as f64;
    let card_y0 = layout.card_y as f64;
    let card_x1 = (layout.card_x + layout.card_width) as f64;
    let card_y1 = (layout.card_y + layout.card_height) as f64;
    let rf = f64::from(radius);
    let inset_rgb = if config.inset_color_auto || config.inset_color.trim().is_empty() {
        sample_edge_average_rgb(src_rgba, src_width, src_height)
    } else {
        parse_hex_rgb(&config.inset_color, [255, 255, 255])
    };
    let chrome_base_rgb = match frame_style {
        BeautifyFrameStyle::MacosLight => [241u8, 245, 249],
        _ => [30u8, 41, 59],
    };

    for ly in 0..layout.card_height {
        let cy = (layout.card_y + ly) as usize;
        for lx in 0..layout.card_width {
            let cx = (layout.card_x + lx) as usize;
            let dist = rounded_rect_sdf(
                cx as f64 + 0.5,
                cy as f64 + 0.5,
                card_x0,
                card_y0,
                card_x1,
                card_y1,
                rf,
            );
            if dist > 0.75 {
                continue;
            }
            let cov = (0.75 - dist).clamp(0.0, 1.0);
            let dst = &mut canvas[(cy * cw + cx) * 4..][..4];
            if ly < layout.chrome_height {
                let mut bar_rgb = chrome_base_rgb;
                let dot_y = (layout.chrome_height as f64) * 0.5;
                let dot_r = ((layout.chrome_height as f64) * 0.17).clamp(3.0, 6.0);
                let dots: [(f64, [u8; 3]); 3] = [
                    (18.0, [239, 68, 68]),
                    (36.0, [245, 158, 11]),
                    (54.0, [16, 185, 129]),
                ];
                for &(dx_pos, col) in &dots {
                    let d = ((lx as f64 - dx_pos).powi(2) + (ly as f64 - dot_y).powi(2)).sqrt();
                    if d <= dot_r {
                        bar_rgb = col;
                        break;
                    }
                }
                blend_pixel_over(dst, bar_rgb, cov);
            } else {
                let body_ly = ly - layout.chrome_height;
                let in_inset = lx < layout.inset_px
                    || lx >= layout.inset_px + layout.image_width
                    || body_ly < layout.inset_px
                    || body_ly >= layout.inset_px + layout.image_height;
                if in_inset {
                    blend_pixel_over(dst, inset_rgb, cov);
                } else {
                    let img_lx = lx - layout.inset_px;
                    let img_ly = body_ly - layout.inset_px;
                    let px = sample_bilinear_rgba(
                        src_rgba,
                        src_width,
                        src_height,
                        img_lx,
                        img_ly,
                        layout.image_width,
                        layout.image_height,
                    );
                    let alpha = (f64::from(px[3]) / 255.0) * cov;
                    blend_pixel_over(dst, [px[0], px[1], px[2]], alpha);
                }
            }
            // Crisp hairline border on MinimalBorder style
            if frame_style == BeautifyFrameStyle::MinimalBorder && dist > -1.5 {
                blend_pixel_over(dst, [255, 255, 255], 0.36 * cov);
            }
        }
    }

    // 4. Watermark text (including CJK typography) is rendered in the frontend Canvas2D pipeline
    //    before beautification so Rust never needs bundled font binaries and never stamps blank
    //    placeholder rectangles over real text watermarks.

    Ok((canvas, layout.canvas_width, layout.canvas_height))
}

/// Computes normalized vertical or horizontal multi-image collage placements with
/// gap/padding and a strict 16 MP (4096x4096) OOM downscaling cap.
pub fn compute_multi_stitch_layout(
    sizes: &[StitchImageSize],
    options: &MultiStitchOptions,
) -> MultiStitchLayout {
    let valid: Vec<(usize, u32, u32)> = sizes
        .iter()
        .enumerate()
        .filter(|(_, s)| s.width > 0 && s.height > 0)
        .map(|(i, s)| (i, s.width, s.height))
        .collect();

    if valid.is_empty() {
        return MultiStitchLayout {
            canvas_width: 0,
            canvas_height: 0,
            placements: Vec::new(),
            downscaled: false,
        };
    }

    let pad = options.padding_px.min(120);
    let gap = options.gap_px.min(120);
    let mut raw_placements: Vec<StitchPlacement> = Vec::with_capacity(valid.len());

    let (raw_w, raw_h) = match options.direction {
        MultiStitchDirection::Vertical => {
            let target_w = valid
                .iter()
                .map(|&(_, w, _)| w)
                .max()
                .unwrap_or(1)
                .min(2560);
            let mut cursor_y = pad;
            for (pos, &(src_idx, sw, sh)) in valid.iter().enumerate() {
                if pos > 0 {
                    cursor_y = cursor_y.saturating_add(gap);
                }
                let scaled_h = ((f64::from(sh) * f64::from(target_w) / f64::from(sw)).round()
                    as u32)
                    .max(1);
                raw_placements.push(StitchPlacement {
                    src_index: src_idx,
                    draw_x: pad,
                    draw_y: cursor_y,
                    draw_w: target_w,
                    draw_h: scaled_h,
                });
                cursor_y = cursor_y.saturating_add(scaled_h);
            }
            (
                target_w.saturating_add(pad.saturating_mul(2)),
                cursor_y.saturating_add(pad),
            )
        }
        MultiStitchDirection::Horizontal => {
            let target_h = valid
                .iter()
                .map(|&(_, _, h)| h)
                .max()
                .unwrap_or(1)
                .min(2160);
            let mut cursor_x = pad;
            for (pos, &(src_idx, sw, sh)) in valid.iter().enumerate() {
                if pos > 0 {
                    cursor_x = cursor_x.saturating_add(gap);
                }
                let scaled_w = ((f64::from(sw) * f64::from(target_h) / f64::from(sh)).round()
                    as u32)
                    .max(1);
                raw_placements.push(StitchPlacement {
                    src_index: src_idx,
                    draw_x: cursor_x,
                    draw_y: pad,
                    draw_w: scaled_w,
                    draw_h: target_h,
                });
                cursor_x = cursor_x.saturating_add(scaled_w);
            }
            (
                cursor_x.saturating_add(pad),
                target_h.saturating_add(pad.saturating_mul(2)),
            )
        }
    };

    let mut scale = 1.0f64;
    if raw_w > MAX_OUTPUT_DIMENSION_PX {
        scale = scale.min(f64::from(MAX_OUTPUT_DIMENSION_PX) / f64::from(raw_w));
    }
    if raw_h > MAX_OUTPUT_DIMENSION_PX {
        scale = scale.min(f64::from(MAX_OUTPUT_DIMENSION_PX) / f64::from(raw_h));
    }
    let area = u64::from(raw_w) * u64::from(raw_h);
    if area > MAX_OUTPUT_PIXELS {
        scale = scale.min((MAX_OUTPUT_PIXELS as f64 / area as f64).sqrt());
    }

    if scale >= 0.9999 {
        return MultiStitchLayout {
            canvas_width: raw_w,
            canvas_height: raw_h,
            placements: raw_placements,
            downscaled: false,
        };
    }

    let cw = ((f64::from(raw_w) * scale).round() as u32).max(1);
    let ch = ((f64::from(raw_h) * scale).round() as u32).max(1);
    let placements = raw_placements
        .into_iter()
        .map(|p| StitchPlacement {
            src_index: p.src_index,
            draw_x: (f64::from(p.draw_x) * scale).round() as u32,
            draw_y: (f64::from(p.draw_y) * scale).round() as u32,
            draw_w: ((f64::from(p.draw_w) * scale).round() as u32).max(1),
            draw_h: ((f64::from(p.draw_h) * scale).round() as u32).max(1),
        })
        .collect();

    MultiStitchLayout {
        canvas_width: cw,
        canvas_height: ch,
        placements,
        downscaled: true,
    }
}

/// Renders a vertical or horizontal multi-image RGBA collage with rounded corners and background color.
pub fn stitch_rgba_frames(
    frames: &[(&[u8], u32, u32)],
    options: &MultiStitchOptions,
) -> Result<(Vec<u8>, u32, u32), String> {
    if frames.is_empty() {
        return Err("请至少选择 1 张图片进行拼图".to_string());
    }
    let sizes: Vec<StitchImageSize> = frames
        .iter()
        .map(|&(_, w, h)| StitchImageSize { width: w, height: h })
        .collect();
    let layout = compute_multi_stitch_layout(&sizes, options);
    if layout.canvas_width == 0 || layout.canvas_height == 0 {
        return Err("无效图片尺寸，无法拼图".to_string());
    }

    let cw = layout.canvas_width as usize;
    let ch = layout.canvas_height as usize;
    let bg = parse_hex_rgb(&options.background_color, [248, 250, 252]);
    let mut canvas = vec![0u8; cw * ch * 4];
    for px in canvas.as_chunks_mut::<4>().0 {
        *px = [bg[0], bg[1], bg[2], 255];
    }

    for placement in &layout.placements {
        let (src_rgba, sw, sh) = frames[placement.src_index];
        if src_rgba.len() < (sw as usize) * (sh as usize) * 4 {
            return Err(format!("第 {} 张图片缓冲区长度不足", placement.src_index + 1));
        }
        let radius = options
            .corner_radius_px
            .min(placement.draw_w / 2)
            .min(placement.draw_h / 2);
        let rf = f64::from(radius);
        let x0 = placement.draw_x as f64;
        let y0 = placement.draw_y as f64;
        let x1 = (placement.draw_x + placement.draw_w) as f64;
        let y1 = (placement.draw_y + placement.draw_h) as f64;

        for ly in 0..placement.draw_h {
            let cy = (placement.draw_y + ly) as usize;
            if cy >= ch {
                break;
            }
            for lx in 0..placement.draw_w {
                let cx = (placement.draw_x + lx) as usize;
                if cx >= cw {
                    break;
                }
                let dist = rounded_rect_sdf(cx as f64 + 0.5, cy as f64 + 0.5, x0, y0, x1, y1, rf);
                if dist > 0.75 {
                    continue;
                }
                let cov = (0.75 - dist).clamp(0.0, 1.0);
                let px = sample_bilinear_rgba(
                    src_rgba,
                    sw,
                    sh,
                    lx,
                    ly,
                    placement.draw_w,
                    placement.draw_h,
                );
                let alpha = (f64::from(px[3]) / 255.0) * cov;
                blend_pixel(&mut canvas[(cy * cw + cx) * 4..][..4], [px[0], px[1], px[2]], alpha);
            }
        }
    }

    Ok((canvas, layout.canvas_width, layout.canvas_height))
}

fn parse_hex_rgb(hex: &str, fallback: [u8; 3]) -> [u8; 3] {
    let s = hex.trim().trim_start_matches('#');
    if s.len() != 6 {
        return fallback;
    }
    let r = u8::from_str_radix(&s[0..2], 16);
    let g = u8::from_str_radix(&s[2..4], 16);
    let b = u8::from_str_radix(&s[4..6], 16);
    match (r, g, b) {
        (Ok(r), Ok(g), Ok(b)) => [r, g, b],
        _ => fallback,
    }
}

#[inline]
fn lerp_u8(a: u8, b: u8, t: f64) -> u8 {
    (f64::from(a) + (f64::from(b) - f64::from(a)) * t)
        .round()
        .clamp(0.0, 255.0) as u8
}

#[inline]
fn blend_pixel(dst: &mut [u8], src_rgb: [u8; 3], alpha: f64) {
    let a = alpha.clamp(0.0, 1.0);
    let inv = 1.0 - a;
    dst[0] = (f64::from(src_rgb[0]) * a + f64::from(dst[0]) * inv).round() as u8;
    dst[1] = (f64::from(src_rgb[1]) * a + f64::from(dst[1]) * inv).round() as u8;
    dst[2] = (f64::from(src_rgb[2]) * a + f64::from(dst[2]) * inv).round() as u8;
    dst[3] = 255;
}

/// Proper Porter-Duff source-over compositing that preserves transparent canvas corners cleanly.
#[inline]
fn blend_pixel_over(dst: &mut [u8], src_rgb: [u8; 3], alpha: f64) {
    let sa = alpha.clamp(0.0, 1.0);
    if sa <= 0.0001 {
        return;
    }
    let da = f64::from(dst[3]) / 255.0;
    let out_a = sa + da * (1.0 - sa);
    if out_a <= 0.0001 {
        dst[3] = 0;
        return;
    }
    let inv_sa = 1.0 - sa;
    dst[0] = ((f64::from(src_rgb[0]) * sa + f64::from(dst[0]) * da * inv_sa) / out_a)
        .round()
        .clamp(0.0, 255.0) as u8;
    dst[1] = ((f64::from(src_rgb[1]) * sa + f64::from(dst[1]) * da * inv_sa) / out_a)
        .round()
        .clamp(0.0, 255.0) as u8;
    dst[2] = ((f64::from(src_rgb[2]) * sa + f64::from(dst[2]) * da * inv_sa) / out_a)
        .round()
        .clamp(0.0, 255.0) as u8;
    dst[3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
}

#[inline]
fn rounded_rect_sdf(px: f64, py: f64, x0: f64, y0: f64, x1: f64, y1: f64, r: f64) -> f64 {
    let cx = (x0 + x1) * 0.5;
    let cy = (y0 + y1) * 0.5;
    let hx = ((x1 - x0) * 0.5 - r).max(0.0);
    let hy = ((y1 - y0) * 0.5 - r).max(0.0);
    let qx = (px - cx).abs() - hx;
    let qy = (py - cy).abs() - hy;
    let out_dist = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    let in_dist = qx.max(qy).min(0.0);
    out_dist + in_dist - r
}

fn sample_bilinear_rgba(
    src: &[u8],
    sw: u32,
    sh: u32,
    dx: u32,
    dy: u32,
    dw: u32,
    dh: u32,
) -> [u8; 4] {
    if sw == dw && sh == dh {
        let idx = ((dy * sw + dx) * 4) as usize;
        return [src[idx], src[idx + 1], src[idx + 2], src[idx + 3]];
    }
    let gx = ((f64::from(dx) + 0.5) * f64::from(sw) / f64::from(dw.max(1)) - 0.5)
        .clamp(0.0, f64::from(sw.saturating_sub(1)));
    let gy = ((f64::from(dy) + 0.5) * f64::from(sh) / f64::from(dh.max(1)) - 0.5)
        .clamp(0.0, f64::from(sh.saturating_sub(1)));
    let x0 = gx.floor() as u32;
    let y0 = gy.floor() as u32;
    let x1 = (x0 + 1).min(sw - 1);
    let y1 = (y0 + 1).min(sh - 1);
    let fx = gx - f64::from(x0);
    let fy = gy - f64::from(y0);

    let i00 = ((y0 * sw + x0) * 4) as usize;
    let i10 = ((y0 * sw + x1) * 4) as usize;
    let i01 = ((y1 * sw + x0) * 4) as usize;
    let i11 = ((y1 * sw + x1) * 4) as usize;

    let mut out = [0u8; 4];
    for (c, slot) in out.iter_mut().enumerate() {
        let top = f64::from(src[i00 + c]) * (1.0 - fx) + f64::from(src[i10 + c]) * fx;
        let bot = f64::from(src[i01 + c]) * (1.0 - fx) + f64::from(src[i11 + c]) * fx;
        *slot = (top * (1.0 - fy) + bot * fy).round().clamp(0.0, 255.0) as u8;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn beautify_layout_enforces_16mp_cap_and_renders_cleanly() {
        let cfg = BeautifyConfig::default();
        let normal = compute_beautify_layout(1280, 720, &cfg);
        assert!(!normal.downscaled);
        assert_eq!(normal.canvas_width, 1280 + 96);
        assert_eq!(normal.canvas_height, 720 + 34 + 96);

        let giant = compute_beautify_layout(6000, 6000, &cfg);
        assert!(giant.downscaled);
        assert!(u64::from(giant.canvas_width) * u64::from(giant.canvas_height) <= MAX_OUTPUT_PIXELS);

        let src = vec![200u8; 64 * 48 * 4];
        let (rendered, rw, rh) = render_beautified_rgba(&src, 64, 48, &cfg).expect("render");
        assert_eq!(rendered.len(), (rw * rh * 4) as usize);
    }

    #[test]
    fn beautifier_does_not_stamp_blank_stub_watermark_rectangles() {
        let src = vec![32u8; 260 * 180 * 4];
        let cfg_plain = BeautifyConfig::default();

        let mut cfg_tile = BeautifyConfig::default();
        cfg_tile.watermark.enabled = true;
        cfg_tile.watermark.text = "瞬贴 PinShot".to_string();
        cfg_tile.watermark.opacity = 0.45;
        cfg_tile.watermark.position = "center_tile".to_string();

        let mut cfg_br = cfg_tile.clone();
        cfg_br.watermark.position = "bottom_right".to_string();

        let (img_plain, pw, ph) = render_beautified_rgba(&src, 260, 180, &cfg_plain).expect("plain");
        let (img_tile, tw, th) = render_beautified_rgba(&src, 260, 180, &cfg_tile).expect("tile");
        let (img_br, bw, bh) = render_beautified_rgba(&src, 260, 180, &cfg_br).expect("br");

        assert_eq!((pw, ph), (tw, th));
        assert_eq!((pw, ph), (bw, bh));
        assert_eq!(
            img_plain, img_tile,
            "Rust beautifier must not stamp blank stub watermark rectangles over Canvas2D text"
        );
        assert_eq!(
            img_plain, img_br,
            "Rust beautifier must leave watermark typography strictly to Canvas2D"
        );
    }

    #[test]
    fn multi_stitch_normalizes_vertical_horizontal_and_caps_16mp() {
        let opts_v = MultiStitchOptions {
            direction: MultiStitchDirection::Vertical,
            gap_px: 12,
            padding_px: 16,
            corner_radius_px: 8,
            background_color: "#F8FAFC".to_string(),
        };
        let layout_v = compute_multi_stitch_layout(
            &[
                StitchImageSize { width: 400, height: 200 },
                StitchImageSize { width: 800, height: 400 },
            ],
            &opts_v,
        );
        assert!(!layout_v.downscaled);
        assert_eq!(layout_v.placements.len(), 2);
        assert_eq!(layout_v.placements[0].draw_w, 800);
        assert_eq!(layout_v.placements[0].draw_h, 400);
        assert_eq!(layout_v.canvas_width, 832);
        assert_eq!(layout_v.canvas_height, 16 + 400 + 12 + 400 + 16);

        let opts_h = MultiStitchOptions {
            direction: MultiStitchDirection::Horizontal,
            ..opts_v.clone()
        };
        let huge_sizes = vec![StitchImageSize { width: 3840, height: 2160 }; 6];
        let layout_huge = compute_multi_stitch_layout(&huge_sizes, &opts_h);
        assert!(layout_huge.downscaled);
        assert!(
            u64::from(layout_huge.canvas_width) * u64::from(layout_huge.canvas_height)
                <= MAX_OUTPUT_PIXELS
        );

        let f1 = vec![120u8; 40 * 30 * 4];
        let f2 = vec![180u8; 80 * 60 * 4];
        let (stitched, sw, sh) =
            stitch_rgba_frames(&[(&f1, 40, 30), (&f2, 80, 60)], &opts_v).expect("stitch");
        assert_eq!(stitched.len(), (sw * sh * 4) as usize);
    }

    #[test]
    fn beautifier_v2_supports_smart_inset_transparent_shadow_and_bottom_alignment() {
        let src = [240u8, 244, 248, 255].repeat(80 * 60);
        let cfg = BeautifyConfig {
            enabled: true,
            inset_px: 16,
            inset_color_auto: true,
            transparent_bg: true,
            frame_style: BeautifyFrameStyle::MacosLight,
            alignment: BeautifyAlignment::Bottom,
            ..Default::default()
        };

        let layout = compute_beautify_layout(80, 60, &cfg);
        assert_eq!(layout.inset_px, 16);
        assert_eq!(layout.card_width, 80 + 32);
        assert_eq!(layout.card_y + layout.card_height, layout.canvas_height);

        let (rgba, w, h) = render_beautified_rgba(&src, 80, 60, &cfg).expect("render v2");
        assert_eq!(rgba.len(), (w * h * 4) as usize);
        // Far top-left corner should stay transparent in shadow-only PNG mode
        assert_eq!(rgba[3], 0);
        // Center of screenshot should remain opaque
        let mid_x = (layout.image_x + layout.image_width / 2) as usize;
        let mid_y = (layout.image_y + layout.image_height / 2) as usize;
        let mid_off = (mid_y * (w as usize) + mid_x) * 4;
        assert_eq!(rgba[mid_off + 3], 255);
    }
}
