//! Lossless 4-Direction (0° / 90° / 180° / 270°) RGBA Pixel Rotation, Flip & Grayscale Engine.
//!
//! Guarantees that copying, saving, beautifying, or re-annotating a rotated/flipped desktop pin
//! produces pixels 100% identical to what is rendered on screen (`scaleX * scaleY * rotate(deg)`).

/// Normalizes any signed degree value to the nearest valid 4-direction quarter turn:
/// `0`, `90`, `180`, or `270`.
pub fn normalize_quarter_rotation(deg: i32) -> i32 {
    let wrapped = deg.rem_euclid(360);
    (((wrapped + 45) / 90) * 90) % 360
}

/// Steps `current_deg` by `delta_deg` (e.g. `+90`, `-90`, `+180`) and normalizes to `0|90|180|270`.
pub fn step_quarter_rotation(current_deg: i32, delta_deg: i32) -> i32 {
    normalize_quarter_rotation(normalize_quarter_rotation(current_deg) + delta_deg)
}

/// Applies 4-direction lossless rotation (`0°`, `90°` CW, `180°`, `270°` CW), followed by
/// screen-space horizontal/vertical flips and optional BT.709 grayscale to an RGBA8 pixel buffer.
pub fn transform_rgba_pixels(
    rgba: &[u8],
    width: u32,
    height: u32,
    rotation_deg: i32,
    flip_horizontal: bool,
    flip_vertical: bool,
    grayscale: bool,
) -> Result<(Vec<u8>, u32, u32), String> {
    if width == 0 || height == 0 {
        return Err("image dimensions must be non-zero".to_string());
    }
    let expected_len = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| "image pixel buffer size overflow".to_string())?;
    if rgba.len() != expected_len {
        return Err(format!(
            "RGBA buffer length mismatch: expected {expected_len}, got {}",
            rgba.len()
        ));
    }

    let rot = normalize_quarter_rotation(rotation_deg);
    if rot == 0 && !flip_horizontal && !flip_vertical && !grayscale {
        return Ok((rgba.to_vec(), width, height));
    }

    let (out_w, out_h) = if rot == 90 || rot == 270 {
        (height, width)
    } else {
        (width, height)
    };

    let w_usize = width as usize;
    let h_usize = height as usize;
    let ow_usize = out_w as usize;
    let oh_usize = out_h as usize;
    let mut out = vec![0u8; expected_len];

    for sy in 0..h_usize {
        for sx in 0..w_usize {
            let (mut dx, mut dy) = match rot {
                90 => (h_usize - 1 - sy, sx),
                180 => (w_usize - 1 - sx, h_usize - 1 - sy),
                270 => (sy, w_usize - 1 - sx),
                _ => (sx, sy),
            };
            if flip_horizontal {
                dx = ow_usize - 1 - dx;
            }
            if flip_vertical {
                dy = oh_usize - 1 - dy;
            }
            let src_idx = (sy * w_usize + sx) * 4;
            let dst_idx = (dy * ow_usize + dx) * 4;
            let r = rgba[src_idx];
            let g = rgba[src_idx + 1];
            let b = rgba[src_idx + 2];
            let a = rgba[src_idx + 3];
            if grayscale {
                let y = ((2126u32 * u32::from(r) + 7152u32 * u32::from(g) + 722u32 * u32::from(b)
                    + 5000)
                    / 10000)
                    .min(255) as u8;
                out[dst_idx] = y;
                out[dst_idx + 1] = y;
                out[dst_idx + 2] = y;
                out[dst_idx + 3] = a;
            } else {
                out[dst_idx] = r;
                out[dst_idx + 1] = g;
                out[dst_idx + 2] = b;
                out[dst_idx + 3] = a;
            }
        }
    }

    Ok((out, out_w, out_h))
}

