pub const MAX_GIF_OUTPUT_BYTES: usize = 32 * 1024 * 1024;
const HIST_SIZE: usize = 32_768; // 32 x 32 x 32 RGB555 histogram

#[derive(Clone)]
struct ColorBox {
    bins: Vec<(u16, u64)>,
}

impl ColorBox {
    fn ranges(&self) -> (u8, u8, u8, u8, u8, u8) {
        let (mut r_min, mut r_max) = (31u8, 0u8);
        let (mut g_min, mut g_max) = (31u8, 0u8);
        let (mut b_min, mut b_max) = (31u8, 0u8);
        for &(key, _) in &self.bins {
            let r = ((key >> 10) & 31) as u8;
            let g = ((key >> 5) & 31) as u8;
            let b = (key & 31) as u8;
            r_min = r_min.min(r);
            r_max = r_max.max(r);
            g_min = g_min.min(g);
            g_max = g_max.max(g);
            b_min = b_min.min(b);
            b_max = b_max.max(b);
        }
        (r_min, r_max, g_min, g_max, b_min, b_max)
    }

    fn max_span(&self) -> u8 {
        if self.bins.len() <= 1 {
            return 0;
        }
        let (r0, r1, g0, g1, b0, b1) = self.ranges();
        (r1 - r0).max(g1 - g0).max(b1 - b0)
    }

    fn total_weight(&self) -> u64 {
        self.bins.iter().map(|(_, w)| *w).sum()
    }

    fn average_rgb(&self) -> [u8; 3] {
        let (mut sr, mut sg, mut sb, mut sw) = (0u64, 0u64, 0u64, 0u64);
        for &(key, w) in &self.bins {
            let r = (((key >> 10) & 31) as u64) * 255 / 31;
            let g = (((key >> 5) & 31) as u64) * 255 / 31;
            let b = ((key & 31) as u64) * 255 / 31;
            sr += r * w;
            sg += g * w;
            sb += b * w;
            sw += w;
        }
        let Some(r) = sr.checked_div(sw) else {
            return [0, 0, 0];
        };
        let g = sg.checked_div(sw).unwrap_or(0);
        let b = sb.checked_div(sw).unwrap_or(0);
        [r as u8, g as u8, b as u8]
    }

    fn split(mut self) -> (Self, Self) {
        let (r0, r1, g0, g1, b0, b1) = self.ranges();
        let dr = r1 - r0;
        let dg = g1 - g0;
        let db = b1 - b0;
        if dr >= dg && dr >= db {
            self.bins.sort_unstable_by_key(|(k, _)| (k >> 10) & 31);
        } else if dg >= db {
            self.bins.sort_unstable_by_key(|(k, _)| (k >> 5) & 31);
        } else {
            self.bins.sort_unstable_by_key(|(k, _)| k & 31);
        }

        let half = self.total_weight() / 2;
        let mut acc = 0u64;
        let mut split_idx = 1usize;
        for (i, &(_, w)) in self.bins.iter().enumerate() {
            acc += w;
            if acc >= half && i + 1 < self.bins.len() {
                split_idx = i + 1;
                break;
            }
        }
        let right = self.bins.split_off(split_idx);
        (Self { bins: self.bins }, Self { bins: right })
    }
}

