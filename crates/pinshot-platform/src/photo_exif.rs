//! Pure-Rust EXIF metadata reader (IFD0 / ExifIFD / GPSIFD), animated image inspector &
//! frame extractor (GIF / APNG / Animated WebP), fast thumbnail encoder, and natural
//! human filename sorting for the PinShot Photo Viewer & Studio.

use crate::common::{
    is_svg_photo_path, resize_rgba_bilinear_platform, PlatformError, PlatformResult, RgbaFrame,
};
use image::codecs::gif::GifDecoder;
use image::codecs::jpeg::JpegEncoder;
use image::{AnimationDecoder, ExtendedColorType};
use pinshot_core::{PhotoExifMetadata, PhotoExportFormat};
use std::cmp::Ordering;
use std::fs;
use std::io::Cursor;
use std::path::Path;

/// Animation metadata discovered from a photo file header / container.
#[derive(Debug, Clone, Default)]
pub struct PhotoAnimationInfo {
    pub is_animated: bool,
    pub frame_count: u32,
    pub frame_delays_ms: Vec<u32>,
}

/// Human-friendly natural filename comparison (`img2.jpg` < `img10.jpg`), ASCII case-insensitive.
pub fn natural_cmp_str(a: &str, b: &str) -> Ordering {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    let mut i = 0usize;
    let mut j = 0usize;
    while i < ab.len() && j < bb.len() {
        if ab[i].is_ascii_digit() && bb[j].is_ascii_digit() {
            let mut ai = i;
            while ai < ab.len() && ab[ai] == b'0' {
                ai += 1;
            }
            let mut aj = j;
            while aj < bb.len() && bb[aj] == b'0' {
                aj += 1;
            }
            let mut ae = ai;
            while ae < ab.len() && ab[ae].is_ascii_digit() {
                ae += 1;
            }
            let mut be = aj;
            while be < bb.len() && bb[be].is_ascii_digit() {
                be += 1;
            }
            let alen = ae - ai;
            let blen = be - aj;
            if alen != blen {
                return alen.cmp(&blen);
            }
            let cmp = ab[ai..ae].cmp(&bb[aj..be]);
            if cmp != Ordering::Equal {
                return cmp;
            }
            // Equal numeric value: shorter leading zeros first for deterministic tie-breaking
            let raw_cmp = (ae - i).cmp(&(be - j));
            if raw_cmp != Ordering::Equal {
                return raw_cmp;
            }
            i = ae;
            j = be;
        } else {
            let ca = ab[i].to_ascii_lowercase();
            let cb = bb[j].to_ascii_lowercase();
            if ca != cb {
                return ca.cmp(&cb);
            }
            i += 1;
            j += 1;
        }
    }
    ab.len().cmp(&bb.len())
}

// =============================================================================
// Full Pure-Rust EXIF Reader (JPEG APP1 / TIFF / DNG / WebP EXIF)
// =============================================================================

struct TiffReader<'a> {
    data: &'a [u8],
    le: bool,
}

