//! Professional photo format decoding, color profile inspection & gamut mapping,
//! CAD DXF & EPS/AI preview rendering, PSD layer inspection, multi-page TIFF extraction,
//! and lossless JPEG/PNG metadata operations (zero external codec dependencies).

use crate::common::{PlatformError, PlatformResult, RgbaFrame};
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
    for px in rgba.chunks_exact_mut(4) {
        px[0] = 11;
        px[1] = 18;
        px[2] = 32;
        px[3] = 255;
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
    for pair in icc[..scan_limit].chunks_exact(2) {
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

    for px in rgba.chunks_exact_mut(4) {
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

/// Rewrites or inserts the EXIF Orientation tag (`0x0112`) inside JPEG `APP1` while preserving
/// every compressed scan entropy byte bit-for-bit untouched (0% quality loss).
pub fn lossless_rotate_jpeg_bytes(
    bytes: &[u8],
    clockwise_degrees: i32,
) -> PlatformResult<(Vec<u8>, u16)> {
    if bytes.len() < 4 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return Err(PlatformError::Image("无损旋转仅支持标准 JPEG 照片文件".to_string()));
    }
    let cur_ori = u16::from(crate::common::read_exif_orientation(bytes));
    let new_ori = rotate_exif_orientation_cw(cur_ori, clockwise_degrees);

    let updated_existing = find_jpeg_app1_exif(bytes)
        .and_then(|(s, e)| try_rotate_existing_exif_app1(bytes, s, e, new_ori));
    if let Some(out) = updated_existing {
        return Ok((out, new_ori));
    }

    // No EXIF APP1 present: insert a minimal APP1 right after SOI/APP0, keeping all scan bytes identical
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
            .chunks_exact(4)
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

    #[test]
    fn lossless_jpeg_strip_rotate_and_datetime_keep_scan_bytes_identical() {
        let frame = RgbaFrame::new(8, 8, vec![180u8; 8 * 8 * 4]).expect("frame");
        let base_jpg = encode_photo_bytes(&frame, PhotoExportFormat::Jpeg, 90).expect("jpg");
        let orig_sos = find_sos_slice(&base_jpg).to_vec();
        assert!(!orig_sos.is_empty());

        // 1. Lossless rotate 90° CW -> orientation 6, then again -> 3, SOS untouched!
        let (rot1, ori1) = lossless_rotate_jpeg_bytes(&base_jpg, 90).expect("rot1");
        assert_eq!(ori1, 6);
        assert_eq!(crate::common::read_exif_orientation(&rot1), 6);
        assert_eq!(find_sos_slice(&rot1), orig_sos.as_slice());

        let (rot2, ori2) = lossless_rotate_jpeg_bytes(&rot1, 90).expect("rot2");
        assert_eq!(ori2, 3);
        assert_eq!(crate::common::read_exif_orientation(&rot2), 3);
        assert_eq!(find_sos_slice(&rot2), orig_sos.as_slice());

        // 2. Lossless EXIF datetime update preserves SOS bit-for-bit
        let dated = update_jpeg_exif_datetime_bytes(&rot2, "2026-08-15 09:45:30").expect("date");
        assert_eq!(find_sos_slice(&dated), orig_sos.as_slice());
        let meta = crate::photo_exif::read_photo_exif_metadata(&dated);
        assert_eq!(meta.date_taken, "2026:08:15 09:45:30");

        // 3. Lossless EXIF privacy strip removes APP1 completely while keeping SOS bit-for-bit identical
        let (clean, stripped) = strip_exif_privacy_bytes(&dated).expect("strip");
        assert!(stripped > 0);
        assert_eq!(find_sos_slice(&clean), orig_sos.as_slice());
        assert!(!crate::photo_exif::read_photo_exif_metadata(&clean).has_exif);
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