/// Pure Rust adaptive 256-color Median-Cut + variable-width LZW GIF89a encoder.
/// Emits a looping (`NETSCAPE2.0`) `.gif` byte stream with a strict 32 MB OOM cap.
pub fn encode_gif89a(
    frames_rgba: &[&[u8]],
    width: u16,
    height: u16,
    fps: u32,
) -> Result<Vec<u8>, String> {
    if frames_rgba.is_empty() || width == 0 || height == 0 {
        return Err("GIF 编码需要至少 1 帧有效图像".to_string());
    }
    let pixel_count = usize::from(width) * usize::from(height);
    let expected_bytes = pixel_count * 4;
    for (idx, frame) in frames_rgba.iter().enumerate() {
        if frame.len() < expected_bytes {
            return Err(format!("第 {} 帧 RGBA 字节数不足", idx + 1));
        }
    }

    let safe_fps = fps.clamp(1, 30);
    let delay_cs = ((100.0 / (safe_fps as f64)).round() as u16).max(2);

    // 1. Build exact RGB555 histogram across all pixels of all frames so even
    //    odd-index colors on >1.5M-pixel animations are preserved in the palette.
    let mut hist = vec![0u64; HIST_SIZE];
    for frame in frames_rgba {
        for px in frame[..expected_bytes].as_chunks::<4>().0 {
            let key = rgb_to_555(px[0], px[1], px[2]);
            hist[usize::from(key)] += 1;
        }
    }

    let initial_bins: Vec<(u16, u64)> = hist
        .iter()
        .enumerate()
        .filter_map(|(k, &w)| if w > 0 { Some((k as u16, w)) } else { None })
        .collect();

    // 2. Median-cut quantization into up to 256 palette entries.
    let mut boxes: Vec<ColorBox> = if initial_bins.is_empty() {
        vec![ColorBox {
            bins: vec![(0, 1)],
        }]
    } else {
        vec![ColorBox { bins: initial_bins }]
    };

    while boxes.len() < 256 {
        let best_idx = boxes
            .iter()
            .enumerate()
            .filter(|(_, b)| b.bins.len() > 1 && b.max_span() > 0)
            .max_by_key(|(_, b)| (u64::from(b.max_span()) << 32) | (b.total_weight() & 0xFFFF_FFFF))
            .map(|(i, _)| i);

        let Some(idx) = best_idx else {
            break;
        };
        let target = boxes.swap_remove(idx);
        let (left, right) = target.split();
        boxes.push(left);
        boxes.push(right);
    }

    let mut palette = [[0u8; 3]; 256];
    let palette_len = boxes.len().min(256);
    for (idx, b) in boxes.iter().take(palette_len).enumerate() {
        palette[idx] = b.average_rgb();
    }

    // 3. Lazy RGB555 -> palette index lookup cache (u16::MAX = uncomputed sentinel)
    //    so no color can ever silently fall back to palette index 0.
    let mut lut = vec![u16::MAX; HIST_SIZE];

    // 4. Write GIF89a header + Logical Screen Descriptor + 256-entry Global Color Table.
    let mut out = Vec::with_capacity((pixel_count / 2).max(1024));
    out.extend_from_slice(b"GIF89a");
    out.extend_from_slice(&width.to_le_bytes());
    out.extend_from_slice(&height.to_le_bytes());
    // Packed: GCT flag=1, color res=7 (8-bit), sort=0, GCT size=7 (256 entries) => 0xF7
    out.push(0xF7);
    out.push(0x00); // background color index
    out.push(0x00); // pixel aspect ratio

    for rgb in &palette {
        out.extend_from_slice(rgb);
    }

    // NETSCAPE2.0 Application Extension for infinite looping.
    out.extend_from_slice(&[
        0x21, 0xFF, 0x0B, b'N', b'E', b'T', b'S', b'C', b'A', b'P', b'E', b'2', b'.', b'0', 0x03,
        0x01, 0x00, 0x00, 0x00,
    ]);

    let mut indices = vec![0u8; pixel_count];
    let mut lzw_keys = vec![u32::MAX; LZW_TABLE_SIZE];
    let mut lzw_vals = vec![0u16; LZW_TABLE_SIZE];

    for frame in frames_rgba {
        for (px, slot) in frame[..expected_bytes]
            .as_chunks::<4>()
            .0
            .iter()
            .zip(indices.iter_mut())
        {
            let key = rgb_to_555(px[0], px[1], px[2]);
            let k = usize::from(key);
            let mapped = if lut[k] != u16::MAX {
                lut[k] as u8
            } else {
                let nearest = nearest_palette_index(key, &palette[..palette_len]);
                lut[k] = u16::from(nearest);
                nearest
            };
            *slot = mapped;
        }

        // Graphic Control Extension
        out.extend_from_slice(&[0x21, 0xF9, 0x04, 0x04]);
        out.extend_from_slice(&delay_cs.to_le_bytes());
        out.push(0x00); // transparent color index (unused)
        out.push(0x00); // block terminator

        // Image Descriptor
        out.push(0x2C);
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&width.to_le_bytes());
        out.extend_from_slice(&height.to_le_bytes());
        out.push(0x00); // no local color table, not interlaced

        lzw_encode_frame(&indices, &mut lzw_keys, &mut lzw_vals, &mut out);

        if out.len() > MAX_GIF_OUTPUT_BYTES {
            return Err("GIF 输出体积超过 32 MB 安全上限，请缩短时长或降低分辨率".to_string());
        }
    }

    out.push(0x3B); // GIF Trailer
    Ok(out)
}