impl<'a> TiffReader<'a> {
    fn new(data: &'a [u8]) -> Option<Self> {
        if data.len() < 8 {
            return None;
        }
        let le = match &data[0..2] {
            b"II" => true,
            b"MM" => false,
            _ => return None,
        };
        let reader = Self { data, le };
        if reader.u16_at(2)? != 42 {
            return None;
        }
        Some(reader)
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

    fn i32_at(&self, off: usize) -> Option<i32> {
        let s: [u8; 4] = self.data.get(off..off + 4)?.try_into().ok()?;
        Some(if self.le {
            i32::from_le_bytes(s)
        } else {
            i32::from_be_bytes(s)
        })
    }

    fn entry_value_offset(&self, entry_off: usize, total_bytes: usize) -> Option<usize> {
        if total_bytes <= 4 {
            Some(entry_off + 8)
        } else {
            let rel = self.u32_at(entry_off + 8)? as usize;
            if rel.checked_add(total_bytes)? <= self.data.len() {
                Some(rel)
            } else {
                None
            }
        }
    }

    fn read_ascii(&self, entry_off: usize, count: usize) -> Option<String> {
        if count == 0 || count > 2048 {
            return None;
        }
        let off = self.entry_value_offset(entry_off, count)?;
        let slice = self.data.get(off..off + count)?;
        let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
        let txt = String::from_utf8_lossy(&slice[..end]).trim().to_string();
        if txt.is_empty() {
            None
        } else {
            Some(txt)
        }
    }

    fn read_u16_or_u32(&self, entry_off: usize, field_type: u16) -> Option<u32> {
        match field_type {
            3 => self.u16_at(entry_off + 8).map(u32::from),
            4 => self.u32_at(entry_off + 8),
            _ => None,
        }
    }

    fn read_urational(&self, entry_off: usize, index: usize) -> Option<(u32, u32)> {
        let count_off = self.entry_value_offset(entry_off, (index + 1).checked_mul(8)?)?;
        let pos = count_off.checked_add(index.checked_mul(8)?)?;
        let num = self.u32_at(pos)?;
        let den = self.u32_at(pos + 4)?;
        if den == 0 {
            return None;
        }
        Some((num, den))
    }

    fn read_srational(&self, entry_off: usize, index: usize) -> Option<(i32, i32)> {
        let count_off = self.entry_value_offset(entry_off, (index + 1).checked_mul(8)?)?;
        let pos = count_off.checked_add(index.checked_mul(8)?)?;
        let num = self.i32_at(pos)?;
        let den = self.i32_at(pos + 4)?;
        if den == 0 {
            return None;
        }
        Some((num, den))
    }

    fn iter_ifd(&self, ifd_off: usize) -> Vec<(u16, u16, usize, usize)> {
        let Some(count) = self.u16_at(ifd_off).map(usize::from) else {
            return Vec::new();
        };
        let capped = count.min(256);
        let mut out = Vec::with_capacity(capped);
        for i in 0..capped {
            let Some(entry_off) = ifd_off.checked_add(2).and_then(|v| v.checked_add(i * 12)) else {
                break;
            };
            if entry_off + 12 > self.data.len() {
                break;
            }
            let Some(tag) = self.u16_at(entry_off) else {
                continue;
            };
            let Some(ftype) = self.u16_at(entry_off + 2) else {
                continue;
            };
            let Some(cnt) = self.u32_at(entry_off + 4).map(|v| v as usize) else {
                continue;
            };
            out.push((tag, ftype, cnt, entry_off));
        }
        out
    }
}

fn format_exposure_time(num: u32, den: u32) -> String {
    if num == 0 || den == 0 {
        return String::new();
    }
    let val = f64::from(num) / f64::from(den);
    if val >= 1.0 {
        if (val - val.round()).abs() < 0.05 {
            format!("{} s", val.round() as u32)
        } else {
            format!("{val:.1} s")
        }
    } else {
        let inv = (f64::from(den) / f64::from(num)).round().max(1.0) as u32;
        format!("1/{inv} s")
    }
}

fn format_f_number(num: u32, den: u32) -> String {
    if num == 0 || den == 0 {
        return String::new();
    }
    let f = f64::from(num) / f64::from(den);
    if (f - f.round()).abs() < 0.04 {
        format!("f/{:.0}", f.round())
    } else {
        format!("f/{f:.1}")
    }
}

fn format_focal_mm(num: u32, den: u32) -> String {
    if num == 0 || den == 0 {
        return String::new();
    }
    let mm = f64::from(num) / f64::from(den);
    if (mm - mm.round()).abs() < 0.05 {
        format!("{} mm", mm.round() as u32)
    } else {
        format!("{mm:.1} mm")
    }
}

fn format_exposure_bias(num: i32, den: i32) -> String {
    if den == 0 {
        return String::new();
    }
    let ev = f64::from(num) / f64::from(den);
    if ev.abs() < 0.05 {
        "0 EV".to_string()
    } else if ev > 0.0 {
        format!("+{ev:.1} EV")
    } else {
        format!("{ev:.1} EV")
    }
}

fn parse_tiff_exif_full(tiff: &[u8]) -> Option<PhotoExifMetadata> {
    let r = TiffReader::new(tiff)?;
    let ifd0_off = r.u32_at(4)? as usize;
    let mut meta = PhotoExifMetadata::default();
    let mut exif_ifd_off: Option<usize> = None;
    let mut gps_ifd_off: Option<usize> = None;
    let mut res_unit: u32 = 2; // 2 = inch (DPI), 3 = cm
    let mut raw_dpi_x: Option<f64> = None;
    let mut raw_dpi_y: Option<f64> = None;

    for (tag, ftype, cnt, off) in r.iter_ifd(ifd0_off) {
        match tag {
            0x010F if ftype == 2 => {
                if let Some(s) = r.read_ascii(off, cnt) {
                    meta.camera_make = s;
                }
            }
            0x0110 if ftype == 2 => {
                if let Some(s) = r.read_ascii(off, cnt) {
                    meta.camera_model = s;
                }
            }
            0x011A if ftype == 5 => {
                if let Some((n, d)) = r.read_urational(off, 0) {
                    raw_dpi_x = Some(f64::from(n) / f64::from(d));
                }
            }
            0x011B if ftype == 5 => {
                if let Some((n, d)) = r.read_urational(off, 0) {
                    raw_dpi_y = Some(f64::from(n) / f64::from(d));
                }
            }
            0x0128 => {
                if let Some(v) = r.read_u16_or_u32(off, ftype) {
                    res_unit = v;
                }
            }
            0x0131 if ftype == 2 => {
                if let Some(s) = r.read_ascii(off, cnt) {
                    meta.software = s;
                }
            }
            0x0132 if ftype == 2 && meta.date_taken.is_empty() => {
                if let Some(s) = r.read_ascii(off, cnt) {
                    meta.date_taken = s;
                }
            }
            0x8769 => {
                exif_ifd_off = r.read_u16_or_u32(off, ftype).map(|v| v as usize);
            }
            0x8825 => {
                gps_ifd_off = r.read_u16_or_u32(off, ftype).map(|v| v as usize);
            }
            _ => {}
        }
    }

    let unit_scale = if res_unit == 3 { 2.54 } else { 1.0 };
    if let Some(x) = raw_dpi_x {
        let dpi = (x * unit_scale).round() as u32;
        if (1..=10000).contains(&dpi) {
            meta.dpi_x = Some(dpi);
        }
    }
    if let Some(y) = raw_dpi_y {
        let dpi = (y * unit_scale).round() as u32;
        if (1..=10000).contains(&dpi) {
            meta.dpi_y = Some(dpi);
        }
    }

    if let Some(eoff) = exif_ifd_off {
        for (tag, ftype, cnt, off) in r.iter_ifd(eoff) {
            match tag {
                0x829A if ftype == 5 => {
                    if let Some((n, d)) = r.read_urational(off, 0) {
                        meta.exposure_time = format_exposure_time(n, d);
                    }
                }
                0x829D if ftype == 5 => {
                    if let Some((n, d)) = r.read_urational(off, 0) {
                        meta.f_number = format_f_number(n, d);
                    }
                }
                0x8827 => {
                    if let Some(iso) = r.read_u16_or_u32(off, ftype) {
                        if iso > 0 {
                            meta.iso = Some(iso);
                        }
                    }
                }
                0x9003 if ftype == 2 => {
                    if let Some(s) = r.read_ascii(off, cnt) {
                        meta.date_taken = s;
                    }
                }
                0x9204 if ftype == 10 => {
                    if let Some((n, d)) = r.read_srational(off, 0) {
                        meta.exposure_bias = format_exposure_bias(n, d);
                    }
                }
                0x9207 => {
                    if let Some(m) = r.read_u16_or_u32(off, ftype) {
                        meta.metering_mode = match m {
                            1 => "平均测光",
                            2 => "中央重点测光",
                            3 => "点测光",
                            4 => "多点测光",
                            5 => "评价/矩阵测光",
                            6 => "局部测光",
                            _ => "",
                        }
                        .to_string();
                    }
                }
                0x9209 => {
                    if let Some(f) = r.read_u16_or_u32(off, ftype) {
                        meta.flash = if (f & 1) != 0 {
                            "已闪光".to_string()
                        } else {
                            "未闪光".to_string()
                        };
                    }
                }
                0x920A if ftype == 5 => {
                    if let Some((n, d)) = r.read_urational(off, 0) {
                        meta.focal_length = format_focal_mm(n, d);
                    }
                }
                0xA001 => {
                    if let Some(cs) = r.read_u16_or_u32(off, ftype) {
                        meta.color_space = match cs {
                            1 => "sRGB".to_string(),
                            2 => "Adobe RGB".to_string(),
                            0xFFFF => "未校准 / 广色域".to_string(),
                            _ => String::new(),
                        };
                    }
                }
                0xA403 => {
                    if let Some(wb) = r.read_u16_or_u32(off, ftype) {
                        meta.white_balance = if wb == 0 {
                            "自动白平衡".to_string()
                        } else {
                            "手动白平衡".to_string()
                        };
                    }
                }
                0xA405 => {
                    if let Some(fl35) = r.read_u16_or_u32(off, ftype) {
                        if fl35 > 0 {
                            meta.focal_length_35mm = format!("{fl35} mm");
                        }
                    }
                }
                0xA434 if ftype == 2 => {
                    if let Some(s) = r.read_ascii(off, cnt) {
                        meta.lens_model = s;
                    }
                }
                _ => {}
            }
        }
    }

    if let Some(goff) = gps_ifd_off {
        let mut lat_ref = String::new();
        let mut lon_ref = String::new();
        let mut lat_deg: Option<f64> = None;
        let mut lon_deg: Option<f64> = None;
        for (tag, ftype, cnt, off) in r.iter_ifd(goff) {
            match tag {
                0x0001 if ftype == 2 => {
                    if let Some(s) = r.read_ascii(off, cnt) {
                        lat_ref = s.to_ascii_uppercase();
                    }
                }
                0x0002 if ftype == 5 && cnt >= 3 => {
                    if let (Some((d1, d2)), Some((m1, m2)), Some((s1, s2))) = (
                        r.read_urational(off, 0),
                        r.read_urational(off, 1),
                        r.read_urational(off, 2),
                    ) {
                        let deg = f64::from(d1) / f64::from(d2)
                            + (f64::from(m1) / f64::from(m2)) / 60.0
                            + (f64::from(s1) / f64::from(s2)) / 3600.0;
                        if (0.0..=90.0).contains(&deg) {
                            lat_deg = Some(deg);
                        }
                    }
                }
                0x0003 if ftype == 2 => {
                    if let Some(s) = r.read_ascii(off, cnt) {
                        lon_ref = s.to_ascii_uppercase();
                    }
                }
                0x0004 if ftype == 5 && cnt >= 3 => {
                    if let (Some((d1, d2)), Some((m1, m2)), Some((s1, s2))) = (
                        r.read_urational(off, 0),
                        r.read_urational(off, 1),
                        r.read_urational(off, 2),
                    ) {
                        let deg = f64::from(d1) / f64::from(d2)
                            + (f64::from(m1) / f64::from(m2)) / 60.0
                            + (f64::from(s1) / f64::from(s2)) / 3600.0;
                        if (0.0..=180.0).contains(&deg) {
                            lon_deg = Some(deg);
                        }
                    }
                }
                _ => {}
            }
        }
        if let Some(lat) = lat_deg {
            let signed = if lat_ref.starts_with('S') { -lat } else { lat };
            meta.gps_lat = Some((signed * 1_000_000.0).round() / 1_000_000.0);
        }
        if let Some(lon) = lon_deg {
            let signed = if lon_ref.starts_with('W') { -lon } else { lon };
            meta.gps_lon = Some((signed * 1_000_000.0).round() / 1_000_000.0);
        }
    }

    meta.has_exif = !meta.camera_make.is_empty()
        || !meta.camera_model.is_empty()
        || !meta.lens_model.is_empty()
        || !meta.date_taken.is_empty()
        || !meta.exposure_time.is_empty()
        || !meta.f_number.is_empty()
        || meta.iso.is_some()
        || !meta.focal_length.is_empty()
        || !meta.software.is_empty()
        || meta.dpi_x.is_some()
        || meta.gps_lat.is_some();

    Some(meta)
}

/// Extracts complete EXIF shooting metadata from JPEG APP1, TIFF/DNG, or WebP EXIF chunks.
pub fn read_photo_exif_metadata(bytes: &[u8]) -> PhotoExifMetadata {
    // Direct TIFF / DNG
    if bytes.starts_with(b"II\x2A\x00") || bytes.starts_with(b"MM\x00\x2A") {
        return parse_tiff_exif_full(bytes).unwrap_or_default();
    }
    // JPEG APP1 (`FF E1`)
    if bytes.len() >= 4 && bytes[0] == 0xFF && bytes[1] == 0xD8 {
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
            if marker == 0xD9 || marker == 0xDA {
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
            if marker == 0xE1 && seg_len >= 16 && bytes.get(i + 2..i + 8) == Some(b"Exif\0\0") {
                if let Some(meta) = parse_tiff_exif_full(&bytes[i + 8..i + seg_len]) {
                    return meta;
                }
            }
            i += seg_len;
        }
    }
    // WebP RIFF `EXIF` chunk
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        let mut i = 12usize;
        while i + 8 <= bytes.len() {
            let chunk_id = &bytes[i..i + 4];
            let chunk_len =
                u32::from_le_bytes([bytes[i + 4], bytes[i + 5], bytes[i + 6], bytes[i + 7]])
                    as usize;
            let data_start = i + 8;
            let Some(data_end) = data_start.checked_add(chunk_len) else {
                break;
            };
            if data_end > bytes.len() {
                break;
            }
            if chunk_id == b"EXIF" {
                let payload = &bytes[data_start..data_end];
                let tiff_slice = payload.strip_prefix(b"Exif\0\0").unwrap_or(payload);
                if let Some(meta) = parse_tiff_exif_full(tiff_slice) {
                    return meta;
                }
            }
            i = data_end + (chunk_len & 1);
        }
    }
    PhotoExifMetadata::default()
}

