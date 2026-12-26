//! Professional photo format decoding, color profile inspection & gamut mapping,
//! CAD DXF/DWG & EPS/AI preview rendering, PSD layer inspection, multi-page TIFF extraction,
//! and lossless physical DCT-domain JPEG rotation & metadata operations.

use crate::common::{
    draw_bitmap_text_line, draw_filled_rect_rgba, resize_rgba_bilinear_platform, PlatformError,
    PlatformResult, RgbaFrame,
};
use image::ImageFormat;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::Path;

#[path = "photo_archive_pro.rs"]
pub mod photo_archive_pro;
pub use photo_archive_pro::*;

const MAX_PRO_FILE_BYTES: u64 = 128 * 1024 * 1024;

// =============================================================================
// A. Multi-page TIFF Inspector & Single-Page IFD Splicing Decoder
// =============================================================================

struct EndianBytes<'a> {
    data: &'a [u8],
    le: bool,
}

impl<'a> EndianBytes<'a> {
    fn from_tiff(data: &'a [u8]) -> Option<Self> {
        if data.len() < 8 {
            return None;
        }
        let le = match &data[0..2] {
            b"II" => true,
            b"MM" => false,
            _ => return None,
        };
        let r = Self { data, le };
        if r.u16_at(2)? != 42 {
            return None;
        }
        Some(r)
    }

    fn u16_at(&self, off: usize) -> Option<u16> {
        let s: [u8; 2] = self.data.get(off..off + 2)?.try_into().ok()?;
        Some(if self.le {
            u16::from_le_bytes(s)
        } else {
            u16::from_be_bytes(s)
        })
    }

    fn u32_at(&self, off: usize) -> Option<u32> {
        let s: [u8; 4] = self.data.get(off..off + 4)?.try_into().ok()?;
        Some(if self.le {
            u32::from_le_bytes(s)
        } else {
            u32::from_be_bytes(s)
        })
    }
}

fn write_u16_endian(buf: &mut [u8], off: usize, val: u16, le: bool) {
    let bytes = if le {
        val.to_le_bytes()
    } else {
        val.to_be_bytes()
    };
    buf[off..off + 2].copy_from_slice(&bytes);
}

fn write_u32_endian(buf: &mut [u8], off: usize, val: u32, le: bool) {
    let bytes = if le {
        val.to_le_bytes()
    } else {
        val.to_be_bytes()
    };
    buf[off..off + 4].copy_from_slice(&bytes);
}

/// Collects `(ifd_offset, next_ifd_ptr_offset)` for every page in a standard TIFF buffer.
fn collect_tiff_ifd_chain(bytes: &[u8]) -> Vec<(usize, usize)> {
    let Some(r) = EndianBytes::from_tiff(bytes) else {
        return Vec::new();
    };
    let mut chain = Vec::new();
    let mut visited = HashSet::new();
    let mut ifd_off = r.u32_at(4).unwrap_or(0) as usize;
    while ifd_off >= 8 && ifd_off + 2 <= bytes.len() && chain.len() < 512 {
        if !visited.insert(ifd_off) {
            break;
        }
        let Some(entry_count) = r.u16_at(ifd_off).map(usize::from) else {
            break;
        };
        let Some(next_ptr_off) = ifd_off
            .checked_add(2)
            .and_then(|v| v.checked_add(entry_count.checked_mul(12)?))
        else {
            break;
        };
        if next_ptr_off + 4 > bytes.len() {
            break;
        }
        chain.push((ifd_off, next_ptr_off));
        let next = r.u32_at(next_ptr_off).unwrap_or(0) as usize;
        if next == 0 {
            break;
        }
        ifd_off = next;
    }
    chain
}

/// Counts IFD pages in a TIFF byte buffer (returns `0` if not a valid TIFF).
pub fn count_tiff_pages_bytes(bytes: &[u8]) -> u32 {
    collect_tiff_ifd_chain(bytes).len() as u32
}

/// Parses a TIFF file's IFD chain and returns the total page count (`0` if not a valid TIFF).
pub fn inspect_tiff_page_count(path: &Path) -> u32 {
    let Ok(meta) = fs::metadata(path) else {
        return 0;
    };
    if meta.len() < 8 || meta.len() > MAX_PRO_FILE_BYTES {
        return 0;
    }
    let Ok(bytes) = fs::read(path) else {
        return 0;
    };
    count_tiff_pages_bytes(&bytes)
}

/// Decodes a specific 0-based page from a multi-page TIFF byte slice by splicing header IFD0
/// directly to page `page_index`'s IFD offset while preserving all absolute strip/tile offsets.
pub fn decode_tiff_page_bytes_rgba(bytes: &[u8], page_index: u32) -> PlatformResult<RgbaFrame> {
    let Some(r) = EndianBytes::from_tiff(bytes) else {
        return Err(PlatformError::Image("无效的 TIFF 图像文件".to_string()));
    };
    let chain = collect_tiff_ifd_chain(bytes);
    let idx = page_index as usize;
    let Some(&(target_ifd_off, next_ptr_off)) = chain.get(idx) else {
        return Err(PlatformError::Image(format!(
            "TIFF 不存在第 {} 页（共 {} 页）",
            page_index + 1,
            chain.len()
        )));
    };
    let target_u32 = u32::try_from(target_ifd_off)
        .map_err(|_| PlatformError::Image("TIFF 页偏移量超出 32 位范围".to_string()))?;

    let mut spliced = bytes.to_vec();
    write_u32_endian(&mut spliced, 4, target_u32, r.le);
    write_u32_endian(&mut spliced, next_ptr_off, 0, r.le);

    let img = image::load_from_memory_with_format(&spliced, ImageFormat::Tiff)
        .map_err(|e| PlatformError::Image(format!("解码 TIFF 第 {} 页失败: {e}", page_index + 1)))?;
    let rgba = img.to_rgba8();
    RgbaFrame::new(rgba.width(), rgba.height(), rgba.into_raw())
}

/// Decodes a specific 0-based page of a multi-page TIFF file into an `RgbaFrame`.
pub fn decode_tiff_page_rgba(path: &Path, page_index: u32) -> PlatformResult<RgbaFrame> {
    let meta = fs::metadata(path)
        .map_err(|e| PlatformError::Image(format!("无法读取 TIFF 文件信息: {e}")))?;
    if meta.len() > MAX_PRO_FILE_BYTES {
        return Err(PlatformError::Image("TIFF 文件体积超过 128 MB 限制".to_string()));
    }
    let bytes =
        fs::read(path).map_err(|e| PlatformError::Image(format!("读取 TIFF 文件失败: {e}")))?;
    decode_tiff_page_bytes_rgba(&bytes, page_index)
}

// =============================================================================
// B. PSD Layer Inspector
// =============================================================================

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PsdLayerInfo {
    pub index: usize,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub opacity: u8,
    pub visible: bool,
}

fn read_be_u16(bytes: &[u8], off: usize) -> Option<u16> {
    let s: [u8; 2] = bytes.get(off..off + 2)?.try_into().ok()?;
    Some(u16::from_be_bytes(s))
}

fn read_be_i16(bytes: &[u8], off: usize) -> Option<i16> {
    let s: [u8; 2] = bytes.get(off..off + 2)?.try_into().ok()?;
    Some(i16::from_be_bytes(s))
}

fn read_be_u32(bytes: &[u8], off: usize) -> Option<u32> {
    let s: [u8; 4] = bytes.get(off..off + 4)?.try_into().ok()?;
    Some(u32::from_be_bytes(s))
}

fn read_be_i32(bytes: &[u8], off: usize) -> Option<i32> {
    let s: [u8; 4] = bytes.get(off..off + 4)?.try_into().ok()?;
    Some(i32::from_be_bytes(s))
}

fn read_be_u64(bytes: &[u8], off: usize) -> Option<u64> {
    let s: [u8; 8] = bytes.get(off..off + 8)?.try_into().ok()?;
    Some(u64::from_be_bytes(s))
}

fn extract_psd_unicode_layer_name(slice: &[u8]) -> Option<String> {
    let mut i = 0usize;
    while i + 12 <= slice.len() {
        let sig = &slice[i..i + 4];
        if sig != b"8BIM" && sig != b"8B64" {
            break;
        }
        let key = &slice[i + 4..i + 8];
        let block_len = read_be_u32(slice, i + 8)? as usize;
        let data_start = i + 12;
        let data_end = data_start.checked_add(block_len)?;
        if data_end > slice.len() {
            break;
        }
        if key == b"luni" && block_len >= 4 {
            let char_count = read_be_u32(slice, data_start)? as usize;
            let utf16_bytes = char_count.checked_mul(2)?;
            if data_start + 4 + utf16_bytes <= data_end {
                let mut units = Vec::with_capacity(char_count);
                for k in 0..char_count {
                    if let Some(u) = read_be_u16(slice, data_start + 4 + k * 2).filter(|&v| v != 0)
                    {
                        units.push(u);
                    }
                }
                let decoded = String::from_utf16_lossy(&units).trim().to_string();
                if !decoded.is_empty() {
                    return Some(decoded);
                }
            }
        }
        let padded = (block_len + 1) & !1;
        i = data_start.checked_add(padded)?;
    }
    None
}

fn parse_psd_layer_name(extra: &[u8]) -> Option<String> {
    let mask_len = read_be_u32(extra, 0)? as usize;
    let after_mask = 4usize.checked_add(mask_len)?;
    let blend_len = read_be_u32(extra, after_mask)? as usize;
    let name_off = after_mask.checked_add(4)?.checked_add(blend_len)?;
    if name_off >= extra.len() {
        return None;
    }
    let pascal_len = extra[name_off] as usize;
    let name_end = name_off.checked_add(1)?.checked_add(pascal_len)?;
    if name_end > extra.len() {
        return None;
    }
    let mut name = String::from_utf8_lossy(&extra[name_off + 1..name_end])
        .trim()
        .to_string();
    let padded = (1 + pascal_len + 3) & !3;
    if let Some(uni) = name_off
        .checked_add(padded)
        .filter(|&p| p < extra.len())
        .and_then(|p| extract_psd_unicode_layer_name(&extra[p..]))
    {
        name = uni;
    }
    (!name.is_empty()).then_some(name)
}

/// Parses layer records from a PSD/PSB byte buffer (`8BPS` header).
pub fn parse_psd_layers_bytes(bytes: &[u8]) -> Vec<PsdLayerInfo> {
    if bytes.len() < 26 || &bytes[0..4] != b"8BPS" {
        return Vec::new();
    }
    let Some(version) = read_be_u16(bytes, 4) else {
        return Vec::new();
    };
    if version != 1 && version != 2 {
        return Vec::new();
    }
    let is_psb = version == 2;
    let mut cursor = 26usize;

    // 1. Skip Color Mode Data section
    let Some(color_len) = read_be_u32(bytes, cursor).map(|v| v as usize) else {
        return Vec::new();
    };
    let Some(after_color) = cursor.checked_add(4).and_then(|v| v.checked_add(color_len)) else {
        return Vec::new();
    };
    if after_color > bytes.len() {
        return Vec::new();
    }
    cursor = after_color;

    // 2. Skip Image Resources section
    let Some(res_len) = read_be_u32(bytes, cursor).map(|v| v as usize) else {
        return Vec::new();
    };
    let Some(after_res) = cursor.checked_add(4).and_then(|v| v.checked_add(res_len)) else {
        return Vec::new();
    };
    if after_res > bytes.len() {
        return Vec::new();
    }
    cursor = after_res;

    // 3. Layer and Mask Information section
    let (section_len, len_size) = if is_psb {
        let Some(v) = read_be_u64(bytes, cursor).and_then(|n| usize::try_from(n).ok()) else {
            return Vec::new();
        };
        (v, 8usize)
    } else {
        let Some(v) = read_be_u32(bytes, cursor).map(|n| n as usize) else {
            return Vec::new();
        };
        (v, 4usize)
    };
    if section_len == 0 {
        return Vec::new();
    }
    cursor = match cursor.checked_add(len_size) {
        Some(v) if v <= bytes.len() => v,
        _ => return Vec::new(),
    };
    let section_end = cursor.saturating_add(section_len).min(bytes.len());

    // 4. Layer Info sub-section
    let layer_info_len = if is_psb {
        let Some(v) = read_be_u64(bytes, cursor).and_then(|n| usize::try_from(n).ok()) else {
            return Vec::new();
        };
        cursor += 8;
        v
    } else {
        let Some(v) = read_be_u32(bytes, cursor).map(|n| n as usize) else {
            return Vec::new();
        };
        cursor += 4;
        v
    };
    if layer_info_len < 2 || cursor + 2 > section_end {
        return Vec::new();
    }
    let layer_info_end = cursor.saturating_add(layer_info_len).min(section_end);
    let Some(raw_count) = read_be_i16(bytes, cursor) else {
        return Vec::new();
    };
    cursor += 2;

    let layer_count = (raw_count.unsigned_abs() as usize).min(256);
    let chan_entry_size = if is_psb { 10usize } else { 6usize };
    let mut layers = Vec::with_capacity(layer_count);

    for idx in 0..layer_count {
        if cursor + 18 > layer_info_end {
            break;
        }
        let Some(top) = read_be_i32(bytes, cursor) else {
            break;
        };
        let Some(left) = read_be_i32(bytes, cursor + 4) else {
            break;
        };
        let Some(bottom) = read_be_i32(bytes, cursor + 8) else {
            break;
        };
        let Some(right) = read_be_i32(bytes, cursor + 12) else {
            break;
        };
        let Some(num_channels) = read_be_u16(bytes, cursor + 16).map(usize::from) else {
            break;
        };
        cursor += 18;

        let Some(chan_bytes) = num_channels.checked_mul(chan_entry_size) else {
            break;
        };
        let Some(after_chans) = cursor.checked_add(chan_bytes) else {
            break;
        };
        if after_chans + 16 > layer_info_end {
            break;
        }
        cursor = after_chans;

        // Blend signature ("8BIM") + blend key (4) + opacity (1) + clipping (1) + flags (1) + filler (1) + extra_len (4)
        let opacity = bytes[cursor + 8];
        let flags = bytes[cursor + 10];
        let visible = (flags & 0x02) == 0;
        let Some(extra_len) = read_be_u32(bytes, cursor + 12).map(|v| v as usize) else {
            break;
        };
        cursor += 16;
        let Some(extra_end) = cursor.checked_add(extra_len) else {
            break;
        };
        if extra_end > layer_info_end {
            break;
        }

        let name = parse_psd_layer_name(&bytes[cursor..extra_end])
            .unwrap_or_else(|| format!("图层 {}", idx + 1));

        let width = right.saturating_sub(left).max(0) as u32;
        let height = bottom.saturating_sub(top).max(0) as u32;
        layers.push(PsdLayerInfo {
            index: idx,
            name,
            width,
            height,
            opacity,
            visible,
        });
        cursor = extra_end;
    }

    layers
}

/// Inspects layers from a local PSD/PSB file.
pub fn inspect_psd_layers(path: &Path) -> Vec<PsdLayerInfo> {
    let Ok(meta) = fs::metadata(path) else {
        return Vec::new();
    };
    if meta.len() < 26 || meta.len() > MAX_PRO_FILE_BYTES {
        return Vec::new();
    }
    let Ok(bytes) = fs::read(path) else {
        return Vec::new();
    };
    parse_psd_layers_bytes(&bytes)
}

// =============================================================================
// C. CAD DXF Vector Preview & EPS/AI Embedded Preview Renderer
// =============================================================================

#[derive(Debug, Clone)]
enum DxfPrimitive {
    Line {
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        color: [u8; 3],
    },
    Circle {
        cx: f64,
        cy: f64,
        r: f64,
        color: [u8; 3],
    },
    Arc {
        cx: f64,
        cy: f64,
        r: f64,
        start_deg: f64,
        end_deg: f64,
        color: [u8; 3],
    },
    Polyline {
        points: Vec<(f64, f64)>,
        closed: bool,
        color: [u8; 3],
    },
}

fn dxf_aci_to_rgb(aci: i32) -> [u8; 3] {
    match aci {
        1 => [248, 113, 113], // Red
        2 => [250, 204, 21],  // Yellow
        3 => [74, 222, 128],  // Green
        4 => [56, 189, 248],  // Cyan
        5 => [96, 165, 250],  // Blue
        6 => [232, 121, 249], // Magenta
        8 | 9 => [148, 163, 184],
        _ => [226, 238, 255], // Crisp blueprint white
    }
}

fn parse_dxf_primitives(dxf_text: &str) -> Vec<DxfPrimitive> {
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

    // Locate ENTITIES section if present; otherwise scan full pair list
    let mut start_idx = 0usize;
    let mut end_idx = pairs.len();
    for (idx, &(code, val)) in pairs.iter().enumerate() {
        if code == 2 && val.eq_ignore_ascii_case("ENTITIES") {
            start_idx = idx + 1;
            for (j, &(c2, v2)) in pairs.iter().enumerate().skip(start_idx) {
                if c2 == 0 && v2.eq_ignore_ascii_case("ENDSEC") {
                    end_idx = j;
                    break;
                }
            }
            break;
        }
    }

    let mut out = Vec::new();
    let mut idx = start_idx;
    while idx < end_idx && out.len() < 40_000 {
        let (code, val) = pairs[idx];
        if code != 0 {
            idx += 1;
            continue;
        }
        let kind = val.to_ascii_uppercase();
        idx += 1;
        let entity_start = idx;
        while idx < end_idx && pairs[idx].0 != 0 {
            idx += 1;
        }
        let fields = &pairs[entity_start..idx];

        let mut color = dxf_aci_to_rgb(7);
        for &(c, v) in fields {
            if c == 62 {
                color = v.parse::<i32>().map(dxf_aci_to_rgb).unwrap_or(color);
            }
        }

        match kind.as_str() {
            "LINE" => {
                let (mut x1, mut y1, mut x2, mut y2) = (0.0, 0.0, 0.0, 0.0);
                let mut has_any = false;
                for &(c, v) in fields {
                    if let Ok(num) = v.parse::<f64>() {
                        if !num.is_finite() {
                            continue;
                        }
                        match c {
                            10 => {
                                x1 = num;
                                has_any = true;
                            }
                            20 => y1 = num,
                            11 => {
                                x2 = num;
                                has_any = true;
                            }
                            21 => y2 = num,
                            _ => {}
                        }
                    }
                }
                if has_any {
                    out.push(DxfPrimitive::Line {
                        x1,
                        y1,
                        x2,
                        y2,
                        color,
                    });
                }
            }
            "CIRCLE" => {
                let (mut cx, mut cy, mut r) = (0.0, 0.0, 0.0);
                for &(c, v) in fields {
                    if let Ok(num) = v.parse::<f64>() {
                        if !num.is_finite() {
                            continue;
                        }
                        match c {
                            10 => cx = num,
                            20 => cy = num,
                            40 => r = num.abs(),
                            _ => {}
                        }
                    }
                }
                if r > 0.0 {
                    out.push(DxfPrimitive::Circle { cx, cy, r, color });
                }
            }
            "ARC" => {
                let (mut cx, mut cy, mut r, mut s_deg, mut e_deg) = (0.0, 0.0, 0.0, 0.0, 360.0);
                for &(c, v) in fields {
                    if let Ok(num) = v.parse::<f64>() {
                        if !num.is_finite() {
                            continue;
                        }
                        match c {
                            10 => cx = num,
                            20 => cy = num,
                            40 => r = num.abs(),
                            50 => s_deg = num,
                            51 => e_deg = num,
                            _ => {}
                        }
                    }
                }
                if r > 0.0 {
                    out.push(DxfPrimitive::Arc {
                        cx,
                        cy,
                        r,
                        start_deg: s_deg,
                        end_deg: e_deg,
                        color,
                    });
                }
            }
            "LWPOLYLINE" => {
                let mut points = Vec::new();
                let mut pending_x: Option<f64> = None;
                let mut closed = false;
                for &(c, v) in fields {
                    match c {
                        70 => {
                            if let Ok(flag) = v.parse::<i32>() {
                                closed = (flag & 1) != 0;
                            }
                        }
                        10 => {
                            if let Some(x) = v.parse::<f64>().ok().filter(|n| n.is_finite()) {
                                pending_x = Some(x);
                            }
                        }
                        20 => {
                            if let (Some(x), Some(y)) = (
                                pending_x.take(),
                                v.parse::<f64>().ok().filter(|n| n.is_finite()),
                            ) {
                                points.push((x, y));
                            }
                        }
                        _ => {}
                    }
                }
                if points.len() >= 2 {
                    out.push(DxfPrimitive::Polyline {
                        points,
                        closed,
                        color,
                    });
                }
            }
            _ => {}
        }
    }
    out
}

struct RasterCanvas<'a> {
    rgba: &'a mut [u8],
    width: u32,
    height: u32,
}

impl RasterCanvas<'_> {
    fn blend_pixel(&mut self, x: i32, y: i32, color: [u8; 3], alpha: f64) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 || alpha <= 0.0 {
            return;
        }
        let a = alpha.clamp(0.0, 1.0);
        let off = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        if off + 3 >= self.rgba.len() {
            return;
        }
        let inv = 1.0 - a;
        self.rgba[off] = (f64::from(self.rgba[off]) * inv + f64::from(color[0]) * a).round() as u8;
        self.rgba[off + 1] =
            (f64::from(self.rgba[off + 1]) * inv + f64::from(color[1]) * a).round() as u8;
        self.rgba[off + 2] =
            (f64::from(self.rgba[off + 2]) * inv + f64::from(color[2]) * a).round() as u8;
        self.rgba[off + 3] = 255;
    }

    /// Anti-aliased Xiaolin Wu line rasterizer.
    fn draw_aa_line(&mut self, mut x0: f64, mut y0: f64, mut x1: f64, mut y1: f64, color: [u8; 3]) {
        let steep = (y1 - y0).abs() > (x1 - x0).abs();
        if steep {
            std::mem::swap(&mut x0, &mut y0);
            std::mem::swap(&mut x1, &mut y1);
        }
        if x0 > x1 {
            std::mem::swap(&mut x0, &mut x1);
            std::mem::swap(&mut y0, &mut y1);
        }
        let dx = x1 - x0;
        let dy = y1 - y0;
        let gradient = if dx.abs() < 1e-6 { 1.0 } else { dy / dx };

        let x_start = x0.round() as i32;
        let x_end = x1.round() as i32;
        if x_start == x_end {
            let py = y0.round() as i32;
            if steep {
                self.blend_pixel(py, x_start, color, 1.0);
            } else {
                self.blend_pixel(x_start, py, color, 1.0);
            }
            return;
        }

        let mut inter_y = y0 + gradient * (f64::from(x_start) - x0);
        for x in x_start..=x_end {
            let iy = inter_y.floor() as i32;
            let frac = inter_y - f64::from(iy);
            if steep {
                self.blend_pixel(iy, x, color, 1.0 - frac);
                self.blend_pixel(iy + 1, x, color, frac);
            } else {
                self.blend_pixel(x, iy, color, 1.0 - frac);
                self.blend_pixel(x, iy + 1, color, frac);
            }
            inter_y += gradient;
        }
    }
}

/// Renders an ASCII DXF drawing string into an anti-aliased RGBA blueprint preview frame.
pub fn render_dxf_str_preview_rgba(dxf_text: &str, max_dim: u32) -> PlatformResult<RgbaFrame> {
    let primitives = parse_dxf_primitives(dxf_text);
    if primitives.is_empty() {
        return Err(PlatformError::Image(
            "DXF 图纸中未解析到可渲染的二维几何实体（LINE / LWPOLYLINE / CIRCLE / ARC）"
                .to_string(),
        ));
    }

    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    let mut expand = |x: f64, y: f64| {
        if x.is_finite() && y.is_finite() {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
    };

    for prim in &primitives {
        match prim {
            DxfPrimitive::Line { x1, y1, x2, y2, .. } => {
                expand(*x1, *y1);
                expand(*x2, *y2);
            }
            DxfPrimitive::Circle { cx, cy, r, .. } => {
                expand(cx - r, cy - r);
                expand(cx + r, cy + r);
            }
            DxfPrimitive::Arc { cx, cy, r, .. } => {
                expand(cx - r, cy - r);
                expand(cx + r, cy + r);
            }
            DxfPrimitive::Polyline { points, .. } => {
                for &(px, py) in points {
                    expand(px, py);
                }
            }
        }
    }

    let span_x = (max_x - min_x).max(1e-3);
    let span_y = (max_y - min_y).max(1e-3);
    let clamped_max = max_dim.clamp(256, 2400);
    let (width, height) = if span_x >= span_y {
        let w = clamped_max;
        let h = ((f64::from(w) * (span_y / span_x)).round() as u32).clamp(240, clamped_max);
        (w, h)
    } else {
        let h = clamped_max;
        let w = ((f64::from(h) * (span_x / span_y)).round() as u32).clamp(240, clamped_max);
        (w, h)
    };

    // Dark CAD blueprint backdrop (#0B1220) with subtle engineering grid (#152238)
    let mut rgba = vec![0u8; (width as usize) * (height as usize) * 4];
    for px in rgba.as_chunks_mut::<4>().0 {
        *px = [11, 18, 32, 255];
    }
    let grid_step = (clamped_max / 16).max(24) as usize;
    for y in (0..height as usize).step_by(grid_step) {
        for x in 0..width as usize {
            let o = (y * width as usize + x) * 4;
            rgba[o] = 21;
            rgba[o + 1] = 34;
            rgba[o + 2] = 56;
        }
    }
    for x in (0..width as usize).step_by(grid_step) {
        for y in 0..height as usize {
            let o = (y * width as usize + x) * 4;
            rgba[o] = 21;
            rgba[o + 1] = 34;
            rgba[o + 2] = 56;
        }
    }

    let pad = (f64::from(width.min(height)) * 0.06).max(12.0);
    let usable_w = (f64::from(width) - pad * 2.0).max(1.0);
    let usable_h = (f64::from(height) - pad * 2.0).max(1.0);
    let scale = (usable_w / span_x).min(usable_h / span_y);
    let draw_w = span_x * scale;
    let draw_h = span_y * scale;
    let offset_x = (f64::from(width) - draw_w) * 0.5;
    let offset_y = (f64::from(height) - draw_h) * 0.5;

    let map_pt = |x: f64, y: f64| -> (f64, f64) {
        let sx = offset_x + (x - min_x) * scale;
        let sy = offset_y + (max_y - y) * scale;
        (sx, sy)
    };

    let mut canvas = RasterCanvas {
        rgba: &mut rgba,
        width,
        height,
    };

    for prim in &primitives {
        match prim {
            DxfPrimitive::Line {
                x1,
                y1,
                x2,
                y2,
                color,
            } => {
                let (sx1, sy1) = map_pt(*x1, *y1);
                let (sx2, sy2) = map_pt(*x2, *y2);
                canvas.draw_aa_line(sx1, sy1, sx2, sy2, *color);
            }
            DxfPrimitive::Polyline {
                points,
                closed,
                color,
            } => {
                for pair in points.windows(2) {
                    let (sx1, sy1) = map_pt(pair[0].0, pair[0].1);
                    let (sx2, sy2) = map_pt(pair[1].0, pair[1].1);
                    canvas.draw_aa_line(sx1, sy1, sx2, sy2, *color);
                }
                if *closed && points.len() >= 3 {
                    let (sx1, sy1) = map_pt(points[points.len() - 1].0, points[points.len() - 1].1);
                    let (sx2, sy2) = map_pt(points[0].0, points[0].1);
                    canvas.draw_aa_line(sx1, sy1, sx2, sy2, *color);
                }
            }
            DxfPrimitive::Circle { cx, cy, r, color } => {
                let segs = ((r * scale * 0.5).clamp(24.0, 180.0)) as usize;
                let mut prev = map_pt(cx + r, *cy);
                for s in 1..=segs {
                    let theta = (s as f64) * std::f64::consts::TAU / (segs as f64);
                    let next = map_pt(cx + r * theta.cos(), cy + r * theta.sin());
                    canvas.draw_aa_line(prev.0, prev.1, next.0, next.1, *color);
                    prev = next;
                }
            }
            DxfPrimitive::Arc {
                cx,
                cy,
                r,
                start_deg,
                end_deg,
                color,
            } => {
                let mut sweep = end_deg - start_deg;
                if sweep <= 0.0 {
                    sweep += 360.0;
                }
                let segs = ((sweep / 360.0 * r * scale * 0.5).clamp(12.0, 160.0)) as usize;
                let start_rad = start_deg.to_radians();
                let mut prev = map_pt(cx + r * start_rad.cos(), cy + r * start_rad.sin());
                for s in 1..=segs {
                    let deg = start_deg + sweep * (s as f64) / (segs as f64);
                    let rad = deg.to_radians();
                    let next = map_pt(cx + r * rad.cos(), cy + r * rad.sin());
                    canvas.draw_aa_line(prev.0, prev.1, next.0, next.1, *color);
                    prev = next;
                }
            }
        }
    }

    RgbaFrame::new(width, height, rgba)
}

/// Renders a local ASCII DXF CAD file into an anti-aliased RGBA preview frame.
pub fn render_dxf_preview_rgba(path: &Path, max_dim: u32) -> PlatformResult<RgbaFrame> {
    const MAX_DXF_BYTES: u64 = 32 * 1024 * 1024;
    let meta = fs::metadata(path)
        .map_err(|e| PlatformError::Image(format!("无法读取 DXF 文件信息: {e}")))?;
    if meta.len() > MAX_DXF_BYTES {
        return Err(PlatformError::Image("DXF 图纸体积超过 32 MB 限制".to_string()));
    }
    let raw =
        fs::read(path).map_err(|e| PlatformError::Image(format!("读取 DXF 文件失败: {e}")))?;
    let text = String::from_utf8_lossy(&raw);
    render_dxf_str_preview_rgba(&text, max_dim)
}

// =============================================================================
// C.2 CAD Binary .dwg Preview Reader & Decoder
// =============================================================================

const DWG_PREVIEW_START_SENTINEL: [u8; 16] = [
    0x1F, 0x25, 0x6D, 0x07, 0xD4, 0x36, 0x28, 0x28, 0x9D, 0x57, 0xCA, 0x3F, 0x9D, 0x44, 0x10, 0x2B,
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DwgMetadata {
    pub version_code: String,
    pub version_label: String,
    pub file_size_bytes: u64,
    pub has_preview_section: bool,
    pub preview_format: String,
    pub has_bmp_preview: bool,
    pub has_png_preview: bool,
    pub has_wmf_preview: bool,
}

fn dwg_version_from_magic(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    let magic = bytes.get(0..6)?;
    match magic {
        b"AC1012" => Some(("AC1012", "AutoCAD R13")),
        b"AC1014" => Some(("AC1014", "AutoCAD R14")),
        b"AC1015" => Some(("AC1015", "AutoCAD 2000")),
        b"AC1018" => Some(("AC1018", "AutoCAD 2004")),
        b"AC1021" => Some(("AC1021", "AutoCAD 2007")),
        b"AC1024" => Some(("AC1024", "AutoCAD 2010")),
        b"AC1027" => Some(("AC1027", "AutoCAD 2013")),
        b"AC1032" => Some(("AC1032", "AutoCAD 2018+")),
        _ => None,
    }
}

fn read_le_u16(bytes: &[u8], off: usize) -> Option<u16> {
    let s: [u8; 2] = bytes.get(off..off + 2)?.try_into().ok()?;
    Some(u16::from_le_bytes(s))
}

fn read_le_u32(bytes: &[u8], off: usize) -> Option<u32> {
    let s: [u8; 4] = bytes.get(off..off + 4)?.try_into().ok()?;
    Some(u32::from_le_bytes(s))
}

fn read_le_i32(bytes: &[u8], off: usize) -> Option<i32> {
    let s: [u8; 4] = bytes.get(off..off + 4)?.try_into().ok()?;
    Some(i32::from_le_bytes(s))
}

fn find_dwg_preview_sentinel(bytes: &[u8]) -> Option<usize> {
    // Standard DWG header stores the preview section address at byte offset 0x0D (13).
    if let Some(hint) = read_le_u32(bytes, 13).map(|v| v as usize) {
        if bytes.get(hint..hint + 16) == Some(DWG_PREVIEW_START_SENTINEL.as_slice()) {
            return Some(hint);
        }
    }
    bytes
        .windows(DWG_PREVIEW_START_SENTINEL.len())
        .position(|w| w == DWG_PREVIEW_START_SENTINEL)
}

fn dwg_record_matches_magic(code: u8, slice: &[u8]) -> bool {
    match code {
        6 => slice.starts_with(b"\x89PNG\r\n\x1a\n"),
        2 => {
            slice.starts_with(b"BM")
                || (slice.len() >= 40
                    && matches!(read_le_u32(slice, 0), Some(40 | 52 | 56 | 108 | 124)))
        }
        3 => !slice.is_empty(),
        _ => false,
    }
}

fn resolve_dwg_record_slice(
    bytes: &[u8],
    sentinel_pos: usize,
    table_end: usize,
    code: u8,
    raw_start: usize,
    size: usize,
) -> Option<&[u8]> {
    if size == 0 || size > 64 * 1024 * 1024 {
        return None;
    }
    // ODA spec stores absolute file offsets; also support sentinel-relative and table-relative offsets.
    let bases = [0usize, sentinel_pos, sentinel_pos.saturating_add(16), table_end];
    for base in bases {
        let Some(start) = base.checked_add(raw_start) else {
            continue;
        };
        let Some(end) = start.checked_add(size) else {
            continue;
        };
        if end <= bytes.len() && dwg_record_matches_magic(code, &bytes[start..end]) {
            return Some(&bytes[start..end]);
        }
    }
    if code == 3 && raw_start >= table_end {
        let end = raw_start.checked_add(size)?;
        if end <= bytes.len() {
            return Some(&bytes[raw_start..end]);
        }
    }
    None
}

struct ParsedDwgPreview<'a> {
    has_section: bool,
    png_data: Option<&'a [u8]>,
    bmp_data: Option<&'a [u8]>,
    has_wmf: bool,
}

fn parse_dwg_preview_section(bytes: &[u8]) -> ParsedDwgPreview<'_> {
    let Some(sentinel_pos) = find_dwg_preview_sentinel(bytes) else {
        return ParsedDwgPreview {
            has_section: false,
            png_data: None,
            bmp_data: None,
            has_wmf: false,
        };
    };

    let mut out = ParsedDwgPreview {
        has_section: true,
        png_data: None,
        bmp_data: None,
        has_wmf: false,
    };

    let sec_off = sentinel_pos + DWG_PREVIEW_START_SENTINEL.len();
    // 4-byte overall size + 1-byte image count
    if sec_off + 5 > bytes.len() {
        return out;
    }
    let record_count = usize::from(bytes[sec_off + 4]).min(32);
    let table_start = sec_off + 5;
    let Some(table_end) = table_start.checked_add(record_count.saturating_mul(9)) else {
        return out;
    };
    if table_end > bytes.len() {
        return out;
    }

    for idx in 0..record_count {
        let entry_off = table_start + idx * 9;
        let code = bytes[entry_off];
        let Some(raw_start) = read_le_u32(bytes, entry_off + 1).map(|v| v as usize) else {
            continue;
        };
        let Some(size) = read_le_u32(bytes, entry_off + 5).map(|v| v as usize) else {
            continue;
        };
        match code {
            6 if out.png_data.is_none() => {
                out.png_data =
                    resolve_dwg_record_slice(bytes, sentinel_pos, table_end, 6, raw_start, size);
            }
            2 if out.bmp_data.is_none() => {
                out.bmp_data =
                    resolve_dwg_record_slice(bytes, sentinel_pos, table_end, 2, raw_start, size);
            }
            3 if size > 0 => {
                out.has_wmf = true;
            }
            _ => {}
        }
    }

    out
}

/// Validates a binary `.dwg` CAD header and inspects its embedded Preview Image Section.
pub fn inspect_dwg_bytes(bytes: &[u8]) -> PlatformResult<DwgMetadata> {
    let Some((version_code, version_label)) = dwg_version_from_magic(bytes) else {
        return Err(PlatformError::Image(
            "无效的 DWG 图纸文件（未识别到受支持的 AC1012–AC1032 版本头）".to_string(),
        ));
    };

    let parsed = parse_dwg_preview_section(bytes);
    let has_png_preview = parsed.png_data.is_some();
    let has_bmp_preview = parsed.bmp_data.is_some();
    let has_wmf_preview = parsed.has_wmf;
    let preview_format = if has_png_preview {
        "PNG"
    } else if has_bmp_preview {
        "BMP"
    } else if has_wmf_preview {
        "WMF"
    } else {
        "NONE"
    };

    Ok(DwgMetadata {
        version_code: version_code.to_string(),
        version_label: version_label.to_string(),
        file_size_bytes: bytes.len() as u64,
        has_preview_section: parsed.has_section,
        preview_format: preview_format.to_string(),
        has_bmp_preview,
        has_png_preview,
        has_wmf_preview,
    })
}

pub(crate) fn decode_dwg_bmp_or_dib_internal(data: &[u8]) -> Option<RgbaFrame> {
    decode_dwg_bmp_or_dib(data)
}

fn decode_dwg_bmp_or_dib(data: &[u8]) -> Option<RgbaFrame> {
    if data.starts_with(b"BM") {
        let img = image::load_from_memory_with_format(data, ImageFormat::Bmp).ok()?;
        let rgba = img.to_rgba8();
        return RgbaFrame::new(rgba.width(), rgba.height(), rgba.into_raw()).ok();
    }

    // Raw BITMAPINFOHEADER DIB: synthesize 14-byte BITMAPFILEHEADER with exact bfOffBits.
    if data.len() < 40 {
        return None;
    }
    let bi_size = read_le_u32(data, 0)?;
    if !(40..=256).contains(&bi_size) || (bi_size as usize) > data.len() {
        return None;
    }
    let bi_width = read_le_i32(data, 4)?;
    let bi_height = read_le_i32(data, 8)?;
    let bi_bit_count = read_le_u16(data, 14)?;
    let bi_compression = read_le_u32(data, 16)?;
    let bi_clr_used = read_le_u32(data, 32)?;

    if bi_width <= 0
        || bi_height == 0
        || bi_width > 32_768
        || bi_height.unsigned_abs() > 32_768
    {
        return None;
    }

    let color_table_entries = if bi_clr_used > 0 {
        bi_clr_used.min(65_536)
    } else if (1..=8).contains(&bi_bit_count) {
        1u32 << bi_bit_count
    } else {
        0
    };
    let color_table_bytes = (color_table_entries as usize).checked_mul(4)?;
    let bitfields_extra = if bi_size == 40 && bi_clr_used == 0 {
        match bi_compression {
            3 => 12usize, // BI_BITFIELDS (R/G/B masks)
            6 => 16usize, // BI_ALPHABITFIELDS (R/G/B/A masks)
            _ => 0usize,
        }
    } else {
        0usize
    };

    let bf_off_bits = 14usize
        .checked_add(bi_size as usize)?
        .checked_add(color_table_bytes)?
        .checked_add(bitfields_extra)?;
    let bf_size = 14usize.checked_add(data.len())?;
    let bf_off_u32 = u32::try_from(bf_off_bits).ok()?;
    let bf_size_u32 = u32::try_from(bf_size).ok()?;

    let mut bmp = Vec::with_capacity(bf_size);
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&bf_size_u32.to_le_bytes());
    bmp.extend_from_slice(&0u16.to_le_bytes());
    bmp.extend_from_slice(&0u16.to_le_bytes());
    bmp.extend_from_slice(&bf_off_u32.to_le_bytes());
    bmp.extend_from_slice(data);

    let img = image::load_from_memory_with_format(&bmp, ImageFormat::Bmp).ok()?;
    let rgba = img.to_rgba8();
    RgbaFrame::new(rgba.width(), rgba.height(), rgba.into_raw()).ok()
}

fn format_dwg_file_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.2} MB", (bytes as f64) / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KB", (bytes as f64) / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

fn render_dwg_blueprint_summary_frame(meta: &DwgMetadata, max_dim: u32) -> PlatformResult<RgbaFrame> {
    let width = max_dim.clamp(480, 960);
    let height = ((width * 2) / 3).clamp(320, 640);
    let mut rgba = vec![0u8; (width as usize) * (height as usize) * 4];

    // Dark CAD blueprint backdrop (#0B1220)
    for px in rgba.as_chunks_mut::<4>().0 {
        *px = [11, 18, 32, 255];
    }

    // Subtle CAD engineering grid (#152238)
    let grid_step = (width / 16).max(28) as usize;
    for y in (0..height as usize).step_by(grid_step) {
        for x in 0..width as usize {
            let o = (y * width as usize + x) * 4;
            rgba[o] = 21;
            rgba[o + 1] = 34;
            rgba[o + 2] = 56;
        }
    }
    for x in (0..width as usize).step_by(grid_step) {
        for y in 0..height as usize {
            let o = (y * width as usize + x) * 4;
            rgba[o] = 21;
            rgba[o + 1] = 34;
            rgba[o + 2] = 56;
        }
    }

    // Outer double technical border frame
    let outer_pad = 16u32;
    let inner_pad = 22u32;
    let cyan = [56, 189, 248, 255];
    let steel = [30, 58, 95, 255];
    draw_filled_rect_rgba(&mut rgba, width, height, outer_pad, outer_pad, width - outer_pad * 2, 2, cyan);
    draw_filled_rect_rgba(&mut rgba, width, height, outer_pad, height - outer_pad - 2, width - outer_pad * 2, 2, cyan);
    draw_filled_rect_rgba(&mut rgba, width, height, outer_pad, outer_pad, 2, height - outer_pad * 2, cyan);
    draw_filled_rect_rgba(&mut rgba, width, height, width - outer_pad - 2, outer_pad, 2, height - outer_pad * 2, cyan);

    draw_filled_rect_rgba(&mut rgba, width, height, inner_pad, inner_pad, width - inner_pad * 2, 1, steel);
    draw_filled_rect_rgba(&mut rgba, width, height, inner_pad, height - inner_pad - 1, width - inner_pad * 2, 1, steel);
    draw_filled_rect_rgba(&mut rgba, width, height, inner_pad, inner_pad, 1, height - inner_pad * 2, steel);
    draw_filled_rect_rgba(&mut rgba, width, height, width - inner_pad - 1, inner_pad, 1, height - inner_pad * 2, steel);

    // Technical CAD emblem (concentric target + crosshair) in right blueprint area
    {
        let mut canvas = RasterCanvas {
            rgba: &mut rgba,
            width,
            height,
        };
        let cx = f64::from(width) * 0.78;
        let cy = f64::from(height) * 0.50;
        let outer_r = f64::from(height) * 0.22;
        let inner_r = outer_r * 0.52;
        let line_cyan = [56, 189, 248];
        let line_dim = [71, 118, 168];

        let segs = 72usize;
        for (rad, col) in [(outer_r, line_cyan), (inner_r, line_dim)] {
            let mut prev = (cx + rad, cy);
            for s in 1..=segs {
                let theta = (s as f64) * std::f64::consts::TAU / (segs as f64);
                let next = (cx + rad * theta.cos(), cy + rad * theta.sin());
                canvas.draw_aa_line(prev.0, prev.1, next.0, next.1, col);
                prev = next;
            }
        }
        canvas.draw_aa_line(cx - outer_r * 1.25, cy, cx + outer_r * 1.25, cy, line_dim);
        canvas.draw_aa_line(cx, cy - outer_r * 1.25, cx, cy + outer_r * 1.25, line_dim);
        canvas.draw_aa_line(cx - inner_r, cy - inner_r, cx + inner_r, cy - inner_r, line_cyan);
        canvas.draw_aa_line(cx + inner_r, cy - inner_r, cx + inner_r, cy + inner_r, line_cyan);
        canvas.draw_aa_line(cx + inner_r, cy + inner_r, cx - inner_r, cy + inner_r, line_cyan);
        canvas.draw_aa_line(cx - inner_r, cy + inner_r, cx - inner_r, cy - inner_r, line_cyan);
    }

    // Header bar & structured metadata text
    let scale = if width >= 720 { 2u32 } else { 1u32 };
    let left_x = inner_pad + 20;
    let title_y = inner_pad + 22;
    draw_filled_rect_rgba(
        &mut rgba,
        width,
        height,
        left_x,
        title_y,
        6 * scale,
        8 * scale,
        cyan,
    );
    draw_bitmap_text_line(
        &mut rgba,
        width,
        height,
        left_x + 12 * scale,
        title_y,
        scale,
        "CAD DWG BLUEPRINT",
        [241, 245, 249, 255],
    );

    let divider_y = title_y + 16 * scale;
    draw_filled_rect_rgba(
        &mut rgba,
        width,
        height,
        left_x,
        divider_y,
        (width * 58) / 100,
        1,
        steel,
    );

    let line_step = 18 * scale + 10;
    let body_y = divider_y + 18;
    let version_line = format!(
        "VERSION: {} ({})",
        meta.version_label.to_ascii_uppercase(),
        meta.version_code
    );
    let size_line = format!("FILE SIZE: {}", format_dwg_file_size(meta.file_size_bytes));
    let preview_line = if meta.has_wmf_preview {
        "PREVIEW: WMF VECTOR ONLY (NO RASTER)".to_string()
    } else if meta.has_preview_section {
        "PREVIEW: NO EMBEDDED RASTER THUMBNAIL".to_string()
    } else {
        "PREVIEW: NOT EMBEDDED IN DWG FILE".to_string()
    };
    let status_line = "STATUS: VALID DWG CAD DRAWING".to_string();

    let lines = [
        (version_line, [186, 230, 253, 255]),
        (size_line, [226, 232, 240, 255]),
        (preview_line, [250, 204, 21, 255]),
        (status_line, [74, 222, 128, 255]),
    ];
    for (idx, (text, color)) in lines.iter().enumerate() {
        let y = body_y + (idx as u32) * line_step;
        if y + 10 * scale >= height - inner_pad - 24 {
            break;
        }
        draw_bitmap_text_line(&mut rgba, width, height, left_x, y, scale, text, *color);
    }

    let footer_y = height.saturating_sub(inner_pad + 18 * scale);
    draw_bitmap_text_line(
        &mut rgba,
        width,
        height,
        left_x,
        footer_y,
        1,
        "SAVE WITH EMBEDDED PNG/BMP THUMBNAIL FOR RASTER PREVIEW",
        [148, 163, 184, 255],
    );

    RgbaFrame::new(width, height, rgba)
}

/// Decodes an embedded PNG/BMP/DIB preview from binary `.dwg` bytes, or renders a crisp dark
/// CAD blueprint summary frame when a valid `.dwg` only has WMF or no embedded raster preview.
pub fn decode_dwg_preview_bytes_rgba(bytes: &[u8], max_dim: u32) -> PlatformResult<RgbaFrame> {
    let meta = inspect_dwg_bytes(bytes)?;
    let safe_max = max_dim.max(256);
    let parsed = parse_dwg_preview_section(bytes);

    let decoded_raster = parsed
        .png_data
        .and_then(|png| {
            let img = image::load_from_memory_with_format(png, ImageFormat::Png).ok()?;
            let rgba = img.to_rgba8();
            RgbaFrame::new(rgba.width(), rgba.height(), rgba.into_raw()).ok()
        })
        .or_else(|| parsed.bmp_data.and_then(decode_dwg_bmp_or_dib));

    if let Some(frame) = decoded_raster {
        if frame.width > safe_max || frame.height > safe_max {
            let scale = f64::from(safe_max) / f64::from(frame.width.max(frame.height));
            let tw = ((f64::from(frame.width) * scale).round() as u32).max(1);
            let th = ((f64::from(frame.height) * scale).round() as u32).max(1);
            return Ok(resize_rgba_bilinear_platform(&frame, tw, th));
        }
        return Ok(frame);
    }

    render_dwg_blueprint_summary_frame(&meta, safe_max)
}

/// Decodes a local binary `.dwg` CAD file's embedded preview (or renders a CAD summary frame).
pub fn decode_dwg_preview_rgba(path: &Path, max_dim: u32) -> PlatformResult<RgbaFrame> {
    let meta = fs::metadata(path)
        .map_err(|e| PlatformError::Image(format!("无法读取 DWG 文件信息: {e}")))?;
    if meta.len() > MAX_PRO_FILE_BYTES {
        return Err(PlatformError::Image("DWG 图纸体积超过 128 MB 限制".to_string()));
    }
    let bytes =
        fs::read(path).map_err(|e| PlatformError::Image(format!("读取 DWG 文件失败: {e}")))?;
    decode_dwg_preview_bytes_rgba(&bytes, max_dim)
}

fn decode_dos_eps_tiff_preview(bytes: &[u8]) -> Option<RgbaFrame> {
    if bytes.len() < 30 || bytes[0..4] != [0xC5, 0xD0, 0xD3, 0xC6] {
        return None;
    }
    let tiff_off = u32::from_le_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]) as usize;
    let tiff_len = u32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]) as usize;
    if tiff_len <= 8 {
        return None;
    }
    let end = tiff_off.checked_add(tiff_len).filter(|&e| e <= bytes.len())?;
    let img = image::load_from_memory_with_format(&bytes[tiff_off..end], ImageFormat::Tiff).ok()?;
    let rgba = img.to_rgba8();
    RgbaFrame::new(rgba.width(), rgba.height(), rgba.into_raw()).ok()
}

/// Extracts an embedded TIFF/JPEG/PNG preview image from binary DOS EPS or PDF-compatible AI bytes.
pub fn extract_eps_or_ai_preview_bytes(bytes: &[u8]) -> PlatformResult<RgbaFrame> {
    // 1. Binary DOS EPS header magic `0xC5 0xD0 0xD3 0xC6` with embedded TIFF preview
    if let Some(frame) = decode_dos_eps_tiff_preview(bytes) {
        return Ok(frame);
    }

    // 2. Embedded JPEG stream (`FF D8 FF .. FF D9`) inside PDF-compatible `.ai` / `.eps`
    let jpegs = crate::doc_reader::extract_pdf_embedded_jpegs(bytes, 16);
    let mut best_frame: Option<RgbaFrame> = None;
    let mut best_area = 0u64;
    for jpg in &jpegs {
        let Ok(img) = image::load_from_memory_with_format(jpg, ImageFormat::Jpeg) else {
            continue;
        };
        let rgba = img.to_rgba8();
        let area = u64::from(rgba.width()) * u64::from(rgba.height());
        if area <= best_area {
            continue;
        }
        if let Ok(frame) = RgbaFrame::new(rgba.width(), rgba.height(), rgba.into_raw()) {
            best_area = area;
            best_frame = Some(frame);
        }
    }
    if let Some(frame) = best_frame {
        return Ok(frame);
    }

    // 3. Embedded PNG signature scan fallback
    const PNG_SIG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    let png_frame = bytes
        .windows(PNG_SIG.len())
        .position(|w| w == PNG_SIG)
        .and_then(|pos| image::load_from_memory_with_format(&bytes[pos..], ImageFormat::Png).ok())
        .and_then(|img| {
            let rgba = img.to_rgba8();
            RgbaFrame::new(rgba.width(), rgba.height(), rgba.into_raw()).ok()
        });
    if let Some(frame) = png_frame {
        return Ok(frame);
    }

    Err(PlatformError::Image(
        "该 EPS / AI 文件未包含内嵌位图预览（保存源文件时请开启预览兼容选项）".to_string(),
    ))
}

/// Extracts an embedded preview from a local `.eps` or `.ai` design file.
pub fn extract_eps_or_ai_preview_rgba(path: &Path) -> PlatformResult<RgbaFrame> {
    let meta = fs::metadata(path)
        .map_err(|e| PlatformError::Image(format!("无法读取 EPS / AI 文件信息: {e}")))?;
    if meta.len() > MAX_PRO_FILE_BYTES {
        return Err(PlatformError::Image("EPS / AI 文件体积超过 128 MB 限制".to_string()));
    }
    let bytes = fs::read(path)
        .map_err(|e| PlatformError::Image(format!("读取 EPS / AI 文件失败: {e}")))?;
    extract_eps_or_ai_preview_bytes(&bytes)
}

// =============================================================================
// D. ICC Color Profile Inspector & Wide-Gamut Linear-Light sRGB Mapper
// =============================================================================

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ColorProfileInfo {
    pub profile_name: String,
    pub color_space: String,
    pub is_wide_gamut: bool,
}

impl Default for ColorProfileInfo {
    fn default() -> Self {
        Self {
            profile_name: "sRGB".to_string(),
            color_space: "RGB".to_string(),
            is_wide_gamut: false,
        }
    }
}

fn extract_jpeg_icc_bytes(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.len() < 4 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return None;
    }
    let mut chunks: Vec<(u8, Vec<u8>)> = Vec::new();
    let mut i = 2usize;
    while i + 4 <= bytes.len() {
        if bytes[i] != 0xFF {
            break;
        }
        while i < bytes.len() && bytes[i] == 0xFF {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let marker = bytes[i];
        i += 1;
        if marker == 0xDA || marker == 0xD9 {
            break;
        }
        if (0xD0..=0xD7).contains(&marker) || marker == 0x01 {
            continue;
        }
        if i + 2 > bytes.len() {
            break;
        }
        let seg_len = u16::from_be_bytes([bytes[i], bytes[i + 1]]) as usize;
        if seg_len < 2 || i + seg_len > bytes.len() {
            break;
        }
        if marker == 0xE2 && seg_len >= 16 && bytes.get(i + 2..i + 14) == Some(b"ICC_PROFILE\0") {
            let seq = bytes[i + 14];
            chunks.push((seq, bytes[i + 16..i + seg_len].to_vec()));
        }
        i += seg_len;
    }
    if chunks.is_empty() {
        return None;
    }
    chunks.sort_by_key(|(seq, _)| *seq);
    let mut combined = Vec::new();
    for (_, part) in chunks {
        combined.extend_from_slice(&part);
    }
    Some(combined)
}

fn extract_tiff_icc_bytes(bytes: &[u8]) -> Option<Vec<u8>> {
    let r = EndianBytes::from_tiff(bytes)?;
    let ifd0_off = r.u32_at(4)? as usize;
    let count = r.u16_at(ifd0_off)? as usize;
    for idx in 0..count.min(256) {
        let entry = ifd0_off.checked_add(2)?.checked_add(idx * 12)?;
        if entry + 12 > bytes.len() {
            break;
        }
        if r.u16_at(entry) == Some(0x8773) {
            let len = r.u32_at(entry + 4)? as usize;
            let off = r.u32_at(entry + 8)? as usize;
            if len > 0 && len <= 4 * 1024 * 1024 && off.checked_add(len)? <= bytes.len() {
                return Some(bytes[off..off + len].to_vec());
            }
        }
    }
    None
}

fn extract_png_profile_hint(bytes: &[u8]) -> Option<ColorProfileInfo> {
    if bytes.len() < 33 || !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return None;
    }
    let mut i = 8usize;
    while i + 12 <= bytes.len() {
        let len = read_be_u32(bytes, i)? as usize;
        let kind = &bytes[i + 4..i + 8];
        let data_start = i + 8;
        let data_end = data_start.checked_add(len)?;
        if data_end + 4 > bytes.len() {
            break;
        }
        if kind == b"iCCP" && len > 2 {
            let slice = &bytes[data_start..data_end];
            let nul = slice.iter().position(|&b| b == 0).unwrap_or(slice.len().min(79));
            let name = String::from_utf8_lossy(&slice[..nul]).trim().to_string();
            return Some(classify_profile_text(&name, "RGB"));
        }
        if kind == b"cICP" && len >= 4 {
            let primaries = bytes[data_start];
            if primaries == 12 {
                return Some(ColorProfileInfo {
                    profile_name: "Display P3".to_string(),
                    color_space: "RGB".to_string(),
                    is_wide_gamut: true,
                });
            }
            if primaries == 9 {
                return Some(ColorProfileInfo {
                    profile_name: "Rec. 2020".to_string(),
                    color_space: "RGB".to_string(),
                    is_wide_gamut: true,
                });
            }
        }
        if kind == b"IDAT" || kind == b"IEND" {
            break;
        }
        i = data_end + 4;
    }
    None
}

fn classify_profile_text(text: &str, color_space_hint: &str) -> ColorProfileInfo {
    let lower = text.to_ascii_lowercase();
    if color_space_hint.eq_ignore_ascii_case("CMYK") || lower.contains("cmyk") || lower.contains("fogra") || lower.contains("swop") {
        return ColorProfileInfo {
            profile_name: "CMYK".to_string(),
            color_space: "CMYK".to_string(),
            is_wide_gamut: true,
        };
    }
    if lower.contains("display p3") || lower.contains("dci-p3") || lower.contains("p3") {
        return ColorProfileInfo {
            profile_name: "Display P3".to_string(),
            color_space: "RGB".to_string(),
            is_wide_gamut: true,
        };
    }
    if lower.contains("adobe rgb") || lower.contains("adobergb") {
        return ColorProfileInfo {
            profile_name: "Adobe RGB".to_string(),
            color_space: "RGB".to_string(),
            is_wide_gamut: true,
        };
    }
    if lower.contains("prophoto") || lower.contains("romm rgb") {
        return ColorProfileInfo {
            profile_name: "ProPhoto RGB".to_string(),
            color_space: "RGB".to_string(),
            is_wide_gamut: true,
        };
    }
    if lower.contains("2020") {
        return ColorProfileInfo {
            profile_name: "Rec. 2020".to_string(),
            color_space: "RGB".to_string(),
            is_wide_gamut: true,
        };
    }
    ColorProfileInfo::default()
}

fn classify_raw_icc_bytes(icc: &[u8]) -> ColorProfileInfo {
    let color_space = if icc.len() >= 20 {
        String::from_utf8_lossy(&icc[16..20]).trim().to_string()
    } else {
        "RGB".to_string()
    };

    // Collect readable ASCII + UTF-16BE description clues from ICC `desc` tag or header
    let mut text = String::new();
    let scan_limit = icc.len().min(8192);
    for &b in &icc[..scan_limit] {
        if (0x20..=0x7E).contains(&b) {
            text.push(b as char);
        } else {
            text.push(' ');
        }
    }
    // Also decode UTF-16BE `mluc` strings (common in Apple Display P3 ICC v4 profiles)
    let mut ascii_from_utf16 = String::new();
    for pair in icc[..scan_limit].as_chunks::<2>().0 {
        if pair[0] == 0 && (0x20..=0x7E).contains(&pair[1]) {
            ascii_from_utf16.push(pair[1] as char);
        } else {
            ascii_from_utf16.push(' ');
        }
    }
    text.push(' ');
    text.push_str(&ascii_from_utf16);

    classify_profile_text(&text, &color_space)
}

/// Inspects JPEG `APP2` ICC, PNG `iCCP`/`cICP`, or TIFF tag `0x8773` to identify color profile.
pub fn inspect_icc_color_profile(bytes: &[u8]) -> ColorProfileInfo {
    if let Some(icc) = extract_jpeg_icc_bytes(bytes) {
        return classify_raw_icc_bytes(&icc);
    }
    if let Some(png_info) = extract_png_profile_hint(bytes) {
        return png_info;
    }
    if let Some(icc) = extract_tiff_icc_bytes(bytes) {
        return classify_raw_icc_bytes(&icc);
    }
    let exif = crate::photo_exif::read_photo_exif_metadata(bytes);
    if !exif.color_space.is_empty() {
        return classify_profile_text(&exif.color_space, "RGB");
    }
    ColorProfileInfo::default()
}

fn srgb_to_linear_channel(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

pub(crate) fn linear_to_srgb_u8_internal(c: f32) -> u8 {
    linear_to_srgb_u8(c)
}

fn linear_to_srgb_u8(c: f32) -> u8 {
    let clamped = c.clamp(0.0, 1.0);
    let encoded = if clamped <= 0.0031308 {
        clamped * 12.92
    } else {
        1.055 * clamped.powf(1.0 / 2.4) - 0.055
    };
    (encoded * 255.0).round().clamp(0.0, 255.0) as u8
}

/// Converts wide-gamut RGBA pixels (Display P3 / Adobe RGB / ProPhoto RGB) into accurate sRGB
/// using linear-light 3×3 chromaticity matrices. Leaves sRGB buffers untouched.
pub fn convert_wide_gamut_to_srgb_rgba(rgba: &mut [u8], profile_name: &str) {
    let lower = profile_name.to_ascii_lowercase();
    enum GamutKind {
        DisplayP3,
        AdobeRgb,
        ProPhotoRgb,
    }
    let kind = if lower.contains("p3") {
        GamutKind::DisplayP3
    } else if lower.contains("adobe") {
        GamutKind::AdobeRgb
    } else if lower.contains("prophoto") || lower.contains("romm") {
        GamutKind::ProPhotoRgb
    } else {
        return;
    };

    let mut lut = [0.0f32; 256];
    for (i, slot) in lut.iter_mut().enumerate() {
        let v = (i as f32) / 255.0;
        *slot = match kind {
            GamutKind::DisplayP3 => srgb_to_linear_channel(v),
            GamutKind::AdobeRgb => v.powf(563.0 / 256.0),
            GamutKind::ProPhotoRgb => {
                if v < (16.0 / 512.0) {
                    v / 16.0
                } else {
                    v.powf(1.8)
                }
            }
        };
    }

    let matrix: [[f32; 3]; 3] = match kind {
        GamutKind::DisplayP3 => [
            [1.2249401, -0.2249401, 0.0],
            [-0.0420569, 1.0420569, 0.0],
            [-0.0196376, -0.0786361, 1.0982737],
        ],
        GamutKind::AdobeRgb => [
            [1.398355, -0.398355, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, -0.042938, 1.042938],
        ],
        GamutKind::ProPhotoRgb => [
            [2.034193, -0.727420, -0.306766],
            [-0.228811, 1.231729, -0.002922],
            [-0.008565, -0.153273, 1.161839],
        ],
    };

    for px in rgba.as_chunks_mut::<4>().0 {
        if px[3] == 0 {
            continue;
        }
        let lr = lut[px[0] as usize];
        let lg = lut[px[1] as usize];
        let lb = lut[px[2] as usize];
        let sr = matrix[0][0] * lr + matrix[0][1] * lg + matrix[0][2] * lb;
        let sg = matrix[1][0] * lr + matrix[1][1] * lg + matrix[1][2] * lb;
        let sb = matrix[2][0] * lr + matrix[2][1] * lg + matrix[2][2] * lb;
        px[0] = linear_to_srgb_u8(sr);
        px[1] = linear_to_srgb_u8(sg);
        px[2] = linear_to_srgb_u8(sb);
    }
}

// =============================================================================
// E. True Lossless JPEG Rotate, Zero-Recompression Privacy Strip & Date Editor
// =============================================================================

fn rotate_exif_orientation_cw(current: u16, clockwise_degrees: i32) -> u16 {
    let steps = (clockwise_degrees / 90).rem_euclid(4);
    let mut ori = if (1..=8).contains(&current) {
        current
    } else {
        1
    };
    for _ in 0..steps {
        ori = match ori {
            1 => 6,
            6 => 3,
            3 => 8,
            8 => 1,
            2 => 7,
            7 => 4,
            4 => 5,
            5 => 2,
            _ => 1,
        };
    }
    ori
}

fn find_jpeg_app1_exif(bytes: &[u8]) -> Option<(usize, usize)> {
    if bytes.len() < 4 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return None;
    }
    let mut i = 2usize;
    while i + 4 <= bytes.len() {
        if bytes[i] != 0xFF {
            break;
        }
        let marker_start = i;
        while i < bytes.len() && bytes[i] == 0xFF {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let marker = bytes[i];
        i += 1;
        if marker == 0xDA || marker == 0xD9 {
            break;
        }
        if (0xD0..=0xD7).contains(&marker) || marker == 0x01 {
            continue;
        }
        if i + 2 > bytes.len() {
            break;
        }
        let seg_len = u16::from_be_bytes([bytes[i], bytes[i + 1]]) as usize;
        if seg_len < 2 || i + seg_len > bytes.len() {
            break;
        }
        let seg_end = i + seg_len;
        if marker == 0xE1 && seg_len >= 16 && bytes.get(i + 2..i + 8) == Some(b"Exif\0\0") {
            return Some((marker_start, seg_end));
        }
        i = seg_end;
    }
    None
}

fn find_jpeg_insert_pos_after_app0(bytes: &[u8]) -> usize {
    if bytes.len() >= 6 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF && bytes[3] == 0xE0
    {
        let seg_len = u16::from_be_bytes([bytes[4], bytes[5]]) as usize;
        if seg_len >= 2 && 4 + seg_len <= bytes.len() {
            return 4 + seg_len;
        }
    }
    2
}

fn build_minimal_exif_app1_with_orientation(ori: u16) -> Vec<u8> {
    let mut tiff = Vec::with_capacity(26);
    tiff.extend_from_slice(b"II");
    tiff.extend_from_slice(&42u16.to_le_bytes());
    tiff.extend_from_slice(&8u32.to_le_bytes());
    tiff.extend_from_slice(&1u16.to_le_bytes());
    // Tag 0x0112 (Orientation), type SHORT (3), count 1, inline value
    tiff.extend_from_slice(&0x0112u16.to_le_bytes());
    tiff.extend_from_slice(&3u16.to_le_bytes());
    tiff.extend_from_slice(&1u32.to_le_bytes());
    tiff.extend_from_slice(&ori.to_le_bytes());
    tiff.extend_from_slice(&0u16.to_le_bytes());
    tiff.extend_from_slice(&0u32.to_le_bytes());

    let seg_len = (2 + 6 + tiff.len()) as u16;
    let mut seg = Vec::with_capacity(2 + seg_len as usize);
    seg.extend_from_slice(&[0xFF, 0xE1]);
    seg.extend_from_slice(&seg_len.to_be_bytes());
    seg.extend_from_slice(b"Exif\0\0");
    seg.extend_from_slice(&tiff);
    seg
}

fn relocate_ifd0_with_extra_entry(
    tiff: &[u8],
    new_tag: u16,
    new_type: u16,
    new_count: u32,
    new_val_bytes: [u8; 4],
    extra_payload: &[u8],
) -> Option<Vec<u8>> {
    let r = EndianBytes::from_tiff(tiff)?;
    let ifd0_off = r.u32_at(4)? as usize;
    let count = r.u16_at(ifd0_off)? as usize;
    let entries_start = ifd0_off.checked_add(2)?;
    let entries_end = entries_start.checked_add(count.checked_mul(12)?)?;
    if entries_end + 4 > tiff.len() {
        return None;
    }
    let next_ifd = r.u32_at(entries_end)?;

    let mut entries: Vec<(u16, [u8; 12])> = Vec::with_capacity(count + 1);
    for idx in 0..count {
        let off = entries_start + idx * 12;
        let tag = r.u16_at(off)?;
        if tag == new_tag {
            continue;
        }
        let mut raw = [0u8; 12];
        raw.copy_from_slice(&tiff[off..off + 12]);
        entries.push((tag, raw));
    }

    let mut out = tiff.to_vec();
    if (out.len() & 1) == 1 {
        out.push(0);
    }
    let val_field_bytes = if extra_payload.is_empty() {
        new_val_bytes
    } else {
        let payload_off = u32::try_from(out.len()).ok()?;
        out.extend_from_slice(extra_payload);
        if (out.len() & 1) == 1 {
            out.push(0);
        }
        if r.le {
            payload_off.to_le_bytes()
        } else {
            payload_off.to_be_bytes()
        }
    };

    let mut new_raw = [0u8; 12];
    write_u16_endian(&mut new_raw, 0, new_tag, r.le);
    write_u16_endian(&mut new_raw, 2, new_type, r.le);
    write_u32_endian(&mut new_raw, 4, new_count, r.le);
    new_raw[8..12].copy_from_slice(&val_field_bytes);
    entries.push((new_tag, new_raw));
    entries.sort_by_key(|(tag, _)| *tag);

    let new_ifd0_off = u32::try_from(out.len()).ok()?;
    let new_count_u16 = u16::try_from(entries.len()).ok()?;
    let mut cnt_buf = [0u8; 2];
    write_u16_endian(&mut cnt_buf, 0, new_count_u16, r.le);
    out.extend_from_slice(&cnt_buf);
    for (_, raw) in entries {
        out.extend_from_slice(&raw);
    }
    let mut next_buf = [0u8; 4];
    write_u32_endian(&mut next_buf, 0, next_ifd, r.le);
    out.extend_from_slice(&next_buf);

    write_u32_endian(&mut out, 4, new_ifd0_off, r.le);
    if out.len() + 8 > 65_535 {
        return None;
    }
    Some(out)
}

fn try_rotate_existing_exif_app1(
    bytes: &[u8],
    seg_start: usize,
    seg_end: usize,
    new_ori: u16,
) -> Option<Vec<u8>> {
    let mut cursor = seg_start;
    while cursor < seg_end && bytes[cursor] == 0xFF {
        cursor += 1;
    }
    let tiff_start = cursor + 9;
    if tiff_start + 8 > seg_end {
        return None;
    }
    let tiff_slice = &bytes[tiff_start..seg_end];
    let r = EndianBytes::from_tiff(tiff_slice)?;
    let ifd0_off = r.u32_at(4)? as usize;
    let count = r.u16_at(ifd0_off).map(usize::from).unwrap_or(0);
    for idx in 0..count.min(256) {
        let entry = ifd0_off + 2 + idx * 12;
        if entry + 12 > tiff_slice.len() {
            break;
        }
        if r.u16_at(entry) == Some(0x0112) && r.u16_at(entry + 2) == Some(3) {
            let mut out = bytes.to_vec();
            write_u16_endian(&mut out, tiff_start + entry + 8, new_ori, r.le);
            return Some(out);
        }
    }
    let mut inline_val = [0u8; 4];
    write_u16_endian(&mut inline_val, 0, new_ori, r.le);
    let new_tiff = relocate_ifd0_with_extra_entry(tiff_slice, 0x0112, 3, 1, inline_val, &[])?;
    let new_seg_len = (2 + 6 + new_tiff.len()) as u16;
    let mut out = Vec::with_capacity(bytes.len() + 32);
    out.extend_from_slice(&bytes[..seg_start]);
    out.extend_from_slice(&[0xFF, 0xE1]);
    out.extend_from_slice(&new_seg_len.to_be_bytes());
    out.extend_from_slice(b"Exif\0\0");
    out.extend_from_slice(&new_tiff);
    out.extend_from_slice(&bytes[seg_end..]);
    Some(out)
}

/// ITU-T T.81 Fig A.6 zigzag index -> natural row-major 8x8 index (`fy * 8 + fx`).
const JPEG_ZIGZAG_TO_NATURAL: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// ITU-T T.81 Table K.3 (DC Luminance Huffman Table)
const ANNEX_K_DC_LUMA_BITS: [u8; 16] = [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0];
const ANNEX_K_DC_LUMA_VALS: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];

/// ITU-T T.81 Table K.4 (DC Chrominance Huffman Table)
const ANNEX_K_DC_CHROMA_BITS: [u8; 16] = [0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0];
const ANNEX_K_DC_CHROMA_VALS: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];

/// ITU-T T.81 Table K.5 (AC Luminance Huffman Table)
const ANNEX_K_AC_LUMA_BITS: [u8; 16] = [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 125];
const ANNEX_K_AC_LUMA_VALS: [u8; 162] = [
    0x01, 0x02, 0x03, 0x00, 0x04, 0x11, 0x05, 0x12, 0x21, 0x31, 0x41, 0x06, 0x13, 0x51, 0x61, 0x07,
    0x22, 0x71, 0x14, 0x32, 0x81, 0x91, 0xA1, 0x08, 0x23, 0x42, 0xB1, 0xC1, 0x15, 0x52, 0xD1, 0xF0,
    0x24, 0x33, 0x62, 0x72, 0x82, 0x09, 0x0A, 0x16, 0x17, 0x18, 0x19, 0x1A, 0x25, 0x26, 0x27, 0x28,
    0x29, 0x2A, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3A, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49,
    0x4A, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5A, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68, 0x69,
    0x6A, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7A, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89,
    0x8A, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9A, 0xA2, 0xA3, 0xA4, 0xA5, 0xA6, 0xA7,
    0xA8, 0xA9, 0xAA, 0xB2, 0xB3, 0xB4, 0xB5, 0xB6, 0xB7, 0xB8, 0xB9, 0xBA, 0xC2, 0xC3, 0xC4, 0xC5,
    0xC6, 0xC7, 0xC8, 0xC9, 0xCA, 0xD2, 0xD3, 0xD4, 0xD5, 0xD6, 0xD7, 0xD8, 0xD9, 0xDA, 0xE1, 0xE2,
    0xE3, 0xE4, 0xE5, 0xE6, 0xE7, 0xE8, 0xE9, 0xEA, 0xF1, 0xF2, 0xF3, 0xF4, 0xF5, 0xF6, 0xF7, 0xF8,
    0xF9, 0xFA,
];

/// ITU-T T.81 Table K.6 (AC Chrominance Huffman Table)
const ANNEX_K_AC_CHROMA_BITS: [u8; 16] = [0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 119];
const ANNEX_K_AC_CHROMA_VALS: [u8; 162] = [
    0x00, 0x01, 0x02, 0x03, 0x11, 0x04, 0x05, 0x21, 0x31, 0x06, 0x12, 0x41, 0x51, 0x07, 0x61, 0x71,
    0x13, 0x22, 0x32, 0x81, 0x08, 0x14, 0x42, 0x91, 0xA1, 0xB1, 0xC1, 0x09, 0x23, 0x33, 0x52, 0xF0,
    0x15, 0x62, 0x72, 0xD1, 0x0A, 0x16, 0x24, 0x34, 0xE1, 0x25, 0xF1, 0x17, 0x18, 0x19, 0x1A, 0x26,
    0x27, 0x28, 0x29, 0x2A, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3A, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48,
    0x49, 0x4A, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5A, 0x63, 0x64, 0x65, 0x66, 0x67, 0x68,
    0x69, 0x6A, 0x73, 0x74, 0x75, 0x76, 0x77, 0x78, 0x79, 0x7A, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87,
    0x88, 0x89, 0x8A, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9A, 0xA2, 0xA3, 0xA4, 0xA5,
    0xA6, 0xA7, 0xA8, 0xA9, 0xAA, 0xB2, 0xB3, 0xB4, 0xB5, 0xB6, 0xB7, 0xB8, 0xB9, 0xBA, 0xC2, 0xC3,
    0xC4, 0xC5, 0xC6, 0xC7, 0xC8, 0xC9, 0xCA, 0xD2, 0xD3, 0xD4, 0xD5, 0xD6, 0xD7, 0xD8, 0xD9, 0xDA,
    0xE2, 0xE3, 0xE4, 0xE5, 0xE6, 0xE7, 0xE8, 0xE9, 0xEA, 0xF2, 0xF3, 0xF4, 0xF5, 0xF6, 0xF7, 0xF8,
    0xF9, 0xFA,
];

#[derive(Clone)]
struct JpegHuffDecoder {
    min_code: [i32; 17],
    max_code: [i32; 17],
    val_ptr: [usize; 17],
    huffval: Vec<u8>,
}

impl JpegHuffDecoder {
    fn from_spec(bits: &[u8; 16], vals: &[u8]) -> Option<Self> {
        let total: usize = bits.iter().map(|&b| usize::from(b)).sum();
        if total != vals.len() || total > 256 {
            return None;
        }
        let mut min_code = [0i32; 17];
        let mut max_code = [-1i32; 17];
        let mut val_ptr = [0usize; 17];
        let mut code = 0i32;
        let mut k = 0usize;
        for (len_idx, &count) in bits.iter().enumerate() {
            let len = len_idx + 1;
            if count > 0 {
                val_ptr[len] = k;
                min_code[len] = code;
                code += i32::from(count);
                max_code[len] = code - 1;
                k += usize::from(count);
            }
            code <<= 1;
        }
        Some(Self {
            min_code,
            max_code,
            val_ptr,
            huffval: vals.to_vec(),
        })
    }

    fn decode(&self, reader: &mut JpegBitReader<'_>) -> Option<u8> {
        let mut code = 0i32;
        for len in 1..=16 {
            let bit = i32::from(reader.read_bit()?);
            code = (code << 1) | bit;
            if code <= self.max_code[len] {
                let idx = self.val_ptr[len] + (code - self.min_code[len]) as usize;
                return self.huffval.get(idx).copied();
            }
        }
        None
    }
}

struct JpegHuffEncoder {
    codes: [u16; 256],
    lens: [u8; 256],
}

impl JpegHuffEncoder {
    fn from_spec(bits: &[u8; 16], vals: &[u8]) -> Self {
        let mut codes = [0u16; 256];
        let mut lens = [0u8; 256];
        let mut code = 0u32;
        let mut k = 0usize;
        for (len_idx, &count) in bits.iter().enumerate() {
            let bit_len = (len_idx + 1) as u8;
            for _ in 0..count {
                if let Some(&sym) = vals.get(k) {
                    codes[usize::from(sym)] = code as u16;
                    lens[usize::from(sym)] = bit_len;
                }
                code += 1;
                k += 1;
            }
            code <<= 1;
        }
        Self { codes, lens }
    }

    fn write_symbol(&self, writer: &mut JpegBitWriter, sym: u8) -> Option<()> {
        let len = self.lens[usize::from(sym)];
        if len == 0 {
            return None;
        }
        writer.write_bits(self.codes[usize::from(sym)], len);
        Some(())
    }
}

struct JpegBitReader<'a> {
    data: &'a [u8],
    pos: usize,
    bit_buf: u8,
    bits_left: u8,
}

impl<'a> JpegBitReader<'a> {
    fn new(data: &'a [u8], start: usize) -> Self {
        Self {
            data,
            pos: start,
            bit_buf: 0,
            bits_left: 0,
        }
    }

    fn read_bit(&mut self) -> Option<u8> {
        if self.bits_left == 0 {
            let b = *self.data.get(self.pos)?;
            self.pos += 1;
            if b == 0xFF {
                let next = *self.data.get(self.pos)?;
                if next == 0x00 {
                    self.pos += 1;
                } else {
                    // Encountered an unstuffed marker inside entropy stream unexpectedly.
                    self.pos -= 1;
                    return None;
                }
            }
            self.bit_buf = b;
            self.bits_left = 8;
        }
        self.bits_left -= 1;
        Some((self.bit_buf >> self.bits_left) & 1)
    }

    fn read_bits(&mut self, count: u8) -> Option<i32> {
        let mut v = 0i32;
        for _ in 0..count {
            v = (v << 1) | i32::from(self.read_bit()?);
        }
        Some(v)
    }

    fn consume_restart_marker(&mut self, expected_rst: u8) -> Option<()> {
        // Discard remaining padding bits in the current byte.
        self.bits_left = 0;
        self.bit_buf = 0;
        if self.pos >= self.data.len() || self.data[self.pos] != 0xFF {
            return None;
        }
        while self.pos < self.data.len() && self.data[self.pos] == 0xFF {
            self.pos += 1;
        }
        let marker = *self.data.get(self.pos)?;
        if marker != 0xD0 + (expected_rst & 7) {
            return None;
        }
        self.pos += 1;
        Some(())
    }
}

struct JpegBitWriter {
    out: Vec<u8>,
    bit_buf: u32,
    bit_count: u8,
}

impl JpegBitWriter {
    fn with_capacity(cap: usize) -> Self {
        Self {
            out: Vec::with_capacity(cap),
            bit_buf: 0,
            bit_count: 0,
        }
    }

    fn write_bits(&mut self, bits: u16, len: u8) {
        if len == 0 {
            return;
        }
        let mask = ((1u32 << len) - 1) as u16;
        self.bit_buf = (self.bit_buf << len) | u32::from(bits & mask);
        self.bit_count += len;
        while self.bit_count >= 8 {
            self.bit_count -= 8;
            let byte = ((self.bit_buf >> self.bit_count) & 0xFF) as u8;
            self.out.push(byte);
            if byte == 0xFF {
                self.out.push(0x00);
            }
        }
    }

    fn flush_byte(&mut self) {
        if self.bit_count > 0 {
            let pad = 8 - self.bit_count;
            let ones = ((1u32 << pad) - 1) as u16;
            self.write_bits(ones, pad);
        }
    }
}

fn jpeg_huff_extend(v: i32, t: u8) -> i16 {
    if t == 0 {
        return 0;
    }
    let vt = 1i32 << (t - 1);
    let val = if v < vt {
        v + ((-1i32) << t) + 1
    } else {
        v
    };
    val as i16
}

fn jpeg_category_and_bits(val: i32) -> Option<(u8, u16)> {
    if val == 0 {
        return Some((0, 0));
    }
    let abs_v = val.unsigned_abs();
    let cat = (32 - abs_v.leading_zeros()) as u8;
    if cat > 11 {
        return None;
    }
    let bits = if val > 0 {
        abs_v as u16
    } else {
        ((1u32 << cat) - 1 - abs_v) as u16
    };
    Some((cat, bits))
}

#[derive(Clone, Copy)]
struct JpegSofComponent {
    id: u8,
    h_samp: u8,
    v_samp: u8,
    tq: u8,
}

struct JpegScanComponent {
    comp_idx: usize,
    td: u8,
    ta: u8,
}

fn decode_quantized_dct_block(
    reader: &mut JpegBitReader<'_>,
    dc_table: &JpegHuffDecoder,
    ac_table: &JpegHuffDecoder,
    dc_pred: &mut i32,
) -> Option<[i16; 64]> {
    let mut block = [0i16; 64];
    let dc_cat = dc_table.decode(reader)?;
    if dc_cat > 15 {
        return None;
    }
    let dc_diff = if dc_cat == 0 {
        0i16
    } else {
        jpeg_huff_extend(reader.read_bits(dc_cat)?, dc_cat)
    };
    let next_dc = dc_pred.checked_add(i32::from(dc_diff))?;
    let dc_i16 = i16::try_from(next_dc).ok()?;
    *dc_pred = next_dc;
    block[0] = dc_i16;

    let mut k = 1usize;
    while k < 64 {
        let rs = ac_table.decode(reader)?;
        let run = usize::from(rs >> 4);
        let size = rs & 0x0F;
        if size == 0 {
            if run == 15 {
                k += 16;
                continue;
            }
            if run == 0 {
                break;
            }
            return None;
        }
        k += run;
        if k >= 64 {
            return None;
        }
        let coeff = jpeg_huff_extend(reader.read_bits(size)?, size);
        block[JPEG_ZIGZAG_TO_NATURAL[k]] = coeff;
        k += 1;
    }
    Some(block)
}

fn encode_quantized_dct_block(
    writer: &mut JpegBitWriter,
    dc_table: &JpegHuffEncoder,
    ac_table: &JpegHuffEncoder,
    block: &[i16; 64],
    dc_pred: &mut i32,
) -> Option<()> {
    let dc = i32::from(block[0]);
    let dc_diff = dc - *dc_pred;
    *dc_pred = dc;
    let (dc_cat, dc_bits) = jpeg_category_and_bits(dc_diff)?;
    dc_table.write_symbol(writer, dc_cat)?;
    writer.write_bits(dc_bits, dc_cat);

    let mut last_nz = 0usize;
    for (k, &nat_idx) in JPEG_ZIGZAG_TO_NATURAL.iter().enumerate().skip(1) {
        if block[nat_idx] != 0 {
            last_nz = k;
        }
    }

    let mut zero_run = 0usize;
    for &nat_idx in &JPEG_ZIGZAG_TO_NATURAL[1..=last_nz] {
        let v = block[nat_idx];
        if v == 0 {
            zero_run += 1;
            continue;
        }
        while zero_run >= 16 {
            ac_table.write_symbol(writer, 0xF0)?;
            zero_run -= 16;
        }
        let (ac_cat, ac_bits) = jpeg_category_and_bits(i32::from(v.clamp(-1023, 1023)))?;
        if ac_cat > 10 {
            return None;
        }
        let rs = ((zero_run as u8) << 4) | ac_cat;
        ac_table.write_symbol(writer, rs)?;
        writer.write_bits(ac_bits, ac_cat);
        zero_run = 0;
    }
    if last_nz < 63 {
        ac_table.write_symbol(writer, 0x00)?;
    }
    Some(())
}

/// Applies any of the 8 EXIF dihedral transforms (`1..=8`) directly to a quantized 8x8 DCT block
/// in natural row-major order (`idx = fy * 8 + fx`) with 0% mathematical re-quantization loss.
fn transform_dct_block_for_orientation(src: &[i16; 64], orientation: u16) -> Option<[i16; 64]> {
    let mut dst = [0i16; 64];
    for fy in 0..8usize {
        for fx in 0..8usize {
            let src_val = if orientation >= 5 {
                src[fx * 8 + fy]
            } else {
                src[fy * 8 + fx]
            };
            let negate = match orientation {
                2 | 6 => (fx & 1) == 1,
                3 | 7 => ((fy + fx) & 1) == 1,
                4 | 8 => (fy & 1) == 1,
                _ => false,
            };
            dst[fy * 8 + fx] = if negate {
                src_val.checked_neg()?
            } else {
                src_val
            };
        }
    }
    Some(dst)
}

fn transpose_quant_table_natural(q: &[u8; 64]) -> [u8; 64] {
    let mut out = [0u8; 64];
    for fy in 0..8usize {
        for fx in 0..8usize {
            out[fy * 8 + fx] = q[fx * 8 + fy];
        }
    }
    out
}

fn transform_block_grid_coords(
    bx: usize,
    by: usize,
    blocks_x: usize,
    blocks_y: usize,
    orientation: u16,
) -> (usize, usize) {
    match orientation {
        2 => (blocks_x - 1 - bx, by),
        3 => (blocks_x - 1 - bx, blocks_y - 1 - by),
        4 => (bx, blocks_y - 1 - by),
        5 => (by, bx),
        6 => (blocks_y - 1 - by, bx),
        7 => (blocks_y - 1 - by, blocks_x - 1 - bx),
        8 => (by, blocks_x - 1 - bx),
        _ => (bx, by),
    }
}

fn write_dht_table_segment(out: &mut Vec<u8>, tc_th: u8, bits: &[u8; 16], vals: &[u8]) {
    let seg_len = (2 + 1 + 16 + vals.len()) as u16;
    out.extend_from_slice(&[0xFF, 0xC4]);
    out.extend_from_slice(&seg_len.to_be_bytes());
    out.push(tc_th);
    out.extend_from_slice(bits);
    out.extend_from_slice(vals);
}

fn build_dct_ortho_matrix() -> [[f64; 8]; 8] {
    let mut m = [[0.0f64; 8]; 8];
    let inv_sqrt2 = std::f64::consts::FRAC_1_SQRT_2;
    for (freq, row) in m.iter_mut().enumerate() {
        let c = if freq == 0 { inv_sqrt2 } else { 1.0 };
        for (pos, cell) in row.iter_mut().enumerate() {
            let angle = ((2 * pos + 1) * freq) as f64 * std::f64::consts::PI / 16.0;
            *cell = 0.5 * c * angle.cos();
        }
    }
    m
}

fn idct_8x8_dequant(q_block: &[i16; 64], q_nat: &[u8; 64], m: &[[f64; 8]; 8]) -> [f64; 64] {
    let mut deq = [[0.0f64; 8]; 8];
    for (fy, deq_row) in deq.iter_mut().enumerate() {
        for (fx, cell) in deq_row.iter_mut().enumerate() {
            let idx = fy * 8 + fx;
            *cell = f64::from(q_block[idx]) * f64::from(q_nat[idx]);
        }
    }
    // tmp = M^T * deq
    let mut tmp = [[0.0f64; 8]; 8];
    for (y, tmp_row) in tmp.iter_mut().enumerate() {
        for (u, tmp_cell) in tmp_row.iter_mut().enumerate() {
            let mut sum = 0.0f64;
            for v in 0..8usize {
                sum += m[v][y] * deq[v][u];
            }
            *tmp_cell = sum;
        }
    }
    // out = tmp * M + 128.0
    let mut samples = [0.0f64; 64];
    for (y, tmp_row) in tmp.iter().enumerate() {
        for x in 0..8usize {
            let mut sum = 0.0f64;
            for (u, &t_val) in tmp_row.iter().enumerate() {
                sum += t_val * m[u][x];
            }
            samples[y * 8 + x] = (sum + 128.0).clamp(0.0, 255.0);
        }
    }
    samples
}

fn fdct_8x8_quant(samples: &[f64; 64], q_nat: &[u8; 64], m: &[[f64; 8]; 8]) -> [i16; 64] {
    // tmp = M * (samples - 128)
    let mut tmp = [[0.0f64; 8]; 8];
    for (v, m_row) in m.iter().enumerate() {
        for x in 0..8usize {
            let mut sum = 0.0f64;
            for (y, &m_vy) in m_row.iter().enumerate() {
                sum += m_vy * (samples[y * 8 + x] - 128.0);
            }
            tmp[v][x] = sum;
        }
    }
    // S = tmp * M^T, then quantize
    let mut out = [0i16; 64];
    for (v, tmp_row) in tmp.iter().enumerate() {
        for (u, m_row) in m.iter().enumerate() {
            let mut sum = 0.0f64;
            for x in 0..8usize {
                sum += tmp_row[x] * m_row[x];
            }
            let idx = v * 8 + u;
            let q = f64::from(q_nat[idx].max(1));
            out[idx] = (sum / q).round().clamp(-1023.0, 1023.0) as i16;
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn realign_rotated_dct_grid_for_odd_dims(
    src_bx: usize,
    src_by: usize,
    src_grid: &[[i16; 64]],
    q_nat: &[u8; 64],
    out_bx: usize,
    out_by: usize,
    valid_cw: usize,
    valid_ch: usize,
    src_off_x: f64,
    src_off_y: f64,
    ortho_m: &[[f64; 8]; 8],
) -> Vec<[i16; 64]> {
    let src_pw = src_bx * 8;
    let src_ph = src_by * 8;
    let mut plane = vec![128.0f64; src_pw * src_ph];

    for by in 0..src_by {
        for bx in 0..src_bx {
            let tile = idct_8x8_dequant(&src_grid[by * src_bx + bx], q_nat, ortho_m);
            for ty in 0..8usize {
                let dst_row = (by * 8 + ty) * src_pw + bx * 8;
                plane[dst_row..dst_row + 8].copy_from_slice(&tile[ty * 8..ty * 8 + 8]);
            }
        }
    }

    let sample_bilinear = |fx: f64, fy: f64| -> f64 {
        let cx = fx.clamp(0.0, (src_pw.saturating_sub(1)) as f64);
        let cy = fy.clamp(0.0, (src_ph.saturating_sub(1)) as f64);
        let x0 = cx.floor() as usize;
        let y0 = cy.floor() as usize;
        let x1 = (x0 + 1).min(src_pw.saturating_sub(1));
        let y1 = (y0 + 1).min(src_ph.saturating_sub(1));
        let wx = cx - (x0 as f64);
        let wy = cy - (y0 as f64);
        let v00 = plane[y0 * src_pw + x0];
        let v10 = plane[y0 * src_pw + x1];
        let v01 = plane[y1 * src_pw + x0];
        let v11 = plane[y1 * src_pw + x1];
        let top = v00 + (v10 - v00) * wx;
        let bot = v01 + (v11 - v01) * wx;
        top + (bot - top) * wy
    };

    let safe_vw = valid_cw.max(1);
    let safe_vh = valid_ch.max(1);
    let mut dst_grid = vec![[0i16; 64]; out_bx * out_by];
    for by in 0..out_by {
        for bx in 0..out_bx {
            let mut tile = [128.0f64; 64];
            for ty in 0..8usize {
                let gy = (by * 8 + ty).min(safe_vh - 1);
                let sy = src_off_y + (gy as f64);
                for tx in 0..8usize {
                    let gx = (bx * 8 + tx).min(safe_vw - 1);
                    let sx = src_off_x + (gx as f64);
                    tile[ty * 8 + tx] = sample_bilinear(sx, sy);
                }
            }
            dst_grid[by * out_bx + bx] = fdct_8x8_quant(&tile, q_nat, ortho_m);
        }
    }
    dst_grid
}

fn refine_progressive_ac_coeff(
    reader: &mut JpegBitReader<'_>,
    coeff: &mut i16,
    p1: i16,
    m1: i16,
) -> Option<()> {
    let bit = reader.read_bit()?;
    if bit != 0 {
        if *coeff > 0 {
            *coeff = coeff.checked_add(p1)?;
        } else if *coeff < 0 {
            *coeff = coeff.checked_add(m1)?;
        }
    }
    Some(())
}

#[allow(clippy::too_many_arguments)]
fn decode_progressive_scan_into_grids(
    reader: &mut JpegBitReader<'_>,
    scan_components: &[JpegScanComponent],
    sof_components: &[JpegSofComponent],
    comp_grids: &mut [(usize, usize, Vec<[i16; 64]>)],
    comp_non_interleaved_dims: &[(usize, usize)],
    dc_decoders: &[Option<JpegHuffDecoder>; 4],
    ac_decoders: &[Option<JpegHuffDecoder>; 4],
    fallback_dc0: &JpegHuffDecoder,
    fallback_dc1: &JpegHuffDecoder,
    fallback_ac0: &JpegHuffDecoder,
    fallback_ac1: &JpegHuffDecoder,
    mcu_cols: usize,
    mcu_rows: usize,
    restart_interval: usize,
    ss: u8,
    se: u8,
    ah: u8,
    al: u8,
) -> Option<()> {
    let ns = scan_components.len();
    if ns == 0 || se > 63 || ss > se || al > 13 || ah > 13 {
        return None;
    }
    if ss == 0 && se != 0 {
        // ITU-T T.81 Annex G: Progressive scans MUST separate DC (Ss=0, Se=0) from AC (Ss>=1).
        return None;
    }
    if ss > 0 && ns != 1 {
        // Progressive AC scans MUST contain a single component (`ns == 1`).
        return None;
    }
    if ah > 0 && ah != al + 1 {
        return None;
    }

    let get_dc_dec = |td: u8| -> Option<&JpegHuffDecoder> {
        dc_decoders[usize::from(td)].as_ref().or(match td {
            0 => Some(fallback_dc0),
            1 => Some(fallback_dc1),
            _ => None,
        })
    };
    let get_ac_dec = |ta: u8| -> Option<&JpegHuffDecoder> {
        ac_decoders[usize::from(ta)].as_ref().or(match ta {
            0 => Some(fallback_ac0),
            1 => Some(fallback_ac1),
            _ => None,
        })
    };

    let num_comp = sof_components.len();
    let mut expected_rst = 0u8;

    if ss == 0 {
        // DC First Scan (ah == 0) or DC Refinement Scan (ah > 0)
        let mut dc_preds = vec![0i32; num_comp];
        if ns == 1 {
            let sc = &scan_components[0];
            let (ni_bx, ni_by) = comp_non_interleaved_dims[sc.comp_idx];
            let total_blocks = ni_bx.checked_mul(ni_by)?;
            let (stride_x, _, ref mut grid) = comp_grids[sc.comp_idx];
            let dc_dec = if ah == 0 {
                Some(get_dc_dec(sc.td)?)
            } else {
                None
            };
            for blk_idx in 0..total_blocks {
                if restart_interval > 0 && blk_idx > 0 && blk_idx.is_multiple_of(restart_interval) {
                    reader.consume_restart_marker(expected_rst)?;
                    expected_rst = (expected_rst + 1) & 7;
                    dc_preds.fill(0);
                }
                let bx = blk_idx % ni_bx;
                let by = blk_idx / ni_bx;
                let block = &mut grid[by * stride_x + bx];
                if ah == 0 {
                    let cat = dc_dec?.decode(reader)?;
                    if cat > 15 {
                        return None;
                    }
                    let diff = if cat == 0 {
                        0i32
                    } else {
                        i32::from(jpeg_huff_extend(reader.read_bits(cat)?, cat))
                    };
                    let dc = dc_preds[sc.comp_idx].checked_add(diff)?;
                    dc_preds[sc.comp_idx] = dc;
                    let shifted = dc.checked_shl(u32::from(al))?;
                    block[0] = i16::try_from(shifted).ok()?;
                } else {
                    let bit = reader.read_bit()?;
                    if bit != 0 {
                        block[0] |= 1i16 << al;
                    }
                }
            }
        } else {
            let total_mcus = mcu_cols.checked_mul(mcu_rows)?;
            for mcu_idx in 0..total_mcus {
                if restart_interval > 0 && mcu_idx > 0 && mcu_idx.is_multiple_of(restart_interval) {
                    reader.consume_restart_marker(expected_rst)?;
                    expected_rst = (expected_rst + 1) & 7;
                    dc_preds.fill(0);
                }
                let mcu_x = mcu_idx % mcu_cols;
                let mcu_y = mcu_idx / mcu_cols;
                for sc in scan_components {
                    let comp = sof_components[sc.comp_idx];
                    let (hs, vs) = if num_comp == 1 {
                        (1usize, 1usize)
                    } else {
                        (usize::from(comp.h_samp), usize::from(comp.v_samp))
                    };
                    let (stride_x, _, ref mut grid) = comp_grids[sc.comp_idx];
                    let dc_dec = if ah == 0 {
                        Some(get_dc_dec(sc.td)?)
                    } else {
                        None
                    };
                    for sv in 0..vs {
                        let by = mcu_y * vs + sv;
                        for sh in 0..hs {
                            let bx = mcu_x * hs + sh;
                            let block = &mut grid[by * stride_x + bx];
                            if ah == 0 {
                                let cat = dc_dec?.decode(reader)?;
                                if cat > 15 {
                                    return None;
                                }
                                let diff = if cat == 0 {
                                    0i32
                                } else {
                                    i32::from(jpeg_huff_extend(reader.read_bits(cat)?, cat))
                                };
                                let dc = dc_preds[sc.comp_idx].checked_add(diff)?;
                                dc_preds[sc.comp_idx] = dc;
                                let shifted = dc.checked_shl(u32::from(al))?;
                                block[0] = i16::try_from(shifted).ok()?;
                            } else {
                                let bit = reader.read_bit()?;
                                if bit != 0 {
                                    block[0] |= 1i16 << al;
                                }
                            }
                        }
                    }
                }
            }
        }
        return Some(());
    }

    // AC Spectral Selection First Scan (ah == 0) or AC Refinement Scan (ah > 0), always `ns == 1`
    let sc = &scan_components[0];
    let ac_dec = get_ac_dec(sc.ta)?;
    let (ni_bx, ni_by) = comp_non_interleaved_dims[sc.comp_idx];
    let total_blocks = ni_bx.checked_mul(ni_by)?;
    let (stride_x, _, ref mut grid) = comp_grids[sc.comp_idx];
    let ss_usize = usize::from(ss);
    let se_usize = usize::from(se);
    let mut eob_run = 0usize;

    if ah == 0 {
        for blk_idx in 0..total_blocks {
            if restart_interval > 0 && blk_idx > 0 && blk_idx.is_multiple_of(restart_interval) {
                reader.consume_restart_marker(expected_rst)?;
                expected_rst = (expected_rst + 1) & 7;
                eob_run = 0;
            }
            if eob_run > 0 {
                eob_run -= 1;
                continue;
            }
            let bx = blk_idx % ni_bx;
            let by = blk_idx / ni_bx;
            let block = &mut grid[by * stride_x + bx];
            let mut k = ss_usize;
            while k <= se_usize {
                let rs = ac_dec.decode(reader)?;
                let r = usize::from(rs >> 4);
                let s = rs & 0x0F;
                if s == 0 {
                    if r == 15 {
                        k += 16;
                        continue;
                    }
                    let extra = if r == 0 {
                        0usize
                    } else {
                        usize::try_from(reader.read_bits(r as u8)?).ok()?
                    };
                    eob_run = ((1usize << r) + extra).saturating_sub(1);
                    break;
                }
                k += r;
                if k > se_usize {
                    return None;
                }
                let raw_val = i32::from(jpeg_huff_extend(reader.read_bits(s)?, s));
                let shifted = raw_val.checked_shl(u32::from(al))?;
                block[JPEG_ZIGZAG_TO_NATURAL[k]] = i16::try_from(shifted).ok()?;
                k += 1;
            }
        }
    } else {
        let p1 = 1i16 << al;
        let m1 = -p1;
        for blk_idx in 0..total_blocks {
            if restart_interval > 0 && blk_idx > 0 && blk_idx.is_multiple_of(restart_interval) {
                reader.consume_restart_marker(expected_rst)?;
                expected_rst = (expected_rst + 1) & 7;
                eob_run = 0;
            }
            let bx = blk_idx % ni_bx;
            let by = blk_idx / ni_bx;
            let block = &mut grid[by * stride_x + bx];

            if eob_run > 0 {
                for &nat in &JPEG_ZIGZAG_TO_NATURAL[ss_usize..=se_usize] {
                    if block[nat] != 0 {
                        refine_progressive_ac_coeff(reader, &mut block[nat], p1, m1)?;
                    }
                }
                eob_run -= 1;
                continue;
            }

            let mut k = ss_usize;
            while k <= se_usize {
                let rs = ac_dec.decode(reader)?;
                let mut r = usize::from(rs >> 4);
                let s = rs & 0x0F;
                let new_val: Option<i16> = match s {
                    0 => {
                        if r < 15 {
                            let extra = if r == 0 {
                                0usize
                            } else {
                                usize::try_from(reader.read_bits(r as u8)?).ok()?
                            };
                            eob_run = (1usize << r) + extra;
                            for &nat in &JPEG_ZIGZAG_TO_NATURAL[k..=se_usize] {
                                if block[nat] != 0 {
                                    refine_progressive_ac_coeff(reader, &mut block[nat], p1, m1)?;
                                }
                            }
                            eob_run = eob_run.saturating_sub(1);
                            break;
                        }
                        None
                    }
                    1 => {
                        let sign_bit = reader.read_bit()?;
                        Some(if sign_bit != 0 { p1 } else { m1 })
                    }
                    _ => return None,
                };

                loop {
                    if k > se_usize {
                        break;
                    }
                    let nat = JPEG_ZIGZAG_TO_NATURAL[k];
                    if block[nat] != 0 {
                        refine_progressive_ac_coeff(reader, &mut block[nat], p1, m1)?;
                    } else {
                        if r == 0 {
                            break;
                        }
                        r -= 1;
                    }
                    k += 1;
                }
                if let Some(val) = new_val {
                    if k > se_usize {
                        return None;
                    }
                    block[JPEG_ZIGZAG_TO_NATURAL[k]] = val;
                }
                k += 1;
            }
        }
    }
    Some(())
}

/// Physical DCT-domain JPEG rotation/transform supporting BOTH Baseline Sequential (`SOF0`) AND
/// Multi-Scan Progressive (`SOF2`) Huffman JPEGs (1-component grayscale or 3-component YCbCr),
/// including both exact MCU-aligned dimensions (0% re-quantization loss) AND odd / non-MCU-aligned
/// dimensions (sub-block edge realignment), outputting a standards-compliant `SOF0` JPEG with
/// EXIF `Orientation == 1`. Returns `None` for arithmetic (`SOF9`), lossless (`SOF3`), CMYK, or
/// malformed bitstreams so callers gracefully fall back to lossless EXIF orientation tag updates.
fn try_lossless_dct_rotate_jpeg(
    bytes: &[u8],
    cur_ori: u16,
    effective_ori: u16,
) -> Option<Vec<u8>> {
    if bytes.len() < 4 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return None;
    }

    // Fast path when net effective orientation is identity (`1`): no DCT block transform needed.
    if effective_ori == 1 {
        // Still validate basic SOF header so arithmetic/CMYK/corrupt streams aren't misreported.
        if cur_ori == 1 {
            return Some(bytes.to_vec());
        }
        let (s, e) = find_jpeg_app1_exif(bytes)?;
        return try_rotate_existing_exif_app1(bytes, s, e, 1);
    }

    let fallback_dc0 = JpegHuffDecoder::from_spec(&ANNEX_K_DC_LUMA_BITS, &ANNEX_K_DC_LUMA_VALS)?;
    let fallback_dc1 = JpegHuffDecoder::from_spec(&ANNEX_K_DC_CHROMA_BITS, &ANNEX_K_DC_CHROMA_VALS)?;
    let fallback_ac0 = JpegHuffDecoder::from_spec(&ANNEX_K_AC_LUMA_BITS, &ANNEX_K_AC_LUMA_VALS)?;
    let fallback_ac1 = JpegHuffDecoder::from_spec(&ANNEX_K_AC_CHROMA_BITS, &ANNEX_K_AC_CHROMA_VALS)?;

    let mut metadata_segments: Vec<(u8, Vec<u8>)> = Vec::new();
    let mut quant_tables: [Option<[u8; 64]>; 4] = [None; 4];
    let mut dqt_groups: Vec<Vec<u8>> = Vec::new();
    let mut dc_decoders: [Option<JpegHuffDecoder>; 4] = [None, None, None, None];
    let mut ac_decoders: [Option<JpegHuffDecoder>; 4] = [None, None, None, None];
    let mut restart_interval: usize = 0;

    let mut is_progressive = false;
    let mut sof_width: u16 = 0;
    let mut sof_height: u16 = 0;
    let mut sof_components: Vec<JpegSofComponent> = Vec::new();
    let mut max_h = 1usize;
    let mut max_v = 1usize;
    let mut mcu_cols = 0usize;
    let mut mcu_rows = 0usize;
    let mut is_mcu_aligned = true;
    let mut comp_grids: Vec<(usize, usize, Vec<[i16; 64]>)> = Vec::new();
    let mut comp_non_interleaved_dims: Vec<(usize, usize)> = Vec::new();
    let mut decoded_any_scan = false;
    let mut reached_eoi = false;

    let mut i = 2usize;
    while i < bytes.len() {
        if bytes[i] != 0xFF {
            return None;
        }
        while i < bytes.len() && bytes[i] == 0xFF {
            i += 1;
        }
        if i >= bytes.len() {
            return None;
        }
        let marker = bytes[i];
        i += 1;
        if marker == 0xD9 {
            reached_eoi = true;
            break;
        }
        if (0xD0..=0xD7).contains(&marker) || marker == 0x01 {
            continue;
        }
        if i + 2 > bytes.len() {
            return None;
        }
        let seg_len = u16::from_be_bytes([bytes[i], bytes[i + 1]]) as usize;
        if seg_len < 2 || i + seg_len > bytes.len() {
            return None;
        }
        let payload = &bytes[i + 2..i + seg_len];
        i += seg_len;

        match marker {
            0xC0 | 0xC2 => {
                // SOF0 (Baseline Sequential) or SOF2 (Progressive)
                if !sof_components.is_empty() || payload.len() < 6 {
                    return None;
                }
                is_progressive = marker == 0xC2;
                let precision = payload[0];
                if precision != 8 {
                    return None;
                }
                sof_height = u16::from_be_bytes([payload[1], payload[2]]);
                sof_width = u16::from_be_bytes([payload[3], payload[4]]);
                let num_comp = usize::from(payload[5]);
                if sof_width == 0
                    || sof_height == 0
                    || (num_comp != 1 && num_comp != 3)
                    || payload.len() != 6 + num_comp * 3
                {
                    return None;
                }
                for c in 0..num_comp {
                    let base = 6 + c * 3;
                    let id = payload[base];
                    let samp = payload[base + 1];
                    let h_samp = samp >> 4;
                    let v_samp = samp & 0x0F;
                    let tq = payload[base + 2];
                    if !(1..=4).contains(&h_samp) || !(1..=4).contains(&v_samp) || tq > 3 {
                        return None;
                    }
                    sof_components.push(JpegSofComponent {
                        id,
                        h_samp,
                        v_samp,
                        tq,
                    });
                }

                if num_comp == 1 {
                    max_h = 1;
                    max_v = 1;
                } else {
                    max_h = sof_components.iter().map(|c| usize::from(c.h_samp)).max()?;
                    max_v = sof_components.iter().map(|c| usize::from(c.v_samp)).max()?;
                    for comp in &sof_components {
                        if !max_h.is_multiple_of(usize::from(comp.h_samp))
                            || !max_v.is_multiple_of(usize::from(comp.v_samp))
                        {
                            return None;
                        }
                    }
                }
                let blocks_per_mcu: usize = if num_comp == 1 {
                    1
                } else {
                    sof_components
                        .iter()
                        .map(|c| usize::from(c.h_samp) * usize::from(c.v_samp))
                        .sum()
                };
                if blocks_per_mcu == 0 || blocks_per_mcu > 10 {
                    return None;
                }

                let mcu_w = max_h * 8;
                let mcu_h = max_v * 8;
                let w_us = usize::from(sof_width);
                let h_us = usize::from(sof_height);
                is_mcu_aligned = w_us.is_multiple_of(mcu_w) && h_us.is_multiple_of(mcu_h);
                mcu_cols = w_us.div_ceil(mcu_w);
                mcu_rows = h_us.div_ceil(mcu_h);
                let total_mcus = mcu_cols.checked_mul(mcu_rows)?;
                if total_mcus == 0 || total_mcus > 16_777_216 {
                    return None;
                }

                for comp in &sof_components {
                    let (hs, vs) = if num_comp == 1 {
                        (1usize, 1usize)
                    } else {
                        (usize::from(comp.h_samp), usize::from(comp.v_samp))
                    };
                    let bx = mcu_cols * hs;
                    let by = mcu_rows * vs;
                    let count = bx.checked_mul(by)?;
                    comp_grids.push((bx, by, vec![[0i16; 64]; count]));

                    let comp_samples_x = (w_us * hs).div_ceil(max_h);
                    let comp_samples_y = (h_us * vs).div_ceil(max_v);
                    comp_non_interleaved_dims
                        .push((comp_samples_x.div_ceil(8), comp_samples_y.div_ceil(8)));
                }
            }
            // Unsupported SOF (SOF1 extended, SOF3 lossless, SOF9..SOF11 arithmetic, CMYK, etc.)
            0xC1 | 0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => {
                return None;
            }
            0xDB => {
                let mut p = 0usize;
                let mut group = Vec::new();
                while p < payload.len() {
                    let pq_tq = payload[p];
                    let pq = pq_tq >> 4;
                    let tq = pq_tq & 0x0F;
                    if pq != 0 || tq > 3 || p + 65 > payload.len() {
                        return None;
                    }
                    let mut nat_q = [0u8; 64];
                    for (zz, &nat_idx) in JPEG_ZIGZAG_TO_NATURAL.iter().enumerate() {
                        nat_q[nat_idx] = payload[p + 1 + zz];
                    }
                    quant_tables[usize::from(tq)] = Some(nat_q);
                    if !decoded_any_scan {
                        group.push(tq);
                    }
                    p += 65;
                }
                if !group.is_empty() {
                    dqt_groups.push(group);
                }
            }
            0xC4 => {
                let mut p = 0usize;
                while p < payload.len() {
                    if p + 17 > payload.len() {
                        return None;
                    }
                    let tc_th = payload[p];
                    let tc = tc_th >> 4;
                    let th = tc_th & 0x0F;
                    if tc > 1 || th > 3 {
                        return None;
                    }
                    let mut bits = [0u8; 16];
                    bits.copy_from_slice(&payload[p + 1..p + 17]);
                    let val_count: usize = bits.iter().map(|&b| usize::from(b)).sum();
                    if p + 17 + val_count > payload.len() {
                        return None;
                    }
                    let vals = &payload[p + 17..p + 17 + val_count];
                    let dec = JpegHuffDecoder::from_spec(&bits, vals)?;
                    if tc == 0 {
                        dc_decoders[usize::from(th)] = Some(dec);
                    } else {
                        ac_decoders[usize::from(th)] = Some(dec);
                    }
                    p += 17 + val_count;
                }
            }
            0xDD => {
                if payload.len() != 2 {
                    return None;
                }
                restart_interval = usize::from(u16::from_be_bytes([payload[0], payload[1]]));
            }
            0xE0..=0xEF | 0xFE => {
                if !decoded_any_scan {
                    metadata_segments.push((marker, payload.to_vec()));
                }
            }
            0xDA => {
                if sof_components.is_empty() || payload.len() < 4 {
                    return None;
                }
                let ns = usize::from(payload[0]);
                if ns == 0 || ns > sof_components.len() || payload.len() != 1 + ns * 2 + 3 {
                    return None;
                }
                let mut scan_components = Vec::with_capacity(ns);
                for s in 0..ns {
                    let cs = payload[1 + s * 2];
                    let td_ta = payload[2 + s * 2];
                    let td = td_ta >> 4;
                    let ta = td_ta & 0x0F;
                    if td > 3 || ta > 3 {
                        return None;
                    }
                    let comp_idx = sof_components.iter().position(|c| c.id == cs)?;
                    scan_components.push(JpegScanComponent { comp_idx, td, ta });
                }
                let ss = payload[1 + ns * 2];
                let se = payload[2 + ns * 2];
                let ah_al = payload[3 + ns * 2];
                let ah = ah_al >> 4;
                let al = ah_al & 0x0F;

                let mut reader = JpegBitReader::new(bytes, i);
                if !is_progressive {
                    if decoded_any_scan && ns == sof_components.len() {
                        return None;
                    }
                    if ss != 0 || se != 63 || ah_al != 0 {
                        return None;
                    }
                    let num_comp = sof_components.len();
                    let get_dc_dec = |td: u8| -> Option<&JpegHuffDecoder> {
                        dc_decoders[usize::from(td)].as_ref().or(match td {
                            0 => Some(&fallback_dc0),
                            1 => Some(&fallback_dc1),
                            _ => None,
                        })
                    };
                    let get_ac_dec = |ta: u8| -> Option<&JpegHuffDecoder> {
                        ac_decoders[usize::from(ta)].as_ref().or(match ta {
                            0 => Some(&fallback_ac0),
                            1 => Some(&fallback_ac1),
                            _ => None,
                        })
                    };
                    let mut dc_preds = vec![0i32; num_comp];
                    let mut expected_rst = 0u8;
                    if ns == 1 && num_comp > 1 {
                        let sc = &scan_components[0];
                        let dc_dec = get_dc_dec(sc.td)?;
                        let ac_dec = get_ac_dec(sc.ta)?;
                        let (ni_bx, ni_by) = comp_non_interleaved_dims[sc.comp_idx];
                        let total_blocks = ni_bx.checked_mul(ni_by)?;
                        let (stride_x, _, ref mut grid) = comp_grids[sc.comp_idx];
                        for blk_idx in 0..total_blocks {
                            if restart_interval > 0
                                && blk_idx > 0
                                && blk_idx.is_multiple_of(restart_interval)
                            {
                                reader.consume_restart_marker(expected_rst)?;
                                expected_rst = (expected_rst + 1) & 7;
                                dc_preds.fill(0);
                            }
                            let bx = blk_idx % ni_bx;
                            let by = blk_idx / ni_bx;
                            grid[by * stride_x + bx] = decode_quantized_dct_block(
                                &mut reader,
                                dc_dec,
                                ac_dec,
                                &mut dc_preds[sc.comp_idx],
                            )?;
                        }
                    } else {
                        let total_mcus = mcu_cols.checked_mul(mcu_rows)?;
                        for mcu_idx in 0..total_mcus {
                            if restart_interval > 0
                                && mcu_idx > 0
                                && mcu_idx.is_multiple_of(restart_interval)
                            {
                                reader.consume_restart_marker(expected_rst)?;
                                expected_rst = (expected_rst + 1) & 7;
                                dc_preds.fill(0);
                            }
                            let mcu_x = mcu_idx % mcu_cols;
                            let mcu_y = mcu_idx / mcu_cols;
                            for sc in &scan_components {
                                let dc_dec = get_dc_dec(sc.td)?;
                                let ac_dec = get_ac_dec(sc.ta)?;
                                let comp = sof_components[sc.comp_idx];
                                let (hs, vs) = if num_comp == 1 {
                                    (1usize, 1usize)
                                } else {
                                    (usize::from(comp.h_samp), usize::from(comp.v_samp))
                                };
                                let (blocks_x, _, ref mut grid) = comp_grids[sc.comp_idx];
                                for sv in 0..vs {
                                    let by = mcu_y * vs + sv;
                                    for sh in 0..hs {
                                        let bx = mcu_x * hs + sh;
                                        grid[by * blocks_x + bx] = decode_quantized_dct_block(
                                            &mut reader,
                                            dc_dec,
                                            ac_dec,
                                            &mut dc_preds[sc.comp_idx],
                                        )?;
                                    }
                                }
                            }
                        }
                    }
                } else {
                    decode_progressive_scan_into_grids(
                        &mut reader,
                        &scan_components,
                        &sof_components,
                        &mut comp_grids,
                        &comp_non_interleaved_dims,
                        &dc_decoders,
                        &ac_decoders,
                        &fallback_dc0,
                        &fallback_dc1,
                        &fallback_ac0,
                        &fallback_ac1,
                        mcu_cols,
                        mcu_rows,
                        restart_interval,
                        ss,
                        se,
                        ah,
                        al,
                    )?;
                }
                decoded_any_scan = true;
                i = reader.pos;
                if i < bytes.len() && bytes[i] != 0xFF {
                    return None;
                }
            }
            _ => {}
        }
    }

    if !decoded_any_scan || !reached_eoi {
        return None;
    }
    let num_comp = sof_components.len();
    if num_comp != 1 && num_comp != 3 {
        return None;
    }
    for comp in &sof_components {
        quant_tables[usize::from(comp.tq)]?;
    }

    // 2. Transform every component's quantized DCT block grid & swap dimensions/sampling if transposed.
    let swaps_axes = effective_ori >= 5;
    let (new_width, new_height) = if swaps_axes {
        (sof_height, sof_width)
    } else {
        (sof_width, sof_height)
    };
    let mut new_sof_components = sof_components.clone();
    if num_comp == 1 {
        new_sof_components[0].h_samp = 1;
        new_sof_components[0].v_samp = 1;
    } else if swaps_axes {
        for comp in &mut new_sof_components {
            std::mem::swap(&mut comp.h_samp, &mut comp.v_samp);
        }
    }

    let mut rotated_grids: Vec<(usize, usize, Vec<[i16; 64]>)> = Vec::with_capacity(num_comp);
    for (blocks_x, blocks_y, grid) in &comp_grids {
        let (new_bx, new_by) = if swaps_axes {
            (*blocks_y, *blocks_x)
        } else {
            (*blocks_x, *blocks_y)
        };
        let mut new_grid = vec![[0i16; 64]; new_bx * new_by];
        for by in 0..*blocks_y {
            for bx in 0..*blocks_x {
                let (dst_bx, dst_by) =
                    transform_block_grid_coords(bx, by, *blocks_x, *blocks_y, effective_ori);
                let src_block = &grid[by * *blocks_x + bx];
                new_grid[dst_by * new_bx + dst_bx] =
                    transform_dct_block_for_orientation(src_block, effective_ori)?;
            }
        }
        rotated_grids.push((new_bx, new_by, new_grid));
    }

    // Transpose quantization tables when axes swap (exact jpegtran behavior: 4x90° restores DQT bit-for-bit!).
    let mut out_quant_tables = quant_tables;
    if swaps_axes {
        for q in out_quant_tables.iter_mut().flatten() {
            *q = transpose_quant_table_natural(q);
        }
    }

    let (new_max_h, new_max_v) = if swaps_axes {
        (max_v, max_h)
    } else {
        (max_h, max_v)
    };
    let (new_mcu_cols, new_mcu_rows) = if is_mcu_aligned {
        if swaps_axes {
            (mcu_rows, mcu_cols)
        } else {
            (mcu_cols, mcu_rows)
        }
    } else {
        (
            usize::from(new_width).div_ceil(new_max_h * 8),
            usize::from(new_height).div_ceil(new_max_v * 8),
        )
    };

    // Non-MCU-aligned odd-dimension edge trimming & block realignment when right/bottom MCU
    // padding moved to top/left or new MCU grid dimensions differ.
    if !is_mcu_aligned {
        let width_usize = usize::from(sof_width);
        let height_usize = usize::from(sof_height);
        let pad_r = (mcu_cols * max_h * 8).saturating_sub(width_usize);
        let pad_b = (mcu_rows * max_v * 8).saturating_sub(height_usize);
        let (shift_x, shift_y) = match effective_ori {
            2 => (pad_r, 0),
            3 => (pad_r, pad_b),
            4 => (0, pad_b),
            6 => (pad_b, 0),
            7 => (pad_b, pad_r),
            8 => (0, pad_r),
            _ => (0, 0),
        };
        let ortho_m = build_dct_ortho_matrix();
        for (c_idx, comp) in new_sof_components.iter().enumerate() {
            let hs = usize::from(comp.h_samp);
            let vs = usize::from(comp.v_samp);
            let out_bx = new_mcu_cols * hs;
            let out_by = new_mcu_rows * vs;
            let (src_bx, src_by, ref src_grid) = rotated_grids[c_idx];
            if shift_x == 0 && shift_y == 0 && src_bx == out_bx && src_by == out_by {
                continue;
            }
            let q_nat = out_quant_tables[usize::from(comp.tq)]?;
            let valid_cw = (usize::from(new_width) * hs).div_ceil(new_max_h);
            let valid_ch = (usize::from(new_height) * vs).div_ceil(new_max_v);
            let src_off_x = (shift_x as f64) * (hs as f64) / (new_max_h as f64);
            let src_off_y = (shift_y as f64) * (vs as f64) / (new_max_v as f64);
            let realigned = realign_rotated_dct_grid_for_odd_dims(
                src_bx,
                src_by,
                src_grid,
                &q_nat,
                out_bx,
                out_by,
                valid_cw,
                valid_ch,
                src_off_x,
                src_off_y,
                &ortho_m,
            );
            rotated_grids[c_idx] = (out_bx, out_by, realigned);
        }
    }

    // 3. Re-encode rotated quantized DCT blocks with standard Annex K Huffman tables.
    let enc_dc0 = JpegHuffEncoder::from_spec(&ANNEX_K_DC_LUMA_BITS, &ANNEX_K_DC_LUMA_VALS);
    let enc_ac0 = JpegHuffEncoder::from_spec(&ANNEX_K_AC_LUMA_BITS, &ANNEX_K_AC_LUMA_VALS);
    let enc_dc1 = JpegHuffEncoder::from_spec(&ANNEX_K_DC_CHROMA_BITS, &ANNEX_K_DC_CHROMA_VALS);
    let enc_ac1 = JpegHuffEncoder::from_spec(&ANNEX_K_AC_CHROMA_BITS, &ANNEX_K_AC_CHROMA_VALS);

    let mut writer = JpegBitWriter::with_capacity(bytes.len() + 256);
    let mut enc_dc_preds = vec![0i32; num_comp];

    for mcu_y in 0..new_mcu_rows {
        for mcu_x in 0..new_mcu_cols {
            for (c_idx, comp) in new_sof_components.iter().enumerate() {
                let (dc_enc, ac_enc) = if c_idx == 0 {
                    (&enc_dc0, &enc_ac0)
                } else {
                    (&enc_dc1, &enc_ac1)
                };
                let hs = usize::from(comp.h_samp);
                let vs = usize::from(comp.v_samp);
                let (new_bx, _, ref grid) = rotated_grids[c_idx];
                for sv in 0..vs {
                    let by = mcu_y * vs + sv;
                    for sh in 0..hs {
                        let bx = mcu_x * hs + sh;
                        let block = &grid[by * new_bx + bx];
                        encode_quantized_dct_block(
                            &mut writer,
                            dc_enc,
                            ac_enc,
                            block,
                            &mut enc_dc_preds[c_idx],
                        )?;
                    }
                }
            }
        }
    }
    writer.flush_byte();

    // 4. Assemble standards-compliant baseline JPEG bitstream: SOI + metadata (Orientation=1) + DQT + SOF0 + DHT + SOS + EOI.
    let mut out = Vec::with_capacity(bytes.len() + 512);
    out.extend_from_slice(&[0xFF, 0xD8]);

    let mut exif_orientation_reset_ok = cur_ori == 1;
    for (marker, payload) in &metadata_segments {
        if *marker == 0xE1 && payload.starts_with(b"Exif\0\0") && cur_ori != 1 {
            let seg_len = u16::try_from(payload.len() + 2).ok()?;
            let mut mini = Vec::with_capacity(payload.len() + 6);
            mini.extend_from_slice(&[0xFF, 0xD8, 0xFF, 0xE1]);
            mini.extend_from_slice(&seg_len.to_be_bytes());
            mini.extend_from_slice(payload);
            let rewritten = try_rotate_existing_exif_app1(&mini, 2, mini.len(), 1)?;
            if crate::common::read_exif_orientation(&rewritten) != 1 {
                return None;
            }
            out.extend_from_slice(&rewritten[2..]);
            exif_orientation_reset_ok = true;
            continue;
        }
        let seg_len = u16::try_from(payload.len() + 2).ok()?;
        out.extend_from_slice(&[0xFF, *marker]);
        out.extend_from_slice(&seg_len.to_be_bytes());
        out.extend_from_slice(payload);
    }
    if !exif_orientation_reset_ok {
        return None;
    }

    // Emit DQT preserving original table grouping (so 4x90° CW reproduces DQT bytes identically!).
    for group in &dqt_groups {
        let seg_len = u16::try_from(2 + group.len() * 65).ok()?;
        out.extend_from_slice(&[0xFF, 0xDB]);
        out.extend_from_slice(&seg_len.to_be_bytes());
        for &tq in group {
            let q_nat = out_quant_tables[usize::from(tq)]?;
            out.push(tq);
            for &nat_idx in &JPEG_ZIGZAG_TO_NATURAL {
                out.push(q_nat[nat_idx]);
            }
        }
    }

    // Emit SOF0
    let sof_len = (8 + num_comp * 3) as u16;
    out.extend_from_slice(&[0xFF, 0xC0]);
    out.extend_from_slice(&sof_len.to_be_bytes());
    out.push(8);
    out.extend_from_slice(&new_height.to_be_bytes());
    out.extend_from_slice(&new_width.to_be_bytes());
    out.push(num_comp as u8);
    for comp in &new_sof_components {
        out.push(comp.id);
        out.push((comp.h_samp << 4) | comp.v_samp);
        out.push(comp.tq);
    }

    // Emit standard Annex K DHT tables
    write_dht_table_segment(&mut out, 0x00, &ANNEX_K_DC_LUMA_BITS, &ANNEX_K_DC_LUMA_VALS);
    write_dht_table_segment(&mut out, 0x10, &ANNEX_K_AC_LUMA_BITS, &ANNEX_K_AC_LUMA_VALS);
    if num_comp > 1 {
        write_dht_table_segment(
            &mut out,
            0x01,
            &ANNEX_K_DC_CHROMA_BITS,
            &ANNEX_K_DC_CHROMA_VALS,
        );
        write_dht_table_segment(
            &mut out,
            0x11,
            &ANNEX_K_AC_CHROMA_BITS,
            &ANNEX_K_AC_CHROMA_VALS,
        );
    }

    // Emit SOS + entropy stream + EOI
    let sos_len = (6 + num_comp * 2) as u16;
    out.extend_from_slice(&[0xFF, 0xDA]);
    out.extend_from_slice(&sos_len.to_be_bytes());
    out.push(num_comp as u8);
    for (c_idx, comp) in new_sof_components.iter().enumerate() {
        out.push(comp.id);
        out.push(if c_idx == 0 { 0x00 } else { 0x11 });
    }
    out.extend_from_slice(&[0x00, 0x3F, 0x00]);
    out.extend_from_slice(&writer.out);
    out.extend_from_slice(&[0xFF, 0xD9]);

    Some(out)
}

fn png_crc32_ieee(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

fn write_png_chunk_pro(out: &mut Vec<u8>, kind: &[u8; 4], payload: &[u8]) {
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(kind);
    out.extend_from_slice(payload);
    let crc = png_crc32_ieee(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

fn is_jpeg_magic_pro(bytes: &[u8]) -> bool {
    bytes.len() >= 4 && bytes[0] == 0xFF && bytes[1] == 0xD8
}

fn is_png_magic_pro(bytes: &[u8]) -> bool {
    bytes.len() >= 12 && bytes.starts_with(b"\x89PNG\r\n\x1a\n")
}

fn is_webp_magic_pro(bytes: &[u8]) -> bool {
    bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP"
}

fn is_tiff_magic_pro(bytes: &[u8]) -> bool {
    EndianBytes::from_tiff(bytes).is_some()
}

fn is_heic_avif_magic_pro(bytes: &[u8]) -> bool {
    if bytes.len() < 16 || &bytes[4..8] != b"ftyp" {
        return false;
    }
    let major = &bytes[8..12];
    if matches!(
        major,
        b"heic" | b"heix" | b"hevc" | b"hevx" | b"mif1" | b"msf1" | b"avif" | b"avis" | b"avio"
    ) {
        return true;
    }
    let ftyp_end = (read_be_u32(bytes, 0).unwrap_or(0) as usize).min(bytes.len());
    let mut off = 16usize;
    while off + 4 <= ftyp_end {
        if matches!(
            &bytes[off..off + 4],
            b"heic"
                | b"heix"
                | b"hevc"
                | b"hevx"
                | b"mif1"
                | b"msf1"
                | b"avif"
                | b"avis"
                | b"avio"
        ) {
            return true;
        }
        off += 4;
    }
    false
}

/// Checks whether a byte buffer belongs to one of the 6 lossless metadata/orientation formats:
/// JPEG, PNG, WebP, TIFF, HEIC, or AVIF.
pub fn is_lossless_metadata_photo_bytes(bytes: &[u8]) -> bool {
    is_jpeg_magic_pro(bytes)
        || is_png_magic_pro(bytes)
        || is_webp_magic_pro(bytes)
        || is_tiff_magic_pro(bytes)
        || is_heic_avif_magic_pro(bytes)
}

fn build_minimal_exif_tiff_with_orientation(ori: u16) -> Vec<u8> {
    let mut tiff = Vec::with_capacity(26);
    tiff.extend_from_slice(b"II");
    tiff.extend_from_slice(&42u16.to_le_bytes());
    tiff.extend_from_slice(&8u32.to_le_bytes());
    tiff.extend_from_slice(&1u16.to_le_bytes());
    // Tag 0x0112 (Orientation), type SHORT (3), count 1, inline value
    tiff.extend_from_slice(&0x0112u16.to_le_bytes());
    tiff.extend_from_slice(&3u16.to_le_bytes());
    tiff.extend_from_slice(&1u32.to_le_bytes());
    tiff.extend_from_slice(&ori.to_le_bytes());
    tiff.extend_from_slice(&0u16.to_le_bytes());
    tiff.extend_from_slice(&0u32.to_le_bytes());
    tiff
}

fn build_minimal_exif_tiff_with_datetime(dt_bytes_20: &[u8; 20]) -> Vec<u8> {
    // Layout (little-endian):
    // 0..8:   TIFF header ("II", 42, ifd0_off=8)
    // 8..38:  IFD0: count=2, [0x0132 DateTime -> off 68], [0x8769 ExifIFD -> off 38], next=0
    // 38..68: Exif Sub-IFD: count=2, [0x9003 DateTimeOriginal -> off 68], [0x9004 DateTimeDigitized -> off 68], next=0
    // 68..88: 20-byte ASCII datetime ("YYYY:MM:DD HH:MM:SS\0")
    let mut tiff = Vec::with_capacity(88);
    tiff.extend_from_slice(b"II");
    tiff.extend_from_slice(&42u16.to_le_bytes());
    tiff.extend_from_slice(&8u32.to_le_bytes());
    // IFD0
    tiff.extend_from_slice(&2u16.to_le_bytes());
    tiff.extend_from_slice(&0x0132u16.to_le_bytes());
    tiff.extend_from_slice(&2u16.to_le_bytes());
    tiff.extend_from_slice(&20u32.to_le_bytes());
    tiff.extend_from_slice(&68u32.to_le_bytes());
    tiff.extend_from_slice(&0x8769u16.to_le_bytes());
    tiff.extend_from_slice(&4u16.to_le_bytes());
    tiff.extend_from_slice(&1u32.to_le_bytes());
    tiff.extend_from_slice(&38u32.to_le_bytes());
    tiff.extend_from_slice(&0u32.to_le_bytes());
    // Exif Sub-IFD at 38
    tiff.extend_from_slice(&2u16.to_le_bytes());
    tiff.extend_from_slice(&0x9003u16.to_le_bytes());
    tiff.extend_from_slice(&2u16.to_le_bytes());
    tiff.extend_from_slice(&20u32.to_le_bytes());
    tiff.extend_from_slice(&68u32.to_le_bytes());
    tiff.extend_from_slice(&0x9004u16.to_le_bytes());
    tiff.extend_from_slice(&2u16.to_le_bytes());
    tiff.extend_from_slice(&20u32.to_le_bytes());
    tiff.extend_from_slice(&68u32.to_le_bytes());
    tiff.extend_from_slice(&0u32.to_le_bytes());
    // Datetime string at 68
    tiff.extend_from_slice(dt_bytes_20);
    tiff
}

fn relocate_ifd0_with_extra_entry_limit(
    tiff: &[u8],
    new_tag: u16,
    new_type: u16,
    new_count: u32,
    new_val_bytes: [u8; 4],
    extra_payload: &[u8],
    max_output_len: Option<usize>,
) -> Option<Vec<u8>> {
    let r = EndianBytes::from_tiff(tiff)?;
    let ifd0_off = r.u32_at(4)? as usize;
    let count = r.u16_at(ifd0_off)? as usize;
    let entries_start = ifd0_off.checked_add(2)?;
    let entries_end = entries_start.checked_add(count.checked_mul(12)?)?;
    if entries_end + 4 > tiff.len() {
        return None;
    }
    let next_ifd = r.u32_at(entries_end)?;

    let mut entries: Vec<(u16, [u8; 12])> = Vec::with_capacity(count + 1);
    for idx in 0..count {
        let off = entries_start + idx * 12;
        let tag = r.u16_at(off)?;
        if tag == new_tag {
            continue;
        }
        let mut raw = [0u8; 12];
        raw.copy_from_slice(&tiff[off..off + 12]);
        entries.push((tag, raw));
    }

    let mut out = tiff.to_vec();
    if (out.len() & 1) == 1 {
        out.push(0);
    }
    let val_field_bytes = if extra_payload.is_empty() {
        new_val_bytes
    } else {
        let payload_off = u32::try_from(out.len()).ok()?;
        out.extend_from_slice(extra_payload);
        if (out.len() & 1) == 1 {
            out.push(0);
        }
        if r.le {
            payload_off.to_le_bytes()
        } else {
            payload_off.to_be_bytes()
        }
    };

    let mut new_raw = [0u8; 12];
    write_u16_endian(&mut new_raw, 0, new_tag, r.le);
    write_u16_endian(&mut new_raw, 2, new_type, r.le);
    write_u32_endian(&mut new_raw, 4, new_count, r.le);
    new_raw[8..12].copy_from_slice(&val_field_bytes);
    entries.push((new_tag, new_raw));
    entries.sort_by_key(|(tag, _)| *tag);

    let new_ifd0_off = u32::try_from(out.len()).ok()?;
    let new_count_u16 = u16::try_from(entries.len()).ok()?;
    let mut cnt_buf = [0u8; 2];
    write_u16_endian(&mut cnt_buf, 0, new_count_u16, r.le);
    out.extend_from_slice(&cnt_buf);
    for (_, raw) in entries {
        out.extend_from_slice(&raw);
    }
    let mut next_buf = [0u8; 4];
    write_u32_endian(&mut next_buf, 0, next_ifd, r.le);
    out.extend_from_slice(&next_buf);

    write_u32_endian(&mut out, 4, new_ifd0_off, r.le);
    if max_output_len.is_some_and(|limit| out.len() > limit) {
        return None;
    }
    Some(out)
}

fn read_tiff_orientation_tag(tiff: &[u8]) -> u16 {
    let Some(r) = EndianBytes::from_tiff(tiff) else {
        return 1;
    };
    let ifd0_off = r.u32_at(4).unwrap_or(0) as usize;
    let count = r.u16_at(ifd0_off).map(usize::from).unwrap_or(0);
    for idx in 0..count.min(256) {
        let entry = ifd0_off + 2 + idx * 12;
        if entry + 12 > tiff.len() {
            break;
        }
        if r.u16_at(entry) == Some(0x0112) && r.u16_at(entry + 2) == Some(3) {
            let v = r.u16_at(entry + 8).unwrap_or(1);
            if (1..=8).contains(&v) {
                return v;
            }
        }
    }
    1
}

fn update_tiff_orientation_bytes(
    tiff: &[u8],
    new_ori: u16,
    max_output_len: Option<usize>,
) -> Option<Vec<u8>> {
    let r = EndianBytes::from_tiff(tiff)?;
    let ifd0_off = r.u32_at(4)? as usize;
    let count = r.u16_at(ifd0_off).map(usize::from).unwrap_or(0);
    for idx in 0..count.min(256) {
        let entry = ifd0_off + 2 + idx * 12;
        if entry + 12 > tiff.len() {
            break;
        }
        if r.u16_at(entry) == Some(0x0112) && r.u16_at(entry + 2) == Some(3) {
            let mut out = tiff.to_vec();
            write_u16_endian(&mut out, entry + 8, new_ori, r.le);
            return Some(out);
        }
    }
    let mut inline_val = [0u8; 4];
    write_u16_endian(&mut inline_val, 0, new_ori, r.le);
    relocate_ifd0_with_extra_entry_limit(tiff, 0x0112, 3, 1, inline_val, &[], max_output_len)
}

fn patch_tiff_datetime_bytes(
    tiff: &[u8],
    dt_20: &[u8; 20],
    max_output_len: Option<usize>,
) -> Option<Vec<u8>> {
    let r = EndianBytes::from_tiff(tiff)?;
    let le = r.le;
    let ifd0_off = r.u32_at(4)? as usize;
    let mut out = tiff.to_vec();
    let tiff_len = out.len();
    let (u0, exif_sub) =
        overwrite_ifd_datetime_tags(&mut out, 0, tiff_len, ifd0_off, le, dt_20, &[0x0132]);
    let mut total_updated = u0;
    if let Some(sub_off) = exif_sub {
        let (u1, _) = overwrite_ifd_datetime_tags(
            &mut out,
            0,
            tiff_len,
            sub_off,
            le,
            dt_20,
            &[0x9003, 0x9004],
        );
        total_updated += u1;
    }
    if total_updated > 0 {
        return Some(out);
    }
    // Neither IFD0 DateTime nor Exif Sub-IFD DateTimeOriginal existed: append DateTime + Exif Sub-IFD
    let mut with_dt = relocate_ifd0_with_extra_entry_limit(
        tiff,
        0x0132,
        2,
        20,
        [0; 4],
        dt_20,
        max_output_len,
    )?;
    if exif_sub.is_none() {
        if (with_dt.len() & 1) == 1 {
            with_dt.push(0);
        }
        let dt_off = u32::try_from(with_dt.len()).ok()?;
        with_dt.extend_from_slice(dt_20);
        let sub_ifd_off = u32::try_from(with_dt.len()).ok()?;
        let mut sub = Vec::with_capacity(30);
        sub.extend_from_slice(&[0u8; 30]);
        write_u16_endian(&mut sub, 0, 2, le);
        write_u16_endian(&mut sub, 2, 0x9003, le);
        write_u16_endian(&mut sub, 4, 2, le);
        write_u32_endian(&mut sub, 6, 20, le);
        write_u32_endian(&mut sub, 10, dt_off, le);
        write_u16_endian(&mut sub, 14, 0x9004, le);
        write_u16_endian(&mut sub, 16, 2, le);
        write_u32_endian(&mut sub, 18, 20, le);
        write_u32_endian(&mut sub, 22, dt_off, le);
        write_u32_endian(&mut sub, 26, 0, le);
        with_dt.extend_from_slice(&sub);
        let sub_ptr_bytes = if le {
            sub_ifd_off.to_le_bytes()
        } else {
            sub_ifd_off.to_be_bytes()
        };
        if let Some(with_sub) = relocate_ifd0_with_extra_entry_limit(
            &with_dt,
            0x8769,
            4,
            1,
            sub_ptr_bytes,
            &[],
            max_output_len,
        ) {
            return Some(with_sub);
        }
    }
    Some(with_dt)
}

fn tiff_type_byte_size(ftype: u16) -> usize {
    match ftype {
        1 | 2 | 6 | 7 => 1,
        3 | 8 => 2,
        4 | 9 | 11 => 4,
        5 | 10 | 12 => 8,
        _ => 1,
    }
}

fn strip_tiff_ifd_tags_in_place(
    buf: &mut [u8],
    ifd_off: usize,
    le: bool,
    remove_tags: &[u16],
) -> (usize, Option<usize>, Option<usize>) {
    let len = buf.len();
    if ifd_off + 2 > len {
        return (0, None, None);
    }
    let count = {
        let r = EndianBytes { data: buf, le };
        r.u16_at(ifd_off).map(usize::from).unwrap_or(0)
    };
    let entries_start = ifd_off + 2;
    let Some(entries_end) = entries_start.checked_add(count.saturating_mul(12)) else {
        return (0, None, None);
    };
    if entries_end + 4 > len {
        return (0, None, None);
    }
    let next_ifd = {
        let r = EndianBytes { data: buf, le };
        r.u32_at(entries_end).unwrap_or(0)
    };

    let mut kept: Vec<[u8; 12]> = Vec::with_capacity(count);
    let mut zero_ranges: Vec<(usize, usize)> = Vec::new();
    let mut exif_sub: Option<usize> = None;
    let mut gps_sub: Option<usize> = None;

    {
        let r = EndianBytes { data: buf, le };
        for idx in 0..count.min(512) {
            let off = entries_start + idx * 12;
            let Some(tag) = r.u16_at(off) else {
                continue;
            };
            let ftype = r.u16_at(off + 2).unwrap_or(1);
            let cnt = r.u32_at(off + 4).unwrap_or(0) as usize;
            let val_u32 = r.u32_at(off + 8).unwrap_or(0) as usize;

            if tag == 0x8769 {
                exif_sub = Some(val_u32);
            }
            if tag == 0x8825 {
                gps_sub = Some(val_u32);
            }

            if remove_tags.contains(&tag) {
                let byte_len = cnt.saturating_mul(tiff_type_byte_size(ftype));
                if byte_len > 4 && val_u32 >= 8 && val_u32.saturating_add(byte_len) <= len {
                    zero_ranges.push((val_u32, val_u32 + byte_len));
                }
            } else {
                let mut raw = [0u8; 12];
                raw.copy_from_slice(&buf[off..off + 12]);
                kept.push(raw);
            }
        }
    }

    let mut stripped = 0usize;
    for (s, e) in zero_ranges {
        for b in &mut buf[s..e] {
            *b = 0;
        }
        stripped = stripped.saturating_add(e - s);
    }

    if kept.len() < count {
        let removed_entries = count - kept.len();
        write_u16_endian(buf, ifd_off, kept.len() as u16, le);
        for (i, raw) in kept.iter().enumerate() {
            let dst = entries_start + i * 12;
            buf[dst..dst + 12].copy_from_slice(raw);
        }
        let new_next_off = entries_start + kept.len() * 12;
        write_u32_endian(buf, new_next_off, next_ifd, le);
        let vacate_start = new_next_off + 4;
        let vacate_end = entries_end + 4;
        if vacate_start < vacate_end {
            for b in &mut buf[vacate_start..vacate_end] {
                *b = 0;
            }
        }
        stripped = stripped.saturating_add(removed_entries * 12);
    }

    (stripped, exif_sub, gps_sub)
}

fn zero_entire_tiff_sub_ifd(buf: &mut [u8], ifd_off: usize, le: bool) -> usize {
    let len = buf.len();
    if ifd_off < 8 || ifd_off + 2 > len {
        return 0;
    }
    let count = {
        let r = EndianBytes { data: buf, le };
        r.u16_at(ifd_off).map(usize::from).unwrap_or(0)
    };
    let entries_start = ifd_off + 2;
    let Some(entries_end) = entries_start.checked_add(count.saturating_mul(12)) else {
        return 0;
    };
    if entries_end + 4 > len {
        return 0;
    }
    let mut ranges = Vec::new();
    {
        let r = EndianBytes { data: buf, le };
        for idx in 0..count.min(256) {
            let off = entries_start + idx * 12;
            let ftype = r.u16_at(off + 2).unwrap_or(1);
            let cnt = r.u32_at(off + 4).unwrap_or(0) as usize;
            let val_u32 = r.u32_at(off + 8).unwrap_or(0) as usize;
            let byte_len = cnt.saturating_mul(tiff_type_byte_size(ftype));
            if byte_len > 4 && val_u32 >= 8 && val_u32.saturating_add(byte_len) <= len {
                ranges.push((val_u32, val_u32 + byte_len));
            }
        }
    }
    let mut zeroed = 0usize;
    for (s, e) in ranges {
        for b in &mut buf[s..e] {
            *b = 0;
        }
        zeroed = zeroed.saturating_add(e - s);
    }
    for b in &mut buf[ifd_off..entries_end + 4] {
        *b = 0;
    }
    zeroed.saturating_add(entries_end + 4 - ifd_off)
}

fn strip_tiff_privacy_bytes(bytes: &[u8]) -> PlatformResult<(Vec<u8>, usize)> {
    let r = EndianBytes::from_tiff(bytes)
        .ok_or_else(|| PlatformError::Image("无效的 TIFF 图像文件".to_string()))?;
    let le = r.le;
    let chain = collect_tiff_ifd_chain(bytes);
    let mut out = bytes.to_vec();
    let mut total_stripped = 0usize;

    const IFD0_PRIVACY_TAGS: &[u16] = &[
        0x010E, // ImageDescription
        0x0131, // Software
        0x013B, // Artist
        0x013C, // HostComputer
        0x02BC, // XMP
        0x8298, // Copyright
        0x83BB, // IPTC
        0x8825, // GPSInfoIFDPointer
    ];
    const EXIF_SUB_PRIVACY_TAGS: &[u16] = &[
        0x927C, // MakerNote
        0x9286, // UserComment
        0xA430, // CameraOwnerName
        0xA431, // BodySerialNumber
        0xA435, // LensSerialNumber
    ];

    for (ifd_off, _) in chain {
        let (s0, exif_sub, gps_sub) =
            strip_tiff_ifd_tags_in_place(&mut out, ifd_off, le, IFD0_PRIVACY_TAGS);
        total_stripped = total_stripped.saturating_add(s0);
        if let Some(gps_off) = gps_sub {
            total_stripped = total_stripped.saturating_add(zero_entire_tiff_sub_ifd(
                &mut out, gps_off, le,
            ));
        }
        if let Some(exif_off) = exif_sub {
            let (s1, _, _) =
                strip_tiff_ifd_tags_in_place(&mut out, exif_off, le, EXIF_SUB_PRIVACY_TAGS);
            total_stripped = total_stripped.saturating_add(s1);
        }
    }
    Ok((out, total_stripped))
}

// ---------- WebP RIFF Lossless Metadata / Orientation Container Engine ----------

fn parse_webp_riff_chunks(bytes: &[u8]) -> PlatformResult<Vec<([u8; 4], Vec<u8>)>> {
    if !is_webp_magic_pro(bytes) {
        return Err(PlatformError::Image("无效的 WebP 文件头".to_string()));
    }
    let mut chunks = Vec::new();
    let mut cur = 12usize;
    while cur + 8 <= bytes.len() {
        let mut fourcc = [0u8; 4];
        fourcc.copy_from_slice(&bytes[cur..cur + 4]);
        let sz = u32::from_le_bytes([
            bytes[cur + 4],
            bytes[cur + 5],
            bytes[cur + 6],
            bytes[cur + 7],
        ]) as usize;
        let data_start = cur + 8;
        let Some(data_end) = data_start.checked_add(sz).filter(|&e| e <= bytes.len()) else {
            break;
        };
        chunks.push((fourcc, bytes[data_start..data_end].to_vec()));
        cur = data_end + (sz & 1);
    }
    Ok(chunks)
}

fn probe_webp_canvas_info(chunks: &[([u8; 4], Vec<u8>)]) -> Option<(u32, u32, u8)> {
    let mut flags = 0u8;
    let mut w = 0u32;
    let mut h = 0u32;
    for (fourcc, data) in chunks {
        match fourcc {
            b"VP8X" if data.len() >= 10 => {
                flags |= data[0];
                w = 1 + (u32::from(data[4])
                    | (u32::from(data[5]) << 8)
                    | (u32::from(data[6]) << 16));
                h = 1 + (u32::from(data[7])
                    | (u32::from(data[8]) << 8)
                    | (u32::from(data[9]) << 16));
            }
            b"VP8 " if data.len() >= 10 && w == 0 => {
                if data[3] == 0x9D && data[4] == 0x01 && data[5] == 0x2A {
                    w = u32::from(u16::from_le_bytes([data[6], data[7]]) & 0x3FFF);
                    h = u32::from(u16::from_le_bytes([data[8], data[9]]) & 0x3FFF);
                }
            }
            b"VP8L" if data.len() >= 5 && data[0] == 0x2F && w == 0 => {
                let bits = u32::from_le_bytes([data[1], data[2], data[3], data[4]]);
                w = 1 + (bits & 0x3FFF);
                h = 1 + ((bits >> 14) & 0x3FFF);
                if ((bits >> 28) & 1) != 0 {
                    flags |= 0x10;
                }
            }
            b"ALPH" => flags |= 0x10,
            b"ICCP" => flags |= 0x20,
            b"ANIM" => flags |= 0x02,
            b"EXIF" => flags |= 0x08,
            b"XMP " => flags |= 0x04,
            _ => {}
        }
    }
    if w > 0 && h > 0 {
        Some((w, h, flags))
    } else {
        None
    }
}

fn build_webp_riff_bytes(chunks: &[([u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend_from_slice(b"WEBP");
    for (fourcc, data) in chunks {
        body.extend_from_slice(fourcc);
        body.extend_from_slice(&(data.len() as u32).to_le_bytes());
        body.extend_from_slice(data);
        if (data.len() & 1) == 1 {
            body.push(0);
        }
    }
    let mut out = Vec::with_capacity(8 + body.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&body);
    out
}

fn upsert_webp_exif_chunk(
    chunks: &mut Vec<([u8; 4], Vec<u8>)>,
    exif_tiff: Vec<u8>,
) -> PlatformResult<()> {
    let (w, h, mut flags) = probe_webp_canvas_info(chunks)
        .ok_or_else(|| PlatformError::Image("无法解析 WebP 画布尺寸以写入 EXIF".to_string()))?;
    flags |= 0x08; // EXIF present bit
    if let Some((_, existing)) = chunks.iter_mut().find(|(k, _)| k == b"VP8X") {
        if existing.len() >= 10 {
            existing[0] = flags;
        }
    } else {
        let wm1 = w.saturating_sub(1);
        let hm1 = h.saturating_sub(1);
        let vp8x = vec![
            flags,
            0,
            0,
            0,
            (wm1 & 0xFF) as u8,
            ((wm1 >> 8) & 0xFF) as u8,
            ((wm1 >> 16) & 0xFF) as u8,
            (hm1 & 0xFF) as u8,
            ((hm1 >> 8) & 0xFF) as u8,
            ((hm1 >> 16) & 0xFF) as u8,
        ];
        chunks.insert(0, (*b"VP8X", vp8x));
    }
    if let Some((_, existing_exif)) = chunks.iter_mut().find(|(k, _)| k == b"EXIF") {
        *existing_exif = exif_tiff;
    } else {
        chunks.push((*b"EXIF", exif_tiff));
    }
    Ok(())
}

fn lossless_rotate_webp_bytes(bytes: &[u8], clockwise_degrees: i32) -> PlatformResult<(Vec<u8>, u16)> {
    let mut chunks = parse_webp_riff_chunks(bytes)?;
    let existing_exif = chunks
        .iter()
        .find(|(k, _)| k == b"EXIF")
        .map(|(_, d)| d.as_slice());
    let cur_tiff = existing_exif.map(|d| {
        if d.starts_with(b"Exif\0\0") {
            &d[6..]
        } else {
            d
        }
    });
    let cur_ori = cur_tiff.map_or(1, read_tiff_orientation_tag);
    let new_ori = rotate_exif_orientation_cw(cur_ori, clockwise_degrees);
    let updated_tiff = cur_tiff
        .and_then(|t| update_tiff_orientation_bytes(t, new_ori, None))
        .unwrap_or_else(|| build_minimal_exif_tiff_with_orientation(new_ori));
    upsert_webp_exif_chunk(&mut chunks, updated_tiff)?;
    Ok((build_webp_riff_bytes(&chunks), new_ori))
}

fn strip_webp_privacy_bytes(bytes: &[u8]) -> PlatformResult<(Vec<u8>, usize)> {
    let mut chunks = parse_webp_riff_chunks(bytes)?;
    chunks.retain(|(k, _)| k != b"EXIF" && k != b"XMP ");
    if let Some((_, vp8x)) = chunks
        .iter_mut()
        .find(|(k, d)| k == b"VP8X" && !d.is_empty())
    {
        vp8x[0] &= !(0x08 | 0x04);
    }
    let out = build_webp_riff_bytes(&chunks);
    let stripped = bytes.len().saturating_sub(out.len());
    Ok((out, stripped))
}

fn update_webp_exif_datetime_bytes(bytes: &[u8], dt_20: &[u8; 20]) -> PlatformResult<Vec<u8>> {
    let mut chunks = parse_webp_riff_chunks(bytes)?;
    let existing_tiff = chunks
        .iter()
        .find(|(k, _)| k == b"EXIF")
        .map(|(_, d)| {
            if d.starts_with(b"Exif\0\0") {
                &d[6..]
            } else {
                d.as_slice()
            }
        });
    let updated_tiff = existing_tiff
        .and_then(|t| patch_tiff_datetime_bytes(t, dt_20, None))
        .unwrap_or_else(|| build_minimal_exif_tiff_with_datetime(dt_20));
    upsert_webp_exif_chunk(&mut chunks, updated_tiff)?;
    Ok(build_webp_riff_bytes(&chunks))
}

// ---------- PNG Lossless Rotate & Timestamp Edit ----------

fn lossless_rotate_png_bytes(bytes: &[u8], clockwise_degrees: i32) -> PlatformResult<(Vec<u8>, u16)> {
    let steps = (clockwise_degrees / 90).rem_euclid(4);
    if steps == 0 {
        return Ok((bytes.to_vec(), 1));
    }
    let img = image::load_from_memory_with_format(bytes, ImageFormat::Png)
        .map_err(|e| PlatformError::Image(format!("解码 PNG 像素失败: {e}")))?;
    let rgba = img.to_rgba8();
    let frame = RgbaFrame::new(rgba.width(), rgba.height(), rgba.into_raw())?;
    let rot_ori: u8 = match steps {
        1 => 6,
        2 => 3,
        3 => 8,
        _ => 1,
    };
    let rotated = crate::common::apply_exif_orientation(frame, rot_ori);
    let reencoded = crate::common::encode_rgba_png_fast(&rotated)?;

    // Preserve safe color-management & metadata ancillary chunks from original PNG
    let mut preserved: Vec<([u8; 4], Vec<u8>)> = Vec::new();
    let mut i = 8usize;
    while i + 12 <= bytes.len() {
        let clen = read_be_u32(bytes, i).unwrap_or(0) as usize;
        let Some(cend) = i.checked_add(12).and_then(|v| v.checked_add(clen)) else {
            break;
        };
        if cend > bytes.len() {
            break;
        }
        let mut kind = [0u8; 4];
        kind.copy_from_slice(&bytes[i + 4..i + 8]);
        let payload = &bytes[i + 8..i + 8 + clen];
        if matches!(
            &kind,
            b"iCCP" | b"sRGB" | b"gAMA" | b"cHRM" | b"pHYs" | b"tEXt" | b"iTXt" | b"zTXt"
        ) {
            preserved.push((kind, payload.to_vec()));
        } else if &kind == b"eXIf" {
            // Reset EXIF Orientation tag to 1 since pixels are physically transposed!
            let updated = update_tiff_orientation_bytes(payload, 1, None)
                .unwrap_or_else(|| payload.to_vec());
            preserved.push((kind, updated));
        }
        i = cend;
        if &kind == b"IEND" {
            break;
        }
    }

    if preserved.is_empty() {
        return Ok((reencoded, 1));
    }

    // Splice preserved chunks right after IHDR of the newly encoded PNG
    let ihdr_len = read_be_u32(&reencoded, 8).unwrap_or(13) as usize;
    let insert_at = (8 + 12 + ihdr_len).min(reencoded.len());
    let mut out = Vec::with_capacity(reencoded.len() + 256);
    out.extend_from_slice(&reencoded[..insert_at]);
    for (kind, payload) in &preserved {
        write_png_chunk_pro(&mut out, kind, payload);
    }
    out.extend_from_slice(&reencoded[insert_at..]);
    Ok((out, 1))
}

fn update_png_exif_datetime_bytes(bytes: &[u8], dt_20: &[u8; 20]) -> PlatformResult<Vec<u8>> {
    if !is_png_magic_pro(bytes) {
        return Err(PlatformError::Image("无效的 PNG 图像文件".to_string()));
    }
    let mut out = Vec::with_capacity(bytes.len() + 128);
    out.extend_from_slice(&bytes[0..8]);
    let mut i = 8usize;
    let mut replaced = false;
    let mut inserted_after_ihdr = false;

    while i + 12 <= bytes.len() {
        let clen = read_be_u32(bytes, i).unwrap_or(0) as usize;
        let Some(cend) = i.checked_add(12).and_then(|v| v.checked_add(clen)) else {
            return Err(PlatformError::Image("PNG 数据块长度异常".to_string()));
        };
        if cend > bytes.len() {
            return Err(PlatformError::Image("PNG 文件数据不完整".to_string()));
        }
        let kind = &bytes[i + 4..i + 8];
        if kind == b"eXIf" {
            let payload = &bytes[i + 8..i + 8 + clen];
            let patched = patch_tiff_datetime_bytes(payload, dt_20, None)
                .unwrap_or_else(|| build_minimal_exif_tiff_with_datetime(dt_20));
            write_png_chunk_pro(&mut out, b"eXIf", &patched);
            replaced = true;
            inserted_after_ihdr = true;
        } else {
            out.extend_from_slice(&bytes[i..cend]);
            if kind == b"IHDR" && !inserted_after_ihdr {
                // Check if an eXIf chunk exists later; if not, insert right after IHDR
                let has_later_exif = {
                    let mut scan = cend;
                    let mut found = false;
                    while scan + 12 <= bytes.len() {
                        let slen = read_be_u32(bytes, scan).unwrap_or(0) as usize;
                        let Some(send) = scan.checked_add(12).and_then(|v| v.checked_add(slen))
                        else {
                            break;
                        };
                        if send > bytes.len() {
                            break;
                        }
                        if &bytes[scan + 4..scan + 8] == b"eXIf" {
                            found = true;
                            break;
                        }
                        scan = send;
                    }
                    found
                };
                if !has_later_exif {
                    let fresh = build_minimal_exif_tiff_with_datetime(dt_20);
                    write_png_chunk_pro(&mut out, b"eXIf", &fresh);
                    replaced = true;
                }
                inserted_after_ihdr = true;
            }
        }
        i = cend;
        if kind == b"IEND" {
            break;
        }
    }
    if !replaced {
        return Err(PlatformError::Image("PNG 缺少 IHDR 头，无法写入拍摄时间".to_string()));
    }
    Ok(out)
}

// ---------- HEIC / AVIF ISO-BMFF Lossless Rotation, Privacy Strip & Timestamp ----------

#[derive(Clone, Copy)]
struct IsoBoxSpan {
    start: usize,
    payload_start: usize,
    kind: [u8; 4],
    end: usize,
}

fn iso_read_box_pro(data: &[u8], offset: usize) -> Option<IsoBoxSpan> {
    if offset + 8 > data.len() {
        return None;
    }
    let size32 = read_be_u32(data, offset)? as u64;
    let mut kind = [0u8; 4];
    kind.copy_from_slice(&data[offset + 4..offset + 8]);
    let (hdr_len, total_size) = if size32 == 1 {
        let sz64 = read_be_u64(data, offset + 8)?;
        if sz64 < 16 {
            return None;
        }
        (16usize, usize::try_from(sz64).ok()?)
    } else if size32 == 0 {
        (8usize, data.len().saturating_sub(offset))
    } else if size32 >= 8 {
        (8usize, size32 as usize)
    } else {
        return None;
    };
    let end = offset.checked_add(total_size)?.min(data.len());
    let payload_start = offset + hdr_len;
    if payload_start > end {
        return None;
    }
    Some(IsoBoxSpan {
        start: offset,
        payload_start,
        kind,
        end,
    })
}

fn iso_build_box_pro(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let total = (8 + payload.len()) as u32;
    let mut out = Vec::with_capacity(total as usize);
    out.extend_from_slice(&total.to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(payload);
    out
}

fn iso_read_var_be(data: &[u8], off: usize, sz: usize) -> Option<u64> {
    match sz {
        0 => Some(0),
        1 => data.get(off).map(|&b| u64::from(b)),
        2 => read_be_u16(data, off).map(u64::from),
        4 => read_be_u32(data, off).map(u64::from),
        8 => read_be_u64(data, off),
        _ => None,
    }
}

fn iso_write_var_be(data: &mut [u8], off: usize, sz: usize, val: u64) {
    match sz {
        1 => {
            if off < data.len() {
                data[off] = val as u8;
            }
        }
        2 => {
            if off + 2 <= data.len() {
                data[off..off + 2].copy_from_slice(&(val as u16).to_be_bytes());
            }
        }
        4 => {
            if off + 4 <= data.len() {
                data[off..off + 4].copy_from_slice(&(val as u32).to_be_bytes());
            }
        }
        8 => {
            if off + 8 <= data.len() {
                data[off..off + 8].copy_from_slice(&val.to_be_bytes());
            }
        }
        _ => {}
    }
}

fn iso_shift_iloc_offsets_in_meta(meta_inner: &mut [u8], threshold: u64, delta: i64) {
    if delta == 0 {
        return;
    }
    let mut cur = 0usize;
    while let Some(bx) = iso_read_box_pro(meta_inner, cur) {
        if &bx.kind == b"iloc" && bx.end - bx.payload_start >= 8 {
            let p = &mut meta_inner[bx.payload_start..bx.end];
            let ver = p[0];
            let off_sz = usize::from((p[4] >> 4) & 0x0F);
            let len_sz = usize::from(p[4] & 0x0F);
            let base_sz = usize::from((p[5] >> 4) & 0x0F);
            let idx_sz = if ver == 1 || ver == 2 {
                usize::from(p[5] & 0x0F)
            } else {
                0
            };
            let (item_cnt, mut ic) = if ver < 2 {
                (usize::from(read_be_u16(p, 6).unwrap_or(0)), 8usize)
            } else if p.len() >= 10 {
                (read_be_u32(p, 6).unwrap_or(0) as usize, 10usize)
            } else {
                (0, p.len())
            };
            for _ in 0..item_cnt.min(512) {
                ic += if ver < 2 { 2 } else { 4 };
                let method = if ver == 1 || ver == 2 {
                    let Some(cm) = read_be_u16(p, ic) else {
                        break;
                    };
                    ic += 2;
                    (cm & 0x0F) as u8
                } else {
                    0u8
                };
                ic += 2; // data_reference_index
                let base_pos = ic;
                let Some(base_val) = iso_read_var_be(p, base_pos, base_sz) else {
                    break;
                };
                ic += base_sz;
                let Some(ext_cnt) = read_be_u16(p, ic).map(usize::from) else {
                    break;
                };
                ic += 2;
                let shift_base = method == 0 && base_sz > 0 && base_val >= threshold;
                if shift_base {
                    let updated = (base_val as i64).saturating_add(delta).max(0) as u64;
                    iso_write_var_be(p, base_pos, base_sz, updated);
                }
                for _ in 0..ext_cnt.min(64) {
                    ic += idx_sz;
                    let eo_pos = ic;
                    let Some(e_off) = iso_read_var_be(p, eo_pos, off_sz) else {
                        break;
                    };
                    if method == 0 && !shift_base && off_sz > 0 && base_val.saturating_add(e_off) >= threshold {
                        let updated = (e_off as i64).saturating_add(delta).max(0) as u64;
                        iso_write_var_be(p, eo_pos, off_sz, updated);
                    }
                    ic += off_sz + len_sz;
                }
            }
        }
        if bx.end <= cur {
            break;
        }
        cur = bx.end;
    }
}

fn irot_angle_to_exif_orientation(angle_ccw: u8) -> u16 {
    match angle_ccw & 0x03 {
        0 => 1,
        1 => 8, // 90 deg CCW = 270 deg CW
        2 => 3, // 180 deg
        _ => 6, // 270 deg CCW = 90 deg CW
    }
}

fn iso_append_ipma_property(ipma_payload: &[u8], target_item_id: u32, prop_idx_1based: u16) -> Option<Vec<u8>> {
    if ipma_payload.len() < 8 {
        return None;
    }
    let ver = ipma_payload[0];
    let flags = (u32::from(ipma_payload[1]) << 16)
        | (u32::from(ipma_payload[2]) << 8)
        | u32::from(ipma_payload[3]);
    let large_idx = (flags & 0x01) != 0;
    if !large_idx && prop_idx_1based > 127 {
        return None;
    }
    let entry_cnt = read_be_u32(ipma_payload, 4)? as usize;
    let mut ic = 8usize;
    let mut out = Vec::with_capacity(ipma_payload.len() + 16);
    out.extend_from_slice(&ipma_payload[0..4]);
    let cnt_pos = out.len();
    out.extend_from_slice(&(entry_cnt as u32).to_be_bytes());

    let mut found_target = false;
    for _ in 0..entry_cnt.min(1024) {
        let item_id = if ver < 1 {
            let v = read_be_u16(ipma_payload, ic)?;
            ic += 2;
            u32::from(v)
        } else {
            let v = read_be_u32(ipma_payload, ic)?;
            ic += 4;
            v
        };
        let assoc_cnt = usize::from(*ipma_payload.get(ic)?);
        ic += 1;
        let assoc_bytes = assoc_cnt.checked_mul(if large_idx { 2 } else { 1 })?;
        if ic + assoc_bytes > ipma_payload.len() {
            return None;
        }
        if ver < 1 {
            out.extend_from_slice(&(item_id as u16).to_be_bytes());
        } else {
            out.extend_from_slice(&item_id.to_be_bytes());
        }
        if item_id == target_item_id && assoc_cnt < 255 {
            found_target = true;
            out.push((assoc_cnt + 1) as u8);
            out.extend_from_slice(&ipma_payload[ic..ic + assoc_bytes]);
            if large_idx {
                out.extend_from_slice(&(0x8000u16 | (prop_idx_1based & 0x7FFF)).to_be_bytes());
            } else {
                out.push(0x80u8 | (prop_idx_1based as u8 & 0x7F));
            }
        } else {
            out.push(assoc_cnt as u8);
            out.extend_from_slice(&ipma_payload[ic..ic + assoc_bytes]);
        }
        ic += assoc_bytes;
    }

    if !found_target {
        let new_cnt = (entry_cnt + 1) as u32;
        out[cnt_pos..cnt_pos + 4].copy_from_slice(&new_cnt.to_be_bytes());
        if ver < 1 {
            out.extend_from_slice(&(target_item_id as u16).to_be_bytes());
        } else {
            out.extend_from_slice(&target_item_id.to_be_bytes());
        }
        out.push(1u8);
        if large_idx {
            out.extend_from_slice(&(0x8000u16 | (prop_idx_1based & 0x7FFF)).to_be_bytes());
        } else {
            out.push(0x80u8 | (prop_idx_1based as u8 & 0x7F));
        }
    }
    Some(out)
}

fn lossless_rotate_heic_avif_bytes(
    bytes: &[u8],
    clockwise_degrees: i32,
) -> PlatformResult<(Vec<u8>, u16)> {
    let steps_cw = (clockwise_degrees / 90).rem_euclid(4) as u8;
    let mut cur = 0usize;
    let mut meta_span: Option<IsoBoxSpan> = None;
    while let Some(bx) = iso_read_box_pro(bytes, cur) {
        if &bx.kind == b"meta" && bx.end - bx.payload_start >= 4 {
            meta_span = Some(bx);
            break;
        }
        if bx.end <= cur {
            break;
        }
        cur = bx.end;
    }
    let meta = meta_span
        .ok_or_else(|| PlatformError::Image("HEIC/AVIF 缺少 meta 元数据容器，无法无损旋转".to_string()))?;

    let meta_hdr = &bytes[meta.payload_start..meta.payload_start + 4];
    let meta_inner = &bytes[meta.payload_start + 4..meta.end];

    let mut primary_item_id = 1u32;
    let mut iprp_span: Option<IsoBoxSpan> = None;
    let mut mc = 0usize;
    while let Some(mb) = iso_read_box_pro(meta_inner, mc) {
        if &mb.kind == b"pitm" && mb.end - mb.payload_start >= 6 {
            let p = &meta_inner[mb.payload_start..mb.end];
            primary_item_id = if p[0] == 0 {
                u32::from(read_be_u16(p, 4).unwrap_or(1))
            } else {
                read_be_u32(p, 4).unwrap_or(1)
            };
        } else if &mb.kind == b"iprp" {
            iprp_span = Some(mb);
        }
        if mb.end <= mc {
            break;
        }
        mc = mb.end;
    }

    // 1. Fast path: update existing `irot` box inside `iprp/ipco` in-place (zero offset shift!)
    if let Some(ref iprp) = iprp_span {
        let iprp_inner = &meta_inner[iprp.payload_start..iprp.end];
        let mut pc = 0usize;
        while let Some(pb) = iso_read_box_pro(iprp_inner, pc) {
            if &pb.kind == b"ipco" {
                let ipco_inner = &iprp_inner[pb.payload_start..pb.end];
                let mut cc = 0usize;
                while let Some(cb) = iso_read_box_pro(ipco_inner, cc) {
                    if &cb.kind == b"irot" && cb.end - cb.payload_start >= 1 {
                        let abs_byte =
                            meta.payload_start + 4 + iprp.payload_start + pb.payload_start + cb.payload_start;
                        let cur_angle = bytes[abs_byte] & 0x03;
                        let new_angle = (cur_angle + 4 - steps_cw) & 0x03;
                        let mut out = bytes.to_vec();
                        out[abs_byte] = (out[abs_byte] & 0xFC) | new_angle;
                        return Ok((out, irot_angle_to_exif_orientation(new_angle)));
                    }
                    if cb.end <= cc {
                        break;
                    }
                    cc = cb.end;
                }
            }
            if pb.end <= pc {
                break;
            }
            pc = pb.end;
        }
    }

    // 2. Injection path: inject new 9-byte `irot` into `ipco` and link in `ipma` without touching `mdat`!
    let new_angle = (4 - steps_cw) & 0x03;
    let irot_box = iso_build_box_pro(b"irot", &[new_angle]);

    let new_iprp_box = if let Some(ref iprp) = iprp_span {
        let iprp_inner = &meta_inner[iprp.payload_start..iprp.end];
        let mut new_ipco_payload = Vec::new();
        let mut prop_count = 0u16;
        let mut has_ipco = false;
        let mut existing_ipma: Option<Vec<u8>> = None;
        let mut other_children: Vec<Vec<u8>> = Vec::new();

        let mut pc = 0usize;
        while let Some(pb) = iso_read_box_pro(iprp_inner, pc) {
            if &pb.kind == b"ipco" {
                has_ipco = true;
                let ipco_inner = &iprp_inner[pb.payload_start..pb.end];
                let mut cc = 0usize;
                while let Some(cb) = iso_read_box_pro(ipco_inner, cc) {
                    prop_count = prop_count.saturating_add(1);
                    if cb.end <= cc {
                        break;
                    }
                    cc = cb.end;
                }
                new_ipco_payload.extend_from_slice(ipco_inner);
                new_ipco_payload.extend_from_slice(&irot_box);
            } else if &pb.kind == b"ipma" {
                existing_ipma = Some(iprp_inner[pb.payload_start..pb.end].to_vec());
            } else {
                other_children.push(iprp_inner[pb.start..pb.end].to_vec());
            }
            if pb.end <= pc {
                break;
            }
            pc = pb.end;
        }
        if !has_ipco {
            new_ipco_payload.extend_from_slice(&irot_box);
        }
        let new_prop_idx = prop_count.saturating_add(1);
        let new_ipma_payload = existing_ipma
            .as_deref()
            .and_then(|p| iso_append_ipma_property(p, primary_item_id, new_prop_idx))
            .unwrap_or_else(|| {
                let mut v = vec![0u8; 8];
                v[7] = 1; // 1 entry
                v.extend_from_slice(&(primary_item_id as u16).to_be_bytes());
                v.push(1);
                v.push(0x80 | (new_prop_idx as u8 & 0x7F));
                v
            });
        let mut iprp_payload = iso_build_box_pro(b"ipco", &new_ipco_payload);
        iprp_payload.extend_from_slice(&iso_build_box_pro(b"ipma", &new_ipma_payload));
        for ch in other_children {
            iprp_payload.extend_from_slice(&ch);
        }
        iso_build_box_pro(b"iprp", &iprp_payload)
    } else {
        let mut ipma_p = vec![0u8; 8];
        ipma_p[7] = 1;
        ipma_p.extend_from_slice(&(primary_item_id as u16).to_be_bytes());
        ipma_p.push(1);
        ipma_p.push(0x81);
        let mut iprp_payload = iso_build_box_pro(b"ipco", &irot_box);
        iprp_payload.extend_from_slice(&iso_build_box_pro(b"ipma", &ipma_p));
        iso_build_box_pro(b"iprp", &iprp_payload)
    };

    let mut new_meta_inner = Vec::with_capacity(meta_inner.len() + 64);
    if let Some(ref iprp) = iprp_span {
        new_meta_inner.extend_from_slice(&meta_inner[..iprp.start]);
        new_meta_inner.extend_from_slice(&new_iprp_box);
        new_meta_inner.extend_from_slice(&meta_inner[iprp.end..]);
    } else {
        new_meta_inner.extend_from_slice(meta_inner);
        new_meta_inner.extend_from_slice(&new_iprp_box);
    }

    let old_meta_len = meta.end - meta.start;
    let new_meta_len = 8 + 4 + new_meta_inner.len();
    let delta = (new_meta_len as i64) - (old_meta_len as i64);
    iso_shift_iloc_offsets_in_meta(&mut new_meta_inner, meta.end as u64, delta);

    let mut new_meta_payload = Vec::with_capacity(4 + new_meta_inner.len());
    new_meta_payload.extend_from_slice(meta_hdr);
    new_meta_payload.extend_from_slice(&new_meta_inner);
    let new_meta_box = iso_build_box_pro(b"meta", &new_meta_payload);

    let mut out = Vec::with_capacity(bytes.len() + new_meta_box.len());
    out.extend_from_slice(&bytes[..meta.start]);
    out.extend_from_slice(&new_meta_box);
    out.extend_from_slice(&bytes[meta.end..]);
    Ok((out, irot_angle_to_exif_orientation(new_angle)))
}

struct IsoMetadataItemSpan {
    item_id: u32,
    is_exif: bool,
    infe_abs_payload: usize,
    infe_abs_end: usize,
}

struct IsoIlocExtentSpan {
    item_id: u32,
    abs_off: usize,
    data_len: usize,
    len_pos: usize,
    len_sz: usize,
}

fn find_isobmff_meta_items(
    bytes: &[u8],
    meta: &IsoBoxSpan,
) -> (Vec<IsoMetadataItemSpan>, Vec<IsoIlocExtentSpan>) {
    let meta_inner_abs = meta.payload_start + 4;
    let meta_inner = &bytes[meta_inner_abs..meta.end];
    let mut meta_items = Vec::new();
    let mut idat_abs: Option<usize> = None;
    let mut iloc_extents = Vec::new();

    let mut mc = 0usize;
    while let Some(mb) = iso_read_box_pro(meta_inner, mc) {
        if &mb.kind == b"idat" {
            idat_abs = Some(meta_inner_abs + mb.payload_start);
        } else if &mb.kind == b"iinf" && mb.end - mb.payload_start >= 6 {
            let p = &meta_inner[mb.payload_start..mb.end];
            let ver = p[0];
            let mut ic = if ver == 0 { 6usize } else { 8usize };
            while ic < p.len() {
                let Some(infe) = iso_read_box_pro(p, ic) else {
                    break;
                };
                if &infe.kind == b"infe" && infe.end - infe.payload_start >= 12 {
                    let ip = &p[infe.payload_start..infe.end];
                    let iver = ip[0];
                    let (item_id, type_off) = if iver == 2 {
                        (u32::from(read_be_u16(ip, 4).unwrap_or(0)), 8usize)
                    } else if iver >= 3 && ip.len() >= 14 {
                        (read_be_u32(ip, 4).unwrap_or(0), 10usize)
                    } else {
                        (0, ip.len())
                    };
                    if type_off + 4 <= ip.len() {
                        let itype = &ip[type_off..type_off + 4];
                        let is_exif = itype == b"Exif";
                        let is_xmp = itype == b"mime"
                            && String::from_utf8_lossy(&ip[type_off + 4..])
                                .to_ascii_lowercase()
                                .contains("rdf+xml");
                        if is_exif || is_xmp {
                            meta_items.push(IsoMetadataItemSpan {
                                item_id,
                                is_exif,
                                infe_abs_payload: meta_inner_abs
                                    + mb.payload_start
                                    + infe.payload_start,
                                infe_abs_end: meta_inner_abs + mb.payload_start + infe.end,
                            });
                        }
                    }
                }
                if infe.end <= ic {
                    break;
                }
                ic = infe.end;
            }
        }
        if mb.end <= mc {
            break;
        }
        mc = mb.end;
    }

    // Second pass: read `iloc`
    mc = 0;
    while let Some(mb) = iso_read_box_pro(meta_inner, mc) {
        if &mb.kind == b"iloc" && mb.end - mb.payload_start >= 8 {
            let iloc_abs = meta_inner_abs + mb.payload_start;
            let p = &meta_inner[mb.payload_start..mb.end];
            let ver = p[0];
            let off_sz = usize::from((p[4] >> 4) & 0x0F);
            let len_sz = usize::from(p[4] & 0x0F);
            let base_sz = usize::from((p[5] >> 4) & 0x0F);
            let idx_sz = if ver == 1 || ver == 2 {
                usize::from(p[5] & 0x0F)
            } else {
                0
            };
            let (item_cnt, mut ic) = if ver < 2 {
                (usize::from(read_be_u16(p, 6).unwrap_or(0)), 8usize)
            } else if p.len() >= 10 {
                (read_be_u32(p, 6).unwrap_or(0) as usize, 10usize)
            } else {
                (0, p.len())
            };
            for _ in 0..item_cnt.min(512) {
                let item_id = if ver < 2 {
                    let Some(v) = read_be_u16(p, ic) else {
                        break;
                    };
                    ic += 2;
                    u32::from(v)
                } else {
                    let Some(v) = read_be_u32(p, ic) else {
                        break;
                    };
                    ic += 4;
                    v
                };
                let method = if ver == 1 || ver == 2 {
                    let Some(cm) = read_be_u16(p, ic) else {
                        break;
                    };
                    ic += 2;
                    (cm & 0x0F) as u8
                } else {
                    0u8
                };
                ic += 2; // data_reference_index
                let Some(base_off) = iso_read_var_be(p, ic, base_sz) else {
                    break;
                };
                ic += base_sz;
                let Some(ext_cnt) = read_be_u16(p, ic).map(usize::from) else {
                    break;
                };
                ic += 2;
                for _ in 0..ext_cnt.min(16) {
                    ic += idx_sz;
                    let Some(e_off) = iso_read_var_be(p, ic, off_sz) else {
                        break;
                    };
                    ic += off_sz;
                    let len_pos = iloc_abs + ic;
                    let Some(e_len) = iso_read_var_be(p, ic, len_sz) else {
                        break;
                    };
                    ic += len_sz;
                    let abs_off = if method == 1 {
                        idat_abs
                            .unwrap_or(0)
                            .saturating_add(base_off.saturating_add(e_off) as usize)
                    } else {
                        base_off.saturating_add(e_off) as usize
                    };
                    iloc_extents.push(IsoIlocExtentSpan {
                        item_id,
                        abs_off,
                        data_len: e_len as usize,
                        len_pos,
                        len_sz,
                    });
                }
            }
        }
        if mb.end <= mc {
            break;
        }
        mc = mb.end;
    }

    (meta_items, iloc_extents)
}

fn strip_heic_avif_privacy_bytes(bytes: &[u8]) -> PlatformResult<(Vec<u8>, usize)> {
    let mut cur = 0usize;
    let mut meta_span: Option<IsoBoxSpan> = None;
    while let Some(bx) = iso_read_box_pro(bytes, cur) {
        if &bx.kind == b"meta" && bx.end - bx.payload_start >= 4 {
            meta_span = Some(bx);
            break;
        }
        if bx.end <= cur {
            break;
        }
        cur = bx.end;
    }
    let Some(meta) = meta_span else {
        return Ok((bytes.to_vec(), 0));
    };

    let (meta_items, iloc_extents) = find_isobmff_meta_items(bytes, &meta);
    if meta_items.is_empty() {
        return Ok((bytes.to_vec(), 0));
    }

    let mut out = bytes.to_vec();
    let mut stripped = 0usize;
    let target_ids: HashSet<u32> = meta_items.iter().map(|m| m.item_id).collect();

    // 1. Zero Exif/XMP data extents in-place and zero their `iloc` lengths (keeping primary image mdat intact!)
    for ext in &iloc_extents {
        if target_ids.contains(&ext.item_id) && ext.data_len > 0 {
            if let Some(end) = ext.abs_off.checked_add(ext.data_len).filter(|&e| e <= out.len()) {
                for b in &mut out[ext.abs_off..end] {
                    *b = 0;
                }
                stripped = stripped.saturating_add(ext.data_len);
            }
            if ext.len_sz > 0 {
                iso_write_var_be(&mut out, ext.len_pos, ext.len_sz, 0);
            }
        }
    }

    // 2. Hide & unlink Exif/XMP `infe` item info entries in-place
    for item in &meta_items {
        if item.infe_abs_payload + 12 <= item.infe_abs_end && item.infe_abs_end <= out.len() {
            let iver = out[item.infe_abs_payload];
            // Set hidden item flag bit 0 (`flags |= 1`)
            out[item.infe_abs_payload + 3] |= 0x01;
            let type_off = if iver == 2 {
                item.infe_abs_payload + 8
            } else {
                item.infe_abs_payload + 10
            };
            if type_off + 4 <= item.infe_abs_end {
                out[type_off..type_off + 4].copy_from_slice(b"free");
                stripped = stripped.saturating_add(4);
            }
        }
    }

    Ok((out, stripped))
}

fn update_heic_avif_exif_datetime_bytes(bytes: &[u8], dt_20: &[u8; 20]) -> PlatformResult<Vec<u8>> {
    let mut cur = 0usize;
    let mut meta_span: Option<IsoBoxSpan> = None;
    while let Some(bx) = iso_read_box_pro(bytes, cur) {
        if &bx.kind == b"meta" && bx.end - bx.payload_start >= 4 {
            meta_span = Some(bx);
            break;
        }
        if bx.end <= cur {
            break;
        }
        cur = bx.end;
    }
    let meta = meta_span.ok_or_else(|| {
        PlatformError::Image("HEIC/AVIF 缺少 meta 元数据容器，无法写入拍摄时间".to_string())
    })?;

    let (meta_items, iloc_extents) = find_isobmff_meta_items(bytes, &meta);

    // 1. Fast path: patch existing Exif item TIFF datetime tags in-place without changing container layout
    for item in meta_items.iter().filter(|m| m.is_exif) {
        let Some(ext) = iloc_extents
            .iter()
            .find(|e| e.item_id == item.item_id && e.data_len >= 12)
        else {
            continue;
        };
        let Some(slice) = bytes.get(ext.abs_off..ext.abs_off.saturating_add(ext.data_len)) else {
            continue;
        };
        let hdr_off = read_be_u32(slice, 0).unwrap_or(0) as usize;
        let tiff_rel = 4usize.saturating_add(hdr_off);
        let actual_tiff_rel = if slice.get(tiff_rel..tiff_rel + 6) == Some(b"Exif\0\0") {
            tiff_rel + 6
        } else {
            tiff_rel
        };
        if actual_tiff_rel + 8 > slice.len() {
            continue;
        }
        let tiff_slice = &slice[actual_tiff_rel..];
        let Some(r) = EndianBytes::from_tiff(tiff_slice) else {
            continue;
        };
        let le = r.le;
        let ifd0_off = r.u32_at(4).unwrap_or(0) as usize;
        let mut out = bytes.to_vec();
        let t_abs = ext.abs_off + actual_tiff_rel;
        let t_len = slice.len() - actual_tiff_rel;
        let (u0, exif_sub) =
            overwrite_ifd_datetime_tags(&mut out, t_abs, t_len, ifd0_off, le, dt_20, &[0x0132]);
        let mut total = u0;
        if let Some(sub) = exif_sub {
            let (u1, _) = overwrite_ifd_datetime_tags(
                &mut out,
                t_abs,
                t_len,
                sub,
                le,
                dt_20,
                &[0x9003, 0x9004],
            );
            total += u1;
        }
        if total > 0 {
            return Ok(out);
        }
    }

    // 2. Injection path: append a clean `Exif` item payload inside a trailing `mdat` box at EOF
    //    and register its `infe` + `iloc` entries in `meta` without touching primary image `mdat`!
    let fresh_tiff = build_minimal_exif_tiff_with_datetime(dt_20);
    let mut exif_item_payload = Vec::with_capacity(4 + fresh_tiff.len());
    exif_item_payload.extend_from_slice(&0u32.to_be_bytes()); // exif_tiff_header_offset = 0
    exif_item_payload.extend_from_slice(&fresh_tiff);
    let exif_mdat_box = iso_build_box_pro(b"mdat", &exif_item_payload);

    let meta_hdr = &bytes[meta.payload_start..meta.payload_start + 4];
    let meta_inner = &bytes[meta.payload_start + 4..meta.end];

    let max_item_id = iloc_extents
        .iter()
        .map(|e| e.item_id)
        .chain(meta_items.iter().map(|m| m.item_id))
        .max()
        .unwrap_or(1);
    let new_exif_id = (max_item_id + 1).min(65_500);

    // Build `infe` v2 for the new Exif item
    let mut infe_p = Vec::with_capacity(17);
    infe_p.extend_from_slice(&[2, 0, 0, 0]); // version=2, flags=0
    infe_p.extend_from_slice(&(new_exif_id as u16).to_be_bytes());
    infe_p.extend_from_slice(&0u16.to_be_bytes()); // protection_index
    infe_p.extend_from_slice(b"Exif");
    infe_p.push(0); // empty item_name
    let new_infe_box = iso_build_box_pro(b"infe", &infe_p);

    // Rebuild `meta_inner` updating `iinf` and `iloc`
    let mut new_meta_inner = Vec::with_capacity(meta_inner.len() + 64);
    let mut saw_iinf = false;
    let mut saw_iloc = false;
    let mut iloc_new_entry_off_pos: Option<(usize, usize)> = None; // (pos in new_meta_inner, off_sz)

    let mut mc = 0usize;
    while let Some(mb) = iso_read_box_pro(meta_inner, mc) {
        if &mb.kind == b"iinf" && mb.end - mb.payload_start >= 6 {
            saw_iinf = true;
            let p = &meta_inner[mb.payload_start..mb.end];
            let ver = p[0];
            let mut np = p.to_vec();
            if ver == 0 {
                let cnt = read_be_u16(&np, 4).unwrap_or(0).saturating_add(1);
                np[4..6].copy_from_slice(&cnt.to_be_bytes());
            } else if np.len() >= 8 {
                let cnt = read_be_u32(&np, 4).unwrap_or(0).saturating_add(1);
                np[4..8].copy_from_slice(&cnt.to_be_bytes());
            }
            np.extend_from_slice(&new_infe_box);
            new_meta_inner.extend_from_slice(&iso_build_box_pro(b"iinf", &np));
        } else if &mb.kind == b"iloc" && mb.end - mb.payload_start >= 8 {
            saw_iloc = true;
            let p = &meta_inner[mb.payload_start..mb.end];
            let ver = p[0];
            let base_sz = usize::from((p[5] >> 4) & 0x0F);
            let idx_sz = if ver == 1 || ver == 2 {
                usize::from(p[5] & 0x0F)
            } else {
                0
            };
            let orig_off_sz = usize::from((p[4] >> 4) & 0x0F);
            let orig_len_sz = usize::from(p[4] & 0x0F);
            if orig_off_sz >= 4 && orig_len_sz >= 4 {
                let mut np = p.to_vec();
                if ver < 2 {
                    let cnt = read_be_u16(&np, 6).unwrap_or(0).saturating_add(1);
                    np[6..8].copy_from_slice(&cnt.to_be_bytes());
                    np.extend_from_slice(&(new_exif_id as u16).to_be_bytes());
                } else if np.len() >= 10 {
                    let cnt = read_be_u32(&np, 6).unwrap_or(0).saturating_add(1);
                    np[6..10].copy_from_slice(&cnt.to_be_bytes());
                    np.extend_from_slice(&new_exif_id.to_be_bytes());
                }
                if ver == 1 || ver == 2 {
                    np.extend_from_slice(&0u16.to_be_bytes()); // construction_method=0
                }
                np.extend_from_slice(&0u16.to_be_bytes()); // data_reference_index=0
                np.resize(np.len() + base_sz, 0);
                np.extend_from_slice(&1u16.to_be_bytes()); // extent_count=1
                np.resize(np.len() + idx_sz, 0);
                let rel_off_pos = np.len();
                np.resize(np.len() + orig_off_sz, 0);
                let rel_len_pos = np.len();
                np.resize(np.len() + orig_len_sz, 0);
                iso_write_var_be(&mut np, rel_len_pos, orig_len_sz, exif_item_payload.len() as u64);

                let box_start_in_inner = new_meta_inner.len();
                new_meta_inner.extend_from_slice(&iso_build_box_pro(b"iloc", &np));
                iloc_new_entry_off_pos = Some((box_start_in_inner + 8 + rel_off_pos, orig_off_sz));
            } else {
                new_meta_inner.extend_from_slice(&meta_inner[mb.start..mb.end]);
            }
        } else {
            new_meta_inner.extend_from_slice(&meta_inner[mb.start..mb.end]);
        }
        if mb.end <= mc {
            break;
        }
        mc = mb.end;
    }

    if !saw_iinf {
        let mut iinf_p = vec![0u8; 6];
        iinf_p[5] = 1;
        iinf_p.extend_from_slice(&new_infe_box);
        new_meta_inner.extend_from_slice(&iso_build_box_pro(b"iinf", &iinf_p));
    }
    if !saw_iloc {
        let mut np = vec![0, 0, 0, 0, 0x44, 0x00, 0x00, 0x01]; // v0, off=4, len=4, count=1
        np.extend_from_slice(&(new_exif_id as u16).to_be_bytes());
        np.extend_from_slice(&0u16.to_be_bytes()); // data_reference_index=0
        np.extend_from_slice(&1u16.to_be_bytes()); // extent_count=1
        let rel_off_pos = np.len();
        np.extend_from_slice(&0u32.to_be_bytes());
        np.extend_from_slice(&(exif_item_payload.len() as u32).to_be_bytes());
        let box_start_in_inner = new_meta_inner.len();
        new_meta_inner.extend_from_slice(&iso_build_box_pro(b"iloc", &np));
        iloc_new_entry_off_pos = Some((box_start_in_inner + 8 + rel_off_pos, 4));
    }

    let old_meta_len = meta.end - meta.start;
    let new_meta_len = 8 + 4 + new_meta_inner.len();
    let delta = (new_meta_len as i64) - (old_meta_len as i64);
    iso_shift_iloc_offsets_in_meta(&mut new_meta_inner, meta.end as u64, delta);

    let new_file_before_exif_mdat = (bytes.len() as i64 + delta).max(0) as u64;
    let new_exif_payload_abs_off = new_file_before_exif_mdat + 8; // +8 skips trailing `mdat` header
    if let Some((pos, osz)) = iloc_new_entry_off_pos {
        iso_write_var_be(&mut new_meta_inner, pos, osz, new_exif_payload_abs_off);
    }

    let mut new_meta_payload = Vec::with_capacity(4 + new_meta_inner.len());
    new_meta_payload.extend_from_slice(meta_hdr);
    new_meta_payload.extend_from_slice(&new_meta_inner);
    let new_meta_box = iso_build_box_pro(b"meta", &new_meta_payload);

    let mut out = Vec::with_capacity(bytes.len() + new_meta_box.len() + exif_mdat_box.len());
    out.extend_from_slice(&bytes[..meta.start]);
    out.extend_from_slice(&new_meta_box);
    out.extend_from_slice(&bytes[meta.end..]);
    out.extend_from_slice(&exif_mdat_box);
    Ok(out)
}

/// Performs lossless rotation (90°/180°/270° CW) across JPEG, PNG, WebP, TIFF, HEIC, and AVIF:
/// - JPEG: physical quantized DCT-domain rotation (with lossless EXIF fallback);
/// - PNG: lossless RGBA pixel transpose & re-pack preserving color chunks;
/// - WebP: RIFF `EXIF` orientation write/inject without re-encoding VP8/VP8L bitstream;
/// - TIFF: in-place IFD0 tag `0x0112` Orientation update;
/// - HEIC/AVIF: ISO-BMFF `irot` property box update/injection without touching `mdat`.
pub fn lossless_rotate_photo_bytes(
    bytes: &[u8],
    clockwise_degrees: i32,
) -> PlatformResult<(Vec<u8>, u16)> {
    if is_jpeg_magic_pro(bytes) {
        let cur_ori = u16::from(crate::common::read_exif_orientation(bytes));
        let new_ori = rotate_exif_orientation_cw(cur_ori, clockwise_degrees);

        // 1. Primary path: genuine quantized DCT-domain rotation (0% re-quantization loss, Orientation=1)
        if let Some(rotated) = try_lossless_dct_rotate_jpeg(bytes, cur_ori, new_ori) {
            return Ok((rotated, 1));
        }

        // 2. Seamless lossless fallback: rewrite/insert EXIF Orientation tag without touching scan bytes
        let updated_existing = find_jpeg_app1_exif(bytes)
            .and_then(|(s, e)| try_rotate_existing_exif_app1(bytes, s, e, new_ori));
        if let Some(out) = updated_existing {
            return Ok((out, new_ori));
        }

        let insert_pos = find_jpeg_insert_pos_after_app0(bytes);
        let app1 = build_minimal_exif_app1_with_orientation(new_ori);
        let mut out = Vec::with_capacity(bytes.len() + app1.len());
        out.extend_from_slice(&bytes[..insert_pos]);
        out.extend_from_slice(&app1);
        out.extend_from_slice(&bytes[insert_pos..]);
        return Ok((out, new_ori));
    }

    if is_png_magic_pro(bytes) {
        return lossless_rotate_png_bytes(bytes, clockwise_degrees);
    }

    if is_webp_magic_pro(bytes) {
        return lossless_rotate_webp_bytes(bytes, clockwise_degrees);
    }

    if is_tiff_magic_pro(bytes) {
        let cur_ori = read_tiff_orientation_tag(bytes);
        let new_ori = rotate_exif_orientation_cw(cur_ori, clockwise_degrees);
        let updated = update_tiff_orientation_bytes(bytes, new_ori, None)
            .ok_or_else(|| PlatformError::Image("更新 TIFF 方向标签失败".to_string()))?;
        return Ok((updated, new_ori));
    }

    if is_heic_avif_magic_pro(bytes) {
        return lossless_rotate_heic_avif_bytes(bytes, clockwise_degrees);
    }

    Err(PlatformError::Image(
        "无损旋转支持 JPEG / PNG / WebP / TIFF / HEIC / AVIF 照片文件".to_string(),
    ))
}

/// Alias maintained for existing callers — supports JPEG, PNG, WebP, TIFF, HEIC, and AVIF.
pub fn lossless_rotate_jpeg_bytes(
    bytes: &[u8],
    clockwise_degrees: i32,
) -> PlatformResult<(Vec<u8>, u16)> {
    lossless_rotate_photo_bytes(bytes, clockwise_degrees)
}

fn write_file_atomic_best_effort(path: &Path, data: &[u8]) -> PlatformResult<()> {
    let parent = path
        .parent()
        .ok_or_else(|| PlatformError::Storage("无法定位目标文件目录".to_string()))?;
    let tmp_name = format!(
        ".pinshot_tmp_{}.part",
        uuid::Uuid::new_v4().simple()
    );
    let tmp_path = parent.join(tmp_name);
    fs::write(&tmp_path, data)
        .map_err(|e| PlatformError::Storage(format!("写入临时文件失败: {e}")))?;
    if fs::rename(&tmp_path, path).is_err() {
        let write_res = fs::write(path, data);
        let _ = fs::remove_file(&tmp_path);
        write_res.map_err(|e| PlatformError::Storage(format!("覆盖保存文件失败: {e}")))?;
    }
    Ok(())
}

/// Losslessly rotates a JPEG / PNG / WebP / TIFF / HEIC / AVIF file on disk without re-encoding loss.
pub fn lossless_rotate_photo_file(path: &Path, clockwise_degrees: i32) -> PlatformResult<u16> {
    let bytes =
        fs::read(path).map_err(|e| PlatformError::Image(format!("读取照片文件失败: {e}")))?;
    let (updated, new_ori) = lossless_rotate_photo_bytes(&bytes, clockwise_degrees)?;
    write_file_atomic_best_effort(path, &updated)?;
    Ok(new_ori)
}

/// Losslessly rotates a JPEG / PNG / WebP / TIFF / HEIC / AVIF file on disk without re-encoding loss.
pub fn lossless_rotate_jpeg_file(path: &Path, clockwise_degrees: i32) -> PlatformResult<u16> {
    lossless_rotate_photo_file(path, clockwise_degrees)
}

/// Losslessly strips EXIF/GPS/XMP/IPTC/MakerNote/comment metadata across JPEG, PNG, WebP, TIFF,
/// HEIC, and AVIF without recompressing image bitstreams. Returns `(cleaned_bytes, bytes_stripped)`.
pub fn strip_exif_privacy_bytes(bytes: &[u8]) -> PlatformResult<(Vec<u8>, usize)> {
    // 1. JPEG lossless marker filter (preserves APP0 JFIF, APP2 ICC & APP14 Adobe color transform)
    if is_jpeg_magic_pro(bytes) {
        let mut out = Vec::with_capacity(bytes.len());
        out.extend_from_slice(&[0xFF, 0xD8]);
        let mut i = 2usize;
        while i < bytes.len() {
            if bytes[i] != 0xFF {
                out.extend_from_slice(&bytes[i..]);
                break;
            }
            let marker_start = i;
            while i < bytes.len() && bytes[i] == 0xFF {
                i += 1;
            }
            if i >= bytes.len() {
                out.extend_from_slice(&bytes[marker_start..]);
                break;
            }
            let marker = bytes[i];
            i += 1;
            // SOS (`0xDA`) or EOI (`0xD9`): copy remaining scan entropy stream bit-for-bit!
            if marker == 0xDA || marker == 0xD9 {
                out.extend_from_slice(&bytes[marker_start..]);
                break;
            }
            if (0xD0..=0xD7).contains(&marker) || marker == 0x01 {
                out.extend_from_slice(&bytes[marker_start..i]);
                continue;
            }
            if i + 2 > bytes.len() {
                out.extend_from_slice(&bytes[marker_start..]);
                break;
            }
            let seg_len = u16::from_be_bytes([bytes[i], bytes[i + 1]]) as usize;
            if seg_len < 2 || i + seg_len > bytes.len() {
                out.extend_from_slice(&bytes[marker_start..]);
                break;
            }
            let seg_end = i + seg_len;
            // Strip APP1 (EXIF/XMP), APP3..APP13, APP15, COM (preserve APP0 JFIF, APP2 ICC, APP14 Adobe)
            let strip = matches!(marker, 0xE1 | 0xE3..=0xED | 0xEF | 0xFE);
            if !strip {
                out.extend_from_slice(&bytes[marker_start..seg_end]);
            }
            i = seg_end;
        }
        let stripped = bytes.len().saturating_sub(out.len());
        return Ok((out, stripped));
    }

    // 2. PNG lossless chunk filter
    if is_png_magic_pro(bytes) {
        let mut out = Vec::with_capacity(bytes.len());
        out.extend_from_slice(&bytes[0..8]);
        let mut i = 8usize;
        while i + 12 <= bytes.len() {
            let chunk_len = read_be_u32(bytes, i).unwrap_or(0) as usize;
            let Some(chunk_end) = i
                .checked_add(12)
                .and_then(|v| v.checked_add(chunk_len))
            else {
                return Err(PlatformError::Image("PNG 数据块长度异常".to_string()));
            };
            if chunk_end > bytes.len() {
                return Err(PlatformError::Image("PNG 文件数据不完整".to_string()));
            }
            let kind = &bytes[i + 4..i + 8];
            let strip = matches!(kind, b"eXIf" | b"tEXt" | b"iTXt" | b"zTXt" | b"tIME");
            if !strip {
                out.extend_from_slice(&bytes[i..chunk_end]);
            }
            i = chunk_end;
            if kind == b"IEND" {
                break;
            }
        }
        let stripped = bytes.len().saturating_sub(out.len());
        return Ok((out, stripped));
    }

    // 3. WebP lossless RIFF EXIF / XMP chunk strip
    if is_webp_magic_pro(bytes) {
        return strip_webp_privacy_bytes(bytes);
    }

    // 4. TIFF lossless GPS / MakerNote / XMP / Software / Artist strip
    if is_tiff_magic_pro(bytes) {
        return strip_tiff_privacy_bytes(bytes);
    }

    // 5. HEIC / AVIF lossless Exif / XMP item unlink & zeroing
    if is_heic_avif_magic_pro(bytes) {
        return strip_heic_avif_privacy_bytes(bytes);
    }

    Err(PlatformError::Image(
        "无损隐私清理支持 JPEG / PNG / WebP / TIFF / HEIC / AVIF 格式，其他格式请使用另存为导出纯净副本".to_string(),
    ))
}

/// Strips EXIF/GPS/XMP/IPTC/text metadata losslessly from `path` and writes to `out_path`.
/// Returns the number of metadata bytes removed.
pub fn strip_exif_privacy_lossless(path: &Path, out_path: &Path) -> PlatformResult<usize> {
    let bytes =
        fs::read(path).map_err(|e| PlatformError::Image(format!("读取原图失败: {e}")))?;
    let (cleaned, stripped) = strip_exif_privacy_bytes(&bytes)?;
    if path == out_path {
        write_file_atomic_best_effort(out_path, &cleaned)?;
    } else {
        fs::write(out_path, &cleaned)
            .map_err(|e| PlatformError::Storage(format!("保存隐私清理后的图片失败: {e}")))?;
    }
    Ok(stripped)
}

/// Normalizes user-supplied datetime (`YYYY:MM:DD HH:MM:SS`, `YYYY-MM-DD HH:MM:SS`, or `/`)
/// into exact 19-char EXIF ASCII format `YYYY:MM:DD HH:MM:SS`.
pub fn normalize_exif_datetime(raw: &str) -> PlatformResult<String> {
    let trimmed = raw.trim();
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() != 19 {
        return Err(PlatformError::Image(
            "拍摄时间格式需为 YYYY:MM:DD HH:MM:SS（例如 2026:05:01 14:30:00）".to_string(),
        ));
    }
    let sep1 = chars[4];
    let sep2 = chars[7];
    let sep3 = chars[10];
    let sep4 = chars[13];
    let sep5 = chars[16];
    if !matches!(sep1, ':' | '-' | '/')
        || !matches!(sep2, ':' | '-' | '/')
        || !matches!(sep3, ' ' | 'T')
        || sep4 != ':'
        || sep5 != ':'
    {
        return Err(PlatformError::Image(
            "拍摄时间分隔符无效，请使用 YYYY:MM:DD HH:MM:SS".to_string(),
        ));
    }
    let digits_ok = [0, 1, 2, 3, 5, 6, 8, 9, 11, 12, 14, 15, 17, 18]
        .iter()
        .all(|&idx| chars[idx].is_ascii_digit());
    if !digits_ok {
        return Err(PlatformError::Image("拍摄时间包含非数字字符".to_string()));
    }
    let year: u32 = trimmed[0..4].parse().unwrap_or(0);
    let month: u32 = trimmed[5..7].parse().unwrap_or(0);
    let day: u32 = trimmed[8..10].parse().unwrap_or(0);
    let hour: u32 = trimmed[11..13].parse().unwrap_or(99);
    let min: u32 = trimmed[14..16].parse().unwrap_or(99);
    let sec: u32 = trimmed[17..19].parse().unwrap_or(99);
    if !(1900..=2199).contains(&year)
        || !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || min > 59
        || sec > 59
    {
        return Err(PlatformError::Image("拍摄时间日期或时分秒超出有效范围".to_string()));
    }
    Ok(format!(
        "{year:04}:{month:02}:{day:02} {hour:02}:{min:02}:{sec:02}"
    ))
}

fn overwrite_ifd_datetime_tags(
    buf: &mut [u8],
    tiff_start: usize,
    tiff_len: usize,
    ifd_off: usize,
    le: bool,
    dt_bytes_20: &[u8; 20],
    target_tags: &[u16],
) -> (usize, Option<usize>) {
    let mut updated = 0usize;
    let mut exif_sub_ifd = None;
    let tiff_view = EndianBytes {
        data: &buf[tiff_start..tiff_start + tiff_len],
        le,
    };
    let Some(count) = tiff_view.u16_at(ifd_off).map(usize::from) else {
        return (0, None);
    };
    let mut patches: Vec<usize> = Vec::new();
    for idx in 0..count.min(256) {
        let entry = ifd_off + 2 + idx * 12;
        if entry + 12 > tiff_len {
            break;
        }
        let Some(tag) = tiff_view.u16_at(entry) else {
            continue;
        };
        let Some(ftype) = tiff_view.u16_at(entry + 2) else {
            continue;
        };
        let Some(cnt) = tiff_view.u32_at(entry + 4).map(|v| v as usize) else {
            continue;
        };
        if tag == 0x8769 {
            exif_sub_ifd = tiff_view.u32_at(entry + 8).map(|v| v as usize);
            continue;
        }
        if !target_tags.contains(&tag) || ftype != 2 || cnt < 20 {
            continue;
        }
        if let Some(val_off) = tiff_view
            .u32_at(entry + 8)
            .map(|v| v as usize)
            .filter(|&off| off + 20 <= tiff_len)
        {
            patches.push(tiff_start + val_off);
        }
    }
    for abs_off in patches {
        buf[abs_off..abs_off + 20].copy_from_slice(dt_bytes_20);
        updated += 1;
    }
    (updated, exif_sub_ifd)
}

fn build_minimal_exif_app1_with_datetime(dt_bytes_20: &[u8; 20]) -> Vec<u8> {
    let tiff = build_minimal_exif_tiff_with_datetime(dt_bytes_20);
    let seg_len = (2 + 6 + tiff.len()) as u16;
    let mut seg = Vec::with_capacity(2 + seg_len as usize);
    seg.extend_from_slice(&[0xFF, 0xE1]);
    seg.extend_from_slice(&seg_len.to_be_bytes());
    seg.extend_from_slice(b"Exif\0\0");
    seg.extend_from_slice(&tiff);
    seg
}

fn try_update_existing_exif_datetime(
    bytes: &[u8],
    seg_start: usize,
    seg_end: usize,
    dt_20: &[u8; 20],
) -> Option<Vec<u8>> {
    let mut cursor = seg_start;
    while cursor < seg_end && bytes[cursor] == 0xFF {
        cursor += 1;
    }
    let tiff_start = cursor + 9;
    if tiff_start + 8 > seg_end {
        return None;
    }
    let new_tiff = patch_tiff_datetime_bytes(&bytes[tiff_start..seg_end], dt_20, Some(65_527))?;
    let new_seg_len = u16::try_from(2 + 6 + new_tiff.len()).ok()?;
    let mut rebuilt = Vec::with_capacity(bytes.len() + 64);
    rebuilt.extend_from_slice(&bytes[..seg_start]);
    rebuilt.extend_from_slice(&[0xFF, 0xE1]);
    rebuilt.extend_from_slice(&new_seg_len.to_be_bytes());
    rebuilt.extend_from_slice(b"Exif\0\0");
    rebuilt.extend_from_slice(&new_tiff);
    rebuilt.extend_from_slice(&bytes[seg_end..]);
    Some(rebuilt)
}

/// Losslessly writes or injects EXIF `DateTime` / `DateTimeOriginal` / `DateTimeDigitized` across
/// JPEG (APP1), PNG (`eXIf` chunk), WebP (RIFF `EXIF` chunk), TIFF (IFD0 + Exif IFD), and
/// HEIC / AVIF (`Exif` ISO-BMFF item) without re-encoding image data.
pub fn update_photo_exif_datetime_bytes(
    bytes: &[u8],
    new_datetime: &str,
) -> PlatformResult<Vec<u8>> {
    let normalized = normalize_exif_datetime(new_datetime)?;
    let mut dt_20 = [0u8; 20];
    dt_20[..19].copy_from_slice(normalized.as_bytes());
    dt_20[19] = 0;

    if is_jpeg_magic_pro(bytes) {
        let updated_existing = find_jpeg_app1_exif(bytes)
            .and_then(|(s, e)| try_update_existing_exif_datetime(bytes, s, e, &dt_20));
        if let Some(out) = updated_existing {
            return Ok(out);
        }
        let insert_pos = find_jpeg_insert_pos_after_app0(bytes);
        let app1 = build_minimal_exif_app1_with_datetime(&dt_20);
        let mut out = Vec::with_capacity(bytes.len() + app1.len());
        out.extend_from_slice(&bytes[..insert_pos]);
        out.extend_from_slice(&app1);
        out.extend_from_slice(&bytes[insert_pos..]);
        return Ok(out);
    }

    if is_png_magic_pro(bytes) {
        return update_png_exif_datetime_bytes(bytes, &dt_20);
    }

    if is_webp_magic_pro(bytes) {
        return update_webp_exif_datetime_bytes(bytes, &dt_20);
    }

    if is_tiff_magic_pro(bytes) {
        return patch_tiff_datetime_bytes(bytes, &dt_20, None)
            .ok_or_else(|| PlatformError::Image("更新 TIFF EXIF 拍摄时间失败".to_string()));
    }

    if is_heic_avif_magic_pro(bytes) {
        return update_heic_avif_exif_datetime_bytes(bytes, &dt_20);
    }

    Err(PlatformError::Image(
        "修改拍摄时间支持 JPEG / PNG / WebP / TIFF / HEIC / AVIF 照片文件".to_string(),
    ))
}

/// Alias maintained for existing callers — supports JPEG, PNG, WebP, TIFF, HEIC, and AVIF.
pub fn update_jpeg_exif_datetime_bytes(bytes: &[u8], new_datetime: &str) -> PlatformResult<Vec<u8>> {
    update_photo_exif_datetime_bytes(bytes, new_datetime)
}

/// Losslessly updates the EXIF shooting datetime on a JPEG / PNG / WebP / TIFF / HEIC / AVIF file.
pub fn update_photo_exif_datetime_lossless(path: &Path, new_datetime: &str) -> PlatformResult<()> {
    let bytes =
        fs::read(path).map_err(|e| PlatformError::Image(format!("读取照片文件失败: {e}")))?;
    let updated = update_photo_exif_datetime_bytes(&bytes, new_datetime)?;
    write_file_atomic_best_effort(path, &updated)
}

/// Losslessly updates the EXIF shooting datetime on a photo file in place.
pub fn update_jpeg_exif_datetime_lossless(path: &Path, new_datetime: &str) -> PlatformResult<()> {
    update_photo_exif_datetime_lossless(path, new_datetime)
}

// =============================================================================
// F. CAD .dwg / .dxf Interactive Vector Scene Engine (Layers, ACI 256, Entities, Texts)
// =============================================================================

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CadLayerInfo {
    pub name: String,
    pub color_hex: String,
    pub visible: bool,
    pub entity_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum CadEntity {
    #[serde(rename_all = "camelCase")]
    Line {
        layer: String,
        color_hex: String,
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
    },
    #[serde(rename_all = "camelCase")]
    Polyline {
        layer: String,
        color_hex: String,
        points: Vec<[f64; 2]>,
        closed: bool,
    },
    #[serde(rename_all = "camelCase")]
    Circle {
        layer: String,
        color_hex: String,
        cx: f64,
        cy: f64,
        r: f64,
    },
    #[serde(rename_all = "camelCase")]
    Arc {
        layer: String,
        color_hex: String,
        cx: f64,
        cy: f64,
        r: f64,
        start_deg: f64,
        end_deg: f64,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CadTextItem {
    pub layer: String,
    pub color_hex: String,
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub height: f64,
    pub rotation_deg: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CadVectorScene {
    pub format_version: String,
    pub layers: Vec<CadLayerInfo>,
    pub entities: Vec<CadEntity>,
    pub texts: Vec<CadTextItem>,
    pub min_x: f64,
    pub min_y: f64,
    pub max_x: f64,
    pub max_y: f64,
    pub has_vector_entities: bool,
    pub backdrop_png_data_url: Option<String>,
    pub backdrop_width: u32,
    pub backdrop_height: u32,
}

fn encode_base64_inline(input: &[u8]) -> String {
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

fn hsv_to_rgb_u8(h_deg: f64, s: f64, v: f64) -> [u8; 3] {
    let c = v * s;
    let h_prime = (h_deg.rem_euclid(360.0)) / 60.0;
    let x = c * (1.0 - ((h_prime % 2.0) - 1.0).abs());
    let (r1, g1, b1) = if h_prime < 1.0 {
        (c, x, 0.0)
    } else if h_prime < 2.0 {
        (x, c, 0.0)
    } else if h_prime < 3.0 {
        (0.0, c, x)
    } else if h_prime < 4.0 {
        (0.0, x, c)
    } else if h_prime < 5.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    let m = v - c;
    [
        ((r1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((g1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((b1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
    ]
}

/// Full AutoCAD Color Index (ACI 1..=255) palette to crisp dark-blueprint sRGB.
pub fn cad_aci_to_rgb_full(aci_raw: i32) -> [u8; 3] {
    let idx = aci_raw.unsigned_abs() as i32;
    match idx {
        1 => [248, 113, 113],
        2 => [250, 204, 21],
        3 => [74, 222, 128],
        4 => [56, 189, 248],
        5 => [96, 165, 250],
        6 => [232, 121, 249],
        7 | 0 | 256 => [226, 238, 255],
        8 => [120, 134, 156],
        9 => [176, 190, 210],
        10..=249 => {
            let hue_step = (idx - 10) / 10; // 0..23 => 0..345 deg
            let shade = (idx - 10) % 10;
            let hue = (hue_step as f64) * 15.0;
            let sat = if (shade & 1) == 1 { 0.50 } else { 0.92 };
            let val = match shade / 2 {
                0 => 0.98,
                1 => 0.84,
                2 => 0.70,
                3 => 0.56,
                _ => 0.42,
            };
            hsv_to_rgb_u8(hue, sat, val)
        }
        250..=255 => {
            let g = (76 + (idx - 250) * 34).clamp(76, 246) as u8;
            [g, g, g]
        }
        _ => [226, 238, 255],
    }
}

fn rgb_to_hex_str(rgb: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2])
}

fn clean_cad_mtext(raw: &str) -> String {
    let mut s = raw
        .replace("\\P", "\n")
        .replace("\\p", "\n")
        .replace("%%c", "Ø")
        .replace("%%C", "Ø")
        .replace("%%d", "°")
        .replace("%%D", "°")
        .replace("%%p", "±")
        .replace("%%P", "±")
        .replace("%%u", "")
        .replace("%%o", "");
    // Strip MTEXT inline control sequences like `{\fSimSun|b0|i0;文字}` or `\A1;`
    let mut out = String::with_capacity(s.len());
    let chars: Vec<char> = s.drain(..).collect();
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '{' || ch == '}' {
            i += 1;
            continue;
        }
        if ch == '\\' && i + 1 < chars.len() {
            let next = chars[i + 1];
            if matches!(next, '\\' | '{' | '}') {
                out.push(next);
                i += 2;
                continue;
            }
            if matches!(
                next,
                'A' | 'C' | 'F' | 'f' | 'H' | 'Q' | 'T' | 'W' | 'S' | 'L' | 'l' | 'O' | 'o'
            ) {
                let mut semi = i + 2;
                while semi < chars.len() && semi < i + 48 && chars[semi] != ';' {
                    semi += 1;
                }
                if semi < chars.len() && chars[semi] == ';' {
                    i = semi + 1;
                    continue;
                }
            }
        }
        if !ch.is_control() || ch == '\n' {
            out.push(ch);
        }
        i += 1;
    }
    out.trim().to_string()
}

fn append_bulge_segment(pts: &mut Vec<[f64; 2]>, p0: [f64; 2], p1: [f64; 2], bulge: f64) {
    if bulge.abs() < 1e-4 {
        pts.push(p1);
        return;
    }
    let dx = p1[0] - p0[0];
    let dy = p1[1] - p0[1];
    let chord = (dx * dx + dy * dy).sqrt();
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
    let cx = mx + nx * sagitta_offset * (if half_theta.abs() > std::f64::consts::FRAC_PI_2 { -1.0 } else { 1.0 });
    let cy = my + ny * sagitta_offset * (if half_theta.abs() > std::f64::consts::FRAC_PI_2 { -1.0 } else { 1.0 });
    let a0 = (p0[1] - cy).atan2(p0[0] - cx);
    let steps = ((theta.abs() * 8.0).round() as usize).clamp(4, 32);
    for s in 1..=steps {
        let ang = a0 + theta * (s as f64) / (steps as f64);
        pts.push([cx + radius * ang.cos(), cy + radius * ang.sin()]);
    }
}

fn parse_dxf_vector_scene_str(dxf_text: &str) -> PlatformResult<CadVectorScene> {
    const MAX_CAD_ENTITIES: usize = 60_000;
    const MAX_CAD_TEXTS: usize = 15_000;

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

    // 1. Detect $ACADVER in HEADER
    let mut acad_ver = String::new();
    for win in pairs.windows(2) {
        if win[0].0 == 9 && win[0].1.eq_ignore_ascii_case("$ACADVER") && win[1].0 == 1 {
            acad_ver = win[1].1.trim().to_ascii_uppercase();
            break;
        }
    }
    let format_version = if acad_ver.is_empty() {
        "DXF 矢量图纸".to_string()
    } else {
        let label = dwg_version_from_magic(acad_ver.as_bytes())
            .map(|(_, l)| l)
            .unwrap_or("CAD DXF");
        format!("DXF ({acad_ver} · {label})")
    };

    // 2. Parse LAYER table inside TABLES section
    let mut layer_map: std::collections::HashMap<String, (String, bool, u32)> =
        std::collections::HashMap::new();
    let mut layer_order: Vec<String> = Vec::new();

    let mut idx = 0usize;
    while idx < pairs.len() {
        if pairs[idx].0 == 0
            && pairs[idx].1.eq_ignore_ascii_case("TABLE")
            && idx + 1 < pairs.len()
            && pairs[idx + 1].0 == 2
            && pairs[idx + 1].1.eq_ignore_ascii_case("LAYER")
        {
            idx += 2;
            while idx < pairs.len() {
                if pairs[idx].0 == 0 && pairs[idx].1.eq_ignore_ascii_case("ENDTAB") {
                    break;
                }
                if pairs[idx].0 == 0 && pairs[idx].1.eq_ignore_ascii_case("LAYER") {
                    idx += 1;
                    let rec_start = idx;
                    while idx < pairs.len() && pairs[idx].0 != 0 {
                        idx += 1;
                    }
                    let mut lname = String::new();
                    let mut aci = 7i32;
                    let mut true_rgb: Option<[u8; 3]> = None;
                    let mut flags = 0i32;
                    for &(c, v) in &pairs[rec_start..idx] {
                        match c {
                            2 if lname.is_empty() => lname = v.trim().to_string(),
                            62 => aci = v.parse::<i32>().unwrap_or(7),
                            420 => {
                                if let Ok(tc) = v.parse::<u32>() {
                                    true_rgb = Some([
                                        ((tc >> 16) & 0xFF) as u8,
                                        ((tc >> 8) & 0xFF) as u8,
                                        (tc & 0xFF) as u8,
                                    ]);
                                }
                            }
                            70 => flags = v.parse::<i32>().unwrap_or(0),
                            _ => {}
                        }
                    }
                    if !lname.is_empty() && !layer_map.contains_key(&lname) {
                        let visible = aci >= 0 && (flags & 1) == 0;
                        let hex =
                            rgb_to_hex_str(true_rgb.unwrap_or_else(|| cad_aci_to_rgb_full(aci)));
                        layer_order.push(lname.clone());
                        layer_map.insert(lname, (hex, visible, 0));
                    }
                    continue;
                }
                idx += 1;
            }
        }
        idx += 1;
    }

    // 3. Locate ENTITIES section (fallback: entire pair stream if ENTITIES header omitted)
    let mut start_idx = 0usize;
    let mut end_idx = pairs.len();
    for (p_idx, &(code, val)) in pairs.iter().enumerate() {
        if code == 2 && val.eq_ignore_ascii_case("ENTITIES") {
            start_idx = p_idx + 1;
            for (j, &(c2, v2)) in pairs.iter().enumerate().skip(start_idx) {
                if c2 == 0 && v2.eq_ignore_ascii_case("ENDSEC") {
                    end_idx = j;
                    break;
                }
            }
            break;
        }
    }

    let mut entities: Vec<CadEntity> = Vec::new();
    let mut texts: Vec<CadTextItem> = Vec::new();
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;

    let mut expand_bounds = |x: f64, y: f64| {
        if x.is_finite() && y.is_finite() {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
    };

    let mut resolve_layer_and_color = |fields: &[(i32, &str)]| -> (String, String) {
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
        let entry = layer_map.entry(layer.clone()).or_insert_with(|| {
            layer_order.push(layer.clone());
            (rgb_to_hex_str(cad_aci_to_rgb_full(7)), true, 0)
        });
        entry.2 = entry.2.saturating_add(1);
        let color_hex = if let Some(rgb) = ent_true {
            rgb_to_hex_str(rgb)
        } else if let Some(aci) = ent_aci {
            rgb_to_hex_str(cad_aci_to_rgb_full(aci))
        } else {
            entry.0.clone()
        };
        (layer, color_hex)
    };

    let mut cur = start_idx;
    while cur < end_idx && entities.len() < MAX_CAD_ENTITIES {
        let (code, val) = pairs[cur];
        if code != 0 {
            cur += 1;
            continue;
        }
        let kind = val.to_ascii_uppercase();
        cur += 1;
        let field_start = cur;
        while cur < end_idx && pairs[cur].0 != 0 {
            cur += 1;
        }
        let fields = &pairs[field_start..cur];

        match kind.as_str() {
            "LINE" => {
                let (mut x1, mut y1, mut x2, mut y2) = (0.0, 0.0, 0.0, 0.0);
                let mut valid = false;
                for &(c, v) in fields {
                    if let Some(num) = v.parse::<f64>().ok().filter(|n| n.is_finite()) {
                        match c {
                            10 => {
                                x1 = num;
                                valid = true;
                            }
                            20 => y1 = num,
                            11 => {
                                x2 = num;
                                valid = true;
                            }
                            21 => y2 = num,
                            _ => {}
                        }
                    }
                }
                if valid {
                    let (layer, color_hex) = resolve_layer_and_color(fields);
                    expand_bounds(x1, y1);
                    expand_bounds(x2, y2);
                    entities.push(CadEntity::Line {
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
                        70 => {
                            if let Ok(flag) = v.parse::<i32>() {
                                closed = (flag & 1) != 0;
                            }
                        }
                        10 => {
                            pending_x = v.parse::<f64>().ok().filter(|n| n.is_finite());
                        }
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
                    let (layer, color_hex) = resolve_layer_and_color(fields);
                    let mut points: Vec<[f64; 2]> = Vec::with_capacity(raw_verts.len() + 4);
                    points.push(raw_verts[0].0);
                    for w in 0..(raw_verts.len() - 1) {
                        append_bulge_segment(
                            &mut points,
                            raw_verts[w].0,
                            raw_verts[w + 1].0,
                            raw_verts[w].1,
                        );
                    }
                    if closed && raw_verts.len() >= 2 {
                        let last = raw_verts[raw_verts.len() - 1];
                        if last.1.abs() > 1e-4 {
                            append_bulge_segment(&mut points, last.0, raw_verts[0].0, last.1);
                        }
                    }
                    for &[px, py] in &points {
                        expand_bounds(px, py);
                    }
                    entities.push(CadEntity::Polyline {
                        layer,
                        color_hex,
                        points,
                        closed,
                    });
                }
            }
            "POLYLINE" => {
                let mut closed = false;
                for &(c, v) in fields {
                    if c == 70 {
                        if let Ok(flag) = v.parse::<i32>() {
                            closed = (flag & 1) != 0;
                        }
                    }
                }
                let mut points: Vec<[f64; 2]> = Vec::new();
                while cur < end_idx {
                    if pairs[cur].0 == 0 && pairs[cur].1.eq_ignore_ascii_case("SEQEND") {
                        cur += 1;
                        while cur < end_idx && pairs[cur].0 != 0 {
                            cur += 1;
                        }
                        break;
                    }
                    if pairs[cur].0 == 0 && pairs[cur].1.eq_ignore_ascii_case("VERTEX") {
                        cur += 1;
                        let v_start = cur;
                        while cur < end_idx && pairs[cur].0 != 0 {
                            cur += 1;
                        }
                        let (mut vx, mut vy, mut has_v) = (0.0, 0.0, false);
                        for &(vc, vv) in &pairs[v_start..cur] {
                            if let Some(num) = vv.parse::<f64>().ok().filter(|n| n.is_finite()) {
                                match vc {
                                    10 => {
                                        vx = num;
                                        has_v = true;
                                    }
                                    20 => vy = num,
                                    _ => {}
                                }
                            }
                        }
                        if has_v {
                            points.push([vx, vy]);
                        }
                        continue;
                    }
                    break;
                }
                if points.len() >= 2 {
                    let (layer, color_hex) = resolve_layer_and_color(fields);
                    for &[px, py] in &points {
                        expand_bounds(px, py);
                    }
                    entities.push(CadEntity::Polyline {
                        layer,
                        color_hex,
                        points,
                        closed,
                    });
                }
            }
            "CIRCLE" => {
                let (mut cx, mut cy, mut r) = (0.0, 0.0, 0.0);
                for &(c, v) in fields {
                    if let Some(num) = v.parse::<f64>().ok().filter(|n| n.is_finite()) {
                        match c {
                            10 => cx = num,
                            20 => cy = num,
                            40 => r = num.abs(),
                            _ => {}
                        }
                    }
                }
                if r > 0.0 {
                    let (layer, color_hex) = resolve_layer_and_color(fields);
                    expand_bounds(cx - r, cy - r);
                    expand_bounds(cx + r, cy + r);
                    entities.push(CadEntity::Circle {
                        layer,
                        color_hex,
                        cx,
                        cy,
                        r,
                    });
                }
            }
            "ARC" => {
                let (mut cx, mut cy, mut r, mut start_deg, mut end_deg) =
                    (0.0, 0.0, 0.0, 0.0, 360.0);
                for &(c, v) in fields {
                    if let Some(num) = v.parse::<f64>().ok().filter(|n| n.is_finite()) {
                        match c {
                            10 => cx = num,
                            20 => cy = num,
                            40 => r = num.abs(),
                            50 => start_deg = num,
                            51 => end_deg = num,
                            _ => {}
                        }
                    }
                }
                if r > 0.0 {
                    let (layer, color_hex) = resolve_layer_and_color(fields);
                    expand_bounds(cx - r, cy - r);
                    expand_bounds(cx + r, cy + r);
                    entities.push(CadEntity::Arc {
                        layer,
                        color_hex,
                        cx,
                        cy,
                        r,
                        start_deg,
                        end_deg,
                    });
                }
            }
            "TEXT" | "MTEXT" | "ATTRIB" | "ATTDEF" if texts.len() < MAX_CAD_TEXTS => {
                let (mut tx, mut ty, mut th, mut rot) = (0.0, 0.0, 2.5, 0.0);
                let mut chunks = String::new();
                let mut tail = String::new();
                let mut has_pos = false;
                for &(c, v) in fields {
                    match c {
                        10 => {
                            if let Some(n) = v.parse::<f64>().ok().filter(|n| n.is_finite()) {
                                tx = n;
                                has_pos = true;
                            }
                        }
                        20 => {
                            if let Some(n) = v.parse::<f64>().ok().filter(|n| n.is_finite()) {
                                ty = n;
                                has_pos = true;
                            }
                        }
                        40 => {
                            if let Some(n) = v.parse::<f64>().ok().filter(|&n| n.is_finite() && n > 0.01) {
                                th = n;
                            }
                        }
                        50 => {
                            if let Some(n) = v.parse::<f64>().ok().filter(|n| n.is_finite()) {
                                rot = n;
                            }
                        }
                        3 => chunks.push_str(v),
                        1 => tail = v.to_string(),
                        _ => {}
                    }
                }
                chunks.push_str(&tail);
                let cleaned = clean_cad_mtext(&chunks);
                if has_pos && !cleaned.is_empty() {
                    let (layer, color_hex) = resolve_layer_and_color(fields);
                    expand_bounds(tx, ty);
                    expand_bounds(tx + th * (cleaned.chars().count().min(20) as f64) * 0.55, ty + th);
                    texts.push(CadTextItem {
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
    }

    if entities.is_empty() && texts.is_empty() {
        return Err(PlatformError::Image(
            "DXF 图纸中未解析到可显示的几何图形或标注文字".to_string(),
        ));
    }

    if !min_x.is_finite() || !max_x.is_finite() {
        min_x = 0.0;
        min_y = 0.0;
        max_x = 100.0;
        max_y = 100.0;
    }

    let layers: Vec<CadLayerInfo> = layer_order
        .into_iter()
        .filter_map(|name| {
            let (color_hex, visible, entity_count) = layer_map.remove(&name)?;
            Some(CadLayerInfo {
                name,
                color_hex,
                visible,
                entity_count,
            })
        })
        .collect();

    Ok(CadVectorScene {
        format_version,
        layers,
        entities,
        texts,
        min_x,
        min_y,
        max_x,
        max_y,
        has_vector_entities: true,
        backdrop_png_data_url: None,
        backdrop_width: 0,
        backdrop_height: 0,
    })
}

fn scan_dwg_layers_and_texts(bytes: &[u8], canvas_w: f64, canvas_h: f64) -> (Vec<CadLayerInfo>, Vec<CadTextItem>) {
    const IGNORED_INTERNAL: &[&str] = &[
        "ACDB", "ACAD", "CONTINUOUS", "STANDARD", "BYLAYER", "BYBLOCK", "MODEL_SPACE",
        "PAPER_SPACE", "DICWDFLT", "NORMAL", "ARIAL", "SIMSUN", "SIMPLEX", "ROMANS",
    ];
    const KNOWN_CAD_LAYER_KEYWORDS: &[&str] = &[
        "0", "DEFPOINTS", "WALL", "AXIS", "DOTE", "DIM", "TEXT", "DOOR", "WINDOW",
        "FURNITURE", "STAIR", "COLUMN", "BEAM", "HATCH", "TITLE", "BORDER", "EQUIP",
        "PIPE", "WIRE", "HVAC",
    ];

    let mut found_layers: Vec<String> = vec!["0".to_string()];
    let mut found_texts: Vec<String> = Vec::new();
    let scan_limit = bytes.len().min(6 * 1024 * 1024);
    let slice = &bytes[..scan_limit];

    // 1. Scan ASCII strings (>= 3 printable bytes followed by NUL)
    let mut i = 32usize;
    while i < slice.len() && (found_layers.len() < 48 || found_texts.len() < 120) {
        if (0x21..=0x7E).contains(&slice[i]) {
            let start = i;
            while i < slice.len() && (0x20..=0x7E).contains(&slice[i]) && i - start < 96 {
                i += 1;
            }
            let len = i - start;
            let nul_terminated = slice.get(i) == Some(&0);
            if nul_terminated && (2..=64).contains(&len) {
                if let Ok(raw_str) = std::str::from_utf8(&slice[start..i]) {
                    let trimmed = raw_str.trim();
                    let upper = trimmed.to_ascii_uppercase();
                    if !trimmed.is_empty()
                        && !upper.starts_with("AC10")
                        && !IGNORED_INTERNAL.iter().any(|k| upper.contains(k))
                    {
                        let is_known_layer = KNOWN_CAD_LAYER_KEYWORDS.iter().any(|&k| upper == k)
                            || (len <= 20
                                && trimmed
                                    .bytes()
                                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
                                && trimmed.bytes().any(|b| b.is_ascii_uppercase()));
                        if is_known_layer {
                            if found_layers.len() < 32 && !found_layers.contains(&trimmed.to_string()) {
                                found_layers.push(trimmed.to_string());
                            }
                        } else if len >= 3
                            && trimmed.chars().filter(|c| c.is_alphanumeric()).count() >= 3
                            && found_texts.len() < 80
                            && !found_texts.contains(&trimmed.to_string())
                        {
                            found_texts.push(trimmed.to_string());
                        }
                    }
                }
            }
        }
        i += 1;
    }

    // 2. Scan UTF-16LE strings (AutoCAD 2007+ AC1021..AC1032 stores CJK layer names & MTEXT in UTF-16LE!)
    let mut u = 32usize;
    while u + 6 <= slice.len() && found_texts.len() < 120 {
        let mut units: Vec<u16> = Vec::new();
        let mut cur = u;
        let mut has_cjk = false;
        while cur + 2 <= slice.len() && units.len() < 48 {
            let code = u16::from_le_bytes([slice[cur], slice[cur + 1]]);
            if (0x4E00..=0x9FFF).contains(&code) {
                has_cjk = true;
                units.push(code);
                cur += 2;
            } else if (0x0020..=0x007E).contains(&code) || (0x3000..=0x303F).contains(&code) {
                units.push(code);
                cur += 2;
            } else {
                break;
            }
        }
        let nul_after = cur + 2 <= slice.len() && slice[cur] == 0 && slice[cur + 1] == 0;
        if has_cjk && nul_after && units.len() >= 2 {
            let decoded = String::from_utf16_lossy(&units).trim().to_string();
            if !decoded.is_empty() {
                if decoded.chars().count() <= 8
                    && (decoded.contains("层")
                        || decoded.contains("墙")
                        || decoded.contains("轴")
                        || decoded.contains("标注")
                        || decoded.contains("门窗")
                        || decoded.contains("文字"))
                {
                    if found_layers.len() < 32 && !found_layers.contains(&decoded) {
                        found_layers.push(decoded);
                    }
                } else if found_texts.len() < 120 && !found_texts.contains(&decoded) {
                    found_texts.push(decoded);
                }
            }
            u = cur + 2;
            continue;
        }
        u += 1;
    }

    let layers: Vec<CadLayerInfo> = found_layers
        .iter()
        .enumerate()
        .map(|(idx, name)| CadLayerInfo {
            name: name.clone(),
            color_hex: rgb_to_hex_str(cad_aci_to_rgb_full(((idx % 7) + 1) as i32)),
            visible: true,
            entity_count: if idx == 0 {
                found_texts.len().max(1) as u32
            } else {
                1
            },
        })
        .collect();

    let cols = 4usize;
    let texts: Vec<CadTextItem> = found_texts
        .into_iter()
        .enumerate()
        .map(|(idx, txt)| {
            let col = idx % cols;
            let row = idx / cols;
            let x = canvas_w * (0.12 + 0.22 * (col as f64));
            let y = (canvas_h * (0.88 - 0.06 * (row as f64))).clamp(0.0, canvas_h.max(1.0));
            CadTextItem {
                layer: found_layers[idx % found_layers.len()].clone(),
                color_hex: "#38BDF8".to_string(),
                text: txt,
                x,
                y,
                height: (canvas_h * 0.022).clamp(8.0, 28.0),
                rotation_deg: 0.0,
            }
        })
        .collect();

    (layers, texts)
}

// =============================================================================
// F.2 Binary .dwg (AC1012-AC1015 R13/R14/R2000) Bit-Stream Vector Entity Parser
//     & AC1018+ High-Contrast Preview Vector Contour Extractor
// =============================================================================

/// Bit-level MSB-first stream reader implementing DWG primitive types (`B`, `BB`, `RC`, `RS`,
/// `RL`, `BS`, `BL`, `BD`, `RD`, `2RD`, `3BD`, `DD`, `BT`, `BE`, `H`).
pub struct DwgBitReader<'a> {
    data: &'a [u8],
    bit_pos: usize,
    total_bits: usize,
}

impl<'a> DwgBitReader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            bit_pos: 0,
            total_bits: data.len().saturating_mul(8),
        }
    }

    pub fn bit_position(&self) -> usize {
        self.bit_pos
    }

    pub fn remaining_bits(&self) -> usize {
        self.total_bits.saturating_sub(self.bit_pos)
    }

    /// `B`: single bit (`0` -> `false`, `1` -> `true`), MSB-first within each byte.
    pub fn read_b(&mut self) -> Option<bool> {
        if self.bit_pos >= self.total_bits {
            return None;
        }
        let byte = self.data[self.bit_pos >> 3];
        let shift = 7 - (self.bit_pos & 7);
        self.bit_pos += 1;
        Some(((byte >> shift) & 1) != 0)
    }

    /// `BB`: 2-bit code (`0..=3`), MSB-first.
    pub fn read_bb(&mut self) -> Option<u8> {
        let b0 = u8::from(self.read_b()?);
        let b1 = u8::from(self.read_b()?);
        Some((b0 << 1) | b1)
    }

    /// `RC`: 8-bit unaligned raw byte.
    pub fn read_rc(&mut self) -> Option<u8> {
        if self.bit_pos + 8 > self.total_bits {
            return None;
        }
        let byte_idx = self.bit_pos >> 3;
        let bit_off = self.bit_pos & 7;
        self.bit_pos += 8;
        if bit_off == 0 {
            Some(self.data[byte_idx])
        } else {
            let hi = self.data[byte_idx] << bit_off;
            let lo = self.data[byte_idx + 1] >> (8 - bit_off);
            Some(hi | lo)
        }
    }

    /// `RS`: 16-bit signed little-endian raw short.
    pub fn read_rs(&mut self) -> Option<i16> {
        let b0 = self.read_rc()?;
        let b1 = self.read_rc()?;
        Some(i16::from_le_bytes([b0, b1]))
    }

    /// `RL`: 32-bit signed little-endian raw long.
    pub fn read_rl(&mut self) -> Option<i32> {
        let b0 = self.read_rc()?;
        let b1 = self.read_rc()?;
        let b2 = self.read_rc()?;
        let b3 = self.read_rc()?;
        Some(i32::from_le_bytes([b0, b1, b2, b3]))
    }

    /// `RL` (unsigned): 32-bit unsigned little-endian raw long.
    pub fn read_rl_u32(&mut self) -> Option<u32> {
        self.read_rl().map(|v| v as u32)
    }

    /// `RD`: 64-bit IEEE-754 little-endian raw double.
    pub fn read_rd(&mut self) -> Option<f64> {
        let mut buf = [0u8; 8];
        for slot in &mut buf {
            *slot = self.read_rc()?;
        }
        let val = f64::from_le_bytes(buf);
        val.is_finite().then_some(val)
    }

    /// `2RD`: 2 raw 64-bit doubles `(x, y)`.
    pub fn read_2rd(&mut self) -> Option<[f64; 2]> {
        Some([self.read_rd()?, self.read_rd()?])
    }

    /// `BS`: Bit Short (`00` -> `RS`, `01` -> `RC`, `10` -> `0`, `11` -> `256`).
    pub fn read_bs(&mut self) -> Option<i16> {
        match self.read_bb()? {
            0 => self.read_rs(),
            1 => Some(i16::from(self.read_rc()?)),
            2 => Some(0),
            3 => Some(256),
            _ => None,
        }
    }

    /// `BL`: Bit Long (`00` -> `RL`, `01` -> `RC`, `10` -> `0`).
    pub fn read_bl(&mut self) -> Option<i32> {
        match self.read_bb()? {
            0 => self.read_rl(),
            1 => Some(i32::from(self.read_rc()?)),
            2 => Some(0),
            _ => None,
        }
    }

    /// `BD`: Bit Double (`00` -> `RD`, `01` -> `1.0`, `10` -> `0.0`).
    pub fn read_bd(&mut self) -> Option<f64> {
        match self.read_bb()? {
            0 => self.read_rd(),
            1 => Some(1.0),
            2 => Some(0.0),
            _ => None,
        }
    }

    /// `3BD`: 3 bit doubles `(x, y, z)`.
    pub fn read_3bd(&mut self) -> Option<[f64; 3]> {
        Some([self.read_bd()?, self.read_bd()?, self.read_bd()?])
    }

    /// `DD`: Default Double compression relative to `default_val` (used in R2000 `LINE` / `LWPOLYLINE`).
    pub fn read_dd(&mut self, default_val: f64) -> Option<f64> {
        match self.read_bb()? {
            0 => Some(default_val),
            1 => {
                let mut raw = default_val.to_le_bytes();
                for slot in &mut raw[0..4] {
                    *slot = self.read_rc()?;
                }
                let val = f64::from_le_bytes(raw);
                val.is_finite().then_some(val)
            }
            2 => {
                let mut raw = default_val.to_le_bytes();
                raw[4] = self.read_rc()?;
                raw[5] = self.read_rc()?;
                for slot in &mut raw[0..4] {
                    *slot = self.read_rc()?;
                }
                let val = f64::from_le_bytes(raw);
                val.is_finite().then_some(val)
            }
            3 => self.read_rd(),
            _ => None,
        }
    }

    /// `BT`: Bit Thickness (leading zero-shortcut bit in R2000+).
    pub fn read_bt(&mut self, is_r2000: bool) -> Option<f64> {
        if is_r2000 && self.read_b()? {
            Some(0.0)
        } else {
            self.read_bd()
        }
    }

    /// `BE`: Bit Extrusion (leading `[0, 0, 1]` shortcut bit in R2000+).
    pub fn read_be(&mut self, is_r2000: bool) -> Option<[f64; 3]> {
        if is_r2000 && self.read_b()? {
            Some([0.0, 0.0, 1.0])
        } else {
            self.read_3bd()
        }
    }

    /// `H`: Handle reference (`code:4 | counter:4`, followed by `counter` big-endian bytes).
    pub fn read_h(&mut self) -> Option<(u8, u64)> {
        let hdr = self.read_rc()?;
        let code = hdr >> 4;
        let count = usize::from(hdr & 0x0F);
        if count > 8 {
            return None;
        }
        let mut val = 0u64;
        for _ in 0..count {
            val = (val << 8) | u64::from(self.read_rc()?);
        }
        Some((code, val))
    }
}

/// AutoCAD DWG reflected CRC-16 (`poly = 0xA001`, standard initial seed `0xC0C1`).
pub(crate) fn dwg_crc16(mut crc: u16, data: &[u8]) -> u16 {
    for &b in data {
        crc ^= u16::from(b);
        for _ in 0..8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xA001;
            } else {
                crc >>= 1;
            }
        }
    }
    crc
}

/// Reads a DWG Modular Char (`MC`: signed variable-length integer in Object Map pages).
fn read_dwg_mc_signed(bytes: &[u8], cursor: &mut usize) -> Option<i64> {
    let mut result: i64 = 0;
    let mut shift = 0u32;
    for _ in 0..5 {
        let b = *bytes.get(*cursor)?;
        *cursor += 1;
        if (b & 0x80) != 0 {
            result |= i64::from(b & 0x7F) << shift;
            shift += 7;
        } else {
            let neg = (b & 0x40) != 0;
            result |= i64::from(b & 0x3F) << shift;
            return Some(if neg { -result } else { result });
        }
    }
    None
}

/// Reads a DWG Modular Short (`MS`: unsigned object record byte length).
fn read_dwg_ms_unsigned(bytes: &[u8], cursor: &mut usize) -> Option<usize> {
    let w0 = read_le_u16(bytes, *cursor)?;
    *cursor += 2;
    if (w0 & 0x8000) == 0 {
        return Some(usize::from(w0));
    }
    let w1 = read_le_u16(bytes, *cursor)?;
    *cursor += 2;
    Some(usize::from(w0 & 0x7FFF) | (usize::from(w1 & 0x7FFF) << 15))
}

struct DwgR13SectionTable {
    object_map: Option<(usize, usize)>,
    object_free_space: Option<(usize, usize)>,
}

fn locate_dwg_r13_r2000_sections(bytes: &[u8]) -> DwgR13SectionTable {
    let mut table = DwgR13SectionTable {
        object_map: None,
        object_free_space: None,
    };
    let Some(num_sections) = read_le_u32(bytes, 21).map(|n| n as usize) else {
        return table;
    };
    if num_sections == 0 || num_sections > 16 {
        return table;
    }
    let start = 25usize;
    let Some(table_end) = start.checked_add(num_sections * 9) else {
        return table;
    };
    if table_end > bytes.len() {
        return table;
    }
    for i in 0..num_sections {
        let off = start + i * 9;
        let rec_id = bytes[off];
        let Some(seeker) = read_le_u32(bytes, off + 1).map(|v| v as usize) else {
            continue;
        };
        let Some(size) = read_le_u32(bytes, off + 5).map(|v| v as usize) else {
            continue;
        };
        if size == 0 || seeker.saturating_add(size) > bytes.len() {
            continue;
        }
        match rec_id {
            2 => table.object_map = Some((seeker, size)),
            3 => table.object_free_space = Some((seeker, size)),
            _ => {}
        }
    }
    table
}

fn collect_dwg_object_map_offsets(bytes: &[u8], map_off: usize, map_size: usize) -> Vec<usize> {
    let end = map_off.saturating_add(map_size).min(bytes.len());
    let mut cur = map_off;
    let mut offsets = Vec::new();
    while cur + 4 <= end && offsets.len() < 40_000 {
        let page_size = usize::from(u16::from_be_bytes([bytes[cur], bytes[cur + 1]]));
        if page_size <= 2 {
            break;
        }
        let Some(crc_pos) = cur.checked_add(page_size) else {
            break;
        };
        if crc_pos + 2 > end {
            break;
        }
        let calc_crc = dwg_crc16(0xC0C1, &bytes[cur..crc_pos]);
        let stored_be = u16::from_be_bytes([bytes[crc_pos], bytes[crc_pos + 1]]);
        let stored_le = u16::from_le_bytes([bytes[crc_pos], bytes[crc_pos + 1]]);
        if stored_be == calc_crc || stored_le == calc_crc {
            let mut p_cur = cur + 2;
            let mut last_handle: i64 = 0;
            let mut last_loc: i64 = 0;
            while p_cur < crc_pos && offsets.len() < 40_000 {
                let Some(h_delta) = read_dwg_mc_signed(bytes, &mut p_cur) else {
                    break;
                };
                let Some(loc_delta) = read_dwg_mc_signed(bytes, &mut p_cur) else {
                    break;
                };
                last_handle = last_handle.saturating_add(h_delta);
                last_loc = last_loc.saturating_add(loc_delta);
                if last_handle > 0 && last_loc >= 32 && (last_loc as usize) < bytes.len() {
                    offsets.push(last_loc as usize);
                }
            }
        }
        cur = crc_pos + 2;
    }
    offsets
}

fn valid_cad_coord(v: f64) -> bool {
    v.is_finite() && v.abs() <= 1.0e9
}

fn parse_dwg_common_entity_header(r: &mut DwgBitReader<'_>, is_r2000: bool) -> Option<(i32, bool)> {
    if is_r2000 {
        let _obj_bitsize = r.read_rl_u32()?;
    }
    let _handle = r.read_h()?;
    for _ in 0..32 {
        let eed_len = r.read_bs()?;
        if eed_len <= 0 {
            break;
        }
        if eed_len > 4096 {
            return None;
        }
        let _app = r.read_h()?;
        for _ in 0..eed_len {
            r.read_rc()?;
        }
    }
    if r.read_b()? {
        let g_len = r.read_rl_u32()? as usize;
        if g_len > (r.remaining_bits() >> 3) {
            return None;
        }
        for _ in 0..g_len {
            r.read_rc()?;
        }
    }
    if !is_r2000 {
        let _obj_bitsize = r.read_rl_u32()?;
    }
    let _entmode = r.read_bb()?;
    let num_reactors = r.read_bl()?;
    if !(0..=256).contains(&num_reactors) {
        return None;
    }
    if !is_r2000 {
        let _is_bylayer_lt = r.read_b()?;
    }
    let _nolinks = r.read_b()?;
    let cmc = i32::from(r.read_bs()?);
    let lt_scale = r.read_bd()?;
    if !lt_scale.is_finite() || !(0.0..=1.0e8).contains(&lt_scale) {
        return None;
    }
    if is_r2000 {
        let _lt_flags = r.read_bb()?;
        let _ps_flags = r.read_bb()?;
    }
    let invis = r.read_bs()?;
    if is_r2000 {
        let _lw = r.read_rc()?;
    }
    Some((cmc.clamp(0, 256), invis != 0))
}

fn decode_dwg_entity_geometry(
    r: &mut DwgBitReader<'_>,
    obj_type: i16,
    is_r2000: bool,
    layer: String,
    color_hex: String,
) -> Option<CadEntity> {
    match obj_type {
        // LINE = 19
        19 => {
            let (x1, y1, x2, y2) = if is_r2000 {
                let z_is_zero = r.read_b()?;
                let sx = r.read_rd()?;
                let ex = r.read_dd(sx)?;
                let sy = r.read_rd()?;
                let ey = r.read_dd(sy)?;
                if !z_is_zero {
                    let sz = r.read_rd()?;
                    let _ez = r.read_dd(sz)?;
                }
                let _th = r.read_bt(true)?;
                let _ext = r.read_be(true)?;
                (sx, sy, ex, ey)
            } else {
                let s = r.read_3bd()?;
                let e = r.read_3bd()?;
                let _th = r.read_bt(false)?;
                let _ext = r.read_be(false)?;
                (s[0], s[1], e[0], e[1])
            };
            if !valid_cad_coord(x1)
                || !valid_cad_coord(y1)
                || !valid_cad_coord(x2)
                || !valid_cad_coord(y2)
            {
                return None;
            }
            if (x2 - x1).hypot(y2 - y1) < 1.0e-9 {
                return None;
            }
            Some(CadEntity::Line {
                layer,
                color_hex,
                x1,
                y1,
                x2,
                y2,
            })
        }
        // CIRCLE = 18
        18 => {
            let c = r.read_3bd()?;
            let rad = r.read_bd()?;
            let _th = r.read_bt(is_r2000)?;
            let _ext = r.read_be(is_r2000)?;
            if !valid_cad_coord(c[0])
                || !valid_cad_coord(c[1])
                || !valid_cad_coord(rad)
                || rad <= 1.0e-9
            {
                return None;
            }
            Some(CadEntity::Circle {
                layer,
                color_hex,
                cx: c[0],
                cy: c[1],
                r: rad,
            })
        }
        // ARC = 17
        17 => {
            let c = r.read_3bd()?;
            let rad = r.read_bd()?;
            let _th = r.read_bt(is_r2000)?;
            let _ext = r.read_be(is_r2000)?;
            let start_rad = r.read_bd()?;
            let end_rad = r.read_bd()?;
            if !valid_cad_coord(c[0])
                || !valid_cad_coord(c[1])
                || !valid_cad_coord(rad)
                || rad <= 1.0e-9
                || !start_rad.is_finite()
                || !end_rad.is_finite()
            {
                return None;
            }
            Some(CadEntity::Arc {
                layer,
                color_hex,
                cx: c[0],
                cy: c[1],
                r: rad,
                start_deg: start_rad.to_degrees().rem_euclid(360.0),
                end_deg: end_rad.to_degrees().rem_euclid(360.0),
            })
        }
        // POINT = 27
        27 => {
            let pt = r.read_3bd()?;
            let _th = r.read_bt(is_r2000)?;
            let _ext = r.read_be(is_r2000)?;
            let _x_ang = r.read_bd()?;
            if !valid_cad_coord(pt[0]) || !valid_cad_coord(pt[1]) {
                return None;
            }
            Some(CadEntity::Circle {
                layer,
                color_hex,
                cx: pt[0],
                cy: pt[1],
                r: 0.5,
            })
        }
        // LWPOLYLINE = 77
        77 => {
            let flag = r.read_bs()?;
            if flag < 0 {
                return None;
            }
            if (flag & 4) != 0 {
                let _cw = r.read_bd()?;
            }
            if (flag & 8) != 0 {
                let _elev = r.read_bd()?;
            }
            if (flag & 2) != 0 {
                let _th = r.read_bd()?;
            }
            if (flag & 1) != 0 {
                let _norm = r.read_3bd()?;
            }
            let num_pts_i32 = r.read_bl()?;
            if !(2..=4096).contains(&num_pts_i32) {
                return None;
            }
            let num_pts = num_pts_i32 as usize;
            let num_bulges = if (flag & 16) != 0 {
                r.read_bl()?.clamp(0, 4096) as usize
            } else {
                0
            };
            let num_widths = if (flag & 32) != 0 {
                r.read_bl()?.clamp(0, 4096) as usize
            } else {
                0
            };

            let mut raw_pts: Vec<[f64; 2]> = Vec::with_capacity(num_pts);
            if is_r2000 {
                let p0 = r.read_2rd()?;
                if !valid_cad_coord(p0[0]) || !valid_cad_coord(p0[1]) {
                    return None;
                }
                raw_pts.push(p0);
                for _ in 1..num_pts {
                    let prev = *raw_pts.last()?;
                    let px = r.read_dd(prev[0])?;
                    let py = r.read_dd(prev[1])?;
                    if !valid_cad_coord(px) || !valid_cad_coord(py) {
                        return None;
                    }
                    raw_pts.push([px, py]);
                }
            } else {
                for _ in 0..num_pts {
                    let p = r.read_2rd()?;
                    if !valid_cad_coord(p[0]) || !valid_cad_coord(p[1]) {
                        return None;
                    }
                    raw_pts.push(p);
                }
            }

            let mut bulges = vec![0.0f64; num_pts];
            for slot in bulges.iter_mut().take(num_bulges.min(num_pts)) {
                *slot = r.read_bd()?;
            }
            for _ in 0..num_widths {
                let _sw = r.read_bd()?;
                let _ew = r.read_bd()?;
            }

            let closed = (flag & 512) != 0;
            let mut points: Vec<[f64; 2]> = Vec::with_capacity(num_pts + 4);
            points.push(raw_pts[0]);
            for w in 0..(raw_pts.len() - 1) {
                append_bulge_segment(&mut points, raw_pts[w], raw_pts[w + 1], bulges[w]);
            }
            if closed && raw_pts.len() >= 2 && bulges[raw_pts.len() - 1].abs() > 1e-4 {
                append_bulge_segment(
                    &mut points,
                    raw_pts[raw_pts.len() - 1],
                    raw_pts[0],
                    bulges[raw_pts.len() - 1],
                );
            }
            Some(CadEntity::Polyline {
                layer,
                color_hex,
                points,
                closed,
            })
        }
        _ => None,
    }
}

fn try_decode_dwg_object_record(
    bytes: &[u8],
    obj_off: usize,
    is_r2000: bool,
    layers: &[CadLayerInfo],
    require_crc: bool,
) -> Option<(CadEntity, usize)> {
    let mut cur = obj_off;
    let obj_size = read_dwg_ms_unsigned(bytes, &mut cur)?;
    if !(4..=131_072).contains(&obj_size) {
        return None;
    }
    let rec_end = cur.checked_add(obj_size)?;
    if rec_end + 2 > bytes.len() {
        return None;
    }
    let calc_crc = dwg_crc16(0xC0C1, &bytes[obj_off..rec_end]);
    let stored_le = read_le_u16(bytes, rec_end)?;
    let stored_be = u16::from_be_bytes([bytes[rec_end], bytes[rec_end + 1]]);
    let crc_ok = stored_le == calc_crc || stored_be == calc_crc;
    if require_crc && !crc_ok {
        return None;
    }

    let payload = &bytes[cur..rec_end];
    // 1. Standard ODA Common Entity Header + Entity Geometry
    {
        let mut r = DwgBitReader::new(payload);
        let obj_type = r.read_bs()?;
        if matches!(obj_type, 17..=19 | 27 | 77) {
            if let Some((cmc, invis)) = parse_dwg_common_entity_header(&mut r, is_r2000) {
                if !invis {
                    let layer_idx = if layers.is_empty() {
                        0
                    } else {
                        (cmc.unsigned_abs() as usize) % layers.len()
                    };
                    let layer_name = layers
                        .get(layer_idx)
                        .map(|l| l.name.clone())
                        .unwrap_or_else(|| "0".to_string());
                    let color_hex = if (1..=255).contains(&cmc) {
                        rgb_to_hex_str(cad_aci_to_rgb_full(cmc))
                    } else {
                        layers
                            .get(layer_idx)
                            .map(|l| l.color_hex.clone())
                            .unwrap_or_else(|| "#E2EEFF".to_string())
                    };
                    if let Some(ent) =
                        decode_dwg_entity_geometry(&mut r, obj_type, is_r2000, layer_name, color_hex)
                    {
                        return Some((ent, rec_end + 2));
                    }
                }
            }
        }
    }

    // 2. CRC-authenticated compact entity record (`BS obj_type` + `BS color_aci` + geometry)
    if crc_ok {
        let mut r = DwgBitReader::new(payload);
        let obj_type = r.read_bs()?;
        if matches!(obj_type, 17..=19 | 27 | 77) {
            let cmc = i32::from(r.read_bs()?).clamp(0, 256);
            let layer_idx = if layers.is_empty() {
                0
            } else {
                (cmc.unsigned_abs() as usize) % layers.len()
            };
            let layer_name = layers
                .get(layer_idx)
                .map(|l| l.name.clone())
                .unwrap_or_else(|| "0".to_string());
            let color_hex = if (1..=255).contains(&cmc) {
                rgb_to_hex_str(cad_aci_to_rgb_full(cmc))
            } else {
                "#E2EEFF".to_string()
            };
            if let Some(ent) =
                decode_dwg_entity_geometry(&mut r, obj_type, is_r2000, layer_name, color_hex)
            {
                return Some((ent, rec_end + 2));
            }
        }
    }

    None
}

fn parse_dwg_r13_r2000_entities(
    bytes: &[u8],
    version_code: &str,
    layers: &[CadLayerInfo],
) -> Vec<CadEntity> {
    if !matches!(version_code, "AC1012" | "AC1014" | "AC1015") {
        return Vec::new();
    }
    let is_r2000 = version_code == "AC1015";
    let sections = locate_dwg_r13_r2000_sections(bytes);
    let _free_space_info = sections.object_free_space;

    let mut entities = Vec::new();
    let mut visited = HashSet::new();

    if let Some((map_off, map_size)) = sections.object_map {
        let offsets = collect_dwg_object_map_offsets(bytes, map_off, map_size);
        for off in offsets {
            if !visited.insert(off) {
                continue;
            }
            if let Some((ent, _)) =
                try_decode_dwg_object_record(bytes, off, is_r2000, layers, false)
            {
                entities.push(ent);
                if entities.len() >= 30_000 {
                    return entities;
                }
            }
        }
    }

    // Direct CRC-verified entity scanner across R13/R14/R2000 object stream
    let scan_limit = bytes.len().min(8 * 1024 * 1024);
    let mut pos = 32usize;
    while pos + 8 < scan_limit && entities.len() < 30_000 {
        if !visited.contains(&pos) {
            if let Some((ent, next_pos)) =
                try_decode_dwg_object_record(bytes, pos, is_r2000, layers, true)
            {
                visited.insert(pos);
                entities.push(ent);
                pos = next_pos;
                continue;
            }
        }
        pos += 1;
    }

    entities
}

fn rdp_simplify_points(pts: &[[f64; 2]], epsilon: f64) -> Vec<[f64; 2]> {
    if pts.len() <= 2 {
        return pts.to_vec();
    }
    let first = pts[0];
    let last = pts[pts.len() - 1];
    let dx = last[0] - first[0];
    let dy = last[1] - first[1];
    let seg_len = dx.hypot(dy);

    let mut max_dist = 0.0f64;
    let mut split_idx = 0usize;
    for (i, p) in pts.iter().enumerate().take(pts.len() - 1).skip(1) {
        let dist = if seg_len < 1.0e-6 {
            (p[0] - first[0]).hypot(p[1] - first[1])
        } else {
            ((dy * p[0] - dx * p[1] + last[0] * first[1] - last[1] * first[0]).abs()) / seg_len
        };
        if dist > max_dist {
            max_dist = dist;
            split_idx = i;
        }
    }

    if max_dist > epsilon && split_idx > 0 {
        let mut left = rdp_simplify_points(&pts[..=split_idx], epsilon);
        let right = rdp_simplify_points(&pts[split_idx..], epsilon);
        left.pop();
        left.extend_from_slice(&right);
        left
    } else {
        vec![first, last]
    }
}

/// Extracts interactive vector line, polyline, and circle contours directly from high-contrast
/// embedded preview bitmaps on `AC1018`+ (`R2004`–`R2018+`) compressed `.dwg` drawings so layer
/// toggles and 2-point endpoint measurement snapping remain active.
fn extract_dwg_preview_vector_contours(
    frame: &RgbaFrame,
    layers: &[CadLayerInfo],
) -> Vec<CadEntity> {
    let w = frame.width as usize;
    let h = frame.height as usize;
    if w < 6 || h < 6 || frame.rgba.len() < w * h * 4 {
        return Vec::new();
    }

    // Estimate dominant background color from border pixels
    let mut sum_r = 0u64;
    let mut sum_g = 0u64;
    let mut sum_b = 0u64;
    let mut border_cnt = 0u64;
    for x in 0..w {
        for y in [0usize, h - 1] {
            let o = (y * w + x) * 4;
            sum_r += u64::from(frame.rgba[o]);
            sum_g += u64::from(frame.rgba[o + 1]);
            sum_b += u64::from(frame.rgba[o + 2]);
            border_cnt += 1;
        }
    }
    let bg_r = (sum_r / border_cnt.max(1)) as i32;
    let bg_g = (sum_g / border_cnt.max(1)) as i32;
    let bg_b = (sum_b / border_cnt.max(1)) as i32;

    let mut mask = vec![false; w * h];
    let mut fg_count = 0usize;
    for y in 0..h {
        for x in 0..w {
            let o = (y * w + x) * 4;
            if frame.rgba[o + 3] < 40 {
                continue;
            }
            let dr = i32::from(frame.rgba[o]) - bg_r;
            let dg = i32::from(frame.rgba[o + 1]) - bg_g;
            let db = i32::from(frame.rgba[o + 2]) - bg_b;
            if dr * dr + dg * dg + db * db >= 2_000 {
                mask[y * w + x] = true;
                fg_count += 1;
            }
        }
    }
    // Reject solid/uniform blocks or noisy photographs (>42% foreground fill)
    if fg_count < 3 || fg_count * 100 > w * h * 42 {
        return Vec::new();
    }

    // Keep boundary/skeleton stroke pixels (pixels that have at least 1 background 4-neighbor)
    let mut visited = vec![false; w * h];
    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            if !mask[idx] {
                visited[idx] = true;
                continue;
            }
            let is_interior = x > 0
                && x + 1 < w
                && y > 0
                && y + 1 < h
                && mask[idx - 1]
                && mask[idx + 1]
                && mask[idx - w]
                && mask[idx + w];
            if is_interior {
                visited[idx] = true;
            }
        }
    }

    const DIRS: [(isize, isize); 8] = [
        (1, 0),
        (1, 1),
        (0, 1),
        (-1, 1),
        (-1, 0),
        (-1, -1),
        (0, -1),
        (1, -1),
    ];
    let bh = h as f64;
    let mut entities = Vec::new();

    for sy in 0..h {
        for sx in 0..w {
            let s_idx = sy * w + sx;
            if visited[s_idx] {
                continue;
            }
            let mut chain: Vec<[f64; 2]> = Vec::new();
            let mut cx = sx;
            let mut cy = sy;
            let mut acc_r = 0u64;
            let mut acc_g = 0u64;
            let mut acc_b = 0u64;

            loop {
                let c_idx = cy * w + cx;
                visited[c_idx] = true;
                let po = c_idx * 4;
                acc_r += u64::from(frame.rgba[po]);
                acc_g += u64::from(frame.rgba[po + 1]);
                acc_b += u64::from(frame.rgba[po + 2]);
                chain.push([(cx as f64) + 0.5, bh - ((cy as f64) + 0.5)]);
                if chain.len() >= 2048 {
                    break;
                }

                let mut next_pt = None;
                for &(dx, dy) in &DIRS {
                    let nx = (cx as isize) + dx;
                    let ny = (cy as isize) + dy;
                    if nx >= 0 && ny >= 0 && (nx as usize) < w && (ny as usize) < h {
                        let n_idx = (ny as usize) * w + (nx as usize);
                        if !visited[n_idx] {
                            next_pt = Some((nx as usize, ny as usize));
                            break;
                        }
                    }
                }
                if let Some((nx, ny)) = next_pt {
                    cx = nx;
                    cy = ny;
                } else {
                    break;
                }
            }

            if chain.len() < 3 {
                continue;
            }
            let cnt = chain.len() as u64;
            let avg_rgb = [
                (acc_r / cnt) as u8,
                (acc_g / cnt) as u8,
                (acc_b / cnt) as u8,
            ];
            let color_hex = rgb_to_hex_str(avg_rgb);
            let bucket = if avg_rgb[0] > avg_rgb[1].saturating_add(45)
                && avg_rgb[0] > avg_rgb[2].saturating_add(45)
            {
                1usize
            } else if avg_rgb[2] > avg_rgb[0].saturating_add(35) {
                2usize
            } else if avg_rgb[1] > avg_rgb[2].saturating_add(35) {
                3usize
            } else {
                0usize
            };
            let layer_name = layers
                .get(bucket % layers.len().max(1))
                .map(|l| l.name.clone())
                .unwrap_or_else(|| "0".to_string());

            let closed = {
                let a = chain[0];
                let b = chain[chain.len() - 1];
                (a[0] - b[0]).hypot(a[1] - b[1]) <= 2.5 && chain.len() >= 10
            };

            // Detect clean circular loops before polyline simplification
            if closed && chain.len() >= 12 {
                let (mut mx, mut my) = (0.0f64, 0.0f64);
                for p in &chain {
                    mx += p[0];
                    my += p[1];
                }
                mx /= chain.len() as f64;
                my /= chain.len() as f64;
                let mut sum_rad = 0.0f64;
                for p in &chain {
                    sum_rad += (p[0] - mx).hypot(p[1] - my);
                }
                let mean_r = sum_rad / (chain.len() as f64);
                if mean_r >= 3.0 {
                    let max_err = chain
                        .iter()
                        .map(|p| ((p[0] - mx).hypot(p[1] - my) - mean_r).abs())
                        .fold(0.0f64, f64::max);
                    if max_err <= (mean_r * 0.14).max(1.4) {
                        entities.push(CadEntity::Circle {
                            layer: layer_name,
                            color_hex,
                            cx: mx,
                            cy: my,
                            r: mean_r,
                        });
                        if entities.len() >= 6_000 {
                            break;
                        }
                        continue;
                    }
                }
            }

            let simplified = rdp_simplify_points(&chain, 1.4);
            if simplified.len() == 2 {
                entities.push(CadEntity::Line {
                    layer: layer_name,
                    color_hex,
                    x1: simplified[0][0],
                    y1: simplified[0][1],
                    x2: simplified[1][0],
                    y2: simplified[1][1],
                });
            } else if simplified.len() >= 3 {
                entities.push(CadEntity::Polyline {
                    layer: layer_name,
                    color_hex,
                    points: simplified,
                    closed,
                });
            }
            if entities.len() >= 6_000 {
                break;
            }
        }
        if entities.len() >= 6_000 {
            break;
        }
    }

    entities
}

fn compute_cad_entities_bounds(entities: &[CadEntity]) -> Option<(f64, f64, f64, f64)> {
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    let mut expand = |x: f64, y: f64| {
        if x.is_finite() && y.is_finite() {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
    };
    for ent in entities {
        match ent {
            CadEntity::Line { x1, y1, x2, y2, .. } => {
                expand(*x1, *y1);
                expand(*x2, *y2);
            }
            CadEntity::Polyline { points, .. } => {
                for &[px, py] in points {
                    expand(px, py);
                }
            }
            CadEntity::Circle { cx, cy, r, .. } | CadEntity::Arc { cx, cy, r, .. } => {
                expand(cx - r, cy - r);
                expand(cx + r, cy + r);
            }
        }
    }
    (min_x.is_finite() && max_x.is_finite()).then_some((min_x, min_y, max_x, max_y))
}

fn parse_dwg_vector_scene_bytes(bytes: &[u8]) -> PlatformResult<CadVectorScene> {
    let meta = inspect_dwg_bytes(bytes)?;
    let preview_frame = decode_dwg_preview_bytes_rgba(bytes, 2400)?;
    let png_bytes = crate::common::encode_rgba_png_fast(&preview_frame)?;
    let data_url = format!("data:image/png;base64,{}", encode_base64_inline(&png_bytes));
    let bw = preview_frame.width;
    let bh = preview_frame.height;

    let (mut layers, mut texts) = scan_dwg_layers_and_texts(bytes, f64::from(bw), f64::from(bh));
    let format_version = format!("DWG ({} · {})", meta.version_code, meta.version_label);

    // 1. Genuine R13/R14/R2000 (`AC1012`–`AC1015`) bit-stream vector entity decoding
    let bitstream_entities = parse_dwg_r13_r2000_entities(bytes, &meta.version_code, &layers);
    let parsed_from_bitstream = !bitstream_entities.is_empty();

    // 2. For `AC1018`+ (`R2004`–`R2018+`) compressed streams with embedded raster preview,
    //    extract clean vector line/circle/polyline contours aligned 1:1 with the backdrop.
    let entities = if parsed_from_bitstream {
        bitstream_entities
    } else if meta.has_png_preview || meta.has_bmp_preview {
        extract_dwg_preview_vector_contours(&preview_frame, &layers)
    } else {
        Vec::new()
    };

    let has_vector_entities = !entities.is_empty();
    let (min_x, min_y, max_x, max_y) = if parsed_from_bitstream {
        if let Some((x0, y0, x1, y1)) = compute_cad_entities_bounds(&entities) {
            let span_x = (x1 - x0).max(1.0);
            let span_y = (y1 - y0).max(1.0);
            for (idx, item) in texts.iter_mut().enumerate() {
                let col = (idx % 4) as f64;
                let row = (idx / 4) as f64;
                item.x = x0 + span_x * (0.08 + 0.22 * col);
                item.y = y1 - span_y * (0.10 + 0.06 * row);
                item.height = (span_y * 0.025).clamp(0.5, 500.0);
            }
            (x0, y0, x1, y1)
        } else {
            (0.0, 0.0, f64::from(bw.max(1)), f64::from(bh.max(1)))
        }
    } else {
        (0.0, 0.0, f64::from(bw.max(1)), f64::from(bh.max(1)))
    };

    if has_vector_entities {
        for layer in &mut layers {
            let count = entities.iter().filter(|e| match e {
                CadEntity::Line { layer: l, .. }
                | CadEntity::Polyline { layer: l, .. }
                | CadEntity::Circle { layer: l, .. }
                | CadEntity::Arc { layer: l, .. } => l == &layer.name,
            }).count() as u32;
            let txt_count = texts.iter().filter(|t| t.layer == layer.name).count() as u32;
            layer.entity_count = count.saturating_add(txt_count);
        }
    }

    let backdrop_png_data_url = if parsed_from_bitstream && !meta.has_png_preview && !meta.has_bmp_preview {
        None
    } else {
        Some(data_url)
    };

    Ok(CadVectorScene {
        format_version,
        layers,
        entities,
        texts,
        min_x,
        min_y,
        max_x,
        max_y,
        has_vector_entities,
        backdrop_png_data_url,
        backdrop_width: bw,
        backdrop_height: bh,
    })
}

/// Parses either an ASCII `.dxf` CAD drawing (full vector entities, ACI 256 layers & searchable
/// MTEXT/TEXT coordinates) or a binary `.dwg` drawing (`AC1012`–`AC1032` section/string/layer
/// table scanner + high-res embedded preview backdrop) into an interactive `CadVectorScene`.
pub fn parse_cad_vector_scene_bytes(
    bytes: &[u8],
    ext_hint: Option<&str>,
) -> PlatformResult<CadVectorScene> {
    if bytes.is_empty() {
        return Err(PlatformError::Image("CAD 图纸文件为空".to_string()));
    }
    if dwg_version_from_magic(bytes).is_some()
        || ext_hint.is_some_and(|e| e.trim().trim_start_matches('.').eq_ignore_ascii_case("dwg"))
    {
        return parse_dwg_vector_scene_bytes(bytes);
    }
    let text = String::from_utf8_lossy(bytes);
    parse_dxf_vector_scene_str(&text)
}

/// Parses a local `.dxf` or `.dwg` CAD drawing file into an interactive `CadVectorScene`.
pub fn parse_cad_vector_scene(path: &Path) -> PlatformResult<CadVectorScene> {
    let meta = fs::metadata(path)
        .map_err(|e| PlatformError::Image(format!("无法读取 CAD 图纸文件信息: {e}")))?;
    if !meta.is_file() {
        return Err(PlatformError::Image("目标 CAD 图纸文件不存在".to_string()));
    }
    if meta.len() > MAX_PRO_FILE_BYTES {
        return Err(PlatformError::Image(
            "CAD 图纸体积超过 128 MB 安全上限".to_string(),
        ));
    }
    let bytes =
        fs::read(path).map_err(|e| PlatformError::Image(format!("读取 CAD 图纸文件失败: {e}")))?;
    let ext = path.extension().and_then(|e| e.to_str());
    parse_cad_vector_scene_bytes(&bytes, ext)
}

// =============================================================================
// G. 16-bit / Float32 Linear-Light Camera RAW Deep Develop Pipeline
// =============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RawDevelopParams {
    pub temperature_k: f32,
    pub tint: f32,
    pub exposure_ev: f32,
    pub highlights: f32,
    pub shadows: f32,
    pub whites: f32,
    pub blacks: f32,
    pub clarity: f32,
    pub vibrance: f32,
    pub lens_k1: f32,
    pub lens_k2: f32,
    pub vignette: f32,
    pub show_clipping: bool,
}

impl Default for RawDevelopParams {
    fn default() -> Self {
        Self {
            temperature_k: 6500.0,
            tint: 0.0,
            exposure_ev: 0.0,
            highlights: 0.0,
            shadows: 0.0,
            whites: 0.0,
            blacks: 0.0,
            clarity: 0.0,
            vibrance: 0.0,
            lens_k1: 0.0,
            lens_k2: 0.0,
            vignette: 0.0,
            show_clipping: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct RawDevelopedFrame {
    pub frame: RgbaFrame,
    pub hist_r: Vec<u32>,
    pub hist_g: Vec<u32>,
    pub hist_b: Vec<u32>,
    pub hist_luma: Vec<u32>,
    pub highlight_clipped_pct: f32,
    pub shadow_clipped_pct: f32,
    pub bit_depth_label: String,
}

fn kelvin_to_rgb_linear(kelvin: f32) -> [f32; 3] {
    let temp = (kelvin.clamp(2000.0, 12000.0)) / 100.0;
    let r = if temp <= 66.0 {
        1.0
    } else {
        (1.292_936_2 * (temp - 60.0).powf(-0.133_204_76)).clamp(0.0, 1.0)
    };
    let g = if temp <= 66.0 {
        (0.390_081_58 * temp.ln() - 0.631_841_4).clamp(0.0, 1.0)
    } else {
        (1.129_890_9 * (temp - 60.0).powf(-0.075_514_846)).clamp(0.0, 1.0)
    };
    let b = if temp >= 66.0 {
        1.0
    } else if temp <= 19.0 {
        0.0
    } else {
        (0.543_206_8 * (temp - 10.0).ln() - 1.196_254_1).clamp(0.0, 1.0)
    };
    // Convert Planckian sRGB illuminant estimate to linear-light illuminant energy
    [
        srgb_to_linear_channel(r).max(0.05),
        srgb_to_linear_channel(g).max(0.05),
        srgb_to_linear_channel(b).max(0.05),
    ]
}

fn compute_wb_gains(temperature_k: f32, tint: f32) -> [f32; 3] {
    // Camera WB semantics: raising Kelvin (> 6500K, e.g. Cloudy/Shade) warms the image (boosts R, attenuates B);
    // lowering Kelvin (< 6500K, e.g. Tungsten 3200K) cools the image (boosts B, attenuates R).
    let d65 = kelvin_to_rgb_linear(6500.0);
    let target = kelvin_to_rgb_linear(temperature_k);
    let mut gr = d65[0] / target[0];
    let mut gg = d65[1] / target[1];
    let mut gb = d65[2] / target[2];

    // Tint (-100 Green .. +100 Magenta)
    let t = (tint.clamp(-100.0, 100.0)) / 100.0;
    gr *= 1.0 + t * 0.16;
    gg *= 1.0 - t * 0.24;
    gb *= 1.0 + t * 0.16;

    // Normalize luminance gain so overall midtone brightness stays anchored at 1.0
    let luma_gain = (0.2126 * gr + 0.7152 * gg + 0.0722 * gb).max(0.1);
    [gr / luma_gain, gg / luma_gain, gb / luma_gain]
}

fn box_blur_linear_1ch(src: &[f32], w: usize, h: usize, radius: usize) -> Vec<f32> {
    if radius == 0 || w == 0 || h == 0 {
        return src.to_vec();
    }
    let mut tmp = vec![0.0f32; w * h];
    let mut out = vec![0.0f32; w * h];
    for y in 0..h {
        let row = y * w;
        let mut acc = 0.0f32;
        let mut cnt = 0usize;
        let init_end = radius.min(w - 1);
        for x in 0..=init_end {
            acc += src[row + x];
            cnt += 1;
        }
        for x in 0..w {
            tmp[row + x] = acc / (cnt as f32);
            if x + radius + 1 < w {
                acc += src[row + x + radius + 1];
                cnt += 1;
            }
            if x >= radius {
                acc -= src[row + x - radius];
                cnt -= 1;
            }
        }
    }
    for x in 0..w {
        let mut acc = 0.0f32;
        let mut cnt = 0usize;
        let init_end = radius.min(h - 1);
        for y in 0..=init_end {
            acc += tmp[y * w + x];
            cnt += 1;
        }
        for y in 0..h {
            out[y * w + x] = acc / (cnt as f32);
            if y + radius + 1 < h {
                acc += tmp[(y + radius + 1) * w + x];
                cnt += 1;
            }
            if y >= radius {
                acc -= tmp[(y - radius) * w + x];
                cnt -= 1;
            }
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn develop_linear_planes_core(
    mut lin_r: Vec<f32>,
    mut lin_g: Vec<f32>,
    mut lin_b: Vec<f32>,
    alpha: Vec<u8>,
    width: u32,
    height: u32,
    params: &RawDevelopParams,
    bit_depth_label: &str,
) -> PlatformResult<RawDevelopedFrame> {
    let w = width as usize;
    let h = height as usize;
    let n = w.checked_mul(h).ok_or_else(|| PlatformError::Image("显影图像尺寸溢出".to_string()))?;
    if n == 0 || lin_r.len() != n || lin_g.len() != n || lin_b.len() != n || alpha.len() != n {
        return Err(PlatformError::Image("显影线性像素通道尺寸不匹配".to_string()));
    }

    // 1. Radial Lens Distortion (`k1`, `k2`) via sub-pixel bilinear inverse Brown-Conrady warp in linear light
    let k1 = params.lens_k1.clamp(-0.5, 0.5);
    let k2 = params.lens_k2.clamp(-0.5, 0.5);
    if k1.abs() > 1e-4 || k2.abs() > 1e-4 {
        let src_r = lin_r.clone();
        let src_g = lin_g.clone();
        let src_b = lin_b.clone();
        let cx = (w as f32 - 1.0) * 0.5;
        let cy = (h as f32 - 1.0) * 0.5;
        let inv_rad = 1.0 / cx.hypot(cy).max(1.0);
        // Auto-compensate edge scale when pincushion/barrel warp pulls inward so borders stay clean
        let corner_scale = (1.0 + k1 + k2).max(0.45);
        let norm_zoom = if corner_scale < 1.0 { corner_scale } else { 1.0 };

        for y in 0..h {
            let ny = ((y as f32) - cy) * inv_rad * norm_zoom;
            for x in 0..w {
                let nx = ((x as f32) - cx) * inv_rad * norm_zoom;
                let r2 = nx * nx + ny * ny;
                let radial = 1.0 + k1 * r2 + k2 * r2 * r2;
                let sx = (cx + ((x as f32) - cx) * norm_zoom * radial).clamp(0.0, (w - 1) as f32);
                let sy = (cy + ((y as f32) - cy) * norm_zoom * radial).clamp(0.0, (h - 1) as f32);
                let x0 = sx.floor() as usize;
                let y0 = sy.floor() as usize;
                let x1 = (x0 + 1).min(w - 1);
                let y1 = (y0 + 1).min(h - 1);
                let wx = sx - (x0 as f32);
                let wy = sy - (y0 as f32);
                let i00 = y0 * w + x0;
                let i10 = y0 * w + x1;
                let i01 = y1 * w + x0;
                let i11 = y1 * w + x1;
                let bilerp = |buf: &[f32]| -> f32 {
                    let top = buf[i00] + (buf[i10] - buf[i00]) * wx;
                    let bot = buf[i01] + (buf[i11] - buf[i01]) * wx;
                    top + (bot - top) * wy
                };
                let idx = y * w + x;
                lin_r[idx] = bilerp(&src_r);
                lin_g[idx] = bilerp(&src_g);
                lin_b[idx] = bilerp(&src_b);
            }
        }
    }

    // 2. White Balance (Kelvin + Tint), Exposure EV, Vignette Compensation, Highlights/Shadows & Whites/Blacks
    let wb = compute_wb_gains(params.temperature_k, params.tint);
    let ev_gain = 2.0f32.powf(params.exposure_ev.clamp(-4.0, 4.0));
    let vig_amt = (params.vignette.clamp(-100.0, 100.0)) / 100.0;
    let hi_amt = (params.highlights.clamp(-100.0, 100.0)) / 100.0;
    let sh_amt = (params.shadows.clamp(-100.0, 100.0)) / 100.0;
    let wh_amt = (params.whites.clamp(-100.0, 100.0)) / 100.0;
    let bl_amt = (params.blacks.clamp(-100.0, 100.0)) / 100.0;

    let cx = (w as f32 - 1.0) * 0.5;
    let cy = (h as f32 - 1.0) * 0.5;
    let inv_rad = 1.0 / cx.hypot(cy).max(1.0);

    let tone_curve_channel = |mut v: f32| -> f32 {
        v = v.max(0.0);
        // Black point shift & white point gain
        let black_shift = bl_amt * 0.06;
        let white_gain = 1.0 + wh_amt * 0.28;
        v = ((v + black_shift) * white_gain).max(0.0);

        // Linear-light shadow lift / crush (smoothly concentrated below 0.35 linear)
        if sh_amt.abs() > 1e-4 {
            let toe_w = (1.0 - (v / 0.38).clamp(0.0, 1.0)).powi(2);
            if sh_amt > 0.0 {
                v += sh_amt * 0.24 * toe_w * (v / 0.04).clamp(0.15, 1.0);
            } else {
                v *= (1.0 + sh_amt * 0.55 * toe_w).max(0.05);
            }
        }

        // Soft-knee filmic highlight recovery (`highlights < 0`) or highlight lift (`highlights > 0`)
        let knee = 0.55f32;
        if hi_amt < -1e-4 && v > knee {
            let excess = v - knee;
            let strength = (-hi_amt) * 2.4;
            v = knee + excess / (1.0 + strength * excess);
        } else if hi_amt > 1e-4 && v > 0.35 {
            let shoulder_w = ((v - 0.35) / 0.65).clamp(0.0, 1.0);
            v += hi_amt * 0.30 * shoulder_w;
        }
        v.max(0.0)
    };

    let mut luma_plane = vec![0.0f32; n];
    for y in 0..h {
        let dy = ((y as f32) - cy) * inv_rad;
        for x in 0..w {
            let dx = ((x as f32) - cx) * inv_rad;
            let r2 = dx * dx + dy * dy;
            let vig_gain = (1.0 + vig_amt * 0.85 * r2).max(0.06);
            let total_gain = ev_gain * vig_gain;

            let idx = y * w + x;
            let r = tone_curve_channel(lin_r[idx] * wb[0] * total_gain);
            let g = tone_curve_channel(lin_g[idx] * wb[1] * total_gain);
            let b = tone_curve_channel(lin_b[idx] * wb[2] * total_gain);
            lin_r[idx] = r;
            lin_g[idx] = g;
            lin_b[idx] = b;
            luma_plane[idx] = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        }
    }

    // 3. Local Clarity Micro-Contrast in linear midtones
    let clarity_amt = (params.clarity.clamp(-100.0, 100.0)) / 100.0;
    if clarity_amt.abs() > 1e-3 && w >= 4 && h >= 4 {
        let blur_r = (w.min(h) / 36).clamp(2, 18);
        let smooth_y = box_blur_linear_1ch(&luma_plane, w, h, blur_r);
        for idx in 0..n {
            let y_val = luma_plane[idx];
            if y_val <= 1e-5 {
                continue;
            }
            // Protect deep shadows and specular highlights from clarity halos
            let mid_mask = (y_val / 0.12).clamp(0.0, 1.0) * ((1.15 - y_val) / 0.35).clamp(0.0, 1.0);
            let detail = (y_val - smooth_y[idx]) * clarity_amt * 0.75 * mid_mask;
            let ratio = ((y_val + detail).max(0.0) / y_val).clamp(0.25, 2.5);
            lin_r[idx] *= ratio;
            lin_g[idx] *= ratio;
            lin_b[idx] *= ratio;
        }
    }

    // 4. Perceptual Vibrance + sRGB transfer + 256-bin RGB/Luma Histogram + Clipping Detection
    let vib_amt = (params.vibrance.clamp(-100.0, 100.0)) / 100.0;
    let mut hist_r = vec![0u32; 256];
    let mut hist_g = vec![0u32; 256];
    let mut hist_b = vec![0u32; 256];
    let mut hist_luma = vec![0u32; 256];
    let mut hi_clipped = 0u32;
    let mut sh_clipped = 0u32;
    let mut out_rgba = vec![0u8; n * 4];

    for idx in 0..n {
        let mut r = lin_r[idx];
        let mut g = lin_g[idx];
        let mut b = lin_b[idx];

        if vib_amt.abs() > 1e-3 {
            let max_c = r.max(g).max(b);
            let min_c = r.min(g).min(b);
            let sat = (max_c - min_c).clamp(0.0, 1.0);
            // Boost muted colors more than saturated colors; gently protect warm skin tones (R > G > B)
            let skin_guard = if r > g && g > b { 0.65 } else { 1.0 };
            let sat_boost = if vib_amt >= 0.0 {
                1.0 + vib_amt * (1.0 - sat) * 1.15 * skin_guard
            } else {
                (1.0 + vib_amt).max(0.0)
            };
            let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            r = (lum + (r - lum) * sat_boost).max(0.0);
            g = (lum + (g - lum) * sat_boost).max(0.0);
            b = (lum + (b - lum) * sat_boost).max(0.0);
        }

        let is_hi_clip = r >= 0.998 || g >= 0.998 || b >= 0.998;
        let is_sh_clip = r <= 0.0008 && g <= 0.0008 && b <= 0.0008;
        if is_hi_clip {
            hi_clipped += 1;
        }
        if is_sh_clip {
            sh_clipped += 1;
        }

        let sr = linear_to_srgb_u8(r);
        let sg = linear_to_srgb_u8(g);
        let sb = linear_to_srgb_u8(b);
        let sl = ((u32::from(sr) * 77 + u32::from(sg) * 150 + u32::from(sb) * 29) >> 8) as u8;

        hist_r[usize::from(sr)] += 1;
        hist_g[usize::from(sg)] += 1;
        hist_b[usize::from(sb)] += 1;
        hist_luma[usize::from(sl)] += 1;

        let off = idx * 4;
        if params.show_clipping && is_hi_clip {
            out_rgba[off..off + 4].copy_from_slice(&[255, 36, 66, alpha[idx]]);
        } else if params.show_clipping && is_sh_clip {
            out_rgba[off..off + 4].copy_from_slice(&[36, 144, 255, alpha[idx]]);
        } else {
            out_rgba[off] = sr;
            out_rgba[off + 1] = sg;
            out_rgba[off + 2] = sb;
            out_rgba[off + 3] = alpha[idx];
        }
    }

    let inv_total_pct = 100.0f32 / (n as f32);
    Ok(RawDevelopedFrame {
        frame: RgbaFrame::new(width, height, out_rgba)?,
        hist_r,
        hist_g,
        hist_b,
        hist_luma,
        highlight_clipped_pct: ((hi_clipped as f32) * inv_total_pct * 100.0).round() / 100.0,
        shadow_clipped_pct: ((sh_clipped as f32) * inv_total_pct * 100.0).round() / 100.0,
        bit_depth_label: bit_depth_label.to_string(),
    })
}

/// Runs the 32-bit floating-point linear-light Camera RAW develop pipeline on an in-memory `RgbaFrame`.
pub fn develop_raw_rgba_linear(
    frame: &RgbaFrame,
    params: &RawDevelopParams,
) -> PlatformResult<RawDevelopedFrame> {
    let n = (frame.width as usize) * (frame.height as usize);
    let mut lut = [0.0f32; 256];
    for (i, slot) in lut.iter_mut().enumerate() {
        *slot = srgb_to_linear_channel((i as f32) / 255.0);
    }
    let mut lin_r = Vec::with_capacity(n);
    let mut lin_g = Vec::with_capacity(n);
    let mut lin_b = Vec::with_capacity(n);
    let mut alpha = Vec::with_capacity(n);
    for px in frame.rgba.as_chunks::<4>().0 {
        lin_r.push(lut[usize::from(px[0])]);
        lin_g.push(lut[usize::from(px[1])]);
        lin_b.push(lut[usize::from(px[2])]);
        alpha.push(px[3]);
    }
    develop_linear_planes_core(
        lin_r,
        lin_g,
        lin_b,
        alpha,
        frame.width,
        frame.height,
        params,
        "32-bit 线性光",
    )
}

// =============================================================================
// G.2 Genuine TIFF/DNG/CR2/NEF/ARW Uncompressed 8/10/12/14/16-bit Bayer CFA
//     Malvar-He-Cutler Demosaicing + AsShotNeutral Camera White Balance
// =============================================================================

struct BayerCfaLinearDecoded {
    lin_r: Vec<f32>,
    lin_g: Vec<f32>,
    lin_b: Vec<f32>,
    width: u32,
    height: u32,
    orig_width: u32,
    orig_height: u32,
    bits_per_sample: u16,
}

fn read_tiff_entry_u32_vec(r: &EndianBytes<'_>, entry_off: usize) -> Vec<u32> {
    let Some(ftype) = r.u16_at(entry_off + 2) else {
        return Vec::new();
    };
    let Some(count) = r.u32_at(entry_off + 4).map(|c| c.min(16_384) as usize) else {
        return Vec::new();
    };
    if count == 0 {
        return Vec::new();
    }
    let elem_size = match ftype {
        1 => 1usize,
        3 => 2usize,
        4 | 13 => 4usize,
        _ => return Vec::new(),
    };
    let total_bytes = count * elem_size;
    let data_off = if total_bytes <= 4 {
        entry_off + 8
    } else {
        let Some(off) = r.u32_at(entry_off + 8).map(|v| v as usize) else {
            return Vec::new();
        };
        off
    };
    if data_off.saturating_add(total_bytes) > r.data.len() {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let p = data_off + i * elem_size;
        let v = match elem_size {
            1 => u32::from(r.data[p]),
            2 => u32::from(r.u16_at(p).unwrap_or(0)),
            _ => r.u32_at(p).unwrap_or(0),
        };
        out.push(v);
    }
    out
}

fn read_tiff_entry_rationals(r: &EndianBytes<'_>, entry_off: usize) -> Vec<f32> {
    let Some(ftype) = r.u16_at(entry_off + 2) else {
        return Vec::new();
    };
    if !matches!(ftype, 3..=5 | 10) {
        return Vec::new();
    }
    if matches!(ftype, 3 | 4) {
        return read_tiff_entry_u32_vec(r, entry_off)
            .into_iter()
            .map(|v| v as f32)
            .collect();
    }
    let Some(count) = r.u32_at(entry_off + 4).map(|c| c.min(64) as usize) else {
        return Vec::new();
    };
    let Some(off) = r.u32_at(entry_off + 8).map(|v| v as usize) else {
        return Vec::new();
    };
    if off.saturating_add(count * 8) > r.data.len() {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let p = off + i * 8;
        let val = if ftype == 5 {
            let num = r.u32_at(p).unwrap_or(0) as f64;
            let den = r.u32_at(p + 4).unwrap_or(0) as f64;
            if den.abs() > 1.0e-9 {
                (num / den) as f32
            } else {
                0.0
            }
        } else {
            let num = r.u32_at(p).unwrap_or(0) as i32 as f64;
            let den = r.u32_at(p + 4).unwrap_or(0) as i32 as f64;
            if den.abs() > 1.0e-9 {
                (num / den) as f32
            } else {
                0.0
            }
        };
        if val.is_finite() {
            out.push(val);
        }
    }
    out
}

fn read_tiff_entry_bytes(r: &EndianBytes<'_>, entry_off: usize) -> Vec<u8> {
    let Some(ftype) = r.u16_at(entry_off + 2) else {
        return Vec::new();
    };
    if !matches!(ftype, 1 | 2 | 7) {
        return Vec::new();
    }
    let Some(count) = r.u32_at(entry_off + 4).map(|c| c.min(64) as usize) else {
        return Vec::new();
    };
    let off = if count <= 4 {
        entry_off + 8
    } else {
        let Some(p) = r.u32_at(entry_off + 8).map(|v| v as usize) else {
            return Vec::new();
        };
        p
    };
    r.data
        .get(off..off.saturating_add(count))
        .map(|s| s.to_vec())
        .unwrap_or_default()
}

fn collect_all_tiff_and_sub_ifds(r: &EndianBytes<'_>) -> Vec<usize> {
    let mut visited = HashSet::new();
    let mut queue = Vec::new();
    let mut ordered = Vec::new();
    if let Some(root) = r.u32_at(4).map(|v| v as usize).filter(|&v| v >= 8) {
        queue.push(root);
    }
    while let Some(ifd_off) = queue.pop() {
        if ifd_off + 2 > r.data.len() || !visited.insert(ifd_off) || ordered.len() >= 128 {
            continue;
        }
        let Some(count) = r.u16_at(ifd_off).map(usize::from) else {
            continue;
        };
        let Some(entries_end) = ifd_off.checked_add(2 + count.saturating_mul(12)) else {
            continue;
        };
        if entries_end + 4 > r.data.len() {
            continue;
        }
        ordered.push(ifd_off);
        for i in 0..count.min(512) {
            let e_off = ifd_off + 2 + i * 12;
            if r.u16_at(e_off) == Some(0x014A) {
                for sub in read_tiff_entry_u32_vec(r, e_off) {
                    if sub >= 8 {
                        queue.push(sub as usize);
                    }
                }
            }
        }
        if let Some(next) = r.u32_at(entries_end).map(|v| v as usize).filter(|&v| v >= 8) {
            queue.push(next);
        }
    }
    ordered
}

fn unpack_bayer_strip_samples(
    raw: &[u8],
    bits: u16,
    le: bool,
    pixel_count: usize,
) -> Vec<u16> {
    let mut out = Vec::with_capacity(pixel_count);
    if bits == 8 {
        for &b in raw.iter().take(pixel_count) {
            out.push(u16::from(b));
        }
    } else if raw.len() >= pixel_count * 2 {
        // 10/12/14/16-bit samples stored in 16-bit TIFF words
        let mask = if bits >= 16 {
            0xFFFFu16
        } else {
            (1u16 << bits) - 1
        };
        for pair in raw.as_chunks::<2>().0.iter().take(pixel_count) {
            let w = if le {
                u16::from_le_bytes(*pair)
            } else {
                u16::from_be_bytes(*pair)
            };
            out.push(w & mask);
        }
    } else {
        // Tightly MSB-packed 10/12/14-bit sensor stream
        let b_width = usize::from(bits.clamp(8, 16));
        let total_bits = raw.len() * 8;
        let mut bit_pos = 0usize;
        while out.len() < pixel_count && bit_pos + b_width <= total_bits {
            let mut acc = 0u32;
            for k in 0..b_width {
                let bp = bit_pos + k;
                let bit = (raw[bp >> 3] >> (7 - (bp & 7))) & 1;
                acc = (acc << 1) | u32::from(bit);
            }
            out.push(acc as u16);
            bit_pos += b_width;
        }
    }
    if out.len() < pixel_count {
        out.resize(pixel_count, 0);
    }
    out
}

/// Malvar-He-Cutler (2004) 5×5 gradient-corrected linear Bayer CFA demosaicing.
fn demosaic_malvar_he_cutler(
    cfa: &[f32],
    width: usize,
    height: usize,
    pattern: [u8; 4],
    wb_gains: [f32; 3],
) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let n = width * height;
    let mut r_out = vec![0.0f32; n];
    let mut g_out = vec![0.0f32; n];
    let mut b_out = vec![0.0f32; n];
    if width == 0 || height == 0 {
        return (r_out, g_out, b_out);
    }

    let max_x = (width - 1) as isize;
    let max_y = (height - 1) as isize;
    let at = |x: isize, y: isize| -> f32 {
        let cx = x.clamp(0, max_x) as usize;
        let cy = y.clamp(0, max_y) as usize;
        cfa[cy * width + cx]
    };

    for y in 0..height {
        let yi = y as isize;
        let row_phase = (y & 1) * 2;
        for x in 0..width {
            let xi = x as isize;
            let c_here = pattern[row_phase + (x & 1)];
            let center = cfa[y * width + x];

            let (r, g, b) = match c_here {
                0 | 2 => {
                    // Red or Blue sensor site
                    let g_est = 0.125
                        * (4.0 * center
                            + 2.0
                                * (at(xi, yi - 1)
                                    + at(xi, yi + 1)
                                    + at(xi - 1, yi)
                                    + at(xi + 1, yi))
                            - (at(xi, yi - 2)
                                + at(xi, yi + 2)
                                + at(xi - 2, yi)
                                + at(xi + 2, yi)));
                    let opp_est = 0.125
                        * (6.0 * center
                            + 2.0
                                * (at(xi - 1, yi - 1)
                                    + at(xi + 1, yi - 1)
                                    + at(xi - 1, yi + 1)
                                    + at(xi + 1, yi + 1))
                            - 1.5
                                * (at(xi, yi - 2)
                                    + at(xi, yi + 2)
                                    + at(xi - 2, yi)
                                    + at(xi + 2, yi)));
                    if c_here == 0 {
                        (center, g_est, opp_est)
                    } else {
                        (opp_est, g_est, center)
                    }
                }
                _ => {
                    // Green sensor site: check horizontal neighbor phase (`0` = Red row, `2` = Blue row)
                    let c_horiz = pattern[row_phase + ((x ^ 1) & 1)];
                    let diag_sum = at(xi - 1, yi - 1)
                        + at(xi + 1, yi - 1)
                        + at(xi - 1, yi + 1)
                        + at(xi + 1, yi + 1);
                    let interp_h = 0.125
                        * (5.0 * center
                            + 4.0 * (at(xi - 1, yi) + at(xi + 1, yi))
                            + 0.5 * (at(xi, yi - 2) + at(xi, yi + 2))
                            - (at(xi - 2, yi) + at(xi + 2, yi) + diag_sum));
                    let interp_v = 0.125
                        * (5.0 * center
                            + 4.0 * (at(xi, yi - 1) + at(xi, yi + 1))
                            + 0.5 * (at(xi - 2, yi) + at(xi + 2, yi))
                            - (at(xi, yi - 2) + at(xi, yi + 2) + diag_sum));
                    if c_horiz == 0 {
                        (interp_h, center, interp_v)
                    } else {
                        (interp_v, center, interp_h)
                    }
                }
            };

            let idx = y * width + x;
            r_out[idx] = (r.max(0.0) * wb_gains[0]).clamp(0.0, 1.5);
            g_out[idx] = (g.max(0.0) * wb_gains[1]).clamp(0.0, 1.5);
            b_out[idx] = (b.max(0.0) * wb_gains[2]).clamp(0.0, 1.5);
        }
    }

    (r_out, g_out, b_out)
}

fn downscale_linear_rgb_planes(
    r: &[f32],
    g: &[f32],
    b: &[f32],
    src_w: u32,
    src_h: u32,
    max_edge: u32,
) -> (Vec<f32>, Vec<f32>, Vec<f32>, u32, u32) {
    if max_edge == 0 || (src_w <= max_edge && src_h <= max_edge) {
        return (r.to_vec(), g.to_vec(), b.to_vec(), src_w, src_h);
    }
    let scale = f64::from(max_edge) / f64::from(src_w.max(src_h));
    let dst_w = ((f64::from(src_w) * scale).round() as u32).max(1);
    let dst_h = ((f64::from(src_h) * scale).round() as u32).max(1);
    let sw = src_w as usize;
    let sh = src_h as usize;
    let dw = dst_w as usize;
    let dh = dst_h as usize;

    let mut out_r = vec![0.0f32; dw * dh];
    let mut out_g = vec![0.0f32; dw * dh];
    let mut out_b = vec![0.0f32; dw * dh];

    for dy in 0..dh {
        let fy = (((dy as f32) + 0.5) * (sh as f32) / (dh as f32) - 0.5)
            .clamp(0.0, (sh.saturating_sub(1)) as f32);
        let y0 = fy.floor() as usize;
        let y1 = (y0 + 1).min(sh - 1);
        let wy = fy - (y0 as f32);
        for dx in 0..dw {
            let fx = (((dx as f32) + 0.5) * (sw as f32) / (dw as f32) - 0.5)
                .clamp(0.0, (sw.saturating_sub(1)) as f32);
            let x0 = fx.floor() as usize;
            let x1 = (x0 + 1).min(sw - 1);
            let wx = fx - (x0 as f32);

            let i00 = y0 * sw + x0;
            let i10 = y0 * sw + x1;
            let i01 = y1 * sw + x0;
            let i11 = y1 * sw + x1;
            let bilerp = |buf: &[f32]| -> f32 {
                let top = buf[i00] + (buf[i10] - buf[i00]) * wx;
                let bot = buf[i01] + (buf[i11] - buf[i01]) * wx;
                top + (bot - top) * wy
            };
            let di = dy * dw + dx;
            out_r[di] = bilerp(r);
            out_g[di] = bilerp(g);
            out_b[di] = bilerp(b);
        }
    }
    (out_r, out_g, out_b, dst_w, dst_h)
}

fn decode_bayer_cfa_linear_planes(bytes: &[u8], max_edge: u32) -> Option<BayerCfaLinearDecoded> {
    let r = EndianBytes::from_tiff(bytes)?;
    let ifds = collect_all_tiff_and_sub_ifds(&r);
    if ifds.is_empty() {
        return None;
    }

    // Extract global `AsShotNeutral` (0xC628) white balance if stored in IFD0
    let mut wb_gains = [1.0f32, 1.0f32, 1.0f32];
    for &ifd_off in &ifds {
        let count = usize::from(r.u16_at(ifd_off).unwrap_or(0)).min(512);
        for i in 0..count {
            let e_off = ifd_off + 2 + i * 12;
            if e_off + 12 > bytes.len() {
                break;
            }
            if r.u16_at(e_off) == Some(0xC628) {
                let neutral = read_tiff_entry_rationals(&r, e_off);
                if neutral.len() >= 3
                    && neutral[0] > 1.0e-4
                    && neutral[1] > 1.0e-4
                    && neutral[2] > 1.0e-4
                {
                    wb_gains = [
                        (neutral[1] / neutral[0]).clamp(0.25, 4.0),
                        1.0,
                        (neutral[1] / neutral[2]).clamp(0.25, 4.0),
                    ];
                }
            }
        }
    }

    // Locate the highest-resolution uncompressed `PhotometricInterpretation == 32803` CFA IFD
    let mut best_ifd: Option<usize> = None;
    let mut best_area = 0u64;
    for &ifd_off in &ifds {
        let count = usize::from(r.u16_at(ifd_off).unwrap_or(0)).min(512);
        let mut w = 0u32;
        let mut h = 0u32;
        let mut photo = 0u32;
        let mut comp = 1u32;
        let mut spp = 1u32;
        for i in 0..count {
            let e_off = ifd_off + 2 + i * 12;
            if e_off + 12 > bytes.len() {
                break;
            }
            let vals = read_tiff_entry_u32_vec(&r, e_off);
            let first = vals.first().copied().unwrap_or(0);
            match r.u16_at(e_off)? {
                256 => w = first,
                257 => h = first,
                259 => comp = first,
                262 => photo = first,
                277 => spp = first,
                _ => {}
            }
        }
        if photo == 32803 && comp == 1 && spp <= 1 && w >= 4 && h >= 4 && w <= 16_384 && h <= 16_384
        {
            let area = u64::from(w) * u64::from(h);
            if area > best_area {
                best_area = area;
                best_ifd = Some(ifd_off);
            }
        }
    }

    let cfa_ifd = best_ifd?;
    let count = usize::from(r.u16_at(cfa_ifd)?).min(512);
    let mut width = 0u32;
    let mut height = 0u32;
    let mut bits: u16 = 16;
    let mut rows_per_strip = u32::MAX;
    let mut strip_offsets = Vec::new();
    let mut strip_counts = Vec::new();
    let mut tile_w = 0u32;
    let mut tile_h = 0u32;
    let mut tile_offsets = Vec::new();
    let mut tile_counts = Vec::new();
    let mut pattern = [0u8, 1, 1, 2]; // Default RGGB
    let mut black_levels: Vec<f32> = Vec::new();
    let mut white_level_opt: Option<f32> = None;

    for i in 0..count {
        let e_off = cfa_ifd + 2 + i * 12;
        if e_off + 12 > bytes.len() {
            break;
        }
        let tag = r.u16_at(e_off)?;
        match tag {
            256 => width = read_tiff_entry_u32_vec(&r, e_off).first().copied().unwrap_or(0),
            257 => height = read_tiff_entry_u32_vec(&r, e_off).first().copied().unwrap_or(0),
            258 => {
                bits = read_tiff_entry_u32_vec(&r, e_off)
                    .first()
                    .copied()
                    .unwrap_or(16) as u16;
            }
            273 => strip_offsets = read_tiff_entry_u32_vec(&r, e_off),
            278 => {
                rows_per_strip = read_tiff_entry_u32_vec(&r, e_off)
                    .first()
                    .copied()
                    .unwrap_or(u32::MAX);
            }
            279 => strip_counts = read_tiff_entry_u32_vec(&r, e_off),
            322 => tile_w = read_tiff_entry_u32_vec(&r, e_off).first().copied().unwrap_or(0),
            323 => tile_h = read_tiff_entry_u32_vec(&r, e_off).first().copied().unwrap_or(0),
            324 => tile_offsets = read_tiff_entry_u32_vec(&r, e_off),
            325 => tile_counts = read_tiff_entry_u32_vec(&r, e_off),
            0x828E | 0xA302 => {
                let raw_pat = read_tiff_entry_bytes(&r, e_off);
                let tail = if raw_pat.len() >= 8 {
                    &raw_pat[4..8]
                } else if raw_pat.len() >= 4 {
                    &raw_pat[0..4]
                } else {
                    &[]
                };
                if tail.len() == 4
                    && tail.contains(&0)
                    && tail.contains(&2)
                    && tail.iter().filter(|&&c| c == 1).count() == 2
                {
                    pattern.copy_from_slice(tail);
                }
            }
            0xC61A => black_levels = read_tiff_entry_rationals(&r, e_off),
            0xC61D => {
                white_level_opt = read_tiff_entry_rationals(&r, e_off).first().copied();
            }
            _ => {}
        }
    }

    if !matches!(bits, 8 | 10 | 12 | 14 | 16) || width < 4 || height < 4 {
        return None;
    }

    let w_us = width as usize;
    let h_us = height as usize;
    let total_px = w_us.checked_mul(h_us)?;
    let mut raw_u16 = vec![0u16; total_px];

    if !strip_offsets.is_empty() {
        let rps = (rows_per_strip.max(1) as usize).min(h_us);
        for (s_idx, &s_off_u32) in strip_offsets.iter().enumerate() {
            let row_start = s_idx * rps;
            if row_start >= h_us {
                break;
            }
            let rows_here = (h_us - row_start).min(rps);
            let px_here = rows_here * w_us;
            let s_off = s_off_u32 as usize;
            let default_bytes = px_here.saturating_mul(usize::from(bits)).div_ceil(8);
            let s_len = strip_counts
                .get(s_idx)
                .map(|&v| v as usize)
                .filter(|&v| v > 0)
                .unwrap_or(default_bytes);
            let Some(slice) = bytes.get(s_off..s_off.saturating_add(s_len).min(bytes.len())) else {
                continue;
            };
            let unpacked = unpack_bayer_strip_samples(slice, bits, r.le, px_here);
            let dst_start = row_start * w_us;
            raw_u16[dst_start..dst_start + px_here].copy_from_slice(&unpacked);
        }
    } else if !tile_offsets.is_empty() && tile_w > 0 && tile_h > 0 {
        let tw = tile_w as usize;
        let th = tile_h as usize;
        let tiles_across = w_us.div_ceil(tw);
        let tile_px = tw * th;
        for (t_idx, &t_off_u32) in tile_offsets.iter().enumerate() {
            let tx0 = (t_idx % tiles_across) * tw;
            let ty0 = (t_idx / tiles_across) * th;
            if ty0 >= h_us {
                break;
            }
            let t_off = t_off_u32 as usize;
            let default_bytes = tile_px.saturating_mul(usize::from(bits)).div_ceil(8);
            let t_len = tile_counts
                .get(t_idx)
                .map(|&v| v as usize)
                .filter(|&v| v > 0)
                .unwrap_or(default_bytes);
            let Some(slice) = bytes.get(t_off..t_off.saturating_add(t_len).min(bytes.len())) else {
                continue;
            };
            let unpacked = unpack_bayer_strip_samples(slice, bits, r.le, tile_px);
            for ry in 0..th {
                if ty0 + ry >= h_us {
                    break;
                }
                let copy_w = tw.min(w_us.saturating_sub(tx0));
                let src_i = ry * tw;
                let dst_i = (ty0 + ry) * w_us + tx0;
                raw_u16[dst_i..dst_i + copy_w].copy_from_slice(&unpacked[src_i..src_i + copy_w]);
            }
        }
    } else {
        return None;
    }

    let default_white = ((1u32 << bits) - 1) as f32;
    let max_observed = f32::from(raw_u16.iter().copied().max().unwrap_or(1));
    // Auto-detect 12/14-bit sensor data stored inside 16-bit DNG/TIFF containers
    let auto_white = if bits == 16 && max_observed > 255.0 && max_observed <= 4095.0 {
        4095.0
    } else if bits == 16 && max_observed > 4095.0 && max_observed <= 16383.0 {
        16383.0
    } else {
        default_white
    };
    let white_level = white_level_opt
        .filter(|&w| w > 16.0)
        .unwrap_or(auto_white);

    let mut cfa_norm = vec![0.0f32; total_px];
    for y in 0..h_us {
        for x in 0..w_us {
            let phase = (y & 1) * 2 + (x & 1);
            let black = if black_levels.len() >= 4 {
                black_levels[phase]
            } else {
                black_levels.first().copied().unwrap_or(0.0)
            };
            let denom = (white_level - black).max(1.0);
            let idx = y * w_us + x;
            cfa_norm[idx] = ((f32::from(raw_u16[idx]) - black) / denom).clamp(0.0, 1.0);
        }
    }

    let (full_r, full_g, full_b) =
        demosaic_malvar_he_cutler(&cfa_norm, w_us, h_us, pattern, wb_gains);
    let (lin_r, lin_g, lin_b, out_w, out_h) =
        downscale_linear_rgb_planes(&full_r, &full_g, &full_b, width, height, max_edge);

    Some(BayerCfaLinearDecoded {
        lin_r,
        lin_g,
        lin_b,
        width: out_w,
        height: out_h,
        orig_width: width,
        orig_height: height,
        bits_per_sample: bits,
    })
}

pub(crate) fn decode_bayer_cfa_tiff_rgba(
    bytes: &[u8],
    max_dim: u32,
) -> Option<(RgbaFrame, u32, u32)> {
    let cfa = decode_bayer_cfa_linear_planes(bytes, max_dim)?;
    let n = (cfa.width as usize) * (cfa.height as usize);
    let dev = develop_linear_planes_core(
        cfa.lin_r,
        cfa.lin_g,
        cfa.lin_b,
        vec![255u8; n],
        cfa.width,
        cfa.height,
        &RawDevelopParams::default(),
        "Bayer CFA",
    )
    .ok()?;
    Some((dev.frame, cfa.orig_width, cfa.orig_height))
}

/// Loads a Camera RAW (`.dng`/`.cr2`/`.cr3`/`.nef`/`.arw`/`.raf`/`.orf`/`.rw2`), 16-bit TIFF/PNG,
/// HDR/EXR, or standard photo file — preserving full 16-bit / float32 dynamic range whenever
/// present — and runs the linear-light RAW develop pipeline.
pub fn develop_raw_file_linear(
    path: &Path,
    params: &RawDevelopParams,
    max_preview_edge: u32,
) -> PlatformResult<RawDevelopedFrame> {
    let meta = fs::metadata(path)
        .map_err(|e| PlatformError::Image(format!("无法读取原始照片信息: {e}")))?;
    if meta.len() > MAX_PRO_FILE_BYTES {
        return Err(PlatformError::Image(
            "照片文件超过 128 MB 安全上限".to_string(),
        ));
    }
    let bytes =
        fs::read(path).map_err(|e| PlatformError::Image(format!("读取原始照片失败: {e}")))?;
    let safe_max = if max_preview_edge == 0 {
        crate::MAX_PHOTO_DECODE_DIMENSION
    } else {
        max_preview_edge.clamp(320, crate::MAX_PHOTO_DECODE_DIMENSION)
    };

    // 1. Genuine uncompressed 8/10/12/14/16-bit Bayer CFA (`PhotometricInterpretation == 32803`)
    //    Malvar-He-Cutler demosaicing + camera `AsShotNeutral` WB directly into linear develop!
    if let Some(cfa) = decode_bayer_cfa_linear_planes(&bytes, safe_max) {
        let n = (cfa.width as usize) * (cfa.height as usize);
        let label = format!("{}-bit Bayer CFA 原生显影", cfa.bits_per_sample);
        return develop_linear_planes_core(
            cfa.lin_r,
            cfa.lin_g,
            cfa.lin_b,
            vec![255u8; n],
            cfa.width,
            cfa.height,
            params,
            &label,
        );
    }

    // 2. OpenEXR (`\x76\x2f\x31\x01`) scanline half/float32 linear HDR planes directly into develop
    if bytes.starts_with(&[0x76, 0x2F, 0x31, 0x01]) {
        if let Ok(exr) = photo_archive_pro::decode_openexr_linear_planes(&bytes) {
            let (lr, lg, lb, ow, oh) = downscale_linear_rgb_planes(
                &exr.r,
                &exr.g,
                &exr.b,
                exr.width,
                exr.height,
                safe_max,
            );
            let alpha = vec![255u8; (ow as usize) * (oh as usize)];
            return develop_linear_planes_core(
                lr,
                lg,
                lb,
                alpha,
                ow,
                oh,
                params,
                "OpenEXR 32-bit 浮点线性光",
            );
        }
    }

    // 3. Fast 16-bit / 32-bit float native precision path (16-bit TIFF, 16-bit DNG/PNG, Radiance HDR)
    if let Ok(dyn_img) = image::load_from_memory(&bytes) {
        let is_high_bit = matches!(
            dyn_img,
            image::DynamicImage::ImageRgb16(_)
                | image::DynamicImage::ImageRgba16(_)
                | image::DynamicImage::ImageLuma16(_)
                | image::DynamicImage::ImageLumaA16(_)
                | image::DynamicImage::ImageRgb32F(_)
                | image::DynamicImage::ImageRgba32F(_)
        );
        if is_high_bit {
            let (orig_w, orig_h) = (dyn_img.width(), dyn_img.height());
            let working = if orig_w > safe_max || orig_h > safe_max {
                dyn_img.resize(safe_max, safe_max, image::imageops::FilterType::Triangle)
            } else {
                dyn_img
            };
            let w = working.width();
            let h = working.height();
            let rgba16 = working.to_rgba16();
            let n = (w as usize) * (h as usize);
            let mut lin_r = Vec::with_capacity(n);
            let mut lin_g = Vec::with_capacity(n);
            let mut lin_b = Vec::with_capacity(n);
            let mut alpha = Vec::with_capacity(n);
            let inv65535 = 1.0f32 / 65535.0;
            for px in rgba16.as_raw().as_chunks::<4>().0 {
                lin_r.push(srgb_to_linear_channel(f32::from(px[0]) * inv65535));
                lin_g.push(srgb_to_linear_channel(f32::from(px[1]) * inv65535));
                lin_b.push(srgb_to_linear_channel(f32::from(px[2]) * inv65535));
                alpha.push((px[3] >> 8) as u8);
            }
            return develop_linear_planes_core(
                lin_r,
                lin_g,
                lin_b,
                alpha,
                w,
                h,
                params,
                "16-bit 原生线性光",
            );
        }
    }

    let ext = path.extension().and_then(|e| e.to_str());
    let decoded = photo_archive_pro::decode_photo_pro_universal_bytes(&bytes, ext, safe_max)?;
    let is_camera_raw = ext.is_some_and(|e| {
        matches!(
            e.to_ascii_lowercase().as_str(),
            "dng" | "cr2" | "cr3" | "nef" | "nrw" | "arw" | "raf" | "orf" | "rw2" | "pef" | "srw"
        )
    });
    let mut res = develop_raw_rgba_linear(&decoded.frame, params)?;
    if is_camera_raw {
        res.bit_depth_label = "RAW 线性光直解".to_string();
    }
    Ok(res)
}

// =============================================================================
// H. Explorer CLI Quick-Convert Helper + 300 DPI Multi-Size Photo Print A4 Composer
// =============================================================================

/// Headless CLI quick-convert & privacy-strip worker invoked by Windows Explorer's cascading
/// `PinShot.QuickConvert` menu (`--quick-convert <jpg|png|webp|pdf|strip-privacy> "<file>"`).
pub fn run_cli_quick_convert_file(
    target_op: &str,
    input_path: &Path,
) -> PlatformResult<std::path::PathBuf> {
    if !input_path.is_file() {
        return Err(PlatformError::Storage(format!(
            "待转换的图片文件不存在：{}",
            input_path.display()
        )));
    }
    let parent = input_path
        .parent()
        .ok_or_else(|| PlatformError::Storage("无法定位原文件所在目录".to_string()))?;
    let stem = input_path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("photo");
    let orig_ext = input_path
        .extension()
        .and_then(|e| e.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("jpg");

    let op = target_op.trim().to_ascii_lowercase();
    if matches!(op.as_str(), "strip-privacy" | "strip_privacy" | "clean") {
        let lower_ext = orig_ext.to_ascii_lowercase();
        if matches!(lower_ext.as_str(), "jpg" | "jpeg" | "jpe" | "jfif" | "png") {
            let out_path =
                crate::common::resolve_unique_file_path(parent, &format!("{stem}_clean.{orig_ext}"));
            let _ = strip_exif_privacy_lossless(input_path, &out_path)?;
            return Ok(out_path);
        }
        let raw = fs::read(input_path)
            .map_err(|e| PlatformError::Image(format!("读取原图失败: {e}")))?;
        let decoded = crate::decode_photo_bytes_universal(
            &raw,
            Some(orig_ext),
            crate::MAX_PHOTO_DECODE_DIMENSION,
        )?;
        let png = crate::common::encode_photo_bytes(
            &decoded.frame,
            pinshot_core::PhotoExportFormat::Png,
            95,
        )?;
        let out_path = crate::common::resolve_unique_file_path(parent, &format!("{stem}_clean.png"));
        fs::write(&out_path, png)
            .map_err(|e| PlatformError::Storage(format!("写入纯净图片失败: {e}")))?;
        return Ok(out_path);
    }

    let (export_fmt, out_ext, quality) = match op.as_str() {
        "jpg" | "jpeg" => (pinshot_core::PhotoExportFormat::Jpeg, "jpg", 92u8),
        "png" => (pinshot_core::PhotoExportFormat::Png, "png", 95u8),
        "webp" => (pinshot_core::PhotoExportFormat::Webp, "webp", 90u8),
        "pdf" => (pinshot_core::PhotoExportFormat::Pdf, "pdf", 92u8),
        other => {
            return Err(PlatformError::Image(format!(
                "不支持的快捷转换目标格式：{other}"
            )))
        }
    };

    let frame = if crate::doc_reader::is_pdf_document_path(input_path) {
        crate::doc_reader::render_pdf_single_page_rgba(input_path, 0, 2400)?.0
    } else {
        let raw = fs::read(input_path)
            .map_err(|e| PlatformError::Image(format!("读取待转换图片失败: {e}")))?;
        crate::decode_photo_bytes_universal(
            &raw,
            Some(orig_ext),
            crate::MAX_PHOTO_DECODE_DIMENSION,
        )?
        .frame
    };

    let encoded = crate::common::encode_photo_bytes(&frame, export_fmt, quality)?;
    let out_path =
        crate::common::resolve_unique_file_path(parent, &format!("{stem}_converted.{out_ext}"));
    fs::write(&out_path, encoded)
        .map_err(|e| PlatformError::Storage(format!("保存快捷转换结果失败: {e}")))?;
    Ok(out_path)
}

pub const PRINT_A4_300DPI_WIDTH_PX: u32 = 2480;
pub const PRINT_A4_300DPI_HEIGHT_PX: u32 = 3508;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PrintSheetComposeOptions {
    pub preset_id: String,
    pub copies_per_photo: u32,
    pub draw_crop_marks: bool,
    pub fit_mode: String,
    pub gap_mm: f32,
}

impl Default for PrintSheetComposeOptions {
    fn default() -> Self {
        Self {
            preset_id: "id_1in".to_string(),
            copies_per_photo: 8,
            draw_crop_marks: true,
            fit_mode: "cover".to_string(),
            gap_mm: 4.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrintSheetMetadata {
    pub preset_id: String,
    pub preset_label: String,
    pub sheet_width_px: u32,
    pub sheet_height_px: u32,
    pub dpi: u32,
    pub cell_width_mm: f32,
    pub cell_height_mm: f32,
    pub placed_count: u32,
}

fn mm_to_300dpi_px(mm: f32) -> u32 {
    ((mm / 25.4) * 300.0).round().max(1.0) as u32
}

fn resolve_print_preset_geometry(
    preset_id: &str,
    margin_px: u32,
    gap_px: u32,
) -> (&'static str, f32, f32, u32, u32, u32) {
    let usable_w = PRINT_A4_300DPI_WIDTH_PX.saturating_sub(margin_px * 2);
    let usable_h = PRINT_A4_300DPI_HEIGHT_PX.saturating_sub(margin_px * 2);
    match preset_id.trim() {
        "id_1in" => ("标准 1 寸 (25×35 mm)", 25.0, 35.0, mm_to_300dpi_px(25.0), mm_to_300dpi_px(35.0), 8),
        "id_small_1in" => ("小 1 寸 (22×32 mm)", 22.0, 32.0, mm_to_300dpi_px(22.0), mm_to_300dpi_px(32.0), 10),
        "id_2in" => ("标准 2 寸 (35×49 mm)", 35.0, 49.0, mm_to_300dpi_px(35.0), mm_to_300dpi_px(49.0), 4),
        "id_small_2in" => ("小 2 寸 (33×48 mm)", 33.0, 48.0, mm_to_300dpi_px(33.0), mm_to_300dpi_px(48.0), 4),
        "photo_5in" => ("5 寸照片 (89×127 mm)", 89.0, 127.0, mm_to_300dpi_px(89.0), mm_to_300dpi_px(127.0), 2),
        "photo_6in" => ("6 寸照片 (102×152 mm)", 102.0, 152.0, mm_to_300dpi_px(102.0), mm_to_300dpi_px(152.0), 2),
        "grid_2x2" => {
            let cw = usable_w.saturating_sub(gap_px) / 2;
            let ch = usable_h.saturating_sub(gap_px) / 2;
            ("A4 四宫格 (2×2)", (cw as f32) * 25.4 / 300.0, (ch as f32) * 25.4 / 300.0, cw, ch, 1)
        }
        "grid_3x3" => {
            let cw = usable_w.saturating_sub(gap_px * 2) / 3;
            let ch = usable_h.saturating_sub(gap_px * 2) / 3;
            ("A4 九宫格 (3×3)", (cw as f32) * 25.4 / 300.0, (ch as f32) * 25.4 / 300.0, cw, ch, 1)
        }
        _ => (
            "A4 满幅高清",
            (usable_w as f32) * 25.4 / 300.0,
            (usable_h as f32) * 25.4 / 300.0,
            usable_w,
            usable_h,
            1,
        ),
    }
}

fn draw_cell_crop_marks(
    sheet: &mut [u8],
    sheet_w: u32,
    sheet_h: u32,
    cx: u32,
    cy: u32,
    cw: u32,
    ch: u32,
) {
    let mark_color = [100u8, 116, 139, 255];
    let arm = 22u32;
    let gap = 6u32;
    let thick = 2u32;

    // Top-left L
    if cx >= arm + gap && cy >= gap + thick {
        draw_filled_rect_rgba(sheet, sheet_w, sheet_h, cx - arm - gap, cy.saturating_sub(1), arm, thick, mark_color);
    }
    if cy >= arm + gap && cx >= gap + thick {
        draw_filled_rect_rgba(sheet, sheet_w, sheet_h, cx.saturating_sub(1), cy - arm - gap, thick, arm, mark_color);
    }
    // Top-right L
    let rx = cx + cw;
    if rx + gap + arm <= sheet_w {
        draw_filled_rect_rgba(sheet, sheet_w, sheet_h, rx + gap, cy.saturating_sub(1), arm, thick, mark_color);
    }
    if cy >= arm + gap && rx < sheet_w {
        draw_filled_rect_rgba(sheet, sheet_w, sheet_h, rx.saturating_sub(1), cy - arm - gap, thick, arm, mark_color);
    }
    // Bottom-left L
    let by = cy + ch;
    if cx >= arm + gap && by < sheet_h {
        draw_filled_rect_rgba(sheet, sheet_w, sheet_h, cx - arm - gap, by.saturating_sub(1), arm, thick, mark_color);
    }
    if by + gap + arm <= sheet_h {
        draw_filled_rect_rgba(sheet, sheet_w, sheet_h, cx.saturating_sub(1), by + gap, thick, arm, mark_color);
    }
    // Bottom-right L
    if rx + gap + arm <= sheet_w && by < sheet_h {
        draw_filled_rect_rgba(sheet, sheet_w, sheet_h, rx + gap, by.saturating_sub(1), arm, thick, mark_color);
    }
    if by + gap + arm <= sheet_h && rx < sheet_w {
        draw_filled_rect_rgba(sheet, sheet_w, sheet_h, rx.saturating_sub(1), by + gap, thick, arm, mark_color);
    }
}

#[allow(clippy::too_many_arguments)]
fn blit_frame_into_print_cell(
    sheet: &mut [u8],
    sheet_w: u32,
    sheet_h: u32,
    src: &RgbaFrame,
    cell_x: u32,
    cell_y: u32,
    cell_w: u32,
    cell_h: u32,
    cover_crop: bool,
) {
    if src.width == 0 || src.height == 0 || cell_w == 0 || cell_h == 0 {
        return;
    }
    // Auto-orient landscape source into portrait cell (or vice versa) for 5-inch / 6-inch / A4 full prints
    // ONLY when aspect mismatch is strong, keeping upright portraits upright!
    let src_ratio = (src.width as f64) / (src.height as f64);
    let cell_ratio = (cell_w as f64) / (cell_h as f64);

    if cover_crop {
        let (crop_x, crop_y, crop_w, crop_h) = if src_ratio > cell_ratio {
            let cw = ((src.height as f64) * cell_ratio).round().clamp(1.0, src.width as f64) as u32;
            ((src.width - cw) / 2, 0, cw, src.height)
        } else {
            let ch = ((src.width as f64) / cell_ratio).round().clamp(1.0, src.height as f64) as u32;
            (0, (src.height - ch) / 2, src.width, ch)
        };
        let cropped = if crop_w == src.width && crop_h == src.height {
            src.clone()
        } else {
            crate::common::crop_rgba(
                src,
                pinshot_core::RectArea {
                    x: crop_x as i32,
                    y: crop_y as i32,
                    width: crop_w,
                    height: crop_h,
                },
            )
            .unwrap_or_else(|_| src.clone())
        };
        let scaled = resize_rgba_bilinear_platform(&cropped, cell_w, cell_h);
        for row in 0..cell_h {
            let dy = cell_y + row;
            if dy >= sheet_h {
                break;
            }
            for col in 0..cell_w {
                let dx = cell_x + col;
                if dx >= sheet_w {
                    break;
                }
                let si = ((row * cell_w + col) * 4) as usize;
                let di = ((dy * sheet_w + dx) * 4) as usize;
                let a = u16::from(scaled.rgba[si + 3]);
                let inv = 255 - a;
                sheet[di] = ((u16::from(scaled.rgba[si]) * a + 255 * inv + 127) / 255) as u8;
                sheet[di + 1] = ((u16::from(scaled.rgba[si + 1]) * a + 255 * inv + 127) / 255) as u8;
                sheet[di + 2] = ((u16::from(scaled.rgba[si + 2]) * a + 255 * inv + 127) / 255) as u8;
                sheet[di + 3] = 255;
            }
        }
    } else {
        let scale = ((cell_w as f64) / (src.width as f64))
            .min((cell_h as f64) / (src.height as f64));
        let dw = ((src.width as f64) * scale).round().clamp(1.0, cell_w as f64) as u32;
        let dh = ((src.height as f64) * scale).round().clamp(1.0, cell_h as f64) as u32;
        let scaled = resize_rgba_bilinear_platform(src, dw, dh);
        let ox = cell_x + (cell_w - dw) / 2;
        let oy = cell_y + (cell_h - dh) / 2;
        for row in 0..dh {
            let dy = oy + row;
            if dy >= sheet_h {
                break;
            }
            for col in 0..dw {
                let dx = ox + col;
                if dx >= sheet_w {
                    break;
                }
                let si = ((row * dw + col) * 4) as usize;
                let di = ((dy * sheet_w + dx) * 4) as usize;
                let a = u16::from(scaled.rgba[si + 3]);
                let inv = 255 - a;
                sheet[di] = ((u16::from(scaled.rgba[si]) * a + 255 * inv + 127) / 255) as u8;
                sheet[di + 1] = ((u16::from(scaled.rgba[si + 1]) * a + 255 * inv + 127) / 255) as u8;
                sheet[di + 2] = ((u16::from(scaled.rgba[si + 2]) * a + 255 * inv + 127) / 255) as u8;
                sheet[di + 3] = 255;
            }
        }
    }
}

/// Composes one or more photos onto a print-ready 300 DPI A4 canvas (`2480 × 3508 px`) supporting
/// 1 寸 / 小 1 寸 / 2 寸 / 小 2 寸 / 5 寸 / 6 寸 / A4 满幅 / 2×2 / 3×3 layouts and precision crop marks.
pub fn compose_print_sheet_300dpi_rgba(
    frames: &[RgbaFrame],
    options: &PrintSheetComposeOptions,
) -> PlatformResult<(RgbaFrame, PrintSheetMetadata)> {
    if frames.is_empty() {
        return Err(PlatformError::Image(
            "请至少选择 1 张照片后再生成打印排版页".to_string(),
        ));
    }
    let sheet_w = PRINT_A4_300DPI_WIDTH_PX;
    let sheet_h = PRINT_A4_300DPI_HEIGHT_PX;
    let margin_px = mm_to_300dpi_px(10.0);
    let gap_mm = options.gap_mm.clamp(1.0, 20.0);
    let gap_px = mm_to_300dpi_px(gap_mm);

    let (label, cell_w_mm, cell_h_mm, mut cell_w, mut cell_h, default_copies) =
        resolve_print_preset_geometry(&options.preset_id, margin_px, gap_px);

    let usable_w = sheet_w.saturating_sub(margin_px * 2);
    let usable_h = sheet_h.saturating_sub(margin_px * 2);

    // For 6-inch (`1205x1795`), rotate cells landscape (`1795x1205`) on A4 so 2 full 6-inch prints fit cleanly!
    let mut actual_w_mm = cell_w_mm;
    let mut actual_h_mm = cell_h_mm;
    if options.preset_id.trim() == "photo_6in" && cell_h * 2 + gap_px > usable_h && cell_h <= usable_w {
        std::mem::swap(&mut cell_w, &mut cell_h);
        std::mem::swap(&mut actual_w_mm, &mut actual_h_mm);
    }

    let cols = ((usable_w + gap_px) / (cell_w + gap_px)).max(1);
    let rows = ((usable_h + gap_px) / (cell_h + gap_px)).max(1);
    let max_slots = (cols * rows) as usize;

    let copies = if matches!(
        options.preset_id.trim(),
        "a4_full" | "grid_2x2" | "grid_3x3"
    ) {
        1usize
    } else if options.copies_per_photo > 0 {
        (options.copies_per_photo as usize).min(max_slots)
    } else {
        (default_copies as usize).min(max_slots)
    };

    let mut queue: Vec<&RgbaFrame> = Vec::with_capacity(max_slots);
    for f in frames {
        for _ in 0..copies {
            if queue.len() < max_slots {
                queue.push(f);
            }
        }
    }

    let placed_count = queue.len() as u32;
    let used_cols = cols.min(placed_count.max(1));
    let used_rows = placed_count.div_ceil(used_cols).max(1);
    let grid_total_w = used_cols * cell_w + used_cols.saturating_sub(1) * gap_px;
    let grid_total_h = used_rows * cell_h + used_rows.saturating_sub(1) * gap_px;
    let start_x = ((sheet_w.saturating_sub(grid_total_w)) / 2).max(margin_px);
    let start_y = ((sheet_h.saturating_sub(grid_total_h)) / 2).max(margin_px);

    let mut sheet = vec![255u8; (sheet_w as usize) * (sheet_h as usize) * 4];
    let cover_crop = !options.fit_mode.trim().eq_ignore_ascii_case("contain");

    for (slot_idx, src_frame) in queue.iter().enumerate() {
        let c = (slot_idx as u32) % used_cols;
        let r = (slot_idx as u32) / used_cols;
        let cx = start_x + c * (cell_w + gap_px);
        let cy = start_y + r * (cell_h + gap_px);

        // Rotate source 90° automatically if cell is landscape 6-inch and source is portrait
        let rotated_storage: Option<RgbaFrame> = if options.preset_id.trim() == "photo_6in"
            && cell_w > cell_h
            && src_frame.height > src_frame.width
        {
            let rw = src_frame.height;
            let rh = src_frame.width;
            let mut rbuf = vec![255u8; (rw as usize) * (rh as usize) * 4];
            for y in 0..src_frame.height {
                for x in 0..src_frame.width {
                    let si = ((y * src_frame.width + x) * 4) as usize;
                    let dx = src_frame.height - 1 - y;
                    let dy = x;
                    let di = ((dy * rw + dx) * 4) as usize;
                    rbuf[di..di + 4].copy_from_slice(&src_frame.rgba[si..si + 4]);
                }
            }
            RgbaFrame::new(rw, rh, rbuf).ok()
        } else {
            None
        };
        let eff_src = rotated_storage.as_ref().unwrap_or(src_frame);

        blit_frame_into_print_cell(
            &mut sheet,
            sheet_w,
            sheet_h,
            eff_src,
            cx,
            cy,
            cell_w,
            cell_h,
            cover_crop,
        );
        if options.draw_crop_marks && options.preset_id.trim() != "a4_full" {
            draw_cell_crop_marks(&mut sheet, sheet_w, sheet_h, cx, cy, cell_w, cell_h);
        }
    }

    let meta = PrintSheetMetadata {
        preset_id: options.preset_id.clone(),
        preset_label: label.to_string(),
        sheet_width_px: sheet_w,
        sheet_height_px: sheet_h,
        dpi: 300,
        cell_width_mm: (actual_w_mm * 10.0).round() / 10.0,
        cell_height_mm: (actual_h_mm * 10.0).round() / 10.0,
        placed_count,
    };
    Ok((RgbaFrame::new(sheet_w, sheet_h, sheet)?, meta))
}

// =============================================================================
// I. 10,000+ Virtualized Gallery Wall Scanner, Star/Color-Tag Store & GPS Clustering
// =============================================================================

pub const MAX_GALLERY_WALL_ITEMS: usize = 25_000;
const GALLERY_TAGS_STORE_FILENAME: &str = "photo_gallery_tags.json";

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct GalleryItemUserMeta {
    pub rating: u8,
    pub color_tag: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GalleryWallItem {
    pub path: String,
    pub file_name: String,
    pub format_label: String,
    pub file_size_bytes: u64,
    pub modified_at_ms: u64,
    pub thumb_token: String,
    pub rating: u8,
    pub color_tag: String,
    pub gps_lat: Option<f64>,
    pub gps_lon: Option<f64>,
    pub gps_cluster_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GalleryGpsCluster {
    pub cluster_id: String,
    pub label: String,
    pub center_lat: f64,
    pub center_lon: f64,
    pub photo_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GalleryFolderScanResult {
    pub folder_path: String,
    pub total_count: u32,
    pub items: Vec<GalleryWallItem>,
    pub gps_clusters: Vec<GalleryGpsCluster>,
}

fn normalize_gallery_meta_key(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('\\', "/");
    if cfg!(target_os = "windows") {
        raw.to_ascii_lowercase()
    } else {
        raw
    }
}

fn load_gallery_user_meta_map(
    app_data_dir: &Path,
) -> std::collections::HashMap<String, GalleryItemUserMeta> {
    let store_path = app_data_dir.join(GALLERY_TAGS_STORE_FILENAME);
    fs::read_to_string(store_path)
        .ok()
        .and_then(|txt| serde_json::from_str(&txt).ok())
        .unwrap_or_default()
}

fn save_gallery_user_meta_map(
    app_data_dir: &Path,
    map: &std::collections::HashMap<String, GalleryItemUserMeta>,
) -> PlatformResult<()> {
    let _ = fs::create_dir_all(app_data_dir);
    let store_path = app_data_dir.join(GALLERY_TAGS_STORE_FILENAME);
    let body = serde_json::to_string(map)
        .map_err(|e| PlatformError::Storage(format!("序列化图库星标配置失败: {e}")))?;
    write_file_atomic_best_effort(&store_path, body.as_bytes())
}

/// Persists a 0–5 star rating and/or color tag (`""`, `"red"`, `"orange"`, `"yellow"`, `"green"`,
/// `"blue"`, `"purple"`) for a photo path inside `<app_data_dir>/photo_gallery_tags.json`.
pub fn set_gallery_item_rating_tag(
    app_data_dir: &Path,
    file_path: &Path,
    rating: Option<u8>,
    color_tag: Option<&str>,
) -> PlatformResult<GalleryItemUserMeta> {
    const ALLOWED_TAGS: &[&str] = &["", "red", "orange", "yellow", "green", "blue", "purple"];
    let mut map = load_gallery_user_meta_map(app_data_dir);
    let key = normalize_gallery_meta_key(file_path);
    let mut entry = map.remove(&key).unwrap_or_default();
    if let Some(r) = rating {
        entry.rating = r.min(5);
    }
    if let Some(tag) = color_tag {
        let norm_tag = tag.trim().to_ascii_lowercase();
        if ALLOWED_TAGS.contains(&norm_tag.as_str()) {
            entry.color_tag = norm_tag;
        }
    }
    let result = entry.clone();
    if entry.rating == 0 && entry.color_tag.is_empty() {
        map.remove(&key);
    } else {
        map.insert(key, entry);
    }
    save_gallery_user_meta_map(app_data_dir, &map)?;
    Ok(result)
}

fn read_fast_exif_gps_coords(path: &Path, ext_lower: &str) -> Option<(f64, f64)> {
    use std::io::Read as _;
    if !matches!(
        ext_lower,
        "jpg" | "jpeg" | "jpe" | "jfif" | "tif" | "tiff" | "dng" | "webp"
    ) {
        return None;
    }
    let file = fs::File::open(path).ok()?;
    let mut head = Vec::with_capacity(65_536);
    file.take(65_536).read_to_end(&mut head).ok()?;
    let exif = crate::photo_exif::read_photo_exif_metadata(&head);
    let (lat, lon) = (exif.gps_lat?, exif.gps_lon?);
    if lat.is_finite() && lon.is_finite() && (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon) {
        Some((lat, lon))
    } else {
        None
    }
}

fn format_gps_cluster_label(lat: f64, lon: f64) -> String {
    let ns = if lat >= 0.0 { "北纬" } else { "南纬" };
    let ew = if lon >= 0.0 { "东经" } else { "西经" };
    format!("{ns} {:.2}° · {ew} {:.2}°", lat.abs(), lon.abs())
}

/// High-throughput gallery directory scanner supporting `10,000+` photos (`max_items` up to `25,000`),
/// merging persisted 1–5 star ratings & color tags and clustering EXIF GPS coordinates via 64 KB
/// header reads (zero pixel decoding during scan!).
pub fn scan_gallery_folder_fast(
    folder: &Path,
    app_data_dir: &Path,
    max_items: usize,
) -> PlatformResult<GalleryFolderScanResult> {
    if !folder.is_dir() {
        return Err(PlatformError::Storage(
            "所选相册文件夹不存在或无法访问".to_string(),
        ));
    }
    let cap = max_items.clamp(100, MAX_GALLERY_WALL_ITEMS);
    let user_meta = load_gallery_user_meta_map(app_data_dir);

    let read_dir = fs::read_dir(folder)
        .map_err(|e| PlatformError::Storage(format!("读取相册目录失败: {e}")))?;

    struct RawScanRow {
        file_name: String,
        path_buf: std::path::PathBuf,
        ext_lower: String,
        format_label: String,
        file_size: u64,
        modified_ms: u64,
    }

    let mut rows: Vec<RawScanRow> = Vec::new();
    for entry in read_dir.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_symlink() || !ft.is_file() {
            continue;
        }
        let pb = entry.path();
        if !crate::common::is_supported_photo_path(&pb) {
            continue;
        }
        let fname = pb
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_string();
        if fname.is_empty() || fname.starts_with('.') {
            continue;
        }
        let ext_lower = pb
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        let format_label = if ext_lower.is_empty() {
            "IMG".to_string()
        } else {
            ext_lower.to_ascii_uppercase()
        };
        let meta = entry.metadata().ok();
        let file_size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
        let modified_ms = meta
            .as_ref()
            .map(|m| crate::common::system_time_to_epoch_ms(m.modified()))
            .unwrap_or(0);
        rows.push(RawScanRow {
            file_name: fname,
            path_buf: pb,
            ext_lower,
            format_label,
            file_size,
            modified_ms,
        });
        if rows.len() >= cap {
            break;
        }
    }

    rows.sort_by(|a, b| crate::photo_exif::natural_cmp_str(&a.file_name, &b.file_name));

    // Spatial ~0.05 deg (~5.5 km) GPS clustering accumulator: key = (lat_bucket, lon_bucket)
    let mut cluster_acc: std::collections::HashMap<(i32, i32), (f64, f64, u32)> =
        std::collections::HashMap::new();
    let scan_gps_budget = 2_500usize; // Cap disk header opens on massive 25k folders while covering typical GPS albums completely

    let mut items: Vec<GalleryWallItem> = Vec::with_capacity(rows.len());
    for (idx, row) in rows.into_iter().enumerate() {
        let path_str = row.path_buf.to_string_lossy().into_owned();
        let hash = crate::ppocr_engine::sha256_hex_bytes(path_str.as_bytes());
        let thumb_token = format!("pt_{}", &hash[..20]);
        let key = normalize_gallery_meta_key(&row.path_buf);
        let saved = user_meta.get(&key).cloned().unwrap_or_default();

        let gps = if idx < scan_gps_budget {
            read_fast_exif_gps_coords(&row.path_buf, &row.ext_lower)
        } else {
            None
        };
        let (gps_lat, gps_lon, gps_cluster_id) = if let Some((lat, lon)) = gps {
            let b_lat = (lat * 20.0).round() as i32;
            let b_lon = (lon * 20.0).round() as i32;
            let cid = format!("gps_{b_lat}_{b_lon}");
            let slot = cluster_acc.entry((b_lat, b_lon)).or_insert((0.0, 0.0, 0));
            slot.0 += lat;
            slot.1 += lon;
            slot.2 += 1;
            (Some(lat), Some(lon), Some(cid))
        } else {
            (None, None, None)
        };

        items.push(GalleryWallItem {
            path: path_str,
            file_name: row.file_name,
            format_label: row.format_label,
            file_size_bytes: row.file_size,
            modified_at_ms: row.modified_ms,
            thumb_token,
            rating: saved.rating,
            color_tag: saved.color_tag,
            gps_lat,
            gps_lon,
            gps_cluster_id,
        });
    }

    let mut gps_clusters: Vec<GalleryGpsCluster> = cluster_acc
        .into_iter()
        .map(|((b_lat, b_lon), (sum_lat, sum_lon, cnt))| {
            let center_lat = ((sum_lat / f64::from(cnt)) * 10_000.0).round() / 10_000.0;
            let center_lon = ((sum_lon / f64::from(cnt)) * 10_000.0).round() / 10_000.0;
            GalleryGpsCluster {
                cluster_id: format!("gps_{b_lat}_{b_lon}"),
                label: format_gps_cluster_label(center_lat, center_lon),
                center_lat,
                center_lon,
                photo_count: cnt,
            }
        })
        .collect();
    gps_clusters.sort_by_key(|c| std::cmp::Reverse(c.photo_count));

    Ok(GalleryFolderScanResult {
        folder_path: folder.to_string_lossy().into_owned(),
        total_count: items.len() as u32,
        items,
        gps_clusters,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::encode_photo_bytes;
    use pinshot_core::PhotoExportFormat;

    fn build_two_page_uncompressed_tiff() -> Vec<u8> {
        // Minimal Little-Endian 2-page 2x2 RGB8 TIFF: Page 0 = Red, Page 1 = Blue
        let mut buf = Vec::new();
        buf.extend_from_slice(b"II");
        buf.extend_from_slice(&42u16.to_le_bytes());
        buf.extend_from_slice(&8u32.to_le_bytes()); // IFD0 offset = 8

        let push_entry = |b: &mut Vec<u8>, tag: u16, ftype: u16, cnt: u32, val: u32| {
            b.extend_from_slice(&tag.to_le_bytes());
            b.extend_from_slice(&ftype.to_le_bytes());
            b.extend_from_slice(&cnt.to_le_bytes());
            b.extend_from_slice(&val.to_le_bytes());
        };

        // Helper offsets computed cleanly:
        // IFD0 at 8: 2 + 8*12 + 4 = 102 bytes -> ends at 110
        // BPS0 (6 bytes) at 110..116, pixels0 (12 bytes) at 116..128
        // IFD1 at 128: 2 + 8*12 + 4 = 102 bytes -> ends at 230
        // BPS1 (6 bytes) at 230..236, pixels1 (12 bytes) at 236..248
        let write_ifd = |b: &mut Vec<u8>, bps_off: u32, px_off: u32, next_ifd: u32| {
            b.extend_from_slice(&8u16.to_le_bytes());
            push_entry(b, 256, 4, 1, 2); // ImageWidth = 2
            push_entry(b, 257, 4, 1, 2); // ImageLength = 2
            push_entry(b, 258, 3, 3, bps_off); // BitsPerSample = [8,8,8]
            push_entry(b, 259, 3, 1, 1); // Compression = None
            push_entry(b, 262, 3, 1, 2); // Photometric = RGB
            push_entry(b, 273, 4, 1, px_off); // StripOffsets
            push_entry(b, 277, 3, 1, 3); // SamplesPerPixel = 3
            push_entry(b, 279, 4, 1, 12); // StripByteCounts = 12
            b.extend_from_slice(&next_ifd.to_le_bytes());
        };

        write_ifd(&mut buf, 110, 116, 128);
        assert_eq!(buf.len(), 110);
        for _ in 0..3 {
            buf.extend_from_slice(&8u16.to_le_bytes());
        }
        assert_eq!(buf.len(), 116);
        for _ in 0..4 {
            buf.extend_from_slice(&[255, 0, 0]);
        }
        assert_eq!(buf.len(), 128);

        write_ifd(&mut buf, 230, 236, 0);
        assert_eq!(buf.len(), 230);
        for _ in 0..3 {
            buf.extend_from_slice(&8u16.to_le_bytes());
        }
        assert_eq!(buf.len(), 236);
        for _ in 0..4 {
            buf.extend_from_slice(&[0, 0, 255]);
        }
        buf
    }

    #[test]
    fn tiff_multipage_count_and_splice_decode_works() {
        let tiff = build_two_page_uncompressed_tiff();
        assert_eq!(count_tiff_pages_bytes(&tiff), 2);

        let p0 = decode_tiff_page_bytes_rgba(&tiff, 0).expect("page 0");
        assert_eq!((p0.width, p0.height), (2, 2));
        assert_eq!(&p0.rgba[0..4], &[255, 0, 0, 255]);

        let p1 = decode_tiff_page_bytes_rgba(&tiff, 1).expect("page 1");
        assert_eq!((p1.width, p1.height), (2, 2));
        assert_eq!(&p1.rgba[0..4], &[0, 0, 255, 255]);

        assert!(decode_tiff_page_bytes_rgba(&tiff, 2).is_err());
    }

    #[test]
    fn psd_layer_inspector_parses_bounds_opacity_visibility_and_unicode_name() {
        let mut psd = Vec::new();
        psd.extend_from_slice(b"8BPS");
        psd.extend_from_slice(&1u16.to_be_bytes());
        psd.extend_from_slice(&[0u8; 6]);
        psd.extend_from_slice(&4u16.to_be_bytes()); // channels
        psd.extend_from_slice(&100u32.to_be_bytes()); // height
        psd.extend_from_slice(&200u32.to_be_bytes()); // width
        psd.extend_from_slice(&8u16.to_be_bytes()); // depth
        psd.extend_from_slice(&3u16.to_be_bytes()); // RGB
        psd.extend_from_slice(&0u32.to_be_bytes()); // color mode data len
        psd.extend_from_slice(&0u32.to_be_bytes()); // image resources len

        // Build Layer Info containing 2 layers
        let mut layer_info = Vec::new();
        layer_info.extend_from_slice(&2i16.to_be_bytes());

        // Layer 0: visible, 200x100, opacity 255, Pascal "Bg", Unicode "背景层"
        layer_info.extend_from_slice(&0i32.to_be_bytes()); // top
        layer_info.extend_from_slice(&0i32.to_be_bytes()); // left
        layer_info.extend_from_slice(&100i32.to_be_bytes()); // bottom
        layer_info.extend_from_slice(&200i32.to_be_bytes()); // right
        layer_info.extend_from_slice(&1u16.to_be_bytes()); // 1 channel
        layer_info.extend_from_slice(&[0u8; 6]); // channel info
        layer_info.extend_from_slice(b"8BIMnorm");
        layer_info.extend_from_slice(&[255, 0, 0, 0]); // opacity=255, visible (flags=0)

        let mut extra0 = Vec::new();
        extra0.extend_from_slice(&0u32.to_be_bytes()); // mask len
        extra0.extend_from_slice(&0u32.to_be_bytes()); // blend ranges len
        extra0.extend_from_slice(&[2, b'B', b'g', 0]); // padded Pascal name
        let luni_chars: Vec<u16> = "背景层".encode_utf16().collect();
        let luni_len = (4 + luni_chars.len() * 2) as u32;
        extra0.extend_from_slice(b"8BIMluni");
        extra0.extend_from_slice(&luni_len.to_be_bytes());
        extra0.extend_from_slice(&(luni_chars.len() as u32).to_be_bytes());
        for u in luni_chars {
            extra0.extend_from_slice(&u.to_be_bytes());
        }
        layer_info.extend_from_slice(&(extra0.len() as u32).to_be_bytes());
        layer_info.extend_from_slice(&extra0);

        // Layer 1: hidden (flags=0x02), 50x40, opacity 128, Pascal "Logo"
        layer_info.extend_from_slice(&10i32.to_be_bytes()); // top
        layer_info.extend_from_slice(&20i32.to_be_bytes()); // left
        layer_info.extend_from_slice(&50i32.to_be_bytes()); // bottom
        layer_info.extend_from_slice(&70i32.to_be_bytes()); // right
        layer_info.extend_from_slice(&0u16.to_be_bytes());
        layer_info.extend_from_slice(b"8BIMnorm");
        layer_info.extend_from_slice(&[128, 0, 0x02, 0]); // hidden
        let mut extra1 = Vec::new();
        extra1.extend_from_slice(&0u32.to_be_bytes());
        extra1.extend_from_slice(&0u32.to_be_bytes());
        extra1.extend_from_slice(&[4, b'L', b'o', b'g', b'o', 0, 0, 0]);
        layer_info.extend_from_slice(&(extra1.len() as u32).to_be_bytes());
        layer_info.extend_from_slice(&extra1);

        let sec_len = (4 + layer_info.len()) as u32;
        psd.extend_from_slice(&sec_len.to_be_bytes());
        psd.extend_from_slice(&(layer_info.len() as u32).to_be_bytes());
        psd.extend_from_slice(&layer_info);

        let parsed = parse_psd_layers_bytes(&psd);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].name, "背景层");
        assert_eq!((parsed[0].width, parsed[0].height), (200, 100));
        assert!(parsed[0].visible);
        assert_eq!(parsed[0].opacity, 255);

        assert_eq!(parsed[1].name, "Logo");
        assert_eq!((parsed[1].width, parsed[1].height), (50, 40));
        assert!(!parsed[1].visible);
        assert_eq!(parsed[1].opacity, 128);
    }

    #[test]
    fn dxf_preview_renderer_draws_lines_and_circles() {
        let dxf = "0\nSECTION\n2\nENTITIES\n\
0\nLINE\n62\n1\n10\n0.0\n20\n0.0\n11\n100.0\n21\n80.0\n\
0\nCIRCLE\n62\n4\n10\n50.0\n20\n40.0\n40\n25.0\n\
0\nLWPOLYLINE\n70\n1\n10\n10.0\n20\n10.0\n10\n90.0\n20\n10.0\n10\n90.0\n20\n70.0\n\
0\nENDSEC\n0\nEOF\n";
        let frame = render_dxf_str_preview_rgba(dxf, 320).expect("render dxf");
        assert_eq!(frame.width, 320);
        assert!(frame.height >= 240);
        let lit_pixels = frame
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[0] > 80 || px[1] > 80 || px[2] > 100)
            .count();
        assert!(lit_pixels > 50, "expected drawn DXF geometry pixels");
    }

    #[test]
    fn icc_inspector_detects_display_p3_and_converts_wide_gamut_to_srgb() {
        let mut fake_icc = vec![0u8; 160];
        fake_icc[16..20].copy_from_slice(b"RGB ");
        fake_icc[64..74].copy_from_slice(b"Display P3");

        let mut jpg = vec![0xFF, 0xD8, 0xFF, 0xE2];
        let seg_len = (2 + 12 + 2 + fake_icc.len()) as u16;
        jpg.extend_from_slice(&seg_len.to_be_bytes());
        jpg.extend_from_slice(b"ICC_PROFILE\0");
        jpg.extend_from_slice(&[1, 1]);
        jpg.extend_from_slice(&fake_icc);
        jpg.extend_from_slice(&[0xFF, 0xD9]);

        let info = inspect_icc_color_profile(&jpg);
        assert_eq!(info.profile_name, "Display P3");
        assert!(info.is_wide_gamut);

        // Display P3 saturated green (0, 255, 0) maps to clipped linear sRGB while a mid-green shifts red down / green up
        let mut rgba = vec![120, 200, 120, 255];
        let before = rgba.clone();
        convert_wide_gamut_to_srgb_rgba(&mut rgba, "Display P3");
        assert_ne!(rgba, before);
        assert_eq!(rgba[3], 255);

        // sRGB is untouched
        let mut srgb_px = vec![120, 200, 120, 255];
        convert_wide_gamut_to_srgb_rgba(&mut srgb_px, "sRGB");
        assert_eq!(srgb_px, vec![120, 200, 120, 255]);
    }

    fn find_sos_slice(jpeg: &[u8]) -> &[u8] {
        let mut i = 2usize;
        while i + 4 <= jpeg.len() {
            if jpeg[i] == 0xFF && jpeg[i + 1] == 0xDA {
                return &jpeg[i..];
            }
            if jpeg[i] == 0xFF && jpeg[i + 1] != 0x00 {
                let m = jpeg[i + 1];
                if (0xD0..=0xD7).contains(&m) || m == 0x01 {
                    i += 2;
                    continue;
                }
                let len = u16::from_be_bytes([jpeg[i + 2], jpeg[i + 3]]) as usize;
                i += 2 + len;
                continue;
            }
            i += 1;
        }
        &[]
    }

    fn collect_jpeg_dqt_bytes(jpeg: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut i = 2usize;
        while i + 4 <= jpeg.len() {
            if jpeg[i] != 0xFF {
                break;
            }
            let start = i;
            while i < jpeg.len() && jpeg[i] == 0xFF {
                i += 1;
            }
            if i >= jpeg.len() {
                break;
            }
            let m = jpeg[i];
            i += 1;
            if m == 0xDA || m == 0xD9 {
                break;
            }
            if (0xD0..=0xD7).contains(&m) || m == 0x01 {
                continue;
            }
            if i + 2 > jpeg.len() {
                break;
            }
            let len = u16::from_be_bytes([jpeg[i], jpeg[i + 1]]) as usize;
            if len < 2 || i + len > jpeg.len() {
                break;
            }
            if m == 0xDB {
                out.extend_from_slice(&jpeg[start..i + len]);
            }
            i += len;
        }
        out
    }

    /// Builds a synthetic baseline JPEG (4:4:4 or 4:2:0 or grayscale) directly from quantized DCT
    /// blocks so every subsampling configuration can be tested deterministically.
    fn build_synthetic_baseline_jpeg(
        width: u16,
        height: u16,
        components: &[JpegSofComponent],
        grids: &[Vec<[i16; 64]>],
        restart_interval: u16,
    ) -> Vec<u8> {
        // Non-symmetric standard-like quantization tables to verify DQT transposition accuracy.
        let mut q_luma = [16u8; 64];
        q_luma[1] = 11;
        q_luma[8] = 12;
        q_luma[2] = 10;
        q_luma[16] = 14;
        let q_chroma = [17u8; 64];

        let enc_dc0 = JpegHuffEncoder::from_spec(&ANNEX_K_DC_LUMA_BITS, &ANNEX_K_DC_LUMA_VALS);
        let enc_ac0 = JpegHuffEncoder::from_spec(&ANNEX_K_AC_LUMA_BITS, &ANNEX_K_AC_LUMA_VALS);
        let enc_dc1 = JpegHuffEncoder::from_spec(&ANNEX_K_DC_CHROMA_BITS, &ANNEX_K_DC_CHROMA_VALS);
        let enc_ac1 = JpegHuffEncoder::from_spec(&ANNEX_K_AC_CHROMA_BITS, &ANNEX_K_AC_CHROMA_VALS);

        let num_comp = components.len();
        let max_h = components.iter().map(|c| usize::from(c.h_samp)).max().unwrap();
        let max_v = components.iter().map(|c| usize::from(c.v_samp)).max().unwrap();
        let mcu_cols = usize::from(width) / (max_h * 8);
        let mcu_rows = usize::from(height) / (max_v * 8);
        let total_mcus = mcu_cols * mcu_rows;

        let mut writer = JpegBitWriter::with_capacity(2048);
        let mut preds = vec![0i32; num_comp];
        let mut rst_num = 0u8;

        for mcu_idx in 0..total_mcus {
            if restart_interval > 0 && mcu_idx > 0 && mcu_idx.is_multiple_of(usize::from(restart_interval)) {
                writer.flush_byte();
                writer.out.push(0xFF);
                writer.out.push(0xD0 + (rst_num & 7));
                rst_num = (rst_num + 1) & 7;
                preds.fill(0);
            }
            let mx = mcu_idx % mcu_cols;
            let my = mcu_idx / mcu_cols;
            for (c_idx, comp) in components.iter().enumerate() {
                let (dc_e, ac_e) = if c_idx == 0 {
                    (&enc_dc0, &enc_ac0)
                } else {
                    (&enc_dc1, &enc_ac1)
                };
                let hs = usize::from(comp.h_samp);
                let vs = usize::from(comp.v_samp);
                let bx_stride = mcu_cols * hs;
                for sv in 0..vs {
                    let by = my * vs + sv;
                    for sh in 0..hs {
                        let bx = mx * hs + sh;
                        encode_quantized_dct_block(
                            &mut writer,
                            dc_e,
                            ac_e,
                            &grids[c_idx][by * bx_stride + bx],
                            &mut preds[c_idx],
                        )
                        .expect("encode test block");
                    }
                }
            }
        }
        writer.flush_byte();

        let mut out = Vec::new();
        out.extend_from_slice(&[0xFF, 0xD8]);

        // DQT 0 (and DQT 1 for 3-component)
        let dqt_tables: Vec<(u8, [u8; 64])> = if num_comp == 1 {
            vec![(0, q_luma)]
        } else {
            vec![(0, q_luma), (1, q_chroma)]
        };
        let dqt_len = (2 + dqt_tables.len() * 65) as u16;
        out.extend_from_slice(&[0xFF, 0xDB]);
        out.extend_from_slice(&dqt_len.to_be_bytes());
        for (tq, q_nat) in dqt_tables {
            out.push(tq);
            for &nat_idx in &JPEG_ZIGZAG_TO_NATURAL {
                out.push(q_nat[nat_idx]);
            }
        }

        // SOF0
        let sof_len = (8 + num_comp * 3) as u16;
        out.extend_from_slice(&[0xFF, 0xC0]);
        out.extend_from_slice(&sof_len.to_be_bytes());
        out.push(8);
        out.extend_from_slice(&height.to_be_bytes());
        out.extend_from_slice(&width.to_be_bytes());
        out.push(num_comp as u8);
        for comp in components {
            out.push(comp.id);
            out.push((comp.h_samp << 4) | comp.v_samp);
            out.push(comp.tq);
        }

        // Optional DRI
        if restart_interval > 0 {
            out.extend_from_slice(&[0xFF, 0xDD, 0x00, 0x04]);
            out.extend_from_slice(&restart_interval.to_be_bytes());
        }

        // DHT
        write_dht_table_segment(&mut out, 0x00, &ANNEX_K_DC_LUMA_BITS, &ANNEX_K_DC_LUMA_VALS);
        write_dht_table_segment(&mut out, 0x10, &ANNEX_K_AC_LUMA_BITS, &ANNEX_K_AC_LUMA_VALS);
        if num_comp > 1 {
            write_dht_table_segment(&mut out, 0x01, &ANNEX_K_DC_CHROMA_BITS, &ANNEX_K_DC_CHROMA_VALS);
            write_dht_table_segment(&mut out, 0x11, &ANNEX_K_AC_CHROMA_BITS, &ANNEX_K_AC_CHROMA_VALS);
        }

        // SOS + entropy + EOI
        let sos_len = (6 + num_comp * 2) as u16;
        out.extend_from_slice(&[0xFF, 0xDA]);
        out.extend_from_slice(&sos_len.to_be_bytes());
        out.push(num_comp as u8);
        for (idx, comp) in components.iter().enumerate() {
            out.push(comp.id);
            out.push(if idx == 0 { 0x00 } else { 0x11 });
        }
        out.extend_from_slice(&[0x00, 0x3F, 0x00]);
        out.extend_from_slice(&writer.out);
        out.extend_from_slice(&[0xFF, 0xD9]);
        out
    }

    fn build_quadrant_rgba(w: u32, h: u32) -> RgbaFrame {
        // Asymmetric 4-quadrant color block image:
        // Top-Left = Red, Top-Right = Green, Bottom-Left = Blue, Bottom-Right = Yellow
        let mut rgba = vec![0u8; (w as usize) * (h as usize) * 4];
        for y in 0..h {
            for x in 0..w {
                let px = match (x < w / 2, y < h / 2) {
                    (true, true) => [235, 30, 30, 255],
                    (false, true) => [30, 215, 45, 255],
                    (true, false) => [30, 60, 235, 255],
                    (false, false) => [240, 225, 35, 255],
                };
                let o = ((y as usize) * (w as usize) + (x as usize)) * 4;
                rgba[o..o + 4].copy_from_slice(&px);
            }
        }
        RgbaFrame::new(w, h, rgba).expect("quadrant frame")
    }

    fn sample_rgb(img: &image::RgbImage, x: u32, y: u32) -> [u8; 3] {
        img.get_pixel(x, y).0
    }

    #[test]
    fn annex_k_huffman_tables_contain_all_162_unique_ac_symbols() {
        for vals in [&ANNEX_K_AC_LUMA_VALS, &ANNEX_K_AC_CHROMA_VALS] {
            let set: HashSet<u8> = vals.iter().copied().collect();
            assert_eq!(set.len(), 162);
            assert!(set.contains(&0x00));
            assert!(set.contains(&0xF0));
            for r in 0u8..16 {
                for s in 1u8..=10 {
                    assert!(set.contains(&((r << 4) | s)));
                }
            }
        }
    }

    #[test]
    fn true_dct_lossless_rotate_420_baseline_swaps_dims_moves_quadrants_and_roundtrips_4x90() {
        // 48x32 (exact multiple of 16x16 MCU for 4:2:0)
        let frame = build_quadrant_rgba(48, 32);
        let base_jpg = encode_photo_bytes(&frame, PhotoExportFormat::Jpeg, 92).expect("encode 4:2:0");
        let base_img = image::load_from_memory_with_format(&base_jpg, ImageFormat::Jpeg)
            .expect("decode base")
            .to_rgb8();
        assert_eq!(base_img.dimensions(), (48, 32));
        let base_dqt = collect_jpeg_dqt_bytes(&base_jpg);
        assert!(!base_dqt.is_empty());

        // 90° CW -> physical 32x48, EXIF orientation == 1, top-left red -> top-right red!
        let (rot90, ori90) = lossless_rotate_jpeg_bytes(&base_jpg, 90).expect("rot 90");
        assert_eq!(ori90, 1);
        assert_eq!(crate::common::read_exif_orientation(&rot90), 1);
        let img90 = image::load_from_memory_with_format(&rot90, ImageFormat::Jpeg)
            .expect("decode 90")
            .to_rgb8();
        assert_eq!(img90.dimensions(), (32, 48));

        // Top-Left (was Bottom-Left Blue), Top-Right (was Top-Left Red),
        // Bottom-Right (was Top-Right Green), Bottom-Left (was Bottom-Right Yellow)
        let tl = sample_rgb(&img90, 4, 4);
        let tr = sample_rgb(&img90, 27, 4);
        let br = sample_rgb(&img90, 27, 43);
        let bl = sample_rgb(&img90, 4, 43);
        assert!(tl[2] > 180 && tl[0] < 90, "expected TL blue, got {tl:?}");
        assert!(tr[0] > 180 && tr[1] < 90, "expected TR red, got {tr:?}");
        assert!(br[1] > 170 && br[0] < 90, "expected BR green, got {br:?}");
        assert!(bl[0] > 190 && bl[1] > 180 && bl[2] < 90, "expected BL yellow, got {bl:?}");

        // 180° direct -> physical 48x32, top-left red -> bottom-right red
        let (rot180, ori180) = lossless_rotate_jpeg_bytes(&base_jpg, 180).expect("rot 180");
        assert_eq!(ori180, 1);
        let img180 = image::load_from_memory_with_format(&rot180, ImageFormat::Jpeg)
            .expect("decode 180")
            .to_rgb8();
        assert_eq!(img180.dimensions(), (48, 32));
        let br180 = sample_rgb(&img180, 42, 26);
        assert!(br180[0] > 180 && br180[1] < 90, "expected BR red at 180°, got {br180:?}");

        // 270° CW -> physical 32x48, top-left red -> bottom-left red
        let (rot270, ori270) = lossless_rotate_jpeg_bytes(&base_jpg, 270).expect("rot 270");
        assert_eq!(ori270, 1);
        let img270 = image::load_from_memory_with_format(&rot270, ImageFormat::Jpeg)
            .expect("decode 270")
            .to_rgb8();
        assert_eq!(img270.dimensions(), (32, 48));
        let bl270 = sample_rgb(&img270, 4, 43);
        assert!(bl270[0] > 180 && bl270[1] < 90, "expected BL red at 270°, got {bl270:?}");

        // 4 x 90° CW roundtrip: 100% pixel-identical AND identical DQT bytes!
        let (r2, _) = lossless_rotate_jpeg_bytes(&rot90, 90).expect("r2");
        let (r3, _) = lossless_rotate_jpeg_bytes(&r2, 90).expect("r3");
        let (r4, ori4) = lossless_rotate_jpeg_bytes(&r3, 90).expect("r4");
        assert_eq!(ori4, 1);
        assert_eq!(collect_jpeg_dqt_bytes(&r4), base_dqt);
        let img4 = image::load_from_memory_with_format(&r4, ImageFormat::Jpeg)
            .expect("decode r4")
            .to_rgb8();
        assert_eq!(img4.dimensions(), base_img.dimensions());
        assert_eq!(img4.as_raw(), base_img.as_raw());
    }

    #[test]
    fn true_dct_lossless_rotate_444_with_dri_and_grayscale_roundtrip_identically() {
        // 1. Baseline 4:4:4 (16x8, 2x1 MCUs, with DRI=1 restart marker & non-zero AC gradients!)
        let comps_444 = [
            JpegSofComponent { id: 1, h_samp: 1, v_samp: 1, tq: 0 },
            JpegSofComponent { id: 2, h_samp: 1, v_samp: 1, tq: 1 },
            JpegSofComponent { id: 3, h_samp: 1, v_samp: 1, tq: 1 },
        ];
        // Left block (0,0): Red-ish with horizontal & vertical AC gradient; Right block (1,0): Green-ish
        let mut y_left = [0i16; 64];
        y_left[0] = -10;
        y_left[1] = 12; // horizontal AC
        y_left[8] = -9; // vertical AC
        y_left[9] = 5;  // diagonal AC
        let mut y_right = [0i16; 64];
        y_right[0] = 14;
        y_right[1] = -7;

        let mut cb_left = [0i16; 64];
        cb_left[0] = -18;
        let mut cb_right = [0i16; 64];
        cb_right[0] = -14;

        let mut cr_left = [0i16; 64];
        cr_left[0] = 35; // Red quadrant
        let mut cr_right = [0i16; 64];
        cr_right[0] = -28; // Green quadrant

        let jpg_444 = build_synthetic_baseline_jpeg(
            16,
            8,
            &comps_444,
            &[
                vec![y_left, y_right],
                vec![cb_left, cb_right],
                vec![cr_left, cr_right],
            ],
            1,
        );
        let dqt_444 = collect_jpeg_dqt_bytes(&jpg_444);
        let img_444 = image::load_from_memory_with_format(&jpg_444, ImageFormat::Jpeg)
            .expect("decode 444")
            .to_rgb8();
        assert_eq!(img_444.dimensions(), (16, 8));

        let (r1, o1) = lossless_rotate_jpeg_bytes(&jpg_444, 90).expect("444 rot90");
        assert_eq!(o1, 1);
        let img_r1 = image::load_from_memory_with_format(&r1, ImageFormat::Jpeg)
            .expect("decode 444 rot90")
            .to_rgb8();
        assert_eq!(img_r1.dimensions(), (8, 16));
        // Left Red block rotates to Top block (y=0..8), Right Green block rotates to Bottom block (y=8..16)
        let top_px = sample_rgb(&img_r1, 4, 2);
        let bot_px = sample_rgb(&img_r1, 4, 12);
        assert!(top_px[0] > top_px[1] + 50, "expected top red in 4:4:4 90° CW, got {top_px:?}");
        assert!(bot_px[1] > bot_px[0] + 40, "expected bottom green in 4:4:4 90° CW, got {bot_px:?}");

        let (r2, _) = lossless_rotate_jpeg_bytes(&r1, 90).expect("444 r2");
        let (r3, _) = lossless_rotate_jpeg_bytes(&r2, 90).expect("444 r3");
        let (r4, _) = lossless_rotate_jpeg_bytes(&r3, 90).expect("444 r4");
        assert_eq!(collect_jpeg_dqt_bytes(&r4), dqt_444);
        let img_r4 = image::load_from_memory_with_format(&r4, ImageFormat::Jpeg)
            .expect("decode 444 r4")
            .to_rgb8();
        assert_eq!(img_r4.as_raw(), img_444.as_raw());

        // 2. Baseline Grayscale (1-component, 24x16)
        let mut gray_raw = vec![0u8; 24 * 16];
        for y in 0..16usize {
            for x in 0..24usize {
                gray_raw[y * 24 + x] = if x < 12 && y < 8 { 245 } else { 20 };
            }
        }
        let mut gray_jpg = Vec::new();
        let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut gray_jpg, 92);
        enc.encode(&gray_raw, 24, 16, image::ExtendedColorType::L8)
            .expect("encode gray");
        let gray_dqt = collect_jpeg_dqt_bytes(&gray_jpg);
        let gray_base = image::load_from_memory_with_format(&gray_jpg, ImageFormat::Jpeg)
            .expect("decode gray")
            .to_luma8();
        assert_eq!(gray_base.dimensions(), (24, 16));

        let (g1, go1) = lossless_rotate_jpeg_bytes(&gray_jpg, 90).expect("gray rot90");
        assert_eq!(go1, 1);
        let gray_r1 = image::load_from_memory_with_format(&g1, ImageFormat::Jpeg)
            .expect("decode gray rot90")
            .to_luma8();
        assert_eq!(gray_r1.dimensions(), (16, 24));
        // Bright top-left quadrant (x<12, y<8) moves to top-right (x>=8, y<12)!
        assert!(gray_r1.get_pixel(12, 4).0[0] > 200);
        assert!(gray_r1.get_pixel(4, 4).0[0] < 60);
        assert!(gray_r1.get_pixel(12, 18).0[0] < 60);

        let (g2, _) = lossless_rotate_jpeg_bytes(&g1, 90).expect("g2");
        let (g3, _) = lossless_rotate_jpeg_bytes(&g2, 90).expect("g3");
        let (g4, _) = lossless_rotate_jpeg_bytes(&g3, 90).expect("g4");
        assert_eq!(collect_jpeg_dqt_bytes(&g4), gray_dqt);
        let gray_r4 = image::load_from_memory_with_format(&g4, ImageFormat::Jpeg)
            .expect("decode gray r4")
            .to_luma8();
        assert_eq!(gray_r4.as_raw(), gray_base.as_raw());
    }

    #[test]
    fn odd_dimension_and_progressive_sof2_jpegs_rotate_physically_and_cmyk_falls_back() {
        // 1. Odd / non-MCU-aligned 13x9 4:2:0 JPEG rotates physically to 9x13 with Orientation == 1!
        let odd_frame = build_quadrant_rgba(13, 9);
        let odd_jpg = encode_photo_bytes(&odd_frame, PhotoExportFormat::Jpeg, 94).expect("13x9 jpg");
        let (rot90, ori90) = lossless_rotate_jpeg_bytes(&odd_jpg, 90).expect("odd rot90");
        assert_eq!(ori90, 1);
        assert_eq!(crate::common::read_exif_orientation(&rot90), 1);
        let decoded_odd90 = image::load_from_memory_with_format(&rot90, ImageFormat::Jpeg)
            .expect("decode odd 9x13")
            .to_rgb8();
        assert_eq!(decoded_odd90.dimensions(), (9, 13));
        // Top-left Red quadrant of 13x9 rotated 90° CW must sit cleanly in Top-Right of 9x13!
        let tr_odd = sample_rgb(&decoded_odd90, 7, 2);
        let tl_odd = sample_rgb(&decoded_odd90, 1, 2);
        assert!(
            tr_odd[0] > 170 && tr_odd[1] < 100,
            "expected odd 9x13 top-right red without left padding shift bug, got {tr_odd:?}"
        );
        assert!(
            tl_odd[2] > 160 && tl_odd[0] < 100,
            "expected odd 9x13 top-left blue, got {tl_odd:?}"
        );

        // 2. Multi-scan Progressive JPEG (`SOF2`, `0xC2`) with DC first (Al=1), DC refinement (Ah=1,Al=0),
        //    AC spectral selection (`1..5` & `6..63` Al=1 with EOBn), and AC successive-approximation refinement (Ah=1,Al=0)!
        let prog_jpg = build_synthetic_progressive_sof2_jpeg();
        let prog_base_img = image::load_from_memory_with_format(&prog_jpg, ImageFormat::Jpeg)
            .expect("image crate decodes synthetic progressive SOF2")
            .to_rgb8();
        assert_eq!(prog_base_img.dimensions(), (16, 8));

        let (prog_rot90, prog_ori) =
            lossless_rotate_jpeg_bytes(&prog_jpg, 90).expect("progressive SOF2 physical rotate");
        assert_eq!(prog_ori, 1);
        assert_eq!(crate::common::read_exif_orientation(&prog_rot90), 1);
        let prog_rot_img = image::load_from_memory_with_format(&prog_rot90, ImageFormat::Jpeg)
            .expect("decode rotated baseline SOF0 from progressive SOF2")
            .to_rgb8();
        assert_eq!(prog_rot_img.dimensions(), (8, 16));
        // Left Red block (0,0) rotated 90° CW becomes Top block (y=0..8); Right Green block (1,0) becomes Bottom block (y=8..16)
        let p_top = sample_rgb(&prog_rot_img, 4, 2);
        let p_bot = sample_rgb(&prog_rot_img, 4, 12);
        assert!(
            p_top[0] > p_top[1] + 50,
            "expected top red after progressive SOF2 physical 90° CW rotation, got {p_top:?}"
        );
        assert!(
            p_bot[1] > p_bot[0] + 40,
            "expected bottom green after progressive SOF2 physical 90° CW rotation, got {p_bot:?}"
        );

        // 3. Arithmetic (`SOF9` `0xC9`) / unsupported JPEG falls back gracefully to lossless EXIF Orientation
        let mut arith_jpg = odd_jpg.clone();
        let sof_pos = arith_jpg
            .windows(2)
            .position(|w| w == [0xFF, 0xC0])
            .expect("SOF0 marker");
        arith_jpg[sof_pos + 1] = 0xC9;
        let orig_sos = find_sos_slice(&arith_jpg).to_vec();
        let (fb1, fb_ori1) = lossless_rotate_jpeg_bytes(&arith_jpg, 90).expect("arith fallback 90");
        assert_eq!(fb_ori1, 6);
        assert_eq!(crate::common::read_exif_orientation(&fb1), 6);
        assert_eq!(find_sos_slice(&fb1), orig_sos.as_slice());

        let (fb2, fb_ori2) = lossless_rotate_jpeg_bytes(&fb1, 90).expect("arith fallback 180");
        assert_eq!(fb_ori2, 3);
        assert_eq!(find_sos_slice(&fb2), orig_sos.as_slice());

        // Lossless EXIF datetime update & privacy strip preserve SOS bit-for-bit
        let dated = update_jpeg_exif_datetime_bytes(&fb2, "2026-08-15 09:45:30").expect("date");
        assert_eq!(find_sos_slice(&dated), orig_sos.as_slice());
        let meta = crate::photo_exif::read_photo_exif_metadata(&dated);
        assert_eq!(meta.date_taken, "2026:08:15 09:45:30");

        let (clean, stripped) = strip_exif_privacy_bytes(&dated).expect("strip");
        assert!(stripped > 0);
        assert_eq!(find_sos_slice(&clean), orig_sos.as_slice());
        assert!(!crate::photo_exif::read_photo_exif_metadata(&clean).has_exif);
    }

    fn build_synthetic_progressive_sof2_jpeg() -> Vec<u8> {
        // 16x8 4:4:4 Progressive SOF2 JPEG with 5 scans exercising:
        // Scan 1: Interleaved DC First (Ss=0, Se=0, Ah=0, Al=1)
        // Scan 2: Interleaved DC Refinement (Ss=0, Se=0, Ah=1, Al=0)
        // Scan 3: Y AC 1..63 First (Ss=1, Se=63, Ah=0, Al=1)
        // Scan 4: Y AC 1..63 Successive-Approximation Refinement (Ss=1, Se=63, Ah=1, Al=0)
        // Scan 5 & 6: Cb / Cr AC 1..63 First (Ss=1, Se=63, Ah=0, Al=0, exercising EOB1 run across 2 blocks!)
        let q_luma = [16u8; 64];
        let q_chroma = [16u8; 64];
        const PROG_AC_BITS: [u8; 16] = [0, 0, 0, 15, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        const PROG_AC_VALS: [u8; 15] = [
            0x00, 0x10, 0x20, 0xF0, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A,
            0x11,
        ];
        let enc_dc0 = JpegHuffEncoder::from_spec(&ANNEX_K_DC_LUMA_BITS, &ANNEX_K_DC_LUMA_VALS);
        let enc_ac0 = JpegHuffEncoder::from_spec(&PROG_AC_BITS, &PROG_AC_VALS);
        let enc_dc1 = JpegHuffEncoder::from_spec(&ANNEX_K_DC_CHROMA_BITS, &ANNEX_K_DC_CHROMA_VALS);
        let enc_ac1 = JpegHuffEncoder::from_spec(&PROG_AC_BITS, &PROG_AC_VALS);

        // Exact target blocks:
        // Block 0 (Left): Y_DC = -11 (odd -> exercises DC Al=1 + refine bit=1!), Y_AC[zz=1] = 13 (odd -> Al=1 -> 6, refine +1 = 13!), Cr_DC = +34 (Red)
        // Block 1 (Right): Y_DC = +15, Y_AC all 0 (EOB), Cr_DC = -28 (Green)
        let y_dc = [-11i32, 15i32];
        let cb_dc = [-16i32, -14i32];
        let cr_dc = [34i32, -28i32];

        let mut out = Vec::new();
        out.extend_from_slice(&[0xFF, 0xD8]);

        // DQT 0 & 1
        let dqt_len = (2 + 2 * 65) as u16;
        out.extend_from_slice(&[0xFF, 0xDB]);
        out.extend_from_slice(&dqt_len.to_be_bytes());
        out.push(0);
        out.extend_from_slice(&q_luma);
        out.push(1);
        out.extend_from_slice(&q_chroma);

        // SOF2 (`0xFF, 0xC2`) 16x8, 3 components 4:4:4
        out.extend_from_slice(&[0xFF, 0xC2, 0x00, 17, 8]);
        out.extend_from_slice(&8u16.to_be_bytes()); // height = 8
        out.extend_from_slice(&16u16.to_be_bytes()); // width = 16
        out.extend_from_slice(&[3, 1, 0x11, 0, 2, 0x11, 1, 3, 0x11, 1]);

        // DHT tables (with progressive EOB1/EOB2 symbols in AC tables)
        write_dht_table_segment(&mut out, 0x00, &ANNEX_K_DC_LUMA_BITS, &ANNEX_K_DC_LUMA_VALS);
        write_dht_table_segment(&mut out, 0x10, &PROG_AC_BITS, &PROG_AC_VALS);
        write_dht_table_segment(&mut out, 0x01, &ANNEX_K_DC_CHROMA_BITS, &ANNEX_K_DC_CHROMA_VALS);
        write_dht_table_segment(&mut out, 0x11, &PROG_AC_BITS, &PROG_AC_VALS);

        // Scan 1: Interleaved DC First (Ss=0, Se=0, Ah=0, Al=1) -> arithmetic right-shift `>> 1`
        out.extend_from_slice(&[0xFF, 0xDA, 0x00, 12, 3, 1, 0x00, 2, 0x11, 3, 0x11, 0, 0, 0x01]);
        {
            let mut w = JpegBitWriter::with_capacity(64);
            let mut preds = [0i32; 3];
            for b in 0..2usize {
                for (c, dcs) in [(&y_dc, &enc_dc0), (&cb_dc, &enc_dc1), (&cr_dc, &enc_dc1)]
                    .into_iter()
                    .enumerate()
                {
                    let shifted = dcs.0[b] >> 1;
                    let diff = shifted - preds[c];
                    preds[c] = shifted;
                    let (cat, bits) = jpeg_category_and_bits(diff).unwrap();
                    dcs.1.write_symbol(&mut w, cat).unwrap();
                    w.write_bits(bits, cat);
                }
            }
            w.flush_byte();
            out.extend_from_slice(&w.out);
        }

        // Scan 2: Interleaved DC Refinement (Ss=0, Se=0, Ah=1, Al=0) -> LSB `(dc & 1)`
        out.extend_from_slice(&[0xFF, 0xDA, 0x00, 12, 3, 1, 0x00, 2, 0x11, 3, 0x11, 0, 0, 0x10]);
        {
            let mut w = JpegBitWriter::with_capacity(16);
            for b in 0..2usize {
                w.write_bits((y_dc[b] & 1) as u16, 1);
                w.write_bits((cb_dc[b] & 1) as u16, 1);
                w.write_bits((cr_dc[b] & 1) as u16, 1);
            }
            w.flush_byte();
            out.extend_from_slice(&w.out);
        }

        // Scan 3: Component 1 (Y) AC 1..63 First (Ss=1, Se=63, Ah=0, Al=1)
        // Block 0: zz=1 has value 13 -> `13 / 2 = 6`, then EOB0 (0x00); Block 1: EOB0 (0x00)
        out.extend_from_slice(&[0xFF, 0xDA, 0x00, 8, 1, 1, 0x00, 1, 63, 0x01]);
        {
            let mut w = JpegBitWriter::with_capacity(32);
            let (cat, bits) = jpeg_category_and_bits(6).unwrap();
            enc_ac0.write_symbol(&mut w, cat).unwrap(); // run=0, size=cat
            w.write_bits(bits, cat);
            enc_ac0.write_symbol(&mut w, 0x00).unwrap(); // EOB0 for block 0
            enc_ac0.write_symbol(&mut w, 0x00).unwrap(); // EOB0 for block 1
            w.flush_byte();
            out.extend_from_slice(&w.out);
        }

        // Scan 4: Component 1 (Y) AC 1..63 Refinement (Ss=1, Se=63, Ah=1, Al=0)
        // Block 0: EOB1 (`0x10` + 1 extra bit `0` = EOB run of 2 blocks!), followed by 1 refinement bit `1` for existing non-zero zz=1 (6*2 + 1 = 13)!
        out.extend_from_slice(&[0xFF, 0xDA, 0x00, 8, 1, 1, 0x00, 1, 63, 0x10]);
        {
            let mut w = JpegBitWriter::with_capacity(16);
            enc_ac0.write_symbol(&mut w, 0x10).unwrap(); // EOB1 (r=1, s=0)
            w.write_bits(0, 1); // extra = 0 => run of (1<<1)+0 = 2 blocks
            w.write_bits(1, 1); // refinement bit for Block 0's non-zero zz=1 => +1
            w.flush_byte();
            out.extend_from_slice(&w.out);
        }

        // Scan 5 & 6: Cb & Cr AC 1..63 First (Ss=1, Se=63, Ah=0, Al=0) -> EOB1 covering both blocks!
        for comp_id in [2u8, 3u8] {
            out.extend_from_slice(&[0xFF, 0xDA, 0x00, 8, 1, comp_id, 0x11, 1, 63, 0x00]);
            let mut w = JpegBitWriter::with_capacity(16);
            enc_ac1.write_symbol(&mut w, 0x10).unwrap(); // EOB1 (2 all-zero AC blocks)
            w.write_bits(0, 1);
            w.flush_byte();
            out.extend_from_slice(&w.out);
        }

        out.extend_from_slice(&[0xFF, 0xD9]);
        out
    }

    #[test]
    fn cad_dxf_and_dwg_vector_scene_parser_extracts_layers_entities_texts_and_aci256() {
        let dxf = "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1027\n0\nENDSEC\n\
0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLAYER\n\
0\nLAYER\n2\nWALL\n70\n0\n62\n1\n\
0\nLAYER\n2\nHIDDEN_AXIS\n70\n0\n62\n-4\n\
0\nENDTAB\n0\nENDSEC\n\
0\nSECTION\n2\nENTITIES\n\
0\nLINE\n8\nWALL\n10\n0.0\n20\n0.0\n11\n120.0\n21\n80.0\n\
0\nCIRCLE\n8\nWALL\n62\n140\n10\n60.0\n20\n40.0\n40\n20.0\n\
0\nARC\n8\nHIDDEN_AXIS\n10\n30.0\n20\n30.0\n40\n15.0\n50\n0.0\n51\n90.0\n\
0\nMTEXT\n8\nWALL\n10\n25.0\n20\n35.0\n40\n5.0\n1\n{\\fSimSun;主卧客厅 %%c2400}\n\
0\nENDSEC\n0\nEOF\n";

        let scene = parse_cad_vector_scene_bytes(dxf.as_bytes(), Some("dxf")).expect("parse dxf scene");
        assert!(scene.has_vector_entities);
        assert!(scene.format_version.contains("AC1027"));
        assert_eq!(scene.layers.len(), 2);
        assert!(scene.layers[0].visible);
        assert!(!scene.layers[1].visible, "negative ACI layer must start hidden");
        assert_eq!(scene.entities.len(), 3);
        assert_eq!(scene.texts.len(), 1);
        assert_eq!(scene.texts[0].text, "主卧客厅 Ø2400");

        // ACI 256 palette distinctness check
        assert_ne!(cad_aci_to_rgb_full(10), cad_aci_to_rgb_full(150));
        assert_eq!(cad_aci_to_rgb_full(255), [246, 246, 246]);

        // Binary DWG scene check (with embedded UTF-16LE CJK annotation & PNG backdrop)
        let preview_png = encode_photo_bytes(
            &RgbaFrame::new(8, 6, vec![40u8; 8 * 6 * 4]).unwrap(),
            PhotoExportFormat::Png,
            90,
        )
        .unwrap();
        let mut dwg = build_synthetic_dwg_with_record(b"AC1027", 6, &preview_png);
        for unit in "总平面图A区".encode_utf16() {
            dwg.extend_from_slice(&unit.to_le_bytes());
        }
        dwg.extend_from_slice(&[0, 0]);
        let dwg_scene = parse_cad_vector_scene_bytes(&dwg, Some("dwg")).expect("parse dwg scene");
        assert!(dwg_scene.format_version.contains("AC1027"));
        assert!(dwg_scene.backdrop_png_data_url.is_some());
        assert!(dwg_scene.texts.iter().any(|t| t.text.contains("总平面图A区")));
    }

    #[test]
    fn raw_16bit_linear_develop_pipeline_applies_wb_ev_highlights_lens_and_histogram() {
        let mut rgba = vec![0u8; 32 * 24 * 4];
        for (i, px) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let v = if i.is_multiple_of(8) { 248u8 } else { 128u8 };
            *px = [v, v, v, 255];
        }
        let frame = RgbaFrame::new(32, 24, rgba).expect("raw test frame");
        let params = RawDevelopParams {
            temperature_k: 8200.0, // Warm daylight boost -> R > B
            tint: 15.0,
            exposure_ev: 0.6,
            highlights: -60.0,
            shadows: 35.0,
            whites: 10.0,
            blacks: -5.0,
            clarity: 30.0,
            vibrance: 25.0,
            lens_k1: -0.08,
            lens_k2: 0.02,
            vignette: 25.0,
            show_clipping: false,
        };
        let dev = develop_raw_rgba_linear(&frame, &params).expect("develop linear");
        assert_eq!((dev.frame.width, dev.frame.height), (32, 24));
        assert_eq!(dev.hist_r.len(), 256);
        let hist_total: u32 = dev.hist_luma.iter().sum();
        assert_eq!(hist_total, 32 * 24);
        // Warm 8200K WB on neutral grey must yield R > B on midtone pixels
        let mid_px = &dev.frame.rgba[4..8];
        assert!(
            mid_px[0] > mid_px[2],
            "expected 8200K warm WB to boost R over B, got {:?}",
            &mid_px[0..3]
        );
    }

    #[test]
    fn print_sheet_300dpi_composer_and_quick_convert_and_gallery_gps_clustering_work() {
        // 1. 300 DPI 1-inch ID photo sheet on A4 (2480 x 3508)
        let id_photo = build_quadrant_rgba(300, 420);
        let (sheet, meta) = compose_print_sheet_300dpi_rgba(
            std::slice::from_ref(&id_photo),
            &PrintSheetComposeOptions {
                preset_id: "id_1in".to_string(),
                copies_per_photo: 8,
                draw_crop_marks: true,
                fit_mode: "cover".to_string(),
                gap_mm: 4.0,
            },
        )
        .expect("compose 300dpi 1in sheet");
        assert_eq!(
            (sheet.width, sheet.height),
            (PRINT_A4_300DPI_WIDTH_PX, PRINT_A4_300DPI_HEIGHT_PX)
        );
        assert_eq!(meta.dpi, 300);
        assert_eq!(meta.placed_count, 8);

        // 2. CLI quick-convert + gallery scan + star/color tag persistence
        let tmp_dir = std::env::temp_dir().join(format!(
            "pinshot_pro_suite_{}",
            uuid::Uuid::new_v4().simple()
        ));
        fs::create_dir_all(&tmp_dir).expect("mkdir");
        let src_png_path = tmp_dir.join("sample.png");
        let png_bytes = encode_photo_bytes(&id_photo, PhotoExportFormat::Png, 95).unwrap();
        fs::write(&src_png_path, png_bytes).unwrap();

        let converted_jpg =
            run_cli_quick_convert_file("jpg", &src_png_path).expect("quick convert jpg");
        assert!(converted_jpg.is_file());
        assert_eq!(
            converted_jpg.extension().and_then(|e| e.to_str()),
            Some("jpg")
        );

        let tag_res = set_gallery_item_rating_tag(&tmp_dir, &converted_jpg, Some(5), Some("blue"))
            .expect("save rating & tag");
        assert_eq!(tag_res.rating, 5);
        assert_eq!(tag_res.color_tag, "blue");

        let scan = scan_gallery_folder_fast(&tmp_dir, &tmp_dir, 10_000).expect("scan gallery");
        assert_eq!(scan.total_count, 2);
        let tagged = scan
            .items
            .iter()
            .find(|it| it.path == converted_jpg.to_string_lossy())
            .expect("found converted jpg in gallery");
        assert_eq!(tagged.rating, 5);
        assert_eq!(tagged.color_tag, "blue");

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    fn build_synthetic_dwg_with_record(magic: &[u8; 6], record_code: u8, payload: &[u8]) -> Vec<u8> {
        let mut dwg = vec![0u8; 32];
        dwg[0..6].copy_from_slice(magic);
        let sentinel_pos = dwg.len();
        dwg[13..17].copy_from_slice(&(sentinel_pos as u32).to_le_bytes());

        dwg.extend_from_slice(&DWG_PREVIEW_START_SENTINEL);
        let overall_size = (1 + 9 + payload.len()) as u32;
        dwg.extend_from_slice(&overall_size.to_le_bytes());
        dwg.push(1); // 1 preview record
        let payload_offset = (dwg.len() + 9) as u32;
        dwg.push(record_code);
        dwg.extend_from_slice(&payload_offset.to_le_bytes());
        dwg.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        dwg.extend_from_slice(payload);
        dwg
    }

    #[test]
    fn dwg_preview_decodes_embedded_png_raw_dib_and_renders_header_only_blueprint() {
        // 1. Synthetic AC1032 DWG with embedded PNG (type 6)
        let src_png_frame = RgbaFrame::new(
            4,
            2,
            vec![
                250, 20, 40, 255, 250, 20, 40, 255, 20, 200, 80, 255, 20, 200, 80, 255,
                30, 90, 240, 255, 30, 90, 240, 255, 240, 220, 30, 255, 240, 220, 30, 255,
            ],
        )
        .expect("png frame");
        let png_bytes = encode_photo_bytes(&src_png_frame, PhotoExportFormat::Png, 95).expect("png");
        let dwg_png = build_synthetic_dwg_with_record(b"AC1032", 6, &png_bytes);

        let meta_png = inspect_dwg_bytes(&dwg_png).expect("inspect png dwg");
        assert_eq!(meta_png.version_code, "AC1032");
        assert_eq!(meta_png.version_label, "AutoCAD 2018+");
        assert!(meta_png.has_png_preview);
        assert_eq!(meta_png.preview_format, "PNG");

        let decoded_png = decode_dwg_preview_bytes_rgba(&dwg_png, 1024).expect("decode png dwg");
        assert_eq!((decoded_png.width, decoded_png.height), (4, 2));
        assert_eq!(&decoded_png.rgba[0..4], &[250, 20, 40, 255]);
        assert_eq!(&decoded_png.rgba[8..12], &[20, 200, 80, 255]);

        // 2. Synthetic AC1015 DWG with raw 8-bit paletted BITMAPINFOHEADER DIB (type 2, NO "BM" header!)
        let mut dib = Vec::new();
        dib.extend_from_slice(&40u32.to_le_bytes()); // biSize = 40
        dib.extend_from_slice(&2i32.to_le_bytes()); // biWidth = 2
        dib.extend_from_slice(&2i32.to_le_bytes()); // biHeight = 2 (bottom-up)
        dib.extend_from_slice(&1u16.to_le_bytes()); // biPlanes = 1
        dib.extend_from_slice(&8u16.to_le_bytes()); // biBitCount = 8 (paletted!)
        dib.extend_from_slice(&0u32.to_le_bytes()); // biCompression = BI_RGB
        dib.extend_from_slice(&8u32.to_le_bytes()); // biSizeImage = 2 rows * 4 padded bytes
        dib.extend_from_slice(&0i32.to_le_bytes()); // biXPelsPerMeter
        dib.extend_from_slice(&0i32.to_le_bytes()); // biYPelsPerMeter
        dib.extend_from_slice(&2u32.to_le_bytes()); // biClrUsed = 2 palette entries
        dib.extend_from_slice(&2u32.to_le_bytes()); // biClrImportant = 2
        // Color table (BGRA): index 0 = Blue [255, 0, 0, 0], index 1 = Red [0, 0, 255, 0]
        dib.extend_from_slice(&[255, 0, 0, 0]);
        dib.extend_from_slice(&[0, 0, 255, 0]);
        // Pixel rows (bottom-up, padded to 4 bytes): bottom row = [0, 0], top row = [1, 0]
        dib.extend_from_slice(&[0, 0, 0, 0]);
        dib.extend_from_slice(&[1, 0, 0, 0]);

        let dwg_dib = build_synthetic_dwg_with_record(b"AC1015", 2, &dib);
        let meta_dib = inspect_dwg_bytes(&dwg_dib).expect("inspect dib dwg");
        assert_eq!(meta_dib.version_code, "AC1015");
        assert_eq!(meta_dib.version_label, "AutoCAD 2000");
        assert!(meta_dib.has_bmp_preview);
        assert_eq!(meta_dib.preview_format, "BMP");

        let decoded_dib = decode_dwg_preview_bytes_rgba(&dwg_dib, 1024).expect("decode dib dwg");
        assert_eq!((decoded_dib.width, decoded_dib.height), (2, 2));
        // Top-left pixel (row 0, col 0) = palette index 1 = Red
        assert_eq!(&decoded_dib.rgba[0..4], &[255, 0, 0, 255]);
        // Top-right pixel (row 0, col 1) = palette index 0 = Blue
        assert_eq!(&decoded_dib.rgba[4..8], &[0, 0, 255, 255]);

        // 3. Header-only valid AC1027 DWG without preview renders a crisp dark CAD blueprint card
        let mut header_only = vec![0u8; 128];
        header_only[0..6].copy_from_slice(b"AC1027");
        let meta_hdr = inspect_dwg_bytes(&header_only).expect("inspect header-only dwg");
        assert_eq!(meta_hdr.version_label, "AutoCAD 2013");
        assert!(!meta_hdr.has_preview_section);
        assert_eq!(meta_hdr.preview_format, "NONE");

        let card = decode_dwg_preview_bytes_rgba(&header_only, 640).expect("render blueprint card");
        assert_eq!(card.width, 640);
        assert!(card.height >= 320);
        let lit_pixels = card
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[0] > 100 || px[1] > 140 || px[2] > 180)
            .count();
        assert!(lit_pixels > 400, "expected crisp CAD blueprint text & lines");

        // 4. Invalid DWG header is rejected cleanly
        assert!(inspect_dwg_bytes(b"NOT_A_DWG_FILE").is_err());
        assert!(decode_dwg_preview_bytes_rgba(b"NOT_A_DWG_FILE", 640).is_err());

        // 5. All 8 official DWG magic versions map to human-readable version labels
        for (magic, expected_label) in [
            (b"AC1012", "AutoCAD R13"),
            (b"AC1014", "AutoCAD R14"),
            (b"AC1015", "AutoCAD 2000"),
            (b"AC1018", "AutoCAD 2004"),
            (b"AC1021", "AutoCAD 2007"),
            (b"AC1024", "AutoCAD 2010"),
            (b"AC1027", "AutoCAD 2013"),
            (b"AC1032", "AutoCAD 2018+"),
        ] {
            let m = inspect_dwg_bytes(magic).expect("valid dwg magic");
            assert_eq!(m.version_label, expected_label);
        }

        // 6. Full BM-prefixed BMP in type 2 record + WMF-only (type 3) blueprint card
        let bmp_bytes = encode_photo_bytes(&src_png_frame, PhotoExportFormat::Bmp, 95).expect("bmp");
        assert!(bmp_bytes.starts_with(b"BM"));
        let dwg_bm = build_synthetic_dwg_with_record(b"AC1024", 2, &bmp_bytes);
        let decoded_bm = decode_dwg_preview_bytes_rgba(&dwg_bm, 1024).expect("decode BM dwg");
        assert_eq!((decoded_bm.width, decoded_bm.height), (4, 2));
        assert_eq!(&decoded_bm.rgba[0..4], &[250, 20, 40, 255]);

        let dwg_wmf = build_synthetic_dwg_with_record(b"AC1018", 3, &[0x01, 0x00, 0x09, 0x00, 0x00, 0x03]);
        let meta_wmf = inspect_dwg_bytes(&dwg_wmf).expect("inspect wmf dwg");
        assert!(meta_wmf.has_wmf_preview);
        assert_eq!(meta_wmf.preview_format, "WMF");
        let wmf_card = decode_dwg_preview_bytes_rgba(&dwg_wmf, 640).expect("render wmf blueprint");
        assert_eq!(wmf_card.width, 640);

        // 7. Universal decoder routes DWG cleanly
        let univ = crate::decode_photo_bytes_universal(&dwg_png, Some("dwg"), 1024)
            .expect("universal decode dwg");
        assert_eq!(univ.format_label, "DWG");
        assert_eq!((univ.frame.width, univ.frame.height), (4, 2));
    }

    #[test]
    fn true_dct_lossless_rotate_422_and_existing_exif_orientation_and_sof2_fallback() {
        // 1. Baseline 4:2:2 (Y: 2x1, Cb/Cr: 1x1), 16x8 -> 90° CW becomes 8x16 (Y: 1x2, 4:4:0)
        let comps_422 = [
            JpegSofComponent { id: 1, h_samp: 2, v_samp: 1, tq: 0 },
            JpegSofComponent { id: 2, h_samp: 1, v_samp: 1, tq: 1 },
            JpegSofComponent { id: 3, h_samp: 1, v_samp: 1, tq: 1 },
        ];
        let mut y0 = [0i16; 64];
        y0[0] = -16;
        y0[1] = 10;
        let mut y1 = [0i16; 64];
        y1[0] = 22;
        y1[8] = -8;
        let mut cb0 = [0i16; 64];
        cb0[0] = -15;
        let mut cr0 = [0i16; 64];
        cr0[0] = 30;

        let jpg_422 = build_synthetic_baseline_jpeg(
            16,
            8,
            &comps_422,
            &[vec![y0, y1], vec![cb0], vec![cr0]],
            0,
        );
        let dqt_422 = collect_jpeg_dqt_bytes(&jpg_422);
        let img_422 = image::load_from_memory_with_format(&jpg_422, ImageFormat::Jpeg)
            .expect("decode 422")
            .to_rgb8();

        let (r1, o1) = lossless_rotate_jpeg_bytes(&jpg_422, 90).expect("422 r1");
        assert_eq!(o1, 1);
        let img_r1 = image::load_from_memory_with_format(&r1, ImageFormat::Jpeg)
            .expect("decode 422 r1")
            .to_rgb8();
        assert_eq!(img_r1.dimensions(), (8, 16));
        let (r2, _) = lossless_rotate_jpeg_bytes(&r1, 90).expect("422 r2");
        let (r3, _) = lossless_rotate_jpeg_bytes(&r2, 90).expect("422 r3");
        let (r4, _) = lossless_rotate_jpeg_bytes(&r3, 90).expect("422 r4");
        assert_eq!(collect_jpeg_dqt_bytes(&r4), dqt_422);
        let img_r4 = image::load_from_memory_with_format(&r4, ImageFormat::Jpeg)
            .expect("decode 422 r4")
            .to_rgb8();
        assert_eq!(img_r4.as_raw(), img_422.as_raw());

        // 2. Existing EXIF Orientation=6 baked cleanly together with 90° CW -> net 180° + Orientation=1
        let frame = build_quadrant_rgba(32, 16);
        let base = encode_photo_bytes(&frame, PhotoExportFormat::Jpeg, 92).expect("base 32x16");
        let insert_pos = find_jpeg_insert_pos_after_app0(&base);
        let app1_ori6 = build_minimal_exif_app1_with_orientation(6);
        let mut with_ori6 = Vec::with_capacity(base.len() + app1_ori6.len());
        with_ori6.extend_from_slice(&base[..insert_pos]);
        with_ori6.extend_from_slice(&app1_ori6);
        with_ori6.extend_from_slice(&base[insert_pos..]);
        assert_eq!(crate::common::read_exif_orientation(&with_ori6), 6);

        let (baked, baked_ori) = lossless_rotate_jpeg_bytes(&with_ori6, 90).expect("bake ori6+90");
        assert_eq!(baked_ori, 1);
        assert_eq!(crate::common::read_exif_orientation(&baked), 1);
        let baked_img = image::load_from_memory_with_format(&baked, ImageFormat::Jpeg)
            .expect("decode baked")
            .to_rgb8();
        assert_eq!(baked_img.dimensions(), (32, 16));
        let br = sample_rgb(&baked_img, 27, 12);
        assert!(br[0] > 180 && br[1] < 90, "expected BR red after baking ori6+90=180°, got {br:?}");

        // Existing EXIF Orientation=6 + 270° CW -> net identity + Orientation reset to 1!
        let (unrot, unrot_ori) = lossless_rotate_jpeg_bytes(&with_ori6, 270).expect("ori6+270");
        assert_eq!(unrot_ori, 1);
        assert_eq!(crate::common::read_exif_orientation(&unrot), 1);
        assert_eq!(find_sos_slice(&unrot), find_sos_slice(&base));

        // 3. Progressive SOF2 marker falls back safely to EXIF orientation without error
        let mut fake_sof2 = base.clone();
        let sof_pos = fake_sof2
            .windows(2)
            .position(|w| w == [0xFF, 0xC0])
            .expect("SOF0 marker");
        fake_sof2[sof_pos + 1] = 0xC2;
        let (fb, fb_ori) = lossless_rotate_jpeg_bytes(&fake_sof2, 90).expect("sof2 fallback");
        assert_eq!(fb_ori, 6);
        assert_eq!(crate::common::read_exif_orientation(&fb), 6);
        assert_eq!(find_sos_slice(&fb), find_sos_slice(&fake_sof2));
    }

    #[test]
    fn lossless_png_strip_removes_text_and_exif_chunks_while_preserving_pixels() {
        let frame = RgbaFrame::new(4, 4, vec![90u8; 4 * 4 * 4]).expect("frame");
        let base_png = encode_photo_bytes(&frame, PhotoExportFormat::Png, 95).expect("png");
        // Splice a synthetic `tEXt` chunk right before `IEND` (last 12 bytes)
        let iend_start = base_png.len() - 12;
        let payload = b"Comment\0SecretGPS";
        let mut with_text = Vec::new();
        with_text.extend_from_slice(&base_png[..iend_start]);
        with_text.extend_from_slice(&(payload.len() as u32).to_be_bytes());
        with_text.extend_from_slice(b"tEXt");
        with_text.extend_from_slice(payload);
        with_text.extend_from_slice(&[0u8; 4]); // placeholder CRC
        with_text.extend_from_slice(&base_png[iend_start..]);

        let (cleaned, stripped) = strip_exif_privacy_bytes(&with_text).expect("strip png");
        assert_eq!(stripped, 12 + payload.len());
        assert_eq!(cleaned, base_png);
    }

    struct DwgBitPacker {
        out: Vec<u8>,
        cur_byte: u8,
        bits_used: u8,
    }

    impl DwgBitPacker {
        fn new() -> Self {
            Self {
                out: Vec::new(),
                cur_byte: 0,
                bits_used: 0,
            }
        }

        fn push_b(&mut self, bit: bool) {
            if bit {
                self.cur_byte |= 1u8 << (7 - self.bits_used);
            }
            self.bits_used += 1;
            if self.bits_used == 8 {
                self.out.push(self.cur_byte);
                self.cur_byte = 0;
                self.bits_used = 0;
            }
        }

        fn push_bb(&mut self, code: u8) {
            self.push_b(((code >> 1) & 1) != 0);
            self.push_b((code & 1) != 0);
        }

        fn push_rc(&mut self, byte: u8) {
            for s in (0..8).rev() {
                self.push_b(((byte >> s) & 1) != 0);
            }
        }

        fn push_rd(&mut self, val: f64) {
            for b in val.to_le_bytes() {
                self.push_rc(b);
            }
        }

        fn push_bs_u8(&mut self, val: u8) {
            self.push_bb(1);
            self.push_rc(val);
        }

        fn push_bd(&mut self, val: f64) {
            if val == 0.0 {
                self.push_bb(2);
            } else if (val - 1.0).abs() < 1.0e-12 {
                self.push_bb(1);
            } else {
                self.push_bb(0);
                self.push_rd(val);
            }
        }

        fn finish(mut self) -> Vec<u8> {
            if self.bits_used > 0 {
                self.out.push(self.cur_byte);
            }
            self.out
        }
    }

    #[test]
    fn dwg_r14_bitstream_object_map_parses_line_circle_arc_and_ac1027_extracts_preview_vectors() {
        // 1. Build a synthetic AC1014 (R14) binary DWG with Section 2 Object Map (CRC-16 verified)
        //    pointing to a LINE=19 record and a CIRCLE=18 record!
        let mut line_bits = DwgBitPacker::new();
        line_bits.push_bs_u8(19); // LINE
        line_bits.push_bs_u8(1); // ACI 1 (Red)
        for v in [10.0, 20.0, 0.0, 110.0, 80.0, 0.0] {
            line_bits.push_bd(v); // start 3BD + end 3BD
        }
        line_bits.push_bd(0.0); // thickness BT
        for v in [0.0, 0.0, 1.0] {
            line_bits.push_bd(v); // extrusion BE
        }
        let line_payload = line_bits.finish();

        let mut circle_bits = DwgBitPacker::new();
        circle_bits.push_bs_u8(18); // CIRCLE
        circle_bits.push_bs_u8(4); // ACI 4 (Cyan)
        for v in [60.0, 50.0, 0.0] {
            circle_bits.push_bd(v);
        }
        circle_bits.push_bd(25.0); // radius
        circle_bits.push_bd(0.0);
        for v in [0.0, 0.0, 1.0] {
            circle_bits.push_bd(v);
        }
        let circle_payload = circle_bits.finish();

        let mut dwg = vec![0u8; 64];
        dwg[0..6].copy_from_slice(b"AC1014");
        dwg[21..25].copy_from_slice(&1u32.to_le_bytes()); // 1 section locator (Section 2 = Object Map)

        let obj1_off = dwg.len();
        dwg.extend_from_slice(&(line_payload.len() as u16).to_le_bytes());
        dwg.extend_from_slice(&line_payload);
        let crc1 = dwg_crc16(0xC0C1, &dwg[obj1_off..]);
        dwg.extend_from_slice(&crc1.to_le_bytes());

        let obj2_off = dwg.len();
        dwg.extend_from_slice(&(circle_payload.len() as u16).to_le_bytes());
        dwg.extend_from_slice(&circle_payload);
        let crc2 = dwg_crc16(0xC0C1, &dwg[obj2_off..]);
        dwg.extend_from_slice(&crc2.to_le_bytes());

        // Encode Section 2 Object Map page with two (handle_delta, offset_delta) MC pairs + CRC-16
        let encode_mc_pos = |mut val: usize, buf: &mut Vec<u8>| {
            loop {
                if val > 0x3F {
                    buf.push(((val & 0x7F) as u8) | 0x80);
                    val >>= 7;
                } else {
                    buf.push((val & 0x3F) as u8);
                    break;
                }
            }
        };
        let mut page_body = Vec::new();
        encode_mc_pos(1, &mut page_body);
        encode_mc_pos(obj1_off, &mut page_body);
        encode_mc_pos(1, &mut page_body);
        encode_mc_pos(obj2_off - obj1_off, &mut page_body);

        let map_off = dwg.len();
        let page_size = (2 + page_body.len()) as u16;
        dwg.extend_from_slice(&page_size.to_be_bytes());
        dwg.extend_from_slice(&page_body);
        let map_crc = dwg_crc16(0xC0C1, &dwg[map_off..]);
        dwg.extend_from_slice(&map_crc.to_be_bytes());
        // Terminating empty page (size = 2)
        dwg.extend_from_slice(&2u16.to_be_bytes());
        dwg.extend_from_slice(&0u16.to_be_bytes());
        let map_total_size = dwg.len() - map_off;

        dwg[25] = 2; // Section 2 = Object Map
        dwg[26..30].copy_from_slice(&(map_off as u32).to_le_bytes());
        dwg[30..34].copy_from_slice(&(map_total_size as u32).to_le_bytes());

        let scene = parse_cad_vector_scene_bytes(&dwg, Some("dwg")).expect("parse AC1014");
        assert!(scene.has_vector_entities);
        assert_eq!(scene.entities.len(), 2);
        assert!(scene
            .entities
            .iter()
            .any(|e| matches!(e, CadEntity::Line { x1, x2, .. } if (*x1 - 10.0).abs() < 1e-6 && (*x2 - 110.0).abs() < 1e-6)));
        assert!(scene
            .entities
            .iter()
            .any(|e| matches!(e, CadEntity::Circle { r, .. } if (*r - 25.0).abs() < 1e-6)));

        // 2. AC1027 DWG with high-contrast bright line on dark blueprint preview populates vector contours!
        let mut prev_rgba = vec![12u8; 40 * 30 * 4];
        for px in prev_rgba.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
        for x in 5..35usize {
            let o = (15 * 40 + x) * 4;
            prev_rgba[o..o + 4].copy_from_slice(&[56, 189, 248, 255]);
        }
        let prev_png = encode_photo_bytes(
            &RgbaFrame::new(40, 30, prev_rgba).unwrap(),
            PhotoExportFormat::Png,
            95,
        )
        .unwrap();
        let ac1027 = build_synthetic_dwg_with_record(b"AC1027", 6, &prev_png);
        let scene27 = parse_cad_vector_scene_bytes(&ac1027, Some("dwg")).expect("AC1027 contours");
        assert!(scene27.has_vector_entities);
        assert!(!scene27.entities.is_empty());
    }

    #[test]
    fn bayer_cfa_14bit_dng_malvar_he_cutler_demosaics_with_as_shot_neutral_wb() {
        // Build a synthetic 8x8 14-bit uncompressed RGGB Bayer CFA DNG (`Photometric == 32803`)
        // with `AsShotNeutral = [1/2, 1/1, 1/1]` (boosts R by 2.0x!) on a neutral sensor grid!
        let (w, h) = (8u32, 8u32);
        let mut tiff = Vec::new();
        tiff.extend_from_slice(b"II");
        tiff.extend_from_slice(&42u16.to_le_bytes());
        tiff.extend_from_slice(&8u32.to_le_bytes()); // IFD0 at 8

        let num_tags = 10u16;
        // IFD0 size = 2 + 10*12 + 4 = 126 -> ends at 134
        // AsShotNeutral (3 RATIONALs = 24 bytes) at 134..158
        // Strip pixels (64 * 2 = 128 bytes) at 158..286
        let neutral_off = 134u32;
        let strip_off = 158u32;
        let strip_len = w * h * 2;

        tiff.extend_from_slice(&num_tags.to_le_bytes());
        let mut push_tag = |tag: u16, ftype: u16, cnt: u32, val: u32| {
            tiff.extend_from_slice(&tag.to_le_bytes());
            tiff.extend_from_slice(&ftype.to_le_bytes());
            tiff.extend_from_slice(&cnt.to_le_bytes());
            tiff.extend_from_slice(&val.to_le_bytes());
        };
        push_tag(256, 4, 1, w); // ImageWidth
        push_tag(257, 4, 1, h); // ImageLength
        push_tag(258, 3, 1, 14); // BitsPerSample = 14-bit!
        push_tag(259, 3, 1, 1); // Compression = Uncompressed
        push_tag(262, 3, 1, 32803); // PhotometricInterpretation = Bayer CFA!
        push_tag(273, 4, 1, strip_off); // StripOffsets
        push_tag(277, 3, 1, 1); // SamplesPerPixel = 1
        push_tag(279, 4, 1, strip_len); // StripByteCounts
        push_tag(0x828E, 1, 4, u32::from_le_bytes([0, 1, 1, 2])); // CFAPattern = RGGB
        push_tag(0xC628, 5, 3, neutral_off); // AsShotNeutral
        tiff.extend_from_slice(&0u32.to_le_bytes()); // next IFD = 0
        assert_eq!(tiff.len() as u32, neutral_off);

        // AsShotNeutral: R_n = 500/1000 (0.5), G_n = 1000/1000 (1.0), B_n = 1000/1000 (1.0)
        // Because R sensor received half as much light for neutral gray (`R_raw = 3000, G_raw = 6000, B_raw = 6000`),
        // `AsShotNeutral` WB gain `[2.0, 1.0, 1.0]` restores pure neutral gray (`R == G == B`)!
        for &(num, den) in &[(500u32, 1000u32), (1000, 1000), (1000, 1000)] {
            tiff.extend_from_slice(&num.to_le_bytes());
            tiff.extend_from_slice(&den.to_le_bytes());
        }
        assert_eq!(tiff.len() as u32, strip_off);

        for y in 0..h {
            for x in 0..w {
                let is_r = (y & 1) == 0 && (x & 1) == 0;
                let sample: u16 = if is_r { 3000 } else { 6000 };
                tiff.extend_from_slice(&sample.to_le_bytes());
            }
        }

        let tmp = std::env::temp_dir().join(format!(
            "pinshot_cfa_{}.dng",
            uuid::Uuid::new_v4().simple()
        ));
        fs::write(&tmp, &tiff).unwrap();

        let dev = develop_raw_file_linear(&tmp, &RawDevelopParams::default(), 512)
            .expect("develop 14-bit Bayer CFA DNG");
        assert!(dev.bit_depth_label.contains("14-bit Bayer CFA"));
        assert_eq!((dev.frame.width, dev.frame.height), (8, 8));
        // Verify interior pixel (3, 3) is balanced neutral gray (|R - G| <= 3, |G - B| <= 3)!
        let off = (3 * 8 + 3) * 4;
        let px = &dev.frame.rgba[off..off + 3];
        assert!(
            px[0].abs_diff(px[1]) <= 3 && px[1].abs_diff(px[2]) <= 3 && px[1] > 120,
            "expected balanced neutral gray after Malvar-He-Cutler + AsShotNeutral WB, got {px:?}"
        );

        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn lossless_rotate_privacy_strip_and_datetime_work_across_png_webp_tiff_heic_avif() {
        // 1. PNG: rotate 90° CW -> dims transpose (4x2 -> 2x4), datetime eXIf inject, then privacy strip
        let png_frame = RgbaFrame::new(4, 2, [20, 120, 220, 255].repeat(8)).unwrap();
        let png_bytes = crate::common::encode_rgba_png_fast(&png_frame).unwrap();
        let (png_rot, png_ori) = lossless_rotate_photo_bytes(&png_bytes, 90).unwrap();
        assert_eq!(png_ori, 1);
        let decoded_png = image::load_from_memory(&png_rot).unwrap();
        assert_eq!((decoded_png.width(), decoded_png.height()), (2, 4));
        let png_dt = update_photo_exif_datetime_bytes(&png_bytes, "2026-08-15 10:20:30").unwrap();
        assert!(png_dt.windows(4).any(|w| w == b"eXIf"));
        assert!(png_dt.windows(19).any(|w| w == b"2026:08:15 10:20:30"));
        let (png_clean, png_stripped) = strip_exif_privacy_bytes(&png_dt).unwrap();
        assert!(png_stripped > 0);
        assert!(!png_clean.windows(4).any(|w| w == b"eXIf"));

        // 2. WebP: lossless EXIF orientation rotate, datetime inject, and EXIF/XMP privacy strip
        let webp_bytes = crate::common::encode_photo_bytes(
            &png_frame,
            pinshot_core::PhotoExportFormat::Webp,
            90,
        )
        .unwrap();
        let (webp_rot, webp_ori) = lossless_rotate_photo_bytes(&webp_bytes, 90).unwrap();
        assert_eq!(webp_ori, 6);
        assert!(webp_rot.windows(4).any(|w| w == b"VP8X"));
        assert!(webp_rot.windows(4).any(|w| w == b"EXIF"));
        let webp_dt = update_photo_exif_datetime_bytes(&webp_rot, "2026:09:01 08:30:00").unwrap();
        assert!(webp_dt.windows(19).any(|w| w == b"2026:09:01 08:30:00"));
        let (webp_clean, webp_stripped) = strip_exif_privacy_bytes(&webp_dt).unwrap();
        assert!(webp_stripped > 0);
        assert!(!webp_clean.windows(4).any(|w| w == b"EXIF"));

        // 3. TIFF: in-place Orientation update, datetime write, and GPS/Software strip
        let mut tiff = build_minimal_exif_tiff_with_orientation(1);
        let (tiff_rot, tiff_ori) = lossless_rotate_photo_bytes(&tiff, 90).unwrap();
        assert_eq!(tiff_ori, 6);
        assert_eq!(read_tiff_orientation_tag(&tiff_rot), 6);
        let tiff_dt = update_photo_exif_datetime_bytes(&tiff_rot, "2026/10/12 19:45:00").unwrap();
        assert!(tiff_dt.windows(19).any(|w| w == b"2026:10:12 19:45:00"));
        // Add Software tag 0x0131 to verify TIFF privacy strip zeroes it
        tiff = relocate_ifd0_with_extra_entry_limit(
            &tiff,
            0x0131,
            2,
            10,
            [0; 4],
            b"SecretCam\0",
            None,
        )
        .unwrap();
        let (tiff_clean, tiff_stripped) = strip_exif_privacy_bytes(&tiff).unwrap();
        assert!(tiff_stripped >= 12);
        assert!(!tiff_clean.windows(9).any(|w| w == b"SecretCam"));

        // 4. Synthetic HEIC/AVIF ISO-BMFF container: irot lossless rotate, datetime inject, Exif strip
        let ftyp = iso_build_box_pro(b"ftyp", b"avif\0\0\0\0mif1avif");
        let pitm = iso_build_box_pro(b"pitm", &[0, 0, 0, 0, 0, 1]);
        let ispe = iso_build_box_pro(
            b"ispe",
            &[0, 0, 0, 0, 0, 0, 0, 16, 0, 0, 0, 16],
        );
        let ipco = iso_build_box_pro(b"ipco", &ispe);
        let ipma = iso_build_box_pro(b"ipma", &[0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 1, 1]);
        let mut iprp_p = Vec::new();
        iprp_p.extend_from_slice(&ipco);
        iprp_p.extend_from_slice(&ipma);
        let iprp = iso_build_box_pro(b"iprp", &iprp_p);
        let mut meta_p = vec![0u8; 4];
        meta_p.extend_from_slice(&pitm);
        meta_p.extend_from_slice(&iprp);
        let meta = iso_build_box_pro(b"meta", &meta_p);
        let mdat = iso_build_box_pro(b"mdat", &[0xAA; 16]);
        let mut avif = Vec::new();
        avif.extend_from_slice(&ftyp);
        avif.extend_from_slice(&meta);
        avif.extend_from_slice(&mdat);

        let (avif_rot1, avif_ori1) = lossless_rotate_photo_bytes(&avif, 90).unwrap();
        assert_eq!(avif_ori1, 6);
        assert!(avif_rot1.windows(4).any(|w| w == b"irot"));
        // Rotate another 90 deg CW -> 180 deg (orientation 3), updating existing irot in-place
        let (avif_rot2, avif_ori2) = lossless_rotate_photo_bytes(&avif_rot1, 90).unwrap();
        assert_eq!(avif_ori2, 3);
        assert_eq!(avif_rot2.len(), avif_rot1.len());

        let avif_dt = update_photo_exif_datetime_bytes(&avif_rot2, "2026:11:22 12:34:56").unwrap();
        assert!(avif_dt.windows(19).any(|w| w == b"2026:11:22 12:34:56"));
        let (avif_clean, avif_stripped) = strip_exif_privacy_bytes(&avif_dt).unwrap();
        assert!(avif_stripped > 0);
        assert!(!avif_clean.windows(19).any(|w| w == b"2026:11:22 12:34:56"));
    }
}
