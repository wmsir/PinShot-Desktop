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

    fn verify_trailing_eoi(&mut self) -> bool {
        self.bits_left = 0;
        self.bit_buf = 0;
        let mut p = self.pos;
        while p < self.data.len() {
            if self.data[p] != 0xFF {
                return false;
            }
            while p < self.data.len() && self.data[p] == 0xFF {
                p += 1;
            }
            if p >= self.data.len() {
                return false;
            }
            let marker = self.data[p];
            p += 1;
            if marker == 0xD9 {
                return true;
            }
            // Reject multi-scan baseline files (another SOS after this scan).
            if marker == 0xDA {
                return false;
            }
            if (0xD0..=0xD7).contains(&marker) || marker == 0x01 {
                continue;
            }
            if p + 2 > self.data.len() {
                return false;
            }
            let seg_len = u16::from_be_bytes([self.data[p], self.data[p + 1]]) as usize;
            if seg_len < 2 || p + seg_len > self.data.len() {
                return false;
            }
            p += seg_len;
        }
        false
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
        let (ac_cat, ac_bits) = jpeg_category_and_bits(i32::from(v))?;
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

/// Attempts true lossless physical DCT-domain rotation/transform for baseline sequential Huffman
/// JPEGs (`SOF0`, 1-component grayscale or 3-component YCbCr 4:4:4 / 4:2:2 / 4:4:0 / 4:2:0) whose
/// dimensions are exact multiples of the MCU block size. Always resets EXIF Orientation to `1`.
/// Returns `None` for progressive (`SOF2`), arithmetic, CMYK, non-MCU-aligned, or unsupported edge
/// cases so the caller transparently falls back to lossless EXIF orientation tag rotation.
fn try_lossless_dct_rotate_jpeg(
    bytes: &[u8],
    cur_ori: u16,
    effective_ori: u16,
) -> Option<Vec<u8>> {
    if bytes.len() < 4 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return None;
    }

    // Parse all header segments up to SOS (`0xDA`).
    let mut metadata_segments: Vec<(u8, Vec<u8>)> = Vec::new();
    let mut quant_tables: [Option<[u8; 64]>; 4] = [None; 4];
    let mut dqt_groups: Vec<Vec<u8>> = Vec::new();
    let mut dc_decoders: [Option<JpegHuffDecoder>; 4] = [None, None, None, None];
    let mut ac_decoders: [Option<JpegHuffDecoder>; 4] = [None, None, None, None];
    let mut restart_interval: usize = 0;

    let mut sof_width: u16 = 0;
    let mut sof_height: u16 = 0;
    let mut sof_components: Vec<JpegSofComponent> = Vec::new();
    let mut scan_components: Vec<JpegScanComponent> = Vec::new();
    let mut entropy_start: Option<usize> = None;

    let mut i = 2usize;
    while i + 2 <= bytes.len() {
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
            return None;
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
            0xC0 => {
                // Baseline sequential DCT (SOF0)
                if !sof_components.is_empty() || payload.len() < 6 {
                    return None;
                }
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
            }
            // Non-baseline SOF (e.g. SOF1 extended, SOF2 progressive, SOF3 lossless, SOF9 arithmetic)
            0xC1..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => {
                return None;
            }
            0xDB => {
                // DQT (one or more quantization tables)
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
                    group.push(tq);
                    p += 65;
                }
                if !group.is_empty() {
                    dqt_groups.push(group);
                }
            }
            0xC4 => {
                // DHT (one or more Huffman tables)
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
                // DRI (Restart Interval)
                if payload.len() != 2 {
                    return None;
                }
                restart_interval = usize::from(u16::from_be_bytes([payload[0], payload[1]]));
            }
            0xE0..=0xEF | 0xFE => {
                // Preserve APP0..APP15 & COM metadata segments
                metadata_segments.push((marker, payload.to_vec()));
            }
            0xDA => {
                // SOS (Start of Scan)
                if sof_components.is_empty() || payload.len() < 4 {
                    return None;
                }
                let ns = usize::from(payload[0]);
                if ns != sof_components.len() || payload.len() != 1 + ns * 2 + 3 {
                    return None;
                }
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
                if ss != 0 || se != 63 || ah_al != 0 {
                    return None;
                }
                entropy_start = Some(i);
                break;
            }
            _ => {}
        }
    }

    let entropy_offset = entropy_start?;
    let num_comp = sof_components.len();
    if num_comp != 1 && num_comp != 3 {
        return None;
    }

    // Validate sampling factors & strict MCU alignment (width % (max_h*8) == 0 && height % (max_v*8) == 0).
    let (max_h, max_v) = if num_comp == 1 {
        (1usize, 1usize)
    } else {
        let mh = sof_components.iter().map(|c| usize::from(c.h_samp)).max()?;
        let mv = sof_components.iter().map(|c| usize::from(c.v_samp)).max()?;
        (mh, mv)
    };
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
    let width_usize = usize::from(sof_width);
    let height_usize = usize::from(sof_height);
    if !width_usize.is_multiple_of(mcu_w) || !height_usize.is_multiple_of(mcu_h) {
        return None;
    }
    for comp in &sof_components {
        quant_tables[usize::from(comp.tq)]?;
        if num_comp > 1
            && (!max_h.is_multiple_of(usize::from(comp.h_samp))
                || !max_v.is_multiple_of(usize::from(comp.v_samp)))
        {
            return None;
        }
    }

    // Fast path when net effective orientation is identity (`1`): no DCT block transform needed.
    if effective_ori == 1 {
        if cur_ori == 1 {
            return Some(bytes.to_vec());
        }
        let (s, e) = find_jpeg_app1_exif(bytes)?;
        return try_rotate_existing_exif_app1(bytes, s, e, 1);
    }

    // Fall back to standard Annex K decode tables if a baseline JPEG omitted DHT (e.g. MJPEG).
    let fallback_dc0 = JpegHuffDecoder::from_spec(&ANNEX_K_DC_LUMA_BITS, &ANNEX_K_DC_LUMA_VALS)?;
    let fallback_dc1 = JpegHuffDecoder::from_spec(&ANNEX_K_DC_CHROMA_BITS, &ANNEX_K_DC_CHROMA_VALS)?;
    let fallback_ac0 = JpegHuffDecoder::from_spec(&ANNEX_K_AC_LUMA_BITS, &ANNEX_K_AC_LUMA_VALS)?;
    let fallback_ac1 = JpegHuffDecoder::from_spec(&ANNEX_K_AC_CHROMA_BITS, &ANNEX_K_AC_CHROMA_VALS)?;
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

    let mcu_cols = width_usize / mcu_w;
    let mcu_rows = height_usize / mcu_h;
    let total_mcus = mcu_cols.checked_mul(mcu_rows)?;
    // Guard against absurd decompression bombs (> 16,777,216 MCUs).
    if total_mcus == 0 || total_mcus > 16_777_216 {
        return None;
    }

    // Allocate per-component 2D grids of quantized 8x8 DCT blocks.
    let mut comp_grids: Vec<(usize, usize, Vec<[i16; 64]>)> = Vec::with_capacity(num_comp);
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
    }

    // 1. Huffman-decode all MCUs directly into quantized DCT coefficients (zero IDCT/dequant!).
    let mut reader = JpegBitReader::new(bytes, entropy_offset);
    let mut dc_preds = vec![0i32; num_comp];
    let mut expected_rst = 0u8;

    for mcu_idx in 0..total_mcus {
        if restart_interval > 0 && mcu_idx > 0 && mcu_idx.is_multiple_of(restart_interval) {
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
                    let block = decode_quantized_dct_block(
                        &mut reader,
                        dc_dec,
                        ac_dec,
                        &mut dc_preds[sc.comp_idx],
                    )?;
                    grid[by * blocks_x + bx] = block;
                }
            }
        }
    }

    if !reader.verify_trailing_eoi() {
        return None;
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

    // 3. Re-encode rotated quantized DCT blocks with standard Annex K Huffman tables.
    let enc_dc0 = JpegHuffEncoder::from_spec(&ANNEX_K_DC_LUMA_BITS, &ANNEX_K_DC_LUMA_VALS);
    let enc_ac0 = JpegHuffEncoder::from_spec(&ANNEX_K_AC_LUMA_BITS, &ANNEX_K_AC_LUMA_VALS);
    let enc_dc1 = JpegHuffEncoder::from_spec(&ANNEX_K_DC_CHROMA_BITS, &ANNEX_K_DC_CHROMA_VALS);
    let enc_ac1 = JpegHuffEncoder::from_spec(&ANNEX_K_AC_CHROMA_BITS, &ANNEX_K_AC_CHROMA_VALS);

    let (new_mcu_cols, new_mcu_rows) = if swaps_axes {
        (mcu_rows, mcu_cols)
    } else {
        (mcu_cols, mcu_rows)
    };
    let mut writer = JpegBitWriter::with_capacity(bytes.len().saturating_sub(entropy_offset) + 64);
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

/// Performs true lossless physical DCT-domain rotation (90°/180°/270° CW) on baseline sequential
/// Huffman JPEGs whose dimensions align to MCU boundaries, resetting EXIF Orientation to `1`.
/// Automatically falls back to lossless EXIF Orientation tag update (preserving scan entropy bytes
/// bit-for-bit) for progressive, arithmetic, CMYK, non-MCU-aligned, or edge-case JPEGs.
pub fn lossless_rotate_jpeg_bytes(
    bytes: &[u8],
    clockwise_degrees: i32,
) -> PlatformResult<(Vec<u8>, u16)> {
    if bytes.len() < 4 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return Err(PlatformError::Image("无损旋转仅支持标准 JPEG 照片文件".to_string()));
    }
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
    Ok((out, new_ori))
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

/// Losslessly rotates a JPEG file on disk by updating its EXIF Orientation without re-encoding.
pub fn lossless_rotate_jpeg_file(path: &Path, clockwise_degrees: i32) -> PlatformResult<u16> {
    let bytes =
        fs::read(path).map_err(|e| PlatformError::Image(format!("读取 JPEG 文件失败: {e}")))?;
    let (updated, new_ori) = lossless_rotate_jpeg_bytes(&bytes, clockwise_degrees)?;
    write_file_atomic_best_effort(path, &updated)?;
    Ok(new_ori)
}

/// Losslessly strips EXIF/XMP/IPTC/comment metadata from JPEG or PNG bytes without recompression.
/// Returns `(cleaned_bytes, bytes_stripped)`.
pub fn strip_exif_privacy_bytes(bytes: &[u8]) -> PlatformResult<(Vec<u8>, usize)> {
    // 1. JPEG lossless marker filter
    if bytes.len() >= 4 && bytes[0] == 0xFF && bytes[1] == 0xD8 {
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
            // Strip APP1 (EXIF/XMP), APP13 (IPTC/IRB), COM (Comment)
            let strip = matches!(marker, 0xE1 | 0xED | 0xFE);
            if !strip {
                out.extend_from_slice(&bytes[marker_start..seg_end]);
            }
            i = seg_end;
        }
        let stripped = bytes.len().saturating_sub(out.len());
        return Ok((out, stripped));
    }

    // 2. PNG lossless chunk filter
    if bytes.len() >= 12 && bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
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

    Err(PlatformError::Image(
        "无损隐私清理仅支持 JPEG 与 PNG 格式，其他格式请使用另存为导出纯净副本".to_string(),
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
    let mut tiff = Vec::with_capacity(46);
    tiff.extend_from_slice(b"II");
    tiff.extend_from_slice(&42u16.to_le_bytes());
    tiff.extend_from_slice(&8u32.to_le_bytes());
    tiff.extend_from_slice(&1u16.to_le_bytes());
    // Tag 0x0132 (DateTime), type ASCII (2), count 20, offset 26
    tiff.extend_from_slice(&0x0132u16.to_le_bytes());
    tiff.extend_from_slice(&2u16.to_le_bytes());
    tiff.extend_from_slice(&20u32.to_le_bytes());
    tiff.extend_from_slice(&26u32.to_le_bytes());
    tiff.extend_from_slice(&0u32.to_le_bytes());
    tiff.extend_from_slice(dt_bytes_20);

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
    let tiff_len = seg_end - tiff_start;
    let r = EndianBytes::from_tiff(&bytes[tiff_start..seg_end])?;
    let le = r.le;
    let ifd0_off = r.u32_at(4)? as usize;
    let mut out = bytes.to_vec();
    let (u0, exif_sub) = overwrite_ifd_datetime_tags(
        &mut out,
        tiff_start,
        tiff_len,
        ifd0_off,
        le,
        dt_20,
        &[0x0132],
    );
    let mut total_updated = u0;
    if let Some(sub_off) = exif_sub {
        let (u1, _) = overwrite_ifd_datetime_tags(
            &mut out,
            tiff_start,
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
    let new_tiff = relocate_ifd0_with_extra_entry(
        &bytes[tiff_start..seg_end],
        0x0132,
        2,
        20,
        [0; 4],
        dt_20,
    )?;
    let new_seg_len = (2 + 6 + new_tiff.len()) as u16;
    let mut rebuilt = Vec::with_capacity(bytes.len() + 64);
    rebuilt.extend_from_slice(&bytes[..seg_start]);
    rebuilt.extend_from_slice(&[0xFF, 0xE1]);
    rebuilt.extend_from_slice(&new_seg_len.to_be_bytes());
    rebuilt.extend_from_slice(b"Exif\0\0");
    rebuilt.extend_from_slice(&new_tiff);
    rebuilt.extend_from_slice(&bytes[seg_end..]);
    Some(rebuilt)
}

/// Updates existing DateTime / DateTimeOriginal / DateTimeDigitized EXIF tags in JPEG bytes
/// in-place without re-encoding image data (or adds a DateTime tag when missing).
pub fn update_jpeg_exif_datetime_bytes(bytes: &[u8], new_datetime: &str) -> PlatformResult<Vec<u8>> {
    if bytes.len() < 4 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return Err(PlatformError::Image("修改拍摄时间仅支持标准 JPEG 照片文件".to_string()));
    }
    let normalized = normalize_exif_datetime(new_datetime)?;
    let mut dt_20 = [0u8; 20];
    dt_20[..19].copy_from_slice(normalized.as_bytes());
    dt_20[19] = 0;

    let updated_existing = find_jpeg_app1_exif(bytes)
        .and_then(|(s, e)| try_update_existing_exif_datetime(bytes, s, e, &dt_20));
    if let Some(out) = updated_existing {
        return Ok(out);
    }

    // No EXIF APP1 present: insert minimal APP1 with DateTime tag
    let insert_pos = find_jpeg_insert_pos_after_app0(bytes);
    let app1 = build_minimal_exif_app1_with_datetime(&dt_20);
    let mut out = Vec::with_capacity(bytes.len() + app1.len());
    out.extend_from_slice(&bytes[..insert_pos]);
    out.extend_from_slice(&app1);
    out.extend_from_slice(&bytes[insert_pos..]);
    Ok(out)
}

/// Losslessly updates the EXIF shooting datetime on a JPEG file in place.
pub fn update_jpeg_exif_datetime_lossless(path: &Path, new_datetime: &str) -> PlatformResult<()> {
    let bytes =
        fs::read(path).map_err(|e| PlatformError::Image(format!("读取 JPEG 文件失败: {e}")))?;
    let updated = update_jpeg_exif_datetime_bytes(&bytes, new_datetime)?;
    write_file_atomic_best_effort(path, &updated)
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
    fn non_mcu_aligned_jpeg_falls_back_gracefully_to_exif_orientation() {
        // 13x9 is NOT a multiple of 8x8 or 16x16 MCU -> must fall back cleanly to EXIF orientation!
        let frame = RgbaFrame::new(13, 9, vec![180u8; 13 * 9 * 4]).expect("13x9 frame");
        let base_jpg = encode_photo_bytes(&frame, PhotoExportFormat::Jpeg, 90).expect("jpg");
        let orig_sos = find_sos_slice(&base_jpg).to_vec();
        assert!(!orig_sos.is_empty());

        let (rot1, ori1) = lossless_rotate_jpeg_bytes(&base_jpg, 90).expect("rot1");
        assert_eq!(ori1, 6);
        assert_eq!(crate::common::read_exif_orientation(&rot1), 6);
        assert_eq!(find_sos_slice(&rot1), orig_sos.as_slice());

        let (rot2, ori2) = lossless_rotate_jpeg_bytes(&rot1, 90).expect("rot2");
        assert_eq!(ori2, 3);
        assert_eq!(crate::common::read_exif_orientation(&rot2), 3);
        assert_eq!(find_sos_slice(&rot2), orig_sos.as_slice());

        // Lossless EXIF datetime update & privacy strip preserve SOS bit-for-bit
        let dated = update_jpeg_exif_datetime_bytes(&rot2, "2026-08-15 09:45:30").expect("date");
        assert_eq!(find_sos_slice(&dated), orig_sos.as_slice());
        let meta = crate::photo_exif::read_photo_exif_metadata(&dated);
        assert_eq!(meta.date_taken, "2026:08:15 09:45:30");

        let (clean, stripped) = strip_exif_privacy_bytes(&dated).expect("strip");
        assert!(stripped > 0);
        assert_eq!(find_sos_slice(&clean), orig_sos.as_slice());
        assert!(!crate::photo_exif::read_photo_exif_metadata(&clean).has_exif);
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
}