// =============================================================================
// Animated Image Inspection (GIF / Animated WebP / APNG) & Frame Extraction
// =============================================================================

fn detect_apng_frame_count(bytes: &[u8]) -> u32 {
    if bytes.len() < 33 || !bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return 1;
    }
    let mut i = 8usize;
    while i + 12 <= bytes.len() {
        let len = u32::from_be_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]) as usize;
        let kind = &bytes[i + 4..i + 8];
        if kind == b"acTL" && len >= 8 && i + 16 <= bytes.len() {
            let num_frames =
                u32::from_be_bytes([bytes[i + 8], bytes[i + 9], bytes[i + 10], bytes[i + 11]]);
            return num_frames.max(1);
        }
        if kind == b"IDAT" || kind == b"IEND" {
            break;
        }
        let Some(next) = i.checked_add(12).and_then(|v| v.checked_add(len)) else {
            break;
        };
        i = next;
    }
    1
}

fn detect_animated_webp_frame_count(bytes: &[u8]) -> u32 {
    if bytes.len() < 20 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WEBP" {
        return 1;
    }
    let mut i = 12usize;
    let mut has_anim = false;
    let mut anmf_count = 0u32;
    while i + 8 <= bytes.len() {
        let cid = &bytes[i..i + 4];
        let clen = u32::from_le_bytes([bytes[i + 4], bytes[i + 5], bytes[i + 6], bytes[i + 7]]) as usize;
        if cid == b"ANIM" {
            has_anim = true;
        } else if cid == b"ANMF" {
            anmf_count = anmf_count.saturating_add(1);
        }
        let Some(next) = i
            .checked_add(8)
            .and_then(|v| v.checked_add(clen))
            .and_then(|v| v.checked_add(clen & 1))
        else {
            break;
        };
        i = next;
    }
    if has_anim && anmf_count > 1 {
        anmf_count
    } else {
        1
    }
}