#[inline]
fn rgb_to_555(r: u8, g: u8, b: u8) -> u16 {
    (u16::from(r >> 3) << 10) | (u16::from(g >> 3) << 5) | u16::from(b >> 3)
}

fn nearest_palette_index(key: u16, palette: &[[u8; 3]]) -> u8 {
    let k = usize::from(key);
    let r = (((k >> 10) & 31) * 255 / 31) as i32;
    let g = (((k >> 5) & 31) * 255 / 31) as i32;
    let b = ((k & 31) * 255 / 31) as i32;
    let mut best_i = 0u8;
    let mut best_d = i32::MAX;
    for (pi, pal) in palette.iter().enumerate() {
        let dr = r - i32::from(pal[0]);
        let dg = g - i32::from(pal[1]);
        let db = b - i32::from(pal[2]);
        let d = dr * dr + dg * dg + db * db;
        if d < best_d {
            best_d = d;
            best_i = pi as u8;
            if d == 0 {
                break;
            }
        }
    }
    best_i
}

const LZW_TABLE_SIZE: usize = 8192; // power-of-2 hash table for bitmask LZW lookup (zero div)
const LZW_TABLE_MASK: usize = LZW_TABLE_SIZE - 1;

fn lzw_encode_frame(
    indices: &[u8],
    hash_keys: &mut [u32],
    hash_vals: &mut [u16],
    out: &mut Vec<u8>,
) {
    const MIN_CODE_SIZE: u8 = 8;
    const CLEAR_CODE: u16 = 256;
    const EOI_CODE: u16 = 257;
    const MAX_CODE: u16 = 4095;

    out.push(MIN_CODE_SIZE);

    hash_keys.fill(u32::MAX);

    let mut next_code = EOI_CODE + 1;
    let mut code_size = u32::from(MIN_CODE_SIZE) + 1;

    let mut bit_buf: u32 = 0;
    let mut bit_count: u32 = 0;
    let mut sub_block = [0u8; 255];
    let mut sub_len = 0usize;

    let mut emit_code = |code: u16, bits: u32, dest: &mut Vec<u8>| {
        bit_buf |= u32::from(code) << bit_count;
        bit_count += bits;
        while bit_count >= 8 {
            sub_block[sub_len] = (bit_buf & 0xFF) as u8;
            sub_len += 1;
            bit_buf >>= 8;
            bit_count -= 8;
            if sub_len == 255 {
                dest.push(255);
                dest.extend_from_slice(&sub_block);
                sub_len = 0;
            }
        }
    };

    emit_code(CLEAR_CODE, code_size, out);

    if let Some((&first, rest)) = indices.split_first() {
        let mut prefix = u16::from(first);

        for &pixel in rest {
            let key = (u32::from(prefix) << 8) | u32::from(pixel);
            let mut slot = ((key.wrapping_mul(2654435761) >> 19) as usize) & LZW_TABLE_MASK;
            let mut found = None;
            loop {
                let existing = hash_keys[slot];
                if existing == key {
                    found = Some(hash_vals[slot]);
                    break;
                }
                if existing == u32::MAX {
                    break;
                }
                slot = (slot + 1) & LZW_TABLE_MASK;
            }

            if let Some(code) = found {
                prefix = code;
            } else {
                emit_code(prefix, code_size, out);
                if next_code <= MAX_CODE {
                    hash_keys[slot] = key;
                    hash_vals[slot] = next_code;
                    if next_code == (1u16 << code_size) && code_size < 12 {
                        code_size += 1;
                    }
                    next_code += 1;
                } else {
                    emit_code(CLEAR_CODE, code_size, out);
                    hash_keys.fill(u32::MAX);
                    next_code = EOI_CODE + 1;
                    code_size = u32::from(MIN_CODE_SIZE) + 1;
                }
                prefix = u16::from(pixel);
            }
        }

        emit_code(prefix, code_size, out);
    }

    emit_code(EOI_CODE, code_size, out);
    if bit_count > 0 {
        sub_block[sub_len] = (bit_buf & 0xFF) as u8;
        sub_len += 1;
    }
    if sub_len > 0 {
        out.push(sub_len as u8);
        out.extend_from_slice(&sub_block[..sub_len]);
    }
    out.push(0x00); // sub-block terminator
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_valid_looping_gif89a_for_solid_and_animated_odd_frames() {
        let (w, h) = (37u16, 29u16);
        let n = usize::from(w) * usize::from(h);

        // Single solid-color frame (edge case for median cut)
        let mut solid = vec![0u8; n * 4];
        for px in solid.as_chunks_mut::<4>().0 {
            *px = [10, 89, 247, 255];
        }
        let gif_solid = encode_gif89a(&[&solid], w, h, 10).expect("solid gif");
        assert_eq!(&gif_solid[..6], b"GIF89a");
        assert!(gif_solid.windows(11).any(|win| win == b"NETSCAPE2.0"));
        assert_eq!(*gif_solid.last().unwrap(), 0x3B);

        // Multi-frame gradient animation
        let mut f1 = vec![0u8; n * 4];
        let mut f2 = vec![0u8; n * 4];
        for y in 0..usize::from(h) {
            for x in 0..usize::from(w) {
                let off = (y * usize::from(w) + x) * 4;
                f1[off..off + 4].copy_from_slice(&[(x * 6) as u8, (y * 8) as u8, 180, 255]);
                f2[off..off + 4].copy_from_slice(&[240 - (x * 5) as u8, (y * 7) as u8, 90, 255]);
            }
        }
        let gif_anim = encode_gif89a(&[&f1, &f2], w, h, 12).expect("anim gif");
        assert_eq!(&gif_anim[..6], b"GIF89a");
        assert_eq!(*gif_anim.last().unwrap(), 0x3B);
        assert!(gif_anim.len() > gif_solid.len());
    }

    #[test]
    fn rejects_empty_or_truncated_frames() {
        assert!(encode_gif89a(&[], 16, 16, 10).is_err());
        assert!(encode_gif89a(&[&[0u8; 8]], 16, 16, 10).is_err());
    }

    fn decode_first_gif_frame_rgb(gif: &[u8]) -> Vec<[u8; 3]> {
        assert_eq!(&gif[..6], b"GIF89a");
        let gct = &gif[13..(13 + 256 * 3)];
        let mut pos = 13 + 256 * 3;
        while pos < gif.len() {
            match gif[pos] {
                0x21 => {
                    // Skip extension block
                    pos += 2;
                    while pos < gif.len() && gif[pos] != 0 {
                        pos += 1 + usize::from(gif[pos]);
                    }
                    pos += 1;
                }
                0x2C => {
                    // Image descriptor (10 bytes) + min_code_size (1 byte)
                    let min_code_size = gif[pos + 10];
                    pos += 11;
                    let mut lzw_data = Vec::new();
                    while pos < gif.len() && gif[pos] != 0 {
                        let len = usize::from(gif[pos]);
                        pos += 1;
                        lzw_data.extend_from_slice(&gif[pos..(pos + len)]);
                        pos += len;
                    }
                    let indices = lzw_decode_test(&lzw_data, min_code_size);
                    return indices
                        .into_iter()
                        .map(|idx| {
                            let off = usize::from(idx) * 3;
                            [gct[off], gct[off + 1], gct[off + 2]]
                        })
                        .collect();
                }
                _ => break,
            }
        }
        Vec::new()
    }

    fn lzw_decode_test(data: &[u8], min_code_size: u8) -> Vec<u8> {
        let clear = 1u16 << min_code_size;
        let eoi = clear + 1;
        let mut code_size = u32::from(min_code_size) + 1;
        let mut dict: Vec<Vec<u8>> = (0..clear).map(|i| vec![i as u8]).collect();
        dict.push(Vec::new()); // clear
        dict.push(Vec::new()); // eoi

        let mut bit_pos = 0usize;
        let read_code = |bit_pos: &mut usize, bits: u32| -> Option<u16> {
            let mut val = 0u32;
            for b in 0..(bits as usize) {
                let idx = (*bit_pos + b) / 8;
                let shift = (*bit_pos + b) % 8;
                if idx >= data.len() {
                    return None;
                }
                if (data[idx] >> shift) & 1 != 0 {
                    val |= 1u32 << b;
                }
            }
            *bit_pos += bits as usize;
            Some(val as u16)
        };

        let mut out = Vec::new();
        let mut prev: Option<Vec<u8>> = None;
        while let Some(code) = read_code(&mut bit_pos, code_size) {
            if code == clear {
                dict.truncate(usize::from(eoi) + 1);
                code_size = u32::from(min_code_size) + 1;
                prev = None;
                continue;
            }
            if code == eoi {
                break;
            }
            let entry = if usize::from(code) < dict.len() {
                dict[usize::from(code)].clone()
            } else if let Some(ref p) = prev {
                let mut e = p.clone();
                e.push(p[0]);
                e
            } else {
                break;
            };
            out.extend_from_slice(&entry);
            if let Some(p) = prev.as_ref().filter(|_| dict.len() < 4096) {
                let mut next = p.clone();
                next.push(entry[0]);
                dict.push(next);
                if dict.len() == (1usize << code_size) && code_size < 12 {
                    code_size += 1;
                }
            }
            prev = Some(entry);
        }
        out
    }

    #[test]
    fn preserves_odd_index_colors_above_1_5m_pixels() {
        // 800 x 940 x 2 frames = 1,504,000 pixels (> 1,500,000 threshold).
        // Even pixels = dark blue [16, 24, 48], odd pixels = vivid red [240, 24, 24].
        let (w, h) = (800u16, 940u16);
        let n = usize::from(w) * usize::from(h);
        let mut frame = vec![0u8; n * 4];
        for (i, px) in frame.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            if i.is_multiple_of(2) {
                *px = [16, 24, 48, 255];
            } else {
                *px = [240, 24, 24, 255];
            }
        }
        let gif = encode_gif89a(&[&frame, &frame], w, h, 10).expect("encode >1.5M gif");
        let decoded = decode_first_gif_frame_rgb(&gif);
        assert_eq!(decoded.len(), n);
        // Verify even pixels stay dark blue and odd pixels stay vivid red (start & end of frame).
        for &(even_idx, odd_idx) in &[(0usize, 1usize), (n - 2, n - 1)] {
            let even_rgb = decoded[even_idx];
            let odd_rgb = decoded[odd_idx];
            assert!(
                even_rgb[0] < 40 && even_rgb[2] > 30,
                "even pixel[{even_idx}]={even_rgb:?}"
            );
            assert!(
                odd_rgb[0] > 210 && odd_rgb[1] < 45 && odd_rgb[2] < 45,
                "odd pixel[{odd_idx}] corrupted to {odd_rgb:?}"
            );
        }
    }
}
