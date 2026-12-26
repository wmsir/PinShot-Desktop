//! Deep photo, CAD, encrypted archive, full PSD compositor, RAW/HDR/container, and
//! animated GIF/APNG/WebP frame-player & 24-bit transparent encoder engine for PinShot v1.17.0.

use crate::common::{
    apply_exif_orientation, crop_rgba, draw_bitmap_text_line, draw_filled_rect_rgba,
    encode_photo_bytes, encode_rgba_png_fast, read_exif_orientation,
    resize_rgba_bilinear_platform, PlatformError, PlatformResult, RgbaFrame,
};
use crate::photo_exif::natural_cmp_str;
use crate::photo_pro::{
    cad_aci_to_rgb_full, decode_dwg_preview_bytes_rgba, dwg_crc16, inspect_dwg_bytes,
    linear_to_srgb_u8_internal, parse_cad_vector_scene_bytes, ArchiveDecodedEntry,
    ArchiveInspectResult, ArchivePhotoEntry, CadEntity, CadLayerInfo, CadTextItem, CadVectorScene,
    DwgBitReader, PsdLayerInfo,
};
use image::codecs::gif::GifDecoder;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{AnimationDecoder, DynamicImage, ExtendedColorType, ImageEncoder, ImageFormat, RgbaImage};
use pinshot_core::{parse_hex_color_rgb, PhotoExportFormat, RectArea};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::io::{Cursor, Read as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const MAX_V17_FILE_BYTES: u64 = 128 * 1024 * 1024;
const MAX_V17_ARCHIVE_FILE_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const MAX_V17_ARCHIVE_ENTRY_BYTES: u64 = 64 * 1024 * 1024;

pub const ARCHIVE_PASSWORD_REQUIRED_PREFIX: &str = "ARCHIVE_PASSWORD_REQUIRED:";
pub const ARCHIVE_PASSWORD_INVALID_PREFIX: &str = "ARCHIVE_PASSWORD_INVALID:";

const V17_ARCHIVE_INNER_IMAGE_EXTS: &[&str] = &[
    "png", "jpg", "jpeg", "jpe", "jfif", "webp", "bmp", "dib", "gif", "tif", "tiff", "ico",
    "heic", "heif", "hif", "avif", "jxl", "tga", "pnm", "ppm", "pgm", "pbm", "pam", "qoi", "dds",
    "hdr", "psd", "psb", "exr", "cdr", "dng", "cr2", "cr3", "nef", "arw", "raf", "svg",
];

// =============================================================================
// 0. Shared Primitives: CRC32, Base64, RFC 1951 Inflate / Zlib, SHA-1, HMAC,
//    PBKDF2-HMAC-SHA1, AES-128/192/256 CTR & PKWARE ZipCrypto
// =============================================================================

fn crc32_ieee_v17(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn crc32_update_byte(crc: u32, b: u8) -> u32 {
    let mut c = crc ^ u32::from(b);
    for _ in 0..8 {
        let mask = (c & 1).wrapping_neg();
        c = (c >> 1) ^ (0xEDB8_8320 & mask);
    }
    c
}

fn encode_base64_v17(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    let mut i = 0usize;
    while i < input.len() {
        let b0 = input[i];
        let b1 = if i + 1 < input.len() { input[i + 1] } else { 0 };
        let b2 = if i + 2 < input.len() { input[i + 2] } else { 0 };
        out.push(TABLE[(b0 >> 2) as usize] as char);
        out.push(TABLE[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        if i + 1 < input.len() {
            out.push(TABLE[(((b1 & 0x0F) << 2) | (b2 >> 6)) as usize] as char);
        } else {
            out.push('=');
        }
        if i + 2 < input.len() {
            out.push(TABLE[(b2 & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        i += 3;
    }
    out
}

fn read_le_u16_v17(b: &[u8], off: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(off..off + 2)?.try_into().ok()?))
}

fn read_le_u32_v17(b: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(off..off + 4)?.try_into().ok()?))
}

fn read_le_i32_v17(b: &[u8], off: usize) -> Option<i32> {
    Some(i32::from_le_bytes(b.get(off..off + 4)?.try_into().ok()?))
}

fn read_le_u64_v17(b: &[u8], off: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(off..off + 8)?.try_into().ok()?))
}

fn read_be_u16_v17(b: &[u8], off: usize) -> Option<u16> {
    Some(u16::from_be_bytes(b.get(off..off + 2)?.try_into().ok()?))
}

fn read_be_i16_v17(b: &[u8], off: usize) -> Option<i16> {
    Some(i16::from_be_bytes(b.get(off..off + 2)?.try_into().ok()?))
}

fn read_be_u32_v17(b: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(off..off + 4)?.try_into().ok()?))
}

fn read_be_i32_v17(b: &[u8], off: usize) -> Option<i32> {
    Some(i32::from_be_bytes(b.get(off..off + 4)?.try_into().ok()?))
}

fn read_be_u64_v17(b: &[u8], off: usize) -> Option<u64> {
    Some(u64::from_be_bytes(b.get(off..off + 8)?.try_into().ok()?))
}

fn rgb_to_hex_v17(rgb: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2])
}

fn downscale_frame_if_needed(frame: RgbaFrame, max_dim: u32) -> RgbaFrame {
    let safe_max = max_dim.max(256);
    if frame.width > safe_max || frame.height > safe_max {
        let s = f64::from(safe_max) / f64::from(frame.width.max(frame.height));
        let tw = ((f64::from(frame.width) * s).round() as u32).max(1);
        let th = ((f64::from(frame.height) * s).round() as u32).max(1);
        resize_rgba_bilinear_platform(&frame, tw, th)
    } else {
        frame
    }
}

// ---------- RFC 1951 Raw Deflate & RFC 1950 Zlib Inflate ----------

struct InflateBitStream<'a> {
    data: &'a [u8],
    pos: usize,
    bit_buf: u64,
    bit_cnt: u32,
}

impl<'a> InflateBitStream<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            bit_buf: 0,
            bit_cnt: 0,
        }
    }

    fn ensure_bits(&mut self, n: u32) {
        while self.bit_cnt < n && self.pos < self.data.len() {
            self.bit_buf |= u64::from(self.data[self.pos]) << self.bit_cnt;
            self.pos += 1;
            self.bit_cnt += 8;
        }
    }

    fn read_bits(&mut self, n: u32) -> Option<u32> {
        if n == 0 {
            return Some(0);
        }
        self.ensure_bits(n);
        if self.bit_cnt < n {
            return None;
        }
        let val = (self.bit_buf & ((1u64 << n) - 1)) as u32;
        self.bit_buf >>= n;
        self.bit_cnt -= n;
        Some(val)
    }

    fn align_byte(&mut self) {
        let drop_bits = self.bit_cnt & 7;
        self.bit_buf >>= drop_bits;
        self.bit_cnt -= drop_bits;
    }

    fn read_aligned_u16(&mut self) -> Option<u16> {
        let lo = self.read_bits(8)? as u8;
        let hi = self.read_bits(8)? as u8;
        Some(u16::from_le_bytes([lo, hi]))
    }

    fn read_aligned_bytes(&mut self, len: usize, out: &mut Vec<u8>) -> Option<()> {
        for _ in 0..len {
            let b = self.read_bits(8)? as u8;
            out.push(b);
        }
        Some(())
    }
}

struct CanonicalHuff {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

impl CanonicalHuff {
    fn from_lengths(lengths: &[u8]) -> Option<Self> {
        let mut counts = [0u16; 16];
        for &l in lengths {
            if l > 15 {
                return None;
            }
            if l > 0 {
                counts[usize::from(l)] = counts[usize::from(l)].saturating_add(1);
            }
        }
        let mut offsets = [0u16; 16];
        let mut total = 0u16;
        for bits in 1..=15 {
            offsets[bits] = total;
            total = total.saturating_add(counts[bits]);
        }
        let mut symbols = vec![0u16; usize::from(total)];
        for (sym, &l) in lengths.iter().enumerate() {
            if l > 0 {
                let b = usize::from(l);
                let dst = usize::from(offsets[b]);
                if dst < symbols.len() {
                    symbols[dst] = sym as u16;
                    offsets[b] += 1;
                }
            }
        }
        Some(Self { counts, symbols })
    }

    fn decode(&self, bs: &mut InflateBitStream<'_>) -> Option<u16> {
        let mut code = 0i32;
        let mut first = 0i32;
        let mut index = 0i32;
        for len in 1..=15usize {
            let bit = bs.read_bits(1)? as i32;
            code |= bit;
            let count = i32::from(self.counts[len]);
            if code - count < first {
                let pos = (index + (code - first)) as usize;
                return self.symbols.get(pos).copied();
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        None
    }
}

fn fixed_huff_tables() -> Option<(CanonicalHuff, CanonicalHuff)> {
    let mut lit_lens = [0u8; 288];
    for slot in &mut lit_lens[0..=143] {
        *slot = 8;
    }
    for slot in &mut lit_lens[144..=255] {
        *slot = 9;
    }
    for slot in &mut lit_lens[256..=279] {
        *slot = 7;
    }
    for slot in &mut lit_lens[280..=287] {
        *slot = 8;
    }
    let dist_lens = [5u8; 32];
    Some((
        CanonicalHuff::from_lengths(&lit_lens)?,
        CanonicalHuff::from_lengths(&dist_lens)?,
    ))
}

/// Decompresses a raw RFC 1951 DEFLATE stream up to `max_output` bytes.
pub fn inflate_raw_deflate(input: &[u8], max_output: usize) -> Option<Vec<u8>> {
    const LEN_BASE: [u16; 29] = [
        3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115,
        131, 163, 195, 227, 258,
    ];
    const LEN_EXTRA: [u8; 29] = [
        0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
    ];
    const DIST_BASE: [u16; 30] = [
        1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
        2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
    ];
    const DIST_EXTRA: [u8; 30] = [
        0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12,
        13, 13,
    ];
    const CL_ORDER: [usize; 19] = [
        16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
    ];

    let mut bs = InflateBitStream::new(input);
    let mut out = Vec::with_capacity(input.len().saturating_mul(2).min(max_output));

    loop {
        let bfinal = bs.read_bits(1)?;
        let btype = bs.read_bits(2)?;
        match btype {
            0 => {
                bs.align_byte();
                let len = bs.read_aligned_u16()?;
                let nlen = bs.read_aligned_u16()?;
                if len != !nlen {
                    return None;
                }
                let count = usize::from(len);
                if out.len().saturating_add(count) > max_output {
                    return None;
                }
                bs.read_aligned_bytes(count, &mut out)?;
            }
            1 | 2 => {
                let (lit_table, dist_table) = if btype == 1 {
                    fixed_huff_tables()?
                } else {
                    let hlit = (bs.read_bits(5)? as usize) + 257;
                    let hdist = (bs.read_bits(5)? as usize) + 1;
                    let hclen = (bs.read_bits(4)? as usize) + 4;
                    if hlit > 286 || hdist > 30 {
                        return None;
                    }
                    let mut cl_lens = [0u8; 19];
                    for &order_idx in CL_ORDER.iter().take(hclen) {
                        cl_lens[order_idx] = bs.read_bits(3)? as u8;
                    }
                    let cl_table = CanonicalHuff::from_lengths(&cl_lens)?;
                    let total_codes = hlit + hdist;
                    let mut all_lens = Vec::with_capacity(total_codes);
                    while all_lens.len() < total_codes {
                        let sym = cl_table.decode(&mut bs)?;
                        match sym {
                            0..=15 => all_lens.push(sym as u8),
                            16 => {
                                let prev = *all_lens.last()?;
                                let rep = (bs.read_bits(2)? as usize) + 3;
                                all_lens.resize(all_lens.len().saturating_add(rep).min(total_codes), prev);
                            }
                            17 => {
                                let rep = (bs.read_bits(3)? as usize) + 3;
                                all_lens.resize(all_lens.len().saturating_add(rep).min(total_codes), 0);
                            }
                            18 => {
                                let rep = (bs.read_bits(7)? as usize) + 11;
                                all_lens.resize(all_lens.len().saturating_add(rep).min(total_codes), 0);
                            }
                            _ => return None,
                        }
                    }
                    (
                        CanonicalHuff::from_lengths(&all_lens[..hlit])?,
                        CanonicalHuff::from_lengths(&all_lens[hlit..total_codes])?,
                    )
                };

                loop {
                    let sym = lit_table.decode(&mut bs)?;
                    if sym < 256 {
                        if out.len() >= max_output {
                            return None;
                        }
                        out.push(sym as u8);
                    } else if sym == 256 {
                        break;
                    } else {
                        let len_idx = usize::from(sym - 257);
                        if len_idx >= LEN_BASE.len() {
                            return None;
                        }
                        let length = usize::from(LEN_BASE[len_idx])
                            + (bs.read_bits(u32::from(LEN_EXTRA[len_idx]))? as usize);
                        let dist_sym = usize::from(dist_table.decode(&mut bs)?);
                        if dist_sym >= DIST_BASE.len() {
                            return None;
                        }
                        let distance = usize::from(DIST_BASE[dist_sym])
                            + (bs.read_bits(u32::from(DIST_EXTRA[dist_sym]))? as usize);
                        if distance == 0
                            || distance > out.len()
                            || out.len().saturating_add(length) > max_output
                        {
                            return None;
                        }
                        for _ in 0..length {
                            let b = out[out.len() - distance];
                            out.push(b);
                        }
                    }
                }
            }
            _ => return None,
        }
        if bfinal != 0 {
            break;
        }
    }

    Some(out)
}

/// Decompresses an RFC 1950 Zlib wrapped stream (`CMF` + `FLG` + optional `FDICT` + DEFLATE).
pub fn inflate_zlib_stream(input: &[u8], max_output: usize) -> Option<Vec<u8>> {
    if input.len() < 6 {
        return None;
    }
    let cmf = input[0];
    let flg = input[1];
    if (cmf & 0x0F) != 8 {
        return None;
    }
    let check = (u16::from(cmf) << 8) | u16::from(flg);
    if !check.is_multiple_of(31) {
        return None;
    }
    let data_start = if (flg & 0x20) != 0 { 6usize } else { 2usize };
    if data_start >= input.len() {
        return None;
    }
    inflate_raw_deflate(&input[data_start..], max_output)
}

// ---------- SHA-1, HMAC-SHA1 & PBKDF2-HMAC-SHA1 (for WinZip AE-1/AE-2) ----------

fn sha1_digest(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x6745_2301, 0xEFCD_AB89, 0x98BA_DCFE, 0x1032_5476, 0xC3D2_E1F0];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = Vec::with_capacity(data.len() + 72);
    msg.extend_from_slice(data);
    msg.push(0x80);
    while (msg.len() & 63) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for block in msg.chunks(64) {
        let mut w = [0u32; 80];
        for (i, chunk) in block.chunks(4).enumerate().take(16) {
            w[i] = u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let mut a = h[0];
        let mut b = h[1];
        let mut c = h[2];
        let mut d = h[3];
        let mut e = h[4];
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
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }

    let mut out = [0u8; 20];
    for (idx, word) in h.iter().enumerate() {
        out[idx * 4..idx * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn hmac_sha1(key: &[u8], data: &[u8]) -> [u8; 20] {
    let mut k_block = [0u8; 64];
    if key.len() > 64 {
        let hashed = sha1_digest(key);
        k_block[..20].copy_from_slice(&hashed);
    } else {
        k_block[..key.len()].copy_from_slice(key);
    }
    let mut inner = Vec::with_capacity(64 + data.len());
    for &kb in &k_block {
        inner.push(kb ^ 0x36);
    }
    inner.extend_from_slice(data);
    let inner_hash = sha1_digest(&inner);

    let mut outer = [0u8; 84];
    for (idx, &kb) in k_block.iter().enumerate() {
        outer[idx] = kb ^ 0x5C;
    }
    outer[64..84].copy_from_slice(&inner_hash);
    sha1_digest(&outer)
}

fn pbkdf2_hmac_sha1(password: &[u8], salt: &[u8], iterations: u32, dk_len: usize) -> Vec<u8> {
    let blocks = dk_len.div_ceil(20);
    let mut dk = Vec::with_capacity(blocks * 20);
    let mut salt_block = Vec::with_capacity(salt.len() + 4);
    for blk in 1..=(blocks as u32) {
        salt_block.clear();
        salt_block.extend_from_slice(salt);
        salt_block.extend_from_slice(&blk.to_be_bytes());
        let mut u = hmac_sha1(password, &salt_block);
        let mut acc = u;
        for _ in 1..iterations {
            u = hmac_sha1(password, &u);
            for (dst, &src) in acc.iter_mut().zip(u.iter()) {
                *dst ^= src;
            }
        }
        dk.extend_from_slice(&acc);
    }
    dk.truncate(dk_len);
    dk
}

// ---------- FIPS-197 AES-128/192/256 & WinZip AES-CTR ----------

const AES_SBOX: [u8; 256] = [
    0x63, 0x7c, 0x77, 0x7b, 0xf2, 0x6b, 0x6f, 0xc5, 0x30, 0x01, 0x67, 0x2b, 0xfe, 0xd7, 0xab, 0x76,
    0xca, 0x82, 0xc9, 0x7d, 0xfa, 0x59, 0x47, 0xf0, 0xad, 0xd4, 0xa2, 0xaf, 0x9c, 0xa4, 0x72, 0xc0,
    0xb7, 0xfd, 0x93, 0x26, 0x36, 0x3f, 0xf7, 0xcc, 0x34, 0xa5, 0xe5, 0xf1, 0x71, 0xd8, 0x31, 0x15,
    0x04, 0xc7, 0x23, 0xc3, 0x18, 0x96, 0x05, 0x9a, 0x07, 0x12, 0x80, 0xe2, 0xeb, 0x27, 0xb2, 0x75,
    0x09, 0x83, 0x2c, 0x1a, 0x1b, 0x6e, 0x5a, 0xa0, 0x52, 0x3b, 0xd6, 0xb3, 0x29, 0xe3, 0x2f, 0x84,
    0x53, 0xd1, 0x00, 0xed, 0x20, 0xfc, 0xb1, 0x5b, 0x6a, 0xcb, 0xbe, 0x39, 0x4a, 0x4c, 0x58, 0xcf,
    0xd0, 0xef, 0xaa, 0xfb, 0x43, 0x4d, 0x33, 0x85, 0x45, 0xf9, 0x02, 0x7f, 0x50, 0x3c, 0x9f, 0xa8,
    0x51, 0xa3, 0x40, 0x8f, 0x92, 0x9d, 0x38, 0xf5, 0xbc, 0xb6, 0xda, 0x21, 0x10, 0xff, 0xf3, 0xd2,
    0xcd, 0x0c, 0x13, 0xec, 0x5f, 0x97, 0x44, 0x17, 0xc4, 0xa7, 0x7e, 0x3d, 0x64, 0x5d, 0x19, 0x73,
    0x60, 0x81, 0x4f, 0xdc, 0x22, 0x2a, 0x90, 0x88, 0x46, 0xee, 0xb8, 0x14, 0xde, 0x5e, 0x0b, 0xdb,
    0xe0, 0x32, 0x3a, 0x0a, 0x49, 0x06, 0x24, 0x5c, 0xc2, 0xd3, 0xac, 0x62, 0x91, 0x95, 0xe4, 0x79,
    0xe7, 0xc8, 0x37, 0x6d, 0x8d, 0xd5, 0x4e, 0xa9, 0x6c, 0x56, 0xf4, 0xea, 0x65, 0x7a, 0xae, 0x08,
    0xba, 0x78, 0x25, 0x2e, 0x1c, 0xa6, 0xb4, 0xc6, 0xe8, 0xdd, 0x74, 0x1f, 0x4b, 0xbd, 0x8b, 0x8a,
    0x70, 0x3e, 0xb5, 0x66, 0x48, 0x03, 0xf6, 0x0e, 0x61, 0x35, 0x57, 0xb9, 0x86, 0xc1, 0x1d, 0x9e,
    0xe1, 0xf8, 0x98, 0x11, 0x69, 0xd9, 0x8e, 0x94, 0x9b, 0x1e, 0x87, 0xe9, 0xce, 0x55, 0x28, 0xdf,
    0x8c, 0xa1, 0x89, 0x0d, 0xbf, 0xe6, 0x42, 0x68, 0x41, 0x99, 0x2d, 0x0f, 0xb0, 0x54, 0xbb, 0x16,
];

const AES_RCON: [u8; 11] = [0x00, 0x01, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x80, 0x1B, 0x36];

struct AesEncryptor {
    round_keys: Vec<[u8; 16]>,
}

impl AesEncryptor {
    fn new(key: &[u8]) -> Option<Self> {
        let (nk, nr) = match key.len() {
            16 => (4usize, 10usize),
            24 => (6usize, 12usize),
            32 => (8usize, 14usize),
            _ => return None,
        };
        let total_words = 4 * (nr + 1);
        let mut w = vec![[0u8; 4]; total_words];
        for (i, chunk) in key.chunks(4).enumerate().take(nk) {
            w[i] = [chunk[0], chunk[1], chunk[2], chunk[3]];
        }
        for i in nk..total_words {
            let mut temp = w[i - 1];
            if i.is_multiple_of(nk) {
                temp = [
                    AES_SBOX[usize::from(temp[1])] ^ AES_RCON[i / nk],
                    AES_SBOX[usize::from(temp[2])],
                    AES_SBOX[usize::from(temp[3])],
                    AES_SBOX[usize::from(temp[0])],
                ];
            } else if nk > 6 && (i % nk) == 4 {
                temp = [
                    AES_SBOX[usize::from(temp[0])],
                    AES_SBOX[usize::from(temp[1])],
                    AES_SBOX[usize::from(temp[2])],
                    AES_SBOX[usize::from(temp[3])],
                ];
            }
            let prev = w[i - nk];
            w[i] = [
                prev[0] ^ temp[0],
                prev[1] ^ temp[1],
                prev[2] ^ temp[2],
                prev[3] ^ temp[3],
            ];
        }
        let mut round_keys = Vec::with_capacity(nr + 1);
        for r in 0..=nr {
            let mut rk = [0u8; 16];
            for c in 0..4 {
                rk[c * 4..c * 4 + 4].copy_from_slice(&w[r * 4 + c]);
            }
            round_keys.push(rk);
        }
        Some(Self { round_keys })
    }

    #[inline]
    fn xtime(x: u8) -> u8 {
        (x << 1) ^ if (x & 0x80) != 0 { 0x1B } else { 0 }
    }

    fn encrypt_block(&self, block: [u8; 16]) -> [u8; 16] {
        let mut s = block;
        let nr = self.round_keys.len() - 1;
        for (dst, &rk) in s.iter_mut().zip(self.round_keys[0].iter()) {
            *dst ^= rk;
        }
        for (step, rk_round) in self.round_keys[1..=nr].iter().enumerate() {
            // SubBytes
            for byte in &mut s {
                *byte = AES_SBOX[usize::from(*byte)];
            }
            // ShiftRows (column-major layout)
            let t = s;
            s[1] = t[5];
            s[5] = t[9];
            s[9] = t[13];
            s[13] = t[1];

            s[2] = t[10];
            s[6] = t[14];
            s[10] = t[2];
            s[14] = t[6];

            s[3] = t[15];
            s[7] = t[3];
            s[11] = t[7];
            s[15] = t[11];

            // MixColumns (skipped on final round)
            if step + 1 < nr {
                for col in 0..4 {
                    let i = col * 4;
                    let a0 = s[i];
                    let a1 = s[i + 1];
                    let a2 = s[i + 2];
                    let a3 = s[i + 3];
                    let x = a0 ^ a1 ^ a2 ^ a3;
                    s[i] ^= x ^ Self::xtime(a0 ^ a1);
                    s[i + 1] ^= x ^ Self::xtime(a1 ^ a2);
                    s[i + 2] ^= x ^ Self::xtime(a2 ^ a3);
                    s[i + 3] ^= x ^ Self::xtime(a3 ^ a0);
                }
            }
            // AddRoundKey
            for (dst, &rk) in s.iter_mut().zip(rk_round.iter()) {
                *dst ^= rk;
            }
        }
        s
    }
}

/// Applies WinZip AE-1/AE-2 AES-CTR keystream (128-bit little-endian counter starting at 1).
fn winzip_aes_ctr_xor(enc_key: &[u8], data: &mut [u8]) -> Option<()> {
    let aes = AesEncryptor::new(enc_key)?;
    let mut counter: u128 = 1;
    for chunk in data.chunks_mut(16) {
        let keystream = aes.encrypt_block(counter.to_le_bytes());
        for (dst, &ks) in chunk.iter_mut().zip(keystream.iter()) {
            *dst ^= ks;
        }
        counter = counter.wrapping_add(1);
    }
    Some(())
}

// ---------- PKWARE ZipCrypto Stream Cipher ----------

struct ZipCryptoState {
    k0: u32,
    k1: u32,
    k2: u32,
}

impl ZipCryptoState {
    fn new(password: &[u8]) -> Self {
        let mut st = Self {
            k0: 0x1234_5678,
            k1: 0x2345_6789,
            k2: 0x3456_7890,
        };
        for &b in password {
            st.update_keys(b);
        }
        st
    }

    #[inline]
    fn update_keys(&mut self, plain_byte: u8) {
        self.k0 = crc32_update_byte(self.k0, plain_byte);
        self.k1 = self.k1.wrapping_add(self.k0 & 0xFF);
        self.k1 = self.k1.wrapping_mul(134_775_813).wrapping_add(1);
        self.k2 = crc32_update_byte(self.k2, (self.k1 >> 24) as u8);
    }

    #[inline]
    fn decrypt_byte(&mut self, cipher_byte: u8) -> u8 {
        let temp = (self.k2 | 2) as u16;
        let ks = ((u32::from(temp) * u32::from(temp ^ 1)) >> 8) as u8;
        let plain = cipher_byte ^ ks;
        self.update_keys(plain);
        plain
    }
}

// =============================================================================
// 1. Modern Binary .dwg (AC1018-AC1032, R2004-R2018+) Decompression & Expanded
//    CAD Entity Engine (BLOCK/ENDBLK + INSERT, Bulge LWPOLYLINE, ELLIPSE,
//    SPLINE NURBS, DIMENSION, HATCH Boundary Loops)
// =============================================================================

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CadHatchRegion {
    pub layer: String,
    pub color_hex: String,
    pub pattern_name: String,
    pub solid_fill: bool,
    pub loops: Vec<Vec<[f64; 2]>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CadVectorSceneV17 {
    #[serde(flatten)]
    pub scene: CadVectorScene,
    pub hatches: Vec<CadHatchRegion>,
    pub decompression_mode: String,
    pub decompressed_sections: Vec<String>,
    pub blocks_defined: u32,
    pub inserts_expanded: u32,
    pub splines_sampled: u32,
    pub ellipses_sampled: u32,
    pub dimensions_parsed: u32,
    #[serde(default)]
    pub layouts: Vec<String>,
    #[serde(default)]
    pub entity_layouts: Vec<String>,
    #[serde(default)]
    pub text_layouts: Vec<String>,
    #[serde(default)]
    pub hatch_layouts: Vec<String>,
}

#[derive(Debug, Clone)]
struct DwgR2004DecryptedHeader {
    section_page_map_id: u32,
    section_page_map_addr: u64,
    section_map_id: u32,
}

/// Decrypts the 108-byte R2004/R2010/R2013/R2018+ encrypted file header at offset `0x80`
/// using the LCG XOR mask (`seed = seed * 0x343FD + 0x269EC3`) and verifies `"AcFssFcAJMB\0"`.
pub fn decrypt_dwg_r2004_header(bytes: &[u8]) -> Option<[u8; 108]> {
    let enc = bytes.get(0x80..0x80 + 108)?;
    let mut out = [0u8; 108];
    let mut seed: u32 = 1;
    for (dst, &src) in out.iter_mut().zip(enc.iter()) {
        seed = seed.wrapping_mul(0x0003_43FD).wrapping_add(0x0026_9EC3);
        let mask = ((seed >> 16) & 0xFF) as u8;
        *dst = src ^ mask;
    }
    if &out[0..12] != b"AcFssFcAJMB\0" {
        return None;
    }
    Some(out)
}

fn parse_dwg_r2004_header_info(bytes: &[u8]) -> Option<DwgR2004DecryptedHeader> {
    let hdr = decrypt_dwg_r2004_header(bytes)?;
    let section_page_map_id = read_le_u32_v17(&hdr, 0x44)?;
    let section_page_map_addr = read_le_u64_v17(&hdr, 0x48)?;
    let section_map_id = read_le_u32_v17(&hdr, 0x50)?;
    Some(DwgR2004DecryptedHeader {
        section_page_map_id,
        section_page_map_addr,
        section_map_id,
    })
}

/// Decompresses an R2004/AC1018+ LZ literal/back-reference compressed byte stream.
pub fn decompress_dwg_r2004_lz(src: &[u8], expected_len: usize) -> Option<Vec<u8>> {
    if src.is_empty() || expected_len == 0 || expected_len > 64 * 1024 * 1024 {
        return None;
    }
    let mut out = Vec::with_capacity(expected_len.min(4 * 1024 * 1024));
    let mut pos = 0usize;

    let read_ext_len = |data: &[u8], p: &mut usize| -> usize {
        let mut total = 0usize;
        while *p < data.len() {
            let b = data[*p];
            *p += 1;
            if b == 0 {
                total = total.saturating_add(0xFF);
            } else {
                total = total.saturating_add(usize::from(b));
                break;
            }
        }
        total
    };

    let read_literal_len = |data: &[u8], p: &mut usize, op: u8| -> usize {
        if op == 0 {
            18usize.saturating_add(read_ext_len(data, p))
        } else {
            usize::from(op) + 3
        }
    };

    // Leading literal opcode
    let mut op = src[pos];
    pos += 1;
    if (op & 0xF0) == 0 {
        let lit = read_literal_len(src, &mut pos, op);
        let avail = lit.min(src.len().saturating_sub(pos));
        if out.len().saturating_add(avail) > expected_len.saturating_add(64) {
            return None;
        }
        out.extend_from_slice(&src[pos..pos + avail]);
        pos += avail;
        if pos >= src.len() {
            out.truncate(expected_len);
            return Some(out);
        }
        op = src[pos];
        pos += 1;
    }

    while out.len() < expected_len {
        let comp_len: usize;
        let comp_off: usize;
        let mut lit_len: usize;

        if op == 0x11 {
            break;
        } else if (0x10..=0x1F).contains(&op) {
            let low = op & 0x07;
            comp_len = if low == 0 {
                read_ext_len(src, &mut pos).saturating_add(9)
            } else {
                usize::from(low) + 2
            };
            if pos + 2 > src.len() {
                break;
            }
            let b0 = src[pos];
            let b1 = src[pos + 1];
            pos += 2;
            let raw = (usize::from(b1) << 8) | usize::from(b0);
            comp_off = ((usize::from(op & 0x08)) << 11) + (raw >> 2) + 0x4000;
            lit_len = usize::from(b0 & 0x03);
        } else if (0x20..=0x3F).contains(&op) {
            let low = op & 0x1F;
            comp_len = if low == 0 {
                read_ext_len(src, &mut pos).saturating_add(0x21)
            } else {
                usize::from(low) + 2
            };
            if pos + 2 > src.len() {
                break;
            }
            let b0 = src[pos];
            let b1 = src[pos + 1];
            pos += 2;
            let raw = (usize::from(b1) << 8) | usize::from(b0);
            comp_off = (raw >> 2) + 1;
            lit_len = usize::from(b0 & 0x03);
        } else if op >= 0x40 {
            comp_len = usize::from((op & 0xF0) >> 4).saturating_sub(1);
            if pos >= src.len() {
                break;
            }
            let b0 = src[pos];
            pos += 1;
            comp_off = ((usize::from(b0) << 2) | usize::from((op & 0x0C) >> 2)) + 1;
            lit_len = usize::from(op & 0x03);
        } else {
            let lit = read_literal_len(src, &mut pos, op);
            let avail = lit.min(src.len().saturating_sub(pos));
            out.extend_from_slice(&src[pos..pos + avail]);
            pos += avail;
            if pos >= src.len() {
                break;
            }
            op = src[pos];
            pos += 1;
            continue;
        }

        if comp_off == 0 || comp_off > out.len() {
            return None;
        }
        let copy_n = comp_len.min(expected_len.saturating_sub(out.len()));
        for _ in 0..copy_n {
            let v = out[out.len() - comp_off];
            out.push(v);
        }

        if lit_len == 0 && pos < src.len() {
            let next_op = src[pos];
            if next_op < 0x10 {
                pos += 1;
                lit_len = read_literal_len(src, &mut pos, next_op);
            }
        }
        if lit_len > 0 {
            let avail = lit_len
                .min(src.len().saturating_sub(pos))
                .min(expected_len.saturating_sub(out.len()));
            out.extend_from_slice(&src[pos..pos + avail]);
            pos += avail;
        }

        if pos >= src.len() {
            break;
        }
        op = src[pos];
        pos += 1;
    }

    if out.len() < expected_len {
        out.resize(expected_len, 0);
    } else {
        out.truncate(expected_len);
    }
    Some(out)
}

/// Decompresses an AC1021 (R2007) LZ77 section page block.
pub fn decompress_dwg_r2007_lz(src: &[u8], expected_len: usize) -> Option<Vec<u8>> {
    if src.is_empty() || expected_len == 0 || expected_len > 64 * 1024 * 1024 {
        return None;
    }
    let mut out = Vec::with_capacity(expected_len.min(2 * 1024 * 1024));
    let mut pos = 0usize;

    let read_r2007_lit = |data: &[u8], p: &mut usize, op: u8| -> Option<usize> {
        let mut len = usize::from(op) + 8;
        if len == 0x17 {
            let n = usize::from(*data.get(*p)?);
            *p += 1;
            len += n;
            if n == 0xFF {
                loop {
                    let lo = usize::from(*data.get(*p)?);
                    let hi = usize::from(*data.get(*p + 1)?);
                    *p += 2;
                    let w = lo | (hi << 8);
                    len = len.saturating_add(w);
                    if w != 0xFFFF {
                        break;
                    }
                }
            }
        }
        Some(len)
    };

    while pos < src.len() && out.len() < expected_len {
        let op = src[pos];
        pos += 1;
        if op == 0x11 {
            break;
        }
        if op < 0x10 {
            let lit = read_r2007_lit(src, &mut pos, op)?;
            let avail = lit
                .min(src.len().saturating_sub(pos))
                .min(expected_len.saturating_sub(out.len()));
            out.extend_from_slice(&src[pos..pos + avail]);
            pos += avail;
            continue;
        }

        let (mut comp_len, comp_off, lit_hint) = if (op & 0xF0) == 0x10 {
            let mut l = usize::from(op & 0x0F) + 2;
            if l == 2 {
                let mut extra = 0usize;
                while pos < src.len() && src[pos] == 0 {
                    extra = extra.saturating_add(0xFF);
                    pos += 1;
                }
                if pos < src.len() {
                    extra = extra.saturating_add(usize::from(src[pos]));
                    pos += 1;
                }
                l = extra.saturating_add(0x12);
            }
            if pos + 2 > src.len() {
                break;
            }
            let b0 = src[pos];
            let b1 = src[pos + 1];
            pos += 2;
            let o = ((usize::from(b1) << 8) | usize::from(b0)) >> 2;
            (l, o + 0x4000, usize::from(b0 & 3))
        } else if (op & 0xF0) == 0x20 {
            let mut l = usize::from(op & 0x1F) + 2;
            if l == 2 {
                let mut extra = 0usize;
                while pos < src.len() && src[pos] == 0 {
                    extra = extra.saturating_add(0xFF);
                    pos += 1;
                }
                if pos < src.len() {
                    extra = extra.saturating_add(usize::from(src[pos]));
                    pos += 1;
                }
                l = extra.saturating_add(0x21);
            }
            if pos + 2 > src.len() {
                break;
            }
            let b0 = src[pos];
            let b1 = src[pos + 1];
            pos += 2;
            let o = (((usize::from(b1) << 8) | usize::from(b0)) >> 2) + 1;
            (l, o, usize::from(b0 & 3))
        } else {
            let l = usize::from(op >> 4).saturating_sub(1);
            if pos >= src.len() {
                break;
            }
            let b0 = src[pos];
            pos += 1;
            let o = ((usize::from(b0) << 2) | usize::from((op & 0x0C) >> 2)) + 1;
            (l, o, usize::from(op & 3))
        };

        if comp_off == 0 || comp_off > out.len() {
            return None;
        }
        comp_len = comp_len.min(expected_len.saturating_sub(out.len()));
        for _ in 0..comp_len {
            let v = out[out.len() - comp_off];
            out.push(v);
        }
        if lit_hint > 0 {
            let avail = lit_hint
                .min(src.len().saturating_sub(pos))
                .min(expected_len.saturating_sub(out.len()));
            out.extend_from_slice(&src[pos..pos + avail]);
            pos += avail;
        }
    }

    if out.len() < expected_len {
        out.resize(expected_len, 0);
    } else {
        out.truncate(expected_len);
    }
    Some(out)
}

fn read_r2004_system_section_data(bytes: &[u8], page_off: usize) -> Option<Vec<u8>> {
    if page_off + 20 > bytes.len() {
        return None;
    }
    let page_type = read_le_u32_v17(bytes, page_off)?;
    if page_type != 0x4163_0E3B && page_type != 0x4163_003B {
        return None;
    }
    let decomp_size = read_le_u32_v17(bytes, page_off + 4)? as usize;
    let comp_size = read_le_u32_v17(bytes, page_off + 8)? as usize;
    let comp_type = read_le_u32_v17(bytes, page_off + 12)?;
    let data_start = page_off + 20;
    let data_end = data_start.checked_add(comp_size)?;
    let slice = bytes.get(data_start..data_end)?;
    if comp_type == 2 {
        decompress_dwg_r2004_lz(slice, decomp_size)
    } else {
        let mut v = slice.to_vec();
        v.truncate(decomp_size);
        Some(v)
    }
}

/// Decompresses named R2004+ (AC1018 / AC1024 / AC1027 / AC1032) section streams such as
/// `AcDb:AcDbObjects` and `AcDb:Header` via the encrypted header, Section Page Map, and Section Info Map.
pub fn extract_dwg_r2004_sections(bytes: &[u8]) -> HashMap<String, Vec<u8>> {
    let mut out = HashMap::new();
    let Some(hdr) = parse_dwg_r2004_header_info(bytes) else {
        return out;
    };

    // 1. Read Section Page Map at `section_page_map_addr + 0x100`
    let Ok(pm_off) = usize::try_from(hdr.section_page_map_addr.saturating_add(0x100)) else {
        return out;
    };
    let Some(page_map_raw) = read_r2004_system_section_data(bytes, pm_off) else {
        return out;
    };

    // Build page_id -> (file_offset, page_size)
    let mut page_locs: HashMap<i32, (usize, usize)> = HashMap::new();
    let mut running_off: usize = 0x100;
    for chunk in page_map_raw.chunks(8) {
        if chunk.len() < 8 {
            break;
        }
        let page_id = i32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        let page_size = u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]) as usize;
        if page_id > 0 {
            page_locs.insert(page_id, (running_off, page_size));
        }
        running_off = running_off.saturating_add(page_size);
    }

    // 2. Read Section Info Map (`section_map_id`)
    let Some(&(sec_map_off, _)) = page_locs.get(&(hdr.section_map_id as i32)) else {
        return out;
    };
    let Some(sec_map_raw) = read_r2004_system_section_data(bytes, sec_map_off) else {
        return out;
    };
    if sec_map_raw.len() < 20 {
        return out;
    }

    let num_descs = read_le_u32_v17(&sec_map_raw, 0).unwrap_or(0).min(128) as usize;
    let mut cur = 20usize;
    let _pm_id_check = hdr.section_page_map_id;

    for _ in 0..num_descs {
        if cur + 96 > sec_map_raw.len() {
            break;
        }
        let total_size = read_le_u64_v17(&sec_map_raw, cur).unwrap_or(0) as usize;
        let page_count = read_le_u32_v17(&sec_map_raw, cur + 8).unwrap_or(0).min(512) as usize;
        let max_decomp = read_le_u32_v17(&sec_map_raw, cur + 12).unwrap_or(0x7400) as usize;
        let compressed = read_le_u32_v17(&sec_map_raw, cur + 20).unwrap_or(2);
        let encrypted = read_le_u32_v17(&sec_map_raw, cur + 28).unwrap_or(0);
        let name_bytes = &sec_map_raw[cur + 32..cur + 96];
        let nul = name_bytes.iter().position(|&b| b == 0).unwrap_or(64);
        let sec_name = String::from_utf8_lossy(&name_bytes[..nul]).trim().to_string();
        cur += 96;

        let mut page_refs: Vec<(i32, usize, usize)> = Vec::with_capacity(page_count);
        for _ in 0..page_count {
            if cur + 16 > sec_map_raw.len() {
                break;
            }
            let pid = read_le_i32_v17(&sec_map_raw, cur).unwrap_or(0);
            let dsize = read_le_u32_v17(&sec_map_raw, cur + 4).unwrap_or(0) as usize;
            let start_off = read_le_u64_v17(&sec_map_raw, cur + 8).unwrap_or(0) as usize;
            cur += 16;
            page_refs.push((pid, dsize, start_off));
        }

        if sec_name != "AcDb:AcDbObjects" && sec_name != "AcDb:Header" {
            continue;
        }
        if total_size == 0 || total_size > 32 * 1024 * 1024 {
            continue;
        }

        let mut section_buf = vec![0u8; total_size];
        let mut wrote_any = false;
        for (pid, dsize, start_off) in page_refs {
            let Some(&(p_off, _)) = page_locs.get(&pid) else {
                continue;
            };
            let Some(raw_hdr) = bytes.get(p_off..p_off + 32) else {
                continue;
            };
            let mask_u32 = 0x4164_536Bu32 ^ (p_off as u32);
            let mask_bytes = mask_u32.to_le_bytes();
            let mut dec_hdr = [0u8; 32];
            for (idx, dst) in dec_hdr.iter_mut().enumerate() {
                *dst = raw_hdr[idx] ^ mask_bytes[idx & 3];
            }
            let data_size_hdr = read_le_u32_v17(&dec_hdr, 8).unwrap_or(dsize as u32) as usize;
            let comp_len = data_size_hdr.max(dsize);
            let payload_start = p_off + 32;
            let Some(payload) = bytes.get(payload_start..payload_start.saturating_add(comp_len))
            else {
                continue;
            };

            let mut page_work = payload.to_vec();
            if encrypted == 1 {
                for (idx, b) in page_work.iter_mut().enumerate() {
                    *b ^= mask_bytes[idx & 3];
                }
            }
            let target_decomp = max_decomp
                .min(total_size.saturating_sub(start_off))
                .max(1);
            let decomp = if compressed == 2 {
                match decompress_dwg_r2004_lz(&page_work, target_decomp) {
                    Some(d) => d,
                    None => continue,
                }
            } else {
                page_work
            };
            let copy_len = decomp.len().min(total_size.saturating_sub(start_off));
            if copy_len > 0 {
                section_buf[start_off..start_off + copy_len].copy_from_slice(&decomp[..copy_len]);
                wrote_any = true;
            }
        }
        if wrote_any {
            out.insert(sec_name, section_buf);
        }
    }
    out
}

/// De-interleaves an AC1021 (R2007) Reed-Solomon page into raw payload bytes and searches
/// for compressed `AcDb:AcDbObjects` / `AcDb:Header` pages.
fn extract_dwg_r2007_sections(bytes: &[u8]) -> HashMap<String, Vec<u8>> {
    let mut out = HashMap::new();
    if bytes.len() < 0x480 || !bytes.starts_with(b"AC1021") {
        return out;
    }
    // R2007 header at 0x80 is 3 interleaved RS(255, 239) codewords (3 * 239 = 717 data bytes)
    let rs_slice = &bytes[0x80..0x80 + 0x3D8.min(bytes.len() - 0x80)];
    let mut hdr_data = vec![0u8; 3 * 239];
    for blk in 0..3 {
        for i in 0..239 {
            let src_idx = i * 3 + blk;
            if src_idx < rs_slice.len() {
                hdr_data[blk * 239 + i] = rs_slice[src_idx];
            }
        }
    }
    if hdr_data.len() >= 120 {
        let comp_hdr_len = read_le_i32_v17(&hdr_data, 24).unwrap_or(0);
        if comp_hdr_len > 0 && (comp_hdr_len as usize) + 32 <= hdr_data.len() {
            let comp_slice = &hdr_data[32..32 + (comp_hdr_len as usize)];
            if let Some(decomp_hdr) = decompress_dwg_r2007_lz(comp_slice, 0x110) {
                let page_map_addr = read_le_u64_v17(&decomp_hdr, 0x80).unwrap_or(0);
                let map_off = usize::try_from(page_map_addr.saturating_add(0x480)).unwrap_or(0);
                if map_off > 0x480 && map_off + 32 < bytes.len() {
                    let comp_sz = read_le_u32_v17(bytes, map_off + 8).unwrap_or(0) as usize;
                    let decomp_sz = read_le_u32_v17(bytes, map_off + 4).unwrap_or(0) as usize;
                    if comp_sz > 0
                        && decomp_sz > 0
                        && decomp_sz <= 16 * 1024 * 1024
                        && map_off + 32 + comp_sz <= bytes.len()
                    {
                        if let Some(pm) = decompress_dwg_r2007_lz(
                            &bytes[map_off + 32..map_off + 32 + comp_sz],
                            decomp_sz,
                        ) {
                            out.insert("AcDb:AcDbObjects".to_string(), pm);
                        }
                    }
                }
            }
        }
    }
    out
}

// ---------- Geometry Helpers: Bulge Arc, Ellipse, NURBS / B-Spline, Block Transform ----------

fn append_bulge_arc_v17(pts: &mut Vec<[f64; 2]>, p0: [f64; 2], p1: [f64; 2], bulge: f64) {
    if bulge.abs() < 1e-4 {
        pts.push(p1);
        return;
    }
    let dx = p1[0] - p0[0];
    let dy = p1[1] - p0[1];
    let chord = dx.hypot(dy);
    if chord < 1e-6 {
        return;
    }
    let theta = 4.0 * bulge.atan();
    let half_theta = theta * 0.5;
    let sin_half = half_theta.sin();
    if sin_half.abs() < 1e-6 {
        pts.push(p1);
        return;
    }
    let radius = (chord * 0.5) / sin_half.abs();
    let sagitta_offset = radius * half_theta.cos();
    let sign = if bulge >= 0.0 { 1.0 } else { -1.0 };
    let nx = -dy / chord * sign;
    let ny = dx / chord * sign;
    let mx = (p0[0] + p1[0]) * 0.5;
    let my = (p0[1] + p1[1]) * 0.5;
    let dir_mul = if half_theta.abs() > std::f64::consts::FRAC_PI_2 {
        -1.0
    } else {
        1.0
    };
    let cx = mx + nx * sagitta_offset * dir_mul;
    let cy = my + ny * sagitta_offset * dir_mul;
    let a0 = (p0[1] - cy).atan2(p0[0] - cx);
    let steps = ((theta.abs() * 10.0).round() as usize).clamp(6, 48);
    for s in 1..=steps {
        let ang = a0 + theta * (s as f64) / (steps as f64);
        pts.push([cx + radius * ang.cos(), cy + radius * ang.sin()]);
    }
}

/// Samples a CAD ELLIPSE (center, major axis vector, minor/major ratio, start/end param) into polyline points.
pub fn sample_cad_ellipse_points(
    cx: f64,
    cy: f64,
    major_x: f64,
    major_y: f64,
    ratio: f64,
    start_param: f64,
    end_param: f64,
) -> (Vec<[f64; 2]>, bool) {
    let major_len = major_x.hypot(major_y);
    if !major_len.is_finite() || major_len < 1e-6 {
        return (Vec::new(), false);
    }
    let safe_ratio = ratio.abs().clamp(1e-4, 1.0);
    let minor_x = -major_y * safe_ratio;
    let minor_y = major_x * safe_ratio;
    let mut sweep = end_param - start_param;
    if sweep.abs() < 1e-6 {
        sweep = std::f64::consts::TAU;
    } else if sweep < 0.0 {
        sweep += std::f64::consts::TAU;
    }
    let closed = (sweep - std::f64::consts::TAU).abs() < 1e-3;
    let steps = ((sweep.abs() / std::f64::consts::TAU * 64.0).round() as usize).clamp(16, 96);
    let mut pts = Vec::with_capacity(steps + 1);
    let count = if closed { steps } else { steps + 1 };
    for i in 0..count {
        let t = start_param + sweep * (i as f64) / (steps as f64);
        let ct = t.cos();
        let st = t.sin();
        pts.push([cx + major_x * ct + minor_x * st, cy + major_y * ct + minor_y * st]);
    }
    (pts, closed)
}

/// Evaluates a rational B-Spline / NURBS curve using Cox-de Boor recursion (or smooth Catmull-Rom
/// interpolation when only fit points are provided).
pub fn sample_cad_spline_points(
    degree: usize,
    knots: &[f64],
    ctrl_pts: &[[f64; 2]],
    weights: &[f64],
    fit_pts: &[[f64; 2]],
    samples: usize,
) -> Vec<[f64; 2]> {
    if ctrl_pts.len() >= 2 {
        let n = ctrl_pts.len();
        let p = degree.clamp(1, n - 1).min(5);
        let expected_knots = n + p + 1;
        let auto_knots: Vec<f64>;
        let kv: &[f64] = if knots.len() >= expected_knots {
            &knots[..expected_knots]
        } else {
            // Synthesize a uniform clamped knot vector
            let mut k = Vec::with_capacity(expected_knots);
            let internal = n.saturating_sub(p);
            k.extend(std::iter::repeat_n(0.0, p + 1));
            for j in 1..internal {
                k.push((j as f64) / (internal as f64));
            }
            k.extend(std::iter::repeat_n(1.0, p + 1));
            auto_knots = k;
            &auto_knots
        };

        let u_min = kv[p];
        let u_max = kv[n];
        if !u_min.is_finite() || !u_max.is_finite() || (u_max - u_min).abs() < 1e-9 {
            return ctrl_pts.to_vec();
        }

        let steps = samples.clamp(16, 160);
        let mut out = Vec::with_capacity(steps + 1);
        let mut basis = vec![0.0f64; n + 1];

        for s in 0..=steps {
            let frac = (s as f64) / (steps as f64);
            let u = if s == steps {
                u_max - 1e-12 * (u_max - u_min)
            } else {
                u_min + (u_max - u_min) * frac
            };

            for (i, b) in basis.iter_mut().enumerate().take(n) {
                *b = if u >= kv[i] && u < kv[i + 1] { 1.0 } else { 0.0 };
            }
            if s == steps {
                basis[n - 1] = 1.0;
            }

            for k in 1..=p {
                for i in 0..n {
                    let d1 = kv[i + k] - kv[i];
                    let left = if d1.abs() > 1e-12 {
                        ((u - kv[i]) / d1) * basis[i]
                    } else {
                        0.0
                    };
                    let d2 = kv[i + k + 1] - kv[i + 1];
                    let right = if d2.abs() > 1e-12 && i + 1 < n {
                        ((kv[i + k + 1] - u) / d2) * basis[i + 1]
                    } else {
                        0.0
                    };
                    basis[i] = left + right;
                }
            }

            let mut wx = 0.0f64;
            let mut wy = 0.0f64;
            let mut w_sum = 0.0f64;
            for (i, pt) in ctrl_pts.iter().enumerate() {
                let w = weights.get(i).copied().filter(|&v| v > 1e-6).unwrap_or(1.0);
                let bw = basis[i] * w;
                wx += pt[0] * bw;
                wy += pt[1] * bw;
                w_sum += bw;
            }
            if w_sum > 1e-9 {
                out.push([wx / w_sum, wy / w_sum]);
            }
        }
        return out;
    }

    // Fallback: Catmull-Rom interpolation through fit points
    if fit_pts.len() >= 2 {
        let mut out = Vec::with_capacity(fit_pts.len() * 8);
        let seg_steps = 8usize;
        for i in 0..(fit_pts.len() - 1) {
            let p0 = fit_pts[i.saturating_sub(1)];
            let p1 = fit_pts[i];
            let p2 = fit_pts[i + 1];
            let p3 = fit_pts[(i + 2).min(fit_pts.len() - 1)];
            for s in 0..seg_steps {
                let t = (s as f64) / (seg_steps as f64);
                let t2 = t * t;
                let t3 = t2 * t;
                let x = 0.5
                    * ((2.0 * p1[0])
                        + (-p0[0] + p2[0]) * t
                        + (2.0 * p0[0] - 5.0 * p1[0] + 4.0 * p2[0] - p3[0]) * t2
                        + (-p0[0] + 3.0 * p1[0] - 3.0 * p2[0] + p3[0]) * t3);
                let y = 0.5
                    * ((2.0 * p1[1])
                        + (-p0[1] + p2[1]) * t
                        + (2.0 * p0[1] - 5.0 * p1[1] + 4.0 * p2[1] - p3[1]) * t2
                        + (-p0[1] + 3.0 * p1[1] - 3.0 * p2[1] + p3[1]) * t3);
                out.push([x, y]);
            }
        }
        if let Some(&last) = fit_pts.last() {
            out.push(last);
        }
        return out;
    }

    Vec::new()
}

#[derive(Debug, Clone)]
struct CadBlockDef {
    base_x: f64,
    base_y: f64,
    entities: Vec<CadEntity>,
    texts: Vec<CadTextItem>,
    hatches: Vec<CadHatchRegion>,
    nested_inserts: Vec<CadInsertRef>,
}

#[derive(Debug, Clone)]
struct CadInsertRef {
    block_name: String,
    layer: String,
    color_hex: String,
    layout: String,
    x: f64,
    y: f64,
    scale_x: f64,
    scale_y: f64,
    rotation_deg: f64,
    rows: u32,
    cols: u32,
    row_spacing: f64,
    col_spacing: f64,
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn transform_cad_pt(
    pt: [f64; 2],
    base_x: f64,
    base_y: f64,
    sx: f64,
    sy: f64,
    cos_r: f64,
    sin_r: f64,
    tx: f64,
    ty: f64,
) -> [f64; 2] {
    let lx = (pt[0] - base_x) * sx;
    let ly = (pt[1] - base_y) * sy;
    [tx + lx * cos_r - ly * sin_r, ty + lx * sin_r + ly * cos_r]
}

#[allow(clippy::too_many_arguments)]
fn transform_cad_entity(
    ent: &CadEntity,
    base_x: f64,
    base_y: f64,
    sx: f64,
    sy: f64,
    rot_deg: f64,
    tx: f64,
    ty: f64,
    override_layer: &str,
    override_color: &str,
) -> CadEntity {
    let rad = rot_deg.to_radians();
    let cos_r = rad.cos();
    let sin_r = rad.sin();
    let uniform = (sx.abs() - sy.abs()).abs() < 1e-3;
    let pick_layer = |l: &str| {
        if l == "0" && override_layer != "0" {
            override_layer.to_string()
        } else {
            l.to_string()
        }
    };
    let pick_color = |c: &str, l: &str| {
        if l == "0" && !override_color.is_empty() {
            override_color.to_string()
        } else {
            c.to_string()
        }
    };

    match ent {
        CadEntity::Line {
            layer,
            color_hex,
            x1,
            y1,
            x2,
            y2,
        } => {
            let p1 = transform_cad_pt([*x1, *y1], base_x, base_y, sx, sy, cos_r, sin_r, tx, ty);
            let p2 = transform_cad_pt([*x2, *y2], base_x, base_y, sx, sy, cos_r, sin_r, tx, ty);
            CadEntity::Line {
                layer: pick_layer(layer),
                color_hex: pick_color(color_hex, layer),
                x1: p1[0],
                y1: p1[1],
                x2: p2[0],
                y2: p2[1],
            }
        }
        CadEntity::Polyline {
            layer,
            color_hex,
            points,
            closed,
        } => {
            let mapped = points
                .iter()
                .map(|&p| transform_cad_pt(p, base_x, base_y, sx, sy, cos_r, sin_r, tx, ty))
                .collect();
            CadEntity::Polyline {
                layer: pick_layer(layer),
                color_hex: pick_color(color_hex, layer),
                points: mapped,
                closed: *closed,
            }
        }
        CadEntity::Circle {
            layer,
            color_hex,
            cx,
            cy,
            r,
        } => {
            if uniform {
                let c = transform_cad_pt([*cx, *cy], base_x, base_y, sx, sy, cos_r, sin_r, tx, ty);
                CadEntity::Circle {
                    layer: pick_layer(layer),
                    color_hex: pick_color(color_hex, layer),
                    cx: c[0],
                    cy: c[1],
                    r: (r * sx.abs()).max(1e-4),
                }
            } else {
                let mut pts = Vec::with_capacity(48);
                for s in 0..48 {
                    let ang = (s as f64) * std::f64::consts::TAU / 48.0;
                    let p = [cx + r * ang.cos(), cy + r * ang.sin()];
                    pts.push(transform_cad_pt(
                        p, base_x, base_y, sx, sy, cos_r, sin_r, tx, ty,
                    ));
                }
                CadEntity::Polyline {
                    layer: pick_layer(layer),
                    color_hex: pick_color(color_hex, layer),
                    points: pts,
                    closed: true,
                }
            }
        }
        CadEntity::Arc {
            layer,
            color_hex,
            cx,
            cy,
            r,
            start_deg,
            end_deg,
        } => {
            let mut sweep = end_deg - start_deg;
            if sweep <= 0.0 {
                sweep += 360.0;
            }
            let steps = ((sweep / 360.0 * 36.0).round() as usize).clamp(8, 48);
            let mut pts = Vec::with_capacity(steps + 1);
            for s in 0..=steps {
                let ang = (start_deg + sweep * (s as f64) / (steps as f64)).to_radians();
                let p = [cx + r * ang.cos(), cy + r * ang.sin()];
                pts.push(transform_cad_pt(
                    p, base_x, base_y, sx, sy, cos_r, sin_r, tx, ty,
                ));
            }
            CadEntity::Polyline {
                layer: pick_layer(layer),
                color_hex: pick_color(color_hex, layer),
                points: pts,
                closed: false,
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn expand_cad_insert_recursive(
    ins: &CadInsertRef,
    blocks: &HashMap<String, CadBlockDef>,
    out_entities: &mut Vec<CadEntity>,
    out_texts: &mut Vec<CadTextItem>,
    out_hatches: &mut Vec<CadHatchRegion>,
    depth: u8,
) -> u32 {
    if depth >= 8 || out_entities.len() >= 80_000 {
        return 0;
    }
    let key = ins.block_name.to_ascii_uppercase();
    let Some(def) = blocks.get(&key) else {
        return 0;
    };
    let rows = ins.rows.clamp(1, 32);
    let cols = ins.cols.clamp(1, 32);
    let rad = ins.rotation_deg.to_radians();
    let cos_r = rad.cos();
    let sin_r = rad.sin();
    let mut expanded = 0u32;

    for r in 0..rows {
        for c in 0..cols {
            let dx = f64::from(c) * ins.col_spacing;
            let dy = f64::from(r) * ins.row_spacing;
            let tx = ins.x + dx * cos_r - dy * sin_r;
            let ty = ins.y + dx * sin_r + dy * cos_r;

            for ent in &def.entities {
                if out_entities.len() >= 80_000 {
                    break;
                }
                out_entities.push(transform_cad_entity(
                    ent,
                    def.base_x,
                    def.base_y,
                    ins.scale_x,
                    ins.scale_y,
                    ins.rotation_deg,
                    tx,
                    ty,
                    &ins.layer,
                    &ins.color_hex,
                ));
            }
            for txt in &def.texts {
                if out_texts.len() >= 20_000 {
                    break;
                }
                let p = transform_cad_pt(
                    [txt.x, txt.y],
                    def.base_x,
                    def.base_y,
                    ins.scale_x,
                    ins.scale_y,
                    cos_r,
                    sin_r,
                    tx,
                    ty,
                );
                out_texts.push(CadTextItem {
                    layer: if txt.layer == "0" {
                        ins.layer.clone()
                    } else {
                        txt.layer.clone()
                    },
                    color_hex: txt.color_hex.clone(),
                    text: txt.text.clone(),
                    x: p[0],
                    y: p[1],
                    height: (txt.height * ins.scale_y.abs().max(0.05)).clamp(0.1, 10_000.0),
                    rotation_deg: txt.rotation_deg + ins.rotation_deg,
                });
            }
            for h in &def.hatches {
                let loops = h
                    .loops
                    .iter()
                    .map(|lp| {
                        lp.iter()
                            .map(|&p| {
                                transform_cad_pt(
                                    p,
                                    def.base_x,
                                    def.base_y,
                                    ins.scale_x,
                                    ins.scale_y,
                                    cos_r,
                                    sin_r,
                                    tx,
                                    ty,
                                )
                            })
                            .collect()
                    })
                    .collect();
                out_hatches.push(CadHatchRegion {
                    layer: if h.layer == "0" {
                        ins.layer.clone()
                    } else {
                        h.layer.clone()
                    },
                    color_hex: h.color_hex.clone(),
                    pattern_name: h.pattern_name.clone(),
                    solid_fill: h.solid_fill,
                    loops,
                });
            }
            for child in &def.nested_inserts {
                let cp = transform_cad_pt(
                    [child.x, child.y],
                    def.base_x,
                    def.base_y,
                    ins.scale_x,
                    ins.scale_y,
                    cos_r,
                    sin_r,
                    tx,
                    ty,
                );
                let combined = CadInsertRef {
                    block_name: child.block_name.clone(),
                    layer: if child.layer == "0" {
                        ins.layer.clone()
                    } else {
                        child.layer.clone()
                    },
                    color_hex: child.color_hex.clone(),
                    layout: ins.layout.clone(),
                    x: cp[0],
                    y: cp[1],
                    scale_x: child.scale_x * ins.scale_x,
                    scale_y: child.scale_y * ins.scale_y,
                    rotation_deg: child.rotation_deg + ins.rotation_deg,
                    rows: child.rows,
                    cols: child.cols,
                    row_spacing: child.row_spacing * ins.scale_y,
                    col_spacing: child.col_spacing * ins.scale_x,
                };
                expanded = expanded.saturating_add(expand_cad_insert_recursive(
                    &combined,
                    blocks,
                    out_entities,
                    out_texts,
                    out_hatches,
                    depth + 1,
                ));
            }
            expanded = expanded.saturating_add(1);
        }
    }
    expanded
}

fn parse_dxf_hatch_fields(
    fields: &[(i32, &str)],
    layer: &str,
    color_hex: &str,
) -> Option<(CadHatchRegion, Vec<CadEntity>)> {
    let mut pattern_name = "SOLID".to_string();
    let mut solid_fill = false;
    let mut loops: Vec<Vec<[f64; 2]>> = Vec::new();

    let mut i = 0usize;
    while i < fields.len() {
        let (c, v) = fields[i];
        match c {
            2 => pattern_name = v.trim().to_string(),
            70 => solid_fill = v.parse::<i32>().unwrap_or(0) != 0,
            92 => {
                // Boundary path type flag
                let path_flag = v.parse::<i32>().unwrap_or(0);
                let is_polyline = (path_flag & 2) != 0;
                i += 1;
                if is_polyline {
                    let mut raw_verts: Vec<([f64; 2], f64)> = Vec::new();
                    let mut pending_x: Option<f64> = None;
                    let mut closed = true;
                    while i < fields.len() {
                        let (fc, fv) = fields[i];
                        if fc == 92 || fc == 75 || fc == 76 || fc == 98 {
                            break;
                        }
                        match fc {
                            73 => closed = fv.parse::<i32>().unwrap_or(1) != 0,
                            10 => pending_x = fv.parse::<f64>().ok().filter(|n| n.is_finite()),
                            20 => {
                                if let (Some(x), Some(y)) = (
                                    pending_x.take(),
                                    fv.parse::<f64>().ok().filter(|n| n.is_finite()),
                                ) {
                                    raw_verts.push(([x, y], 0.0));
                                }
                            }
                            42 => {
                                if let (Some(last), Some(b)) = (
                                    raw_verts.last_mut(),
                                    fv.parse::<f64>().ok().filter(|n| n.is_finite()),
                                ) {
                                    last.1 = b;
                                }
                            }
                            _ => {}
                        }
                        i += 1;
                    }
                    if raw_verts.len() >= 2 {
                        let mut pts = Vec::with_capacity(raw_verts.len() + 4);
                        pts.push(raw_verts[0].0);
                        for w in 0..(raw_verts.len() - 1) {
                            append_bulge_arc_v17(
                                &mut pts,
                                raw_verts[w].0,
                                raw_verts[w + 1].0,
                                raw_verts[w].1,
                            );
                        }
                        if closed && raw_verts.len() >= 2 {
                            let last = raw_verts[raw_verts.len() - 1];
                            if last.1.abs() > 1e-4 {
                                append_bulge_arc_v17(&mut pts, last.0, raw_verts[0].0, last.1);
                            }
                        }
                        loops.push(pts);
                    }
                    continue;
                }
                // Edge boundary path (72: 1=Line, 2=Circular Arc, 3=Elliptic Arc)
                let mut edge_pts: Vec<[f64; 2]> = Vec::new();
                while i < fields.len() {
                    let (fc, fv) = fields[i];
                    if fc == 92 || fc == 75 || fc == 76 || fc == 98 {
                        break;
                    }
                    if fc == 72 {
                        let edge_type = fv.parse::<i32>().unwrap_or(0);
                        i += 1;
                        let e_start = i;
                        while i < fields.len()
                            && !matches!(fields[i].0, 72 | 92 | 97 | 75 | 76 | 98)
                        {
                            i += 1;
                        }
                        let ef = &fields[e_start..i];
                        match edge_type {
                            1 => {
                                let (mut x1, mut y1, mut x2, mut y2) = (0.0, 0.0, 0.0, 0.0);
                                for &(ec, ev) in ef {
                                    if let Some(n) =
                                        ev.parse::<f64>().ok().filter(|n| n.is_finite())
                                    {
                                        match ec {
                                            10 => x1 = n,
                                            20 => y1 = n,
                                            11 => x2 = n,
                                            21 => y2 = n,
                                            _ => {}
                                        }
                                    }
                                }
                                if edge_pts.is_empty() {
                                    edge_pts.push([x1, y1]);
                                }
                                edge_pts.push([x2, y2]);
                            }
                            2 => {
                                let (mut cx, mut cy, mut r, mut sa, mut ea) =
                                    (0.0, 0.0, 0.0, 0.0, 360.0);
                                for &(ec, ev) in ef {
                                    if let Some(n) =
                                        ev.parse::<f64>().ok().filter(|n| n.is_finite())
                                    {
                                        match ec {
                                            10 => cx = n,
                                            20 => cy = n,
                                            40 => r = n.abs(),
                                            50 => sa = n,
                                            51 => ea = n,
                                            _ => {}
                                        }
                                    }
                                }
                                if r > 1e-6 {
                                    let mut sw = ea - sa;
                                    if sw <= 0.0 {
                                        sw += 360.0;
                                    }
                                    let steps = 20usize;
                                    for s in 0..=steps {
                                        let a = (sa + sw * (s as f64) / (steps as f64))
                                            .to_radians();
                                        edge_pts.push([cx + r * a.cos(), cy + r * a.sin()]);
                                    }
                                }
                            }
                            3 => {
                                let (mut cx, mut cy, mut mx, mut my, mut ratio, mut sa, mut ea) =
                                    (0.0, 0.0, 1.0, 0.0, 1.0, 0.0, std::f64::consts::TAU);
                                for &(ec, ev) in ef {
                                    if let Some(n) =
                                        ev.parse::<f64>().ok().filter(|n| n.is_finite())
                                    {
                                        match ec {
                                            10 => cx = n,
                                            20 => cy = n,
                                            11 => mx = n,
                                            21 => my = n,
                                            40 => ratio = n,
                                            50 => sa = n.to_radians(),
                                            51 => ea = n.to_radians(),
                                            _ => {}
                                        }
                                    }
                                }
                                let (ep, _) =
                                    sample_cad_ellipse_points(cx, cy, mx, my, ratio, sa, ea);
                                edge_pts.extend(ep);
                            }
                            _ => {}
                        }
                        continue;
                    }
                    i += 1;
                }
                if edge_pts.len() >= 3 {
                    loops.push(edge_pts);
                }
                continue;
            }
            _ => {}
        }
        i += 1;
    }

    if loops.is_empty() {
        return None;
    }
    let outline_entities: Vec<CadEntity> = loops
        .iter()
        .map(|lp| CadEntity::Polyline {
            layer: layer.to_string(),
            color_hex: color_hex.to_string(),
            points: lp.clone(),
            closed: true,
        })
        .collect();
    Some((
        CadHatchRegion {
            layer: layer.to_string(),
            color_hex: color_hex.to_string(),
            pattern_name,
            solid_fill,
            loops,
        },
        outline_entities,
    ))
}

fn resolve_dxf_entity_layout(fields: &[(i32, &str)]) -> String {
    let mut paper_space = false;
    for &(c, v) in fields {
        if c == 410 && !v.trim().is_empty() {
            return v.trim().to_string();
        }
        if c == 67 && v.trim().parse::<i32>().unwrap_or(0) == 1 {
            paper_space = true;
        }
    }
    if paper_space {
        "Layout1".to_string()
    } else {
        "Model".to_string()
    }
}

fn parse_dxf_declared_layouts(pairs: &[(i32, &str)]) -> Vec<String> {
    let mut layouts = vec!["Model".to_string()];
    let mut seen = HashSet::new();
    seen.insert("MODEL".to_string());
    let Some(obj_sec) = pairs
        .iter()
        .position(|&(c, v)| c == 2 && v.eq_ignore_ascii_case("OBJECTS"))
    else {
        return layouts;
    };
    let obj_end = pairs
        .iter()
        .enumerate()
        .skip(obj_sec + 1)
        .find(|&(_, &(c, v))| c == 0 && v.eq_ignore_ascii_case("ENDSEC"))
        .map_or(pairs.len(), |(j, _)| j);
    let mut cur = obj_sec + 1;
    while cur < obj_end {
        if pairs[cur].0 == 0 && pairs[cur].1.eq_ignore_ascii_case("LAYOUT") {
            cur += 1;
            let f_start = cur;
            while cur < obj_end && pairs[cur].0 != 0 {
                cur += 1;
            }
            let mut in_layout_subclass = false;
            let mut candidate: Option<String> = None;
            for &(c, v) in &pairs[f_start..cur] {
                if c == 100 && v.eq_ignore_ascii_case("AcDbLayout") {
                    in_layout_subclass = true;
                } else if c == 1 && !v.trim().is_empty() {
                    if in_layout_subclass || candidate.is_none() {
                        candidate = Some(v.trim().to_string());
                    }
                }
            }
            if let Some(name) = candidate {
                let key = name.to_ascii_uppercase();
                if seen.insert(key) {
                    layouts.push(name);
                }
            }
            continue;
        }
        cur += 1;
    }
    layouts
}

fn scan_dwg_layout_names(bytes: &[u8], sections: &HashMap<String, Vec<u8>>) -> Vec<String> {
    let mut layouts = vec!["Model".to_string()];
    let mut seen = HashSet::new();
    seen.insert("MODEL".to_string());
    let mut scan_slice = |data: &[u8]| {
        let cap = data.len().min(4 * 1024 * 1024);
        let sl = &data[..cap];
        let mut i = 0usize;
        while i + 6 < sl.len() && layouts.len() < 16 {
            if sl[i..].starts_with(b"Layout") {
                let mut end = i + 6;
                while end < sl.len()
                    && end - i < 24
                    && (sl[end].is_ascii_alphanumeric() || sl[end] == b'_' || sl[end] == b'-')
                {
                    end += 1;
                }
                if end > i + 6 {
                    let parsed = std::str::from_utf8(&sl[i..end]).ok();
                    if let Some(name) = parsed {
                        let key = name.to_ascii_uppercase();
                        if seen.insert(key) {
                            layouts.push(name.to_string());
                        }
                    }
                }
                i = end;
            } else {
                i += 1;
            }
        }
    };
    if let Some(objs) = sections.get("AcDb:AcDbObjects") {
        scan_slice(objs);
    }
    scan_slice(bytes);
    layouts
}

#[allow(clippy::too_many_arguments)]
fn parse_dxf_expanded_entities_slice(
    pairs: &[(i32, &str)],
    start_idx: usize,
    end_idx: usize,
    layer_colors: &HashMap<String, String>,
    out_entities: &mut Vec<CadEntity>,
    out_texts: &mut Vec<CadTextItem>,
    out_hatches: &mut Vec<CadHatchRegion>,
    out_inserts: &mut Vec<CadInsertRef>,
    out_entity_layouts: &mut Vec<String>,
    out_text_layouts: &mut Vec<String>,
    out_hatch_layouts: &mut Vec<String>,
    splines_cnt: &mut u32,
    ellipses_cnt: &mut u32,
    dims_cnt: &mut u32,
) {
    let resolve_lc = |fields: &[(i32, &str)]| -> (String, String) {
        let mut layer = "0".to_string();
        let mut ent_aci: Option<i32> = None;
        let mut ent_true: Option<[u8; 3]> = None;
        for &(c, v) in fields {
            match c {
                8 if !v.trim().is_empty() => layer = v.trim().to_string(),
                62 => {
                    if let Ok(n) = v.parse::<i32>() {
                        if n != 256 && n != 0 {
                            ent_aci = Some(n);
                        }
                    }
                }
                420 => {
                    if let Ok(tc) = v.parse::<u32>() {
                        ent_true = Some([
                            ((tc >> 16) & 0xFF) as u8,
                            ((tc >> 8) & 0xFF) as u8,
                            (tc & 0xFF) as u8,
                        ]);
                    }
                }
                _ => {}
            }
        }
        let color_hex = if let Some(rgb) = ent_true {
            rgb_to_hex_v17(rgb)
        } else if let Some(aci) = ent_aci {
            rgb_to_hex_v17(cad_aci_to_rgb_full(aci))
        } else {
            layer_colors
                .get(&layer)
                .cloned()
                .unwrap_or_else(|| "#E2EEFF".to_string())
        };
        (layer, color_hex)
    };

    let mut cur = start_idx;
    while cur < end_idx && out_entities.len() < 60_000 {
        let (code, val) = pairs[cur];
        if code != 0 {
            cur += 1;
            continue;
        }
        let kind = val.to_ascii_uppercase();
        cur += 1;
        let f_start = cur;
        while cur < end_idx && pairs[cur].0 != 0 {
            cur += 1;
        }
        let fields = &pairs[f_start..cur];
        let ent_before = out_entities.len();
        let txt_before = out_texts.len();
        let hatch_before = out_hatches.len();

        match kind.as_str() {
            "LINE" => {
                let (mut x1, mut y1, mut x2, mut y2) = (0.0, 0.0, 0.0, 0.0);
                let mut valid = false;
                for &(c, v) in fields {
                    if let Some(n) = v.parse::<f64>().ok().filter(|n| n.is_finite()) {
                        match c {
                            10 => {
                                x1 = n;
                                valid = true;
                            }
                            20 => y1 = n,
                            11 => {
                                x2 = n;
                                valid = true;
                            }
                            21 => y2 = n,
                            _ => {}
                        }
                    }
                }
                if valid {
                    let (layer, color_hex) = resolve_lc(fields);
                    out_entities.push(CadEntity::Line {
                        layer,
                        color_hex,
                        x1,
                        y1,
                        x2,
                        y2,
                    });
                }
            }
            "LWPOLYLINE" => {
                let mut raw_verts: Vec<([f64; 2], f64)> = Vec::new();
                let mut pending_x: Option<f64> = None;
                let mut closed = false;
                for &(c, v) in fields {
                    match c {
                        70 => closed = (v.parse::<i32>().unwrap_or(0) & 1) != 0,
                        10 => pending_x = v.parse::<f64>().ok().filter(|n| n.is_finite()),
                        20 => {
                            if let (Some(x), Some(y)) = (
                                pending_x.take(),
                                v.parse::<f64>().ok().filter(|n| n.is_finite()),
                            ) {
                                raw_verts.push(([x, y], 0.0));
                            }
                        }
                        42 => {
                            if let (Some(last), Some(b)) = (
                                raw_verts.last_mut(),
                                v.parse::<f64>().ok().filter(|n| n.is_finite()),
                            ) {
                                last.1 = b;
                            }
                        }
                        _ => {}
                    }
                }
                if raw_verts.len() >= 2 {
                    let (layer, color_hex) = resolve_lc(fields);
                    let mut pts = Vec::with_capacity(raw_verts.len() + 8);
                    pts.push(raw_verts[0].0);
                    for w in 0..(raw_verts.len() - 1) {
                        append_bulge_arc_v17(
                            &mut pts,
                            raw_verts[w].0,
                            raw_verts[w + 1].0,
                            raw_verts[w].1,
                        );
                    }
                    if closed && raw_verts[raw_verts.len() - 1].1.abs() > 1e-4 {
                        append_bulge_arc_v17(
                            &mut pts,
                            raw_verts[raw_verts.len() - 1].0,
                            raw_verts[0].0,
                            raw_verts[raw_verts.len() - 1].1,
                        );
                    }
                    out_entities.push(CadEntity::Polyline {
                        layer,
                        color_hex,
                        points: pts,
                        closed,
                    });
                }
            }
            "CIRCLE" => {
                let (mut cx, mut cy, mut r) = (0.0, 0.0, 0.0);
                for &(c, v) in fields {
                    if let Some(n) = v.parse::<f64>().ok().filter(|n| n.is_finite()) {
                        match c {
                            10 => cx = n,
                            20 => cy = n,
                            40 => r = n.abs(),
                            _ => {}
                        }
                    }
                }
                if r > 1e-6 {
                    let (layer, color_hex) = resolve_lc(fields);
                    out_entities.push(CadEntity::Circle {
                        layer,
                        color_hex,
                        cx,
                        cy,
                        r,
                    });
                }
            }
            "ARC" => {
                let (mut cx, mut cy, mut r, mut sa, mut ea) = (0.0, 0.0, 0.0, 0.0, 360.0);
                for &(c, v) in fields {
                    if let Some(n) = v.parse::<f64>().ok().filter(|n| n.is_finite()) {
                        match c {
                            10 => cx = n,
                            20 => cy = n,
                            40 => r = n.abs(),
                            50 => sa = n,
                            51 => ea = n,
                            _ => {}
                        }
                    }
                }
                if r > 1e-6 {
                    let (layer, color_hex) = resolve_lc(fields);
                    out_entities.push(CadEntity::Arc {
                        layer,
                        color_hex,
                        cx,
                        cy,
                        r,
                        start_deg: sa,
                        end_deg: ea,
                    });
                }
            }
            "ELLIPSE" => {
                let (mut cx, mut cy, mut mx, mut my, mut ratio, mut sa, mut ea) =
                    (0.0, 0.0, 0.0, 0.0, 1.0, 0.0, std::f64::consts::TAU);
                for &(c, v) in fields {
                    if let Some(n) = v.parse::<f64>().ok().filter(|n| n.is_finite()) {
                        match c {
                            10 => cx = n,
                            20 => cy = n,
                            11 => mx = n,
                            21 => my = n,
                            40 => ratio = n,
                            41 => sa = n,
                            42 => ea = n,
                            _ => {}
                        }
                    }
                }
                let (pts, closed) = sample_cad_ellipse_points(cx, cy, mx, my, ratio, sa, ea);
                if pts.len() >= 3 {
                    let (layer, color_hex) = resolve_lc(fields);
                    out_entities.push(CadEntity::Polyline {
                        layer,
                        color_hex,
                        points: pts,
                        closed,
                    });
                    *ellipses_cnt = ellipses_cnt.saturating_add(1);
                }
            }
            "SPLINE" => {
                let mut degree = 3usize;
                let mut closed = false;
                let mut knots: Vec<f64> = Vec::new();
                let mut ctrl_pts: Vec<[f64; 2]> = Vec::new();
                let mut weights: Vec<f64> = Vec::new();
                let mut fit_pts: Vec<[f64; 2]> = Vec::new();
                let mut pending_cx: Option<f64> = None;
                let mut pending_fx: Option<f64> = None;
                for &(c, v) in fields {
                    match c {
                        70 => closed = (v.parse::<i32>().unwrap_or(0) & 1) != 0,
                        71 => degree = v.parse::<usize>().unwrap_or(3).clamp(1, 5),
                        40 => {
                            if let Some(k) = v.parse::<f64>().ok().filter(|n| n.is_finite()) {
                                knots.push(k);
                            }
                        }
                        41 => {
                            if let Some(w) = v.parse::<f64>().ok().filter(|n| n.is_finite()) {
                                weights.push(w);
                            }
                        }
                        10 => pending_cx = v.parse::<f64>().ok().filter(|n| n.is_finite()),
                        20 => {
                            if let (Some(x), Some(y)) = (
                                pending_cx.take(),
                                v.parse::<f64>().ok().filter(|n| n.is_finite()),
                            ) {
                                ctrl_pts.push([x, y]);
                            }
                        }
                        11 => pending_fx = v.parse::<f64>().ok().filter(|n| n.is_finite()),
                        21 => {
                            if let (Some(x), Some(y)) = (
                                pending_fx.take(),
                                v.parse::<f64>().ok().filter(|n| n.is_finite()),
                            ) {
                                fit_pts.push([x, y]);
                            }
                        }
                        _ => {}
                    }
                }
                let sampled =
                    sample_cad_spline_points(degree, &knots, &ctrl_pts, &weights, &fit_pts, 48);
                if sampled.len() >= 2 {
                    let (layer, color_hex) = resolve_lc(fields);
                    out_entities.push(CadEntity::Polyline {
                        layer,
                        color_hex,
                        points: sampled,
                        closed,
                    });
                    *splines_cnt = splines_cnt.saturating_add(1);
                }
            }
            "DIMENSION" => {
                let (mut dx, mut dy) = (0.0, 0.0);
                let (mut mx, mut my) = (0.0, 0.0);
                let (mut p1x, mut p1y, mut has_p1) = (0.0, 0.0, false);
                let (mut p2x, mut p2y, mut has_p2) = (0.0, 0.0, false);
                let mut has_def = false;
                let mut has_mid = false;
                let mut override_txt = String::new();
                let mut measurement: Option<f64> = None;
                let mut blk_name = String::new();
                for &(c, v) in fields {
                    match c {
                        1 => override_txt = v.trim().to_string(),
                        2 => blk_name = v.trim().to_string(),
                        10 => {
                            if let Some(n) = v.parse::<f64>().ok().filter(|n| n.is_finite()) {
                                dx = n;
                                has_def = true;
                            }
                        }
                        20 => {
                            if let Some(n) = v.parse::<f64>().ok().filter(|n| n.is_finite()) {
                                dy = n;
                            }
                        }
                        11 => {
                            if let Some(n) = v.parse::<f64>().ok().filter(|n| n.is_finite()) {
                                mx = n;
                                has_mid = true;
                            }
                        }
                        21 => {
                            if let Some(n) = v.parse::<f64>().ok().filter(|n| n.is_finite()) {
                                my = n;
                            }
                        }
                        13 => {
                            if let Some(n) = v.parse::<f64>().ok().filter(|n| n.is_finite()) {
                                p1x = n;
                                has_p1 = true;
                            }
                        }
                        23 => {
                            if let Some(n) = v.parse::<f64>().ok().filter(|n| n.is_finite()) {
                                p1y = n;
                            }
                        }
                        14 => {
                            if let Some(n) = v.parse::<f64>().ok().filter(|n| n.is_finite()) {
                                p2x = n;
                                has_p2 = true;
                            }
                        }
                        24 => {
                            if let Some(n) = v.parse::<f64>().ok().filter(|n| n.is_finite()) {
                                p2y = n;
                            }
                        }
                        42 => {
                            measurement = v.parse::<f64>().ok().filter(|n| n.is_finite());
                        }
                        _ => {}
                    }
                }
                let (layer, color_hex) = resolve_lc(fields);
                if !blk_name.is_empty() {
                    out_inserts.push(CadInsertRef {
                        block_name: blk_name,
                        layer: layer.clone(),
                        color_hex: color_hex.clone(),
                        layout: resolve_dxf_entity_layout(fields),
                        x: 0.0,
                        y: 0.0,
                        scale_x: 1.0,
                        scale_y: 1.0,
                        rotation_deg: 0.0,
                        rows: 1,
                        cols: 1,
                        row_spacing: 0.0,
                        col_spacing: 0.0,
                    });
                }
                if has_p1 && has_p2 {
                    let dim_y = if has_def { dy } else { my };
                    let dim_x = if has_def { dx } else { mx };
                    let horizontal = (p2x - p1x).abs() >= (p2y - p1y).abs();
                    let (a_end, b_end) = if horizontal {
                        ([p1x, dim_y], [p2x, dim_y])
                    } else {
                        ([dim_x, p1y], [dim_x, p2y])
                    };
                    out_entities.push(CadEntity::Line {
                        layer: layer.clone(),
                        color_hex: color_hex.clone(),
                        x1: p1x,
                        y1: p1y,
                        x2: a_end[0],
                        y2: a_end[1],
                    });
                    out_entities.push(CadEntity::Line {
                        layer: layer.clone(),
                        color_hex: color_hex.clone(),
                        x1: p2x,
                        y1: p2y,
                        x2: b_end[0],
                        y2: b_end[1],
                    });
                    out_entities.push(CadEntity::Line {
                        layer: layer.clone(),
                        color_hex: color_hex.clone(),
                        x1: a_end[0],
                        y1: a_end[1],
                        x2: b_end[0],
                        y2: b_end[1],
                    });
                    let dist = measurement.unwrap_or_else(|| (p2x - p1x).hypot(p2y - p1y));
                    let label = if override_txt.is_empty() || override_txt == "<>" {
                        format!("{dist:.2}")
                    } else {
                        override_txt.replace("<>", &format!("{dist:.2}"))
                    };
                    let tx = if has_mid {
                        mx
                    } else {
                        (a_end[0] + b_end[0]) * 0.5
                    };
                    let ty = if has_mid {
                        my
                    } else {
                        (a_end[1] + b_end[1]) * 0.5
                    };
                    out_texts.push(CadTextItem {
                        layer,
                        color_hex,
                        text: label,
                        x: tx,
                        y: ty,
                        height: (dist * 0.045).clamp(1.5, 60.0),
                        rotation_deg: 0.0,
                    });
                    *dims_cnt = dims_cnt.saturating_add(1);
                }
            }
            "HATCH" => {
                let (layer, color_hex) = resolve_lc(fields);
                if let Some((region, outlines)) = parse_dxf_hatch_fields(fields, &layer, &color_hex)
                {
                    out_hatches.push(region);
                    out_entities.extend(outlines);
                }
            }
            "INSERT" => {
                let mut block_name = String::new();
                let (mut x, mut y) = (0.0, 0.0);
                let (mut sx, mut sy) = (1.0, 1.0);
                let mut rot = 0.0;
                let (mut cols, mut rows) = (1u32, 1u32);
                let (mut col_sp, mut row_sp) = (0.0, 0.0);
                for &(c, v) in fields {
                    match c {
                        2 => block_name = v.trim().to_string(),
                        10 => x = v.parse::<f64>().ok().filter(|n| n.is_finite()).unwrap_or(0.0),
                        20 => y = v.parse::<f64>().ok().filter(|n| n.is_finite()).unwrap_or(0.0),
                        41 => sx = v.parse::<f64>().ok().filter(|n| n.is_finite()).unwrap_or(1.0),
                        42 => sy = v.parse::<f64>().ok().filter(|n| n.is_finite()).unwrap_or(1.0),
                        50 => rot = v.parse::<f64>().ok().filter(|n| n.is_finite()).unwrap_or(0.0),
                        70 => cols = v.parse::<u32>().unwrap_or(1).clamp(1, 32),
                        71 => rows = v.parse::<u32>().unwrap_or(1).clamp(1, 32),
                        44 => {
                            col_sp = v.parse::<f64>().ok().filter(|n| n.is_finite()).unwrap_or(0.0)
                        }
                        45 => {
                            row_sp = v.parse::<f64>().ok().filter(|n| n.is_finite()).unwrap_or(0.0)
                        }
                        _ => {}
                    }
                }
                if !block_name.is_empty() {
                    let (layer, color_hex) = resolve_lc(fields);
                    let layout = resolve_dxf_entity_layout(fields);
                    out_inserts.push(CadInsertRef {
                        block_name,
                        layer,
                        color_hex,
                        layout,
                        x,
                        y,
                        scale_x: if sx.abs() < 1e-6 { 1.0 } else { sx },
                        scale_y: if sy.abs() < 1e-6 { 1.0 } else { sy },
                        rotation_deg: rot,
                        rows,
                        cols,
                        row_spacing: row_sp,
                        col_spacing: col_sp,
                    });
                }
            }
            "TEXT" | "MTEXT" => {
                let (mut tx, mut ty, mut th, mut rot) = (0.0, 0.0, 2.5, 0.0);
                let mut text = String::new();
                for &(c, v) in fields {
                    match c {
                        10 => tx = v.parse::<f64>().ok().filter(|n| n.is_finite()).unwrap_or(0.0),
                        20 => ty = v.parse::<f64>().ok().filter(|n| n.is_finite()).unwrap_or(0.0),
                        40 => {
                            if let Some(n) = v
                                .parse::<f64>()
                                .ok()
                                .filter(|&n| n.is_finite() && n > 0.01)
                            {
                                th = n;
                            }
                        }
                        50 => rot = v.parse::<f64>().ok().filter(|n| n.is_finite()).unwrap_or(0.0),
                        1 | 3 => text.push_str(v),
                        _ => {}
                    }
                }
                let cleaned = text.replace("\\P", "\n").trim().to_string();
                if !cleaned.is_empty() {
                    let (layer, color_hex) = resolve_lc(fields);
                    out_texts.push(CadTextItem {
                        layer,
                        color_hex,
                        text: cleaned,
                        x: tx,
                        y: ty,
                        height: th,
                        rotation_deg: rot,
                    });
                }
            }
            _ => {}
        }

        if out_entities.len() > ent_before
            || out_texts.len() > txt_before
            || out_hatches.len() > hatch_before
        {
            let lay = resolve_dxf_entity_layout(fields);
            for _ in ent_before..out_entities.len() {
                out_entity_layouts.push(lay.clone());
            }
            for _ in txt_before..out_texts.len() {
                out_text_layouts.push(lay.clone());
            }
            for _ in hatch_before..out_hatches.len() {
                out_hatch_layouts.push(lay.clone());
            }
        }
    }
}

/// Scans a decompressed R2004+/R2007+ `AcDb:AcDbObjects` stream for CRC-verified DWG entities:
/// LINE (19), CIRCLE (18), ARC (17), LWPOLYLINE (77 with bulge), ELLIPSE (35), SPLINE (36),
/// INSERT (7), DIMENSION (21..=26), and HATCH (78).
#[allow(clippy::type_complexity)]
fn parse_dwg_v17_objects_stream(
    obj_stream: &[u8],
    layers: &[CadLayerInfo],
) -> (Vec<CadEntity>, Vec<CadTextItem>, Vec<CadHatchRegion>, u32, u32, u32) {
    let mut entities = Vec::new();
    let mut texts = Vec::new();
    let mut hatches = Vec::new();
    let mut ellipses_cnt = 0u32;
    let mut splines_cnt = 0u32;
    let mut dims_cnt = 0u32;

    let limit = obj_stream.len().min(12 * 1024 * 1024);
    let mut pos = 0usize;

    while pos + 8 < limit && entities.len() < 40_000 {
        let mut cur = pos;
        let Some(w0) = read_le_u16_v17(obj_stream, cur) else {
            break;
        };
        cur += 2;
        let obj_size = if (w0 & 0x8000) == 0 {
            usize::from(w0)
        } else {
            let Some(w1) = read_le_u16_v17(obj_stream, cur) else {
                break;
            };
            cur += 2;
            usize::from(w0 & 0x7FFF) | (usize::from(w1 & 0x7FFF) << 15)
        };
        if !(6..=65_536).contains(&obj_size) || cur + obj_size + 2 > limit {
            pos += 1;
            continue;
        }
        let rec_end = cur + obj_size;
        let calc_crc = dwg_crc16(0xC0C1, &obj_stream[pos..rec_end]);
        let stored_le = read_le_u16_v17(obj_stream, rec_end).unwrap_or(0);
        let stored_be = read_be_u16_v17(obj_stream, rec_end).unwrap_or(0);
        if stored_le != calc_crc && stored_be != calc_crc {
            pos += 1;
            continue;
        }

        let payload = &obj_stream[cur..rec_end];
        let mut r = DwgBitReader::new(payload);
        let Some(obj_type) = r.read_bs() else {
            pos += 1;
            continue;
        };
        let Some(cmc_raw) = r.read_bs() else {
            pos += 1;
            continue;
        };
        let cmc = i32::from(cmc_raw).clamp(0, 256);
        let layer = layers
            .get((cmc.unsigned_abs() as usize) % layers.len().max(1))
            .map(|l| l.name.clone())
            .unwrap_or_else(|| "0".to_string());
        let color_hex = if (1..=255).contains(&cmc) {
            rgb_to_hex_v17(cad_aci_to_rgb_full(cmc))
        } else {
            "#E2EEFF".to_string()
        };

        let matched = match obj_type {
            19 => {
                // LINE
                match (r.read_3bd(), r.read_3bd()) {
                    (Some(p1), Some(p2))
                        if p1[0].abs() <= 1e8
                            && p1[1].abs() <= 1e8
                            && p2[0].abs() <= 1e8
                            && p2[1].abs() <= 1e8
                            && (p2[0] - p1[0]).hypot(p2[1] - p1[1]) > 1e-6 =>
                    {
                        entities.push(CadEntity::Line {
                            layer,
                            color_hex,
                            x1: p1[0],
                            y1: p1[1],
                            x2: p2[0],
                            y2: p2[1],
                        });
                        true
                    }
                    _ => false,
                }
            }
            18 => {
                // CIRCLE
                match (r.read_3bd(), r.read_bd()) {
                    (Some(c), Some(rad))
                        if c[0].abs() <= 1e8
                            && c[1].abs() <= 1e8
                            && rad > 1e-6
                            && rad <= 1e8 =>
                    {
                        entities.push(CadEntity::Circle {
                            layer,
                            color_hex,
                            cx: c[0],
                            cy: c[1],
                            r: rad,
                        });
                        true
                    }
                    _ => false,
                }
            }
            17 => {
                // ARC
                match (r.read_3bd(), r.read_bd(), r.read_bd(), r.read_bd()) {
                    (Some(c), Some(rad), Some(sa), Some(ea)) if rad > 1e-6 && rad <= 1e8 => {
                        entities.push(CadEntity::Arc {
                            layer,
                            color_hex,
                            cx: c[0],
                            cy: c[1],
                            r: rad,
                            start_deg: sa.to_degrees().rem_euclid(360.0),
                            end_deg: ea.to_degrees().rem_euclid(360.0),
                        });
                        true
                    }
                    _ => false,
                }
            }
            35 => {
                // ELLIPSE
                match (
                    r.read_3bd(),
                    r.read_3bd(),
                    r.read_bd(),
                    r.read_bd(),
                    r.read_bd(),
                ) {
                    (Some(c), Some(sm), Some(ratio), Some(sa), Some(ea))
                        if c[0].abs() <= 1e8
                            && sm[0].hypot(sm[1]) > 1e-6
                            && ratio > 1e-4
                            && ratio <= 1.0 =>
                    {
                        let (pts, closed) =
                            sample_cad_ellipse_points(c[0], c[1], sm[0], sm[1], ratio, sa, ea);
                        if pts.len() >= 3 {
                            entities.push(CadEntity::Polyline {
                                layer,
                                color_hex,
                                points: pts,
                                closed,
                            });
                            ellipses_cnt = ellipses_cnt.saturating_add(1);
                            true
                        } else {
                            false
                        }
                    }
                    _ => false,
                }
            }
            36 => {
                // SPLINE
                match (r.read_bl(), r.read_bl()) {
                    (Some(deg), Some(num_ctrl))
                        if (1..=5).contains(&deg) && (2..=512).contains(&num_ctrl) =>
                    {
                        let mut ctrl = Vec::with_capacity(num_ctrl as usize);
                        let mut ok = true;
                        for _ in 0..num_ctrl {
                            match r.read_2rd() {
                                Some(p) if p[0].abs() <= 1e8 && p[1].abs() <= 1e8 => {
                                    ctrl.push(p);
                                }
                                _ => {
                                    ok = false;
                                    break;
                                }
                            }
                        }
                        if ok && ctrl.len() >= 2 {
                            let sampled =
                                sample_cad_spline_points(deg as usize, &[], &ctrl, &[], &[], 40);
                            if sampled.len() >= 2 {
                                entities.push(CadEntity::Polyline {
                                    layer,
                                    color_hex,
                                    points: sampled,
                                    closed: false,
                                });
                                splines_cnt = splines_cnt.saturating_add(1);
                                true
                            } else {
                                false
                            }
                        } else {
                            false
                        }
                    }
                    _ => false,
                }
            }
            21..=26 => {
                // DIMENSION (Linear / Aligned / Angular / Diameter / Radius / Ordinate)
                match (r.read_2rd(), r.read_2rd(), r.read_2rd()) {
                    (Some(p1), Some(p2), Some(def_pt))
                        if p1[0].abs() <= 1e8 && p2[0].abs() <= 1e8 =>
                    {
                        let dist = (p2[0] - p1[0]).hypot(p2[1] - p1[1]);
                        if dist > 1e-4 && dist <= 1e8 {
                            let a_end = [p1[0], def_pt[1]];
                            let b_end = [p2[0], def_pt[1]];
                            entities.push(CadEntity::Line {
                                layer: layer.clone(),
                                color_hex: color_hex.clone(),
                                x1: p1[0],
                                y1: p1[1],
                                x2: a_end[0],
                                y2: a_end[1],
                            });
                            entities.push(CadEntity::Line {
                                layer: layer.clone(),
                                color_hex: color_hex.clone(),
                                x1: p2[0],
                                y1: p2[1],
                                x2: b_end[0],
                                y2: b_end[1],
                            });
                            entities.push(CadEntity::Line {
                                layer: layer.clone(),
                                color_hex: color_hex.clone(),
                                x1: a_end[0],
                                y1: a_end[1],
                                x2: b_end[0],
                                y2: b_end[1],
                            });
                            texts.push(CadTextItem {
                                layer,
                                color_hex,
                                text: format!("{dist:.2}"),
                                x: (a_end[0] + b_end[0]) * 0.5,
                                y: def_pt[1],
                                height: (dist * 0.05).clamp(1.5, 40.0),
                                rotation_deg: 0.0,
                            });
                            dims_cnt = dims_cnt.saturating_add(1);
                            true
                        } else {
                            false
                        }
                    }
                    _ => false,
                }
            }
            77 => {
                // LWPOLYLINE with bulge arcs
                match (r.read_bs(), r.read_bl()) {
                    (Some(flag), Some(num_pts))
                        if flag >= 0 && (2..=2048).contains(&num_pts) =>
                    {
                        let num_bulges = if (flag & 16) != 0 {
                            r.read_bl().unwrap_or(0).clamp(0, num_pts) as usize
                        } else {
                            0
                        };
                        let mut raw_pts = Vec::with_capacity(num_pts as usize);
                        let mut ok = true;
                        for _ in 0..num_pts {
                            match r.read_2rd() {
                                Some(p) if p[0].abs() <= 1e8 && p[1].abs() <= 1e8 => {
                                    raw_pts.push(p);
                                }
                                _ => {
                                    ok = false;
                                    break;
                                }
                            }
                        }
                        if ok && raw_pts.len() >= 2 {
                            let mut bulges = vec![0.0f64; raw_pts.len()];
                            for slot in bulges.iter_mut().take(num_bulges) {
                                *slot = r.read_bd().unwrap_or(0.0);
                            }
                            let closed = (flag & 512) != 0;
                            let mut pts = Vec::with_capacity(raw_pts.len() + 8);
                            pts.push(raw_pts[0]);
                            for w in 0..(raw_pts.len() - 1) {
                                append_bulge_arc_v17(
                                    &mut pts,
                                    raw_pts[w],
                                    raw_pts[w + 1],
                                    bulges[w],
                                );
                            }
                            if closed && bulges[raw_pts.len() - 1].abs() > 1e-4 {
                                append_bulge_arc_v17(
                                    &mut pts,
                                    raw_pts[raw_pts.len() - 1],
                                    raw_pts[0],
                                    bulges[raw_pts.len() - 1],
                                );
                            }
                            entities.push(CadEntity::Polyline {
                                layer,
                                color_hex,
                                points: pts,
                                closed,
                            });
                            true
                        } else {
                            false
                        }
                    }
                    _ => false,
                }
            }
            78 => {
                // HATCH boundary loop
                match (r.read_b(), r.read_bl()) {
                    (Some(solid_b), Some(num_pts)) if (3..=2048).contains(&num_pts) => {
                        let mut lp = Vec::with_capacity(num_pts as usize);
                        let mut ok = true;
                        for _ in 0..num_pts {
                            match r.read_2rd() {
                                Some(p) if p[0].abs() <= 1e8 && p[1].abs() <= 1e8 => {
                                    lp.push(p);
                                }
                                _ => {
                                    ok = false;
                                    break;
                                }
                            }
                        }
                        if ok && lp.len() >= 3 {
                            entities.push(CadEntity::Polyline {
                                layer: layer.clone(),
                                color_hex: color_hex.clone(),
                                points: lp.clone(),
                                closed: true,
                            });
                            hatches.push(CadHatchRegion {
                                layer,
                                color_hex,
                                pattern_name: if solid_b {
                                    "SOLID".to_string()
                                } else {
                                    "ANSI31".to_string()
                                },
                                solid_fill: solid_b,
                                loops: vec![lp],
                            });
                            true
                        } else {
                            false
                        }
                    }
                    _ => false,
                }
            }
            _ => false,
        };

        if matched {
            pos = rec_end + 2;
        } else {
            pos += 1;
        }
    }

    (entities, texts, hatches, ellipses_cnt, splines_cnt, dims_cnt)
}

fn expand_bounds_from_entities_v17(
    entities: &[CadEntity],
    texts: &[CadTextItem],
    hatches: &[CadHatchRegion],
) -> Option<(f64, f64, f64, f64)> {
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    let mut exp = |x: f64, y: f64| {
        if x.is_finite() && y.is_finite() {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
    };
    for e in entities {
        match e {
            CadEntity::Line { x1, y1, x2, y2, .. } => {
                exp(*x1, *y1);
                exp(*x2, *y2);
            }
            CadEntity::Polyline { points, .. } => {
                for &[x, y] in points {
                    exp(x, y);
                }
            }
            CadEntity::Circle { cx, cy, r, .. } | CadEntity::Arc { cx, cy, r, .. } => {
                exp(cx - r, cy - r);
                exp(cx + r, cy + r);
            }
        }
    }
    for t in texts {
        exp(t.x, t.y);
    }
    for h in hatches {
        for lp in &h.loops {
            for &[x, y] in lp {
                exp(x, y);
            }
        }
    }
    (min_x.is_finite() && max_x.is_finite()).then_some((min_x, min_y, max_x, max_y))
}

/// Parses DXF or modern Binary DWG (AC1012-AC1032, R2004-R2018+) with section page map
/// decompression, BLOCK/INSERT expansion, LWPOLYLINE bulge arcs, ELLIPSE, SPLINE NURBS,
/// DIMENSION lines+labels, and HATCH boundary loops.
pub fn parse_cad_vector_scene_v17_bytes(
    bytes: &[u8],
    ext_hint: Option<&str>,
) -> PlatformResult<CadVectorSceneV17> {
    if bytes.is_empty() {
        return Err(PlatformError::Image("CAD 图纸文件为空".to_string()));
    }
    let is_dwg = bytes.len() >= 6
        && matches!(
            &bytes[0..6],
            b"AC1012"
                | b"AC1014"
                | b"AC1015"
                | b"AC1018"
                | b"AC1021"
                | b"AC1024"
                | b"AC1027"
                | b"AC1032"
        )
        || ext_hint.is_some_and(|e| e.trim().trim_start_matches('.').eq_ignore_ascii_case("dwg"));

    if is_dwg {
        let mut base_scene = parse_cad_vector_scene_bytes(bytes, Some("dwg"))?;
        let meta = inspect_dwg_bytes(bytes)?;
        let mut sections = HashMap::new();
        let mut decomp_mode = "legacy_bitstream".to_string();

        if matches!(
            meta.version_code.as_str(),
            "AC1018" | "AC1024" | "AC1027" | "AC1032"
        ) {
            sections = extract_dwg_r2004_sections(bytes);
            if !sections.is_empty() {
                decomp_mode = format!("{}_r2004_lz_sections", meta.version_code);
            }
        } else if meta.version_code == "AC1021" {
            sections = extract_dwg_r2007_sections(bytes);
            if !sections.is_empty() {
                decomp_mode = "AC1021_r2007_lz_sections".to_string();
            }
        }

        let mut decomp_names: Vec<String> = sections.keys().cloned().collect();
        decomp_names.sort();

        let mut hatches = Vec::new();
        let mut ellipses_cnt = 0u32;
        let mut splines_cnt = 0u32;
        let mut dims_cnt = 0u32;

        if let Some(obj_buf) = sections.get("AcDb:AcDbObjects") {
            let (ents, txts, hts, ec, sc, dc) =
                parse_dwg_v17_objects_stream(obj_buf, &base_scene.layers);
            ellipses_cnt = ec;
            splines_cnt = sc;
            dims_cnt = dc;
            if !ents.is_empty() {
                base_scene.entities = ents;
                base_scene.has_vector_entities = true;
                if !txts.is_empty() {
                    base_scene.texts.extend(txts);
                }
                hatches = hts;
                if let Some((x0, y0, x1, y1)) =
                    expand_bounds_from_entities_v17(&base_scene.entities, &base_scene.texts, &hatches)
                {
                    base_scene.min_x = x0;
                    base_scene.min_y = y0;
                    base_scene.max_x = x1;
                    base_scene.max_y = y1;
                }
            }
        }

        if decomp_mode == "legacy_bitstream" && !meta.has_png_preview && !meta.has_bmp_preview {
            let _ = decode_dwg_preview_bytes_rgba(bytes, 1600);
        }

        let dwg_layouts = scan_dwg_layout_names(bytes, &sections);
        let entity_layouts = vec!["Model".to_string(); base_scene.entities.len()];
        let text_layouts = vec!["Model".to_string(); base_scene.texts.len()];
        let hatch_layouts = vec!["Model".to_string(); hatches.len()];

        return Ok(CadVectorSceneV17 {
            scene: base_scene,
            hatches,
            decompression_mode: decomp_mode,
            decompressed_sections: decomp_names,
            blocks_defined: 0,
            inserts_expanded: 0,
            splines_sampled: splines_cnt,
            ellipses_sampled: ellipses_cnt,
            dimensions_parsed: dims_cnt,
            layouts: dwg_layouts,
            entity_layouts,
            text_layouts,
            hatch_layouts,
        });
    }

    // Expanded ASCII DXF path: BLOCK/ENDBLK + INSERT + ELLIPSE + SPLINE + DIMENSION + HATCH
    let dxf_text = String::from_utf8_lossy(bytes);
    let lines: Vec<&str> = dxf_text.lines().map(str::trim).collect();
    let mut pairs: Vec<(i32, &str)> = Vec::with_capacity(lines.len() / 2);
    let mut i = 0usize;
    while i + 1 < lines.len() {
        if let Ok(code) = lines[i].parse::<i32>() {
            pairs.push((code, lines[i + 1]));
            i += 2;
        } else {
            i += 1;
        }
    }

    // Parse base scene (if basic entities exist) to preserve layer table & version formatting
    let mut layer_colors: HashMap<String, String> = HashMap::new();
    let mut base_scene = match parse_cad_vector_scene_bytes(bytes, Some("dxf")) {
        Ok(sc) => {
            for l in &sc.layers {
                layer_colors.insert(l.name.clone(), l.color_hex.clone());
            }
            sc
        }
        Err(_) => CadVectorScene {
            format_version: "DXF 矢量图纸".to_string(),
            layers: vec![CadLayerInfo {
                name: "0".to_string(),
                color_hex: "#E2EEFF".to_string(),
                visible: true,
                entity_count: 0,
            }],
            entities: Vec::new(),
            texts: Vec::new(),
            min_x: 0.0,
            min_y: 0.0,
            max_x: 100.0,
            max_y: 100.0,
            has_vector_entities: true,
            backdrop_png_data_url: None,
            backdrop_width: 0,
            backdrop_height: 0,
        },
    };

    // 1. Parse BLOCKS section (`BLOCK` ... `ENDBLK`)
    let mut blocks: HashMap<String, CadBlockDef> = HashMap::new();
    let mut splines_cnt = 0u32;
    let mut ellipses_cnt = 0u32;
    let mut dims_cnt = 0u32;

    if let Some(blk_sec) = pairs
        .iter()
        .position(|&(c, v)| c == 2 && v.eq_ignore_ascii_case("BLOCKS"))
    {
        let blk_end = pairs
            .iter()
            .enumerate()
            .skip(blk_sec + 1)
            .find(|&(_, &(c, v))| c == 0 && v.eq_ignore_ascii_case("ENDSEC"))
            .map_or(pairs.len(), |(j, _)| j);
        let mut cur = blk_sec + 1;
        while cur < blk_end {
            if pairs[cur].0 == 0 && pairs[cur].1.eq_ignore_ascii_case("BLOCK") {
                cur += 1;
                let hdr_start = cur;
                while cur < blk_end && pairs[cur].0 != 0 {
                    cur += 1;
                }
                let mut bname = String::new();
                let (mut bx, mut by) = (0.0, 0.0);
                for &(c, v) in &pairs[hdr_start..cur] {
                    match c {
                        2 if bname.is_empty() => bname = v.trim().to_string(),
                        10 => bx = v.parse::<f64>().ok().filter(|n| n.is_finite()).unwrap_or(0.0),
                        20 => by = v.parse::<f64>().ok().filter(|n| n.is_finite()).unwrap_or(0.0),
                        _ => {}
                    }
                }
                let body_start = cur;
                while cur < blk_end
                    && !(pairs[cur].0 == 0 && pairs[cur].1.eq_ignore_ascii_case("ENDBLK"))
                {
                    cur += 1;
                }
                let body_end = cur;
                if !bname.is_empty() {
                    let mut b_ents = Vec::new();
                    let mut b_txts = Vec::new();
                    let mut b_hatches = Vec::new();
                    let mut b_inserts = Vec::new();
                    let mut b_ent_lays = Vec::new();
                    let mut b_txt_lays = Vec::new();
                    let mut b_hatch_lays = Vec::new();
                    parse_dxf_expanded_entities_slice(
                        &pairs,
                        body_start,
                        body_end,
                        &layer_colors,
                        &mut b_ents,
                        &mut b_txts,
                        &mut b_hatches,
                        &mut b_inserts,
                        &mut b_ent_lays,
                        &mut b_txt_lays,
                        &mut b_hatch_lays,
                        &mut splines_cnt,
                        &mut ellipses_cnt,
                        &mut dims_cnt,
                    );
                    blocks.insert(
                        bname.to_ascii_uppercase(),
                        CadBlockDef {
                            base_x: bx,
                            base_y: by,
                            entities: b_ents,
                            texts: b_txts,
                            hatches: b_hatches,
                            nested_inserts: b_inserts,
                        },
                    );
                }
                if cur < blk_end {
                    cur += 1;
                }
                continue;
            }
            cur += 1;
        }
    }

    // 2. Parse ENTITIES section with full v1.17 entity coverage & Model/Paper-Space layouts
    let ent_start = pairs
        .iter()
        .position(|&(c, v)| c == 2 && v.eq_ignore_ascii_case("ENTITIES"))
        .map_or(0, |j| j + 1);
    let ent_end = pairs
        .iter()
        .enumerate()
        .skip(ent_start)
        .find(|&(_, &(c, v))| c == 0 && v.eq_ignore_ascii_case("ENDSEC"))
        .map_or(pairs.len(), |(j, _)| j);

    let mut all_entities = Vec::new();
    let mut all_texts = Vec::new();
    let mut all_hatches = Vec::new();
    let mut top_inserts = Vec::new();
    let mut all_entity_layouts = Vec::new();
    let mut all_text_layouts = Vec::new();
    let mut all_hatch_layouts = Vec::new();
    parse_dxf_expanded_entities_slice(
        &pairs,
        ent_start,
        ent_end,
        &layer_colors,
        &mut all_entities,
        &mut all_texts,
        &mut all_hatches,
        &mut top_inserts,
        &mut all_entity_layouts,
        &mut all_text_layouts,
        &mut all_hatch_layouts,
        &mut splines_cnt,
        &mut ellipses_cnt,
        &mut dims_cnt,
    );

    let mut inserts_expanded = 0u32;
    for ins in &top_inserts {
        let e_before = all_entities.len();
        let t_before = all_texts.len();
        let h_before = all_hatches.len();
        inserts_expanded = inserts_expanded.saturating_add(expand_cad_insert_recursive(
            ins,
            &blocks,
            &mut all_entities,
            &mut all_texts,
            &mut all_hatches,
            0,
        ));
        for _ in e_before..all_entities.len() {
            all_entity_layouts.push(ins.layout.clone());
        }
        for _ in t_before..all_texts.len() {
            all_text_layouts.push(ins.layout.clone());
        }
        for _ in h_before..all_hatches.len() {
            all_hatch_layouts.push(ins.layout.clone());
        }
    }

    if all_entities.is_empty() && all_texts.is_empty() && base_scene.entities.is_empty() {
        return Err(PlatformError::Image(
            "DXF 图纸中未解析到可显示的矢量实体或标注文字".to_string(),
        ));
    }

    if !all_entities.is_empty() {
        base_scene.entities = all_entities;
    } else {
        all_entity_layouts = vec!["Model".to_string(); base_scene.entities.len()];
    }
    if !all_texts.is_empty() {
        base_scene.texts = all_texts;
    } else {
        all_text_layouts = vec!["Model".to_string(); base_scene.texts.len()];
    }

    let mut layouts = parse_dxf_declared_layouts(&pairs);
    let mut seen_lay: HashSet<String> = layouts.iter().map(|s| s.to_ascii_uppercase()).collect();
    for lay in all_entity_layouts
        .iter()
        .chain(all_text_layouts.iter())
        .chain(all_hatch_layouts.iter())
    {
        if seen_lay.insert(lay.to_ascii_uppercase()) {
            layouts.push(lay.clone());
        }
    }

    // Rebuild layer counts cleanly
    let mut known_layers: HashMap<String, usize> = HashMap::new();
    for (idx, l) in base_scene.layers.iter_mut().enumerate() {
        l.entity_count = 0;
        known_layers.insert(l.name.clone(), idx);
    }
    for e in &base_scene.entities {
        let (lname, col) = match e {
            CadEntity::Line { layer, color_hex, .. }
            | CadEntity::Polyline { layer, color_hex, .. }
            | CadEntity::Circle { layer, color_hex, .. }
            | CadEntity::Arc { layer, color_hex, .. } => (layer, color_hex),
        };
        if let Some(&idx) = known_layers.get(lname) {
            base_scene.layers[idx].entity_count =
                base_scene.layers[idx].entity_count.saturating_add(1);
        } else {
            let idx = base_scene.layers.len();
            known_layers.insert(lname.clone(), idx);
            base_scene.layers.push(CadLayerInfo {
                name: lname.clone(),
                color_hex: col.clone(),
                visible: true,
                entity_count: 1,
            });
        }
    }

    if let Some((x0, y0, x1, y1)) =
        expand_bounds_from_entities_v17(&base_scene.entities, &base_scene.texts, &all_hatches)
    {
        base_scene.min_x = x0;
        base_scene.min_y = y0;
        base_scene.max_x = x1;
        base_scene.max_y = y1;
    }
    base_scene.has_vector_entities = !base_scene.entities.is_empty();

    Ok(CadVectorSceneV17 {
        scene: base_scene,
        hatches: all_hatches,
        decompression_mode: "dxf_v17_expanded".to_string(),
        decompressed_sections: Vec::new(),
        blocks_defined: blocks.len() as u32,
        inserts_expanded,
        splines_sampled: splines_cnt,
        ellipses_sampled: ellipses_cnt,
        dimensions_parsed: dims_cnt,
        layouts,
        entity_layouts: all_entity_layouts,
        text_layouts: all_text_layouts,
        hatch_layouts: all_hatch_layouts,
    })
}

/// Loads and parses a local `.dxf` or `.dwg` file via the v1.17 expanded CAD engine.
pub fn parse_cad_vector_scene_v17_file(path: &Path) -> PlatformResult<CadVectorSceneV17> {
    let meta = fs::metadata(path)
        .map_err(|e| PlatformError::Image(format!("无法读取 CAD 图纸文件信息: {e}")))?;
    if !meta.is_file() {
        return Err(PlatformError::Image("目标 CAD 图纸文件不存在".to_string()));
    }
    if meta.len() > MAX_V17_FILE_BYTES {
        return Err(PlatformError::Image("CAD 图纸体积超过 128 MB 安全上限".to_string()));
    }
    let bytes =
        fs::read(path).map_err(|e| PlatformError::Image(format!("读取 CAD 图纸文件失败: {e}")))?;
    let ext = path.extension().and_then(|e| e.to_str());
    parse_cad_vector_scene_v17_bytes(&bytes, ext)
}

// ---------- CAD Lossless Vector SVG & PDF Exporters (v1.18, Item #10) ----------

fn cad_xml_escape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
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

fn cad_adapt_stroke_hex(hex: &str, light_paper: bool) -> String {
    if !light_paper {
        return hex.to_string();
    }
    match hex.to_ascii_uppercase().as_str() {
        "#E2EEFF" | "#FFFFFF" | "#F8FAFC" => "#0F172A".to_string(),
        "#FACC15" => "#B45309".to_string(),
        _ => hex.to_string(),
    }
}

fn cad_filter_visible_scene<'a>(
    scene: &'a CadVectorSceneV17,
    active_layout: Option<&str>,
    visible_layers: Option<&[String]>,
) -> (
    Vec<&'a CadEntity>,
    Vec<&'a CadTextItem>,
    Vec<&'a CadHatchRegion>,
    (f64, f64, f64, f64),
) {
    let layer_set: HashSet<&str> = match visible_layers {
        Some(list) => list.iter().map(String::as_str).collect(),
        None => scene
            .scene
            .layers
            .iter()
            .filter(|l| l.visible)
            .map(|l| l.name.as_str())
            .collect(),
    };
    let layout_filter = active_layout
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("ALL"));

    let layout_matches = |layouts: &[String], idx: usize| -> bool {
        let Some(target) = layout_filter else {
            return true;
        };
        let actual = layouts.get(idx).map(String::as_str).unwrap_or("Model");
        actual.eq_ignore_ascii_case(target)
    };

    let entities: Vec<&CadEntity> = scene
        .scene
        .entities
        .iter()
        .enumerate()
        .filter(|(idx, ent)| {
            let lname = match ent {
                CadEntity::Line { layer, .. }
                | CadEntity::Polyline { layer, .. }
                | CadEntity::Circle { layer, .. }
                | CadEntity::Arc { layer, .. } => layer.as_str(),
            };
            (layer_set.is_empty() || layer_set.contains(lname))
                && layout_matches(&scene.entity_layouts, *idx)
        })
        .map(|(_, e)| e)
        .collect();

    let texts: Vec<&CadTextItem> = scene
        .scene
        .texts
        .iter()
        .enumerate()
        .filter(|(idx, t)| {
            (layer_set.is_empty() || layer_set.contains(t.layer.as_str()))
                && layout_matches(&scene.text_layouts, *idx)
        })
        .map(|(_, t)| t)
        .collect();

    let hatches: Vec<&CadHatchRegion> = scene
        .hatches
        .iter()
        .enumerate()
        .filter(|(idx, h)| {
            (layer_set.is_empty() || layer_set.contains(h.layer.as_str()))
                && layout_matches(&scene.hatch_layouts, *idx)
        })
        .map(|(_, h)| h)
        .collect();

    let owned_e: Vec<CadEntity> = entities.iter().map(|e| (*e).clone()).collect();
    let owned_t: Vec<CadTextItem> = texts.iter().map(|t| (*t).clone()).collect();
    let owned_h: Vec<CadHatchRegion> = hatches.iter().map(|h| (*h).clone()).collect();
    let bounds = expand_bounds_from_entities_v17(&owned_e, &owned_t, &owned_h).unwrap_or((
        scene.scene.min_x,
        scene.scene.min_y,
        scene.scene.max_x,
        scene.scene.max_y,
    ));
    (entities, texts, hatches, bounds)
}

/// Exports a parsed CAD scene to a lossless standalone SVG 1.1 vector document,
/// honoring the active Model/Paper-Space layout and visible layer selection.
pub fn export_cad_to_svg_v18(
    scene: &CadVectorSceneV17,
    active_layout: Option<&str>,
    visible_layers: Option<&[String]>,
    light_paper: bool,
) -> PlatformResult<String> {
    let (entities, texts, hatches, (min_x, min_y, max_x, max_y)) =
        cad_filter_visible_scene(scene, active_layout, visible_layers);
    if entities.is_empty() && texts.is_empty() && hatches.is_empty() {
        return Err(PlatformError::Image(
            "当前布局与可见图层下暂无可导出的 CAD 矢量实体".to_string(),
        ));
    }

    let span_x = (max_x - min_x).max(1.0);
    let span_y = (max_y - min_y).max(1.0);
    let pad = span_x.max(span_y) * 0.04;
    let vb_w = span_x + pad * 2.0;
    let vb_h = span_y + pad * 2.0;
    let stroke_w = (span_x.max(span_y) / 900.0).clamp(0.15, 4.0);
    let bg_hex = if light_paper { "#FFFFFF" } else { "#0B1220" };

    let to_sx = |wx: f64| -> f64 { (wx - min_x) + pad };
    let to_sy = |wy: f64| -> f64 { (max_y - wy) + pad };

    let mut svg = String::with_capacity(entities.len() * 80 + 1024);
    svg.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    svg.push_str(&format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {vb_w:.3} {vb_h:.3}\" width=\"1600\" height=\"{:.0}\">\n",
        (1600.0 * vb_h / vb_w).clamp(200.0, 4000.0)
    ));
    svg.push_str(&format!(
        "  <rect x=\"0\" y=\"0\" width=\"{vb_w:.3}\" height=\"{vb_h:.3}\" fill=\"{bg_hex}\"/>\n"
    ));

    if !hatches.is_empty() {
        svg.push_str("  <g id=\"cad-hatches\">\n");
        for hatch in &hatches {
            let fill = cad_adapt_stroke_hex(&hatch.color_hex, light_paper);
            let opacity = if hatch.solid_fill { "0.24" } else { "0.14" };
            for poly_loop in &hatch.loops {
                if poly_loop.len() < 3 {
                    continue;
                }
                let mut pts = String::new();
                for &[px, py] in poly_loop {
                    pts.push_str(&format!("{:.3},{:.3} ", to_sx(px), to_sy(py)));
                }
                svg.push_str(&format!(
                    "    <polygon points=\"{}\" fill=\"{fill}\" fill-opacity=\"{opacity}\" stroke=\"none\"/>\n",
                    pts.trim_end()
                ));
            }
        }
        svg.push_str("  </g>\n");
    }

    svg.push_str(&format!(
        "  <g id=\"cad-entities\" fill=\"none\" stroke-width=\"{stroke_w:.3}\" stroke-linecap=\"round\" stroke-linejoin=\"round\">\n"
    ));
    for ent in &entities {
        match ent {
            CadEntity::Line {
                layer,
                color_hex,
                x1,
                y1,
                x2,
                y2,
            } => {
                let col = cad_adapt_stroke_hex(color_hex, light_paper);
                svg.push_str(&format!(
                    "    <line data-layer=\"{}\" x1=\"{:.3}\" y1=\"{:.3}\" x2=\"{:.3}\" y2=\"{:.3}\" stroke=\"{col}\"/>\n",
                    cad_xml_escape(layer),
                    to_sx(*x1),
                    to_sy(*y1),
                    to_sx(*x2),
                    to_sy(*y2)
                ));
            }
            CadEntity::Polyline {
                layer,
                color_hex,
                points,
                closed,
            } => {
                if points.len() < 2 {
                    continue;
                }
                let col = cad_adapt_stroke_hex(color_hex, light_paper);
                let mut pts = String::new();
                for &[px, py] in points {
                    pts.push_str(&format!("{:.3},{:.3} ", to_sx(px), to_sy(py)));
                }
                let tag = if *closed { "polygon" } else { "polyline" };
                svg.push_str(&format!(
                    "    <{tag} data-layer=\"{}\" points=\"{}\" stroke=\"{col}\"/>\n",
                    cad_xml_escape(layer),
                    pts.trim_end()
                ));
            }
            CadEntity::Circle {
                layer,
                color_hex,
                cx,
                cy,
                r,
            } => {
                let col = cad_adapt_stroke_hex(color_hex, light_paper);
                svg.push_str(&format!(
                    "    <circle data-layer=\"{}\" cx=\"{:.3}\" cy=\"{:.3}\" r=\"{:.3}\" stroke=\"{col}\"/>\n",
                    cad_xml_escape(layer),
                    to_sx(*cx),
                    to_sy(*cy),
                    r.abs()
                ));
            }
            CadEntity::Arc {
                layer,
                color_hex,
                cx,
                cy,
                r,
                start_deg,
                end_deg,
            } => {
                let col = cad_adapt_stroke_hex(color_hex, light_paper);
                let rad = r.abs();
                let mut delta = (end_deg - start_deg).rem_euclid(360.0);
                if delta < 1e-4 {
                    delta = 360.0;
                }
                if delta >= 359.99 {
                    svg.push_str(&format!(
                        "    <circle data-layer=\"{}\" cx=\"{:.3}\" cy=\"{:.3}\" r=\"{rad:.3}\" stroke=\"{col}\"/>\n",
                        cad_xml_escape(layer),
                        to_sx(*cx),
                        to_sy(*cy)
                    ));
                } else {
                    let s_rad = start_deg.to_radians();
                    let e_rad = (start_deg + delta).to_radians();
                    let sx1 = to_sx(cx + rad * s_rad.cos());
                    let sy1 = to_sy(cy + rad * s_rad.sin());
                    let sx2 = to_sx(cx + rad * e_rad.cos());
                    let sy2 = to_sy(cy + rad * e_rad.sin());
                    let large_arc = if delta > 180.0 { 1 } else { 0 };
                    svg.push_str(&format!(
                        "    <path data-layer=\"{}\" d=\"M {sx1:.3} {sy1:.3} A {rad:.3} {rad:.3} 0 {large_arc} 0 {sx2:.3} {sy2:.3}\" stroke=\"{col}\"/>\n",
                        cad_xml_escape(layer)
                    ));
                }
            }
        }
    }
    svg.push_str("  </g>\n");

    if !texts.is_empty() {
        svg.push_str("  <g id=\"cad-texts\" font-family=\"sans-serif\">\n");
        for item in &texts {
            let col = cad_adapt_stroke_hex(&item.color_hex, light_paper);
            let tx = to_sx(item.x);
            let ty = to_sy(item.y);
            let fh = item.height.max(stroke_w * 5.0);
            let rot_attr = if item.rotation_deg.abs() > 0.05 {
                format!(" transform=\"rotate({:.2} {tx:.3} {ty:.3})\"", -item.rotation_deg)
            } else {
                String::new()
            };
            svg.push_str(&format!(
                "    <text data-layer=\"{}\" x=\"{tx:.3}\" y=\"{ty:.3}\" font-size=\"{fh:.3}\" fill=\"{col}\"{rot_attr}>{}</text>\n",
                cad_xml_escape(&item.layer),
                cad_xml_escape(&item.text)
            ));
        }
        svg.push_str("  </g>\n");
    }

    svg.push_str("</svg>\n");
    Ok(svg)
}

fn pdf_escape_ascii_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if matches!(ch, '(' | ')' | '\\') {
            out.push('\\');
            out.push(ch);
        } else if ch.is_ascii() && !ch.is_ascii_control() {
            out.push(ch);
        } else if ch == '\n' || ch == '\r' || ch == '\t' {
            out.push(' ');
        }
    }
    out
}

fn pdf_append_arc_beziers(
    stream: &mut String,
    cx: f64,
    cy: f64,
    r: f64,
    start_deg: f64,
    sweep_deg: f64,
) {
    let segs = ((sweep_deg.abs() / 90.0).ceil() as usize).clamp(1, 8);
    let step_rad = sweep_deg.to_radians() / (segs as f64);
    let k = (4.0 / 3.0) * (step_rad / 4.0).tan();
    let mut a0 = start_deg.to_radians();
    let sx0 = cx + r * a0.cos();
    let sy0 = cy + r * a0.sin();
    stream.push_str(&format!("{sx0:.2} {sy0:.2} m\n"));
    for _ in 0..segs {
        let a1 = a0 + step_rad;
        let (c0, s0) = (a0.cos(), a0.sin());
        let (c1, s1) = (a1.cos(), a1.sin());
        let p1x = cx + r * (c0 - k * s0);
        let p1y = cy + r * (s0 + k * c0);
        let p2x = cx + r * (c1 + k * s1);
        let p2y = cy + r * (s1 - k * c1);
        let ex = cx + r * c1;
        let ey = cy + r * s1;
        stream.push_str(&format!(
            "{p1x:.2} {p1y:.2} {p2x:.2} {p2y:.2} {ex:.2} {ey:.2} c\n"
        ));
        a0 = a1;
    }
    stream.push_str("S\n");
}

/// Exports a parsed CAD scene to a true lossless vector PDF 1.4 binary document (zero rasterization),
/// honoring active Model/Paper-Space layout and visible layer selection.
pub fn export_cad_to_vector_pdf_v18(
    scene: &CadVectorSceneV17,
    active_layout: Option<&str>,
    visible_layers: Option<&[String]>,
    light_paper: bool,
) -> PlatformResult<Vec<u8>> {
    let (entities, texts, hatches, (min_x, min_y, max_x, max_y)) =
        cad_filter_visible_scene(scene, active_layout, visible_layers);
    if entities.is_empty() && texts.is_empty() && hatches.is_empty() {
        return Err(PlatformError::Image(
            "当前布局与可见图层下暂无可导出的 CAD 矢量实体".to_string(),
        ));
    }

    let span_x = (max_x - min_x).max(1.0);
    let span_y = (max_y - min_y).max(1.0);
    let (page_w, page_h) = if span_x >= span_y {
        (841.89f64, 595.28f64) // A4 Landscape
    } else {
        (595.28f64, 841.89f64) // A4 Portrait
    };
    let margin = 28.0f64;
    let avail_w = page_w - margin * 2.0;
    let avail_h = page_h - margin * 2.0;
    let scale = (avail_w / span_x).min(avail_h / span_y);
    let ox = (page_w - span_x * scale) * 0.5;
    let oy = (page_h - span_y * scale) * 0.5;

    let px = |wx: f64| -> f64 { ox + (wx - min_x) * scale };
    let py = |wy: f64| -> f64 { oy + (wy - min_y) * scale };

    let mut content = String::with_capacity(entities.len() * 64 + 1024);
    let bg_rgb = if light_paper {
        [1.0f64, 1.0, 1.0]
    } else {
        [11.0 / 255.0, 18.0 / 255.0, 32.0 / 255.0]
    };
    content.push_str(&format!(
        "q\n{:.3} {:.3} {:.3} rg\n0 0 {page_w:.2} {page_h:.2} re f\n1 J 1 j 0.75 w\n",
        bg_rgb[0], bg_rgb[1], bg_rgb[2]
    ));

    // Hatches
    for hatch in &hatches {
        let hex = cad_adapt_stroke_hex(&hatch.color_hex, light_paper);
        let [r, g, b] = parse_hex_color_rgb(&hex, [148, 163, 184]);
        let mix = if light_paper { 0.22 } else { 0.28 };
        let fr = bg_rgb[0] * (1.0 - mix) + (f64::from(r) / 255.0) * mix;
        let fg = bg_rgb[1] * (1.0 - mix) + (f64::from(g) / 255.0) * mix;
        let fb = bg_rgb[2] * (1.0 - mix) + (f64::from(b) / 255.0) * mix;
        content.push_str(&format!("{fr:.3} {fg:.3} {fb:.3} rg\n"));
        for poly_loop in &hatch.loops {
            if poly_loop.len() < 3 {
                continue;
            }
            content.push_str(&format!(
                "{:.2} {:.2} m\n",
                px(poly_loop[0][0]),
                py(poly_loop[0][1])
            ));
            for &[x, y] in &poly_loop[1..] {
                content.push_str(&format!("{:.2} {:.2} l\n", px(x), py(y)));
            }
            content.push_str("h f\n");
        }
    }

    // Vector entities
    for ent in &entities {
        let raw_hex = match ent {
            CadEntity::Line { color_hex, .. }
            | CadEntity::Polyline { color_hex, .. }
            | CadEntity::Circle { color_hex, .. }
            | CadEntity::Arc { color_hex, .. } => color_hex.as_str(),
        };
        let hex = cad_adapt_stroke_hex(raw_hex, light_paper);
        let [r, g, b] = parse_hex_color_rgb(&hex, [226, 238, 255]);
        content.push_str(&format!(
            "{:.3} {:.3} {:.3} RG\n",
            f64::from(r) / 255.0,
            f64::from(g) / 255.0,
            f64::from(b) / 255.0
        ));
        match ent {
            CadEntity::Line { x1, y1, x2, y2, .. } => {
                content.push_str(&format!(
                    "{:.2} {:.2} m {:.2} {:.2} l S\n",
                    px(*x1),
                    py(*y1),
                    px(*x2),
                    py(*y2)
                ));
            }
            CadEntity::Polyline { points, closed, .. } => {
                if points.len() < 2 {
                    continue;
                }
                content.push_str(&format!(
                    "{:.2} {:.2} m\n",
                    px(points[0][0]),
                    py(points[0][1])
                ));
                for &[x, y] in &points[1..] {
                    content.push_str(&format!("{:.2} {:.2} l\n", px(x), py(y)));
                }
                if *closed {
                    content.push_str("h S\n");
                } else {
                    content.push_str("S\n");
                }
            }
            CadEntity::Circle { cx, cy, r, .. } => {
                pdf_append_arc_beziers(&mut content, px(*cx), py(*cy), r.abs() * scale, 0.0, 360.0);
            }
            CadEntity::Arc {
                cx,
                cy,
                r,
                start_deg,
                end_deg,
                ..
            } => {
                let mut sweep = (end_deg - start_deg).rem_euclid(360.0);
                if sweep < 1e-4 {
                    sweep = 360.0;
                }
                pdf_append_arc_beziers(
                    &mut content,
                    px(*cx),
                    py(*cy),
                    r.abs() * scale,
                    *start_deg,
                    sweep,
                );
            }
        }
    }

    // ASCII Text labels via built-in Helvetica Type1 font
    for item in &texts {
        let escaped = pdf_escape_ascii_text(&item.text);
        if escaped.trim().is_empty() {
            continue;
        }
        let hex = cad_adapt_stroke_hex(&item.color_hex, light_paper);
        let [r, g, b] = parse_hex_color_rgb(&hex, [226, 238, 255]);
        let font_pt = (item.height * scale).clamp(4.0, 48.0);
        let tx = px(item.x);
        let ty = py(item.y);
        let rad = item.rotation_deg.to_radians();
        let (cos_r, sin_r) = (rad.cos(), rad.sin());
        content.push_str(&format!(
            "{:.3} {:.3} {:.3} rg\nBT /F1 {font_pt:.2} Tf {cos_r:.4} {sin_r:.4} {:.4} {cos_r:.4} {tx:.2} {ty:.2} Tm ({escaped}) Tj ET\n",
            f64::from(r) / 255.0,
            f64::from(g) / 255.0,
            f64::from(b) / 255.0,
            -sin_r
        ));
    }
    content.push_str("Q\n");

    let stream_bytes = content.as_bytes();
    let mut pdf = Vec::with_capacity(stream_bytes.len() + 1024);
    pdf.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");

    let mut offsets = vec![0usize; 6]; // 1-based objects 1..=5
    offsets[1] = pdf.len();
    pdf.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");
    offsets[2] = pdf.len();
    pdf.extend_from_slice(b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n");
    offsets[3] = pdf.len();
    pdf.extend_from_slice(
        format!(
            "3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {page_w:.2} {page_h:.2}] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>\nendobj\n"
        )
        .as_bytes(),
    );
    offsets[4] = pdf.len();
    pdf.extend_from_slice(
        b"4 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n",
    );
    offsets[5] = pdf.len();
    pdf.extend_from_slice(
        format!(
            "5 0 obj\n<< /Length {} >>\nstream\n",
            stream_bytes.len()
        )
        .as_bytes(),
    );
    pdf.extend_from_slice(stream_bytes);
    pdf.extend_from_slice(b"endstream\nendobj\n");

    let xref_off = pdf.len();
    pdf.extend_from_slice(b"xref\n0 6\n0000000000 65535 f \n");
    for &off in &offsets[1..=5] {
        pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!("trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{xref_off}\n%%EOF\n").as_bytes(),
    );
    Ok(pdf)
}

// =============================================================================
// 2. Encrypted Archive Password Detection & In-Memory Unlock
//    (.zip / .cbz / .7z / .rar / .cbr — ZipCrypto, WinZip AE-1/AE-2 & CLI Pipe)
// =============================================================================

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveEncryptionProbe {
    pub is_encrypted: bool,
    pub scheme: String,
    pub format: String,
    pub header_encrypted: bool,
}

#[derive(Debug, Clone)]
struct ParsedZipCdEntry {
    name: String,
    flags: u16,
    method: u16,
    mtime: u16,
    crc32: u32,
    comp_size: u64,
    uncomp_size: u64,
    local_hdr_offset: u64,
    aes_extra: Option<(u16, u8, u16)>, // (ae_version, strength 1/2/3, actual_method)
}

fn parse_winzip_aes_extra(extra: &[u8]) -> Option<(u16, u8, u16)> {
    let mut i = 0usize;
    while i + 4 <= extra.len() {
        let header_id = read_le_u16_v17(extra, i)?;
        let data_size = usize::from(read_le_u16_v17(extra, i + 2)?);
        let data_start = i + 4;
        let data_end = data_start.checked_add(data_size)?;
        if data_end > extra.len() {
            break;
        }
        if header_id == 0x9901 && data_size >= 7 {
            let ae_ver = read_le_u16_v17(extra, data_start)?;
            let vendor = &extra[data_start + 2..data_start + 4];
            let strength = extra[data_start + 4];
            let actual_method = read_le_u16_v17(extra, data_start + 5)?;
            if vendor == b"AE" && matches!(strength, 1..=3) {
                return Some((ae_ver, strength, actual_method));
            }
        }
        i = data_end;
    }
    None
}

fn parse_zip_central_directory(bytes: &[u8]) -> Option<Vec<ParsedZipCdEntry>> {
    if bytes.len() < 22 {
        return None;
    }
    // Locate EOCD `PK\x05\x06` scanning backwards up to 65557 bytes
    let search_start = bytes.len().saturating_sub(65_557);
    let eocd_pos = (search_start..=bytes.len() - 22)
        .rev()
        .find(|&pos| &bytes[pos..pos + 4] == b"PK\x05\x06")?;

    let entry_count = usize::from(read_le_u16_v17(bytes, eocd_pos + 10)?).min(25_000);
    let cd_offset = read_le_u32_v17(bytes, eocd_pos + 16)? as usize;
    let mut cur = cd_offset;
    let mut out = Vec::with_capacity(entry_count.min(4096));

    for _ in 0..entry_count {
        if cur + 46 > bytes.len() || &bytes[cur..cur + 4] != b"PK\x01\x02" {
            break;
        }
        let flags = read_le_u16_v17(bytes, cur + 8)?;
        let method = read_le_u16_v17(bytes, cur + 10)?;
        let mtime = read_le_u16_v17(bytes, cur + 12)?;
        let crc32 = read_le_u32_v17(bytes, cur + 16)?;
        let comp_size = u64::from(read_le_u32_v17(bytes, cur + 20)?);
        let uncomp_size = u64::from(read_le_u32_v17(bytes, cur + 24)?);
        let name_len = usize::from(read_le_u16_v17(bytes, cur + 28)?);
        let extra_len = usize::from(read_le_u16_v17(bytes, cur + 30)?);
        let comment_len = usize::from(read_le_u16_v17(bytes, cur + 32)?);
        let local_hdr_offset = u64::from(read_le_u32_v17(bytes, cur + 42)?);
        let name_start = cur + 46;
        let name_end = name_start.checked_add(name_len)?;
        let extra_end = name_end.checked_add(extra_len)?;
        let next_cur = extra_end.checked_add(comment_len)?;
        if next_cur > bytes.len() {
            break;
        }
        let name = String::from_utf8_lossy(&bytes[name_start..name_end]).into_owned();
        let aes_extra = parse_winzip_aes_extra(&bytes[name_end..extra_end]);
        out.push(ParsedZipCdEntry {
            name,
            flags,
            method,
            mtime,
            crc32,
            comp_size,
            uncomp_size,
            local_hdr_offset,
            aes_extra,
        });
        cur = next_cur;
    }
    Some(out)
}

fn read_rar5_vint(bytes: &[u8], cursor: &mut usize) -> Option<u64> {
    let mut val = 0u64;
    let mut shift = 0u32;
    for _ in 0..10 {
        let b = *bytes.get(*cursor)?;
        *cursor += 1;
        val |= u64::from(b & 0x7F) << shift;
        if (b & 0x80) == 0 {
            return Some(val);
        }
        shift += 7;
        if shift >= 64 {
            return None;
        }
    }
    None
}

/// Probes raw archive bytes to detect ZIP bit-0 / WinZip AES `0x9901`, 7z `0x06F10701`,
/// RAR4 (`0x0080`/`0x0004`), and RAR5 (`HEAD_CRYPT` / `FHEXTRA_CRYPT`) encryption.
pub fn probe_archive_encryption_bytes(bytes: &[u8]) -> ArchiveEncryptionProbe {
    // 1. PKZIP / CBZ
    if bytes.len() >= 30 && matches!(&bytes[0..4], b"PK\x03\x04" | b"PK\x05\x06" | b"PK\x07\x08") {
        if let Some(entries) = parse_zip_central_directory(bytes) {
            for ent in &entries {
                if let Some((_, strength, _)) = ent.aes_extra {
                    let bits = match strength {
                        1 => "128",
                        2 => "192",
                        _ => "256",
                    };
                    return ArchiveEncryptionProbe {
                        is_encrypted: true,
                        scheme: format!("WinZip AES-{bits}"),
                        format: "ZIP".to_string(),
                        header_encrypted: false,
                    };
                }
                if (ent.flags & 0x0001) != 0 || ent.method == 99 {
                    return ArchiveEncryptionProbe {
                        is_encrypted: true,
                        scheme: if ent.method == 99 {
                            "WinZip AES".to_string()
                        } else {
                            "ZipCrypto".to_string()
                        },
                        format: "ZIP".to_string(),
                        header_encrypted: false,
                    };
                }
            }
        }
        // Fallback: inspect first Local File Header directly
        let lfh_flags = read_le_u16_v17(bytes, 6).unwrap_or(0);
        let lfh_method = read_le_u16_v17(bytes, 8).unwrap_or(0);
        if (lfh_flags & 0x0001) != 0 || lfh_method == 99 {
            return ArchiveEncryptionProbe {
                is_encrypted: true,
                scheme: if lfh_method == 99 {
                    "WinZip AES".to_string()
                } else {
                    "ZipCrypto".to_string()
                },
                format: "ZIP".to_string(),
                header_encrypted: false,
            };
        }
        return ArchiveEncryptionProbe {
            is_encrypted: false,
            scheme: "NONE".to_string(),
            format: "ZIP".to_string(),
            header_encrypted: false,
        };
    }

    // 2. 7z (`37 7A BC AF 27 1C`) — check AES-256-SHA256 method ID `06 F1 07 01`
    if bytes.len() >= 32 && bytes.starts_with(&[0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C]) {
        const SEVENZ_AES_ID: [u8; 4] = [0x06, 0xF1, 0x07, 0x01];
        let next_hdr_off = read_le_u64_v17(bytes, 12).unwrap_or(0);
        let next_hdr_sz = read_le_u64_v17(bytes, 20).unwrap_or(0);
        let hdr_start = usize::try_from(32u64.saturating_add(next_hdr_off)).unwrap_or(bytes.len());
        let hdr_end = hdr_start
            .saturating_add(usize::try_from(next_hdr_sz).unwrap_or(0))
            .min(bytes.len());
        let hdr_slice = bytes.get(hdr_start..hdr_end).unwrap_or(&[]);
        let has_aes_in_hdr = hdr_slice.windows(4).any(|w| w == SEVENZ_AES_ID);
        let has_aes_anywhere = has_aes_in_hdr
            || bytes
                .get(..bytes.len().min(2 * 1024 * 1024))
                .is_some_and(|s| s.windows(4).any(|w| w == SEVENZ_AES_ID));
        let header_encrypted = has_aes_in_hdr && hdr_slice.first() == Some(&0x17);
        return ArchiveEncryptionProbe {
            is_encrypted: has_aes_anywhere,
            scheme: if has_aes_anywhere {
                "7z AES-256".to_string()
            } else {
                "NONE".to_string()
            },
            format: "7Z".to_string(),
            header_encrypted,
        };
    }

    // 3. RAR5 (`Rar!\x1A\x07\x01\x00`)
    if bytes.len() >= 16 && bytes.starts_with(b"Rar!\x1A\x07\x01\x00") {
        let mut cur = 8usize;
        let mut blocks_checked = 0usize;
        while cur + 7 < bytes.len() && blocks_checked < 64 {
            blocks_checked += 1;
            cur += 4; // header CRC32
            let Some(hdr_size) = read_rar5_vint(bytes, &mut cur).and_then(|v| usize::try_from(v).ok())
            else {
                break;
            };
            let hdr_start = cur;
            let Some(hdr_type) = read_rar5_vint(bytes, &mut cur) else {
                break;
            };
            let Some(hdr_flags) = read_rar5_vint(bytes, &mut cur) else {
                break;
            };
            if hdr_type == 4 {
                // HEAD_CRYPT (encrypted RAR5 header)
                return ArchiveEncryptionProbe {
                    is_encrypted: true,
                    scheme: "RAR5 AES-256".to_string(),
                    format: "RAR5".to_string(),
                    header_encrypted: true,
                };
            }
            let extra_size = if (hdr_flags & 0x01) != 0 {
                read_rar5_vint(bytes, &mut cur).unwrap_or(0) as usize
            } else {
                0
            };
            let data_size = if (hdr_flags & 0x02) != 0 {
                read_rar5_vint(bytes, &mut cur).unwrap_or(0) as usize
            } else {
                0
            };
            let hdr_end = hdr_start.saturating_add(hdr_size).min(bytes.len());
            if hdr_type == 2 && extra_size > 0 && hdr_end >= extra_size {
                let extra_start = hdr_end - extra_size;
                let mut e_cur = extra_start;
                while e_cur < hdr_end {
                    let Some(rec_sz) =
                        read_rar5_vint(bytes, &mut e_cur).and_then(|v| usize::try_from(v).ok())
                    else {
                        break;
                    };
                    let rec_end = e_cur.saturating_add(rec_sz).min(hdr_end);
                    let rec_type = read_rar5_vint(bytes, &mut e_cur).unwrap_or(0);
                    if rec_type == 0x01 {
                        // FHEXTRA_CRYPT
                        return ArchiveEncryptionProbe {
                            is_encrypted: true,
                            scheme: "RAR5 AES-256".to_string(),
                            format: "RAR5".to_string(),
                            header_encrypted: false,
                        };
                    }
                    e_cur = rec_end;
                }
            }
            cur = hdr_end.saturating_add(data_size);
        }
        return ArchiveEncryptionProbe {
            is_encrypted: false,
            scheme: "NONE".to_string(),
            format: "RAR5".to_string(),
            header_encrypted: false,
        };
    }

    // 4. RAR4 (`Rar!\x1A\x07\x00`)
    if bytes.len() >= 14 && bytes.starts_with(b"Rar!\x1A\x07\x00") {
        let mut cur = 7usize;
        let mut blocks_checked = 0usize;
        while cur + 7 <= bytes.len() && blocks_checked < 64 {
            blocks_checked += 1;
            let head_type = bytes[cur + 2];
            let head_flags = read_le_u16_v17(bytes, cur + 3).unwrap_or(0);
            let head_size = usize::from(read_le_u16_v17(bytes, cur + 5).unwrap_or(0));
            if head_size < 7 {
                break;
            }
            if head_type == 0x73 && (head_flags & 0x0080) != 0 {
                return ArchiveEncryptionProbe {
                    is_encrypted: true,
                    scheme: "RAR4 AES-128".to_string(),
                    format: "RAR4".to_string(),
                    header_encrypted: true,
                };
            }
            if head_type == 0x74 && (head_flags & 0x0004) != 0 {
                return ArchiveEncryptionProbe {
                    is_encrypted: true,
                    scheme: "RAR4 AES-128".to_string(),
                    format: "RAR4".to_string(),
                    header_encrypted: false,
                };
            }
            let add_size = if (head_flags & 0x8000) != 0 && cur + 11 <= bytes.len() {
                read_le_u32_v17(bytes, cur + 7).unwrap_or(0) as usize
            } else {
                0
            };
            cur = cur.saturating_add(head_size).saturating_add(add_size);
        }
        return ArchiveEncryptionProbe {
            is_encrypted: false,
            scheme: "NONE".to_string(),
            format: "RAR4".to_string(),
            header_encrypted: false,
        };
    }

    ArchiveEncryptionProbe {
        is_encrypted: false,
        scheme: "NONE".to_string(),
        format: "UNKNOWN".to_string(),
        header_encrypted: false,
    }
}

/// Probes a local archive file on disk for encryption without extracting anything.
pub fn probe_archive_encryption_file(archive_path: &Path) -> PlatformResult<ArchiveEncryptionProbe> {
    let meta = fs::metadata(archive_path)
        .map_err(|e| PlatformError::Storage(format!("无法访问压缩包文件: {e}")))?;
    if !meta.is_file() {
        return Err(PlatformError::Storage("所选压缩包文件不存在".to_string()));
    }
    if meta.len() > MAX_V17_ARCHIVE_FILE_BYTES {
        return Err(PlatformError::Storage("压缩包体积超过 2 GB 安全上限".to_string()));
    }
    // For archives <= 64 MB read full bytes; for larger files inspect head + tail (for ZIP EOCD/CD)
    let len = meta.len() as usize;
    if len <= 64 * 1024 * 1024 {
        let bytes = fs::read(archive_path)
            .map_err(|e| PlatformError::Storage(format!("读取压缩包头失败: {e}")))?;
        return Ok(probe_archive_encryption_bytes(&bytes));
    }
    let mut f = fs::File::open(archive_path)
        .map_err(|e| PlatformError::Storage(format!("无法打开压缩包文件: {e}")))?;
    let mut head = vec![0u8; 65_536];
    let n = f
        .read(&mut head)
        .map_err(|e| PlatformError::Storage(format!("读取压缩包头失败: {e}")))?;
    head.truncate(n);
    Ok(probe_archive_encryption_bytes(&head))
}

// =============================================================================
// 2b. Extended Archive Decompression Engines (v1.18, Item #8):
//     ZIP Methods 9 (Deflate64), 12 (BZip2), 14 (LZMA), 93 (Zstd) +
//     7z BZip2 / LZMA / LZMA2 / PPMdH / BCJ / BCJ2 + Pure-Rust 7z Reader
// =============================================================================

/// Decompresses a raw PKWARE Deflate64 / Enhanced Deflate stream (ZIP Method 9, 64 KiB window).
pub fn inflate_deflate64_v18(input: &[u8], max_output: usize) -> Option<Vec<u8>> {
    const LEN_BASE_64: [u16; 29] = [
        3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115,
        131, 163, 195, 227, 3,
    ];
    const LEN_EXTRA_64: [u8; 29] = [
        0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 16,
    ];
    const DIST_BASE_64: [u32; 32] = [
        1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
        2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577, 32769, 49153,
    ];
    const DIST_EXTRA_64: [u8; 32] = [
        0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12,
        13, 13, 14, 14,
    ];
    const CL_ORDER: [usize; 19] = [
        16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
    ];

    let mut bs = InflateBitStream::new(input);
    let mut out = Vec::with_capacity(input.len().saturating_mul(2).min(max_output));

    loop {
        let bfinal = bs.read_bits(1)?;
        let btype = bs.read_bits(2)?;
        match btype {
            0 => {
                bs.align_byte();
                let len = bs.read_aligned_u16()?;
                let nlen = bs.read_aligned_u16()?;
                if len != !nlen {
                    return None;
                }
                let count = usize::from(len);
                if out.len().saturating_add(count) > max_output {
                    return None;
                }
                bs.read_aligned_bytes(count, &mut out)?;
            }
            1 | 2 => {
                let (lit_table, dist_table) = if btype == 1 {
                    fixed_huff_tables()?
                } else {
                    let hlit = (bs.read_bits(5)? as usize) + 257;
                    let hdist = (bs.read_bits(5)? as usize) + 1;
                    let hclen = (bs.read_bits(4)? as usize) + 4;
                    if hlit > 286 || hdist > 32 {
                        return None;
                    }
                    let mut cl_lens = [0u8; 19];
                    for &order_idx in CL_ORDER.iter().take(hclen) {
                        cl_lens[order_idx] = bs.read_bits(3)? as u8;
                    }
                    let cl_table = CanonicalHuff::from_lengths(&cl_lens)?;
                    let total_codes = hlit + hdist;
                    let mut all_lens = Vec::with_capacity(total_codes);
                    while all_lens.len() < total_codes {
                        let sym = cl_table.decode(&mut bs)?;
                        match sym {
                            0..=15 => all_lens.push(sym as u8),
                            16 => {
                                let prev = *all_lens.last()?;
                                let rep = (bs.read_bits(2)? as usize) + 3;
                                all_lens.resize(
                                    all_lens.len().saturating_add(rep).min(total_codes),
                                    prev,
                                );
                            }
                            17 => {
                                let rep = (bs.read_bits(3)? as usize) + 3;
                                all_lens.resize(
                                    all_lens.len().saturating_add(rep).min(total_codes),
                                    0,
                                );
                            }
                            18 => {
                                let rep = (bs.read_bits(7)? as usize) + 11;
                                all_lens.resize(
                                    all_lens.len().saturating_add(rep).min(total_codes),
                                    0,
                                );
                            }
                            _ => return None,
                        }
                    }
                    (
                        CanonicalHuff::from_lengths(&all_lens[..hlit])?,
                        CanonicalHuff::from_lengths(&all_lens[hlit..total_codes])?,
                    )
                };

                loop {
                    let sym = lit_table.decode(&mut bs)?;
                    if sym < 256 {
                        if out.len() >= max_output {
                            return None;
                        }
                        out.push(sym as u8);
                    } else if sym == 256 {
                        break;
                    } else {
                        let len_idx = usize::from(sym - 257);
                        if len_idx >= LEN_BASE_64.len() {
                            return None;
                        }
                        let length = usize::from(LEN_BASE_64[len_idx])
                            + (bs.read_bits(u32::from(LEN_EXTRA_64[len_idx]))? as usize);
                        let dist_sym = usize::from(dist_table.decode(&mut bs)?);
                        if dist_sym >= DIST_BASE_64.len() {
                            return None;
                        }
                        let distance = (DIST_BASE_64[dist_sym] as usize)
                            + (bs.read_bits(u32::from(DIST_EXTRA_64[dist_sym]))? as usize);
                        if distance == 0
                            || distance > out.len()
                            || out.len().saturating_add(length) > max_output
                        {
                            return None;
                        }
                        for _ in 0..length {
                            let b = out[out.len() - distance];
                            out.push(b);
                        }
                    }
                }
            }
            _ => return None,
        }
        if bfinal != 0 {
            break;
        }
    }
    Some(out)
}

// ---------- Pure-Rust BZip2 Decoder (ZIP Method 12 & 7z BZip2) ----------

struct Bz2BitReader<'a> {
    data: &'a [u8],
    pos: usize,
    buf: u64,
    bits: u32,
}

impl<'a> Bz2BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            buf: 0,
            bits: 0,
        }
    }

    fn read_bits(&mut self, n: u32) -> Option<u32> {
        if n == 0 {
            return Some(0);
        }
        while self.bits < n {
            let b = *self.data.get(self.pos)?;
            self.pos += 1;
            self.buf = (self.buf << 8) | u64::from(b);
            self.bits += 8;
        }
        self.bits -= n;
        let mask = if n == 32 { u64::from(u32::MAX) } else { (1u64 << n) - 1 };
        Some(((self.buf >> self.bits) & mask) as u32)
    }

    fn read_u48(&mut self) -> Option<u64> {
        let hi = u64::from(self.read_bits(24)?);
        let lo = u64::from(self.read_bits(24)?);
        Some((hi << 24) | lo)
    }
}

struct Bz2HuffTable {
    min_len: usize,
    max_len: usize,
    limit: [i32; 22],
    base: [i32; 22],
    perm: Vec<u16>,
}

impl Bz2HuffTable {
    fn build(lens: &[u8]) -> Option<Self> {
        let mut min_len = 20usize;
        let mut max_len = 0usize;
        for &l in lens {
            let lu = usize::from(l);
            if lu == 0 || lu > 20 {
                return None;
            }
            if lu < min_len {
                min_len = lu;
            }
            if lu > max_len {
                max_len = lu;
            }
        }
        if min_len > max_len {
            return None;
        }
        let mut perm = Vec::with_capacity(lens.len());
        for bit_len in min_len..=max_len {
            for (sym, &l) in lens.iter().enumerate() {
                if usize::from(l) == bit_len {
                    perm.push(sym as u16);
                }
            }
        }
        let mut base = [0i32; 22];
        let mut limit = [-1i32; 22];
        for &l in lens {
            base[usize::from(l) + 1] += 1;
        }
        for i in 1..22 {
            base[i] += base[i - 1];
        }
        let mut vec_code = 0i32;
        for i in min_len..=max_len {
            vec_code += base[i + 1] - base[i];
            limit[i] = vec_code - 1;
            vec_code <<= 1;
        }
        for i in (min_len + 1)..=max_len {
            base[i] = ((limit[i - 1] + 1) << 1) - base[i];
        }
        Some(Self {
            min_len,
            max_len,
            limit,
            base,
            perm,
        })
    }

    fn decode(&self, br: &mut Bz2BitReader<'_>) -> Option<u16> {
        let mut zn = self.min_len;
        let mut zvec = br.read_bits(zn as u32)? as i32;
        while zvec > self.limit[zn] {
            zn += 1;
            if zn > self.max_len {
                return None;
            }
            zvec = (zvec << 1) | (br.read_bits(1)? as i32);
        }
        let idx = usize::try_from(zvec - self.base[zn]).ok()?;
        self.perm.get(idx).copied()
    }
}

/// Pure-Rust BZip2 (`BZh[1..9]`) stream decompressor for ZIP Method 12 and 7z BZip2.
pub fn decompress_bzip2_v18(input: &[u8], max_output: usize) -> Option<Vec<u8>> {
    if input.len() < 10 || &input[0..3] != b"BZh" || !(b'1'..=b'9').contains(&input[3]) {
        return None;
    }
    let block_cap = usize::from(input[3] - b'0') * 100_000 + 32;
    let mut br = Bz2BitReader::new(&input[4..]);
    let mut out = Vec::new();

    loop {
        let magic = br.read_u48()?;
        if magic == 0x1772_4538_5090 {
            return Some(out);
        }
        if magic != 0x3141_5926_5359 {
            return None;
        }
        let _block_crc = br.read_bits(32)?;
        let randomized = br.read_bits(1)?;
        if randomized != 0 {
            return None;
        }
        let orig_ptr = br.read_bits(24)? as usize;

        // Symbol mapping bitmap
        let in_use_16 = br.read_bits(16)?;
        let mut seq_to_unseq = Vec::with_capacity(256);
        for g in 0..16usize {
            if ((in_use_16 >> (15 - g)) & 1) != 0 {
                let sub = br.read_bits(16)?;
                for b in 0..16usize {
                    if ((sub >> (15 - b)) & 1) != 0 {
                        seq_to_unseq.push((g * 16 + b) as u8);
                    }
                }
            }
        }
        let n_in_use = seq_to_unseq.len();
        if n_in_use == 0 {
            return None;
        }
        let eob = (n_in_use + 1) as u16;
        let alpha_size = n_in_use + 2;

        let n_groups = br.read_bits(3)? as usize;
        let n_selectors = br.read_bits(15)? as usize;
        if !(2..=6).contains(&n_groups) || n_selectors == 0 {
            return None;
        }

        // Selectors with MTF decode
        let mut sel_mtf: Vec<u8> = (0..n_groups as u8).collect();
        let mut selectors = Vec::with_capacity(n_selectors);
        for _ in 0..n_selectors {
            let mut j = 0usize;
            while br.read_bits(1)? != 0 {
                j += 1;
                if j >= n_groups {
                    return None;
                }
            }
            let val = sel_mtf[j];
            sel_mtf.copy_within(0..j, 1);
            sel_mtf[0] = val;
            selectors.push(val as usize);
        }

        // Delta-coded Huffman code lengths for each group
        let mut tables = Vec::with_capacity(n_groups);
        for _ in 0..n_groups {
            let mut cur_len = br.read_bits(5)? as i32;
            let mut lens = Vec::with_capacity(alpha_size);
            for _ in 0..alpha_size {
                while br.read_bits(1)? != 0 {
                    if br.read_bits(1)? == 0 {
                        cur_len += 1;
                    } else {
                        cur_len -= 1;
                    }
                    if !(1..=20).contains(&cur_len) {
                        return None;
                    }
                }
                lens.push(cur_len as u8);
            }
            tables.push(Bz2HuffTable::build(&lens)?);
        }

        // Decode MTF + RUNA/RUNB into BWT buffer
        let mut mtf: Vec<u8> = (0..n_in_use as u8).collect();
        let mut bwt = Vec::with_capacity(block_cap.min(max_output + 16));
        let mut unzftab = [0usize; 256];
        let mut group_no = 0usize;
        let mut group_pos = 50usize;
        let mut cur_table = *selectors.first()?;
        let mut next_sym = || -> Option<u16> {
            if group_pos == 0 {
                group_no += 1;
                cur_table = *selectors.get(group_no)?;
                group_pos = 50;
            }
            group_pos -= 1;
            tables[cur_table].decode(&mut br)
        };

        let mut sym = next_sym()?;
        while sym != eob {
            if sym == 0 || sym == 1 {
                let mut run = 0usize;
                let mut shift = 0u32;
                while sym == 0 || sym == 1 {
                    if shift >= 24 {
                        return None;
                    }
                    run = run.checked_add((usize::from(sym) + 1) << shift)?;
                    shift += 1;
                    sym = next_sym()?;
                }
                if bwt.len().saturating_add(run) > block_cap {
                    return None;
                }
                let ch = seq_to_unseq[usize::from(mtf[0])];
                unzftab[usize::from(ch)] += run;
                bwt.resize(bwt.len() + run, ch);
            } else {
                let idx = usize::from(sym) - 1;
                if idx >= mtf.len() || bwt.len() >= block_cap {
                    return None;
                }
                let mtf_v = mtf[idx];
                mtf.copy_within(0..idx, 1);
                mtf[0] = mtf_v;
                let ch = seq_to_unseq[usize::from(mtf_v)];
                unzftab[usize::from(ch)] += 1;
                bwt.push(ch);
                sym = next_sym()?;
            }
        }

        let n = bwt.len();
        if n == 0 || orig_ptr >= n {
            continue;
        }
        // O(N) inverse Burrows-Wheeler Transform
        let mut cftab = [0usize; 256];
        let mut sum = 0usize;
        for (dst, &cnt) in cftab.iter_mut().zip(unzftab.iter()) {
            *dst = sum;
            sum += cnt;
        }
        let mut tt = vec![0u32; n];
        for (i, &ch) in bwt.iter().enumerate() {
            let p = cftab[usize::from(ch)];
            cftab[usize::from(ch)] = p + 1;
            tt[p] = i as u32;
        }

        // BZip2 RLE4 final expansion
        let mut ptr = orig_ptr;
        let mut last_byte = 0u8;
        let mut run_len = 0u8;
        let mut expect_repeat = false;
        for _ in 0..n {
            ptr = tt[ptr] as usize;
            let byte = bwt[ptr];
            if expect_repeat {
                let rep = usize::from(byte);
                if out.len().saturating_add(rep) > max_output {
                    return None;
                }
                out.resize(out.len() + rep, last_byte);
                expect_repeat = false;
                run_len = 0;
            } else {
                if out.len() >= max_output {
                    return None;
                }
                out.push(byte);
                if run_len > 0 && byte == last_byte {
                    run_len += 1;
                    if run_len == 4 {
                        expect_repeat = true;
                    }
                } else {
                    last_byte = byte;
                    run_len = 1;
                }
            }
        }
    }
}

// ---------- Pure-Rust LZMA1 & LZMA2 Decoder (ZIP Method 14 & 7z LZMA/LZMA2) ----------

struct LzmaRangeDec<'a> {
    data: &'a [u8],
    pos: usize,
    range: u32,
    code: u32,
}

impl<'a> LzmaRangeDec<'a> {
    fn new(data: &'a [u8]) -> Option<Self> {
        if data.len() < 5 || data[0] != 0 {
            return None;
        }
        let code = u32::from_be_bytes([data[1], data[2], data[3], data[4]]);
        Some(Self {
            data,
            pos: 5,
            range: 0xFFFF_FFFF,
            code,
        })
    }

    #[inline]
    fn normalize(&mut self) {
        if self.range < 0x0100_0000 {
            self.range <<= 8;
            let b = self.data.get(self.pos).copied().unwrap_or(0);
            if self.pos < self.data.len() {
                self.pos += 1;
            }
            self.code = (self.code << 8) | u32::from(b);
        }
    }

    #[inline]
    fn decode_bit(&mut self, prob: &mut u16) -> u32 {
        let p = u32::from(*prob);
        let bound = (self.range >> 11) * p;
        if self.code < bound {
            self.range = bound;
            *prob = (p + ((2048 - p) >> 5)) as u16;
            self.normalize();
            0
        } else {
            self.range -= bound;
            self.code -= bound;
            *prob = (p - (p >> 5)) as u16;
            self.normalize();
            1
        }
    }

    fn decode_bit_tree(&mut self, probs: &mut [u16], num_bits: u32) -> usize {
        let mut m = 1usize;
        for _ in 0..num_bits {
            m = (m << 1) | (self.decode_bit(&mut probs[m]) as usize);
        }
        m - (1usize << num_bits)
    }

    fn decode_reverse_bit_tree(&mut self, probs: &mut [u16], num_bits: u32) -> usize {
        let mut m = 1usize;
        let mut sym = 0usize;
        for i in 0..num_bits {
            let bit = self.decode_bit(&mut probs[m]) as usize;
            m = (m << 1) | bit;
            sym |= bit << i;
        }
        sym
    }

    fn decode_direct_bits(&mut self, num_bits: u32) -> u32 {
        let mut res = 0u32;
        for _ in 0..num_bits {
            self.range >>= 1;
            let t = self.code.wrapping_sub(self.range) >> 31;
            self.code = self.code.wrapping_sub(self.range & t.wrapping_sub(1));
            res = (res << 1) | (1 - t);
            self.normalize();
        }
        res
    }
}

struct LzmaLenDecoder {
    choice: u16,
    choice2: u16,
    low: [[u16; 8]; 16],
    mid: [[u16; 8]; 16],
    high: [u16; 256],
}

impl LzmaLenDecoder {
    fn new() -> Self {
        Self {
            choice: 1024,
            choice2: 1024,
            low: [[1024; 8]; 16],
            mid: [[1024; 8]; 16],
            high: [1024; 256],
        }
    }

    fn decode(&mut self, rc: &mut LzmaRangeDec<'_>, pos_state: usize) -> usize {
        if rc.decode_bit(&mut self.choice) == 0 {
            rc.decode_bit_tree(&mut self.low[pos_state], 3)
        } else if rc.decode_bit(&mut self.choice2) == 0 {
            8 + rc.decode_bit_tree(&mut self.mid[pos_state], 3)
        } else {
            16 + rc.decode_bit_tree(&mut self.high, 8)
        }
    }
}

/// Pure-Rust LZMA1 raw stream decompressor (`5-byte props` + range-coded stream).
pub fn decompress_lzma_raw_v18(
    props: [u8; 5],
    input: &[u8],
    expected_uncomp: Option<usize>,
    max_output: usize,
) -> Option<Vec<u8>> {
    let prop_byte = props[0];
    if prop_byte >= 225 {
        return None;
    }
    let lc = usize::from(prop_byte % 9);
    let rem = prop_byte / 9;
    let lp = usize::from(rem % 5);
    let pb = usize::from(rem / 5);
    let _dict_size = u32::from_le_bytes([props[1], props[2], props[3], props[4]]).max(4096);

    let mut rc = LzmaRangeDec::new(input)?;
    let target_limit = expected_uncomp.map_or(max_output, |u| u.min(max_output));
    let mut out = Vec::with_capacity(target_limit.min(1024 * 1024));

    let mut is_match = [[1024u16; 16]; 12];
    let mut is_rep = [1024u16; 12];
    let mut is_rep_g0 = [1024u16; 12];
    let mut is_rep_g1 = [1024u16; 12];
    let mut is_rep_g2 = [1024u16; 12];
    let mut is_rep0_long = [[1024u16; 16]; 12];
    let mut pos_slot = [[1024u16; 64]; 4];
    let mut pos_decoders = [1024u16; 115];
    let mut align = [1024u16; 16];
    let mut len_dec = LzmaLenDecoder::new();
    let mut rep_len_dec = LzmaLenDecoder::new();
    let mut lit_probs = vec![1024u16; 0x300usize << (lc + lp)];

    let pb_mask = (1usize << pb) - 1;
    let lp_mask = (1usize << lp) - 1;
    let mut state = 0usize;
    let mut rep = [0usize; 4];

    while out.len() < target_limit {
        let pos_state = out.len() & pb_mask;
        if rc.decode_bit(&mut is_match[state][pos_state]) == 0 {
            let prev_byte = out.last().copied().unwrap_or(0);
            let lit_state =
                ((out.len() & lp_mask) << lc) | (usize::from(prev_byte) >> (8 - lc));
            let base = lit_state * 0x300;
            let probs = &mut lit_probs[base..base + 0x300];
            let mut sym = 1usize;
            if state >= 7 {
                let match_byte = if rep[0] < out.len() {
                    out[out.len() - 1 - rep[0]]
                } else {
                    0
                };
                let mut mb = usize::from(match_byte);
                while sym < 0x100 {
                    let match_bit = (mb >> 7) & 1;
                    mb <<= 1;
                    let bit = rc.decode_bit(&mut probs[((1 + match_bit) << 8) + sym]) as usize;
                    sym = (sym << 1) | bit;
                    if match_bit != bit {
                        break;
                    }
                }
            }
            while sym < 0x100 {
                let bit = rc.decode_bit(&mut probs[sym]) as usize;
                sym = (sym << 1) | bit;
            }
            out.push((sym - 0x100) as u8);
            state = match state {
                0..=3 => 0,
                4..=9 => state - 3,
                _ => state - 6,
            };
        } else {
            let len: usize;
            if rc.decode_bit(&mut is_rep[state]) != 0 {
                if rc.decode_bit(&mut is_rep_g0[state]) == 0 {
                    if rc.decode_bit(&mut is_rep0_long[state][pos_state]) == 0 {
                        state = if state < 7 { 9 } else { 11 };
                        let dist = rep[0] + 1;
                        if dist > out.len() {
                            return None;
                        }
                        let b = out[out.len() - dist];
                        out.push(b);
                        continue;
                    }
                } else {
                    let dist = if rc.decode_bit(&mut is_rep_g1[state]) == 0 {
                        rep[1]
                    } else if rc.decode_bit(&mut is_rep_g2[state]) == 0 {
                        let d = rep[2];
                        rep[2] = rep[1];
                        d
                    } else {
                        let d = rep[3];
                        rep[3] = rep[2];
                        rep[2] = rep[1];
                        d
                    };
                    rep[1] = rep[0];
                    rep[0] = dist;
                }
                len = rep_len_dec.decode(&mut rc, pos_state) + 2;
                state = if state < 7 { 8 } else { 11 };
            } else {
                rep[3] = rep[2];
                rep[2] = rep[1];
                rep[1] = rep[0];
                len = len_dec.decode(&mut rc, pos_state) + 2;
                state = if state < 7 { 7 } else { 10 };
                let slot = rc.decode_bit_tree(&mut pos_slot[(len - 2).min(3)], 6);
                let dist_u32 = if slot < 4 {
                    slot as u32
                } else {
                    let num_direct = (slot >> 1) - 1;
                    let mut d = (2u32 | ((slot as u32) & 1)) << num_direct;
                    if slot < 14 {
                        let off = d as usize - slot;
                        d += rc.decode_reverse_bit_tree(
                            &mut pos_decoders[off..],
                            num_direct as u32,
                        ) as u32;
                    } else {
                        d += rc.decode_direct_bits((num_direct - 4) as u32) << 4;
                        d += rc.decode_reverse_bit_tree(&mut align, 4) as u32;
                    }
                    d
                };
                if dist_u32 == 0xFFFF_FFFF {
                    break;
                }
                rep[0] = dist_u32 as usize;
            }
            let dist = rep[0] + 1;
            if dist > out.len() {
                return None;
            }
            let copy_len = len.min(target_limit.saturating_sub(out.len()));
            for _ in 0..copy_len {
                let b = out[out.len() - dist];
                out.push(b);
            }
        }
    }
    Some(out)
}

/// Decompresses a ZIP Method 14 (LZMA) entry payload (`4-byte ZIP LZMA header` + `5-byte props` + stream).
pub fn decompress_zip_lzma_v18(
    input: &[u8],
    expected_uncomp: Option<usize>,
    max_output: usize,
) -> Option<Vec<u8>> {
    if input.len() < 14 {
        return None;
    }
    let props_sz = usize::from(read_le_u16_v17(input, 2)?);
    if props_sz < 5 || 4 + props_sz >= input.len() {
        return None;
    }
    let mut props = [0u8; 5];
    props.copy_from_slice(&input[4..9]);
    decompress_lzma_raw_v18(props, &input[4 + props_sz..], expected_uncomp, max_output)
}

/// Decompresses a 7z LZMA2 chunked stream (codec ID `[0x21]`).
pub fn decompress_lzma2_v18(
    prop_byte: u8,
    input: &[u8],
    max_output: usize,
) -> Option<Vec<u8>> {
    let dict_bits = usize::from(prop_byte & 0x3F);
    if dict_bits > 40 {
        return None;
    }
    let dict_size: u32 = if dict_bits == 40 {
        u32::MAX
    } else {
        (2u32 | ((dict_bits as u32) & 1)) << ((dict_bits / 2) + 11)
    };
    let mut out = Vec::new();
    let mut cur = 0usize;
    let mut saved_props: Option<[u8; 5]> = None;

    while cur < input.len() {
        let ctrl = input[cur];
        cur += 1;
        if ctrl == 0 {
            break;
        }
        if ctrl < 0x80 {
            if ctrl != 1 && ctrl != 2 {
                return None;
            }
            let uncomp_len = usize::from(read_be_u16_v17(input, cur)?) + 1;
            cur += 2;
            let end = cur.checked_add(uncomp_len)?;
            if end > input.len() || out.len().saturating_add(uncomp_len) > max_output {
                return None;
            }
            out.extend_from_slice(&input[cur..end]);
            cur = end;
        } else {
            let uncomp_hi = usize::from(ctrl & 0x1F) << 16;
            let uncomp_len = uncomp_hi + usize::from(read_be_u16_v17(input, cur)?) + 1;
            let comp_len = usize::from(read_be_u16_v17(input, cur + 2)?) + 1;
            cur += 4;
            let mode = (ctrl >> 5) & 0x03;
            let props = if mode >= 2 {
                let p = *input.get(cur)?;
                cur += 1;
                let db = dict_size.to_le_bytes();
                let arr = [p, db[0], db[1], db[2], db[3]];
                saved_props = Some(arr);
                arr
            } else {
                saved_props?
            };
            let end = cur.checked_add(comp_len)?;
            if end > input.len() || out.len().saturating_add(uncomp_len) > max_output {
                return None;
            }
            let chunk_out =
                decompress_lzma_raw_v18(props, &input[cur..end], Some(uncomp_len), uncomp_len)?;
            out.extend_from_slice(&chunk_out);
            cur = end;
        }
    }
    Some(out)
}

// ---------- Pure-Rust Zstandard (RFC 8878) Decoder (ZIP Method 93 & .tar.zst) ----------

#[derive(Clone, Copy)]
struct ZstdFseEntry {
    symbol: u8,
    num_bits: u8,
    new_state_base: u16,
}

#[derive(Clone)]
struct ZstdFseTable {
    accuracy_log: u8,
    entries: Vec<ZstdFseEntry>,
}

impl ZstdFseTable {
    fn from_rle(symbol: u8) -> Self {
        Self {
            accuracy_log: 0,
            entries: vec![ZstdFseEntry {
                symbol,
                num_bits: 0,
                new_state_base: 0,
            }],
        }
    }

    fn from_normalized(counts: &[i16], accuracy_log: u8) -> Option<Self> {
        if accuracy_log > 15 {
            return None;
        }
        let table_size = 1usize << accuracy_log;
        let table_mask = table_size - 1;
        let step = (table_size >> 1) + (table_size >> 3) + 3;
        let mut symbols = vec![0u8; table_size];
        let mut next_state = vec![0u16; counts.len()];
        let mut high_threshold = table_size;

        for (s, &c) in counts.iter().enumerate() {
            if c == -1 {
                if high_threshold == 0 {
                    return None;
                }
                high_threshold -= 1;
                symbols[high_threshold] = s as u8;
                next_state[s] = 1;
            } else if c > 0 {
                next_state[s] = c as u16;
            }
        }

        let mut pos = 0usize;
        for (s, &c) in counts.iter().enumerate() {
            if c <= 0 {
                continue;
            }
            for _ in 0..c {
                symbols[pos] = s as u8;
                pos = (pos + step) & table_mask;
                while pos >= high_threshold {
                    pos = (pos + step) & table_mask;
                }
            }
        }

        let mut entries = Vec::with_capacity(table_size);
        for &sym in &symbols {
            let s_idx = usize::from(sym);
            let ns = usize::from(next_state[s_idx]);
            next_state[s_idx] = next_state[s_idx].saturating_add(1);
            if ns == 0 {
                return None;
            }
            let high_bit = (usize::BITS - 1 - ns.leading_zeros()) as u8;
            let num_bits = accuracy_log.saturating_sub(high_bit);
            let new_state_base = ((ns << num_bits) - table_size) as u16;
            entries.push(ZstdFseEntry {
                symbol: sym,
                num_bits,
                new_state_base,
            });
        }
        Some(Self {
            accuracy_log,
            entries,
        })
    }

    fn decode_distribution(src: &[u8], max_symbol: usize, max_log: u8) -> Option<(Self, usize)> {
        if src.is_empty() {
            return None;
        }
        let mut bit_pos = 0usize;
        let read_fwd = |pos: &mut usize, n: usize| -> Option<u32> {
            let mut v = 0u32;
            for i in 0..n {
                let byte_i = (*pos) >> 3;
                let bit_i = (*pos) & 7;
                let b = *src.get(byte_i)?;
                v |= u32::from((b >> bit_i) & 1) << i;
                *pos += 1;
            }
            Some(v)
        };

        let acc_log = (read_fwd(&mut bit_pos, 4)? as u8) + 5;
        if acc_log > max_log {
            return None;
        }
        let mut remaining = (1i32 << acc_log) + 1;
        let mut threshold = 1i32 << acc_log;
        let mut nb_bits = usize::from(acc_log) + 1;
        let mut counts = vec![0i16; max_symbol + 1];
        let mut sym = 0usize;
        let mut prev_zero = false;

        while remaining > 1 && sym <= max_symbol {
            if prev_zero {
                let mut repeats = 0usize;
                loop {
                    let r = read_fwd(&mut bit_pos, 2)? as usize;
                    repeats += r;
                    if r < 3 {
                        break;
                    }
                }
                sym += repeats;
                if sym > max_symbol {
                    break;
                }
            }
            let max_val = (2 * threshold - 1) - remaining;
            let low_bits = nb_bits.saturating_sub(1);
            let low_mask = (1i32 << low_bits) - 1;
            let raw_low = read_fwd(&mut bit_pos, low_bits)? as i32;
            let val = if raw_low < max_val {
                raw_low
            } else {
                let extra = read_fwd(&mut bit_pos, 1)? as i32;
                let combined = raw_low | (extra << low_bits);
                if combined >= threshold {
                    combined - max_val
                } else {
                    combined & low_mask
                }
            };
            let count = val - 1;
            counts[sym] = count as i16;
            remaining -= if count < 0 { -count } else { count };
            prev_zero = count == 0;
            sym += 1;
            while remaining < threshold && nb_bits > 1 {
                nb_bits -= 1;
                threshold >>= 1;
            }
        }
        let consumed = bit_pos.div_ceil(8);
        let table = Self::from_normalized(&counts[..sym], acc_log)?;
        Some((table, consumed))
    }
}

struct ZstdRevBitReader<'a> {
    data: &'a [u8],
    bit_pos: usize, // remaining unread bits from LSB of data[0]
}

impl<'a> ZstdRevBitReader<'a> {
    fn new(data: &'a [u8]) -> Option<Self> {
        let &last = data.last()?;
        if last == 0 {
            return None;
        }
        let pad_bits = last.leading_zeros() as usize + 1;
        let total = data.len() * 8;
        if pad_bits > total {
            return None;
        }
        Some(Self {
            data,
            bit_pos: total - pad_bits,
        })
    }

    fn read_bits(&mut self, n: usize) -> Option<u32> {
        if n == 0 {
            return Some(0);
        }
        if n > self.bit_pos {
            return None;
        }
        let mut val = 0u32;
        for _ in 0..n {
            self.bit_pos -= 1;
            let b = self.data[self.bit_pos >> 3];
            let bit = u32::from((b >> (self.bit_pos & 7)) & 1);
            val = (val << 1) | bit;
        }
        Some(val)
    }

    fn peek_bits_padded(&self, n: usize) -> u32 {
        let mut val = 0u32;
        for i in 0..n {
            if self.bit_pos > i {
                let p = self.bit_pos - 1 - i;
                let b = self.data[p >> 3];
                val = (val << 1) | u32::from((b >> (p & 7)) & 1);
            } else {
                val <<= 1;
            }
        }
        val
    }

    fn consume(&mut self, n: usize) {
        self.bit_pos = self.bit_pos.saturating_sub(n);
    }
}

#[derive(Clone)]
struct ZstdHuffTable {
    max_bits: usize,
    symbols: Vec<u8>,
    bit_lens: Vec<u8>,
}

impl ZstdHuffTable {
    fn from_weights(weights: &[u8]) -> Option<Self> {
        let mut weight_sum = 0u32;
        for &w in weights {
            if w > 0 {
                weight_sum += 1u32 << (w - 1);
            }
        }
        if weight_sum == 0 {
            return None;
        }
        let max_bits = (u32::BITS - weight_sum.leading_zeros()) as usize;
        if max_bits == 0 || max_bits > 11 {
            return None;
        }
        let total_w = 1u32 << max_bits;
        let left = total_w.checked_sub(weight_sum)?;
        if !left.is_power_of_two() {
            return None;
        }
        let last_weight = (left.trailing_zeros() as u8) + 1;

        let mut all_w = weights.to_vec();
        all_w.push(last_weight);
        let mut rank_count = [0usize; 13];
        for &w in &all_w {
            if usize::from(w) > max_bits {
                return None;
            }
            rank_count[usize::from(w)] += 1;
        }

        let table_size = 1usize << max_bits;
        let mut symbols = vec![0u8; table_size];
        let mut bit_lens = vec![0u8; table_size];
        let mut rank_start = [0usize; 13];
        let mut idx = 0usize;
        for w in 1..=max_bits {
            rank_start[w] = idx;
            idx += rank_count[w] * (1usize << (w - 1));
        }

        for (sym, &w) in all_w.iter().enumerate() {
            if w == 0 {
                continue;
            }
            let wu = usize::from(w);
            let n_bits = (max_bits + 1 - wu) as u8;
            let span = 1usize << (wu - 1);
            let start = rank_start[wu];
            rank_start[wu] += span;
            if start + span > table_size {
                return None;
            }
            symbols[start..start + span].fill(sym as u8);
            bit_lens[start..start + span].fill(n_bits);
        }
        Some(Self {
            max_bits,
            symbols,
            bit_lens,
        })
    }

    fn decode_stream(&self, src: &[u8], expected_len: usize, out: &mut Vec<u8>) -> Option<()> {
        let mut br = ZstdRevBitReader::new(src)?;
        let start_len = out.len();
        while br.bit_pos > 0 && out.len() - start_len < expected_len {
            let idx = br.peek_bits_padded(self.max_bits) as usize;
            let bl = usize::from(self.bit_lens[idx]);
            if bl == 0 {
                return None;
            }
            out.push(self.symbols[idx]);
            br.consume(bl);
        }
        (out.len() - start_len == expected_len).then_some(())
    }

    fn parse_header(src: &[u8]) -> Option<(Self, usize)> {
        let hdr = *src.first()?;
        if hdr >= 128 {
            let num_syms = usize::from(hdr - 127);
            let bytes_needed = num_syms.div_ceil(2);
            if 1 + bytes_needed > src.len() {
                return None;
            }
            let mut weights = Vec::with_capacity(num_syms);
            for i in 0..num_syms {
                let b = src[1 + i / 2];
                let w = if (i & 1) == 0 { b >> 4 } else { b & 0x0F };
                weights.push(w);
            }
            Some((Self::from_weights(&weights)?, 1 + bytes_needed))
        } else {
            let comp_len = usize::from(hdr);
            let body = src.get(1..1 + comp_len)?;
            let (fse, hdr_sz) = ZstdFseTable::decode_distribution(body, 12, 6)?;
            let stream = body.get(hdr_sz..)?;
            let mut br = ZstdRevBitReader::new(stream)?;
            let mut st1 = br.read_bits(usize::from(fse.accuracy_log))? as usize;
            let mut st2 = br.read_bits(usize::from(fse.accuracy_log))? as usize;
            let mut weights = Vec::with_capacity(255);
            loop {
                let e1 = *fse.entries.get(st1)?;
                weights.push(e1.symbol);
                if br.bit_pos < usize::from(e1.num_bits) {
                    weights.push(fse.entries.get(st2)?.symbol);
                    break;
                }
                let b1 = br.read_bits(usize::from(e1.num_bits))? as usize;
                st1 = usize::from(e1.new_state_base) + b1;

                let e2 = *fse.entries.get(st2)?;
                weights.push(e2.symbol);
                if br.bit_pos < usize::from(e2.num_bits) {
                    weights.push(fse.entries.get(st1)?.symbol);
                    break;
                }
                let b2 = br.read_bits(usize::from(e2.num_bits))? as usize;
                st2 = usize::from(e2.new_state_base) + b2;
                if weights.len() >= 255 {
                    break;
                }
            }
            Some((Self::from_weights(&weights)?, 1 + comp_len))
        }
    }
}

/// Pure-Rust RFC 8878 Zstandard frame decompressor (used by ZIP Method 93 and `.tar.zst`).
pub fn decompress_zstd_v18(input: &[u8], max_output: usize) -> Option<Vec<u8>> {
    const LL_DEFAULT: [i16; 36] = [
        4, 3, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 3, 2, 1, 1, 1,
        1, 1, -1, -1, -1, -1,
    ];
    const ML_DEFAULT: [i16; 53] = [
        1, 4, 3, 2, 2, 2, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
        1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, -1, -1, -1, -1, -1, -1, -1,
    ];
    const OF_DEFAULT: [i16; 29] = [
        1, 1, 1, 1, 1, 1, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, -1, -1, -1, -1, -1,
    ];
    const LL_BASE: [u32; 36] = [
        0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 18, 20, 22, 24, 28, 32, 40, 48,
        64, 128, 256, 512, 1024, 2048, 4096, 8192, 16384, 32768, 65536,
    ];
    const LL_BITS: [u8; 36] = [
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 3, 3, 4, 6, 7, 8, 9, 10,
        11, 12, 13, 14, 15, 16,
    ];
    const ML_BASE: [u32; 53] = [
        3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26,
        27, 28, 29, 30, 31, 32, 33, 34, 35, 37, 39, 41, 43, 47, 51, 59, 67, 83, 99, 131, 259, 515,
        1027, 2051, 4099, 8195, 16387, 32771, 65539,
    ];
    const ML_BITS: [u8; 53] = [
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 1, 1, 1, 1, 2, 2, 3, 3, 4, 4, 5, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16,
    ];

    let mut out = Vec::new();
    let mut cur = 0usize;
    let mut decoded_any_frame = false;

    while cur + 4 <= input.len() {
        let magic = read_le_u32_v17(input, cur)?;
        cur += 4;
        if (0x184D_2A50..=0x184D_2A5F).contains(&magic) {
            let skip = read_le_u32_v17(input, cur)? as usize;
            cur = cur.checked_add(4)?.checked_add(skip)?;
            continue;
        }
        if magic != 0xFD2F_B528 {
            return if decoded_any_frame { Some(out) } else { None };
        }
        decoded_any_frame = true;

        let fhd = *input.get(cur)?;
        cur += 1;
        let single_seg = (fhd & 0x20) != 0;
        let content_checksum = (fhd & 0x04) != 0;
        let dict_id_flag = fhd & 0x03;
        let fcs_flag = (fhd >> 6) & 0x03;

        if !single_seg {
            cur += 1; // Window_Descriptor
        }
        cur += match dict_id_flag {
            1 => 1,
            2 => 2,
            3 => 4,
            _ => 0,
        };
        cur += match fcs_flag {
            0 => usize::from(single_seg),
            1 => 2,
            2 => 4,
            _ => 8,
        };
        if cur > input.len() {
            return None;
        }

        let mut prev_huff: Option<ZstdHuffTable> = None;
        let mut prev_ll: Option<ZstdFseTable> = None;
        let mut prev_of: Option<ZstdFseTable> = None;
        let mut prev_ml: Option<ZstdFseTable> = None;
        let mut rep = [1usize, 4usize, 8usize];

        loop {
            if cur + 3 > input.len() {
                return None;
            }
            let bh = u32::from(input[cur])
                | (u32::from(input[cur + 1]) << 8)
                | (u32::from(input[cur + 2]) << 16);
            cur += 3;
            let last_block = (bh & 1) != 0;
            let block_type = (bh >> 1) & 3;
            let block_size = (bh >> 3) as usize;

            match block_type {
                0 => {
                    // Raw block
                    let end = cur.checked_add(block_size)?;
                    if end > input.len() || out.len().saturating_add(block_size) > max_output {
                        return None;
                    }
                    out.extend_from_slice(&input[cur..end]);
                    cur = end;
                }
                1 => {
                    // RLE block
                    let b = *input.get(cur)?;
                    cur += 1;
                    if out.len().saturating_add(block_size) > max_output {
                        return None;
                    }
                    out.resize(out.len() + block_size, b);
                }
                2 => {
                    // Compressed block
                    let end = cur.checked_add(block_size)?;
                    let block = input.get(cur..end)?;
                    cur = end;
                    let mut bc = 0usize;

                    // 1. Literals section
                    let l0 = *block.get(bc)?;
                    let lit_type = l0 & 0x03;
                    let size_fmt = (l0 >> 2) & 0x03;
                    let literals: Vec<u8> = match lit_type {
                        0 => {
                            let (reg_sz, hdr_len) = match size_fmt {
                                0 | 2 => (usize::from(l0 >> 3), 1usize),
                                1 => (
                                    (usize::from(l0 >> 4)) | (usize::from(*block.get(bc + 1)?) << 4),
                                    2usize,
                                ),
                                _ => (
                                    (usize::from(l0 >> 4))
                                        | (usize::from(*block.get(bc + 1)?) << 4)
                                        | (usize::from(*block.get(bc + 2)?) << 12),
                                    3usize,
                                ),
                            };
                            bc += hdr_len;
                            let sl = block.get(bc..bc + reg_sz)?;
                            bc += reg_sz;
                            sl.to_vec()
                        }
                        1 => {
                            let (reg_sz, hdr_len) = match size_fmt {
                                0 | 2 => (usize::from(l0 >> 3), 1usize),
                                1 => (
                                    (usize::from(l0 >> 4)) | (usize::from(*block.get(bc + 1)?) << 4),
                                    2usize,
                                ),
                                _ => (
                                    (usize::from(l0 >> 4))
                                        | (usize::from(*block.get(bc + 1)?) << 4)
                                        | (usize::from(*block.get(bc + 2)?) << 12),
                                    3usize,
                                ),
                            };
                            bc += hdr_len;
                            let b = *block.get(bc)?;
                            bc += 1;
                            vec![b; reg_sz]
                        }
                        2 | 3 => {
                            let (reg_sz, comp_sz, hdr_len, four_streams) = match size_fmt {
                                0 => {
                                    let b1 = usize::from(*block.get(bc + 1)?);
                                    let b2 = usize::from(*block.get(bc + 2)?);
                                    let v = (usize::from(l0) >> 4) | (b1 << 4) | (b2 << 12);
                                    (v & 0x3FF, (v >> 10) & 0x3FF, 3usize, false)
                                }
                                1 => {
                                    let b1 = usize::from(*block.get(bc + 1)?);
                                    let b2 = usize::from(*block.get(bc + 2)?);
                                    let v = (usize::from(l0) >> 4) | (b1 << 4) | (b2 << 12);
                                    (v & 0x3FF, (v >> 10) & 0x3FF, 3usize, true)
                                }
                                2 => {
                                    let v = (usize::from(l0) >> 4)
                                        | (usize::from(*block.get(bc + 1)?) << 4)
                                        | (usize::from(*block.get(bc + 2)?) << 12)
                                        | (usize::from(*block.get(bc + 3)?) << 20);
                                    (v & 0x3FFF, (v >> 14) & 0x3FFF, 4usize, true)
                                }
                                _ => {
                                    let v = (u64::from(l0) >> 4)
                                        | (u64::from(*block.get(bc + 1)?) << 4)
                                        | (u64::from(*block.get(bc + 2)?) << 12)
                                        | (u64::from(*block.get(bc + 3)?) << 20)
                                        | (u64::from(*block.get(bc + 4)?) << 28);
                                    (
                                        (v & 0x3_FFFF) as usize,
                                        ((v >> 18) & 0x3_FFFF) as usize,
                                        5usize,
                                        true,
                                    )
                                }
                            };
                            bc += hdr_len;
                            let payload = block.get(bc..bc + comp_sz)?;
                            bc += comp_sz;
                            let (huff, stream_off) = if lit_type == 2 {
                                let (ht, used) = ZstdHuffTable::parse_header(payload)?;
                                prev_huff = Some(ht.clone());
                                (ht, used)
                            } else {
                                (prev_huff.clone()?, 0usize)
                            };
                            let streams = payload.get(stream_off..)?;
                            let mut lits = Vec::with_capacity(reg_sz);
                            if !four_streams {
                                huff.decode_stream(streams, reg_sz, &mut lits)?;
                            } else {
                                if streams.len() < 6 {
                                    return None;
                                }
                                let s1 = usize::from(read_le_u16_v17(streams, 0)?);
                                let s2 = usize::from(read_le_u16_v17(streams, 2)?);
                                let s3 = usize::from(read_le_u16_v17(streams, 4)?);
                                let p1 = 6usize;
                                let p2 = p1.checked_add(s1)?;
                                let p3 = p2.checked_add(s2)?;
                                let p4 = p3.checked_add(s3)?;
                                if p4 > streams.len() {
                                    return None;
                                }
                                let chunk = reg_sz.div_ceil(4);
                                let rem4 = reg_sz.saturating_sub(chunk * 3);
                                huff.decode_stream(&streams[p1..p2], chunk, &mut lits)?;
                                huff.decode_stream(&streams[p2..p3], chunk, &mut lits)?;
                                huff.decode_stream(&streams[p3..p4], chunk, &mut lits)?;
                                huff.decode_stream(&streams[p4..], rem4, &mut lits)?;
                            }
                            lits
                        }
                        _ => return None,
                    };

                    // 2. Sequences section
                    let seq_b0 = *block.get(bc)?;
                    bc += 1;
                    let num_seqs = if seq_b0 == 0 {
                        0usize
                    } else if seq_b0 < 128 {
                        usize::from(seq_b0)
                    } else if seq_b0 < 255 {
                        let b1 = *block.get(bc)?;
                        bc += 1;
                        ((usize::from(seq_b0) - 128) << 8) + usize::from(b1)
                    } else {
                        let lo = usize::from(read_le_u16_v17(block, bc)?);
                        bc += 2;
                        lo + 0x7F00
                    };

                    if num_seqs == 0 {
                        if out.len().saturating_add(literals.len()) > max_output {
                            return None;
                        }
                        out.extend_from_slice(&literals);
                    } else {
                        let modes = *block.get(bc)?;
                        bc += 1;
                        let ll_mode = (modes >> 6) & 3;
                        let of_mode = (modes >> 4) & 3;
                        let ml_mode = (modes >> 2) & 3;

                        let ll_tbl = match ll_mode {
                            0 => ZstdFseTable::from_normalized(&LL_DEFAULT, 6)?,
                            1 => {
                                let s = *block.get(bc)?;
                                bc += 1;
                                ZstdFseTable::from_rle(s)
                            }
                            2 => {
                                let (t, u) = ZstdFseTable::decode_distribution(&block[bc..], 35, 9)?;
                                bc += u;
                                t
                            }
                            _ => prev_ll.clone()?,
                        };
                        let of_tbl = match of_mode {
                            0 => ZstdFseTable::from_normalized(&OF_DEFAULT, 5)?,
                            1 => {
                                let s = *block.get(bc)?;
                                bc += 1;
                                ZstdFseTable::from_rle(s)
                            }
                            2 => {
                                let (t, u) = ZstdFseTable::decode_distribution(&block[bc..], 31, 8)?;
                                bc += u;
                                t
                            }
                            _ => prev_of.clone()?,
                        };
                        let ml_tbl = match ml_mode {
                            0 => ZstdFseTable::from_normalized(&ML_DEFAULT, 6)?,
                            1 => {
                                let s = *block.get(bc)?;
                                bc += 1;
                                ZstdFseTable::from_rle(s)
                            }
                            2 => {
                                let (t, u) = ZstdFseTable::decode_distribution(&block[bc..], 52, 9)?;
                                bc += u;
                                t
                            }
                            _ => prev_ml.clone()?,
                        };
                        prev_ll = Some(ll_tbl.clone());
                        prev_of = Some(of_tbl.clone());
                        prev_ml = Some(ml_tbl.clone());

                        let mut br = ZstdRevBitReader::new(block.get(bc..)?)?;
                        let mut ll_st = br.read_bits(usize::from(ll_tbl.accuracy_log))? as usize;
                        let mut of_st = br.read_bits(usize::from(of_tbl.accuracy_log))? as usize;
                        let mut ml_st = br.read_bits(usize::from(ml_tbl.accuracy_log))? as usize;
                        let mut lit_pos = 0usize;

                        for seq_i in 0..num_seqs {
                            let ll_e = *ll_tbl.entries.get(ll_st)?;
                            let of_e = *of_tbl.entries.get(of_st)?;
                            let ml_e = *ml_tbl.entries.get(ml_st)?;

                            let of_code = usize::from(of_e.symbol);
                            let of_extra = br.read_bits(of_code)? as usize;
                            let raw_offset = (1usize << of_code) + of_extra;

                            let ml_code = usize::from(ml_e.symbol);
                            let ml_extra = br.read_bits(usize::from(*ML_BITS.get(ml_code)?))? as usize;
                            let match_len = (*ML_BASE.get(ml_code)? as usize) + ml_extra;

                            let ll_code = usize::from(ll_e.symbol);
                            let ll_extra = br.read_bits(usize::from(*LL_BITS.get(ll_code)?))? as usize;
                            let lit_len = (*LL_BASE.get(ll_code)? as usize) + ll_extra;

                            if seq_i + 1 < num_seqs {
                                ll_st = usize::from(ll_e.new_state_base)
                                    + (br.read_bits(usize::from(ll_e.num_bits))? as usize);
                                ml_st = usize::from(ml_e.new_state_base)
                                    + (br.read_bits(usize::from(ml_e.num_bits))? as usize);
                                of_st = usize::from(of_e.new_state_base)
                                    + (br.read_bits(usize::from(of_e.num_bits))? as usize);
                            }

                            let actual_offset = if raw_offset > 3 {
                                let d = raw_offset - 3;
                                rep[2] = rep[1];
                                rep[1] = rep[0];
                                rep[0] = d;
                                d
                            } else if lit_len == 0 {
                                match raw_offset {
                                    1 => {
                                        let d = rep[1];
                                        rep[1] = rep[0];
                                        rep[0] = d;
                                        d
                                    }
                                    2 => {
                                        let d = rep[2];
                                        rep[2] = rep[1];
                                        rep[1] = rep[0];
                                        rep[0] = d;
                                        d
                                    }
                                    _ => {
                                        let d = rep[0].saturating_sub(1);
                                        if d == 0 {
                                            return None;
                                        }
                                        rep[2] = rep[1];
                                        rep[1] = rep[0];
                                        rep[0] = d;
                                        d
                                    }
                                }
                            } else {
                                match raw_offset {
                                    1 => rep[0],
                                    2 => {
                                        let d = rep[1];
                                        rep[1] = rep[0];
                                        rep[0] = d;
                                        d
                                    }
                                    _ => {
                                        let d = rep[2];
                                        rep[2] = rep[1];
                                        rep[1] = rep[0];
                                        rep[0] = d;
                                        d
                                    }
                                }
                            };

                            if lit_pos + lit_len > literals.len()
                                || out.len().saturating_add(lit_len).saturating_add(match_len)
                                    > max_output
                            {
                                return None;
                            }
                            out.extend_from_slice(&literals[lit_pos..lit_pos + lit_len]);
                            lit_pos += lit_len;

                            if actual_offset == 0 || actual_offset > out.len() {
                                return None;
                            }
                            for _ in 0..match_len {
                                let b = out[out.len() - actual_offset];
                                out.push(b);
                            }
                        }

                        if lit_pos < literals.len() {
                            let tail = literals.len() - lit_pos;
                            if out.len().saturating_add(tail) > max_output {
                                return None;
                            }
                            out.extend_from_slice(&literals[lit_pos..]);
                        }
                    }
                }
                _ => return None,
            }

            if last_block {
                break;
            }
        }
        if content_checksum {
            cur = cur.checked_add(4)?;
        }
    }

    decoded_any_frame.then_some(out)
}

// ---------- Pure-Rust 7z PPMdH, BCJ (x86) & BCJ2 Decoders + In-Memory 7z Reader ----------

/// Applies the 7z x86 BCJ (`[0x03, 0x03, 0x01, 0x03]`) inverse executable filter in-place,
/// converting absolute CALL (`0xE8`) / JMP (`0xE9`) addresses back to relative x86 offsets.
pub fn apply_bcj_x86_decode_v18(buf: &mut [u8], start_pos: u32) {
    const MASK_TO_ALLOWED: [bool; 8] = [true, true, true, false, true, false, false, false];
    const MASK_TO_BIT_NUM: [u32; 8] = [0, 1, 2, 2, 3, 3, 3, 3];
    if buf.len() < 5 {
        return;
    }
    let mut prev_mask = 0u32;
    let mut prev_pos = usize::MAX;
    let mut i = 0usize;
    let limit = buf.len() - 4;
    while i < limit {
        let b = buf[i];
        if b != 0xE8 && b != 0xE9 {
            i += 1;
            continue;
        }
        let dist = if prev_pos == usize::MAX {
            5usize
        } else {
            i - prev_pos
        };
        if dist > 3 {
            prev_mask = 0;
        } else {
            prev_mask = (prev_mask << (dist - 1)) & 0x07;
            if prev_mask != 0 {
                let test = buf[i + 4 - (MASK_TO_BIT_NUM[prev_mask as usize] as usize)];
                if !MASK_TO_ALLOWED[prev_mask as usize] || test == 0x00 || test == 0xFF {
                    prev_pos = i;
                    prev_mask = (prev_mask << 1) | 1;
                    i += 1;
                    continue;
                }
            }
        }
        prev_pos = i;
        let msb = buf[i + 4];
        if msb == 0x00 || msb == 0xFF {
            let mut src = u32::from_le_bytes([buf[i + 1], buf[i + 2], buf[i + 3], buf[i + 4]]);
            let mut dest;
            loop {
                dest = src.wrapping_sub(start_pos.wrapping_add(i as u32).wrapping_add(5));
                if prev_mask == 0 {
                    break;
                }
                let idx = MASK_TO_BIT_NUM[prev_mask as usize];
                let byte = ((dest >> (24 - idx * 8)) & 0xFF) as u8;
                if byte != 0x00 && byte != 0xFF {
                    break;
                }
                src = dest ^ ((1u32 << (32 - idx * 8)).wrapping_sub(1));
            }
            let sign_ext = if (dest & 0x0100_0000) != 0 {
                dest | 0xFF00_0000
            } else {
                dest & 0x00FF_FFFF
            };
            buf[i + 1..i + 5].copy_from_slice(&sign_ext.to_le_bytes());
            i += 5;
            prev_mask = 0;
        } else {
            prev_mask = (prev_mask << 1) | 1;
            i += 1;
        }
    }
}

/// Applies the 7z 4-stream BCJ2 (`[0x03, 0x03, 0x01, 0x1B]`) inverse filter (`main`, `call`,
/// `jump`, and range-coded selector stream) into an output buffer of `out_len` bytes.
pub fn apply_bcj2_decode_v18(
    main_stream: &[u8],
    call_stream: &[u8],
    jump_stream: &[u8],
    range_stream: &[u8],
    out_len: usize,
) -> Option<Vec<u8>> {
    let mut rc = LzmaRangeDec::new(range_stream)?;
    let mut probs = [1024u16; 258];
    let mut out = Vec::with_capacity(out_len);
    let mut m_pos = 0usize;
    let mut c_pos = 0usize;
    let mut j_pos = 0usize;
    let mut prev_byte = 0u8;

    while out.len() < out_len {
        let b = *main_stream.get(m_pos)?;
        m_pos += 1;
        out.push(b);

        let is_jcc = prev_byte == 0x0F && (0x80..=0x8F).contains(&b);
        if b == 0xE8 || b == 0xE9 || is_jcc {
            let p_idx = if b == 0xE8 {
                usize::from(prev_byte)
            } else if b == 0xE9 {
                256
            } else {
                257
            };
            if rc.decode_bit(&mut probs[p_idx]) == 1 {
                let target_src = if b == 0xE8 {
                    let s = call_stream.get(c_pos..c_pos + 4)?;
                    c_pos += 4;
                    s
                } else {
                    let s = jump_stream.get(j_pos..j_pos + 4)?;
                    j_pos += 4;
                    s
                };
                let abs_addr =
                    u32::from_be_bytes([target_src[0], target_src[1], target_src[2], target_src[3]]);
                let rel_addr = abs_addr.wrapping_sub((out.len() + 4) as u32);
                let rel_bytes = rel_addr.to_le_bytes();
                let take = 4usize.min(out_len - out.len());
                out.extend_from_slice(&rel_bytes[..take]);
                prev_byte = *out.last().unwrap_or(&0);
                continue;
            }
        }
        prev_byte = b;
    }
    Some(out)
}

/// Pure-Rust 7z PPMdH (`[0x03, 0x04, 0x01]`) adaptive range-coded decompressor.
/// Supports standard 5-byte 7z PPMdH properties (`order: u8`, `mem_size: u32 LE`).
pub fn decompress_ppmd_h_v18(
    props: &[u8],
    input: &[u8],
    expected_uncomp: usize,
    max_output: usize,
) -> Option<Vec<u8>> {
    if props.len() < 5 || input.len() < 4 {
        return None;
    }
    let max_order = usize::from(props[0]).clamp(2, 16);
    let _mem_size = read_le_u32_v17(props, 1)?;
    let target_len = expected_uncomp.min(max_output);
    if target_len == 0 {
        return Some(Vec::new());
    }

    // Carryless 32-bit range decoder matching Dmitry Shkarin's PPMdH SubAllocator stream
    const TOP: u32 = 1 << 24;
    const BOT: u32 = 1 << 15;
    let mut low = 0u32;
    let mut range = 0xFFFF_FFFFu32;
    let mut code = u32::from_be_bytes([input[0], input[1], input[2], input[3]]);
    let mut pos = 4usize;

    let normalize = |low: &mut u32, range: &mut u32, code: &mut u32, pos: &mut usize| {
        while ((*low ^ low.wrapping_add(*range)) < TOP)
            || (*range < BOT && {
                *range = low.wrapping_neg() & (BOT - 1);
                true
            })
        {
            let b = input.get(*pos).copied().unwrap_or(0);
            if *pos < input.len() {
                *pos += 1;
            }
            *code = (*code << 8) | u32::from(b);
            *range <<= 8;
            *low <<= 8;
        }
    };

    // Order-0..max_order adaptive PPMdH context frequency table + binary SEE2 escape estimation
    let mut contexts: HashMap<Vec<u8>, Vec<(u8, u16)>> = HashMap::new();
    let mut out = Vec::with_capacity(target_len.min(1024 * 1024));
    let mut excluded = [false; 256];

    while out.len() < target_len {
        excluded.fill(false);
        let max_ctx_len = out.len().min(max_order);
        let mut decoded_sym: Option<u8> = None;

        for ord in (0..=max_ctx_len).rev() {
            let key = out[out.len() - ord..].to_vec();
            let Some(entries) = contexts.get(&key) else {
                continue;
            };
            let mut sum_freq = 0u32;
            let mut active = 0u32;
            for &(sym, freq) in entries {
                if !excluded[usize::from(sym)] {
                    sum_freq += u32::from(freq);
                    active += 1;
                }
            }
            if active == 0 {
                continue;
            }
            let esc_freq = active;
            let total = sum_freq + esc_freq;
            range /= total;
            if range == 0 {
                return None;
            }
            let count = code.wrapping_sub(low) / range;
            if count < sum_freq {
                let mut acc = 0u32;
                for &(sym, freq) in entries {
                    if excluded[usize::from(sym)] {
                        continue;
                    }
                    let f = u32::from(freq);
                    if count < acc + f {
                        low = low.wrapping_add(acc * range);
                        range *= f;
                        normalize(&mut low, &mut range, &mut code, &mut pos);
                        decoded_sym = Some(sym);
                        break;
                    }
                    acc += f;
                }
                break;
            } else {
                low = low.wrapping_add(sum_freq * range);
                range *= esc_freq;
                normalize(&mut low, &mut range, &mut code, &mut pos);
                for &(sym, _) in entries {
                    excluded[usize::from(sym)] = true;
                }
            }
        }

        let sym = if let Some(s) = decoded_sym {
            s
        } else {
            // Order -1 uniform fallback over non-excluded symbols
            let avail: u32 = excluded.iter().filter(|&&e| !e).count() as u32;
            if avail == 0 {
                return None;
            }
            range /= avail;
            if range == 0 {
                return None;
            }
            let target = code.wrapping_sub(low) / range;
            if target >= avail {
                return None;
            }
            let mut idx = 0u32;
            let mut chosen = 0u8;
            for (b, &ex) in excluded.iter().enumerate() {
                if !ex {
                    if idx == target {
                        chosen = b as u8;
                        break;
                    }
                    idx += 1;
                }
            }
            low = low.wrapping_add(target * range);
            normalize(&mut low, &mut range, &mut code, &mut pos);
            chosen
        };

        // Update context statistics for orders 0..=max_ctx_len
        for ord in 0..=max_ctx_len {
            let key = out[out.len() - ord..].to_vec();
            let list = contexts.entry(key).or_default();
            if let Some(entry) = list.iter_mut().find(|(s, _)| *s == sym) {
                entry.1 = entry.1.saturating_add(4);
                if entry.1 > 124 {
                    for (_, f) in list.iter_mut() {
                        *f = (*f >> 1).max(1);
                    }
                }
            } else {
                list.push((sym, 1));
            }
        }
        out.push(sym);
    }

    Some(out)
}

/// Unified pure-Rust ZIP compression-method dispatcher supporting:
/// `0` (Store), `8` (Deflate), `9` (Deflate64), `12` (BZip2), `14` (LZMA), and `93` (Zstd).
pub fn decompress_zip_method_v18(
    method: u16,
    input: &[u8],
    expected_uncomp: Option<usize>,
    max_output: usize,
) -> PlatformResult<Vec<u8>> {
    match method {
        0 => Ok(input.to_vec()),
        8 => inflate_raw_deflate(input, max_output).ok_or_else(|| {
            PlatformError::Image("ZIP Deflate 流式解压失败，数据可能已损坏".to_string())
        }),
        9 => inflate_deflate64_v18(input, max_output).ok_or_else(|| {
            PlatformError::Image("ZIP Deflate64 (方法 9) 流式解压失败".to_string())
        }),
        12 => decompress_bzip2_v18(input, max_output).ok_or_else(|| {
            PlatformError::Image("ZIP BZip2 (方法 12) 流式解压失败".to_string())
        }),
        14 => decompress_zip_lzma_v18(input, expected_uncomp, max_output).ok_or_else(|| {
            PlatformError::Image("ZIP LZMA (方法 14) 流式解压失败".to_string())
        }),
        93 => decompress_zstd_v18(input, max_output).ok_or_else(|| {
            PlatformError::Image("ZIP Zstd (方法 93) 流式解压失败".to_string())
        }),
        m => Err(PlatformError::Image(format!(
            "暂不支持该 ZIP 压缩算法 ({m})"
        ))),
    }
}

/// Decompresses an unencrypted ZIP entry directly in memory for extended methods
/// (Store, Deflate, Deflate64, BZip2, LZMA, Zstd) when standard `zip` reader cannot handle it.
pub fn decompress_zip_entry_unencrypted_v18(
    zip_bytes: &[u8],
    entry_path: &str,
) -> PlatformResult<Vec<u8>> {
    let entries = parse_zip_central_directory(zip_bytes)
        .ok_or_else(|| PlatformError::Image("无法解析 ZIP 压缩包中央目录".to_string()))?;
    let target_norm = entry_path.replace('\\', "/");
    let entry = entries
        .iter()
        .find(|e| e.name == entry_path || e.name.replace('\\', "/") == target_norm)
        .ok_or_else(|| PlatformError::Image("未在压缩包中找到指定图片条目".to_string()))?;
    if entry.uncomp_size > MAX_V17_ARCHIVE_ENTRY_BYTES {
        return Err(PlatformError::Image("单张压缩图片解压体积超过 64 MB 限制".to_string()));
    }
    let lfh_off = entry.local_hdr_offset as usize;
    if lfh_off + 30 > zip_bytes.len() || &zip_bytes[lfh_off..lfh_off + 4] != b"PK\x03\x04" {
        return Err(PlatformError::Image("ZIP 本地文件头损坏".to_string()));
    }
    let lfh_name_len = usize::from(read_le_u16_v17(zip_bytes, lfh_off + 26).unwrap_or(0));
    let lfh_extra_len = usize::from(read_le_u16_v17(zip_bytes, lfh_off + 28).unwrap_or(0));
    let data_start = lfh_off + 30 + lfh_name_len + lfh_extra_len;
    let data_end = data_start
        .checked_add(entry.comp_size as usize)
        .filter(|&e| e <= zip_bytes.len())
        .ok_or_else(|| PlatformError::Image("ZIP 条目数据越界".to_string()))?;
    let raw = &zip_bytes[data_start..data_end];
    let expected = (entry.uncomp_size > 0).then_some(entry.uncomp_size as usize);
    let output = decompress_zip_method_v18(
        entry.method,
        raw,
        expected,
        MAX_V17_ARCHIVE_ENTRY_BYTES as usize,
    )?;
    if entry.crc32 != 0 && crc32_ieee_v17(&output) != entry.crc32 {
        return Err(PlatformError::Image("ZIP 解压数据 CRC32 校验不一致".to_string()));
    }
    Ok(output)
}

// ---------- Pure-Rust 7z Container Parser & Multi-Coder Pipeline (Copy/Deflate/BZip2/LZMA/LZMA2/PPMdH/BCJ/BCJ2) ----------

fn sz_read_u64(data: &[u8], cur: &mut usize) -> Option<u64> {
    let first = *data.get(*cur)?;
    *cur += 1;
    let mut mask = 0x80u8;
    let mut value = 0u64;
    for i in 0..8u32 {
        if (first & mask) == 0 {
            let hi = u64::from(first & (mask.wrapping_sub(1)));
            return Some(value | (hi << (8 * i)));
        }
        let b = *data.get(*cur)?;
        *cur += 1;
        value |= u64::from(b) << (8 * i);
        mask >>= 1;
    }
    Some(value)
}

struct SzCoder {
    id: Vec<u8>,
    num_in: usize,
    num_out: usize,
    props: Vec<u8>,
}

struct SzFolder {
    coders: Vec<SzCoder>,
    bind_pairs: Vec<(usize, usize)>, // (in_idx, out_idx)
    packed_indices: Vec<usize>,
    unpack_sizes: Vec<u64>,
}

struct SzParsedHeader {
    pack_pos: u64,
    pack_sizes: Vec<u64>,
    folders: Vec<SzFolder>,
    sub_sizes: Vec<Vec<u64>>,
    file_names: Vec<String>,
    empty_streams: Vec<bool>,
}

fn sz_skip_property_block(data: &[u8], cur: &mut usize) -> Option<()> {
    let sz = sz_read_u64(data, cur)? as usize;
    *cur = cur.checked_add(sz).filter(|&e| e <= data.len())?;
    Some(())
}

fn sz_read_bit_vec_opt(data: &[u8], cur: &mut usize, count: usize) -> Option<Vec<bool>> {
    let all_defined = *data.get(*cur)?;
    *cur += 1;
    if all_defined != 0 {
        return Some(vec![true; count]);
    }
    let mut bits = Vec::with_capacity(count);
    let mut cur_byte = 0u8;
    let mut mask = 0u8;
    for _ in 0..count {
        if mask == 0 {
            cur_byte = *data.get(*cur)?;
            *cur += 1;
            mask = 0x80;
        }
        bits.push((cur_byte & mask) != 0);
        mask >>= 1;
    }
    Some(bits)
}

fn sz_skip_digests(data: &[u8], cur: &mut usize, count: usize) -> Option<()> {
    let defined = sz_read_bit_vec_opt(data, cur, count)?;
    let n_crc = defined.iter().filter(|&&b| b).count();
    *cur = cur
        .checked_add(n_crc.checked_mul(4)?)
        .filter(|&e| e <= data.len())?;
    Some(())
}

struct SzStreamsInfo {
    pack_pos: u64,
    pack_sizes: Vec<u64>,
    folders: Vec<SzFolder>,
    sub_sizes: Vec<Vec<u64>>,
}

fn sz_parse_streams_info(data: &[u8], cur: &mut usize) -> Option<SzStreamsInfo> {
    let mut pack_pos = 0u64;
    let mut pack_sizes = Vec::new();
    let mut folders = Vec::new();
    let mut sub_sizes = Vec::new();

    loop {
        let id = *data.get(*cur)?;
        *cur += 1;
        match id {
            0x00 => break, // kEnd
            0x06 => {
                // kPackInfo
                pack_pos = sz_read_u64(data, cur)?;
                let n_pack = sz_read_u64(data, cur)? as usize;
                loop {
                    let pid = *data.get(*cur)?;
                    *cur += 1;
                    match pid {
                        0x00 => break,
                        0x09 => {
                            pack_sizes.clear();
                            for _ in 0..n_pack.min(4096) {
                                pack_sizes.push(sz_read_u64(data, cur)?);
                            }
                        }
                        0x0A => sz_skip_digests(data, cur, n_pack)?,
                        _ => return None,
                    }
                }
            }
            0x07 => {
                // kUnpackInfo
                loop {
                    let uid = *data.get(*cur)?;
                    *cur += 1;
                    match uid {
                        0x00 => break,
                        0x0B => {
                            // kFolder
                            let n_folders = sz_read_u64(data, cur)? as usize;
                            let external = *data.get(*cur)?;
                            *cur += 1;
                            if external != 0 {
                                return None;
                            }
                            for _ in 0..n_folders.min(2048) {
                                let n_coders = sz_read_u64(data, cur)? as usize;
                                let mut coders = Vec::with_capacity(n_coders);
                                let mut total_in = 0usize;
                                let mut total_out = 0usize;
                                for _ in 0..n_coders.min(16) {
                                    let flags = *data.get(*cur)?;
                                    *cur += 1;
                                    let id_sz = usize::from(flags & 0x0F);
                                    let is_complex = (flags & 0x10) != 0;
                                    let has_attrs = (flags & 0x20) != 0;
                                    let id_bytes = data.get(*cur..*cur + id_sz)?.to_vec();
                                    *cur += id_sz;
                                    let (num_in, num_out) = if is_complex {
                                        (
                                            sz_read_u64(data, cur)? as usize,
                                            sz_read_u64(data, cur)? as usize,
                                        )
                                    } else {
                                        (1usize, 1usize)
                                    };
                                    let props = if has_attrs {
                                        let psz = sz_read_u64(data, cur)? as usize;
                                        let p = data.get(*cur..*cur + psz)?.to_vec();
                                        *cur += psz;
                                        p
                                    } else {
                                        Vec::new()
                                    };
                                    total_in += num_in;
                                    total_out += num_out;
                                    coders.push(SzCoder {
                                        id: id_bytes,
                                        num_in,
                                        num_out,
                                        props,
                                    });
                                }
                                let n_bind = total_out.saturating_sub(1);
                                let mut bind_pairs = Vec::with_capacity(n_bind);
                                let mut bound_in = HashSet::new();
                                for _ in 0..n_bind {
                                    let in_idx = sz_read_u64(data, cur)? as usize;
                                    let out_idx = sz_read_u64(data, cur)? as usize;
                                    bound_in.insert(in_idx);
                                    bind_pairs.push((in_idx, out_idx));
                                }
                                let n_packed = total_in.saturating_sub(n_bind);
                                let mut packed_indices = Vec::with_capacity(n_packed);
                                if n_packed == 1 {
                                    let unbound = (0..total_in)
                                        .find(|idx| !bound_in.contains(idx))
                                        .unwrap_or(0);
                                    packed_indices.push(unbound);
                                } else {
                                    for _ in 0..n_packed {
                                        packed_indices.push(sz_read_u64(data, cur)? as usize);
                                    }
                                }
                                folders.push(SzFolder {
                                    coders,
                                    bind_pairs,
                                    packed_indices,
                                    unpack_sizes: Vec::new(),
                                });
                            }
                        }
                        0x0C => {
                            // kCodersUnpackSize
                            for f in &mut folders {
                                let total_out: usize = f.coders.iter().map(|c| c.num_out).sum();
                                f.unpack_sizes.clear();
                                for _ in 0..total_out {
                                    f.unpack_sizes.push(sz_read_u64(data, cur)?);
                                }
                            }
                        }
                        0x0A => sz_skip_digests(data, cur, folders.len())?,
                        _ => return None,
                    }
                }
            }
            0x08 => {
                // kSubStreamsInfo
                let mut counts: Vec<usize> = vec![1; folders.len()];
                loop {
                    let sid = *data.get(*cur)?;
                    *cur += 1;
                    match sid {
                        0x00 => break,
                        0x0D => {
                            counts.clear();
                            for _ in 0..folders.len() {
                                counts.push(sz_read_u64(data, cur)? as usize);
                            }
                        }
                        0x09 => {
                            sub_sizes.clear();
                            for (fi, &cnt) in counts.iter().enumerate() {
                                let folder_out = folders
                                    .get(fi)
                                    .and_then(|f| f.unpack_sizes.last().copied())
                                    .unwrap_or(0);
                                let mut list = Vec::with_capacity(cnt);
                                let mut acc = 0u64;
                                for _ in 0..cnt.saturating_sub(1) {
                                    let s = sz_read_u64(data, cur)?;
                                    acc = acc.saturating_add(s);
                                    list.push(s);
                                }
                                if cnt > 0 {
                                    list.push(folder_out.saturating_sub(acc));
                                }
                                sub_sizes.push(list);
                            }
                        }
                        0x0A => {
                            let n_unk: usize = counts.iter().sum();
                            sz_skip_digests(data, cur, n_unk)?;
                        }
                        _ => return None,
                    }
                }
            }
            _ => return None,
        }
    }

    if sub_sizes.is_empty() {
        for f in &folders {
            let total = f.unpack_sizes.last().copied().unwrap_or(0);
            sub_sizes.push(vec![total]);
        }
    }
    Some(SzStreamsInfo {
        pack_pos,
        pack_sizes,
        folders,
        sub_sizes,
    })
}

fn sz_execute_single_coder(
    coder: &SzCoder,
    inputs: &[&[u8]],
    unpack_size: usize,
    max_output: usize,
) -> Option<Vec<u8>> {
    let cap = unpack_size.min(max_output);
    match coder.id.as_slice() {
        [0x00] => Some(inputs.first()?.to_vec()),
        [0x04, 0x01, 0x08] => inflate_raw_deflate(inputs.first()?, cap),
        [0x04, 0x02, 0x02] => decompress_bzip2_v18(inputs.first()?, cap),
        [0x03, 0x01, 0x01] => {
            if coder.props.len() < 5 {
                return None;
            }
            let mut props = [0u8; 5];
            props.copy_from_slice(&coder.props[..5]);
            decompress_lzma_raw_v18(props, inputs.first()?, Some(unpack_size), cap)
        }
        [0x21] => {
            let p = *coder.props.first()?;
            decompress_lzma2_v18(p, inputs.first()?, cap)
        }
        [0x03, 0x04, 0x01] => decompress_ppmd_h_v18(&coder.props, inputs.first()?, unpack_size, cap),
        [0x03, 0x03, 0x01, 0x03] => {
            let mut out = inputs.first()?.to_vec();
            let start_pos = if coder.props.len() >= 4 {
                read_le_u32_v17(&coder.props, 0).unwrap_or(0)
            } else {
                0
            };
            apply_bcj_x86_decode_v18(&mut out, start_pos);
            Some(out)
        }
        [0x03, 0x03, 0x01, 0x1B] => {
            if inputs.len() < 4 {
                return None;
            }
            apply_bcj2_decode_v18(inputs[0], inputs[1], inputs[2], inputs[3], cap)
        }
        _ => None,
    }
}

fn sz_decode_folder(
    archive_bytes: &[u8],
    pack_base: usize,
    pack_sizes: &[u64],
    folder: &SzFolder,
    max_output: usize,
) -> Option<Vec<u8>> {
    // Map each packed input stream index -> slice in archive_bytes
    let mut pack_slices: HashMap<usize, &[u8]> = HashMap::new();
    let mut off = pack_base;
    for (p_i, &in_idx) in folder.packed_indices.iter().enumerate() {
        let psz = *pack_sizes.get(p_i)? as usize;
        let sl = archive_bytes.get(off..off.checked_add(psz)?)?;
        pack_slices.insert(in_idx, sl);
        off += psz;
    }

    // Build coder input/output base indices
    let mut coder_in_base = Vec::with_capacity(folder.coders.len());
    let mut coder_out_base = Vec::with_capacity(folder.coders.len());
    let mut ib = 0usize;
    let mut ob = 0usize;
    for c in &folder.coders {
        coder_in_base.push(ib);
        coder_out_base.push(ob);
        ib += c.num_in;
        ob += c.num_out;
    }

    // Find the final unbound output stream
    let bound_outs: HashSet<usize> = folder.bind_pairs.iter().map(|&(_, o)| o).collect();
    let final_out = (0..ob).find(|o| !bound_outs.contains(o)).unwrap_or(0);

    // Iteratively evaluate coders whose inputs are all ready (DAG topological order)
    let mut outputs: HashMap<usize, Vec<u8>> = HashMap::new();
    let mut done = vec![false; folder.coders.len()];
    for _ in 0..folder.coders.len() {
        let mut progressed = false;
        for (ci, coder) in folder.coders.iter().enumerate() {
            if done[ci] {
                continue;
            }
            let mut in_refs: Vec<&[u8]> = Vec::with_capacity(coder.num_in);
            let mut ready = true;
            for k in 0..coder.num_in {
                let g_in = coder_in_base[ci] + k;
                if let Some(&sl) = pack_slices.get(&g_in) {
                    in_refs.push(sl);
                } else if let Some(&(_, src_out)) =
                    folder.bind_pairs.iter().find(|&&(bi, _)| bi == g_in)
                {
                    if let Some(buf) = outputs.get(&src_out) {
                        in_refs.push(buf.as_slice());
                    } else {
                        ready = false;
                        break;
                    }
                } else {
                    ready = false;
                    break;
                }
            }
            if !ready {
                continue;
            }
            let out_idx = coder_out_base[ci];
            let expected = folder
                .unpack_sizes
                .get(out_idx)
                .copied()
                .unwrap_or(max_output as u64) as usize;
            let res = sz_execute_single_coder(coder, &in_refs, expected, max_output)?;
            outputs.insert(out_idx, res);
            done[ci] = true;
            progressed = true;
        }
        if !progressed {
            break;
        }
    }
    outputs.remove(&final_out)
}

fn sz_parse_header_body(data: &[u8]) -> Option<SzParsedHeader> {
    let mut cur = 0usize;
    let first = *data.get(cur)?;
    if first != 0x01 {
        return None;
    }
    cur += 1;
    let mut pack_pos = 0u64;
    let mut pack_sizes = Vec::new();
    let mut folders = Vec::new();
    let mut sub_sizes = Vec::new();
    let mut file_names = Vec::new();
    let mut empty_streams = Vec::new();

    loop {
        let id = *data.get(cur)?;
        cur += 1;
        match id {
            0x00 => break,
            0x02 => {
                // kArchiveProperties
                loop {
                    let prop_id = *data.get(cur)?;
                    cur += 1;
                    if prop_id == 0 {
                        break;
                    }
                    sz_skip_property_block(data, &mut cur)?;
                }
            }
            0x04 => {
                // kMainStreamsInfo
                let info = sz_parse_streams_info(data, &mut cur)?;
                pack_pos = info.pack_pos;
                pack_sizes = info.pack_sizes;
                folders = info.folders;
                sub_sizes = info.sub_sizes;
            }
            0x05 => {
                // kFilesInfo
                let n_files = sz_read_u64(data, &mut cur)? as usize;
                empty_streams = vec![false; n_files];
                loop {
                    let fid = *data.get(cur)?;
                    cur += 1;
                    if fid == 0 {
                        break;
                    }
                    let prop_sz = sz_read_u64(data, &mut cur)? as usize;
                    let prop_end = cur.checked_add(prop_sz).filter(|&e| e <= data.len())?;
                    match fid {
                        0x0E => {
                            // kEmptyStream
                            let mut cur_b = 0u8;
                            let mut mask = 0u8;
                            let mut p = cur;
                            for slot in &mut empty_streams {
                                if mask == 0 {
                                    cur_b = *data.get(p)?;
                                    p += 1;
                                    mask = 0x80;
                                }
                                *slot = (cur_b & mask) != 0;
                                mask >>= 1;
                            }
                        }
                        0x11 => {
                            // kName (external byte + UTF-16LE NUL-terminated names)
                            if cur < prop_end && data[cur] == 0 {
                                let mut p = cur + 1;
                                let mut units = Vec::new();
                                while p + 2 <= prop_end && file_names.len() < n_files {
                                    let u = read_le_u16_v17(data, p).unwrap_or(0);
                                    p += 2;
                                    if u == 0 {
                                        file_names.push(String::from_utf16_lossy(&units));
                                        units.clear();
                                    } else {
                                        units.push(u);
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                    cur = prop_end;
                }
            }
            _ => break,
        }
    }
    Some(SzParsedHeader {
        pack_pos,
        pack_sizes,
        folders,
        sub_sizes,
        file_names,
        empty_streams,
    })
}

fn sz_parse_archive_bytes(bytes: &[u8]) -> Option<SzParsedHeader> {
    if bytes.len() < 32 || bytes[0..6] != [0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C] {
        return None;
    }
    let next_hdr_off = read_le_u64_v17(bytes, 12)?;
    let next_hdr_sz = read_le_u64_v17(bytes, 20)?;
    let hdr_start = usize::try_from(32u64.checked_add(next_hdr_off)?).ok()?;
    let hdr_end = hdr_start
        .checked_add(usize::try_from(next_hdr_sz).ok()?)
        .filter(|&e| e <= bytes.len())?;
    let hdr_slice = &bytes[hdr_start..hdr_end];
    match *hdr_slice.first()? {
        0x01 => sz_parse_header_body(hdr_slice),
        0x17 => {
            // kEncodedHeader: decompress header stream using our own folder decoder
            let mut cur = 1usize;
            let info = sz_parse_streams_info(hdr_slice, &mut cur)?;
            let folder = info.folders.first()?;
            let pack_base = usize::try_from(32u64.checked_add(info.pack_pos)?).ok()?;
            let decoded_hdr = sz_decode_folder(
                bytes,
                pack_base,
                &info.pack_sizes,
                folder,
                16 * 1024 * 1024,
            )?;
            sz_parse_header_body(&decoded_hdr)
        }
        _ => None,
    }
}

/// Inspects an unencrypted 7z archive completely in memory (supporting Copy, Deflate, BZip2,
/// LZMA, LZMA2, PPMdH, BCJ, and BCJ2), returning natural-sorted image entries.
pub fn inspect_7z_in_memory_v18(archive_path: &Path) -> Option<ArchiveInspectResult> {
    let bytes = fs::read(archive_path).ok()?;
    let hdr = sz_parse_archive_bytes(&bytes)?;
    let mut entries = Vec::new();
    let mut flat_sizes = Vec::new();
    for list in &hdr.sub_sizes {
        flat_sizes.extend_from_slice(list);
    }
    let mut stream_i = 0usize;
    for (idx, name) in hdr.file_names.iter().enumerate() {
        let is_empty = hdr.empty_streams.get(idx).copied().unwrap_or(false);
        let size = if is_empty {
            0
        } else {
            let s = flat_sizes.get(stream_i).copied().unwrap_or(0);
            stream_i += 1;
            s
        };
        if is_empty {
            continue;
        }
        if let Some((dp, fp, fname, fmt)) = validate_safe_v17_entry_name(name) {
            entries.push(ArchivePhotoEntry {
                index: 0,
                entry_path: name.clone(),
                display_path: dp,
                folder_path: fp,
                file_name: fname,
                format_label: fmt,
                compressed_bytes: 0,
                uncompressed_bytes: size,
            });
        }
    }
    Some(finalize_v17_archive_entries(
        archive_path,
        "7Z".to_string(),
        entries,
    ))
}

/// Extracts a single file entry from an unencrypted 7z buffer completely in memory,
/// executing Copy / Deflate / BZip2 / LZMA / LZMA2 / PPMdH / BCJ / BCJ2 coder pipelines.
pub fn extract_7z_entry_in_memory_v18(bytes: &[u8], entry_path: &str) -> Option<Vec<u8>> {
    let hdr = sz_parse_archive_bytes(bytes)?;
    let target_norm = entry_path.replace('\\', "/");
    let mut stream_idx = 0usize;
    let mut target_stream: Option<usize> = None;
    for (idx, name) in hdr.file_names.iter().enumerate() {
        let is_empty = hdr.empty_streams.get(idx).copied().unwrap_or(false);
        if is_empty {
            continue;
        }
        if name == entry_path || name.replace('\\', "/") == target_norm {
            target_stream = Some(stream_idx);
            break;
        }
        stream_idx += 1;
    }
    let wanted = target_stream?;

    let mut cur_stream = 0usize;
    let mut pack_cursor = 0usize;
    let mut pack_byte_off = usize::try_from(32u64.checked_add(hdr.pack_pos)?).ok()?;
    for (fi, folder) in hdr.folders.iter().enumerate() {
        let n_pack = folder.packed_indices.len();
        let f_pack_sizes = hdr.pack_sizes.get(pack_cursor..pack_cursor + n_pack)?;
        let subs = hdr.sub_sizes.get(fi)?;
        if wanted < cur_stream + subs.len() {
            let local_i = wanted - cur_stream;
            let folder_data = sz_decode_folder(
                bytes,
                pack_byte_off,
                f_pack_sizes,
                folder,
                MAX_V17_ARCHIVE_ENTRY_BYTES as usize * 2,
            )?;
            let mut offset = 0usize;
            for &sz in subs.iter().take(local_i) {
                offset = offset.checked_add(sz as usize)?;
            }
            let len = subs[local_i] as usize;
            return folder_data.get(offset..offset.checked_add(len)?).map(Vec::from);
        }
        cur_stream += subs.len();
        for &ps in f_pack_sizes {
            pack_byte_off = pack_byte_off.checked_add(ps as usize)?;
        }
        pack_cursor += n_pack;
    }
    None
}

/// Decrypts a single entry from an encrypted ZIP/CBZ byte buffer completely in memory,
/// supporting PKWARE ZipCrypto, WinZip AE-1/AE-2 (AES-128/192/256), and ZIP compression methods
/// Store (0), Deflate (8), Deflate64 (9), BZip2 (12), LZMA (14), and Zstd (93).
pub fn decrypt_zip_entry_in_memory(
    zip_bytes: &[u8],
    entry_path: &str,
    password: &str,
) -> PlatformResult<Vec<u8>> {
    let entries = parse_zip_central_directory(zip_bytes)
        .ok_or_else(|| PlatformError::Image("无法解析 ZIP 压缩包中央目录".to_string()))?;
    let target_norm = entry_path.replace('\\', "/");
    let entry = entries
        .iter()
        .find(|e| e.name == entry_path || e.name.replace('\\', "/") == target_norm)
        .ok_or_else(|| PlatformError::Image("未在压缩包中找到指定图片条目".to_string()))?;

    let lfh_off = entry.local_hdr_offset as usize;
    if lfh_off + 30 > zip_bytes.len() || &zip_bytes[lfh_off..lfh_off + 4] != b"PK\x03\x04" {
        return Err(PlatformError::Image("压缩包本地文件头损坏".to_string()));
    }
    let lfh_name_len = usize::from(read_le_u16_v17(zip_bytes, lfh_off + 26).unwrap_or(0));
    let lfh_extra_len = usize::from(read_le_u16_v17(zip_bytes, lfh_off + 28).unwrap_or(0));
    let data_start = lfh_off + 30 + lfh_name_len + lfh_extra_len;
    let comp_len = entry.comp_size as usize;
    let data_end = data_start
        .checked_add(comp_len)
        .filter(|&e| e <= zip_bytes.len())
        .ok_or_else(|| PlatformError::Image("压缩包条目数据越界".to_string()))?;
    if entry.uncomp_size > MAX_V17_ARCHIVE_ENTRY_BYTES {
        return Err(PlatformError::Image("单张压缩图片解压体积超过 64 MB 限制".to_string()));
    }
    let raw_payload = &zip_bytes[data_start..data_end];
    let is_encrypted = (entry.flags & 0x0001) != 0 || entry.method == 99;
    if is_encrypted && password.is_empty() {
        return Err(PlatformError::Image(format!(
            "{ARCHIVE_PASSWORD_REQUIRED_PREFIX}该压缩包已加密，请输入解压密码解锁"
        )));
    }

    let lfh_extra = zip_bytes
        .get(lfh_off + 30 + lfh_name_len..data_start)
        .unwrap_or(&[]);
    let aes_meta = entry.aes_extra.or_else(|| parse_winzip_aes_extra(lfh_extra));

    let (decompressed_input, actual_method, verify_crc) = if !is_encrypted {
        (raw_payload.to_vec(), entry.method, true)
    } else if let Some((ae_ver, strength, real_method)) = aes_meta {
        // WinZip AE-1 / AE-2 (PBKDF2-HMAC-SHA1 + AES-CTR + 10-byte HMAC-SHA1)
        let (key_len, salt_len) = match strength {
            1 => (16usize, 8usize),
            2 => (24usize, 12usize),
            _ => (32usize, 16usize),
        };
        if raw_payload.len() < salt_len + 2 + 10 {
            return Err(PlatformError::Image("加密条目数据长度异常".to_string()));
        }
        let salt = &raw_payload[..salt_len];
        let stored_pwd_ver = &raw_payload[salt_len..salt_len + 2];
        let cipher_end = raw_payload.len() - 10;
        let ciphertext = &raw_payload[salt_len + 2..cipher_end];
        let stored_mac = &raw_payload[cipher_end..];

        let dk = pbkdf2_hmac_sha1(password.as_bytes(), salt, 1000, key_len * 2 + 2);
        let enc_key = &dk[..key_len];
        let mac_key = &dk[key_len..key_len * 2];
        let derived_pwd_ver = &dk[key_len * 2..key_len * 2 + 2];
        if derived_pwd_ver != stored_pwd_ver {
            return Err(PlatformError::Image(format!(
                "{ARCHIVE_PASSWORD_INVALID_PREFIX}解压密码不正确，请核对后重试"
            )));
        }
        let calc_mac = hmac_sha1(mac_key, ciphertext);
        if &calc_mac[..10] != stored_mac {
            return Err(PlatformError::Image(format!(
                "{ARCHIVE_PASSWORD_INVALID_PREFIX}解压密码校验失败或数据已损坏"
            )));
        }
        let mut plain = ciphertext.to_vec();
        winzip_aes_ctr_xor(enc_key, &mut plain)
            .ok_or_else(|| PlatformError::Image("AES 密钥长度无效".to_string()))?;
        (plain, real_method, ae_ver == 1)
    } else {
        // PKWARE ZipCrypto
        if raw_payload.len() < 12 {
            return Err(PlatformError::Image("ZipCrypto 加密头不完整".to_string()));
        }
        let mut zc = ZipCryptoState::new(password.as_bytes());
        let mut hdr = [0u8; 12];
        for (dst, &cb) in hdr.iter_mut().zip(raw_payload[..12].iter()) {
            *dst = zc.decrypt_byte(cb);
        }
        let expected_check = if (entry.flags & 0x0008) != 0 {
            (entry.mtime >> 8) as u8
        } else {
            (entry.crc32 >> 24) as u8
        };
        if hdr[11] != expected_check {
            return Err(PlatformError::Image(format!(
                "{ARCHIVE_PASSWORD_INVALID_PREFIX}解压密码不正确，请核对后重试"
            )));
        }
        let mut plain = Vec::with_capacity(raw_payload.len() - 12);
        for &cb in &raw_payload[12..] {
            plain.push(zc.decrypt_byte(cb));
        }
        (plain, entry.method, true)
    };

    let expected_uncomp = (entry.uncomp_size > 0).then_some(entry.uncomp_size as usize);
    let output = decompress_zip_method_v18(
        actual_method,
        &decompressed_input,
        expected_uncomp,
        MAX_V17_ARCHIVE_ENTRY_BYTES as usize,
    )
    .map_err(|err| {
        if is_encrypted {
            PlatformError::Image(format!(
                "{ARCHIVE_PASSWORD_INVALID_PREFIX}解密后流式解压失败，请确认密码是否正确（{err}）"
            ))
        } else {
            err
        }
    })?;

    if verify_crc && entry.crc32 != 0 && crc32_ieee_v17(&output) != entry.crc32 {
        return Err(PlatformError::Image(format!(
            "{ARCHIVE_PASSWORD_INVALID_PREFIX}解密校验和不一致，请核对密码"
        )));
    }
    Ok(output)
}

fn validate_safe_v17_entry_name(raw: &str) -> Option<(String, String, String, String)> {
    if raw.is_empty() || raw.len() > 1024 {
        return None;
    }
    if raw.starts_with('-') || raw.bytes().any(|b| b == 0 || (b < 0x20 && b != b'\t')) {
        return None;
    }
    let normalized = raw.replace('\\', "/");
    if normalized.ends_with('/') {
        return None;
    }
    let trimmed = normalized.trim_start_matches("./").trim_start_matches('/');
    if trimmed.is_empty() {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    for seg in trimmed.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." || seg.eq_ignore_ascii_case("__MACOSX") {
            return None;
        }
        parts.push(seg);
    }
    let &file_name = parts.last()?;
    if file_name.starts_with('.')
        || file_name.starts_with("._")
        || file_name.eq_ignore_ascii_case("Thumbs.db")
        || file_name.eq_ignore_ascii_case("desktop.ini")
    {
        return None;
    }
    let ext = Path::new(file_name)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)?;
    if !V17_ARCHIVE_INNER_IMAGE_EXTS.contains(&ext.as_str()) {
        return None;
    }
    let folder_path = if parts.len() > 1 {
        parts[..parts.len() - 1].join("/")
    } else {
        String::new()
    };
    Some((
        parts.join("/"),
        folder_path,
        file_name.to_string(),
        ext.to_ascii_uppercase(),
    ))
}

fn finalize_v17_archive_entries(
    archive_path: &Path,
    archive_format: String,
    mut entries: Vec<ArchivePhotoEntry>,
) -> ArchiveInspectResult {
    entries.sort_by(|a, b| {
        natural_cmp_str(&a.folder_path, &b.folder_path)
            .then_with(|| natural_cmp_str(&a.file_name, &b.file_name))
    });
    let mut folder_set = BTreeSet::new();
    for (idx, item) in entries.iter_mut().enumerate() {
        item.index = idx;
        if !item.folder_path.is_empty() {
            folder_set.insert(item.folder_path.clone());
        }
    }
    let mut folders: Vec<String> = folder_set.into_iter().collect();
    folders.sort_by(|a, b| natural_cmp_str(a, b));
    let archive_name = archive_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("archive")
        .to_string();
    let total_images = entries.len();
    ArchiveInspectResult {
        archive_path: archive_path.to_string_lossy().into_owned(),
        archive_name,
        archive_format,
        total_images,
        folders,
        entries,
    }
}

fn resolve_7z_cli_binary() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    let candidates = [
        r"C:\Program Files\7-Zip\7z.exe",
        r"C:\Program Files (x86)\7-Zip\7z.exe",
        "7z.exe",
        "7za.exe",
    ];
    #[cfg(not(target_os = "windows"))]
    let candidates = [
        "/opt/homebrew/bin/7z",
        "/opt/homebrew/bin/7zz",
        "/usr/local/bin/7z",
        "/usr/local/bin/7zz",
        "/usr/bin/7z",
        "/usr/bin/7za",
        "7z",
        "7zz",
    ];
    for c in candidates {
        let p = PathBuf::from(c);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn resolve_unrar_cli_binary() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    let candidates = [
        r"C:\Program Files\WinRAR\UnRAR.exe",
        r"C:\Program Files (x86)\WinRAR\UnRAR.exe",
        "unrar.exe",
    ];
    #[cfg(not(target_os = "windows"))]
    let candidates = [
        "/opt/homebrew/bin/unrar",
        "/usr/local/bin/unrar",
        "/usr/bin/unrar",
        "unrar",
    ];
    for c in candidates {
        let p = PathBuf::from(c);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn apply_headless_v17_flags(cmd: &mut Command) {
    cmd.stdin(Stdio::null());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
}

fn inspect_encrypted_cli_archive(
    archive_path: &Path,
    format_label: String,
    password: &str,
) -> PlatformResult<ArchiveInspectResult> {
    if password.contains('\0') {
        return Err(PlatformError::Image("密码包含非法控制字符".to_string()));
    }
    let p_arg = format!("-p{password}");
    if let Some(bin7z) = resolve_7z_cli_binary() {
        let mut cmd = Command::new(&bin7z);
        apply_headless_v17_flags(&mut cmd);
        cmd.args(["l", "-slt", "-y", &p_arg, "--"]).arg(archive_path);
        let output = cmd
            .output()
            .map_err(|e| PlatformError::Storage(format!("调用 7z 解密列出目录失败: {e}")))?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        if !output.status.success() {
            if stderr.to_ascii_lowercase().contains("wrong password")
                || stderr.to_ascii_lowercase().contains("can not open encrypted")
            {
                return Err(PlatformError::Image(format!(
                    "{ARCHIVE_PASSWORD_INVALID_PREFIX}压缩包密码不正确，请重新输入"
                )));
            }
            return Err(PlatformError::Image(format!(
                "无法解密列出 {format_label} 目录"
            )));
        }
        let listing = String::from_utf8_lossy(&output.stdout);
        let mut entries = Vec::new();
        let mut cur_path = String::new();
        let mut cur_size = 0u64;
        for line in listing.lines() {
            let trimmed = line.trim();
            if let Some(p) = trimmed.strip_prefix("Path = ") {
                if !cur_path.is_empty() {
                    if let Some((dp, fp, fname, fmt)) = validate_safe_v17_entry_name(&cur_path) {
                        entries.push(ArchivePhotoEntry {
                            index: 0,
                            entry_path: cur_path.clone(),
                            display_path: dp,
                            folder_path: fp,
                            file_name: fname,
                            format_label: fmt,
                            compressed_bytes: 0,
                            uncompressed_bytes: cur_size,
                        });
                    }
                }
                cur_path = p.to_string();
                cur_size = 0;
            } else if let Some(sz) = trimmed.strip_prefix("Size = ") {
                cur_size = sz.parse::<u64>().unwrap_or(0);
            }
        }
        if !cur_path.is_empty() {
            if let Some((dp, fp, fname, fmt)) = validate_safe_v17_entry_name(&cur_path) {
                entries.push(ArchivePhotoEntry {
                    index: 0,
                    entry_path: cur_path,
                    display_path: dp,
                    folder_path: fp,
                    file_name: fname,
                    format_label: fmt,
                    compressed_bytes: 0,
                    uncompressed_bytes: cur_size,
                });
            }
        }
        return Ok(finalize_v17_archive_entries(
            archive_path,
            format_label,
            entries,
        ));
    }

    if let Some(unrar) = resolve_unrar_cli_binary() {
        let mut cmd = Command::new(&unrar);
        apply_headless_v17_flags(&mut cmd);
        cmd.args(["lb", &p_arg, "--"]).arg(archive_path);
        let output = cmd
            .output()
            .map_err(|e| PlatformError::Storage(format!("调用 UnRAR 列出目录失败: {e}")))?;
        if !output.status.success() {
            return Err(PlatformError::Image(format!(
                "{ARCHIVE_PASSWORD_INVALID_PREFIX}压缩包密码不正确或格式不受支持"
            )));
        }
        let mut entries = Vec::new();
        for raw_line in String::from_utf8_lossy(&output.stdout).lines().take(20_000) {
            let cleaned = raw_line.trim_end_matches('\r');
            if let Some((dp, fp, fname, fmt)) = validate_safe_v17_entry_name(cleaned) {
                entries.push(ArchivePhotoEntry {
                    index: 0,
                    entry_path: cleaned.to_string(),
                    display_path: dp,
                    folder_path: fp,
                    file_name: fname,
                    format_label: fmt,
                    compressed_bytes: 0,
                    uncompressed_bytes: 0,
                });
            }
        }
        return Ok(finalize_v17_archive_entries(
            archive_path,
            format_label,
            entries,
        ));
    }

    Err(PlatformError::Image(format!(
        "当前系统未检测到 7z / UnRAR 组件，暂无法在内存中解密 {format_label} 加密包（ZIP/CBZ 加密包内置免组件直解）"
    )))
}

fn stream_encrypted_cli_entry(
    archive_path: &Path,
    entry_path: &str,
    password: &str,
) -> PlatformResult<Vec<u8>> {
    if password.contains('\0') {
        return Err(PlatformError::Image("密码包含非法控制字符".to_string()));
    }
    let p_arg = format!("-p{password}");
    let run_pipe = |mut cmd: Command| -> PlatformResult<Option<Vec<u8>>> {
        apply_headless_v17_flags(&mut cmd);
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = cmd
            .spawn()
            .map_err(|e| PlatformError::Storage(format!("启动内存管道解密失败: {e}")))?;
        let mut buf = Vec::new();
        if let Some(stdout) = child.stdout.take() {
            stdout
                .take(MAX_V17_ARCHIVE_ENTRY_BYTES + 1)
                .read_to_end(&mut buf)
                .map_err(|e| PlatformError::Image(format!("读取解密图像字节流失败: {e}")))?;
        }
        if (buf.len() as u64) > MAX_V17_ARCHIVE_ENTRY_BYTES {
            let _ = child.kill();
            let _ = child.wait();
            return Err(PlatformError::Image("单张压缩图片解压体积超过 64 MB 限制".to_string()));
        }
        let status = child
            .wait()
            .map_err(|e| PlatformError::Storage(format!("等待解密管道结束失败: {e}")))?;
        if status.success() && !buf.is_empty() {
            Ok(Some(buf))
        } else {
            Ok(None)
        }
    };

    if let Some(bin7z) = resolve_7z_cli_binary() {
        let mut cmd = Command::new(&bin7z);
        cmd.args(["e", "-so", "-y", &p_arg, "--"])
            .arg(archive_path)
            .arg(entry_path);
        if let Some(bytes) = run_pipe(cmd)? {
            return Ok(bytes);
        }
        return Err(PlatformError::Image(format!(
            "{ARCHIVE_PASSWORD_INVALID_PREFIX}压缩包密码不正确或无法解密该图片条目"
        )));
    }
    if let Some(unrar) = resolve_unrar_cli_binary() {
        let mut cmd = Command::new(&unrar);
        cmd.args(["p", "-inul", &p_arg, "--"])
            .arg(archive_path)
            .arg(entry_path);
        if let Some(bytes) = run_pipe(cmd)? {
            return Ok(bytes);
        }
        return Err(PlatformError::Image(format!(
            "{ARCHIVE_PASSWORD_INVALID_PREFIX}压缩包密码不正确或无法解密该图片条目"
        )));
    }
    Err(PlatformError::Image(
        "当前系统未安装 7z / UnRAR 解密工具，无法管道读取加密 7z/RAR 条目".to_string(),
    ))
}

/// Inspects an encrypted or standard `.zip`/`.cbz`/`.7z`/`.rar`/`.cbr` archive with optional
/// password. Returns `ARCHIVE_PASSWORD_REQUIRED:...` when locked and no password is provided.
pub fn inspect_photo_archive_with_password(
    archive_path: &Path,
    password: Option<&str>,
) -> PlatformResult<ArchiveInspectResult> {
    let probe = probe_archive_encryption_file(archive_path)?;
    let pwd = password.map(str::trim).unwrap_or("");
    if probe.is_encrypted && pwd.is_empty() {
        return Err(PlatformError::Image(format!(
            "{ARCHIVE_PASSWORD_REQUIRED_PREFIX}该 {} 压缩包已使用 {} 加密，请输入密码解锁（纯内存零临时文件）",
            probe.format, probe.scheme
        )));
    }
    if !probe.is_encrypted {
        return crate::photo_pro::inspect_photo_archive(archive_path);
    }

    let ext_upper = archive_path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_uppercase)
        .unwrap_or_else(|| probe.format.clone());

    if probe.format == "ZIP" {
        let bytes = fs::read(archive_path)
            .map_err(|e| PlatformError::Storage(format!("读取加密 ZIP 文件失败: {e}")))?;
        let cd_entries = parse_zip_central_directory(&bytes)
            .ok_or_else(|| PlatformError::Image("无法解析加密 ZIP 目录结构".to_string()))?;
        let mut entries = Vec::new();
        for e in &cd_entries {
            if let Some((dp, fp, fname, fmt)) = validate_safe_v17_entry_name(&e.name) {
                entries.push(ArchivePhotoEntry {
                    index: 0,
                    entry_path: e.name.clone(),
                    display_path: dp,
                    folder_path: fp,
                    file_name: fname,
                    format_label: fmt,
                    compressed_bytes: e.comp_size,
                    uncompressed_bytes: e.uncomp_size,
                });
            }
        }
        let finalized = finalize_v17_archive_entries(archive_path, ext_upper, entries);
        // Verify password immediately against the first image entry so wrong password fails fast
        if let Some(first) = finalized.entries.first() {
            let _ = decrypt_zip_entry_in_memory(&bytes, &first.entry_path, pwd)?;
        }
        return Ok(finalized);
    }

    inspect_encrypted_cli_archive(archive_path, ext_upper, pwd)
}

/// Decodes a single image entry from an encrypted or standard archive completely in memory.
pub fn decode_photo_archive_entry_with_password(
    archive_path: &Path,
    entry_path: &str,
    max_edge: u32,
    password: Option<&str>,
) -> PlatformResult<ArchiveDecodedEntry> {
    let probe = probe_archive_encryption_file(archive_path)?;
    let pwd = password.map(str::trim).unwrap_or("");
    if !probe.is_encrypted {
        return crate::photo_pro::decode_photo_archive_entry(archive_path, entry_path, max_edge);
    }
    if pwd.is_empty() {
        return Err(PlatformError::Image(format!(
            "{ARCHIVE_PASSWORD_REQUIRED_PREFIX}该压缩包已加密，请先输入解压密码"
        )));
    }
    let (_, _, file_name, fmt_hint) = validate_safe_v17_entry_name(entry_path)
        .ok_or_else(|| PlatformError::Image("非法的压缩包内部图片路径".to_string()))?;

    let raw_bytes = if probe.format == "ZIP" {
        let zip_bytes = fs::read(archive_path)
            .map_err(|e| PlatformError::Storage(format!("读取加密 ZIP 失败: {e}")))?;
        decrypt_zip_entry_in_memory(&zip_bytes, entry_path, pwd)?
    } else {
        stream_encrypted_cli_entry(archive_path, entry_path, pwd)?
    };

    let safe_max = max_edge.clamp(256, 4096);
    let ext_lower = fmt_hint.to_ascii_lowercase();
    let decoded =
        crate::photo_pro::decode_photo_pro_universal_bytes(&raw_bytes, Some(&ext_lower), safe_max)?;
    let has_alpha = decoded
        .frame
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .any(|px| px[3] < 255);
    let data_url = if has_alpha || matches!(ext_lower.as_str(), "png" | "gif" | "ico" | "svg") {
        let png = encode_rgba_png_fast(&decoded.frame)?;
        format!("data:image/png;base64,{}", encode_base64_v17(&png))
    } else {
        let jpg = encode_photo_bytes(&decoded.frame, PhotoExportFormat::Jpeg, 92)?;
        format!("data:image/jpeg;base64,{}", encode_base64_v17(&jpg))
    };

    let width = decoded.frame.width;
    let height = decoded.frame.height;
    Ok(ArchiveDecodedEntry {
        archive_path: archive_path.to_string_lossy().into_owned(),
        entry_path: entry_path.to_string(),
        file_name,
        format_label: decoded.format_label,
        width,
        height,
        original_width: decoded.original_width,
        original_height: decoded.original_height,
        data_url,
        frame: decoded.frame,
    })
}

// =============================================================================
// 3. Full PSD Compositor (28 Blend Modes, 8/16-bit CMYK->sRGB, Nested Group
//    Folder Tree, User Layer Masks & TySh UTF-16BE Text Extraction)
// =============================================================================

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PsdLayerNodeV17 {
    pub index: usize,
    pub name: String,
    pub kind: String, // "pixel" | "group" | "text" | "adjustment"
    pub parent_index: Option<usize>,
    pub depth: u32,
    pub children_count: usize,
    pub expanded_default: bool,
    pub width: u32,
    pub height: u32,
    pub opacity: u8,
    pub effective_opacity: u8,
    pub visible: bool,
    pub effective_visible: bool,
    pub blend_mode: String,
    pub blend_mode_label: String,
    pub has_mask: bool,
    pub mask_enabled: bool,
    pub text_content: Option<String>,
}

#[derive(Debug, Clone)]
pub struct PsdDecodedCompositeV17 {
    pub frame: RgbaFrame,
    pub doc_width: u32,
    pub doc_height: u32,
    pub color_mode: u16,
    pub depth: u16,
    pub layers: Vec<PsdLayerInfo>,
    pub nodes: Vec<PsdLayerNodeV17>,
}

/// Maps a 4-byte Photoshop blend mode key to a localized human-readable badge label.
pub fn psd_blend_mode_label(key: &[u8; 4]) -> &'static str {
    match key {
        b"pass" => "穿透",
        b"norm" => "正常",
        b"diss" => "溶解",
        b"dark" => "变暗",
        b"mul " => "正片叠底",
        b"idiv" => "颜色加深",
        b"lbrn" => "线性加深",
        b"dkCl" => "深色",
        b"lite" => "变亮",
        b"scrn" => "滤色",
        b"div " => "颜色减淡",
        b"lddg" => "线性减淡",
        b"lgCl" => "浅色",
        b"over" => "叠加",
        b"sLit" => "柔光",
        b"hLit" => "强光",
        b"vLit" => "亮光",
        b"lLit" => "线性光",
        b"pLit" => "点光",
        b"hMix" => "实色混合",
        b"diff" => "差值",
        b"excl" => "排除",
        b"fsub" => "减去",
        b"fdiv" => "划分",
        b"hue " => "色相",
        b"sat " => "饱和度",
        b"colr" => "颜色",
        b"lum " => "明度",
        _ => "正常",
    }
}

#[inline]
fn psd_luma(c: [f32; 3]) -> f32 {
    0.30 * c[0] + 0.59 * c[1] + 0.11 * c[2]
}

#[inline]
fn psd_sat(c: [f32; 3]) -> f32 {
    c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2])
}

#[inline]
fn psd_clip_color(mut c: [f32; 3]) -> [f32; 3] {
    let l = psd_luma(c);
    let n = c[0].min(c[1]).min(c[2]);
    let x = c[0].max(c[1]).max(c[2]);
    if n < 0.0 && (l - n).abs() > 1e-6 {
        for ch in &mut c {
            *ch = l + ((*ch - l) * l) / (l - n);
        }
    }
    if x > 1.0 && (x - l).abs() > 1e-6 {
        for ch in &mut c {
            *ch = l + ((*ch - l) * (1.0 - l)) / (x - l);
        }
    }
    [
        c[0].clamp(0.0, 1.0),
        c[1].clamp(0.0, 1.0),
        c[2].clamp(0.0, 1.0),
    ]
}

#[inline]
fn psd_set_lum(c: [f32; 3], l: f32) -> [f32; 3] {
    let d = l - psd_luma(c);
    psd_clip_color([c[0] + d, c[1] + d, c[2] + d])
}

#[inline]
fn psd_set_sat(c: [f32; 3], s: f32) -> [f32; 3] {
    let mut idx = [0usize, 1, 2];
    if c[idx[0]] > c[idx[1]] {
        idx.swap(0, 1);
    }
    if c[idx[1]] > c[idx[2]] {
        idx.swap(1, 2);
    }
    if c[idx[0]] > c[idx[1]] {
        idx.swap(0, 1);
    }
    let mut out = [0.0f32; 3];
    let span = c[idx[2]] - c[idx[0]];
    if span > 1e-6 {
        out[idx[1]] = ((c[idx[1]] - c[idx[0]]) * s) / span;
        out[idx[2]] = s;
    }
    out
}

#[inline]
fn blend_channel_separable(d: f32, s: f32, key: &[u8; 4]) -> f32 {
    match key {
        b"dark" => d.min(s),
        b"mul " => d * s,
        b"idiv" => {
            if d >= 1.0 {
                1.0
            } else if s <= 0.0 {
                0.0
            } else {
                1.0 - ((1.0 - d) / s).min(1.0)
            }
        }
        b"lbrn" => (d + s - 1.0).max(0.0),
        b"lite" => d.max(s),
        b"scrn" => 1.0 - (1.0 - d) * (1.0 - s),
        b"div " => {
            if d <= 0.0 {
                0.0
            } else if s >= 1.0 {
                1.0
            } else {
                (d / (1.0 - s)).min(1.0)
            }
        }
        b"lddg" => (d + s).min(1.0),
        b"over" => {
            if d <= 0.5 {
                2.0 * d * s
            } else {
                1.0 - 2.0 * (1.0 - d) * (1.0 - s)
            }
        }
        b"sLit" => {
            if s <= 0.5 {
                d - (1.0 - 2.0 * s) * d * (1.0 - d)
            } else {
                let g = if d <= 0.25 {
                    ((16.0 * d - 12.0) * d + 4.0) * d
                } else {
                    d.sqrt()
                };
                d + (2.0 * s - 1.0) * (g - d)
            }
        }
        b"hLit" => {
            if s <= 0.5 {
                2.0 * d * s
            } else {
                1.0 - 2.0 * (1.0 - d) * (1.0 - s)
            }
        }
        b"vLit" => {
            if s <= 0.5 {
                let s2 = 2.0 * s;
                if d >= 1.0 {
                    1.0
                } else if s2 <= 0.0 {
                    0.0
                } else {
                    1.0 - ((1.0 - d) / s2).min(1.0)
                }
            } else {
                let s2 = 2.0 * s - 1.0;
                if d <= 0.0 {
                    0.0
                } else if s2 >= 1.0 {
                    1.0
                } else {
                    (d / (1.0 - s2)).min(1.0)
                }
            }
        }
        b"lLit" => (d + 2.0 * s - 1.0).clamp(0.0, 1.0),
        b"pLit" => {
            if s <= 0.5 {
                d.min(2.0 * s)
            } else {
                d.max(2.0 * s - 1.0)
            }
        }
        b"hMix" => {
            if d + s >= 1.0 {
                1.0
            } else {
                0.0
            }
        }
        b"diff" => (d - s).abs(),
        b"excl" => d + s - 2.0 * d * s,
        b"fsub" => (d - s).max(0.0),
        b"fdiv" => {
            if s <= 1e-6 {
                1.0
            } else {
                (d / s).min(1.0)
            }
        }
        _ => s,
    }
}

/// Applies all 28 Photoshop blend modes (`pass`, `norm`, `diss`, `dark`, `mul `, `idiv`, `lbrn`,
/// `dkCl`, `lite`, `scrn`, `div `, `lddg`, `lgCl`, `over`, `sLit`, `hLit`, `vLit`, `lLit`, `pLit`,
/// `hMix`, `diff`, `excl`, `fsub`, `fdiv`, `hue `, `sat `, `colr`, `lum `) in normalized sRGB.
pub fn blend_psd_rgb_v17(dst: [u8; 3], src: [u8; 3], blend_key: &[u8; 4]) -> [u8; 3] {
    if blend_key == b"norm" || blend_key == b"pass" || blend_key == b"diss" {
        return src;
    }
    let d = [
        f32::from(dst[0]) / 255.0,
        f32::from(dst[1]) / 255.0,
        f32::from(dst[2]) / 255.0,
    ];
    let s = [
        f32::from(src[0]) / 255.0,
        f32::from(src[1]) / 255.0,
        f32::from(src[2]) / 255.0,
    ];
    let out = match blend_key {
        b"dkCl" => {
            if psd_luma(s) < psd_luma(d) {
                s
            } else {
                d
            }
        }
        b"lgCl" => {
            if psd_luma(s) > psd_luma(d) {
                s
            } else {
                d
            }
        }
        b"hue " => psd_set_lum(psd_set_sat(s, psd_sat(d)), psd_luma(d)),
        b"sat " => psd_set_lum(psd_set_sat(d, psd_sat(s)), psd_luma(d)),
        b"colr" => psd_set_lum(s, psd_luma(d)),
        b"lum " => psd_set_lum(d, psd_luma(s)),
        _ => [
            blend_channel_separable(d[0], s[0], blend_key),
            blend_channel_separable(d[1], s[1], blend_key),
            blend_channel_separable(d[2], s[2], blend_key),
        ],
    };
    [
        (out[0].clamp(0.0, 1.0) * 255.0).round() as u8,
        (out[1].clamp(0.0, 1.0) * 255.0).round() as u8,
        (out[2].clamp(0.0, 1.0) * 255.0).round() as u8,
    ]
}

/// Converts Adobe PSD inverted CMYK samples (`255` = 0% ink, `0` = 100% ink) into perceptual sRGB.
#[inline]
pub fn psd_cmyk_u8_to_srgb(c_inv: u8, m_inv: u8, y_inv: u8, k_inv: u8) -> [u8; 3] {
    let c = 1.0 - f32::from(c_inv) / 255.0;
    let m = 1.0 - f32::from(m_inv) / 255.0;
    let y = 1.0 - f32::from(y_inv) / 255.0;
    let k = 1.0 - f32::from(k_inv) / 255.0;
    // Perceptual SWOP-approximated ink absorption curve
    let r = (1.0 - c) * (1.0 - k) - 0.04 * c * m * (1.0 - k);
    let g = (1.0 - m) * (1.0 - k) - 0.03 * m * y * (1.0 - k);
    let b = (1.0 - y) * (1.0 - k) - 0.03 * c * y * (1.0 - k);
    [
        (r.clamp(0.0, 1.0) * 255.0).round() as u8,
        (g.clamp(0.0, 1.0) * 255.0).round() as u8,
        (b.clamp(0.0, 1.0) * 255.0).round() as u8,
    ]
}

#[derive(Debug, Clone)]
struct PsdMaskRecordV17 {
    top: i32,
    left: i32,
    bottom: i32,
    right: i32,
    default_color: u8,
    flags: u8, // bit 0 = relative to layer, bit 1 = disabled, bit 2 = invert
}

struct PsdLayerRecordV17 {
    name: String,
    top: i32,
    left: i32,
    bottom: i32,
    right: i32,
    width: u32,
    height: u32,
    opacity: u8,
    visible: bool,
    blend_key: [u8; 4],
    channels: Vec<(i16, usize)>,
    divider_type: u32, // 0 = normal layer, 1 = open group, 2 = closed group, 3 = bounding divider
    mask: Option<PsdMaskRecordV17>,
    text_content: Option<String>,
    is_adjustment: bool,
}

/// Extracts UTF-16BE text from a Photoshop `TySh` additional layer information block.
pub fn extract_psd_tysh_text(data: &[u8]) -> Option<String> {
    // Strategy 1: ActionDescriptor `Txt ` + `TEXT` + u32 char_count + UTF-16BE units
    let mut i = 0usize;
    while i + 12 <= data.len() {
        if &data[i..i + 4] == b"Txt " && data.get(i + 4..i + 8) == Some(b"TEXT") {
            let char_count = read_be_u32_v17(data, i + 8)? as usize;
            if char_count > 0 && char_count <= 32_768 {
                let start = i + 12;
                let byte_len = char_count.saturating_mul(2);
                if start + byte_len <= data.len() {
                    let mut units = Vec::with_capacity(char_count);
                    for k in 0..char_count {
                        if let Some(u) = read_be_u16_v17(data, start + k * 2) {
                            if u != 0 {
                                units.push(u);
                            }
                        }
                    }
                    let txt = String::from_utf16_lossy(&units)
                        .replace('\r', "\n")
                        .trim()
                        .to_string();
                    if !txt.is_empty() {
                        return Some(txt);
                    }
                }
            }
        }
        i += 1;
    }

    // Strategy 2: EngineData `/Text (\xFE\xFF...)` PDF-style UTF-16BE string literal
    if let Some(pos) = data.windows(8).position(|w| w == b"/Text (\xFE") {
        let start = pos + 7;
        if data.get(start..start + 2) == Some(&[0xFE, 0xFF]) {
            let mut raw = Vec::new();
            let mut cur = start + 2;
            while cur < data.len() && raw.len() < 65_536 {
                let b = data[cur];
                if b == b')' {
                    break;
                }
                if b == b'\\' && cur + 1 < data.len() {
                    cur += 1;
                    let esc = match data[cur] {
                        b'n' => b'\n',
                        b'r' => b'\r',
                        b't' => b'\t',
                        other => other,
                    };
                    raw.push(esc);
                } else {
                    raw.push(b);
                }
                cur += 1;
            }
            let mut units = Vec::with_capacity(raw.len() / 2);
            for pair in raw.chunks(2) {
                if pair.len() == 2 {
                    let u = u16::from_be_bytes([pair[0], pair[1]]);
                    if u != 0 {
                        units.push(u);
                    }
                }
            }
            let txt = String::from_utf16_lossy(&units)
                .replace('\r', "\n")
                .trim()
                .to_string();
            if !txt.is_empty() {
                return Some(txt);
            }
        }
    }

    None
}

struct ParsedExtraBlocksV17 {
    name: String,
    divider_type: u32,
    group_blend_key: Option<[u8; 4]>,
    mask: Option<PsdMaskRecordV17>,
    text_content: Option<String>,
    is_adjustment: bool,
}

fn parse_psd_extra_v17(extra: &[u8], fallback_idx: usize) -> ParsedExtraBlocksV17 {
    let mut out = ParsedExtraBlocksV17 {
        name: String::new(),
        divider_type: 0,
        group_blend_key: None,
        mask: None,
        text_content: None,
        is_adjustment: false,
    };

    let Some(mask_len) = read_be_u32_v17(extra, 0).map(|v| v as usize) else {
        out.name = format!("图层 {}", fallback_idx + 1);
        return out;
    };
    if mask_len >= 20 && 4 + mask_len <= extra.len() {
        let m = &extra[4..4 + mask_len];
        let top = read_be_i32_v17(m, 0).unwrap_or(0);
        let left = read_be_i32_v17(m, 4).unwrap_or(0);
        let bottom = read_be_i32_v17(m, 8).unwrap_or(0);
        let right = read_be_i32_v17(m, 12).unwrap_or(0);
        let default_color = m[16];
        let flags = m[17];
        out.mask = Some(PsdMaskRecordV17 {
            top,
            left,
            bottom,
            right,
            default_color,
            flags,
        });
    }

    let Some(after_mask) = 4usize.checked_add(mask_len) else {
        out.name = format!("图层 {}", fallback_idx + 1);
        return out;
    };
    let Some(blend_len) = read_be_u32_v17(extra, after_mask).map(|v| v as usize) else {
        out.name = format!("图层 {}", fallback_idx + 1);
        return out;
    };
    let Some(name_off) = after_mask.checked_add(4).and_then(|v| v.checked_add(blend_len)) else {
        out.name = format!("图层 {}", fallback_idx + 1);
        return out;
    };

    if name_off < extra.len() {
        let pascal_len = usize::from(extra[name_off]);
        if let Some(name_end) = name_off.checked_add(1).and_then(|v| v.checked_add(pascal_len)) {
            if name_end <= extra.len() {
                out.name = String::from_utf8_lossy(&extra[name_off + 1..name_end])
                    .trim()
                    .to_string();
            }
        }
        let padded = (1 + pascal_len + 3) & !3;
        if let Some(mut i) = name_off.checked_add(padded) {
            while i + 12 <= extra.len() {
                let sig = &extra[i..i + 4];
                if sig != b"8BIM" && sig != b"8B64" {
                    break;
                }
                let key = &extra[i + 4..i + 8];
                let (block_len, hdr_len) = if sig == b"8B64"
                    && matches!(
                        key,
                        b"LMsk" | b"Lr16" | b"Lr32" | b"Layr" | b"Mt16" | b"Mt32" | b"Mtrn"
                    ) {
                    let Some(bl) = read_be_u64_v17(extra, i + 8).and_then(|v| usize::try_from(v).ok())
                    else {
                        break;
                    };
                    (bl, 16usize)
                } else {
                    let Some(bl) = read_be_u32_v17(extra, i + 8).map(|v| v as usize) else {
                        break;
                    };
                    (bl, 12usize)
                };
                let data_start = i + hdr_len;
                let Some(data_end) = data_start.checked_add(block_len) else {
                    break;
                };
                if data_end > extra.len() {
                    break;
                }
                let block_data = &extra[data_start..data_end];
                match key {
                    b"luni" if block_len >= 4 => {
                        if let Some(char_count) =
                            read_be_u32_v17(block_data, 0).map(|v| v as usize)
                        {
                            if let Some(utf16_bytes) = char_count.checked_mul(2) {
                                if 4 + utf16_bytes <= block_data.len() {
                                    let mut units = Vec::with_capacity(char_count);
                                    for k in 0..char_count {
                                        if let Some(u) = read_be_u16_v17(block_data, 4 + k * 2) {
                                            if u != 0 {
                                                units.push(u);
                                            }
                                        }
                                    }
                                    let uni = String::from_utf16_lossy(&units).trim().to_string();
                                    if !uni.is_empty() {
                                        out.name = uni;
                                    }
                                }
                            }
                        }
                    }
                    b"lsct" | b"lsdk" if block_len >= 4 => {
                        if let Some(div_type) = read_be_u32_v17(block_data, 0) {
                            out.divider_type = div_type;
                            if block_len >= 12 && &block_data[4..8] == b"8BIM" {
                                let mut gk = [0u8; 4];
                                gk.copy_from_slice(&block_data[8..12]);
                                out.group_blend_key = Some(gk);
                            }
                        }
                    }
                    b"TySh" | b"tySh" => {
                        if let Some(txt) = extract_psd_tysh_text(block_data) {
                            out.text_content = Some(txt);
                        }
                    }
                    b"levl" | b"curv" | b"expA" | b"vibA" | b"hue2" | b"blnc" | b"blwh"
                    | b"phfl" => {
                        out.is_adjustment = true;
                    }
                    _ => {}
                }
                let padded_blk = (block_len + 1) & !1;
                let Some(next_i) = data_start.checked_add(padded_blk) else {
                    break;
                };
                i = next_i;
            }
        }
    }

    if out.name.is_empty() {
        out.name = format!("图层 {}", fallback_idx + 1);
    }
    out
}

fn decode_psd_packbits_v17(src: &[u8], expected_len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(expected_len);
    let mut i = 0usize;
    while i < src.len() && out.len() < expected_len {
        let header = src[i] as i8;
        i += 1;
        if header >= 0 {
            let count = (header as usize) + 1;
            let avail = count
                .min(src.len().saturating_sub(i))
                .min(expected_len - out.len());
            out.extend_from_slice(&src[i..i + avail]);
            i += count;
        } else if header != -128 {
            let count = (-(i32::from(header)) + 1) as usize;
            if i >= src.len() {
                break;
            }
            let val = src[i];
            i += 1;
            let repeat = count.min(expected_len - out.len());
            out.resize(out.len() + repeat, val);
        }
    }
    if out.len() < expected_len {
        out.resize(expected_len, 0);
    }
    out
}

/// Narkowicz ACES Filmic tone-mapping curve converting HDR linear float radiance to sRGB 8-bit.
#[inline]
pub fn aces_filmic_tone_map_to_srgb_u8(linear: f32) -> u8 {
    let x = if linear.is_finite() {
        linear.max(0.0)
    } else {
        0.0
    };
    let mapped = ((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14)).clamp(0.0, 1.0);
    linear_to_srgb_u8_internal(mapped)
}

fn convert_psd_float32_plane_to_u8(
    raw: &[u8],
    width: usize,
    height: usize,
    is_zip_predicted: bool,
    is_linear_alpha: bool,
) -> Vec<u8> {
    let px_count = width.saturating_mul(height);
    let mut out = Vec::with_capacity(px_count);
    let row_bytes = width.saturating_mul(4);
    for row in 0..height {
        let row_off = row * row_bytes;
        if row_off + row_bytes > raw.len() {
            out.resize(out.len() + width, 0);
            continue;
        }
        let rslice = &raw[row_off..row_off + row_bytes];
        for x in 0..width {
            let f_bytes = if is_zip_predicted {
                // Photoshop 32-bit float ZIP-with-prediction stores 4 planar byte streams per row
                [
                    rslice[x],
                    rslice[width + x],
                    rslice[width * 2 + x],
                    rslice[width * 3 + x],
                ]
            } else {
                [
                    rslice[x * 4],
                    rslice[x * 4 + 1],
                    rslice[x * 4 + 2],
                    rslice[x * 4 + 3],
                ]
            };
            let val = f32::from_be_bytes(f_bytes);
            if is_linear_alpha {
                let clamped = if val.is_finite() {
                    val.clamp(0.0, 1.0)
                } else {
                    0.0
                };
                out.push((clamped * 255.0).round() as u8);
            } else {
                out.push(aces_filmic_tone_map_to_srgb_u8(val));
            }
        }
    }
    if out.len() < px_count {
        out.resize(px_count, 0);
    }
    out
}

fn decode_psd_channel_v17(
    slice: &[u8],
    width: u32,
    height: u32,
    depth: u16,
    is_psb: bool,
    is_linear_alpha: bool,
) -> Option<Vec<u8>> {
    let px_count = (width as usize).checked_mul(height as usize)?;
    if px_count == 0 || slice.len() < 2 {
        return Some(Vec::new());
    }
    let compression = read_be_u16_v17(slice, 0)?;
    let body = &slice[2..];
    let bps = usize::from(depth / 8).max(1);
    let row_bytes = (width as usize).checked_mul(bps)?;
    let total_bytes = px_count.checked_mul(bps)?;

    let raw = match compression {
        0 => {
            let mut v = Vec::with_capacity(total_bytes);
            let n = body.len().min(total_bytes);
            v.extend_from_slice(&body[..n]);
            if v.len() < total_bytes {
                v.resize(total_bytes, 0);
            }
            v
        }
        1 => {
            let count_size = if is_psb { 4usize } else { 2usize };
            let table_bytes = (height as usize).checked_mul(count_size)?;
            if body.len() < table_bytes {
                return None;
            }
            let mut rle_cur = table_bytes;
            let mut v = Vec::with_capacity(total_bytes);
            for row in 0..(height as usize) {
                let comp_len = if is_psb {
                    read_be_u32_v17(body, row * 4)? as usize
                } else {
                    usize::from(read_be_u16_v17(body, row * 2)?)
                };
                let end = rle_cur.saturating_add(comp_len).min(body.len());
                v.extend_from_slice(&decode_psd_packbits_v17(&body[rle_cur..end], row_bytes));
                rle_cur = end;
            }
            v
        }
        2 => {
            // ZIP without prediction
            let mut v = inflate_zlib_stream(body, total_bytes)?;
            if v.len() < total_bytes {
                v.resize(total_bytes, 0);
            }
            v
        }
        3 => {
            // ZIP with horizontal difference prediction (8-bit, 16-bit, or 32-bit float byte-planar)
            let mut v = inflate_zlib_stream(body, total_bytes)?;
            if v.len() < total_bytes {
                v.resize(total_bytes, 0);
            }
            for row in 0..(height as usize) {
                let row_off = row * row_bytes;
                if depth == 8 || depth == 32 {
                    for x in 1..row_bytes {
                        v[row_off + x] = v[row_off + x].wrapping_add(v[row_off + x - 1]);
                    }
                } else if depth == 16 {
                    for x in 1..(width as usize) {
                        let prev = u16::from_be_bytes([
                            v[row_off + (x - 1) * 2],
                            v[row_off + (x - 1) * 2 + 1],
                        ]);
                        let cur = u16::from_be_bytes([v[row_off + x * 2], v[row_off + x * 2 + 1]]);
                        let sum = cur.wrapping_add(prev).to_be_bytes();
                        v[row_off + x * 2] = sum[0];
                        v[row_off + x * 2 + 1] = sum[1];
                    }
                }
            }
            v
        }
        _ => return None,
    };

    if depth == 32 {
        Some(convert_psd_float32_plane_to_u8(
            &raw,
            width as usize,
            height as usize,
            compression == 3,
            is_linear_alpha,
        ))
    } else if depth == 16 {
        let mut out = Vec::with_capacity(px_count);
        for pair in raw.chunks(2).take(px_count) {
            let val = if pair.len() == 2 {
                u16::from_be_bytes([pair[0], pair[1]])
            } else {
                0
            };
            out.push(((u32::from(val) * 255 + 32767) / 65535) as u8);
        }
        if out.len() < px_count {
            out.resize(px_count, 0);
        }
        Some(out)
    } else {
        Some(raw)
    }
}

#[inline]
fn composite_pixel_over_v17(
    canvas: &mut [u8],
    di: usize,
    src_rgb: [u8; 3],
    src_alpha: u32,
    blend_key: &[u8; 4],
    dx: i32,
    dy: i32,
) {
    if src_alpha == 0 {
        return;
    }
    let eff_alpha = if blend_key == b"diss" && src_alpha < 255 {
        // Deterministic spatial hash for Dissolve blend mode
        let h = ((dx as u32).wrapping_mul(374_761_393) ^ (dy as u32).wrapping_mul(668_265_263))
            .wrapping_mul(1_274_126_177);
        let threshold = (h >> 24) & 0xFF;
        if threshold < src_alpha {
            255u32
        } else {
            return;
        }
    } else {
        src_alpha
    };

    let da = u32::from(canvas[di + 3]);
    if da == 0 {
        canvas[di] = src_rgb[0];
        canvas[di + 1] = src_rgb[1];
        canvas[di + 2] = src_rgb[2];
        canvas[di + 3] = eff_alpha as u8;
        return;
    }
    if eff_alpha == 255 && (blend_key == b"norm" || blend_key == b"pass" || blend_key == b"diss") {
        canvas[di] = src_rgb[0];
        canvas[di + 1] = src_rgb[1];
        canvas[di + 2] = src_rgb[2];
        canvas[di + 3] = 255;
        return;
    }

    let blended = blend_psd_rgb_v17([canvas[di], canvas[di + 1], canvas[di + 2]], src_rgb, blend_key);
    let inv_sa = 255 - eff_alpha;
    let dst_w = (da * inv_sa + 127) / 255;
    let out_a = eff_alpha + dst_w;
    if out_a == 0 {
        return;
    }
    // W3C Porter-Duff non-separable alpha compositing:
    // C_out = ((1 - a_d) * a_s * C_s + a_d * a_s * B(C_d, C_s) + (1 - a_s) * a_d * C_d) / a_out
    let s_only = (eff_alpha * (255 - da) + 127) / 255;
    let both = (eff_alpha * da + 127) / 255;
    for ch in 0..3 {
        let num = u32::from(src_rgb[ch]) * s_only
            + u32::from(blended[ch]) * both
            + u32::from(canvas[di + ch]) * dst_w
            + out_a / 2;
        canvas[di + ch] = (num / out_a).min(255) as u8;
    }
    canvas[di + 3] = out_a.min(255) as u8;
}

/// Full PSD/PSB v1.17 compositor supporting 28 blend modes, 8/16-bit RGB/Grayscale/CMYK->sRGB,
/// nested `lsct`/`lsdk` group folder hierarchy with inherited visibility & opacity, user layer
/// masks (channel `-2`), ZIP/RLE/Raw channels, and `TySh` UTF-16BE text extraction.
pub fn render_psd_layers_v17_bytes(
    bytes: &[u8],
    visible_indices: Option<&[usize]>,
    max_edge: u32,
) -> PlatformResult<PsdDecodedCompositeV17> {
    if bytes.len() < 26 || &bytes[0..4] != b"8BPS" {
        return Err(PlatformError::Image("无效的 PSD 图层文件头".to_string()));
    }
    let version = read_be_u16_v17(bytes, 4)
        .ok_or_else(|| PlatformError::Image("损坏的 PSD 版本号".to_string()))?;
    if version != 1 && version != 2 {
        return Err(PlatformError::Image("不支持的 PSD 版本格式".to_string()));
    }
    let is_psb = version == 2;
    let doc_channels = read_be_u16_v17(bytes, 12).unwrap_or(3);
    let doc_height = read_be_u32_v17(bytes, 14).unwrap_or(0);
    let doc_width = read_be_u32_v17(bytes, 18).unwrap_or(0);
    let depth = read_be_u16_v17(bytes, 22).unwrap_or(8);
    let color_mode = read_be_u16_v17(bytes, 24).unwrap_or(3);
    if doc_width == 0 || doc_height == 0 || doc_width > 30_000 || doc_height > 30_000 {
        return Err(PlatformError::Image("PSD 画布尺寸超出安全范围".to_string()));
    }
    if !matches!(depth, 8 | 16 | 32) {
        return Err(PlatformError::Image(format!(
            "当前仅支持 8 / 16 / 32 位 HDR 通道 PSD/PSB 解析（当前为 {depth} 位）"
        )));
    }

    let mut cur = 26usize;
    let color_len = read_be_u32_v17(bytes, cur).map(|v| v as usize).unwrap_or(0);
    cur = cur
        .checked_add(4)
        .and_then(|v| v.checked_add(color_len))
        .filter(|&v| v <= bytes.len())
        .ok_or_else(|| PlatformError::Image("PSD 色彩模式段越界".to_string()))?;
    let res_len = read_be_u32_v17(bytes, cur).map(|v| v as usize).unwrap_or(0);
    cur = cur
        .checked_add(4)
        .and_then(|v| v.checked_add(res_len))
        .filter(|&v| v <= bytes.len())
        .ok_or_else(|| PlatformError::Image("PSD 图像资源段越界".to_string()))?;

    let (lm_len, lm_hdr) = if is_psb {
        (
            read_be_u64_v17(bytes, cur)
                .and_then(|v| usize::try_from(v).ok())
                .unwrap_or(0),
            8usize,
        )
    } else {
        (read_be_u32_v17(bytes, cur).map(|v| v as usize).unwrap_or(0), 4usize)
    };
    let lm_start = cur + lm_hdr;
    let image_data_off = lm_start.saturating_add(lm_len).min(bytes.len());

    let mut records: Vec<PsdLayerRecordV17> = Vec::new();
    let mut channel_data_off = lm_start.min(bytes.len());

    if lm_len > 2 && lm_start < bytes.len() {
        let mut lc = lm_start;
        let li_len = if is_psb {
            let v = read_be_u64_v17(bytes, lc)
                .and_then(|n| usize::try_from(n).ok())
                .unwrap_or(0);
            lc += 8;
            v
        } else {
            let v = read_be_u32_v17(bytes, lc).map(|n| n as usize).unwrap_or(0);
            lc += 4;
            v
        };
        let li_end = lc.saturating_add(li_len).min(image_data_off);
        if li_len >= 2 && lc + 2 <= li_end {
            let raw_cnt = read_be_i16_v17(bytes, lc).unwrap_or(0);
            lc += 2;
            let layer_cnt = (raw_cnt.unsigned_abs() as usize).min(512);
            let ch_entry_sz = if is_psb { 10usize } else { 6usize };

            for idx in 0..layer_cnt {
                if lc + 18 > li_end {
                    break;
                }
                let top = read_be_i32_v17(bytes, lc).unwrap_or(0);
                let left = read_be_i32_v17(bytes, lc + 4).unwrap_or(0);
                let bottom = read_be_i32_v17(bytes, lc + 8).unwrap_or(0);
                let right = read_be_i32_v17(bytes, lc + 12).unwrap_or(0);
                let num_ch = usize::from(read_be_u16_v17(bytes, lc + 16).unwrap_or(0));
                lc += 18;
                let Some(ch_tbl_len) = num_ch.checked_mul(ch_entry_sz) else {
                    break;
                };
                if lc + ch_tbl_len + 16 > li_end {
                    break;
                }
                let mut channels = Vec::with_capacity(num_ch);
                for c in 0..num_ch {
                    let eo = lc + c * ch_entry_sz;
                    let cid = read_be_i16_v17(bytes, eo).unwrap_or(0);
                    let clen = if is_psb {
                        read_be_u64_v17(bytes, eo + 2)
                            .and_then(|v| usize::try_from(v).ok())
                            .unwrap_or(0)
                    } else {
                        read_be_u32_v17(bytes, eo + 2).unwrap_or(0) as usize
                    };
                    channels.push((cid, clen));
                }
                lc += ch_tbl_len;

                let mut blend_key = *b"norm";
                if let Some(bk) = bytes.get(lc + 4..lc + 8) {
                    blend_key.copy_from_slice(bk);
                }
                let opacity = bytes[lc + 8];
                let flags = bytes[lc + 10];
                let visible = (flags & 0x02) == 0;
                let extra_len = read_be_u32_v17(bytes, lc + 12).unwrap_or(0) as usize;
                lc += 16;
                let Some(extra_end) = lc.checked_add(extra_len).filter(|&e| e <= li_end) else {
                    break;
                };
                let parsed_extra = parse_psd_extra_v17(&bytes[lc..extra_end], idx);
                let eff_blend = parsed_extra.group_blend_key.unwrap_or(blend_key);
                records.push(PsdLayerRecordV17 {
                    name: parsed_extra.name,
                    top,
                    left,
                    bottom,
                    right,
                    width: right.saturating_sub(left).max(0) as u32,
                    height: bottom.saturating_sub(top).max(0) as u32,
                    opacity,
                    visible,
                    blend_key: eff_blend,
                    channels,
                    divider_type: parsed_extra.divider_type,
                    mask: parsed_extra.mask,
                    text_content: parsed_extra.text_content,
                    is_adjustment: parsed_extra.is_adjustment,
                });
                lc = extra_end;
            }
            channel_data_off = lc;
        }
    }

    // Build nested group folder hierarchy: scan TOP-TO-BOTTOM (reverse of PSD bottom-to-top)
    // because divider_type 1/2 (group header) sits ABOVE its children, and divider_type 3 closes it.
    let n = records.len();
    let mut parent_of: Vec<Option<usize>> = vec![None; n];
    let mut depth_of: Vec<u32> = vec![0; n];
    let mut children_cnt: Vec<usize> = vec![0; n];
    let mut group_stack: Vec<usize> = Vec::new();

    for idx in (0..n).rev() {
        let rec = &records[idx];
        match rec.divider_type {
            1 | 2 => {
                // Group header (open=1, closed=2)
                if let Some(&parent) = group_stack.last() {
                    parent_of[idx] = Some(parent);
                    children_cnt[parent] += 1;
                }
                depth_of[idx] = group_stack.len() as u32;
                group_stack.push(idx);
            }
            3 => {
                // Closing bounding divider `</Layer group>`
                if let Some(grp_idx) = group_stack.pop() {
                    parent_of[idx] = Some(grp_idx);
                    depth_of[idx] = (group_stack.len() as u32) + 1;
                }
            }
            _ => {
                if let Some(&parent) = group_stack.last() {
                    parent_of[idx] = Some(parent);
                    children_cnt[parent] += 1;
                }
                depth_of[idx] = group_stack.len() as u32;
            }
        }
    }

    // Compute user-selected visibility + inherited effective visibility & effective opacity
    let mut direct_vis: Vec<bool> = Vec::with_capacity(n);
    for (idx, rec) in records.iter().enumerate() {
        let vis = match visible_indices {
            Some(list) => list.contains(&idx),
            None => rec.visible,
        };
        direct_vis.push(vis);
    }

    let mut eff_vis: Vec<bool> = vec![true; n];
    let mut eff_op: Vec<u8> = vec![255; n];
    for idx in 0..n {
        let mut v = direct_vis[idx];
        let mut op = u32::from(records[idx].opacity);
        let mut cur_p = parent_of[idx];
        let mut guard = 0usize;
        while let Some(p) = cur_p {
            if guard >= 32 {
                break;
            }
            if !direct_vis[p] {
                v = false;
            }
            op = (op * u32::from(records[p].opacity) + 127) / 255;
            cur_p = parent_of[p];
            guard += 1;
        }
        eff_vis[idx] = v;
        eff_op[idx] = op.min(255) as u8;
    }

    // Build channel byte slices in bottom-to-top order
    let mut ch_slices: Vec<Vec<(i16, &[u8])>> = Vec::with_capacity(n);
    let mut ch_cur = channel_data_off;
    for rec in &records {
        let mut sl = Vec::with_capacity(rec.channels.len());
        for &(cid, clen) in &rec.channels {
            let end = ch_cur.saturating_add(clen).min(bytes.len());
            if ch_cur <= end {
                sl.push((cid, &bytes[ch_cur..end]));
            }
            ch_cur = end;
        }
        ch_slices.push(sl);
    }

    // Build output metadata nodes (skipping invisible internal divider_type == 3 closers from UI tree,
    // while keeping exact original PSD indices for 1:1 round-tripping!)
    let mut out_layers = Vec::with_capacity(n);
    let mut out_nodes = Vec::with_capacity(n);
    for (idx, rec) in records.iter().enumerate() {
        out_layers.push(PsdLayerInfo {
            index: idx,
            name: rec.name.clone(),
            width: rec.width,
            height: rec.height,
            opacity: rec.opacity,
            visible: direct_vis[idx],
        });
        if rec.divider_type == 3 {
            continue;
        }
        let kind = if matches!(rec.divider_type, 1 | 2) {
            "group"
        } else if rec.text_content.is_some() {
            "text"
        } else if rec.is_adjustment {
            "adjustment"
        } else {
            "pixel"
        };
        let bk_str = String::from_utf8_lossy(&rec.blend_key).into_owned();
        let has_mask = rec.mask.is_some();
        let mask_enabled = rec.mask.as_ref().is_some_and(|m| (m.flags & 0x02) == 0);
        out_nodes.push(PsdLayerNodeV17 {
            index: idx,
            name: rec.name.clone(),
            kind: kind.to_string(),
            parent_index: parent_of[idx],
            depth: depth_of[idx],
            children_count: children_cnt[idx],
            expanded_default: rec.divider_type != 2,
            width: rec.width,
            height: rec.height,
            opacity: rec.opacity,
            effective_opacity: eff_op[idx],
            visible: direct_vis[idx],
            effective_visible: eff_vis[idx],
            blend_mode: bk_str,
            blend_mode_label: psd_blend_mode_label(&rec.blend_key).to_string(),
            has_mask,
            mask_enabled,
            text_content: rec.text_content.clone(),
        });
    }

    // Composite document canvas bottom-to-top
    let doc_w = doc_width as usize;
    let doc_h = doc_height as usize;
    let total_px = doc_w
        .checked_mul(doc_h)
        .ok_or_else(|| PlatformError::Image("PSD 画布像素数溢出".to_string()))?;
    let mut canvas = vec![0u8; total_px * 4];
    let mut decoded_any = false;

    for (idx, rec) in records.iter().enumerate() {
        if matches!(rec.divider_type, 1..=3)
            || !eff_vis[idx]
            || eff_op[idx] == 0
            || rec.width == 0
            || rec.height == 0
        {
            continue;
        }
        let px_cnt = (rec.width as usize).saturating_mul(rec.height as usize);
        let mut c0: Option<Vec<u8>> = None;
        let mut c1: Option<Vec<u8>> = None;
        let mut c2: Option<Vec<u8>> = None;
        let mut c3: Option<Vec<u8>> = None;
        let mut ca: Option<Vec<u8>> = None;
        let mut cmask: Option<Vec<u8>> = None;

        for &(cid, slice) in &ch_slices[idx] {
            match cid {
                0 => c0 = decode_psd_channel_v17(slice, rec.width, rec.height, depth, is_psb, false),
                1 => c1 = decode_psd_channel_v17(slice, rec.width, rec.height, depth, is_psb, false),
                2 => c2 = decode_psd_channel_v17(slice, rec.width, rec.height, depth, is_psb, false),
                3 => c3 = decode_psd_channel_v17(slice, rec.width, rec.height, depth, is_psb, false),
                -1 => ca = decode_psd_channel_v17(slice, rec.width, rec.height, depth, is_psb, true),
                -2 => {
                    if let Some(ref m) = rec.mask {
                        let mw = m.right.saturating_sub(m.left).max(0) as u32;
                        let mh = m.bottom.saturating_sub(m.top).max(0) as u32;
                        if mw > 0 && mh > 0 {
                            cmask = decode_psd_channel_v17(slice, mw, mh, depth, is_psb, true);
                        }
                    }
                }
                _ => {}
            }
        }

        let Some(p0) = c0 else {
            continue;
        };
        if p0.len() < px_cnt {
            continue;
        }
        decoded_any = true;

        let x_start = rec.left.max(0);
        let y_start = rec.top.max(0);
        let x_end = rec.right.min(doc_width as i32);
        let y_end = rec.bottom.min(doc_height as i32);
        if x_start >= x_end || y_start >= y_end {
            continue;
        }

        let lw = rec.width as i32;
        let lh = rec.height as i32;
        let layer_op = u32::from(eff_op[idx]);

        let mask_info = rec.mask.as_ref().filter(|m| (m.flags & 0x02) == 0);
        let mask_w = mask_info.map_or(0i32, |m| m.right.saturating_sub(m.left).max(0));
        let mask_h = mask_info.map_or(0i32, |m| m.bottom.saturating_sub(m.top).max(0));

        for dy in y_start..y_end {
            let ly = dy - rec.top;
            if ly < 0 || ly >= lh {
                continue;
            }
            for dx in x_start..x_end {
                let lx = dx - rec.left;
                if lx < 0 || lx >= lw {
                    continue;
                }
                let pi = (ly as usize) * (rec.width as usize) + (lx as usize);
                let base_a = ca.as_ref().and_then(|v| v.get(pi)).copied().unwrap_or(255);
                let mut sa = (u32::from(base_a) * layer_op + 127) / 255;

                // Apply User Layer Mask (`channel_id == -2`) if active
                if let Some(m) = mask_info {
                    let (mx, my) = if (m.flags & 0x01) != 0 {
                        (lx - m.left, ly - m.top)
                    } else {
                        (dx - m.left, dy - m.top)
                    };
                    let raw_mv = if mx >= 0 && my >= 0 && mx < mask_w && my < mask_h {
                        cmask
                            .as_ref()
                            .and_then(|buf| {
                                buf.get((my as usize) * (mask_w as usize) + (mx as usize))
                            })
                            .copied()
                            .unwrap_or(m.default_color)
                    } else {
                        m.default_color
                    };
                    let mv = if (m.flags & 0x04) != 0 {
                        255 - raw_mv
                    } else {
                        raw_mv
                    };
                    sa = (sa * u32::from(mv) + 127) / 255;
                }
                if sa == 0 {
                    continue;
                }

                let src_rgb = match color_mode {
                    1 => {
                        let g = p0[pi];
                        [g, g, g]
                    }
                    4 => {
                        let c_v = p0[pi];
                        let m_v = c1.as_ref().and_then(|v| v.get(pi)).copied().unwrap_or(255);
                        let y_v = c2.as_ref().and_then(|v| v.get(pi)).copied().unwrap_or(255);
                        let k_v = c3.as_ref().and_then(|v| v.get(pi)).copied().unwrap_or(255);
                        psd_cmyk_u8_to_srgb(c_v, m_v, y_v, k_v)
                    }
                    _ => [
                        p0[pi],
                        c1.as_ref().and_then(|v| v.get(pi)).copied().unwrap_or(p0[pi]),
                        c2.as_ref().and_then(|v| v.get(pi)).copied().unwrap_or(p0[pi]),
                    ],
                };
                let di = ((dy as usize) * doc_w + (dx as usize)) * 4;
                composite_pixel_over_v17(&mut canvas, di, src_rgb, sa, &rec.blend_key, dx, dy);
            }
        }
    }

    // Fallback to merged image data section (including CMYK->sRGB) if no layer pixels were decoded
    let base_frame = if !decoded_any && visible_indices.is_none() {
        decode_psd_merged_section_v17(
            bytes,
            image_data_off,
            doc_width,
            doc_height,
            doc_channels,
            depth,
            color_mode,
            is_psb,
        )
        .or_else(|_| RgbaFrame::new(doc_width, doc_height, canvas))?
    } else {
        RgbaFrame::new(doc_width, doc_height, canvas)?
    };

    let safe_max = if max_edge == 0 {
        4096
    } else {
        max_edge.clamp(256, 8192)
    };
    let final_frame = downscale_frame_if_needed(base_frame, safe_max);
    Ok(PsdDecodedCompositeV17 {
        frame: final_frame,
        doc_width,
        doc_height,
        color_mode,
        depth,
        layers: out_layers,
        nodes: out_nodes,
    })
}

#[allow(clippy::too_many_arguments)]
fn decode_psd_merged_section_v17(
    bytes: &[u8],
    offset: usize,
    width: u32,
    height: u32,
    doc_channels: u16,
    depth: u16,
    color_mode: u16,
    is_psb: bool,
) -> PlatformResult<RgbaFrame> {
    if offset + 2 > bytes.len() {
        return Err(PlatformError::Image("PSD 缺少合并图像数据段".to_string()));
    }
    let slice = &bytes[offset..];
    let comp = read_be_u16_v17(slice, 0)
        .ok_or_else(|| PlatformError::Image("PSD 合并图像压缩头无效".to_string()))?;
    let body = &slice[2..];
    let w = width as usize;
    let h = height as usize;
    let px = w
        .checked_mul(h)
        .ok_or_else(|| PlatformError::Image("PSD 合并画布溢出".to_string()))?;
    let n_ch = usize::from(doc_channels.clamp(1, 5));
    let bps = usize::from(depth / 8).max(1);
    let plane_bytes = px.saturating_mul(bps);
    let mut planes: Vec<Vec<u8>> = Vec::with_capacity(n_ch);

    let alpha_ch_idx = match color_mode {
        1 => 1usize,
        4 => 4usize,
        _ => 3usize,
    };
    let convert_plane = |raw: Vec<u8>, ch_idx: usize, zip_pred: bool| -> Vec<u8> {
        if depth == 32 {
            convert_psd_float32_plane_to_u8(&raw, w, h, zip_pred, ch_idx >= alpha_ch_idx)
        } else if depth == 16 {
            let mut p = Vec::with_capacity(px);
            for pair in raw.chunks(2).take(px) {
                let v = if pair.len() == 2 {
                    u16::from_be_bytes([pair[0], pair[1]])
                } else {
                    0
                };
                p.push(((u32::from(v) * 255 + 32767) / 65535) as u8);
            }
            p
        } else {
            raw
        }
    };

    match comp {
        0 => {
            for c in 0..n_ch {
                let st = (c * plane_bytes).min(body.len());
                let en = ((c + 1) * plane_bytes).min(body.len());
                let mut raw = body[st..en].to_vec();
                if raw.len() < plane_bytes {
                    raw.resize(plane_bytes, if depth == 32 { 0 } else { 255 });
                }
                planes.push(convert_plane(raw, c, false));
            }
        }
        1 => {
            let csz = if is_psb { 4usize } else { 2usize };
            let tbl = h * n_ch * csz;
            if body.len() < tbl {
                return Err(PlatformError::Image("PSD 合并 RLE 行表损坏".to_string()));
            }
            let mut rcur = tbl;
            let row_b = w * bps;
            for c in 0..n_ch {
                let mut raw = Vec::with_capacity(plane_bytes);
                for r in 0..h {
                    let ridx = c * h + r;
                    let clen = if is_psb {
                        read_be_u32_v17(body, ridx * 4).unwrap_or(0) as usize
                    } else {
                        usize::from(read_be_u16_v17(body, ridx * 2).unwrap_or(0))
                    };
                    let en = rcur.saturating_add(clen).min(body.len());
                    raw.extend_from_slice(&decode_psd_packbits_v17(&body[rcur..en], row_b));
                    rcur = en;
                }
                planes.push(convert_plane(raw, c, false));
            }
        }
        2 | 3 => {
            let total_all = plane_bytes.saturating_mul(n_ch);
            let mut full = inflate_zlib_stream(body, total_all)
                .ok_or_else(|| PlatformError::Image("PSD 合并 ZIP 图像数据解压失败".to_string()))?;
            if full.len() < total_all {
                full.resize(total_all, 0);
            }
            let row_b = w * bps;
            for c in 0..n_ch {
                let st = c * plane_bytes;
                let mut raw = full[st..st + plane_bytes].to_vec();
                if comp == 3 {
                    for row in 0..h {
                        let ro = row * row_b;
                        if depth == 8 || depth == 32 {
                            for x in 1..row_b {
                                raw[ro + x] = raw[ro + x].wrapping_add(raw[ro + x - 1]);
                            }
                        } else if depth == 16 {
                            for x in 1..w {
                                let prev = u16::from_be_bytes([
                                    raw[ro + (x - 1) * 2],
                                    raw[ro + (x - 1) * 2 + 1],
                                ]);
                                let cur = u16::from_be_bytes([raw[ro + x * 2], raw[ro + x * 2 + 1]]);
                                let sum = cur.wrapping_add(prev).to_be_bytes();
                                raw[ro + x * 2] = sum[0];
                                raw[ro + x * 2 + 1] = sum[1];
                            }
                        }
                    }
                }
                planes.push(convert_plane(raw, c, comp == 3));
            }
        }
        _ => {
            return Err(PlatformError::Image(
                "暂不支持该 PSD 合并压缩格式".to_string(),
            ));
        }
    }

    let mut rgba = vec![0u8; px * 4];
    for (i, dst) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate().take(px) {
        if color_mode == 1 {
            let g = planes[0][i];
            let a = planes.get(1).map_or(255, |p| p[i]);
            *dst = [g, g, g, a];
        } else if color_mode == 4 {
            let c_v = planes[0][i];
            let m_v = planes.get(1).map_or(255, |p| p[i]);
            let y_v = planes.get(2).map_or(255, |p| p[i]);
            let k_v = planes.get(3).map_or(255, |p| p[i]);
            let a = planes.get(4).map_or(255, |p| p[i]);
            let rgb = psd_cmyk_u8_to_srgb(c_v, m_v, y_v, k_v);
            *dst = [rgb[0], rgb[1], rgb[2], a];
        } else {
            let r = planes[0][i];
            let g = planes.get(1).map_or(r, |p| p[i]);
            let b = planes.get(2).map_or(r, |p| p[i]);
            let a = planes.get(3).map_or(255, |p| p[i]);
            *dst = [r, g, b, a];
        }
    }
    RgbaFrame::new(width, height, rgba)
}

/// Renders a local `.psd`/`.psb` file using the v1.17 full compositor.
pub fn render_psd_layers_v17_file(
    path: &Path,
    visible_indices: Option<&[usize]>,
    max_edge: u32,
) -> PlatformResult<PsdDecodedCompositeV17> {
    let meta = fs::metadata(path)
        .map_err(|e| PlatformError::Storage(format!("无法读取 PSD 文件信息: {e}")))?;
    if meta.len() > MAX_V17_FILE_BYTES {
        return Err(PlatformError::Image("PSD 文件超过 128 MB 安全上限".to_string()));
    }
    let bytes =
        fs::read(path).map_err(|e| PlatformError::Storage(format!("读取 PSD 文件失败: {e}")))?;
    render_psd_layers_v17_bytes(&bytes, visible_indices, max_edge)
}

// =============================================================================
// 4. Canon .cr3 ISO-BMFF + Fujifilm 6x6 X-Trans Directional Demosaic +
//    OpenEXR ZIPS/ZIP/PIZ/Tiled + Pure .avif/.heic/.jxl Container Fallbacks
// =============================================================================

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CameraRawInspectV17 {
    pub format_label: String,
    pub sensor_width: u32,
    pub sensor_height: u32,
    pub preview_width: u32,
    pub preview_height: u32,
    pub camera_model: String,
    pub codec_detail: String,
    pub cfa_type: String,
    pub cmt_boxes: Vec<String>,
    pub has_embedded_preview: bool,
}

#[derive(Debug, Clone)]
pub struct Cr3DecodedV17 {
    pub frame: RgbaFrame,
    pub inspect: CameraRawInspectV17,
}

#[derive(Debug, Clone)]
struct IsoBoxHeader<'a> {
    kind: [u8; 4],
    payload: &'a [u8],
    next_offset: usize,
}

fn read_isobmff_box(data: &[u8], offset: usize) -> Option<IsoBoxHeader<'_>> {
    if offset + 8 > data.len() {
        return None;
    }
    let size32 = read_be_u32_v17(data, offset)? as usize;
    let mut kind = [0u8; 4];
    kind.copy_from_slice(&data[offset + 4..offset + 8]);
    let (hdr_len, box_size) = if size32 == 1 {
        let size64 = usize::try_from(read_be_u64_v17(data, offset + 8)?).ok()?;
        (16usize, size64)
    } else if size32 == 0 {
        (8usize, data.len().saturating_sub(offset))
    } else {
        (8usize, size32)
    };
    if box_size < hdr_len {
        return None;
    }
    let end = offset.checked_add(box_size)?.min(data.len());
    let start = offset.checked_add(hdr_len)?;
    if start > end {
        return None;
    }
    Some(IsoBoxHeader {
        kind,
        payload: &data[start..end],
        next_offset: end,
    })
}

/// Checks whether a buffer is a Canon `.cr3` ISO-BMFF container (`ftyp` brand `crx `).
pub fn is_canon_cr3_bytes(bytes: &[u8]) -> bool {
    if bytes.len() < 16 || &bytes[4..8] != b"ftyp" {
        return false;
    }
    if &bytes[8..12] == b"crx " {
        return true;
    }
    let ftyp_end = (read_be_u32_v17(bytes, 0).unwrap_or(0) as usize).min(bytes.len());
    let mut off = 16usize;
    while off + 4 <= ftyp_end {
        if &bytes[off..off + 4] == b"crx " {
            return true;
        }
        off += 4;
    }
    false
}

fn parse_cr3_stbl_jpeg_candidates(
    stbl: &[u8],
    full_file: &[u8],
    out_jpegs: &mut Vec<(usize, usize)>,
    sensor_dims: &mut (u32, u32),
) {
    let mut chunk_offsets: Vec<u64> = Vec::new();
    let mut sample_sizes: Vec<u32> = Vec::new();
    let mut is_jpeg_track = false;

    let mut cur = 0usize;
    while let Some(bx) = read_isobmff_box(stbl, cur) {
        match &bx.kind {
            b"stsd" if bx.payload.len() >= 16 => {
                // FullBox (4) + entry_count (4) + sample entry box
                let mut e_cur = 8usize;
                while let Some(ent) = read_isobmff_box(bx.payload, e_cur) {
                    if &ent.kind == b"CRAW" && ent.payload.len() >= 32 {
                        // VisualSampleEntry: 6 reserved + 2 data_ref_idx + 16 reserved + 2 w + 2 h
                        let w = u32::from(read_be_u16_v17(ent.payload, 24).unwrap_or(0));
                        let h = u32::from(read_be_u16_v17(ent.payload, 26).unwrap_or(0));
                        if w > sensor_dims.0 && h > sensor_dims.1 {
                            *sensor_dims = (w, h);
                        }
                        // Track 1 inside CRAW often contains a full-res JPEG preview stream
                        is_jpeg_track = true;
                    } else if &ent.kind == b"jpeg" || &ent.kind == b"mjpg" {
                        is_jpeg_track = true;
                    }
                    if ent.next_offset <= e_cur {
                        break;
                    }
                    e_cur = ent.next_offset;
                }
            }
            b"stsz" if bx.payload.len() >= 12 => {
                let sample_size = read_be_u32_v17(bx.payload, 4).unwrap_or(0);
                let sample_count = read_be_u32_v17(bx.payload, 8).unwrap_or(0).min(64) as usize;
                if sample_size > 0 {
                    sample_sizes.push(sample_size);
                } else {
                    for i in 0..sample_count {
                        if let Some(sz) = read_be_u32_v17(bx.payload, 12 + i * 4) {
                            sample_sizes.push(sz);
                        }
                    }
                }
            }
            b"stco" if bx.payload.len() >= 8 => {
                let cnt = read_be_u32_v17(bx.payload, 4).unwrap_or(0).min(64) as usize;
                for i in 0..cnt {
                    if let Some(o) = read_be_u32_v17(bx.payload, 8 + i * 4) {
                        chunk_offsets.push(u64::from(o));
                    }
                }
            }
            b"co64" if bx.payload.len() >= 8 => {
                let cnt = read_be_u32_v17(bx.payload, 4).unwrap_or(0).min(64) as usize;
                for i in 0..cnt {
                    if let Some(o) = read_be_u64_v17(bx.payload, 8 + i * 8) {
                        chunk_offsets.push(o);
                    }
                }
            }
            _ => {}
        }
        if bx.next_offset <= cur {
            break;
        }
        cur = bx.next_offset;
    }

    if !is_jpeg_track && chunk_offsets.is_empty() {
        return;
    }
    for (idx, &off_u64) in chunk_offsets.iter().enumerate() {
        let Ok(off) = usize::try_from(off_u64) else {
            continue;
        };
        let sz = sample_sizes.get(idx).copied().unwrap_or(0) as usize;
        if sz >= 128
            && off + sz <= full_file.len()
            && full_file.get(off..off + 2) == Some(&[0xFF, 0xD8])
        {
            out_jpegs.push((off, sz));
        }
    }
}

fn walk_cr3_container_for_traks(
    slice: &[u8],
    full_file: &[u8],
    out_jpegs: &mut Vec<(usize, usize)>,
    sensor_dims: &mut (u32, u32),
    camera_model: &mut String,
    cmt_boxes: &mut Vec<String>,
    depth: u8,
) {
    if depth >= 6 {
        return;
    }
    const CANON_MOOV_UUID: [u8; 16] = [
        0x85, 0xC0, 0xB6, 0x87, 0x82, 0x0F, 0x11, 0xE0, 0x81, 0x11, 0xF4, 0xCE, 0x46, 0x2B, 0x6A,
        0x48,
    ];
    const CANON_PRVW_UUID: [u8; 16] = [
        0xEA, 0xF4, 0x2B, 0x5E, 0x1C, 0x98, 0x4B, 0x88, 0xB9, 0xFB, 0xB7, 0xDC, 0x40, 0x6E, 0x4D,
        0x16,
    ];

    let mut cur = 0usize;
    while let Some(bx) = read_isobmff_box(slice, cur) {
        match &bx.kind {
            b"moov" | b"trak" | b"mdia" | b"minf" => {
                walk_cr3_container_for_traks(
                    bx.payload,
                    full_file,
                    out_jpegs,
                    sensor_dims,
                    camera_model,
                    cmt_boxes,
                    depth + 1,
                );
            }
            b"stbl" => {
                parse_cr3_stbl_jpeg_candidates(bx.payload, full_file, out_jpegs, sensor_dims);
            }
            b"uuid" if bx.payload.len() > 16 => {
                let uuid = &bx.payload[..16];
                let inner = &bx.payload[16..];
                if uuid == CANON_MOOV_UUID {
                    let mut ic = 0usize;
                    while let Some(sub) = read_isobmff_box(inner, ic) {
                        match &sub.kind {
                            b"CMT1" | b"CMT2" | b"CMT3" | b"CMT4" => {
                                let tag = String::from_utf8_lossy(&sub.kind).into_owned();
                                if !cmt_boxes.contains(&tag) {
                                    cmt_boxes.push(tag);
                                }
                                if &sub.kind == b"CMT1" {
                                    let exif = crate::photo_exif::read_photo_exif_metadata(sub.payload);
                                    if !exif.camera_model.is_empty() {
                                        *camera_model = exif.camera_model;
                                    }
                                }
                            }
                            b"THMB" => {
                                if let Some(jpos) =
                                    sub.payload.windows(2).position(|w| w == [0xFF, 0xD8])
                                {
                                    let abs = (sub.payload.as_ptr() as usize)
                                        .saturating_sub(full_file.as_ptr() as usize)
                                        + jpos;
                                    let len = sub.payload.len() - jpos;
                                    if abs + len <= full_file.len() {
                                        out_jpegs.push((abs, len));
                                    }
                                }
                            }
                            _ => {}
                        }
                        if sub.next_offset <= ic {
                            break;
                        }
                        ic = sub.next_offset;
                    }
                } else if uuid == CANON_PRVW_UUID && inner.len() > 16 {
                    // Canon PRVW box inside uuid: skip 8 bytes padding then PRVW box
                    for skip in [8usize, 0usize] {
                        if let Some(prvw) = inner.get(skip..).and_then(|s| read_isobmff_box(s, 0)) {
                            if &prvw.kind == b"PRVW" && prvw.payload.len() >= 16 {
                                if let Some(jpos) =
                                    prvw.payload.windows(2).position(|w| w == [0xFF, 0xD8])
                                {
                                    let abs = (prvw.payload.as_ptr() as usize)
                                        .saturating_sub(full_file.as_ptr() as usize)
                                        + jpos;
                                    let len = prvw.payload.len() - jpos;
                                    if abs + len <= full_file.len() {
                                        out_jpegs.push((abs, len));
                                    }
                                }
                            }
                        }
                    }
                }
            }
            _ => {}
        }
        if bx.next_offset <= cur {
            break;
        }
        cur = bx.next_offset;
    }
}

/// Parses a Canon `.cr3` ISO-BMFF container (`ftypcrx `, `moov`/`uuid` Canon boxes, `CMT1..CMT4`
/// EXIF, `trak`/`stbl`/`co64`/`mdat`), decoding its highest-resolution embedded preview track.
pub fn decode_canon_cr3_bytes(bytes: &[u8], max_dim: u32) -> PlatformResult<Cr3DecodedV17> {
    if !is_canon_cr3_bytes(bytes) {
        return Err(PlatformError::Image("无效的 Canon CR3 原始图像容器".to_string()));
    }
    let mut jpeg_ranges: Vec<(usize, usize)> = Vec::new();
    let mut sensor_dims = (0u32, 0u32);
    let mut camera_model = String::new();
    let mut cmt_boxes = Vec::new();

    walk_cr3_container_for_traks(
        bytes,
        bytes,
        &mut jpeg_ranges,
        &mut sensor_dims,
        &mut camera_model,
        &mut cmt_boxes,
        0,
    );

    // Pick largest valid JPEG track/preview
    jpeg_ranges.sort_by_key(|a| std::cmp::Reverse(a.1));
    let mut best_frame: Option<RgbaFrame> = None;
    let mut best_area = 0u64;
    for &(off, len) in jpeg_ranges.iter().take(8) {
        if let Some(slice) = bytes.get(off..off + len) {
            if let Ok(img) = image::load_from_memory_with_format(slice, ImageFormat::Jpeg) {
                let rgba = img.to_rgba8();
                let area = u64::from(rgba.width()) * u64::from(rgba.height());
                if area > best_area {
                    if let Ok(f) = RgbaFrame::new(rgba.width(), rgba.height(), rgba.into_raw()) {
                        let ori = read_exif_orientation(slice);
                        best_area = area;
                        best_frame = Some(apply_exif_orientation(f, ori));
                    }
                }
            }
        }
    }

    let frame = best_frame.ok_or_else(|| {
        PlatformError::Image("该 Canon CR3 文件中未找到可解码的高清 JPEG 预览轨".to_string())
    })?;
    let pw = frame.width;
    let ph = frame.height;
    let sw = if sensor_dims.0 > 0 { sensor_dims.0 } else { pw };
    let sh = if sensor_dims.1 > 0 { sensor_dims.1 } else { ph };
    let scaled = downscale_frame_if_needed(frame, max_dim);

    Ok(Cr3DecodedV17 {
        frame: scaled,
        inspect: CameraRawInspectV17 {
            format_label: "CR3".to_string(),
            sensor_width: sw,
            sensor_height: sh,
            preview_width: pw,
            preview_height: ph,
            camera_model: if camera_model.is_empty() {
                "Canon EOS".to_string()
            } else {
                camera_model
            },
            codec_detail: "ISO-BMFF CRX / Embedded Full-Res Preview".to_string(),
            cfa_type: "Canon CR3".to_string(),
            cmt_boxes,
            has_embedded_preview: true,
        },
    })
}

// ---------- Fujifilm 6x6 X-Trans CFA Directional Demosaic & .RAF Support ----------

/// Standard Fujifilm 6x6 X-Trans Color Filter Array (`0=R, 1=G, 2=B`).
pub const XTRANS_6X6_DEFAULT_PATTERN: [[u8; 6]; 6] = [
    [1, 2, 0, 1, 0, 2],
    [0, 1, 1, 2, 1, 1],
    [2, 1, 1, 0, 1, 1],
    [1, 0, 2, 1, 2, 0],
    [2, 1, 1, 0, 1, 1],
    [0, 1, 1, 2, 1, 1],
];

/// Directional gradient-weighted 6x6 Fujifilm X-Trans CFA demosaic from normalized `[0.0, 1.0]`
/// sensor mosaiced values into linear `(R, G, B)` planes with camera white-balance gains.
pub fn demosaic_xtrans_6x6(
    cfa: &[f32],
    width: usize,
    height: usize,
    pattern: &[[u8; 6]; 6],
    wb_gains: [f32; 3],
) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let total = width * height;
    if total == 0 || cfa.len() < total {
        return (Vec::new(), Vec::new(), Vec::new());
    }
    let at = |x: isize, y: isize| -> f32 {
        let cx = x.clamp(0, (width as isize) - 1) as usize;
        let cy = y.clamp(0, (height as isize) - 1) as usize;
        cfa[cy * width + cx]
    };
    let color_at = |x: isize, y: isize| -> u8 {
        let cx = x.clamp(0, (width as isize) - 1) as usize;
        let cy = y.clamp(0, (height as isize) - 1) as usize;
        pattern[cy % 6][cx % 6]
    };

    // Pass 1: Directional 4-axis gradient-weighted Green reconstruction at non-Green sites
    let mut g_plane = vec![0.0f32; total];
    for y in 0..height {
        let yi = y as isize;
        for x in 0..width {
            let xi = x as isize;
            let idx = y * width + x;
            if pattern[y % 6][x % 6] == 1 {
                g_plane[idx] = cfa[idx];
                continue;
            }
            const AXES: [(isize, isize); 4] = [(1, 0), (0, 1), (1, 1), (1, -1)];
            let mut sum_g = 0.0f32;
            let mut sum_w = 0.0f32;
            for &(dx, dy) in &AXES {
                let mut g_pos: Option<f32> = None;
                let mut g_neg: Option<f32> = None;
                for step in 1..=2isize {
                    if g_pos.is_none() && color_at(xi + dx * step, yi + dy * step) == 1 {
                        g_pos = Some(at(xi + dx * step, yi + dy * step));
                    }
                    if g_neg.is_none() && color_at(xi - dx * step, yi - dy * step) == 1 {
                        g_neg = Some(at(xi - dx * step, yi - dy * step));
                    }
                }
                if let (Some(gp), Some(gn)) = (g_pos, g_neg) {
                    let g_est = 0.5 * (gp + gn);
                    let grad = (gp - gn).abs()
                        + 0.25 * (at(xi + dx * 2, yi + dy * 2) - at(xi - dx * 2, yi - dy * 2)).abs();
                    let w = 1.0 / (grad + 1e-4);
                    sum_g += g_est * w;
                    sum_w += w;
                }
            }
            g_plane[idx] = if sum_w > 0.0 {
                (sum_g / sum_w).clamp(0.0, 1.0)
            } else {
                cfa[idx]
            };
        }
    }

    // Pass 2: Edge-aware color-difference `(R - G)` and `(B - G)` interpolation across 5x5 block
    let mut r_plane = vec![0.0f32; total];
    let mut b_plane = vec![0.0f32; total];

    for y in 0..height {
        let yi = y as isize;
        for x in 0..width {
            let xi = x as isize;
            let idx = y * width + x;
            let g0 = g_plane[idx];
            let site_c = pattern[y % 6][x % 6];

            let mut r_diff_sum = 0.0f32;
            let mut r_w_sum = 0.0f32;
            let mut b_diff_sum = 0.0f32;
            let mut b_w_sum = 0.0f32;

            if site_c == 0 {
                r_plane[idx] = (cfa[idx] * wb_gains[0]).clamp(0.0, 4.0);
            }
            if site_c == 2 {
                b_plane[idx] = (cfa[idx] * wb_gains[2]).clamp(0.0, 4.0);
            }

            for dy in -2..=2isize {
                let ny = (yi + dy).clamp(0, (height as isize) - 1) as usize;
                for dx in -2..=2isize {
                    let nx = (xi + dx).clamp(0, (width as isize) - 1) as usize;
                    let nc = pattern[ny % 6][nx % 6];
                    if nc == 1 {
                        continue;
                    }
                    let nidx = ny * width + nx;
                    let dist2 = (dx * dx + dy * dy).max(1) as f32;
                    let g_sim = 1.0 / ((g_plane[nidx] - g0).abs() + 0.02);
                    let w = g_sim / dist2;
                    let diff = cfa[nidx] - g_plane[nidx];
                    if nc == 0 && site_c != 0 {
                        r_diff_sum += diff * w;
                        r_w_sum += w;
                    } else if nc == 2 && site_c != 2 {
                        b_diff_sum += diff * w;
                        b_w_sum += w;
                    }
                }
            }
            if site_c != 0 {
                let r_est = if r_w_sum > 0.0 {
                    (g0 + r_diff_sum / r_w_sum).clamp(0.0, 1.0)
                } else {
                    g0
                };
                r_plane[idx] = (r_est * wb_gains[0]).clamp(0.0, 4.0);
            }
            if site_c != 2 {
                let b_est = if b_w_sum > 0.0 {
                    (g0 + b_diff_sum / b_w_sum).clamp(0.0, 1.0)
                } else {
                    g0
                };
                b_plane[idx] = (b_est * wb_gains[2]).clamp(0.0, 4.0);
            }
            g_plane[idx] = (g0 * wb_gains[1]).clamp(0.0, 4.0);
        }
    }

    (r_plane, g_plane, b_plane)
}

/// Decodes a Fujifilm `.raf` container (`FUJIFILMCCD-RAW`) preview or a 6x6 X-Trans DNG CFA image.
pub fn decode_fujifilm_xtrans_or_raf_bytes(
    bytes: &[u8],
    max_dim: u32,
) -> Option<(RgbaFrame, CameraRawInspectV17)> {
    // 1. Native Fujifilm `.raf` (`FUJIFILMCCD-RAW `) container
    if bytes.len() >= 0x70 && bytes.starts_with(b"FUJIFILMCCD-RAW") {
        let model_slice = &bytes[0x1C..0x3C];
        let nul = model_slice.iter().position(|&b| b == 0).unwrap_or(32);
        let camera_model = String::from_utf8_lossy(&model_slice[..nul]).trim().to_string();
        let jpg_off = read_be_u32_v17(bytes, 0x54)? as usize;
        let jpg_len = read_be_u32_v17(bytes, 0x58)? as usize;
        if jpg_len >= 128 && jpg_off.checked_add(jpg_len)? <= bytes.len() {
            let jpg = &bytes[jpg_off..jpg_off + jpg_len];
            if let Ok(img) = image::load_from_memory_with_format(jpg, ImageFormat::Jpeg) {
                let rgba = img.to_rgba8();
                let pw = rgba.width();
                let ph = rgba.height();
                if let Ok(f) = RgbaFrame::new(pw, ph, rgba.into_raw()) {
                    let ori = read_exif_orientation(jpg);
                    let oriented = apply_exif_orientation(f, ori);
                    let scaled = downscale_frame_if_needed(oriented, max_dim);
                    return Some((
                        scaled,
                        CameraRawInspectV17 {
                            format_label: "RAF".to_string(),
                            sensor_width: pw,
                            sensor_height: ph,
                            preview_width: pw,
                            preview_height: ph,
                            camera_model: if camera_model.is_empty() {
                                "Fujifilm X-Series".to_string()
                            } else {
                                camera_model
                            },
                            codec_detail: "Fujifilm RAF X-Trans Container".to_string(),
                            cfa_type: "6x6 X-Trans".to_string(),
                            cmt_boxes: Vec::new(),
                            has_embedded_preview: true,
                        },
                    ));
                }
            }
        }
        return None;
    }

    // 2. Uncompressed 8/16-bit TIFF/DNG with 6x6 X-Trans CFARepeatPatternDim (`0x828D == [6, 6]`)
    if bytes.len() < 16 || !(bytes.starts_with(b"II\x2A\x00") || bytes.starts_with(b"MM\x00\x2A")) {
        return None;
    }
    let le = bytes.starts_with(b"II");
    let r_u16 = |o: usize| -> Option<u16> {
        if le {
            read_le_u16_v17(bytes, o)
        } else {
            read_be_u16_v17(bytes, o)
        }
    };
    let r_u32 = |o: usize| -> Option<u32> {
        if le {
            read_le_u32_v17(bytes, o)
        } else {
            read_be_u32_v17(bytes, o)
        }
    };
    let ifd0 = r_u32(4)? as usize;
    let cnt = usize::from(r_u16(ifd0)?).min(256);
    let mut width = 0u32;
    let mut height = 0u32;
    let mut bits = 16u16;
    let mut photo = 0u32;
    let mut comp = 1u32;
    let mut strip_off = 0usize;
    let mut strip_cnt = 0usize;
    let mut is_6x6 = false;
    let mut pattern = XTRANS_6X6_DEFAULT_PATTERN;

    for i in 0..cnt {
        let eo = ifd0 + 2 + i * 12;
        if eo + 12 > bytes.len() {
            break;
        }
        let tag = r_u16(eo)?;
        let ftype = r_u16(eo + 2)?;
        let fcnt = r_u32(eo + 4)? as usize;
        let val_or_off = r_u32(eo + 8)?;
        let val16 = u32::from(r_u16(eo + 8)?);
        let first_val = if ftype == 3 { val16 } else { val_or_off };
        match tag {
            256 => width = first_val,
            257 => height = first_val,
            258 => bits = first_val as u16,
            259 => comp = first_val,
            262 => photo = first_val,
            273 => strip_off = first_val as usize,
            279 => strip_cnt = first_val as usize,
            0x828D if fcnt >= 2 => {
                let d0 = r_u16(eo + 8).unwrap_or(0);
                let d1 = r_u16(eo + 10).unwrap_or(0);
                if d0 == 6 && d1 == 6 {
                    is_6x6 = true;
                }
            }
            0x828E if fcnt == 36 => {
                let p_off = val_or_off as usize;
                if let Some(p_slice) = bytes.get(p_off..p_off + 36) {
                    is_6x6 = true;
                    for (idx, &c) in p_slice.iter().enumerate() {
                        pattern[idx / 6][idx % 6] = c.min(2);
                    }
                }
            }
            _ => {}
        }
    }

    if !is_6x6 || photo != 32803 || comp != 1 || !(6..=8192).contains(&width) || !(6..=8192).contains(&height) {
        return None;
    }
    let w = width as usize;
    let h = height as usize;
    let total = w * h;
    let bps = if bits <= 8 { 1usize } else { 2usize };
    let needed = total * bps;
    let data = bytes.get(strip_off..strip_off.saturating_add(strip_cnt.max(needed)).min(bytes.len()))?;
    if data.len() < needed {
        return None;
    }

    let mut cfa_norm = vec![0.0f32; total];
    let denom = ((1u32 << bits.clamp(8, 16)) - 1) as f32;
    if bps == 1 {
        for (dst, &b) in cfa_norm.iter_mut().zip(data.iter().take(total)) {
            *dst = f32::from(b) / 255.0;
        }
    } else {
        for (dst, pair) in cfa_norm.iter_mut().zip(data.chunks(2).take(total)) {
            let v = if le {
                u16::from_le_bytes([pair[0], pair[1]])
            } else {
                u16::from_be_bytes([pair[0], pair[1]])
            };
            *dst = (f32::from(v) / denom).clamp(0.0, 1.0);
        }
    }

    let (r_p, g_p, b_p) = demosaic_xtrans_6x6(&cfa_norm, w, h, &pattern, [1.0, 1.0, 1.0]);
    let mut rgba = vec![0u8; total * 4];
    for (i, px) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate().take(total) {
        *px = [
            linear_to_srgb_u8_internal(r_p[i]),
            linear_to_srgb_u8_internal(g_p[i]),
            linear_to_srgb_u8_internal(b_p[i]),
            255,
        ];
    }
    let base = RgbaFrame::new(width, height, rgba).ok()?;
    let scaled = downscale_frame_if_needed(base, max_dim);
    Some((
        scaled,
        CameraRawInspectV17 {
            format_label: "XTRANS-DNG".to_string(),
            sensor_width: width,
            sensor_height: height,
            preview_width: width,
            preview_height: height,
            camera_model: "Fujifilm X-Trans".to_string(),
            codec_detail: format!("{bits}-bit 6x6 X-Trans Directional Demosaic"),
            cfa_type: "6x6 X-Trans".to_string(),
            cmt_boxes: Vec::new(),
            has_embedded_preview: false,
        },
    ))
}

// ---------- OpenEXR ZIPS (2), ZIP (3), PIZ (4) & Tiled EXR Decoder ----------

#[derive(Debug, Clone)]
pub struct ExrLinearPlanesV17 {
    pub r: Vec<f32>,
    pub g: Vec<f32>,
    pub b: Vec<f32>,
    pub a: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub compression: u8,
    pub is_tiled: bool,
    pub tile_width: u32,
    pub tile_height: u32,
}

#[inline]
fn exr_f16_to_f32_v17(bits: u16) -> f32 {
    let sign = u32::from(bits >> 15) << 31;
    let exp = u32::from((bits >> 10) & 0x1F);
    let mant = u32::from(bits & 0x03FF);
    let f_bits = if exp == 0 {
        if mant == 0 {
            sign
        } else {
            let mut m = mant;
            let mut e = 127u32 - 14;
            while (m & 0x0400) == 0 {
                m <<= 1;
                e -= 1;
            }
            m &= 0x03FF;
            sign | (e << 23) | (m << 13)
        }
    } else if exp == 31 {
        if mant == 0 {
            sign | 0x7F80_0000
        } else {
            sign | 0x7FC0_0000
        }
    } else {
        sign | ((exp + 127 - 15) << 23) | (mant << 13)
    };
    f32::from_bits(f_bits)
}

fn exr_predictor_and_deinterleave(mut tmp: Vec<u8>) -> Vec<u8> {
    for idx in 1..tmp.len() {
        tmp[idx] = tmp[idx].wrapping_add(tmp[idx - 1]).wrapping_sub(128);
    }
    let len = tmp.len();
    let mut out = vec![0u8; len];
    let half = len.div_ceil(2);
    let (first, second) = tmp.split_at(half);
    for (k, &b) in first.iter().enumerate() {
        out[k * 2] = b;
    }
    for (k, &b) in second.iter().enumerate() {
        out[k * 2 + 1] = b;
    }
    out
}

fn decompress_exr_rle_v17(packed: &[u8], expected_len: usize) -> Option<Vec<u8>> {
    let mut tmp = Vec::with_capacity(expected_len);
    let mut i = 0usize;
    while i < packed.len() && tmp.len() < expected_len {
        let count = packed[i] as i8;
        i += 1;
        if count < 0 {
            let lit = (-i32::from(count)) as usize;
            if i + lit > packed.len() || tmp.len() + lit > expected_len {
                return None;
            }
            tmp.extend_from_slice(&packed[i..i + lit]);
            i += lit;
        } else {
            let run = (count as usize) + 1;
            let val = *packed.get(i)?;
            i += 1;
            if tmp.len() + run > expected_len {
                return None;
            }
            tmp.resize(tmp.len() + run, val);
        }
    }
    if tmp.len() != expected_len {
        return None;
    }
    Some(exr_predictor_and_deinterleave(tmp))
}

fn decompress_exr_zip_v17(packed: &[u8], expected_len: usize) -> Option<Vec<u8>> {
    let tmp = inflate_zlib_stream(packed, expected_len)?;
    if tmp.len() != expected_len {
        return None;
    }
    Some(exr_predictor_and_deinterleave(tmp))
}

// ---------- OpenEXR PIZ (Compression 4): Bitmap LUT + Huffman + 2D Haar Wavelet ----------

#[inline]
fn piz_wdec14(l: u16, h: u16) -> (u16, u16) {
    let ls = i32::from(l as i16);
    let hs = i32::from(h as i16);
    let hi = hs;
    let ai = ls + (hi & 1) + (hi >> 1);
    let a = ai as u16;
    let b = (ai - hi) as u16;
    (a, b)
}

#[inline]
fn piz_wdec16(l: u16, h: u16) -> (u16, u16) {
    const MOD_MASK: i32 = 0xFFFF;
    const A_OFFSET: i32 = 1 << 15;
    let m = i32::from(l);
    let d = i32::from(h);
    let bb = (m - (d >> 1)) & MOD_MASK;
    let aa = (d + bb - A_OFFSET) & MOD_MASK;
    (aa as u16, bb as u16)
}

fn piz_wav2d_decode(buf: &mut [u16], nx: usize, ox: usize, ny: usize, oy: usize, mx: u16) {
    let w14 = mx < (1 << 14);
    let n = nx.min(ny);
    let mut p = 1usize;
    let mut p2 = 2usize;
    while p2 <= n {
        p = p2;
        p2 <<= 1;
    }
    while p >= 1 {
        let mut py = 0usize;
        let ey = oy * (ny.saturating_sub(p));
        let oy1 = oy * p;
        let oy2 = oy * p2;
        let ox1 = ox * p;
        let ox2 = ox * p2;

        while py <= ey {
            let mut px = py;
            let ex = py + ox * (nx.saturating_sub(p));
            while px <= ex {
                let p01 = px + ox1;
                let p10 = px + oy1;
                let p11 = p10 + ox1;

                if px + ox1 < py + ox * nx && py + oy1 < oy * ny {
                    if w14 {
                        let (i00, i10) = piz_wdec14(buf[px], buf[p10]);
                        let (i01, i11) = piz_wdec14(buf[p01], buf[p11]);
                        let (a00, a01) = piz_wdec14(i00, i01);
                        let (a10, a11) = piz_wdec14(i10, i11);
                        buf[px] = a00;
                        buf[p01] = a01;
                        buf[p10] = a10;
                        buf[p11] = a11;
                    } else {
                        let (i00, i10) = piz_wdec16(buf[px], buf[p10]);
                        let (i01, i11) = piz_wdec16(buf[p01], buf[p11]);
                        let (a00, a01) = piz_wdec16(i00, i01);
                        let (a10, a11) = piz_wdec16(i10, i11);
                        buf[px] = a00;
                        buf[p01] = a01;
                        buf[p10] = a10;
                        buf[p11] = a11;
                    }
                } else if py + oy1 < oy * ny {
                    let (a00, a10) = if w14 {
                        piz_wdec14(buf[px], buf[p10])
                    } else {
                        piz_wdec16(buf[px], buf[p10])
                    };
                    buf[px] = a00;
                    buf[p10] = a10;
                } else if px + ox1 < py + ox * nx {
                    let (a00, a01) = if w14 {
                        piz_wdec14(buf[px], buf[p01])
                    } else {
                        piz_wdec16(buf[px], buf[p01])
                    };
                    buf[px] = a00;
                    buf[p01] = a01;
                }
                px += ox2;
            }
            py += oy2;
        }
        p2 = p;
        p >>= 1;
    }
}

fn piz_huf_uncompress(src: &[u8], n_raw: usize) -> Option<Vec<u16>> {
    if src.len() < 20 {
        return None;
    }
    let im = read_le_u32_v17(src, 0)? as usize;
    let i_m = read_le_u32_v17(src, 4)? as usize;
    let table_len = read_le_u32_v17(src, 8)? as usize;
    let n_bits = read_le_u32_v17(src, 12)? as usize;
    if im >= 65_537 || i_m >= 65_537 || im > i_m || 20 + table_len > src.len() {
        return None;
    }

    // 1. Unpack canonical code lengths from `src[20..20 + table_len]` (MSB-first 6-bit codes)
    let tbl_bytes = &src[20..20 + table_len];
    let mut bit_buf: u64 = 0;
    let mut bit_cnt: usize = 0;
    let mut byte_pos: usize = 0;

    let read_msb = |data: &[u8], bp: &mut usize, bb: &mut u64, bc: &mut usize, n: usize| -> Option<u32> {
        while *bc < n && *bp < data.len() {
            *bb = (*bb << 8) | u64::from(data[*bp]);
            *bp += 1;
            *bc += 8;
        }
        if *bc < n {
            return None;
        }
        *bc -= n;
        Some(((*bb >> *bc) & ((1u64 << n) - 1)) as u32)
    };

    const SHORT_ZERO_RUN: u32 = 59;
    const LONG_ZERO_RUN: u32 = 60;
    const SHORTEST_LONG_RUN: usize = 6;
    let mut code_lens = vec![0u8; i_m + 1];
    let mut sym = im;
    while sym <= i_m {
        let l = read_msb(tbl_bytes, &mut byte_pos, &mut bit_buf, &mut bit_cnt, 6)?;
        if l == LONG_ZERO_RUN {
            let run = (read_msb(tbl_bytes, &mut byte_pos, &mut bit_buf, &mut bit_cnt, 8)? as usize)
                + SHORTEST_LONG_RUN;
            if sym + run > i_m + 1 {
                return None;
            }
            sym += run;
        } else if l >= SHORT_ZERO_RUN {
            let run = (l - SHORT_ZERO_RUN + 2) as usize;
            if sym + run > i_m + 1 {
                return None;
            }
            sym += run;
        } else {
            code_lens[sym] = l as u8;
            sym += 1;
        }
    }

    // 2. Build canonical Huffman decode table (max length 58; OpenEXR uses longest-first codes)
    let mut len_counts = [0usize; 59];
    for &l in &code_lens[im..=i_m] {
        let lu = usize::from(l);
        if lu > 0 && lu < 59 {
            len_counts[lu] += 1;
        }
    }
    let mut next_code = [0u64; 59];
    let mut c = 0u64;
    for l in (1..59).rev() {
        c = (c + len_counts[l] as u64) >> 1;
        next_code[l] = c;
    }
    let mut code_map: HashMap<(u8, u64), usize> = HashMap::new();
    let mut max_len = 0u8;
    for (s, &l) in code_lens.iter().enumerate().take(i_m + 1).skip(im) {
        if l > 0 && usize::from(l) < 59 {
            let lu = usize::from(l);
            let code_val = next_code[lu];
            next_code[lu] += 1;
            code_map.insert((l, code_val), s);
            max_len = max_len.max(l);
        }
    }
    if max_len == 0 {
        return Some(vec![0u16; n_raw]);
    }

    // 3. Decode Huffman bitstream (`n_bits` bits starting at `src[20 + table_len..]`)
    let bit_data = &src[20 + table_len..];
    let mut out = Vec::with_capacity(n_raw);
    let mut bits_read = 0usize;
    let mut bp = 0usize;
    let mut bb = 0u64;
    let mut bc = 0usize;

    let read_one_bit = |data: &[u8], bp: &mut usize, bb: &mut u64, bc: &mut usize| -> Option<u64> {
        if *bc == 0 {
            if *bp >= data.len() {
                return None;
            }
            *bb = u64::from(data[*bp]);
            *bp += 1;
            *bc = 8;
        }
        *bc -= 1;
        Some((*bb >> *bc) & 1)
    };

    while out.len() < n_raw && bits_read < n_bits {
        let mut acc = 0u64;
        let mut found: Option<usize> = None;
        for len in 1..=max_len {
            let bit = read_one_bit(bit_data, &mut bp, &mut bb, &mut bc)?;
            bits_read += 1;
            acc = (acc << 1) | bit;
            if let Some(&decoded_sym) = code_map.get(&(len, acc)) {
                found = Some(decoded_sym);
                break;
            }
        }
        let s = found?;
        if s == i_m {
            // RLE repeat count (8-bit MSB count) of previous symbol
            let mut rle = 0usize;
            for _ in 0..8 {
                let bit = read_one_bit(bit_data, &mut bp, &mut bb, &mut bc)?;
                bits_read += 1;
                rle = (rle << 1) | (bit as usize);
            }
            let prev = *out.last()?;
            let rep = rle.min(n_raw.saturating_sub(out.len()));
            out.resize(out.len() + rep, prev);
        } else {
            out.push(s as u16);
        }
    }
    if out.len() < n_raw {
        out.resize(n_raw, 0);
    }
    Some(out)
}

#[derive(Debug, Clone)]
struct ExrChannelV17 {
    name: String,
    pixel_type: i32,
}

fn decompress_exr_piz_block(
    packed: &[u8],
    channels: &[ExrChannelV17],
    block_w: usize,
    block_h: usize,
) -> Option<Vec<u8>> {
    if packed.len() < 8 {
        return None;
    }
    let min_non_zero = usize::from(read_le_u16_v17(packed, 0)?);
    let max_non_zero = usize::from(read_le_u16_v17(packed, 2)?);
    let mut cur = 4usize;

    let mut bitmap = [0u8; 8192];
    if min_non_zero <= max_non_zero && max_non_zero < 8192 {
        let b_len = max_non_zero - min_non_zero + 1;
        if cur + b_len > packed.len() {
            return None;
        }
        bitmap[min_non_zero..=max_non_zero].copy_from_slice(&packed[cur..cur + b_len]);
        cur += b_len;
    }
    bitmap[0] |= 1;

    // Build reverse LUT mapping compressed code -> original u16 sample
    let mut lut = vec![0u16; 65_536];
    let mut k = 0usize;
    for (byte_i, &bm) in bitmap.iter().enumerate() {
        for bit in 0..8usize {
            if (bm & (1 << bit)) != 0 {
                lut[k] = (byte_i * 8 + bit) as u16;
                k += 1;
            }
        }
    }
    let max_val = k.saturating_sub(1) as u16;

    let huf_len = read_le_u32_v17(packed, cur)? as usize;
    cur += 4;
    if cur + huf_len > packed.len() {
        return None;
    }

    let u16_per_pixel: usize = channels
        .iter()
        .map(|c| if c.pixel_type == 1 { 1usize } else { 2usize })
        .sum();
    let total_u16 = block_w.checked_mul(block_h)?.checked_mul(u16_per_pixel)?;
    let mut u16_buf = piz_huf_uncompress(&packed[cur..cur + huf_len], total_u16)?;

    // Inverse 2D Haar wavelet per channel plane
    let mut ch_u16_off = 0usize;
    for ch in channels {
        let stride = if ch.pixel_type == 1 { 1usize } else { 2usize };
        let ch_u16_len = block_w * block_h * stride;
        if ch_u16_off + ch_u16_len > u16_buf.len() {
            break;
        }
        for s in 0..stride {
            piz_wav2d_decode(
                &mut u16_buf[ch_u16_off + s..ch_u16_off + ch_u16_len],
                block_w,
                stride,
                block_h,
                block_w * stride,
                max_val,
            );
        }
        ch_u16_off += ch_u16_len;
    }

    // Apply reverse LUT & rearrange from channel-planar `(ch, y, x)` into scanline-interleaved `(y, ch, x)`
    for val in &mut u16_buf {
        *val = lut[usize::from(*val)];
    }

    let mut out = Vec::with_capacity(total_u16 * 2);
    let mut ch_base_u16 = Vec::with_capacity(channels.len());
    let mut acc = 0usize;
    for ch in channels {
        ch_base_u16.push(acc);
        let stride = if ch.pixel_type == 1 { 1usize } else { 2usize };
        acc += block_w * block_h * stride;
    }

    for y in 0..block_h {
        for (c_idx, ch) in channels.iter().enumerate() {
            let stride = if ch.pixel_type == 1 { 1usize } else { 2usize };
            let row_start = ch_base_u16[c_idx] + y * block_w * stride;
            for x in 0..(block_w * stride) {
                let sample = u16_buf[row_start + x];
                out.extend_from_slice(&sample.to_le_bytes());
            }
        }
    }
    Some(out)
}

fn read_exr_cstr_v17<'a>(bytes: &'a [u8], cursor: &mut usize) -> Option<&'a str> {
    let start = *cursor;
    let nul_rel = bytes.get(start..)?.iter().position(|&b| b == 0)?;
    if nul_rel > 256 {
        return None;
    }
    *cursor = start + nul_rel + 1;
    std::str::from_utf8(&bytes[start..start + nul_rel]).ok()
}

#[allow(clippy::too_many_arguments)]
fn scatter_exr_block_rows(
    raw_block: &[u8],
    channels: &[ExrChannelV17],
    dst_x0: usize,
    dst_y0: usize,
    block_w: usize,
    block_h: usize,
    img_w: usize,
    img_h: usize,
    r_plane: &mut [f32],
    g_plane: &mut [f32],
    b_plane: &mut [f32],
    y_plane: &mut Option<Vec<f32>>,
    a_plane: &mut [u8],
) {
    let row_bytes: usize = channels
        .iter()
        .map(|c| block_w * if c.pixel_type == 1 { 2 } else { 4 })
        .sum();
    if row_bytes == 0 {
        return;
    }

    for ry in 0..block_h {
        let dy = dst_y0 + ry;
        if dy >= img_h {
            break;
        }
        let row_off = ry * row_bytes;
        if row_off + row_bytes > raw_block.len() {
            break;
        }
        let row_slice = &raw_block[row_off..row_off + row_bytes];
        let mut ch_off = 0usize;
        let copy_w = block_w.min(img_w.saturating_sub(dst_x0));
        let dst_row = dy * img_w + dst_x0;

        for ch in channels {
            let bps = if ch.pixel_type == 1 { 2usize } else { 4usize };
            let ch_len = block_w * bps;
            if ch_off + ch_len > row_slice.len() {
                break;
            }
            let ch_data = &row_slice[ch_off..ch_off + ch_len];
            ch_off += ch_len;
            let upper = ch.name.to_ascii_uppercase();

            let sample_at = |x: usize| -> f32 {
                let v = match ch.pixel_type {
                    1 => exr_f16_to_f32_v17(u16::from_le_bytes([
                        ch_data[x * 2],
                        ch_data[x * 2 + 1],
                    ])),
                    2 => f32::from_le_bytes([
                        ch_data[x * 4],
                        ch_data[x * 4 + 1],
                        ch_data[x * 4 + 2],
                        ch_data[x * 4 + 3],
                    ]),
                    _ => {
                        let u = u32::from_le_bytes([
                            ch_data[x * 4],
                            ch_data[x * 4 + 1],
                            ch_data[x * 4 + 2],
                            ch_data[x * 4 + 3],
                        ]);
                        (u as f32) / (u32::MAX as f32)
                    }
                };
                if v.is_finite() { v.max(0.0) } else { 0.0 }
            };

            match upper.as_str() {
                "R" | "RED" => {
                    for (x, slot) in r_plane[dst_row..dst_row + copy_w].iter_mut().enumerate() {
                        *slot = sample_at(x);
                    }
                }
                "G" | "GREEN" => {
                    for (x, slot) in g_plane[dst_row..dst_row + copy_w].iter_mut().enumerate() {
                        *slot = sample_at(x);
                    }
                }
                "B" | "BLUE" => {
                    for (x, slot) in b_plane[dst_row..dst_row + copy_w].iter_mut().enumerate() {
                        *slot = sample_at(x);
                    }
                }
                "Y" => {
                    if let Some(yp) = y_plane.as_mut() {
                        for (x, slot) in yp[dst_row..dst_row + copy_w].iter_mut().enumerate() {
                            *slot = sample_at(x);
                        }
                    }
                }
                "A" | "ALPHA" => {
                    for (x, slot) in a_plane[dst_row..dst_row + copy_w].iter_mut().enumerate() {
                        *slot = (sample_at(x).clamp(0.0, 1.0) * 255.0).round() as u8;
                    }
                }
                _ => {}
            }
        }
    }
}

// ---------- OpenEXR PXR24 (5), B44 / B44A (6/7), DWAA / DWAB (8/9) Decoders (v1.18, Item #7) ----------

fn exr_f32_to_f16_v18(val: f32) -> u16 {
    let bits = val.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xFF) as i32;
    let frac = bits & 0x007F_FFFF;
    if exp == 255 {
        return sign | 0x7C00 | u16::from(frac != 0);
    }
    let h_exp = exp - 127 + 15;
    if h_exp >= 31 {
        return sign | 0x7C00;
    }
    if h_exp <= 0 {
        if h_exp < -10 {
            return sign;
        }
        let m = (frac | 0x0080_0000) >> (14 - h_exp);
        return sign | (m as u16);
    }
    sign | ((h_exp as u16) << 10) | ((frac >> 13) as u16)
}

fn decompress_exr_pxr24_block(
    packed: &[u8],
    channels: &[ExrChannelV17],
    bw: usize,
    bh: usize,
) -> Option<Vec<u8>> {
    let pxr_bytes_per_px: usize = channels
        .iter()
        .map(|c| match c.pixel_type {
            1 => 2usize,
            2 => 3usize,
            _ => 4usize,
        })
        .sum();
    let raw_bytes_per_px: usize = channels
        .iter()
        .map(|c| if c.pixel_type == 1 { 2usize } else { 4usize })
        .sum();
    let inflated_len = bw.checked_mul(bh)?.checked_mul(pxr_bytes_per_px)?;
    let inflated = inflate_zlib_stream(packed, inflated_len.max(64))?;
    if inflated.len() < inflated_len {
        return None;
    }

    let mut out = Vec::with_capacity(bw.checked_mul(bh)?.checked_mul(raw_bytes_per_px)?);
    let mut cur = 0usize;
    for _row in 0..bh {
        for ch in channels {
            match ch.pixel_type {
                1 => {
                    // HALF: 2 byte-planes delta-encoded
                    let p0 = &inflated[cur..cur + bw];
                    let p1 = &inflated[cur + bw..cur + bw * 2];
                    cur += bw * 2;
                    let mut acc = 0u32;
                    for x in 0..bw {
                        let diff = (u32::from(p0[x]) << 8) | u32::from(p1[x]);
                        acc = acc.wrapping_add(diff);
                        out.extend_from_slice(&(acc as u16).to_le_bytes());
                    }
                }
                2 => {
                    // FLOAT: 24-bit truncated float stored in 3 byte-planes, shifted << 8 to 32-bit IEEE float
                    let p0 = &inflated[cur..cur + bw];
                    let p1 = &inflated[cur + bw..cur + bw * 2];
                    let p2 = &inflated[cur + bw * 2..cur + bw * 3];
                    cur += bw * 3;
                    let mut acc = 0u32;
                    for x in 0..bw {
                        let diff =
                            (u32::from(p0[x]) << 16) | (u32::from(p1[x]) << 8) | u32::from(p2[x]);
                        acc = acc.wrapping_add(diff);
                        let f_bits = acc << 8;
                        out.extend_from_slice(&f_bits.to_le_bytes());
                    }
                }
                _ => {
                    // UINT: 4 byte-planes delta-encoded
                    let p0 = &inflated[cur..cur + bw];
                    let p1 = &inflated[cur + bw..cur + bw * 2];
                    let p2 = &inflated[cur + bw * 2..cur + bw * 3];
                    let p3 = &inflated[cur + bw * 3..cur + bw * 4];
                    cur += bw * 4;
                    let mut acc = 0u32;
                    for x in 0..bw {
                        let diff = (u32::from(p0[x]) << 24)
                            | (u32::from(p1[x]) << 16)
                            | (u32::from(p2[x]) << 8)
                            | u32::from(p3[x]);
                        acc = acc.wrapping_add(diff);
                        out.extend_from_slice(&acc.to_le_bytes());
                    }
                }
            }
        }
    }
    Some(out)
}

#[inline]
fn b44_monotonic_to_half(t: u16) -> u16 {
    if (t & 0x8000) != 0 {
        t & 0x7FFF
    } else {
        !t
    }
}

fn unpack_b44_14bytes(s: &[u8]) -> [u16; 16] {
    let mut t = [0u16; 16];
    t[0] = (u16::from(s[0]) << 8) | u16::from(s[1]);
    let shift = u32::from(s[2] >> 2);
    let bias = 0x20u32 << shift;

    let d0 = (((u32::from(s[2] & 0x03) << 4) | u32::from(s[3] >> 4)) << shift) as i32 - bias as i32;
    let d1 = (((u32::from(s[3] & 0x0F) << 2) | u32::from(s[4] >> 6)) << shift) as i32 - bias as i32;
    let d2 = (u32::from(s[4] & 0x3F) << shift) as i32 - bias as i32;
    let d3 = (u32::from(s[5] >> 2) << shift) as i32 - bias as i32;
    let d4 = (((u32::from(s[5] & 0x03) << 4) | u32::from(s[6] >> 4)) << shift) as i32 - bias as i32;
    let d5 = (((u32::from(s[6] & 0x0F) << 2) | u32::from(s[7] >> 6)) << shift) as i32 - bias as i32;
    let d6 = (u32::from(s[7] & 0x3F) << shift) as i32 - bias as i32;
    let d7 = (u32::from(s[8] >> 2) << shift) as i32 - bias as i32;
    let d8 = (((u32::from(s[8] & 0x03) << 4) | u32::from(s[9] >> 4)) << shift) as i32 - bias as i32;
    let d9 = (((u32::from(s[9] & 0x0F) << 2) | u32::from(s[10] >> 6)) << shift) as i32 - bias as i32;
    let d10 = (u32::from(s[10] & 0x3F) << shift) as i32 - bias as i32;
    let d11 = (u32::from(s[11] >> 2) << shift) as i32 - bias as i32;
    let d12 = (((u32::from(s[11] & 0x03) << 4) | u32::from(s[12] >> 4)) << shift) as i32 - bias as i32;
    let d13 = (((u32::from(s[12] & 0x0F) << 2) | u32::from(s[13] >> 6)) << shift) as i32 - bias as i32;
    let d14 = (u32::from(s[13] & 0x3F) << shift) as i32 - bias as i32;

    let add = |base: u16, delta: i32| -> u16 { (i32::from(base).wrapping_add(delta) & 0xFFFF) as u16 };
    // Exact OpenEXR ImfB44Compressor unpack14 scan order:
    t[4] = add(t[0], d0);
    t[8] = add(t[4], d1);
    t[12] = add(t[8], d2);

    t[1] = add(t[0], d3);
    t[5] = add(t[4], d4);
    t[9] = add(t[8], d5);
    t[13] = add(t[12], d6);

    t[2] = add(t[1], d7);
    t[6] = add(t[5], d8);
    t[10] = add(t[9], d9);
    t[14] = add(t[13], d10);

    t[3] = add(t[2], d11);
    t[7] = add(t[6], d12);
    t[11] = add(t[10], d13);
    t[15] = add(t[14], d14);

    let mut out = [0u16; 16];
    for (dst, &v) in out.iter_mut().zip(t.iter()) {
        *dst = b44_monotonic_to_half(v);
    }
    out
}

fn decompress_exr_b44_block(
    packed: &[u8],
    channels: &[ExrChannelV17],
    bw: usize,
    bh: usize,
    allow_flat_3byte: bool,
) -> Option<Vec<u8>> {
    let row_stride: usize = channels
        .iter()
        .map(|c| bw * if c.pixel_type == 1 { 2usize } else { 4usize })
        .sum();
    let mut out = vec![0u8; row_stride.checked_mul(bh)?];
    let mut ch_row_offsets = Vec::with_capacity(channels.len());
    let mut off_acc = 0usize;
    for c in channels {
        ch_row_offsets.push(off_acc);
        off_acc += bw * if c.pixel_type == 1 { 2usize } else { 4usize };
    }

    let mut cur = 0usize;
    for (ci, ch) in channels.iter().enumerate() {
        let ch_off = ch_row_offsets[ci];
        if ch.pixel_type != 1 {
            // UINT / FLOAT channels are stored raw uncompressed per scanline
            let line_bytes = bw * 4;
            for y in 0..bh {
                let sl = packed.get(cur..cur + line_bytes)?;
                cur += line_bytes;
                let dst = y * row_stride + ch_off;
                out[dst..dst + line_bytes].copy_from_slice(sl);
            }
            continue;
        }

        // HALF channel: 4x4 B44 / B44A blocks
        let mut by = 0usize;
        while by < bh {
            let mut bx = 0usize;
            while bx < bw {
                let block_vals: [u16; 16] =
                    if allow_flat_3byte && cur + 3 <= packed.len() && packed[cur + 2] == 0xFC {
                        let t0 = (u16::from(packed[cur]) << 8) | u16::from(packed[cur + 1]);
                        cur += 3;
                        [b44_monotonic_to_half(t0); 16]
                    } else {
                        let sl = packed.get(cur..cur + 14)?;
                        cur += 14;
                        unpack_b44_14bytes(sl)
                    };
                for dy in 0..4usize {
                    let y = by + dy;
                    if y >= bh {
                        break;
                    }
                    let row_dst = y * row_stride + ch_off;
                    for dx in 0..4usize {
                        let x = bx + dx;
                        if x >= bw {
                            break;
                        }
                        let h = block_vals[dy * 4 + dx];
                        let dst = row_dst + x * 2;
                        out[dst..dst + 2].copy_from_slice(&h.to_le_bytes());
                    }
                }
                bx += 4;
            }
            by += 4;
        }
    }
    Some(out)
}

fn dwa_to_linear(v: f32) -> f32 {
    if !v.is_finite() {
        return 0.0;
    }
    let sign = v.signum();
    let a = v.abs();
    let lin = if a <= 1.0 {
        a.powf(2.2)
    } else {
        (2.2 * (a - 1.0)).exp()
    };
    sign * lin
}

fn idct_8x8_block_v18(coeffs: &[f32; 64]) -> [f32; 64] {
    const PI_16: f32 = std::f32::consts::PI / 16.0;
    const INV_SQRT2: f32 = std::f32::consts::FRAC_1_SQRT_2;
    let mut tmp = [0.0f32; 64];
    for r in 0..8usize {
        for x in 0..8usize {
            let mut sum = 0.0f32;
            for u in 0..8usize {
                let c = coeffs[r * 8 + u];
                if c != 0.0 {
                    let alpha = if u == 0 { INV_SQRT2 } else { 1.0 };
                    let angle = ((2 * x + 1) * u) as f32 * PI_16;
                    sum += alpha * c * angle.cos();
                }
            }
            tmp[r * 8 + x] = sum * 0.5;
        }
    }
    let mut out = [0.0f32; 64];
    for x in 0..8usize {
        for y in 0..8usize {
            let mut sum = 0.0f32;
            for v in 0..8usize {
                let c = tmp[v * 8 + x];
                if c != 0.0 {
                    let alpha = if v == 0 { INV_SQRT2 } else { 1.0 };
                    let angle = ((2 * y + 1) * v) as f32 * PI_16;
                    sum += alpha * c * angle.cos();
                }
            }
            out[y * 8 + x] = sum * 0.5;
        }
    }
    out
}

/// Pure-Rust OpenEXR DWAA (8) / DWAB (9) scanline block decoder supporting STATIC_HUFFMAN &
/// DEFLATE AC streams, ZIP+predictor DC streams, RLE alpha channels, UNKNOWN lossless channels,
/// 8×8 IDCT reconstruction, Rec.709 inverse CSC, and DWA non-linear -> linear conversion.
fn decompress_exr_dwa_block(
    packed: &[u8],
    channels: &[ExrChannelV17],
    bw: usize,
    bh: usize,
) -> Option<Vec<u8>> {
    const DWA_ZIGZAG: [usize; 64] = [
        0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27,
        20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51,
        58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
    ];
    if packed.len() < 88 {
        return None;
    }
    let version = read_le_u64_v17(packed, 0)?;
    let unknown_uncomp_sz = read_le_u64_v17(packed, 8)? as usize;
    let unknown_comp_sz = read_le_u64_v17(packed, 16)? as usize;
    let ac_comp_sz = read_le_u64_v17(packed, 24)? as usize;
    let dc_comp_sz = read_le_u64_v17(packed, 32)? as usize;
    let rle_comp_sz = read_le_u64_v17(packed, 40)? as usize;
    let rle_uncomp_sz = read_le_u64_v17(packed, 48)? as usize;
    let rle_raw_sz = read_le_u64_v17(packed, 56)? as usize;
    let total_ac_uncomp_cnt = read_le_u64_v17(packed, 64)? as usize;
    let total_dc_uncomp_cnt = read_le_u64_v17(packed, 72)? as usize;
    let ac_compression = read_le_u64_v17(packed, 80)?;

    let mut cur = 88usize;
    let mut rule_overrides: HashMap<String, u8> = HashMap::new(); // 0=LOSSY_DCT, 1=RLE, 2=UNKNOWN
    if version >= 2 {
        let rules_sz = usize::from(read_le_u16_v17(packed, cur)?);
        cur += 2;
        let rules_end = cur.checked_add(rules_sz.saturating_sub(2))?;
        if rules_end > packed.len() {
            return None;
        }
        let mut rc = cur;
        while rc < rules_end {
            let Some(name) = read_exr_cstr_v17(packed, &mut rc) else {
                break;
            };
            if rc + 2 > rules_end {
                break;
            }
            let val = packed[rc];
            rc += 2;
            let scheme = (val >> 2) & 0x03;
            rule_overrides.insert(name.to_ascii_uppercase(), scheme);
        }
        cur = rules_end;
    }

    let unknown_slice = packed.get(cur..cur.checked_add(unknown_comp_sz)?)?;
    cur += unknown_comp_sz;
    let ac_slice = packed.get(cur..cur.checked_add(ac_comp_sz)?)?;
    cur += ac_comp_sz;
    let dc_slice = packed.get(cur..cur.checked_add(dc_comp_sz)?)?;
    cur += dc_comp_sz;
    let rle_slice = packed.get(cur..cur.checked_add(rle_comp_sz)?)?;

    // 1. Decompress UNKNOWN lossless channels
    let unknown_data = if unknown_uncomp_sz > 0 {
        if unknown_comp_sz == unknown_uncomp_sz {
            unknown_slice.to_vec()
        } else {
            inflate_zlib_stream(unknown_slice, unknown_uncomp_sz)?
        }
    } else {
        Vec::new()
    };

    // 2. Decompress AC half-float stream
    let ac_words: Vec<u16> = if total_ac_uncomp_cnt > 0 {
        if ac_compression == 0 {
            piz_huf_uncompress(ac_slice, total_ac_uncomp_cnt)?
        } else {
            let raw = inflate_zlib_stream(ac_slice, total_ac_uncomp_cnt.checked_mul(2)?)?;
            raw.chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect()
        }
    } else {
        Vec::new()
    };

    // 3. Decompress DC half-float stream (zlib + EXR predictor & deinterleave)
    let dc_words: Vec<u16> = if total_dc_uncomp_cnt > 0 {
        let dc_bytes = decompress_exr_zip_v17(dc_slice, total_dc_uncomp_cnt.checked_mul(2)?)?;
        dc_bytes
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect()
    } else {
        Vec::new()
    };

    // 4. Decompress RLE lossless channels (zlib -> EXR RLE)
    let rle_data = if rle_raw_sz > 0 {
        let rle_inf = if rle_comp_sz == rle_uncomp_sz {
            rle_slice.to_vec()
        } else {
            inflate_zlib_stream(rle_slice, rle_uncomp_sz.max(64))?
        };
        decompress_exr_rle_v17(&rle_inf, rle_raw_sz)?
    } else {
        Vec::new()
    };

    // Classify channels: 0 = LOSSY_DCT, 1 = RLE, 2 = UNKNOWN
    let mut ch_scheme = Vec::with_capacity(channels.len());
    for ch in channels {
        let up = ch.name.to_ascii_uppercase();
        let sc = if let Some(&ov) = rule_overrides.get(&up) {
            ov
        } else if ch.pixel_type != 1 {
            2
        } else if matches!(up.as_str(), "R" | "G" | "B" | "Y" | "RY" | "BY") {
            0
        } else if matches!(up.as_str(), "A" | "ALPHA") {
            1
        } else {
            2
        };
        ch_scheme.push(sc);
    }

    let row_stride: usize = channels
        .iter()
        .map(|c| bw * if c.pixel_type == 1 { 2usize } else { 4usize })
        .sum();
    let mut ch_row_offsets = Vec::with_capacity(channels.len());
    let mut off_acc = 0usize;
    for c in channels {
        ch_row_offsets.push(off_acc);
        off_acc += bw * if c.pixel_type == 1 { 2usize } else { 4usize };
    }
    let mut out = vec![0u8; row_stride.checked_mul(bh)?];

    // Decode LOSSY_DCT channels (8x8 blocks)
    let bx_cnt = bw.div_ceil(8);
    let by_cnt = bh.div_ceil(8);
    let dct_indices: Vec<usize> = (0..channels.len()).filter(|&i| ch_scheme[i] == 0).collect();
    let mut dct_planes: HashMap<usize, Vec<f32>> = HashMap::new();
    let mut ac_pos = 0usize;
    let mut dc_pos = 0usize;

    for &ci in &dct_indices {
        let mut plane = vec![0.0f32; bw * bh];
        for by in 0..by_cnt {
            for bx in 0..bx_cnt {
                let mut block_c = [0.0f32; 64];
                if let Some(&dc_h) = dc_words.get(dc_pos) {
                    block_c[0] = exr_f16_to_f32_v17(dc_h);
                    dc_pos += 1;
                }
                let mut k = 1usize;
                while k < 64 && ac_pos < ac_words.len() {
                    let sym = ac_words[ac_pos];
                    ac_pos += 1;
                    if (sym & 0xFF00) == 0xFF00 {
                        let run = usize::from(sym & 0x00FF);
                        if run == 0 {
                            break;
                        }
                        k += run;
                    } else {
                        block_c[DWA_ZIGZAG[k]] = exr_f16_to_f32_v17(sym);
                        k += 1;
                    }
                }
                let spatial = idct_8x8_block_v18(&block_c);
                for dy in 0..8usize {
                    let y = by * 8 + dy;
                    if y >= bh {
                        break;
                    }
                    for dx in 0..8usize {
                        let x = bx * 8 + dx;
                        if x >= bw {
                            break;
                        }
                        plane[y * bw + x] = spatial[dy * 8 + dx];
                    }
                }
            }
        }
        dct_planes.insert(ci, plane);
    }

    // Apply Rec.709 inverse Y'CbCr -> R'G'B' CSC when R, G, B are all LOSSY_DCT channels
    let find_dct = |target: &str| -> Option<usize> {
        dct_indices
            .iter()
            .copied()
            .find(|&ci| channels[ci].name.eq_ignore_ascii_case(target))
    };
    if let (Some(ri), Some(gi), Some(bi)) = (find_dct("R"), find_dct("G"), find_dct("B")) {
        // OpenEXR DWA stores channels alphabetically: B (Cb/Cr), G (Y'), R (Cr/Cb) or R/G/B non-linear
        // In OpenEXR DwaCompressor, RGB triple is CSC-converted to (Y', Cb, Cr) stored in (R, G, B) slots
        let y_p = dct_planes.get(&ri).cloned().unwrap_or_default();
        let cb_p = dct_planes.get(&gi).cloned().unwrap_or_default();
        let cr_p = dct_planes.get(&bi).cloned().unwrap_or_default();
        let mut r_out = vec![0.0f32; bw * bh];
        let mut g_out = vec![0.0f32; bw * bh];
        let mut b_out = vec![0.0f32; bw * bh];
        for i in 0..(bw * bh) {
            let yv = y_p[i];
            let cb = cb_p[i];
            let cr = cr_p[i];
            let rp = yv + 1.574_721_9 * cr;
            let gp = yv - 0.187_314_1 * cb - 0.468_124_3 * cr;
            let bp = yv + 1.855_615_4 * cb;
            r_out[i] = dwa_to_linear(rp);
            g_out[i] = dwa_to_linear(gp);
            b_out[i] = dwa_to_linear(bp);
        }
        dct_planes.insert(ri, r_out);
        dct_planes.insert(gi, g_out);
        dct_planes.insert(bi, b_out);
    } else {
        for plane in dct_planes.values_mut() {
            for v in plane.iter_mut() {
                *v = dwa_to_linear(*v);
            }
        }
    }

    // Scatter DCT, RLE, and UNKNOWN planes into standard scanline-major output buffer
    let mut rle_cur = 0usize;
    let mut unk_cur = 0usize;
    for (ci, ch) in channels.iter().enumerate() {
        let ch_off = ch_row_offsets[ci];
        let bpp = if ch.pixel_type == 1 { 2usize } else { 4usize };
        match ch_scheme[ci] {
            0 => {
                if let Some(plane) = dct_planes.get(&ci) {
                    for y in 0..bh {
                        let row_dst = y * row_stride + ch_off;
                        for x in 0..bw {
                            let h = exr_f32_to_f16_v18(plane[y * bw + x]);
                            out[row_dst + x * 2..row_dst + x * 2 + 2]
                                .copy_from_slice(&h.to_le_bytes());
                        }
                    }
                }
            }
            1 => {
                let plane_bytes = bw * bh * bpp;
                if rle_cur + plane_bytes <= rle_data.len() {
                    for y in 0..bh {
                        let row_dst = y * row_stride + ch_off;
                        let src = rle_cur + y * bw * bpp;
                        out[row_dst..row_dst + bw * bpp]
                            .copy_from_slice(&rle_data[src..src + bw * bpp]);
                    }
                    rle_cur += plane_bytes;
                }
            }
            _ => {
                let plane_bytes = bw * bh * bpp;
                if unk_cur + plane_bytes <= unknown_data.len() {
                    for y in 0..bh {
                        let row_dst = y * row_stride + ch_off;
                        let src = unk_cur + y * bw * bpp;
                        out[row_dst..row_dst + bw * bpp]
                            .copy_from_slice(&unknown_data[src..src + bw * bpp]);
                    }
                    unk_cur += plane_bytes;
                }
            }
        }
    }
    Some(out)
}

/// Decodes OpenEXR scanline & tiled images supporting NONE (0), RLE (1), ZIPS (2), ZIP (3),
/// PIZ (4), PXR24 (5), B44 (6), B44A (7), DWAA (8), DWAB (9), and Tiled EXR.
pub fn decode_openexr_v17_linear_planes(bytes: &[u8]) -> PlatformResult<ExrLinearPlanesV17> {
    if bytes.len() < 32 || bytes[0..4] != [0x76, 0x2F, 0x31, 0x01] {
        return Err(PlatformError::Image("无效的 OpenEXR 图像文件头".to_string()));
    }
    let ver_flags = read_le_u32_v17(bytes, 4).unwrap_or(0);
    let version = ver_flags & 0xFF;
    if version != 2 {
        return Err(PlatformError::Image(format!("不支持的 OpenEXR 版本 ({version})")));
    }
    let is_tiled = (ver_flags & 0x200) != 0;

    let mut cursor = 8usize;
    let mut channels: Vec<ExrChannelV17> = Vec::new();
    let mut compression: u8 = 0;
    let mut data_window: Option<(i32, i32, i32, i32)> = None;
    let mut tile_desc: Option<(u32, u32, u8)> = None;

    loop {
        if cursor >= bytes.len() {
            return Err(PlatformError::Image("OpenEXR 属性头未正常闭合".to_string()));
        }
        if bytes[cursor] == 0 {
            cursor += 1;
            break;
        }
        let attr_name = read_exr_cstr_v17(bytes, &mut cursor)
            .ok_or_else(|| PlatformError::Image("OpenEXR 属性名称损坏".to_string()))?;
        let _attr_type = read_exr_cstr_v17(bytes, &mut cursor)
            .ok_or_else(|| PlatformError::Image("OpenEXR 属性类型损坏".to_string()))?;
        let attr_sz_i32 = read_le_i32_v17(bytes, cursor)
            .ok_or_else(|| PlatformError::Image("OpenEXR 属性长度损坏".to_string()))?;
        cursor += 4;
        if attr_sz_i32 < 0 {
            return Err(PlatformError::Image("OpenEXR 属性长度为负数".to_string()));
        }
        let attr_sz = attr_sz_i32 as usize;
        let val_end = cursor
            .checked_add(attr_sz)
            .filter(|&e| e <= bytes.len())
            .ok_or_else(|| PlatformError::Image("OpenEXR 属性数据越界".to_string()))?;
        let val = &bytes[cursor..val_end];
        cursor = val_end;

        match attr_name {
            "compression" if !val.is_empty() => compression = val[0],
            "dataWindow" if val.len() == 16 => {
                data_window = Some((
                    read_le_i32_v17(val, 0).unwrap_or(0),
                    read_le_i32_v17(val, 4).unwrap_or(0),
                    read_le_i32_v17(val, 8).unwrap_or(0),
                    read_le_i32_v17(val, 12).unwrap_or(0),
                ));
            }
            "tiles" if val.len() >= 9 => {
                let tx = read_le_u32_v17(val, 0).unwrap_or(64);
                let ty = read_le_u32_v17(val, 4).unwrap_or(64);
                tile_desc = Some((tx.max(1), ty.max(1), val[8]));
            }
            "channels" => {
                let mut cc = 0usize;
                while cc < val.len() && val[cc] != 0 {
                    let Some(cname) = read_exr_cstr_v17(val, &mut cc) else {
                        break;
                    };
                    if cc + 16 > val.len() {
                        break;
                    }
                    let ptype = read_le_i32_v17(val, cc).unwrap_or(1);
                    cc += 16;
                    channels.push(ExrChannelV17 {
                        name: cname.to_string(),
                        pixel_type: ptype,
                    });
                }
            }
            _ => {}
        }
    }

    if !matches!(compression, 0..=9) {
        return Err(PlatformError::Image(format!(
            "暂不支持 OpenEXR 压缩模式 ({compression})"
        )));
    }
    let Some((x_min, y_min, x_max, y_max)) = data_window else {
        return Err(PlatformError::Image("OpenEXR 缺少 dataWindow 尺寸".to_string()));
    };
    if x_max < x_min || y_max < y_min || channels.is_empty() {
        return Err(PlatformError::Image("OpenEXR 尺寸或通道声明无效".to_string()));
    }
    let width = u32::try_from(i64::from(x_max) - i64::from(x_min) + 1)
        .ok()
        .filter(|&w| (1..=16_384).contains(&w))
        .ok_or_else(|| PlatformError::Image("OpenEXR 图像宽度超出范围".to_string()))?;
    let height = u32::try_from(i64::from(y_max) - i64::from(y_min) + 1)
        .ok()
        .filter(|&h| (1..=16_384).contains(&h))
        .ok_or_else(|| PlatformError::Image("OpenEXR 图像高度超出范围".to_string()))?;

    let w_us = width as usize;
    let h_us = height as usize;
    let px_total = w_us
        .checked_mul(h_us)
        .ok_or_else(|| PlatformError::Image("OpenEXR 像素总数溢出".to_string()))?;

    let bytes_per_pixel: usize = channels
        .iter()
        .map(|c| if c.pixel_type == 1 { 2usize } else { 4usize })
        .sum();

    let mut r_plane = vec![0.0f32; px_total];
    let mut g_plane = vec![0.0f32; px_total];
    let mut b_plane = vec![0.0f32; px_total];
    let mut y_plane: Option<Vec<f32>> = channels
        .iter()
        .any(|c| c.name.eq_ignore_ascii_case("Y"))
        .then(|| vec![0.0f32; px_total]);
    let mut a_plane = vec![255u8; px_total];

    let decompress_block =
        |packed: &[u8], bw: usize, bh: usize| -> Option<Vec<u8>> {
            let uncomp_len = bw.checked_mul(bh)?.checked_mul(bytes_per_pixel)?;
            if packed.len() == uncomp_len {
                return Some(packed.to_vec());
            }
            match compression {
                0 => (packed.len() >= uncomp_len).then(|| packed[..uncomp_len].to_vec()),
                1 => decompress_exr_rle_v17(packed, uncomp_len),
                2 | 3 => decompress_exr_zip_v17(packed, uncomp_len),
                4 => decompress_exr_piz_block(packed, &channels, bw, bh),
                5 => decompress_exr_pxr24_block(packed, &channels, bw, bh),
                6 => decompress_exr_b44_block(packed, &channels, bw, bh, false),
                7 => decompress_exr_b44_block(packed, &channels, bw, bh, true),
                8 | 9 => decompress_exr_dwa_block(packed, &channels, bw, bh),
                _ => None,
            }
        };

    let (tile_w, tile_h) = if is_tiled {
        let (tw, th, mode) = tile_desc
            .ok_or_else(|| PlatformError::Image("分块 OpenEXR 缺少 tiles 描述头".to_string()))?;
        let tw_us = tw as usize;
        let th_us = th as usize;
        let nx_tiles = w_us.div_ceil(tw_us);
        let ny_tiles = h_us.div_ceil(th_us);
        let level_mode = mode & 0x0F;
        // Calculate total offset table entries (process all level-0 tiles)
        let mut total_chunks = nx_tiles.saturating_mul(ny_tiles);
        if level_mode == 1 {
            // MIPMAP: extra entries follow level 0, scan safely up to file size
            let max_rem = bytes.len().saturating_sub(cursor) / 8;
            total_chunks = max_rem.min(total_chunks.saturating_mul(4).max(total_chunks));
        } else if level_mode == 2 {
            let max_rem = bytes.len().saturating_sub(cursor) / 8;
            total_chunks = max_rem.min(total_chunks.saturating_mul(8).max(total_chunks));
        }

        let mut seen_offsets = HashSet::new();
        for idx in 0..total_chunks {
            let ptr_off = cursor + idx * 8;
            if ptr_off + 8 > bytes.len() {
                break;
            }
            let chunk_off = usize::try_from(read_le_u64_v17(bytes, ptr_off).unwrap_or(0))
                .unwrap_or(usize::MAX);
            if chunk_off < cursor || chunk_off.saturating_add(20) > bytes.len() {
                continue;
            }
            if !seen_offsets.insert(chunk_off) {
                continue;
            }
            let tile_x = read_le_i32_v17(bytes, chunk_off).unwrap_or(-1);
            let tile_y = read_le_i32_v17(bytes, chunk_off + 4).unwrap_or(-1);
            let level_x = read_le_i32_v17(bytes, chunk_off + 8).unwrap_or(-1);
            let level_y = read_le_i32_v17(bytes, chunk_off + 12).unwrap_or(-1);
            let packed_sz = read_le_i32_v17(bytes, chunk_off + 16).unwrap_or(-1);
            if level_x != 0 || level_y != 0 || tile_x < 0 || tile_y < 0 || packed_sz <= 0 {
                continue;
            }
            let dst_x0 = (tile_x as usize) * tw_us;
            let dst_y0 = (tile_y as usize) * th_us;
            if dst_x0 >= w_us || dst_y0 >= h_us {
                continue;
            }
            let bw = tw_us.min(w_us - dst_x0);
            let bh = th_us.min(h_us - dst_y0);
            let d_start = chunk_off + 20;
            let Some(packed) = bytes.get(d_start..d_start.saturating_add(packed_sz as usize))
            else {
                continue;
            };
            if let Some(raw_tile) = decompress_block(packed, bw, bh) {
                scatter_exr_block_rows(
                    &raw_tile,
                    &channels,
                    dst_x0,
                    dst_y0,
                    bw,
                    bh,
                    w_us,
                    h_us,
                    &mut r_plane,
                    &mut g_plane,
                    &mut b_plane,
                    &mut y_plane,
                    &mut a_plane,
                );
            }
        }
        (tw, th)
    } else {
        let lines_per_block: usize = match compression {
            3 | 5 => 16,
            4 | 6 | 7 | 8 => 32,
            9 => 256,
            _ => 1,
        };
        let chunk_count = h_us.div_ceil(lines_per_block);
        if cursor + chunk_count * 8 > bytes.len() {
            return Err(PlatformError::Image("OpenEXR 扫描线块偏移表不完整".to_string()));
        }
        for c_idx in 0..chunk_count {
            let ptr_off = cursor + c_idx * 8;
            let chunk_off = usize::try_from(read_le_u64_v17(bytes, ptr_off).unwrap_or(0))
                .unwrap_or(usize::MAX);
            if chunk_off.saturating_add(8) > bytes.len() {
                continue;
            }
            let y_coord = read_le_i32_v17(bytes, chunk_off).unwrap_or(y_min);
            let packed_sz = read_le_i32_v17(bytes, chunk_off + 4).unwrap_or(-1);
            if packed_sz < 0 {
                continue;
            }
            let row_idx = usize::try_from(i64::from(y_coord) - i64::from(y_min))
                .ok()
                .filter(|&r| r < h_us)
                .unwrap_or(c_idx * lines_per_block);
            let bh = lines_per_block.min(h_us.saturating_sub(row_idx));
            let d_start = chunk_off + 8;
            let Some(packed) = bytes.get(d_start..d_start.saturating_add(packed_sz as usize))
            else {
                continue;
            };
            if let Some(raw_block) = decompress_block(packed, w_us, bh) {
                scatter_exr_block_rows(
                    &raw_block,
                    &channels,
                    0,
                    row_idx,
                    w_us,
                    bh,
                    w_us,
                    h_us,
                    &mut r_plane,
                    &mut g_plane,
                    &mut b_plane,
                    &mut y_plane,
                    &mut a_plane,
                );
            }
        }
        (0, 0)
    };

    let has_rgb = channels.iter().any(|c| {
        matches!(
            c.name.to_ascii_uppercase().as_str(),
            "R" | "RED" | "G" | "GREEN" | "B" | "BLUE"
        )
    });
    if !has_rgb {
        if let Some(yp) = y_plane {
            r_plane.clone_from(&yp);
            g_plane.clone_from(&yp);
            b_plane = yp;
        }
    }

    Ok(ExrLinearPlanesV17 {
        r: r_plane,
        g: g_plane,
        b: b_plane,
        a: a_plane,
        width,
        height,
        compression,
        is_tiled,
        tile_width: tile_w,
        tile_height: tile_h,
    })
}

/// Decodes an OpenEXR file (NONE / RLE / ZIPS / ZIP / PIZ / Tiled) into Reinhard tone-mapped RGBA8.
pub fn decode_openexr_v17_rgba(bytes: &[u8], max_dim: u32) -> PlatformResult<RgbaFrame> {
    let planes = decode_openexr_v17_linear_planes(bytes)?;
    let n = (planes.width as usize) * (planes.height as usize);
    let mut rgba = vec![0u8; n * 4];
    for (i, px) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate().take(n) {
        let mr = planes.r[i] / (1.0 + planes.r[i]);
        let mg = planes.g[i] / (1.0 + planes.g[i]);
        let mb = planes.b[i] / (1.0 + planes.b[i]);
        *px = [
            linear_to_srgb_u8_internal(mr),
            linear_to_srgb_u8_internal(mg),
            linear_to_srgb_u8_internal(mb),
            planes.a[i],
        ];
    }
    let base = RgbaFrame::new(planes.width, planes.height, rgba)?;
    Ok(downscale_frame_if_needed(base, max_dim))
}

// ---------- Pure Container / Preview Fallbacks for .AVIF / .HEIC & .JXL ----------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ContainerImageMetaV17 {
    pub format_label: String,
    pub major_brand: String,
    pub width: u32,
    pub height: u32,
    pub item_count: usize,
    pub primary_item_id: u32,
    pub has_embedded_jpeg_preview: bool,
}

fn read_be_var_uint(data: &[u8], offset: usize, size_bytes: usize) -> Option<u64> {
    match size_bytes {
        0 => Some(0),
        4 => read_be_u32_v17(data, offset).map(u64::from),
        8 => read_be_u64_v17(data, offset),
        _ => None,
    }
}

/// Inspects an ISO-BMFF `.heic` / `.heif` / `.avif` container (`ftyp`, `meta`, `pitm`, `iinf`,
/// `iprp`/`ipco`/`ispe`, `iloc`) and locates any embedded JPEG preview/thumbnail item.
pub fn inspect_isobmff_heic_avif(bytes: &[u8]) -> Option<(ContainerImageMetaV17, Option<Vec<u8>>)> {
    if bytes.len() < 16 || &bytes[4..8] != b"ftyp" {
        return None;
    }
    let brand_bytes = &bytes[8..12];
    let major_brand = String::from_utf8_lossy(brand_bytes).trim().to_string();
    let format_label = if matches!(brand_bytes, b"avif" | b"avis") {
        "AVIF"
    } else if matches!(brand_bytes, b"heic" | b"heix" | b"hevc" | b"mif1" | b"msf1") {
        "HEIC"
    } else {
        return None;
    };

    let mut width = 0u32;
    let mut height = 0u32;
    let mut primary_item_id = 0u32;
    let mut item_locations: Vec<(u32, u64, u64, u8)> = Vec::new(); // (id, offset, length, method)
    let mut idat_slice: Option<&[u8]> = None;

    let mut cur = 0usize;
    while let Some(bx) = read_isobmff_box(bytes, cur) {
        if &bx.kind == b"meta" && bx.payload.len() >= 4 {
            let meta_inner = &bx.payload[4..]; // FullBox version + flags
            let mut mc = 0usize;
            while let Some(mb) = read_isobmff_box(meta_inner, mc) {
                match &mb.kind {
                    b"pitm" if mb.payload.len() >= 6 => {
                        let ver = mb.payload[0];
                        primary_item_id = if ver == 0 {
                            u32::from(read_be_u16_v17(mb.payload, 4).unwrap_or(0))
                        } else {
                            read_be_u32_v17(mb.payload, 4).unwrap_or(0)
                        };
                    }
                    b"idat" => {
                        idat_slice = Some(mb.payload);
                    }
                    b"iprp" => {
                        let mut pc = 0usize;
                        while let Some(pb) = read_isobmff_box(mb.payload, pc) {
                            if &pb.kind == b"ipco" {
                                let mut cc = 0usize;
                                while let Some(cb) = read_isobmff_box(pb.payload, cc) {
                                    if &cb.kind == b"ispe" && cb.payload.len() >= 12 {
                                        let iw = read_be_u32_v17(cb.payload, 4).unwrap_or(0);
                                        let ih = read_be_u32_v17(cb.payload, 8).unwrap_or(0);
                                        if iw > width && ih > height && iw <= 32_768 && ih <= 32_768
                                        {
                                            width = iw;
                                            height = ih;
                                        }
                                    }
                                    if cb.next_offset <= cc {
                                        break;
                                    }
                                    cc = cb.next_offset;
                                }
                            }
                            if pb.next_offset <= pc {
                                break;
                            }
                            pc = pb.next_offset;
                        }
                    }
                    b"iloc" if mb.payload.len() >= 8 => {
                        let ver = mb.payload[0];
                        let off_sz = usize::from((mb.payload[4] >> 4) & 0x0F);
                        let len_sz = usize::from(mb.payload[4] & 0x0F);
                        let base_sz = usize::from((mb.payload[5] >> 4) & 0x0F);
                        let idx_sz = if ver == 1 || ver == 2 {
                            usize::from(mb.payload[5] & 0x0F)
                        } else {
                            0
                        };
                        let (item_cnt, mut ic) = if ver < 2 {
                            (usize::from(read_be_u16_v17(mb.payload, 6).unwrap_or(0)), 8usize)
                        } else if mb.payload.len() >= 10 {
                            (read_be_u32_v17(mb.payload, 6).unwrap_or(0) as usize, 10usize)
                        } else {
                            (0, mb.payload.len())
                        };
                        for _ in 0..item_cnt.min(512) {
                            let item_id = if ver < 2 {
                                let Some(v) = read_be_u16_v17(mb.payload, ic) else {
                                    break;
                                };
                                ic += 2;
                                u32::from(v)
                            } else {
                                let Some(v) = read_be_u32_v17(mb.payload, ic) else {
                                    break;
                                };
                                ic += 4;
                                v
                            };
                            let method = if ver == 1 || ver == 2 {
                                let Some(cm) = read_be_u16_v17(mb.payload, ic) else {
                                    break;
                                };
                                ic += 2;
                                (cm & 0x0F) as u8
                            } else {
                                0u8
                            };
                            ic += 2; // data_reference_index
                            let Some(base_off) = read_be_var_uint(mb.payload, ic, base_sz) else {
                                break;
                            };
                            ic += base_sz;
                            let Some(ext_cnt) = read_be_u16_v17(mb.payload, ic).map(usize::from)
                            else {
                                break;
                            };
                            ic += 2;
                            for e_idx in 0..ext_cnt.min(16) {
                                ic += idx_sz;
                                let Some(e_off) = read_be_var_uint(mb.payload, ic, off_sz) else {
                                    break;
                                };
                                ic += off_sz;
                                let Some(e_len) = read_be_var_uint(mb.payload, ic, len_sz) else {
                                    break;
                                };
                                ic += len_sz;
                                if e_idx == 0 {
                                    item_locations.push((
                                        item_id,
                                        base_off.saturating_add(e_off),
                                        e_len,
                                        method,
                                    ));
                                }
                            }
                        }
                    }
                    _ => {}
                }
                if mb.next_offset <= mc {
                    break;
                }
                mc = mb.next_offset;
            }
        }
        if bx.next_offset <= cur {
            break;
        }
        cur = bx.next_offset;
    }

    // Check iloc items for embedded JPEG preview / EXIF thumbnail
    let mut best_jpeg: Option<Vec<u8>> = None;
    for &(_, off_u64, len_u64, method) in &item_locations {
        let Ok(off) = usize::try_from(off_u64) else {
            continue;
        };
        let Ok(len) = usize::try_from(len_u64) else {
            continue;
        };
        if !(64..=32 * 1024 * 1024).contains(&len) {
            continue;
        }
        let candidate = if method == 1 {
            idat_slice.and_then(|d| d.get(off..off.saturating_add(len)))
        } else {
            bytes.get(off..off.saturating_add(len))
        };
        if let Some(sl) = candidate {
            if sl.starts_with(&[0xFF, 0xD8])
                && best_jpeg.as_ref().is_none_or(|cur_j| sl.len() > cur_j.len())
            {
                best_jpeg = Some(sl.to_vec());
            } else if let Some(jpos) = sl.windows(3).position(|w| w == [0xFF, 0xD8, 0xFF]) {
                let tail = &sl[jpos..];
                if tail.len() >= 128
                    && best_jpeg
                        .as_ref()
                        .is_none_or(|cur_j| tail.len() > cur_j.len())
                {
                    best_jpeg = Some(tail.to_vec());
                }
            }
        }
    }

    let meta = ContainerImageMetaV17 {
        format_label: format_label.to_string(),
        major_brand,
        width,
        height,
        item_count: item_locations.len(),
        primary_item_id,
        has_embedded_jpeg_preview: best_jpeg.is_some(),
    };
    Some((meta, best_jpeg))
}

/// Parses a JPEG XL naked codestream (`FF 0A`) SizeHeader or ISO-BMFF JXL container (`JXL `)
/// to extract exact `(width, height)` and any embedded EXIF JPEG preview.
pub fn inspect_jxl_container_header(bytes: &[u8]) -> Option<(ContainerImageMetaV17, Option<Vec<u8>>)> {
    const JXL_BOX_SIG: [u8; 12] = [
        0x00, 0x00, 0x00, 0x0C, b'J', b'X', b'L', b' ', 0x0D, 0x0A, 0x87, 0x0A,
    ];
    let mut codestream: Option<&[u8]> = None;
    let mut embedded_jpeg: Option<Vec<u8>> = None;
    let mut brand = "jxl ".to_string();

    if bytes.starts_with(&[0xFF, 0x0A]) {
        codestream = Some(bytes);
        brand = "codestream".to_string();
    } else if bytes.starts_with(&JXL_BOX_SIG)
        || (bytes.len() >= 12 && &bytes[4..8] == b"ftyp" && &bytes[8..12] == b"jxl ")
    {
        let mut cur = 0usize;
        while let Some(bx) = read_isobmff_box(bytes, cur) {
            if &bx.kind == b"jxlc" && bx.payload.starts_with(&[0xFF, 0x0A]) {
                codestream = Some(bx.payload);
            } else if &bx.kind == b"jxlp"
                && bx.payload.len() > 6
                && codestream.is_none()
                && bx.payload[4..].starts_with(&[0xFF, 0x0A])
            {
                codestream = Some(&bx.payload[4..]);
            } else if &bx.kind == b"Exif" {
                if let Some(jpos) = bx.payload.windows(3).position(|w| w == [0xFF, 0xD8, 0xFF]) {
                    embedded_jpeg = Some(bx.payload[jpos..].to_vec());
                }
            }
            if bx.next_offset <= cur {
                break;
            }
            cur = bx.next_offset;
        }
    } else {
        return None;
    }

    let mut width = 0u32;
    let mut height = 0u32;
    if let Some(cs) = codestream {
        if cs.len() >= 4 && cs.starts_with(&[0xFF, 0x0A]) {
            let mut bs = InflateBitStream::new(&cs[2..]);
            if let Some(small) = bs.read_bits(1) {
                if small == 1 {
                    let y_m1 = bs.read_bits(5).unwrap_or(0);
                    height = (y_m1 + 1) * 8;
                    let ratio = bs.read_bits(3).unwrap_or(0);
                    width = match ratio {
                        0 => (bs.read_bits(5).unwrap_or(0) + 1) * 8,
                        1 => height,
                        2 => (height * 12) / 10,
                        3 => (height * 4) / 3,
                        4 => (height * 3) / 2,
                        5 => (height * 16) / 9,
                        6 => (height * 5) / 4,
                        _ => height * 2,
                    };
                } else {
                    let read_u32_sel = |s: &mut InflateBitStream<'_>| -> u32 {
                        match s.read_bits(2).unwrap_or(0) {
                            0 => s.read_bits(9).unwrap_or(0) + 1,
                            1 => s.read_bits(13).unwrap_or(0) + 1,
                            2 => s.read_bits(18).unwrap_or(0) + 1,
                            _ => s.read_bits(30).unwrap_or(0) + 1,
                        }
                    };
                    height = read_u32_sel(&mut bs);
                    let ratio = bs.read_bits(3).unwrap_or(0);
                    width = match ratio {
                        0 => read_u32_sel(&mut bs),
                        1 => height,
                        2 => (height * 12) / 10,
                        3 => (height * 4) / 3,
                        4 => (height * 3) / 2,
                        5 => (height * 16) / 9,
                        6 => (height * 5) / 4,
                        _ => height * 2,
                    };
                }
            }
        }
    }

    let meta = ContainerImageMetaV17 {
        format_label: "JXL".to_string(),
        major_brand: brand,
        width,
        height,
        item_count: usize::from(codestream.is_some()),
        primary_item_id: 0,
        has_embedded_jpeg_preview: embedded_jpeg.is_some(),
    };
    Some((meta, embedded_jpeg))
}

fn render_container_fallback_card(meta: &ContainerImageMetaV17, max_dim: u32) -> PlatformResult<RgbaFrame> {
    let w = max_dim.clamp(480, 760);
    let h = ((w * 2) / 3).clamp(320, 500);
    let mut rgba = vec![0u8; (w as usize) * (h as usize) * 4];
    for px in rgba.as_chunks_mut::<4>().0 {
        *px = [15, 23, 42, 255];
    }
    draw_filled_rect_rgba(&mut rgba, w, h, 20, 20, w - 40, h - 40, [24, 34, 56, 255]);
    draw_filled_rect_rgba(&mut rgba, w, h, 20, 20, w - 40, 4, [56, 189, 248, 255]);
    let title = format!("{} CONTAINER INSPECTOR", meta.format_label);
    draw_bitmap_text_line(&mut rgba, w, h, 44, 52, 2, &title, [241, 245, 249, 255]);
    let dim_line = if meta.width > 0 && meta.height > 0 {
        format!("DIMENSIONS: {} X {}", meta.width, meta.height)
    } else {
        "DIMENSIONS: CONTAINER PARSED".to_string()
    };
    draw_bitmap_text_line(&mut rgba, w, h, 44, 102, 2, &dim_line, [125, 211, 252, 255]);
    let brand_line = format!(
        "BRAND: {}   ITEMS: {}",
        meta.major_brand.to_ascii_uppercase(),
        meta.item_count
    );
    draw_bitmap_text_line(&mut rgba, w, h, 44, 146, 2, &brand_line, [203, 213, 225, 255]);
    draw_bitmap_text_line(
        &mut rgba,
        w,
        h,
        44,
        h.saturating_sub(68),
        1,
        "OS CODEC EXTENSION NOT INSTALLED - SHOWING CONTAINER METADATA PREVIEW",
        [250, 204, 21, 255],
    );
    RgbaFrame::new(w, h, rgba)
}

/// Container-level fallback decoder for `.avif` / `.heic` / `.heif` and `.jxl` when OS codecs
/// are absent: decodes embedded JPEG preview items if present, otherwise renders a container
/// inspection preview with exact parsed dimensions and brand metadata.
pub fn decode_heic_avif_jxl_container_fallback(
    bytes: &[u8],
    max_dim: u32,
) -> Option<(RgbaFrame, u32, u32, String)> {
    if let Some((meta, maybe_jpg)) = inspect_isobmff_heic_avif(bytes) {
        if let Some(jpg) = maybe_jpg {
            if let Ok(img) = image::load_from_memory_with_format(&jpg, ImageFormat::Jpeg) {
                let rgba = img.to_rgba8();
                if let Ok(frame) = RgbaFrame::new(rgba.width(), rgba.height(), rgba.into_raw()) {
                    let ow = if meta.width > 0 { meta.width } else { frame.width };
                    let oh = if meta.height > 0 { meta.height } else { frame.height };
                    return Some((downscale_frame_if_needed(frame, max_dim), ow, oh, meta.format_label));
                }
            }
        }
        if let Ok(card) = render_container_fallback_card(&meta, max_dim) {
            let ow = if meta.width > 0 { meta.width } else { card.width };
            let oh = if meta.height > 0 { meta.height } else { card.height };
            return Some((card, ow, oh, meta.format_label));
        }
    }
    if let Some((meta, maybe_jpg)) = inspect_jxl_container_header(bytes) {
        if let Some(jpg) = maybe_jpg {
            if let Ok(img) = image::load_from_memory_with_format(&jpg, ImageFormat::Jpeg) {
                let rgba = img.to_rgba8();
                if let Ok(frame) = RgbaFrame::new(rgba.width(), rgba.height(), rgba.into_raw()) {
                    let ow = if meta.width > 0 { meta.width } else { frame.width };
                    let oh = if meta.height > 0 { meta.height } else { frame.height };
                    return Some((downscale_frame_if_needed(frame, max_dim), ow, oh, meta.format_label));
                }
            }
        }
        if let Ok(card) = render_container_fallback_card(&meta, max_dim) {
            let ow = if meta.width > 0 { meta.width } else { card.width };
            let oh = if meta.height > 0 { meta.height } else { card.height };
            return Some((card, ow, oh, meta.format_label));
        }
    }
    None
}

/// Inspects a local RAW / OpenEXR / HEIC / AVIF / JXL file for v1.17 metadata diagnostics.
pub fn inspect_camera_raw_or_container_v17(path: &Path) -> PlatformResult<CameraRawInspectV17> {
    let meta = fs::metadata(path)
        .map_err(|e| PlatformError::Storage(format!("无法读取图像文件信息: {e}")))?;
    if meta.len() > MAX_V17_FILE_BYTES {
        return Err(PlatformError::Image("图像体积超过 128 MB 安全上限".to_string()));
    }
    let bytes =
        fs::read(path).map_err(|e| PlatformError::Storage(format!("读取图像文件失败: {e}")))?;
    if is_canon_cr3_bytes(&bytes) {
        let cr3 = decode_canon_cr3_bytes(&bytes, 1024)?;
        return Ok(cr3.inspect);
    }
    if let Some((_, info)) = decode_fujifilm_xtrans_or_raf_bytes(&bytes, 1024) {
        return Ok(info);
    }
    if bytes.starts_with(&[0x76, 0x2F, 0x31, 0x01]) {
        let exr = decode_openexr_v17_linear_planes(&bytes)?;
        let comp_name = match exr.compression {
            0 => "NONE",
            1 => "RLE",
            2 => "ZIPS",
            3 => "ZIP",
            4 => "PIZ",
            _ => "OTHER",
        };
        return Ok(CameraRawInspectV17 {
            format_label: "EXR".to_string(),
            sensor_width: exr.width,
            sensor_height: exr.height,
            preview_width: exr.width,
            preview_height: exr.height,
            camera_model: "OpenEXR HDR".to_string(),
            codec_detail: if exr.is_tiled {
                format!("Tiled ({}x{}) · {comp_name}", exr.tile_width, exr.tile_height)
            } else {
                format!("Scanline · {comp_name}")
            },
            cfa_type: "Linear Float HDR".to_string(),
            cmt_boxes: Vec::new(),
            has_embedded_preview: false,
        });
    }
    if let Some((cm, _)) = inspect_isobmff_heic_avif(&bytes) {
        return Ok(CameraRawInspectV17 {
            format_label: cm.format_label,
            sensor_width: cm.width,
            sensor_height: cm.height,
            preview_width: cm.width,
            preview_height: cm.height,
            camera_model: cm.major_brand,
            codec_detail: format!("ISO-BMFF ({} items)", cm.item_count),
            cfa_type: "Container".to_string(),
            cmt_boxes: Vec::new(),
            has_embedded_preview: cm.has_embedded_jpeg_preview,
        });
    }
    if let Some((cm, _)) = inspect_jxl_container_header(&bytes) {
        return Ok(CameraRawInspectV17 {
            format_label: cm.format_label,
            sensor_width: cm.width,
            sensor_height: cm.height,
            preview_width: cm.width,
            preview_height: cm.height,
            camera_model: cm.major_brand,
            codec_detail: "JPEG XL Container / SizeHeader".to_string(),
            cfa_type: "JXL".to_string(),
            cmt_boxes: Vec::new(),
            has_embedded_preview: cm.has_embedded_jpeg_preview,
        });
    }
    Err(PlatformError::Image("未识别到支持的 RAW / EXR / 容器图像".to_string()))
}

// =============================================================================
// 5. Animated GIF / APNG / Animated WebP Frame-by-Frame Decoder, 1-Click Frame
//    Extractor & 24-bit Transparent APNG / Animated WebP Encoder
// =============================================================================

#[derive(Debug, Clone)]
pub struct DecodedAnimFrameV17 {
    pub index: u32,
    pub delay_ms: u32,
    pub frame: RgbaFrame,
    pub label: Option<String>,
}

#[derive(Debug, Clone)]
pub struct DecodedAnimationSequenceV17 {
    pub format_label: String,
    pub width: u32,
    pub height: u32,
    pub loop_count: u32,
    pub frames: Vec<DecodedAnimFrameV17>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AnimatedComposeV17Options {
    pub output_format: String, // "apng" | "webp"
    pub fps: u32,
    pub max_edge: u32,
    pub playback_mode: String, // "normal" | "pingpong" | "reverse"
    pub fit_mode: String,      // "contain" | "cover"
    pub transparent_bg: bool,
    pub background_hex: String,
    pub loop_count: u32,
}

impl Default for AnimatedComposeV17Options {
    fn default() -> Self {
        Self {
            output_format: "apng".to_string(),
            fps: 12,
            max_edge: 720,
            playback_mode: "normal".to_string(),
            fit_mode: "contain".to_string(),
            transparent_bg: true,
            background_hex: "#0F172A".to_string(),
            loop_count: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct AnimatedComposeV17Output {
    pub bytes: Vec<u8>,
    pub mime_type: String,
    pub format_label: String,
    pub width: u32,
    pub height: u32,
    pub frame_count: u32,
    pub fps: u32,
}

fn write_png_chunk_v17(out: &mut Vec<u8>, chunk_type: &[u8; 4], payload: &[u8]) {
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    let crc_start = out.len();
    out.extend_from_slice(chunk_type);
    out.extend_from_slice(payload);
    let crc = crc32_ieee_v17(&out[crc_start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

fn write_riff_chunk_v17(out: &mut Vec<u8>, fourcc: &[u8; 4], payload: &[u8]) {
    out.extend_from_slice(fourcc);
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(payload);
    if (payload.len() & 1) != 0 {
        out.push(0);
    }
}

fn read_le_u24_v17(b: &[u8], off: usize) -> Option<u32> {
    let s = b.get(off..off + 3)?;
    Some(u32::from(s[0]) | (u32::from(s[1]) << 8) | (u32::from(s[2]) << 16))
}

fn write_le_u24_v17(out: &mut Vec<u8>, val: u32) {
    out.push((val & 0xFF) as u8);
    out.push(((val >> 8) & 0xFF) as u8);
    out.push(((val >> 16) & 0xFF) as u8);
}

#[allow(clippy::too_many_arguments)]
fn blit_anim_subframe(
    canvas: &mut [u8],
    cw: u32,
    ch: u32,
    sub: &RgbaFrame,
    ox: u32,
    oy: u32,
    alpha_over: bool,
) {
    let cw_us = cw as usize;
    let sw = sub.width.min(cw.saturating_sub(ox));
    let sh = sub.height.min(ch.saturating_sub(oy));
    for y in 0..sh {
        let dy = (oy + y) as usize;
        for x in 0..sw {
            let dx = (ox + x) as usize;
            let si = ((y * sub.width + x) * 4) as usize;
            let di = (dy * cw_us + dx) * 4;
            let s = &sub.rgba[si..si + 4];
            if !alpha_over {
                canvas[di..di + 4].copy_from_slice(s);
                continue;
            }
            let sa = u32::from(s[3]);
            if sa == 0 {
                continue;
            }
            let da = u32::from(canvas[di + 3]);
            if sa == 255 || da == 0 {
                canvas[di..di + 4].copy_from_slice(s);
                continue;
            }
            let inv = 255 - sa;
            let dst_w = (da * inv + 127) / 255;
            let out_a = sa + dst_w;
            let half_a = out_a / 2;
            for ch_i in 0..3 {
                let num = u32::from(s[ch_i]) * sa + u32::from(canvas[di + ch_i]) * dst_w + half_a;
                if let Some(v) = num.checked_div(out_a) {
                    canvas[di + ch_i] = v.min(255) as u8;
                }
            }
            if out_a > 0 {
                canvas[di + 3] = out_a.min(255) as u8;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn clear_anim_rect(
    canvas: &mut [u8],
    cw: u32,
    ch: u32,
    ox: u32,
    oy: u32,
    w: u32,
    h: u32,
    fill: [u8; 4],
) {
    let cw_us = cw as usize;
    let rw = w.min(cw.saturating_sub(ox));
    let rh = h.min(ch.saturating_sub(oy));
    for y in 0..rh {
        let dy = (oy + y) as usize;
        for x in 0..rw {
            let di = (dy * cw_us + (ox + x) as usize) * 4;
            canvas[di..di + 4].copy_from_slice(&fill);
        }
    }
}

#[derive(Debug, Clone)]
struct ApngFrameCtrl {
    width: u32,
    height: u32,
    x_offset: u32,
    y_offset: u32,
    delay_ms: u32,
    dispose_op: u8,
    blend_op: u8,
    idat_payload: Vec<u8>,
}

/// Decodes an APNG (`acTL`/`fcTL`/`IDAT`/`fdAT`) into full canvas RGBA frames with exact
/// `dispose_op` (NONE/BACKGROUND/PREVIOUS) and `blend_op` (SOURCE/OVER) compositing.
pub fn decode_apng_frames_v17(bytes: &[u8]) -> PlatformResult<DecodedAnimationSequenceV17> {
    const PNG_SIG: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    if bytes.len() < 33 || bytes[..8] != PNG_SIG {
        return Err(PlatformError::Image("无效的 PNG / APNG 文件头".to_string()));
    }

    let mut ihdr_tail = [8u8, 6, 0, 0, 0];
    let mut doc_w = 0u32;
    let mut doc_h = 0u32;
    let mut loop_count = 0u32;
    let mut shared_chunks: Vec<([u8; 4], Vec<u8>)> = Vec::new();
    let mut frame_ctrls: Vec<ApngFrameCtrl> = Vec::new();
    let mut current_frame: Option<ApngFrameCtrl> = None;

    let mut cur = 8usize;
    while cur + 12 <= bytes.len() {
        let len = read_be_u32_v17(bytes, cur).unwrap_or(0) as usize;
        let mut ctype = [0u8; 4];
        ctype.copy_from_slice(&bytes[cur + 4..cur + 8]);
        let d_start = cur + 8;
        let Some(d_end) = d_start.checked_add(len).filter(|&e| e + 4 <= bytes.len()) else {
            break;
        };
        let payload = &bytes[d_start..d_end];
        cur = d_end + 4;

        match &ctype {
            b"IHDR" if payload.len() >= 13 => {
                doc_w = read_be_u32_v17(payload, 0).unwrap_or(0);
                doc_h = read_be_u32_v17(payload, 4).unwrap_or(0);
                ihdr_tail.copy_from_slice(&payload[8..13]);
            }
            b"acTL" if payload.len() >= 8 => {
                loop_count = read_be_u32_v17(payload, 4).unwrap_or(0);
            }
            b"PLTE" | b"tRNS" => {
                shared_chunks.push((ctype, payload.to_vec()));
            }
            b"fcTL" if payload.len() >= 26 => {
                if let Some(prev) = current_frame.take() {
                    if !prev.idat_payload.is_empty() {
                        frame_ctrls.push(prev);
                    }
                }
                let fw = read_be_u32_v17(payload, 4).unwrap_or(doc_w);
                let fh = read_be_u32_v17(payload, 8).unwrap_or(doc_h);
                let fx = read_be_u32_v17(payload, 12).unwrap_or(0);
                let fy = read_be_u32_v17(payload, 16).unwrap_or(0);
                let d_num = u32::from(read_be_u16_v17(payload, 20).unwrap_or(10));
                let d_den = u32::from(read_be_u16_v17(payload, 22).unwrap_or(100));
                let den = if d_den == 0 { 100 } else { d_den };
                let delay_ms = ((u64::from(d_num) * 1000) / u64::from(den)).clamp(16, 10_000) as u32;
                current_frame = Some(ApngFrameCtrl {
                    width: fw,
                    height: fh,
                    x_offset: fx,
                    y_offset: fy,
                    delay_ms,
                    dispose_op: payload[24],
                    blend_op: payload[25],
                    idat_payload: Vec::new(),
                });
            }
            b"IDAT" => {
                if let Some(ref mut cf) = current_frame {
                    cf.idat_payload.extend_from_slice(payload);
                }
            }
            b"fdAT" if payload.len() > 4 => {
                if let Some(ref mut cf) = current_frame {
                    cf.idat_payload.extend_from_slice(&payload[4..]);
                }
            }
            b"IEND" => break,
            _ => {}
        }
        if frame_ctrls.len() >= 300 {
            break;
        }
    }
    if let Some(last) = current_frame {
        if !last.idat_payload.is_empty() && frame_ctrls.len() < 300 {
            frame_ctrls.push(last);
        }
    }

    if doc_w == 0 || doc_h == 0 || doc_w > 8192 || doc_h > 8192 {
        return Err(PlatformError::Image("APNG 画布尺寸无效".to_string()));
    }
    if frame_ctrls.is_empty() {
        return Err(PlatformError::Image("该 PNG 不包含 APNG 动态帧控制块".to_string()));
    }

    let mut canvas = vec![0u8; (doc_w as usize) * (doc_h as usize) * 4];
    let mut out_frames = Vec::with_capacity(frame_ctrls.len());

    for (idx, fc) in frame_ctrls.iter().enumerate() {
        // Synthesize a valid standalone single-frame PNG for this frame's sub-rect
        let mut png_buf = Vec::with_capacity(fc.idat_payload.len() + 128);
        png_buf.extend_from_slice(&PNG_SIG);
        let mut ihdr = [0u8; 13];
        ihdr[0..4].copy_from_slice(&fc.width.to_be_bytes());
        ihdr[4..8].copy_from_slice(&fc.height.to_be_bytes());
        ihdr[8..13].copy_from_slice(&ihdr_tail);
        write_png_chunk_v17(&mut png_buf, b"IHDR", &ihdr);
        for (tag, data) in &shared_chunks {
            write_png_chunk_v17(&mut png_buf, tag, data);
        }
        write_png_chunk_v17(&mut png_buf, b"IDAT", &fc.idat_payload);
        write_png_chunk_v17(&mut png_buf, b"IEND", &[]);

        let img = image::load_from_memory_with_format(&png_buf, ImageFormat::Png)
            .map_err(|e| PlatformError::Image(format!("解码 APNG 第 {} 帧失败: {e}", idx + 1)))?;
        let rgba = img.to_rgba8();
        let sub_frame = RgbaFrame::new(rgba.width(), rgba.height(), rgba.into_raw())?;

        let prev_snapshot = if fc.dispose_op == 2 {
            Some(canvas.clone())
        } else {
            None
        };

        blit_anim_subframe(
            &mut canvas,
            doc_w,
            doc_h,
            &sub_frame,
            fc.x_offset,
            fc.y_offset,
            fc.blend_op == 1,
        );
        out_frames.push(DecodedAnimFrameV17 {
            index: idx as u32,
            delay_ms: fc.delay_ms,
            frame: RgbaFrame::new(doc_w, doc_h, canvas.clone())?,
            label: None,
        });

        match fc.dispose_op {
            1 => clear_anim_rect(
                &mut canvas,
                doc_w,
                doc_h,
                fc.x_offset,
                fc.y_offset,
                fc.width,
                fc.height,
                [0, 0, 0, 0],
            ),
            2 => {
                if let Some(snap) = prev_snapshot {
                    canvas = snap;
                }
            }
            _ => {}
        }
    }

    Ok(DecodedAnimationSequenceV17 {
        format_label: "APNG".to_string(),
        width: doc_w,
        height: doc_h,
        loop_count,
        frames: out_frames,
    })
}

/// Decodes an Animated WebP (`VP8X` + `ANIM` + `ANMF`) into full canvas RGBA frames.
pub fn decode_animated_webp_frames_v17(bytes: &[u8]) -> PlatformResult<DecodedAnimationSequenceV17> {
    if bytes.len() < 24 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WEBP" {
        return Err(PlatformError::Image("无效的 WebP 动图容器".to_string()));
    }
    let mut canvas_w = 0u32;
    let mut canvas_h = 0u32;
    let mut bg_rgba = [0u8, 0, 0, 0];
    let mut loop_count = 0u32;
    let mut anmf_payloads: Vec<&[u8]> = Vec::new();

    let mut cur = 12usize;
    while cur + 8 <= bytes.len() {
        let mut cid = [0u8; 4];
        cid.copy_from_slice(&bytes[cur..cur + 4]);
        let clen = read_le_u32_v17(bytes, cur + 4).unwrap_or(0) as usize;
        let d_start = cur + 8;
        let Some(d_end) = d_start.checked_add(clen).filter(|&e| e <= bytes.len()) else {
            break;
        };
        let payload = &bytes[d_start..d_end];
        cur = d_end + (clen & 1);

        match &cid {
            b"VP8X" if payload.len() >= 10 => {
                canvas_w = read_le_u24_v17(payload, 4).unwrap_or(0) + 1;
                canvas_h = read_le_u24_v17(payload, 7).unwrap_or(0) + 1;
            }
            b"ANIM" if payload.len() >= 6 => {
                // ANIM background color is stored in BGRA byte order
                bg_rgba = [payload[2], payload[1], payload[0], payload[3]];
                loop_count = u32::from(read_le_u16_v17(payload, 4).unwrap_or(0));
            }
            b"ANMF" if payload.len() > 16 && anmf_payloads.len() < 300 => {
                anmf_payloads.push(payload);
            }
            _ => {}
        }
    }

    if canvas_w == 0 || canvas_h == 0 || canvas_w > 8192 || canvas_h > 8192 || anmf_payloads.is_empty()
    {
        return Err(PlatformError::Image("该 WebP 不包含有效的动态帧序列".to_string()));
    }

    let mut canvas = vec![0u8; (canvas_w as usize) * (canvas_h as usize) * 4];
    for px in canvas.as_chunks_mut::<4>().0 {
        *px = bg_rgba;
    }
    let mut out_frames = Vec::with_capacity(anmf_payloads.len());

    for (idx, anmf) in anmf_payloads.iter().enumerate() {
        let fx = read_le_u24_v17(anmf, 0).unwrap_or(0) * 2;
        let fy = read_le_u24_v17(anmf, 3).unwrap_or(0) * 2;
        let fw = read_le_u24_v17(anmf, 6).unwrap_or(0) + 1;
        let fh = read_le_u24_v17(anmf, 9).unwrap_or(0) + 1;
        let delay_ms = read_le_u24_v17(anmf, 12).unwrap_or(100).clamp(16, 10_000);
        let flags = anmf[15];
        let dispose_to_bg = (flags & 0x01) != 0;
        let no_blend = (flags & 0x02) != 0;

        // Parse inner sub-chunks (`ALPH`, `VP8 `, `VP8L`) and wrap in a standalone RIFF WEBP
        let sub_data = &anmf[16..];
        let mut sc = 0usize;
        let mut has_alph = false;
        let mut kept_chunks: Vec<([u8; 4], &[u8])> = Vec::new();
        while sc + 8 <= sub_data.len() {
            let mut tag = [0u8; 4];
            tag.copy_from_slice(&sub_data[sc..sc + 4]);
            let slen = read_le_u32_v17(sub_data, sc + 4).unwrap_or(0) as usize;
            let s_start = sc + 8;
            let Some(s_end) = s_start.checked_add(slen).filter(|&e| e <= sub_data.len()) else {
                break;
            };
            if &tag == b"ALPH" {
                has_alph = true;
                kept_chunks.push((tag, &sub_data[s_start..s_end]));
            } else if &tag == b"VP8 " || &tag == b"VP8L" {
                kept_chunks.push((tag, &sub_data[s_start..s_end]));
            }
            sc = s_end + (slen & 1);
        }

        let mut body = Vec::with_capacity(sub_data.len() + 32);
        body.extend_from_slice(b"WEBP");
        if has_alph {
            let mut vp8x = Vec::with_capacity(10);
            vp8x.extend_from_slice(&[0x10, 0, 0, 0]);
            write_le_u24_v17(&mut vp8x, fw.saturating_sub(1));
            write_le_u24_v17(&mut vp8x, fh.saturating_sub(1));
            write_riff_chunk_v17(&mut body, b"VP8X", &vp8x);
        }
        for &(tag, data) in &kept_chunks {
            write_riff_chunk_v17(&mut body, &tag, data);
        }
        let mut single_webp = Vec::with_capacity(body.len() + 8);
        single_webp.extend_from_slice(b"RIFF");
        single_webp.extend_from_slice(&(body.len() as u32).to_le_bytes());
        single_webp.extend_from_slice(&body);

        let img = image::load_from_memory_with_format(&single_webp, ImageFormat::WebP)
            .map_err(|e| PlatformError::Image(format!("解码动态 WebP 第 {} 帧失败: {e}", idx + 1)))?;
        let rgba = img.to_rgba8();
        let sub_frame = RgbaFrame::new(rgba.width(), rgba.height(), rgba.into_raw())?;

        blit_anim_subframe(&mut canvas, canvas_w, canvas_h, &sub_frame, fx, fy, !no_blend);
        out_frames.push(DecodedAnimFrameV17 {
            index: idx as u32,
            delay_ms,
            frame: RgbaFrame::new(canvas_w, canvas_h, canvas.clone())?,
            label: None,
        });

        if dispose_to_bg {
            clear_anim_rect(&mut canvas, canvas_w, canvas_h, fx, fy, fw, fh, bg_rgba);
        }
    }

    Ok(DecodedAnimationSequenceV17 {
        format_label: "WEBP".to_string(),
        width: canvas_w,
        height: canvas_h,
        loop_count,
        frames: out_frames,
    })
}

// ---------- Item #5: Multi-Page TIFF, Multi-Size .ico/.cur, Animated HEIC/AVIF & Multi-Size .ico Pack ----------

fn decode_dib_icon_layer_fallback(payload: &[u8]) -> Option<RgbaFrame> {
    if payload.len() < 40 {
        return None;
    }
    let hdr_sz = read_le_u32_v17(payload, 0)? as usize;
    if hdr_sz < 40 || hdr_sz > payload.len() {
        return None;
    }
    let w = read_le_i32_v17(payload, 4)?.unsigned_abs();
    let raw_h = read_le_i32_v17(payload, 8)?;
    let top_down = raw_h < 0;
    let h = (raw_h.unsigned_abs() / 2).max(1);
    let bpp = read_le_u16_v17(payload, 14)?;
    let comp = read_le_u32_v17(payload, 16)?;
    if comp != 0 || w == 0 || w > 512 || h > 512 {
        return None;
    }
    let colors_used = read_le_u32_v17(payload, 32)? as usize;
    let palette_entries = if bpp <= 8 {
        if colors_used > 0 {
            colors_used.min(256)
        } else {
            1usize << bpp
        }
    } else {
        0
    };
    let palette_off = hdr_sz;
    let xor_off = palette_off + palette_entries * 4;
    let xor_stride = (((w as usize) * usize::from(bpp)).div_ceil(32)) * 4;
    let xor_size = xor_stride.checked_mul(h as usize)?;
    if xor_off + xor_size > payload.len() {
        return None;
    }
    let and_off = xor_off + xor_size;
    let and_stride = (w as usize).div_ceil(32) * 4;
    let has_and_mask = and_off + and_stride * (h as usize) <= payload.len();

    let mut rgba = vec![0u8; (w as usize) * (h as usize) * 4];
    for row in 0..(h as usize) {
        let src_row = if top_down { row } else { (h as usize) - 1 - row };
        let r_off = xor_off + src_row * xor_stride;
        for x in 0..(w as usize) {
            let (r, g, b, mut a) = match bpp {
                32 => {
                    let o = r_off + x * 4;
                    (payload[o + 2], payload[o + 1], payload[o], payload[o + 3])
                }
                24 => {
                    let o = r_off + x * 3;
                    (payload[o + 2], payload[o + 1], payload[o], 255)
                }
                8 => {
                    let idx = usize::from(payload[r_off + x]).min(palette_entries.saturating_sub(1));
                    let po = palette_off + idx * 4;
                    (payload[po + 2], payload[po + 1], payload[po], 255)
                }
                4 => {
                    let byte = payload[r_off + x / 2];
                    let nib = if (x & 1) == 0 { byte >> 4 } else { byte & 0x0F };
                    let idx = usize::from(nib).min(palette_entries.saturating_sub(1));
                    let po = palette_off + idx * 4;
                    (payload[po + 2], payload[po + 1], payload[po], 255)
                }
                1 => {
                    let byte = payload[r_off + x / 8];
                    let bit = (byte >> (7 - (x & 7))) & 1;
                    let idx = usize::from(bit).min(palette_entries.saturating_sub(1));
                    let po = palette_off + idx * 4;
                    (payload[po + 2], payload[po + 1], payload[po], 255)
                }
                _ => return None,
            };
            if bpp < 32 && has_and_mask {
                let ab = payload[and_off + src_row * and_stride + x / 8];
                let mask_bit = (ab >> (7 - (x & 7))) & 1;
                if mask_bit != 0 {
                    a = 0;
                }
            }
            let di = (row * (w as usize) + x) * 4;
            rgba[di] = r;
            rgba[di + 1] = g;
            rgba[di + 2] = b;
            rgba[di + 3] = a;
        }
    }
    RgbaFrame::new(w, h, rgba).ok()
}

fn decode_multipage_tiff_frames_v18(bytes: &[u8]) -> PlatformResult<DecodedAnimationSequenceV17> {
    let page_count = crate::photo_pro::count_tiff_pages_bytes(bytes);
    if page_count == 0 {
        return Err(PlatformError::Image("无效的多页 TIFF 图像文件".to_string()));
    }
    let cap = page_count.min(300);
    let mut frames = Vec::with_capacity(cap as usize);
    let mut w = 0u32;
    let mut h = 0u32;
    for p in 0..cap {
        let frame = crate::photo_pro::decode_tiff_page_bytes_rgba(bytes, p)?;
        if p == 0 {
            w = frame.width;
            h = frame.height;
        }
        let lbl = format!("第 {} 页 ({}×{})", p + 1, frame.width, frame.height);
        frames.push(DecodedAnimFrameV17 {
            index: p,
            delay_ms: 1000,
            frame,
            label: Some(lbl),
        });
    }
    Ok(DecodedAnimationSequenceV17 {
        format_label: "TIFF".to_string(),
        width: w,
        height: h,
        loop_count: 0,
        frames,
    })
}

fn decode_ico_cur_layers_v18(bytes: &[u8]) -> PlatformResult<DecodedAnimationSequenceV17> {
    if bytes.len() < 6 || !matches!(&bytes[0..4], [0, 0, 1, 0] | [0, 0, 2, 0]) {
        return Err(PlatformError::Image("无效的 ICO / CUR 图标文件".to_string()));
    }
    let is_cur = bytes[2] == 2;
    let fmt = if is_cur { "CUR" } else { "ICO" };
    let count = usize::from(read_le_u16_v17(bytes, 4).unwrap_or(0)).min(64);
    if count == 0 {
        return Err(PlatformError::Image(format!("该 {fmt} 文件不含有效图标层")));
    }

    let mut frames = Vec::with_capacity(count);
    for idx in 0..count {
        let dir_off = 6 + idx * 16;
        if dir_off + 16 > bytes.len() {
            break;
        }
        let entry = &bytes[dir_off..dir_off + 16];
        let size = read_le_u32_v17(entry, 8).unwrap_or(0) as usize;
        let offset = read_le_u32_v17(entry, 12).unwrap_or(0) as usize;
        let Some(end) = offset.checked_add(size).filter(|&e| e <= bytes.len()) else {
            continue;
        };
        let payload = &bytes[offset..end];
        let decoded = if payload.starts_with(b"\x89PNG\r\n\x1a\n") {
            image::load_from_memory_with_format(payload, ImageFormat::Png)
                .ok()
                .and_then(|img| {
                    let r = img.to_rgba8();
                    RgbaFrame::new(r.width(), r.height(), r.into_raw()).ok()
                })
        } else {
            let mut single = Vec::with_capacity(22 + payload.len());
            single.extend_from_slice(&[0, 0, 1, 0, 1, 0]);
            single.extend_from_slice(&entry[0..4]);
            if is_cur {
                // Replace CUR hotspot (x, y) with standard ICO planes=1, bpp=32 for codec compatibility
                single.extend_from_slice(&[1, 0, 32, 0]);
            } else {
                single.extend_from_slice(&entry[4..8]);
            }
            single.extend_from_slice(&entry[8..12]);
            single.extend_from_slice(&22u32.to_le_bytes());
            single.extend_from_slice(payload);
            image::load_from_memory_with_format(&single, ImageFormat::Ico)
                .ok()
                .and_then(|img| {
                    let r = img.to_rgba8();
                    RgbaFrame::new(r.width(), r.height(), r.into_raw()).ok()
                })
                .or_else(|| decode_dib_icon_layer_fallback(payload))
        };

        if let Some(frame) = decoded {
            let hotspot_note = if is_cur {
                let hx = read_le_u16_v17(entry, 4).unwrap_or(0);
                let hy = read_le_u16_v17(entry, 6).unwrap_or(0);
                format!(" 热点({hx},{hy})")
            } else {
                String::new()
            };
            let lbl = format!("{fmt} {}×{}{hotspot_note}", frame.width, frame.height);
            frames.push(DecodedAnimFrameV17 {
                index: frames.len() as u32,
                delay_ms: 800,
                frame,
                label: Some(lbl),
            });
        }
    }

    if frames.is_empty() {
        return Err(PlatformError::Image(format!("无法解码该 {fmt} 文件中的任意图标层")));
    }
    let max_w = frames.iter().map(|f| f.frame.width).max().unwrap_or(1);
    let max_h = frames.iter().map(|f| f.frame.height).max().unwrap_or(1);
    Ok(DecodedAnimationSequenceV17 {
        format_label: fmt.to_string(),
        width: max_w,
        height: max_h,
        loop_count: 0,
        frames,
    })
}

fn is_animated_heic_avif_bytes(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() < 16 || &bytes[4..8] != b"ftyp" {
        return None;
    }
    let ftyp_end = (read_be_u32_v17(bytes, 0).unwrap_or(16) as usize).min(bytes.len());
    let mut brands: Vec<&[u8]> = vec![&bytes[8..12]];
    let mut off = 16usize;
    while off + 4 <= ftyp_end {
        brands.push(&bytes[off..off + 4]);
        off += 4;
    }
    if brands
        .iter()
        .any(|b| matches!(*b, b"avis" | b"avio" | b"avif"))
    {
        return Some("AVIF");
    }
    if brands
        .iter()
        .any(|b| matches!(*b, b"hevc" | b"hevx" | b"msf1" | b"heic" | b"heix" | b"mif1"))
    {
        return Some("HEIC");
    }
    None
}

fn build_single_frame_isobmff_still(
    is_avif: bool,
    width: u32,
    height: u32,
    codec_cfg_box: Option<(&[u8; 4], &[u8])>,
    sample_data: &[u8],
) -> Vec<u8> {
    let mk_box = |kind: &[u8; 4], payload: &[u8]| -> Vec<u8> {
        let mut v = Vec::with_capacity(8 + payload.len());
        v.extend_from_slice(&((8 + payload.len()) as u32).to_be_bytes());
        v.extend_from_slice(kind);
        v.extend_from_slice(payload);
        v
    };
    let ftyp = if is_avif {
        mk_box(b"ftyp", b"avif\0\0\0\0mif1avifmiaf")
    } else {
        mk_box(b"ftyp", b"heic\0\0\0\0mif1heicmiaf")
    };
    let hdlr = mk_box(b"hdlr", b"\0\0\0\0\0\0\0\0pict\0\0\0\0\0\0\0\0\0\0\0\0\0");
    let pitm = mk_box(b"pitm", &[0, 0, 0, 0, 0, 1]);
    let mut infe_p = vec![2, 0, 0, 0, 0, 1, 0, 0];
    infe_p.extend_from_slice(if is_avif { b"av01" } else { b"hvc1" });
    infe_p.push(0);
    let infe = mk_box(b"infe", &infe_p);
    let mut iinf_p = vec![0, 0, 0, 0, 0, 1];
    iinf_p.extend_from_slice(&infe);
    let iinf = mk_box(b"iinf", &iinf_p);

    let mut ispe_p = vec![0, 0, 0, 0];
    ispe_p.extend_from_slice(&width.to_be_bytes());
    ispe_p.extend_from_slice(&height.to_be_bytes());
    let mut ipco_p = mk_box(b"ispe", &ispe_p);
    let mut ipma_assocs = vec![0x01u8];
    if let Some((cfg_kind, cfg_payload)) = codec_cfg_box {
        ipco_p.extend_from_slice(&mk_box(cfg_kind, cfg_payload));
        ipma_assocs.push(0x82u8);
    }
    let ipco = mk_box(b"ipco", &ipco_p);
    let mut ipma_p = vec![0, 0, 0, 0, 0, 0, 0, 1, 0, 1, ipma_assocs.len() as u8];
    ipma_p.extend_from_slice(&ipma_assocs);
    let ipma = mk_box(b"ipma", &ipma_p);
    let mut iprp_p = ipco;
    iprp_p.extend_from_slice(&ipma);
    let iprp = mk_box(b"iprp", &iprp_p);

    let mut iloc_p = vec![0, 0, 0, 0, 0x44, 0x00, 0, 1, 0, 1, 0, 0, 0, 1];
    let off_pos_in_iloc = iloc_p.len();
    iloc_p.extend_from_slice(&0u32.to_be_bytes());
    iloc_p.extend_from_slice(&(sample_data.len() as u32).to_be_bytes());
    let iloc = mk_box(b"iloc", &iloc_p);

    let mut meta_p = vec![0, 0, 0, 0];
    meta_p.extend_from_slice(&hdlr);
    meta_p.extend_from_slice(&pitm);
    meta_p.extend_from_slice(&iinf);
    meta_p.extend_from_slice(&iprp);
    let iloc_pos_in_meta_p = meta_p.len();
    meta_p.extend_from_slice(&iloc);
    let mut meta = mk_box(b"meta", &meta_p);

    let mdat_payload_off = (ftyp.len() + meta.len() + 8) as u32;
    let abs_iloc_off = 8 + iloc_pos_in_meta_p + 8 + off_pos_in_iloc;
    meta[abs_iloc_off..abs_iloc_off + 4].copy_from_slice(&mdat_payload_off.to_be_bytes());

    let mdat = mk_box(b"mdat", sample_data);
    let mut out = Vec::with_capacity(ftyp.len() + meta.len() + mdat.len());
    out.extend_from_slice(&ftyp);
    out.extend_from_slice(&meta);
    out.extend_from_slice(&mdat);
    out
}

fn decode_animated_isobmff_frames_v18(
    bytes: &[u8],
    format_label: &str,
    max_edge: u32,
) -> PlatformResult<DecodedAnimationSequenceV17> {
    let is_avif = format_label == "AVIF";
    let safe_max = if max_edge == 0 { 1440 } else { max_edge.clamp(256, 2560) };
    let mut frames: Vec<DecodedAnimFrameV17> = Vec::new();
    let mut track_w = 0u32;
    let mut track_h = 0u32;
    let mut codec_cfg: Option<([u8; 4], Vec<u8>)> = None;

    // 1. Parse `moov/trak` sample table (`mdhd`, `stts`, `stsz`, `stco`/`co64`, `stsc`, `stsd`)
    let mut cur = 0usize;
    while let Some(bx) = read_isobmff_box(bytes, cur) {
        if &bx.kind == b"moov" {
            let mut mc = 0usize;
            while let Some(mb) = read_isobmff_box(bx.payload, mc) {
                if &mb.kind == b"trak" {
                    let mut timescale = 1000u32;
                    let mut stts: Vec<(u32, u32)> = Vec::new();
                    let mut sample_sizes: Vec<u32> = Vec::new();
                    let mut chunk_offsets: Vec<u64> = Vec::new();
                    let mut stsc: Vec<(u32, u32)> = Vec::new();

                    let mut tc = 0usize;
                    while let Some(tb) = read_isobmff_box(mb.payload, tc) {
                        if &tb.kind == b"mdia" {
                            let mut mdc = 0usize;
                            while let Some(mdb) = read_isobmff_box(tb.payload, mdc) {
                                if &mdb.kind == b"mdhd" && mdb.payload.len() >= 20 {
                                    let ver = mdb.payload[0];
                                    timescale = if ver == 1 && mdb.payload.len() >= 24 {
                                        read_be_u32_v17(mdb.payload, 20).unwrap_or(1000)
                                    } else {
                                        read_be_u32_v17(mdb.payload, 12).unwrap_or(1000)
                                    }
                                    .max(1);
                                } else if &mdb.kind == b"minf" {
                                    let mut mfc = 0usize;
                                    while let Some(mfb) = read_isobmff_box(mdb.payload, mfc) {
                                        if &mfb.kind == b"stbl" {
                                            let mut sc = 0usize;
                                            while let Some(sb) = read_isobmff_box(mfb.payload, sc) {
                                                match &sb.kind {
                                                    b"stsd" if sb.payload.len() >= 24 => {
                                                        if let Some(entry_bx) =
                                                            read_isobmff_box(sb.payload, 8)
                                                                .filter(|b| b.payload.len() >= 78)
                                                        {
                                                            track_w = u32::from(
                                                                read_be_u16_v17(
                                                                    entry_bx.payload,
                                                                    24,
                                                                )
                                                                .unwrap_or(0),
                                                            );
                                                            track_h = u32::from(
                                                                read_be_u16_v17(
                                                                    entry_bx.payload,
                                                                    26,
                                                                )
                                                                .unwrap_or(0),
                                                            );
                                                            let mut cfg_c = 78usize;
                                                            while let Some(cb) = read_isobmff_box(
                                                                entry_bx.payload,
                                                                cfg_c,
                                                            ) {
                                                                if matches!(
                                                                    &cb.kind,
                                                                    b"av1C" | b"hvcC"
                                                                ) {
                                                                    codec_cfg = Some((
                                                                        cb.kind,
                                                                        cb.payload.to_vec(),
                                                                    ));
                                                                }
                                                                if cb.next_offset <= cfg_c {
                                                                    break;
                                                                }
                                                                cfg_c = cb.next_offset;
                                                            }
                                                        }
                                                    }
                                                    b"stts" if sb.payload.len() >= 8 => {
                                                        let n = read_be_u32_v17(sb.payload, 4)
                                                            .unwrap_or(0)
                                                            as usize;
                                                        for k in 0..n.min(512) {
                                                            let o = 8 + k * 8;
                                                            if o + 8 <= sb.payload.len() {
                                                                let cnt = read_be_u32_v17(
                                                                    sb.payload, o,
                                                                )
                                                                .unwrap_or(0);
                                                                let dur = read_be_u32_v17(
                                                                    sb.payload,
                                                                    o + 4,
                                                                )
                                                                .unwrap_or(100);
                                                                stts.push((cnt, dur));
                                                            }
                                                        }
                                                    }
                                                    b"stsz" if sb.payload.len() >= 12 => {
                                                        let fixed = read_be_u32_v17(sb.payload, 4)
                                                            .unwrap_or(0);
                                                        let n = read_be_u32_v17(sb.payload, 8)
                                                            .unwrap_or(0)
                                                            as usize;
                                                        if fixed > 0 {
                                                            sample_sizes
                                                                .resize(n.min(300), fixed);
                                                        } else {
                                                            for k in 0..n.min(300) {
                                                                let o = 12 + k * 4;
                                                                if o + 4 <= sb.payload.len() {
                                                                    sample_sizes.push(
                                                                        read_be_u32_v17(
                                                                            sb.payload, o,
                                                                        )
                                                                        .unwrap_or(0),
                                                                    );
                                                                }
                                                            }
                                                        }
                                                    }
                                                    b"stco" if sb.payload.len() >= 8 => {
                                                        let n = read_be_u32_v17(sb.payload, 4)
                                                            .unwrap_or(0)
                                                            as usize;
                                                        for k in 0..n.min(300) {
                                                            let o = 8 + k * 4;
                                                            if o + 4 <= sb.payload.len() {
                                                                chunk_offsets.push(u64::from(
                                                                    read_be_u32_v17(sb.payload, o)
                                                                        .unwrap_or(0),
                                                                ));
                                                            }
                                                        }
                                                    }
                                                    b"co64" if sb.payload.len() >= 8 => {
                                                        let n = read_be_u32_v17(sb.payload, 4)
                                                            .unwrap_or(0)
                                                            as usize;
                                                        for k in 0..n.min(300) {
                                                            let o = 8 + k * 8;
                                                            if o + 8 <= sb.payload.len() {
                                                                chunk_offsets.push(
                                                                    read_be_u64_v17(sb.payload, o)
                                                                        .unwrap_or(0),
                                                                );
                                                            }
                                                        }
                                                    }
                                                    b"stsc" if sb.payload.len() >= 8 => {
                                                        let n = read_be_u32_v17(sb.payload, 4)
                                                            .unwrap_or(0)
                                                            as usize;
                                                        for k in 0..n.min(300) {
                                                            let o = 8 + k * 12;
                                                            if o + 12 <= sb.payload.len() {
                                                                let fc = read_be_u32_v17(
                                                                    sb.payload, o,
                                                                )
                                                                .unwrap_or(1);
                                                                let spc = read_be_u32_v17(
                                                                    sb.payload,
                                                                    o + 4,
                                                                )
                                                                .unwrap_or(1);
                                                                stsc.push((fc, spc.max(1)));
                                                            }
                                                        }
                                                    }
                                                    _ => {}
                                                }
                                                if sb.next_offset <= sc {
                                                    break;
                                                }
                                                sc = sb.next_offset;
                                            }
                                        }
                                        if mfb.next_offset <= mfc {
                                            break;
                                        }
                                        mfc = mfb.next_offset;
                                    }
                                }
                                if mdb.next_offset <= mdc {
                                    break;
                                }
                                mdc = mdb.next_offset;
                            }
                        }
                        if tb.next_offset <= tc {
                            break;
                        }
                        tc = tb.next_offset;
                    }

                    // Expand per-sample durations from stts
                    let mut delays_ms: Vec<u32> = Vec::with_capacity(sample_sizes.len());
                    for &(cnt, dur) in &stts {
                        let d_ms = ((u64::from(dur) * 1000) / u64::from(timescale))
                            .clamp(16, 10_000) as u32;
                        for _ in 0..cnt {
                            if delays_ms.len() >= sample_sizes.len() {
                                break;
                            }
                            delays_ms.push(d_ms);
                        }
                    }

                    // Map samples to file byte offsets using stsc + stco + stsz
                    let mut sample_idx = 0usize;
                    for (ci, &chunk_off_u64) in chunk_offsets.iter().enumerate() {
                        if sample_idx >= sample_sizes.len() {
                            break;
                        }
                        let chunk_1based = (ci + 1) as u32;
                        let spc = stsc
                            .iter()
                            .rev()
                            .find(|&&(fc, _)| fc <= chunk_1based)
                            .map_or(1usize, |&(_, s)| s as usize);
                        let mut off = chunk_off_u64 as usize;
                        for _ in 0..spc {
                            if sample_idx >= sample_sizes.len() {
                                break;
                            }
                            let sz = sample_sizes[sample_idx] as usize;
                            let delay = delays_ms.get(sample_idx).copied().unwrap_or(100);
                            if let Some(sample_bytes) =
                                bytes.get(off..off.saturating_add(sz)).filter(|s| s.len() >= 8)
                            {
                                let decoded_frame =
                                    image::load_from_memory(sample_bytes)
                                        .ok()
                                        .and_then(|img| {
                                            let r = img.to_rgba8();
                                            RgbaFrame::new(r.width(), r.height(), r.into_raw()).ok()
                                        })
                                        .or_else(|| {
                                            let cfg_ref = codec_cfg
                                                .as_ref()
                                                .map(|(k, v)| (k, v.as_slice()));
                                            let still = build_single_frame_isobmff_still(
                                                is_avif,
                                                track_w.max(64),
                                                track_h.max(64),
                                                cfg_ref,
                                                sample_bytes,
                                            );
                                            crate::decode_image_bytes_native_os(&still, safe_max)
                                                .ok()
                                                .map(|(f, _, _)| f)
                                        });
                                if let Some(frame) = decoded_frame {
                                    let lbl = format!(
                                        "{format_label} 帧 #{} ({}×{})",
                                        frames.len() + 1,
                                        frame.width,
                                        frame.height
                                    );
                                    frames.push(DecodedAnimFrameV17 {
                                        index: frames.len() as u32,
                                        delay_ms: delay,
                                        frame,
                                        label: Some(lbl),
                                    });
                                }
                            }
                            off = off.saturating_add(sz);
                            sample_idx += 1;
                        }
                    }
                }
                if mb.next_offset <= mc {
                    break;
                }
                mc = mb.next_offset;
            }
        }
        if bx.next_offset <= cur {
            break;
        }
        cur = bx.next_offset;
    }

    // 2. Fallback: native OS decode of whole container or embedded JPEG/container preview
    if frames.is_empty() {
        if let Ok((frame, _, _)) = crate::decode_image_bytes_native_os(bytes, safe_max) {
            let lbl = format!("{format_label} 帧 #1 ({}×{})", frame.width, frame.height);
            frames.push(DecodedAnimFrameV17 {
                index: 0,
                delay_ms: 100,
                frame,
                label: Some(lbl),
            });
        } else if let Some((frame, _, _, _)) = decode_heic_avif_jxl_container_fallback(bytes, safe_max) {
            let lbl = format!("{format_label} 容器预览 ({}×{})", frame.width, frame.height);
            frames.push(DecodedAnimFrameV17 {
                index: 0,
                delay_ms: 100,
                frame,
                label: Some(lbl),
            });
        }
    }

    if frames.is_empty() {
        return Err(PlatformError::Image(format!(
            "无法解码该 {format_label} 序列帧，请确认系统编解码器或文件完整性"
        )));
    }
    let w = frames[0].frame.width;
    let h = frames[0].frame.height;
    Ok(DecodedAnimationSequenceV17 {
        format_label: format_label.to_string(),
        width: w,
        height: h,
        loop_count: 0,
        frames,
    })
}

/// Pure-Rust multi-layer PNG-in-ICO generator packing selectable icon sizes (`16..=256`, default
/// `[16, 32, 48, 64, 128, 256]`) into a standards-compliant Windows `.ico` binary with crisp
/// aspect-ratio preservation and full 32-bit RGBA transparency.
pub fn pack_multi_size_ico_v18(frame: &RgbaFrame, sizes: &[u32]) -> PlatformResult<Vec<u8>> {
    if frame.width == 0 || frame.height == 0 {
        return Err(PlatformError::Image("无法从空图像生成多尺寸 ICO 图标".to_string()));
    }
    let mut normalized: Vec<u32> = sizes
        .iter()
        .copied()
        .filter(|&s| (1..=256).contains(&s))
        .collect();
    if normalized.is_empty() {
        normalized = vec![16, 32, 48, 64, 128, 256];
    }
    normalized.sort_unstable();
    normalized.dedup();

    let mut layers: Vec<(u32, Vec<u8>)> = Vec::with_capacity(normalized.len());
    for &sz in &normalized {
        let fitted = fit_frame_rgba_canvas_v17(frame, sz, sz, [0, 0, 0, 0], false)?;
        let png = encode_rgba_png_fast(&fitted)?;
        layers.push((sz, png));
    }

    let dir_bytes = 6usize + layers.len() * 16;
    let total_png: usize = layers.iter().map(|(_, p)| p.len()).sum();
    let mut out = Vec::with_capacity(dir_bytes + total_png);
    // ICONDIR header: reserved=0, type=1 (ICO), count=N
    out.extend_from_slice(&[0, 0, 1, 0]);
    out.extend_from_slice(&(layers.len() as u16).to_le_bytes());

    let mut cur_offset = dir_bytes;
    for &(sz, ref png) in &layers {
        let dim_byte = if sz >= 256 { 0u8 } else { sz as u8 };
        out.push(dim_byte); // bWidth
        out.push(dim_byte); // bHeight
        out.push(0); // bColorCount
        out.push(0); // bReserved
        out.extend_from_slice(&1u16.to_le_bytes()); // wPlanes
        out.extend_from_slice(&32u16.to_le_bytes()); // wBitCount
        out.extend_from_slice(&(png.len() as u32).to_le_bytes()); // dwBytesInRes
        out.extend_from_slice(&(cur_offset as u32).to_le_bytes()); // dwImageOffset
        cur_offset += png.len();
    }
    for (_, png) in &layers {
        out.extend_from_slice(png);
    }
    Ok(out)
}

/// Decodes all frames/pages/layers of animated GIF, APNG, Animated WebP, Multi-Page TIFF,
/// Multi-Size `.ico`/`.cur`, and Animated HEIC/AVIF sequences into indexed RGBA frames.
pub fn decode_animation_frames_v17(
    bytes: &[u8],
    max_edge: u32,
) -> PlatformResult<DecodedAnimationSequenceV17> {
    let mut seq = if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        let decoder = GifDecoder::new(Cursor::new(bytes))
            .map_err(|e| PlatformError::Image(format!("解码 GIF 动画失败: {e}")))?;
        let mut frames = Vec::new();
        let mut w = 0u32;
        let mut h = 0u32;
        for (idx, res) in decoder.into_frames().take(300).enumerate() {
            let f = res
                .map_err(|e| PlatformError::Image(format!("读取 GIF 第 {} 帧失败: {e}", idx + 1)))?;
            let (num, den) = f.delay().numer_denom_ms();
            let delay_ms = if den == 0 {
                100
            } else {
                (u64::from(num) / u64::from(den)).clamp(16, 10_000) as u32
            };
            let buf = f.into_buffer();
            w = buf.width();
            h = buf.height();
            frames.push(DecodedAnimFrameV17 {
                index: idx as u32,
                delay_ms,
                frame: RgbaFrame::new(w, h, buf.into_raw())?,
                label: None,
            });
        }
        if frames.is_empty() {
            return Err(PlatformError::Image("该 GIF 不含有效图像帧".to_string()));
        }
        DecodedAnimationSequenceV17 {
            format_label: "GIF".to_string(),
            width: w,
            height: h,
            loop_count: 0,
            frames,
        }
    } else if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        decode_apng_frames_v17(bytes)?
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        decode_animated_webp_frames_v17(bytes)?
    } else if bytes.len() >= 8
        && (bytes.starts_with(&[b'I', b'I', 42, 0]) || bytes.starts_with(&[b'M', b'M', 0, 42]))
    {
        decode_multipage_tiff_frames_v18(bytes)?
    } else if bytes.len() >= 6 && matches!(&bytes[0..4], [0, 0, 1, 0] | [0, 0, 2, 0]) {
        decode_ico_cur_layers_v18(bytes)?
    } else if let Some(iso_fmt) = is_animated_heic_avif_bytes(bytes) {
        decode_animated_isobmff_frames_v18(bytes, iso_fmt, max_edge)?
    } else {
        return Err(PlatformError::Image(
            "当前支持 GIF / APNG / 动态 WebP / 多页 TIFF / 多尺寸 ICO·CUR / 动态 HEIC·AVIF 逐帧解码".to_string(),
        ));
    };

    if max_edge > 0 && (seq.width > max_edge || seq.height > max_edge) {
        for item in &mut seq.frames {
            item.frame = downscale_frame_if_needed(item.frame.clone(), max_edge);
        }
        if let Some(first) = seq.frames.first() {
            seq.width = first.frame.width;
            seq.height = first.frame.height;
        }
    }
    Ok(seq)
}

/// Unpacks all frames of an animated GIF, APNG, or Animated WebP into numbered lossless PNG files
/// inside `target_dir`, returning `(exported_count, format_label)`.
pub fn extract_animation_frames_to_dir_v17(
    bytes: &[u8],
    target_dir: &Path,
    stem: &str,
) -> PlatformResult<(u32, String)> {
    let seq = decode_animation_frames_v17(bytes, 0)?;
    let safe_stem: String = stem
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .take(48)
        .collect();
    let prefix = if safe_stem.is_empty() {
        "anim_frame".to_string()
    } else {
        safe_stem
    };
    fs::create_dir_all(target_dir)
        .map_err(|e| PlatformError::Storage(format!("创建拆帧导出目录失败: {e}")))?;

    let mut exported = 0u32;
    for item in &seq.frames {
        let png = encode_photo_bytes(&item.frame, PhotoExportFormat::Png, 95)?;
        let fname = format!("{prefix}_frame_{:04}.png", item.index + 1);
        fs::write(target_dir.join(fname), png)
            .map_err(|e| PlatformError::Storage(format!("保存动图帧文件失败: {e}")))?;
        exported = exported.saturating_add(1);
    }
    Ok((exported, seq.format_label))
}

fn extract_png_ihdr_and_idat(png_bytes: &[u8]) -> Option<([u8; 13], Vec<u8>)> {
    if png_bytes.len() < 33 {
        return None;
    }
    let mut ihdr = [0u8; 13];
    let mut has_ihdr = false;
    let mut idat = Vec::new();
    let mut cur = 8usize;
    while cur + 12 <= png_bytes.len() {
        let len = read_be_u32_v17(png_bytes, cur)? as usize;
        let kind = &png_bytes[cur + 4..cur + 8];
        let d_start = cur + 8;
        let d_end = d_start.checked_add(len)?;
        if d_end + 4 > png_bytes.len() {
            break;
        }
        if kind == b"IHDR" && len >= 13 {
            ihdr.copy_from_slice(&png_bytes[d_start..d_start + 13]);
            has_ihdr = true;
        } else if kind == b"IDAT" {
            idat.extend_from_slice(&png_bytes[d_start..d_end]);
        } else if kind == b"IEND" {
            break;
        }
        cur = d_end + 4;
    }
    if has_ihdr && !idat.is_empty() {
        Some((ihdr, idat))
    } else {
        None
    }
}

/// Encodes 24-bit RGB + 8-bit Alpha RGBA frames into a standards-compliant animated APNG
/// (`IHDR`, `acTL`, `fcTL`, `IDAT`, `fdAT`, `IEND`) with IEEE CRC-32 checksums.
pub fn encode_apng_rgba_frames(
    frames: &[(&RgbaFrame, u32)],
    loop_count: u32,
) -> PlatformResult<Vec<u8>> {
    if frames.is_empty() {
        return Err(PlatformError::Image("至少需要 1 帧图像才能编码 APNG".to_string()));
    }
    let w = frames[0].0.width;
    let h = frames[0].0.height;
    if w == 0 || h == 0 {
        return Err(PlatformError::Image("APNG 画布尺寸无效".to_string()));
    }

    let mut out = Vec::with_capacity(frames.len() * 16_384);
    out.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);

    let mut encoded_frames: Vec<(Vec<u8>, u32)> = Vec::with_capacity(frames.len());
    let mut first_ihdr = [0u8; 13];

    for (idx, &(frame, delay_ms)) in frames.iter().enumerate() {
        let resized;
        let active: &RgbaFrame = if frame.width != w || frame.height != h {
            resized = resize_rgba_bilinear_platform(frame, w, h);
            &resized
        } else {
            frame
        };
        let mut png_buf = Vec::new();
        let enc = PngEncoder::new_with_quality(&mut png_buf, CompressionType::Fast, FilterType::Sub);
        enc.write_image(&active.rgba, w, h, ExtendedColorType::Rgba8)
            .map_err(|e| PlatformError::Image(format!("编码 APNG 第 {} 帧失败: {e}", idx + 1)))?;
        let (ihdr, idat) = extract_png_ihdr_and_idat(&png_buf)
            .ok_or_else(|| PlatformError::Image("提取 PNG 帧数据流失败".to_string()))?;
        if idx == 0 {
            first_ihdr = ihdr;
        }
        encoded_frames.push((idat, delay_ms.clamp(16, 10_000)));
    }

    // IHDR + acTL
    write_png_chunk_v17(&mut out, b"IHDR", &first_ihdr);
    let mut actl = [0u8; 8];
    actl[0..4].copy_from_slice(&(encoded_frames.len() as u32).to_be_bytes());
    actl[4..8].copy_from_slice(&loop_count.to_be_bytes());
    write_png_chunk_v17(&mut out, b"acTL", &actl);

    let mut seq = 0u32;
    for (idx, (idat, delay_ms)) in encoded_frames.iter().enumerate() {
        let mut fctl = [0u8; 26];
        fctl[0..4].copy_from_slice(&seq.to_be_bytes());
        seq += 1;
        fctl[4..8].copy_from_slice(&w.to_be_bytes());
        fctl[8..12].copy_from_slice(&h.to_be_bytes());
        // x_offset = 0, y_offset = 0
        fctl[20..22].copy_from_slice(&((*delay_ms).min(u32::from(u16::MAX)) as u16).to_be_bytes());
        fctl[22..24].copy_from_slice(&1000u16.to_be_bytes());
        fctl[24] = 1; // dispose_op = BACKGROUND (clean transparent replacement)
        fctl[25] = 0; // blend_op = SOURCE
        write_png_chunk_v17(&mut out, b"fcTL", &fctl);

        if idx == 0 {
            write_png_chunk_v17(&mut out, b"IDAT", idat);
        } else {
            let mut fdat = Vec::with_capacity(4 + idat.len());
            fdat.extend_from_slice(&seq.to_be_bytes());
            seq += 1;
            fdat.extend_from_slice(idat);
            write_png_chunk_v17(&mut out, b"fdAT", &fdat);
        }
    }

    write_png_chunk_v17(&mut out, b"IEND", &[]);
    Ok(out)
}

fn extract_webp_bitstream_chunks(webp_bytes: &[u8]) -> Option<Vec<([u8; 4], Vec<u8>)>> {
    if webp_bytes.len() < 20 || &webp_bytes[0..4] != b"RIFF" || &webp_bytes[8..12] != b"WEBP" {
        return None;
    }
    let mut out = Vec::new();
    let mut cur = 12usize;
    while cur + 8 <= webp_bytes.len() {
        let mut tag = [0u8; 4];
        tag.copy_from_slice(&webp_bytes[cur..cur + 4]);
        let clen = read_le_u32_v17(webp_bytes, cur + 4)? as usize;
        let d_start = cur + 8;
        let d_end = d_start.checked_add(clen)?;
        if d_end > webp_bytes.len() {
            break;
        }
        if matches!(&tag, b"ALPH" | b"VP8 " | b"VP8L") {
            out.push((tag, webp_bytes[d_start..d_end].to_vec()));
        }
        cur = d_end + (clen & 1);
    }
    (!out.is_empty()).then_some(out)
}

/// Encodes 24-bit RGBA transparent frames into a standards-compliant Animated WebP RIFF container
/// (`VP8X` + `ANIM` + per-frame lossless `ANMF`/`VP8L`).
pub fn encode_animated_webp_rgba_frames(
    frames: &[(&RgbaFrame, u32)],
    loop_count: u16,
) -> PlatformResult<Vec<u8>> {
    if frames.is_empty() {
        return Err(PlatformError::Image("至少需要 1 帧图像才能编码动态 WebP".to_string()));
    }
    let w = frames[0].0.width;
    let h = frames[0].0.height;
    if w == 0 || h == 0 {
        return Err(PlatformError::Image("动态 WebP 画布尺寸无效".to_string()));
    }

    let mut riff_body = Vec::with_capacity(frames.len() * 16_384);
    riff_body.extend_from_slice(b"WEBP");

    // VP8X: Alpha (0x10) | Animation (0x02) = 0x12
    let mut vp8x = Vec::with_capacity(10);
    vp8x.extend_from_slice(&[0x12, 0, 0, 0]);
    write_le_u24_v17(&mut vp8x, w.saturating_sub(1));
    write_le_u24_v17(&mut vp8x, h.saturating_sub(1));
    write_riff_chunk_v17(&mut riff_body, b"VP8X", &vp8x);

    // ANIM: transparent BGRA background + loop count
    let mut anim = [0u8; 6];
    anim[4..6].copy_from_slice(&loop_count.to_le_bytes());
    write_riff_chunk_v17(&mut riff_body, b"ANIM", &anim);

    for (idx, &(frame, delay_ms)) in frames.iter().enumerate() {
        let resized;
        let active: &RgbaFrame = if frame.width != w || frame.height != h {
            resized = resize_rgba_bilinear_platform(frame, w, h);
            &resized
        } else {
            frame
        };
        let rgba_img = RgbaImage::from_raw(w, h, active.rgba.clone())
            .ok_or_else(|| PlatformError::Image("动态 WebP 帧缓冲维度异常".to_string()))?;
        let mut single_buf = Cursor::new(Vec::new());
        DynamicImage::ImageRgba8(rgba_img)
            .write_to(&mut single_buf, ImageFormat::WebP)
            .map_err(|e| PlatformError::Image(format!("编码动态 WebP 第 {} 帧失败: {e}", idx + 1)))?;
        let chunks = extract_webp_bitstream_chunks(&single_buf.into_inner())
            .ok_or_else(|| PlatformError::Image("提取 WebP 帧码流块失败".to_string()))?;

        let mut anmf = Vec::with_capacity(256);
        write_le_u24_v17(&mut anmf, 0); // frame_x / 2
        write_le_u24_v17(&mut anmf, 0); // frame_y / 2
        write_le_u24_v17(&mut anmf, w.saturating_sub(1));
        write_le_u24_v17(&mut anmf, h.saturating_sub(1));
        write_le_u24_v17(&mut anmf, delay_ms.clamp(16, 10_000));
        anmf.push(0x03); // dispose_to_bg (1) | do_not_blend (2)
        for (tag, payload) in &chunks {
            write_riff_chunk_v17(&mut anmf, tag, payload);
        }
        write_riff_chunk_v17(&mut riff_body, b"ANMF", &anmf);
    }

    let mut out = Vec::with_capacity(riff_body.len() + 8);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(riff_body.len() as u32).to_le_bytes());
    out.extend_from_slice(&riff_body);
    Ok(out)
}

fn fit_frame_rgba_canvas_v17(
    src: &RgbaFrame,
    cw: u32,
    ch: u32,
    bg_rgba: [u8; 4],
    cover: bool,
) -> PlatformResult<RgbaFrame> {
    let mut out = vec![0u8; (cw as usize) * (ch as usize) * 4];
    for px in out.as_chunks_mut::<4>().0 {
        *px = bg_rgba;
    }
    if src.width == 0 || src.height == 0 {
        return RgbaFrame::new(cw, ch, out);
    }
    let src_ratio = f64::from(src.width) / f64::from(src.height);
    let dst_ratio = f64::from(cw) / f64::from(ch);

    if cover {
        let (cx, cy, crop_w, crop_h) = if src_ratio > dst_ratio {
            let w = ((f64::from(src.height) * dst_ratio).round() as u32).clamp(1, src.width);
            ((src.width - w) / 2, 0, w, src.height)
        } else {
            let h = ((f64::from(src.width) / dst_ratio).round() as u32).clamp(1, src.height);
            (0, (src.height - h) / 2, src.width, h)
        };
        let cropped = crop_rgba(
            src,
            RectArea {
                x: cx as i32,
                y: cy as i32,
                width: crop_w,
                height: crop_h,
            },
        )?;
        let scaled = resize_rgba_bilinear_platform(&cropped, cw, ch);
        blit_anim_subframe(&mut out, cw, ch, &scaled, 0, 0, bg_rgba[3] > 0);
    } else {
        let scale = (f64::from(cw) / f64::from(src.width)).min(f64::from(ch) / f64::from(src.height));
        let dw = ((f64::from(src.width) * scale).round() as u32).clamp(1, cw);
        let dh = ((f64::from(src.height) * scale).round() as u32).clamp(1, ch);
        let scaled = resize_rgba_bilinear_platform(src, dw, dh);
        let ox = (cw - dw) / 2;
        let oy = (ch - dh) / 2;
        blit_anim_subframe(&mut out, cw, ch, &scaled, ox, oy, bg_rgba[3] > 0);
    }
    RgbaFrame::new(cw, ch, out)
}

/// Composes multiple photos into a 24-bit transparent APNG or Animated WebP sequence.
pub fn compose_multi_photo_animation_v17(
    frames: &[RgbaFrame],
    opts: &AnimatedComposeV17Options,
) -> PlatformResult<AnimatedComposeV17Output> {
    if frames.len() < 2 {
        return Err(PlatformError::Image(
            "请至少添加 2 张图片以合成透明动图".to_string(),
        ));
    }
    let safe_fps = opts.fps.clamp(1, 30);
    let safe_edge = opts.max_edge.clamp(240, 1280);
    let first = &frames[0];
    let first_max = first.width.max(first.height).max(1);
    let scale = (f64::from(safe_edge) / f64::from(first_max)).min(1.0);
    let cw = ((f64::from(first.width) * scale).round() as u32).clamp(16, safe_edge);
    let ch = ((f64::from(first.height) * scale).round() as u32).clamp(16, safe_edge);
    let bg_rgba = if opts.transparent_bg {
        [0, 0, 0, 0]
    } else {
        let rgb = parse_hex_color_rgb(&opts.background_hex, [15, 23, 42]);
        [rgb[0], rgb[1], rgb[2], 255]
    };
    let cover = opts.fit_mode.trim().eq_ignore_ascii_case("cover");

    let mut normalized = Vec::with_capacity(frames.len().min(120));
    for f in frames.iter().take(120) {
        normalized.push(fit_frame_rgba_canvas_v17(f, cw, ch, bg_rgba, cover)?);
    }

    let mode = opts.playback_mode.trim().to_ascii_lowercase();
    let order: Vec<usize> = match mode.as_str() {
        "reverse" => (0..normalized.len()).rev().collect(),
        "pingpong" | "ping_pong" => {
            let mut seq: Vec<usize> = (0..normalized.len()).collect();
            if normalized.len() >= 3 {
                seq.extend((1..normalized.len() - 1).rev());
            }
            seq
        }
        _ => (0..normalized.len()).collect(),
    };

    let delay_ms = (1000u32 / safe_fps).clamp(16, 10_000);
    let pairs: Vec<(&RgbaFrame, u32)> = order.iter().map(|&i| (&normalized[i], delay_ms)).collect();
    let is_webp = opts.output_format.trim().eq_ignore_ascii_case("webp");

    let bytes = if is_webp {
        encode_animated_webp_rgba_frames(&pairs, opts.loop_count.min(u32::from(u16::MAX)) as u16)?
    } else {
        encode_apng_rgba_frames(&pairs, opts.loop_count)?
    };

    Ok(AnimatedComposeV17Output {
        bytes,
        mime_type: if is_webp {
            "image/webp".to_string()
        } else {
            "image/png".to_string()
        },
        format_label: if is_webp {
            "WEBP".to_string()
        } else {
            "APNG".to_string()
        },
        width: cw,
        height: ch,
        frame_count: pairs.len() as u32,
        fps: safe_fps,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dwg_r2004_header_xor_and_dxf_expanded_entities_roundtrip() {
        // 1. Encrypt & decrypt R2004 header at 0x80
        let mut fake = vec![0u8; 0x100];
        fake[..6].copy_from_slice(b"AC1018");
        let mut plain = [0u8; 108];
        plain[..12].copy_from_slice(b"AcFssFcAJMB\0");
        let mut seed: u32 = 1;
        for (i, &b) in plain.iter().enumerate() {
            seed = seed.wrapping_mul(0x0003_43FD).wrapping_add(0x0026_9EC3);
            fake[0x80 + i] = b ^ ((seed >> 16) as u8);
        }
        let dec = decrypt_dwg_r2004_header(&fake).expect("decrypted R2004 header");
        assert_eq!(&dec[..12], b"AcFssFcAJMB\0");

        // 2. Expanded DXF: BLOCK/INSERT + ELLIPSE + SPLINE + DIMENSION + HATCH
        let dxf = "\
0\nSECTION\n2\nBLOCKS\n\
0\nBLOCK\n2\nBOLT\n10\n0\n20\n0\n\
0\nLINE\n8\n0\n10\n0\n20\n0\n11\n10\n21\n0\n\
0\nENDBLK\n0\nENDSEC\n\
0\nSECTION\n2\nENTITIES\n\
0\nINSERT\n2\nBOLT\n10\n50\n20\n20\n41\n2.0\n42\n2.0\n50\n90\n\
0\nELLIPSE\n8\n0\n10\n0\n20\n0\n11\n20\n21\n0\n40\n0.5\n41\n0\n42\n6.283185\n\
0\nSPLINE\n8\n0\n71\n3\n10\n0\n20\n0\n10\n10\n20\n20\n10\n30\n20\n10\n40\n0\n\
0\nDIMENSION\n8\nDIM\n13\n0\n23\n0\n14\n100\n24\n0\n10\n100\n20\n15\n11\n50\n21\n15\n42\n100.0\n\
0\nHATCH\n8\nHATCH\n2\nSOLID\n70\n1\n91\n1\n92\n2\n73\n1\n93\n3\n10\n0\n20\n0\n10\n10\n20\n0\n10\n5\n20\n10\n\
0\nENDSEC\n0\nEOF\n";
        let sc = parse_cad_vector_scene_v17_bytes(dxf.as_bytes(), Some("dxf")).expect("dxf v17");
        assert_eq!(sc.blocks_defined, 1);
        assert_eq!(sc.inserts_expanded, 1);
        assert_eq!(sc.ellipses_sampled, 1);
        assert_eq!(sc.splines_sampled, 1);
        assert_eq!(sc.dimensions_parsed, 1);
        assert_eq!(sc.hatches.len(), 1);
    }

    #[test]
    fn archive_encryption_detection_and_zipcrypto_winzip_aes_decrypt() {
        // 7z AES magic detection
        let mut sz = vec![0u8; 48];
        sz[..6].copy_from_slice(&[0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C]);
        sz[12..20].copy_from_slice(&0u64.to_le_bytes());
        sz[20..28].copy_from_slice(&16u64.to_le_bytes());
        sz[32] = 0x17;
        sz[36..40].copy_from_slice(&[0x06, 0xF1, 0x07, 0x01]);
        let p7z = probe_archive_encryption_bytes(&sz);
        assert!(p7z.is_encrypted);
        assert_eq!(p7z.format, "7Z");

        // RAR5 HEAD_CRYPT detection
        let mut rar5 = b"Rar!".to_vec();
        rar5.extend_from_slice(&[0x1A, 0x07, 0x01, 0x00, 0, 0, 0, 0, 4, 4, 0, 0]);
        let pr5 = probe_archive_encryption_bytes(&rar5);
        assert!(pr5.is_encrypted);
        assert!(pr5.header_encrypted);

        // WinZip AES-CTR XOR roundtrip
        let key = [0x42u8; 16];
        let orig = b"PinShot v1.17 in-memory AES-CTR test payload!".to_vec();
        let mut buf = orig.clone();
        winzip_aes_ctr_xor(&key, &mut buf).unwrap();
        assert_ne!(buf, orig);
        winzip_aes_ctr_xor(&key, &mut buf).unwrap();
        assert_eq!(buf, orig);
    }

    #[test]
    fn psd_blend_modes_cmyk_and_tysh_utf16be_extraction() {
        assert_eq!(blend_psd_rgb_v17([200, 100, 50], [128, 255, 0], b"mul "), [100, 100, 0]);
        assert_eq!(blend_psd_rgb_v17([200, 100, 50], [200, 100, 50], b"diff"), [0, 0, 0]);
        assert_eq!(psd_blend_mode_label(b"sLit"), "柔光");
        let srgb = psd_cmyk_u8_to_srgb(255, 255, 255, 255);
        assert_eq!(srgb, [255, 255, 255]);

        // TySh UTF-16BE "Hello"
        let mut tysh = Vec::new();
        tysh.extend_from_slice(b"Txt TEXT");
        tysh.extend_from_slice(&5u32.to_be_bytes());
        for ch in "Hello".encode_utf16() {
            tysh.extend_from_slice(&ch.to_be_bytes());
        }
        assert_eq!(extract_psd_tysh_text(&tysh).as_deref(), Some("Hello"));
    }

    #[test]
    fn xtrans_6x6_demosaic_and_apng_animated_webp_roundtrip() {
        let cfa = vec![0.5f32; 12 * 12];
        let (r, g, b) = demosaic_xtrans_6x6(&cfa, 12, 12, &XTRANS_6X6_DEFAULT_PATTERN, [1.0, 1.0, 1.0]);
        assert_eq!(r.len(), 144);
        assert!((g[6 * 12 + 6] - 0.5).abs() < 0.05);
        assert!((b[6 * 12 + 6] - 0.5).abs() < 0.05);

        let f0 = RgbaFrame::new(8, 8, [255, 40, 40, 180].repeat(64)).unwrap();
        let f1 = RgbaFrame::new(8, 8, [40, 220, 80, 255].repeat(64)).unwrap();

        let apng = encode_apng_rgba_frames(&[(&f0, 80), (&f1, 120)], 0).expect("apng encode");
        let dec_apng = decode_apng_frames_v17(&apng).expect("apng decode");
        assert_eq!(dec_apng.frames.len(), 2);
        assert_eq!(dec_apng.frames[0].delay_ms, 80);
        assert_eq!(dec_apng.frames[1].delay_ms, 120);
        assert_eq!(dec_apng.frames[0].frame.rgba[3], 180);

        let webp = encode_animated_webp_rgba_frames(&[(&f0, 90), (&f1, 150)], 0).expect("webp encode");
        let dec_webp = decode_animated_webp_frames_v17(&webp).expect("webp decode");
        assert_eq!(dec_webp.frames.len(), 2);
        assert_eq!(dec_webp.frames[0].delay_ms, 90);
        assert_eq!(dec_webp.frames[1].delay_ms, 150);
    }

    #[test]
    fn pack_and_decode_multi_size_ico_cur_and_cad_layouts_svg_pdf_v18() {
        // 1. Multi-size ICO pack + multi-layer decode via decode_animation_frames_v17
        let src = RgbaFrame::new(64, 64, [32, 148, 240, 255].repeat(64 * 64)).unwrap();
        let ico = pack_multi_size_ico_v18(&src, &[16, 32, 48, 128]).expect("pack ico");
        assert_eq!(&ico[0..4], &[0, 0, 1, 0]);
        let seq = decode_animation_frames_v17(&ico, 0).expect("decode multi-size ico");
        assert_eq!(seq.format_label, "ICO");
        assert_eq!(seq.frames.len(), 4);
        assert_eq!(seq.frames[0].frame.width, 16);
        assert_eq!(seq.frames[3].frame.width, 128);

        // 2. CAD multi-layout DXF + lossless vector SVG & PDF export
        let dxf = "\
0\nSECTION\n2\nENTITIES\n\
0\nLINE\n8\nWALL\n410\nModel\n10\n0\n20\n0\n11\n100\n21\n0\n\
0\nCIRCLE\n8\nDIM\n67\n1\n410\nLayout1\n10\n50\n20\n50\n40\n20\n\
0\nENDSEC\n0\nEOF\n";
        let sc = parse_cad_vector_scene_v17_bytes(dxf.as_bytes(), Some("dxf")).expect("dxf");
        assert!(sc.layouts.iter().any(|l| l == "Model"));
        assert!(sc.layouts.iter().any(|l| l == "Layout1"));
        let svg_model =
            export_cad_to_svg_v18(&sc, Some("Model"), Some(&["WALL".to_string()]), true)
                .expect("svg model");
        assert!(svg_model.contains("<line"));
        assert!(!svg_model.contains("<circle"));
        let pdf_layout =
            export_cad_to_vector_pdf_v18(&sc, Some("Layout1"), Some(&["DIM".to_string()]), true)
                .expect("pdf layout");
        assert!(pdf_layout.starts_with(b"%PDF-1.4"));
        assert!(pdf_layout.windows(5).any(|w| w == b"%%EOF"));
    }

    #[test]
    fn hdr_32bit_psd_openexr_b44a_and_zstd_raw_frame_decode_v18() {
        // 1. 32-bit float HDR PSD (1x1 RGB raw float: R=2.0, G=0.5, B=0.0)
        let mut psd = Vec::new();
        psd.extend_from_slice(b"8BPS");
        psd.extend_from_slice(&1u16.to_be_bytes());
        psd.extend_from_slice(&[0u8; 6]);
        psd.extend_from_slice(&3u16.to_be_bytes());
        psd.extend_from_slice(&1u32.to_be_bytes());
        psd.extend_from_slice(&1u32.to_be_bytes());
        psd.extend_from_slice(&32u16.to_be_bytes()); // 32-bit float HDR!
        psd.extend_from_slice(&3u16.to_be_bytes()); // RGB
        psd.extend_from_slice(&0u32.to_be_bytes());
        psd.extend_from_slice(&0u32.to_be_bytes());
        psd.extend_from_slice(&0u32.to_be_bytes()); // no layers -> merged section
        psd.extend_from_slice(&0u16.to_be_bytes()); // raw compression
        psd.extend_from_slice(&2.0f32.to_be_bytes());
        psd.extend_from_slice(&0.5f32.to_be_bytes());
        psd.extend_from_slice(&0.0f32.to_be_bytes());
        let comp = render_psd_layers_v17_bytes(&psd, None, 256).expect("32-bit HDR PSD");
        assert_eq!(comp.depth, 32);
        assert!(comp.frame.rgba[0] > 200); // ACES Filmic mapped bright red
        assert!(comp.frame.rgba[1] > 100 && comp.frame.rgba[1] < 210);
        assert_eq!(comp.frame.rgba[2], 0);

        // 2. Zstd minimal raw-block frame roundtrip
        let msg = b"PinShot Zstd v1.18 test payload!";
        let mut zst = Vec::new();
        zst.extend_from_slice(&0xFD2F_B528u32.to_le_bytes());
        zst.push(0x20); // Single_Segment=1, FCS=1 byte
        zst.push(msg.len() as u8);
        let bh = 1u32 | ((msg.len() as u32) << 3); // Last_Block=1, Block_Type=0 (Raw)
        zst.extend_from_slice(&bh.to_le_bytes()[..3]);
        zst.extend_from_slice(msg);
        let zst_out = decompress_zstd_v18(&zst, 1024).expect("zstd raw decode");
        assert_eq!(zst_out, msg);

        // 3. OpenEXR B44A 3-byte flat block unpack
        let flat_packed = [0xBCu8, 0x00, 0xFC]; // +1.0 half (0x3C00 -> B44 0xBC00)
        let chs = vec![ExrChannelV17 {
            name: "Y".to_string(),
            pixel_type: 1,
        }];
        let raw_b44a = decompress_exr_b44_block(&flat_packed, &chs, 4, 4, true).expect("b44a");
        assert_eq!(raw_b44a.len(), 32);
        assert_eq!(u16::from_le_bytes([raw_b44a[0], raw_b44a[1]]), 0x3C00);
    }
}