/// Inspects GIF / APNG / Animated WebP bytes to detect animation status, frame count, and delays.
pub fn inspect_photo_animation(bytes: &[u8], format_label: &str) -> PhotoAnimationInfo {
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        if let Ok(decoder) = GifDecoder::new(Cursor::new(bytes)) {
            let mut delays = Vec::new();
            for frame_res in decoder.into_frames().take(500) {
                if let Ok(frame) = frame_res {
                    let (num, den) = frame.delay().numer_denom_ms();
                    let ms = if den == 0 {
                        100
                    } else {
                        (u64::from(num) / u64::from(den)).clamp(20, 10_000) as u32
                    };
                    delays.push(ms);
                } else {
                    break;
                }
            }
            if delays.len() > 1 {
                return PhotoAnimationInfo {
                    is_animated: true,
                    frame_count: delays.len() as u32,
                    frame_delays_ms: delays,
                };
            }
        }
        return PhotoAnimationInfo::default();
    }

    if format_label.eq_ignore_ascii_case("PNG") {
        let n = detect_apng_frame_count(bytes);
        if n > 1 {
            return PhotoAnimationInfo {
                is_animated: true,
                frame_count: n,
                frame_delays_ms: Vec::new(),
            };
        }
    } else if format_label.eq_ignore_ascii_case("WEBP") {
        let n = detect_animated_webp_frame_count(bytes);
        if n > 1 {
            return PhotoAnimationInfo {
                is_animated: true,
                frame_count: n,
                frame_delays_ms: Vec::new(),
            };
        }
    }
    PhotoAnimationInfo::default()
}