/// Applies gentle Reinhard-like highlight roll-off to pull overexposed HDR screen captures back
/// into natural SDR contrast while keeping shadows and midtones faithful.
pub fn apply_hdr_soft_tone_map_rgba(rgba: &mut [u8]) {
    let mut lut = [0u8; 256];
    for (i, slot) in lut.iter_mut().enumerate() {
        let s = (i as f64) / 255.0;
        // Convert approximate sRGB to linear, gently compress upper highlights, then back to sRGB
        let lin = s.powf(2.2);
        let mapped = (lin * 0.86) / (1.0 + lin * 0.22);
        let out = (mapped * 1.22).clamp(0.0, 1.0).powf(1.0 / 2.2);
        *slot = (out * 255.0).round().clamp(0.0, 255.0) as u8;
    }
    let len = rgba.len() - (rgba.len() % 4);
    let mut idx = 0usize;
    while idx < len {
        rgba[idx] = lut[usize::from(rgba[idx])];
        rgba[idx + 1] = lut[usize::from(rgba[idx + 1])];
        rgba[idx + 2] = lut[usize::from(rgba[idx + 2])];
        idx += 4;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_3x2() -> Vec<u8> {
        // Row 0: [1, 2, 3]
        // Row 1: [4, 5, 6]
        vec![
            1, 0, 0, 255, 2, 0, 0, 255, 3, 0, 0, 255, // row 0
            4, 0, 0, 255, 5, 0, 0, 255, 6, 0, 0, 255, // row 1
        ]
    }

    fn red_channel(buf: &[u8]) -> Vec<u8> {
        (0..buf.len()).step_by(4).map(|i| buf[i]).collect()
    }

    #[test]
    fn normalizes_and_steps_all_four_directions() {
        assert_eq!(normalize_quarter_rotation(0), 0);
        assert_eq!(normalize_quarter_rotation(90), 90);
        assert_eq!(normalize_quarter_rotation(180), 180);
        assert_eq!(normalize_quarter_rotation(270), 270);
        assert_eq!(normalize_quarter_rotation(-90), 270);
        assert_eq!(normalize_quarter_rotation(450), 90);
        assert_eq!(step_quarter_rotation(0, -90), 270);
        assert_eq!(step_quarter_rotation(270, 90), 0);
        assert_eq!(step_quarter_rotation(90, 180), 270);
    }

    #[test]
    fn transforms_non_square_image_across_all_four_rotations() {
        let src = sample_3x2();

        // 0°: [1, 2, 3 / 4, 5, 6]
        let (r0, w0, h0) = transform_rgba_pixels(&src, 3, 2, 0, false, false, false).unwrap();
        assert_eq!((w0, h0), (3, 2));
        assert_eq!(red_channel(&r0), vec![1, 2, 3, 4, 5, 6]);

        // 90° CW: 2x3 -> [4, 1 / 5, 2 / 6, 3]
        let (r90, w90, h90) = transform_rgba_pixels(&src, 3, 2, 90, false, false, false).unwrap();
        assert_eq!((w90, h90), (2, 3));
        assert_eq!(red_channel(&r90), vec![4, 1, 5, 2, 6, 3]);

        // 180°: 3x2 -> [6, 5, 4 / 3, 2, 1]
        let (r180, w180, h180) =
            transform_rgba_pixels(&src, 3, 2, 180, false, false, false).unwrap();
        assert_eq!((w180, h180), (3, 2));
        assert_eq!(red_channel(&r180), vec![6, 5, 4, 3, 2, 1]);

        // 270° CW (90° CCW): 2x3 -> [3, 6 / 2, 5 / 1, 4]
        let (r270, w270, h270) =
            transform_rgba_pixels(&src, 3, 2, 270, false, false, false).unwrap();
        assert_eq!((w270, h270), (2, 3));
        assert_eq!(red_channel(&r270), vec![3, 6, 2, 5, 1, 4]);
    }

    #[test]
    fn screen_space_flips_and_grayscale_work_with_rotation() {
        let src = sample_3x2();
        // 90° CW -> [4, 1 / 5, 2 / 6, 3], then horizontal flip -> [1, 4 / 2, 5 / 3, 6]
        let (rf, wf, hf) = transform_rgba_pixels(&src, 3, 2, 90, true, false, false).unwrap();
        assert_eq!((wf, hf), (2, 3));
        assert_eq!(red_channel(&rf), vec![1, 4, 2, 5, 3, 6]);

        // Grayscale preserves alpha and equalizes RGB
        let colored = vec![255, 0, 0, 200];
        let (gray, gw, gh) =
            transform_rgba_pixels(&colored, 1, 1, 0, false, false, true).unwrap();
        assert_eq!((gw, gh), (1, 1));
        assert_eq!(gray[0], gray[1]);
        assert_eq!(gray[1], gray[2]);
        assert_eq!(gray[3], 200);
    }
}