/// Decodes a specific 0-based frame of an animated GIF into an `RgbaFrame`.
pub fn decode_gif_frame_rgba(bytes: &[u8], frame_index: u32) -> PlatformResult<RgbaFrame> {
    let decoder = GifDecoder::new(Cursor::new(bytes))
        .map_err(|e| PlatformError::Image(format!("解码 GIF 动画失败: {e}")))?;
    let mut frames = decoder.into_frames();
    let idx = frame_index as usize;
    let target = frames
        .nth(idx)
        .ok_or_else(|| PlatformError::Image(format!("GIF 不存在第 {} 帧", frame_index + 1)))?
        .map_err(|e| PlatformError::Image(format!("读取 GIF 第 {} 帧失败: {e}", frame_index + 1)))?;
    let buf = target.into_buffer();
    RgbaFrame::new(buf.width(), buf.height(), buf.into_raw())
}

/// Extracts all frames of a GIF animation (up to 300 frames) as numbered PNG files into `target_dir`.
pub fn extract_gif_frames_to_dir(
    bytes: &[u8],
    target_dir: &Path,
    stem: &str,
) -> PlatformResult<u32> {
    let decoder = GifDecoder::new(Cursor::new(bytes))
        .map_err(|e| PlatformError::Image(format!("解析 GIF 动图失败: {e}")))?;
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
        "gif_frame".to_string()
    } else {
        safe_stem
    };
    let mut exported = 0u32;
    for (idx, frame_res) in decoder.into_frames().take(300).enumerate() {
        let frame = frame_res
            .map_err(|e| PlatformError::Image(format!("拆解第 {} 帧失败: {e}", idx + 1)))?;
        let buf = frame.into_buffer();
        let rgba = RgbaFrame::new(buf.width(), buf.height(), buf.into_raw())?;
        let png = crate::common::encode_photo_bytes(&rgba, PhotoExportFormat::Png, 95)?;
        let fname = format!("{prefix}_frame_{:04}.png", idx + 1);
        fs::write(target_dir.join(fname), png)
            .map_err(|e| PlatformError::Image(format!("写出拆帧图片失败: {e}")))?;
        exported = exported.saturating_add(1);
    }
    if exported == 0 {
        return Err(PlatformError::Image("该动图不含可导出的图像帧".to_string()));
    }
    Ok(exported)
}

/// Decodes a local photo file into a compact JPEG thumbnail (or sanitized SVG pass-through)
/// for ultra-fast filmstrip and gallery grid browsing.
pub fn decode_photo_thumbnail_jpeg(
    path: &Path,
    max_edge: u32,
) -> PlatformResult<(Vec<u8>, &'static str)> {
    const MAX_THUMB_SOURCE_BYTES: u64 = 128 * 1024 * 1024;
    let meta = fs::metadata(path)
        .map_err(|e| PlatformError::Image(format!("读取缩略图文件信息失败: {e}")))?;
    if meta.len() > MAX_THUMB_SOURCE_BYTES {
        return Err(PlatformError::Image("图片体积过大，跳过缩略图生成".to_string()));
    }
    if is_svg_photo_path(path) {
        if meta.len() > 2 * 1024 * 1024 {
            return Err(PlatformError::Image("SVG 体积过大，跳过缩略图".to_string()));
        }
        let raw = fs::read(path)
            .map_err(|e| PlatformError::Image(format!("读取 SVG 缩略图失败: {e}")))?;
        return Ok((raw, "image/svg+xml"));
    }

    let edge = max_edge.clamp(96, 480);
    let decoded = crate::decode_photo_file_universal(path, edge)?;
    let frame = if decoded.frame.width > edge || decoded.frame.height > edge {
        let scale = f64::from(edge) / f64::from(decoded.frame.width.max(decoded.frame.height));
        let tw = ((f64::from(decoded.frame.width) * scale).round() as u32).max(1);
        let th = ((f64::from(decoded.frame.height) * scale).round() as u32).max(1);
        resize_rgba_bilinear_platform(&decoded.frame, tw, th)
    } else {
        decoded.frame
    };

    // Composite onto light neutral backdrop for clean JPEG filmstrip preview of transparent PNG/ICO
    let px_count = (frame.width as usize).saturating_mul(frame.height as usize);
    let mut rgb = Vec::with_capacity(px_count * 3);
    for px in frame.rgba.as_chunks::<4>().0.iter().take(px_count) {
        let a = u16::from(px[3]);
        if a == 255 {
            rgb.push(px[0]);
            rgb.push(px[1]);
            rgb.push(px[2]);
        } else {
            let inv = 255 - a;
            rgb.push(((u16::from(px[0]) * a + 30 * inv + 127) / 255) as u8);
            rgb.push(((u16::from(px[1]) * a + 34 * inv + 127) / 255) as u8);
            rgb.push(((u16::from(px[2]) * a + 42 * inv + 127) / 255) as u8);
        }
    }
    let mut out = Vec::new();
    let mut enc = JpegEncoder::new_with_quality(&mut out, 80);
    enc.encode(&rgb, frame.width, frame.height, ExtendedColorType::Rgb8)
        .map_err(|e| PlatformError::Image(format!("编码缩略图 JPEG 失败: {e}")))?;
    Ok((out, "image/jpeg"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_cmp_orders_numbered_photos_like_file_explorer() {
        let mut names = vec!["img10.jpg", "img2.jpg", "img1.jpg", "IMG_20.png", "IMG_3.png"];
        names.sort_by(|a, b| natural_cmp_str(a, b));
        assert_eq!(
            names,
            vec!["img1.jpg", "img2.jpg", "img10.jpg", "IMG_3.png", "IMG_20.png"]
        );
    }

    #[test]
    fn exif_parser_extracts_make_model_and_shutter_from_synthetic_tiff() {
        // Minimal Little-Endian TIFF with IFD0: Make ("SONY\0") and ExifIFD pointer
        let mut tiff = Vec::new();
        tiff.extend_from_slice(b"II");
        tiff.extend_from_slice(&42u16.to_le_bytes());
        tiff.extend_from_slice(&8u32.to_le_bytes()); // IFD0 offset = 8
        // IFD0: 2 entries -> offset 8..34, next IFD offset 34..38 -> data starts at 38
        tiff.extend_from_slice(&2u16.to_le_bytes());
        // Entry 1: Make (0x010F), ASCII (2), count 5, offset 38
        tiff.extend_from_slice(&0x010Fu16.to_le_bytes());
        tiff.extend_from_slice(&2u16.to_le_bytes());
        tiff.extend_from_slice(&5u32.to_le_bytes());
        tiff.extend_from_slice(&38u32.to_le_bytes());
        // Entry 2: ExifIFD (0x8769), LONG (4), count 1, offset 44
        tiff.extend_from_slice(&0x8769u16.to_le_bytes());
        tiff.extend_from_slice(&4u16.to_le_bytes());
        tiff.extend_from_slice(&1u32.to_le_bytes());
        tiff.extend_from_slice(&44u32.to_le_bytes());
        tiff.extend_from_slice(&0u32.to_le_bytes()); // next IFD = 0
        // Offset 38: "SONY\0\0" (6 bytes to align ExifIFD at 44)
        tiff.extend_from_slice(b"SONY\0\0");
        assert_eq!(tiff.len(), 44);
        // ExifIFD at 44: 2 entries -> 44..70, next=70..74 -> rational data at 74
        tiff.extend_from_slice(&2u16.to_le_bytes());
        // Entry 1: ExposureTime (0x829A), RATIONAL (5), count 1, offset 74
        tiff.extend_from_slice(&0x829Au16.to_le_bytes());
        tiff.extend_from_slice(&5u16.to_le_bytes());
        tiff.extend_from_slice(&1u32.to_le_bytes());
        tiff.extend_from_slice(&74u32.to_le_bytes());
        // Entry 2: ISO (0x8827), SHORT (3), count 1, inline value 800
        tiff.extend_from_slice(&0x8827u16.to_le_bytes());
        tiff.extend_from_slice(&3u16.to_le_bytes());
        tiff.extend_from_slice(&1u32.to_le_bytes());
        tiff.extend_from_slice(&800u16.to_le_bytes());
        tiff.extend_from_slice(&0u16.to_le_bytes());
        tiff.extend_from_slice(&0u32.to_le_bytes()); // next IFD
        assert_eq!(tiff.len(), 74);
        // Offset 74: 1 / 250
        tiff.extend_from_slice(&1u32.to_le_bytes());
        tiff.extend_from_slice(&250u32.to_le_bytes());

        let meta = read_photo_exif_metadata(&tiff);
        assert!(meta.has_exif);
        assert_eq!(meta.camera_make, "SONY");
        assert_eq!(meta.exposure_time, "1/250 s");
        assert_eq!(meta.iso, Some(800));
    }

    #[test]
    fn gif_animation_inspector_and_frame_decoder_work() {
        let f1 = [255u8, 0, 0, 255].repeat(4);
        let f2 = [0u8, 255, 0, 255].repeat(4);
        let gif = pinshot_core::encode_gif89a(&[f1.as_slice(), f2.as_slice()], 2, 2, 10)
            .expect("encode 2-frame gif");
        let info = inspect_photo_animation(&gif, "GIF");
        assert!(info.is_animated);
        assert_eq!(info.frame_count, 2);
        assert_eq!(info.frame_delays_ms.len(), 2);

        let decoded1 = decode_gif_frame_rgba(&gif, 1).expect("decode frame 1");
        assert_eq!((decoded1.width, decoded1.height), (2, 2));
        assert_eq!(&decoded1.rgba[0..4], &[0, 255, 0, 255]);
    }
}
