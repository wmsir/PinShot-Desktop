//! Deep Document Scanner, Exam Question Auto-Segmentation & Mistake Bank Practice PDF,
//! Screen Moire & Dual-Shot Anti-Glare Fusion, Full-Document Layout & Bilingual PDF Translation,
//! Multi-Page Contract Straddle Seal & AcroForm Inspector/Filler, Page-Turn Stillness Auto-Shutter,
//! and Native Electronic PDF Styled Word / Excel / Presentation Extraction.

use super::{
    apply_doc_scan_filter_rgba, bilinear_sample_rgba, build_stored_zip, build_xlsx_from_table,
    clamp01_f32, clamp_u8, decode_pdf_title_string, draw_antialiased_segment_rgba,
    encode_rgba_to_jpeg, escape_xml,
    extract_pages_for_doc, find_dict_array_refs, find_dict_direct_int, find_dict_key_value_pos,
    find_dict_name, find_dict_ref, find_dict_string_bytes, is_pdf_delim, is_pdf_ws, md5_digest,
    order_boxes_multi_column, parse_pdf_doc, parse_pdf_hex_string, parse_pdf_literal_string,
    parse_pdf_uint, skip_pdf_ws_and_comments, BookPageFrame, DocMergedCellRange, DocOcrLineBox,
    DocRecognizedTable, DocScanFilter, LocalPaperBg, ParsedPdfDoc, PdfStampShape, PdfStampSpec,
    PptxLayoutMode, StoredZipEntry, MAX_DOC_EXPORT_PAGES, PPTX_SLIDE_CX_EMU, PPTX_SLIDE_CY_EMU,
    PPTX_SLIDE_LAYOUT_RELS, PPTX_SLIDE_LAYOUT_XML, PPTX_SLIDE_MASTER_RELS, PPTX_SLIDE_MASTER_XML,
    PPTX_THEME_XML,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::io::Write as _;

const A4_PT_W: f64 = 595.28;
const A4_PT_H: f64 = 841.89;

fn sha256_hex_bytes(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    let mut s = String::with_capacity(64);
    for b in digest {
        let _ = write!(s, "{b:02x}");
    }
    s
}

fn parse_rgb_hex_or_default(hex: &str, fallback: [u8; 3]) -> [u8; 3] {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&clean[0..2], 16),
            u8::from_str_radix(&clean[2..4], 16),
            u8::from_str_radix(&clean[4..6], 16),
        ) {
            return [r, g, b];
        }
    }
    fallback
}

fn rgb_to_hex_upper(rgb: [u8; 3]) -> String {
    format!("{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2])
}

// =============================================================================
// 0. Internal RFC 1950 / RFC 1951 Flate Stream Decoder & Vector PDF Text Helper
// =============================================================================

struct ZlibBitReader<'a> {
    data: &'a [u8],
    byte_pos: usize,
    bit_buf: u32,
    bit_cnt: u32,
}

impl<'a> ZlibBitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            byte_pos: 0,
            bit_buf: 0,
            bit_cnt: 0,
        }
    }

    fn read_bits(&mut self, count: u32) -> Option<u32> {
        while self.bit_cnt < count {
            let b = *self.data.get(self.byte_pos)?;
            self.byte_pos += 1;
            self.bit_buf |= u32::from(b) << self.bit_cnt;
            self.bit_cnt += 8;
        }
        let mask = if count == 32 {
            u32::MAX
        } else {
            (1u32 << count) - 1
        };
        let val = self.bit_buf & mask;
        self.bit_buf >>= count;
        self.bit_cnt -= count;
        Some(val)
    }

    fn read_u16_aligned(&mut self) -> Option<u16> {
        let drop_bits = self.bit_cnt % 8;
        if drop_bits > 0 {
            self.bit_buf >>= drop_bits;
            self.bit_cnt -= drop_bits;
        }
        let lo = self.read_bits(8)? as u16;
        let hi = self.read_bits(8)? as u16;
        Some(lo | (hi << 8))
    }
}

struct ZlibHuffTable {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

impl ZlibHuffTable {
    fn from_code_lengths(lengths: &[u8]) -> Option<Self> {
        let mut counts = [0u16; 16];
        for &len in lengths {
            if usize::from(len) >= 16 {
                return None;
            }
            if len > 0 {
                counts[usize::from(len)] = counts[usize::from(len)].saturating_add(1);
            }
        }
        let mut offsets = [0usize; 16];
        let mut total = 0usize;
        for (off_slot, &cnt) in offsets.iter_mut().zip(counts.iter()).skip(1) {
            *off_slot = total;
            total += usize::from(cnt);
        }
        let mut symbols = vec![0u16; total];
        for (sym, &len) in lengths.iter().enumerate() {
            if len > 0 {
                let slot = offsets[usize::from(len)];
                if slot < symbols.len() {
                    symbols[slot] = sym as u16;
                    offsets[usize::from(len)] += 1;
                }
            }
        }
        Some(Self { counts, symbols })
    }

    fn decode_sym(&self, br: &mut ZlibBitReader<'_>) -> Option<u16> {
        let mut code = 0i32;
        let mut first = 0i32;
        let mut index = 0usize;
        for &cnt_u16 in self.counts.iter().skip(1) {
            let bit = br.read_bits(1)? as i32;
            code = (code << 1) | bit;
            let cnt = i32::from(cnt_u16);
            if code - cnt < first {
                let pos = index + (code - first) as usize;
                return self.symbols.get(pos).copied();
            }
            index += cnt as usize;
            first = (first + cnt) << 1;
        }
        None
    }
}

fn inflate_raw_deflate_bytes(input: &[u8], max_out: usize) -> Option<Vec<u8>> {
    const LEN_BASE: [usize; 29] = [
        3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115,
        131, 163, 195, 227, 258,
    ];
    const LEN_EXTRA: [u32; 29] = [
        0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
    ];
    const DIST_BASE: [usize; 30] = [
        1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
        2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
    ];
    const DIST_EXTRA: [u32; 30] = [
        0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12,
        13, 13,
    ];
    const CL_ORDER: [usize; 19] = [
        16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
    ];

    let mut br = ZlibBitReader::new(input);
    let mut out = Vec::with_capacity(input.len().saturating_mul(2).min(max_out));

    loop {
        let bfinal = br.read_bits(1)?;
        let btype = br.read_bits(2)?;
        match btype {
            0 => {
                let len = usize::from(br.read_u16_aligned()?);
                let nlen = usize::from(br.read_u16_aligned()?);
                if (len ^ 0xFFFF) != nlen || out.len().saturating_add(len) > max_out {
                    return None;
                }
                for _ in 0..len {
                    out.push(br.read_bits(8)? as u8);
                }
            }
            1 | 2 => {
                let (lit_tbl, dist_tbl) = if btype == 1 {
                    let mut ll = [0u8; 288];
                    ll[0..=143].fill(8);
                    ll[144..=255].fill(9);
                    ll[256..=279].fill(7);
                    ll[280..=287].fill(8);
                    let dl = [5u8; 32];
                    (
                        ZlibHuffTable::from_code_lengths(&ll)?,
                        ZlibHuffTable::from_code_lengths(&dl)?,
                    )
                } else {
                    let hlit = br.read_bits(5)? as usize + 257;
                    let hdist = br.read_bits(5)? as usize + 1;
                    let hclen = br.read_bits(4)? as usize + 4;
                    let mut cl = [0u8; 19];
                    for &ord in CL_ORDER.iter().take(hclen) {
                        cl[ord] = br.read_bits(3)? as u8;
                    }
                    let cl_tbl = ZlibHuffTable::from_code_lengths(&cl)?;
                    let total = hlit + hdist;
                    let mut lens = Vec::with_capacity(total);
                    while lens.len() < total {
                        let sym = cl_tbl.decode_sym(&mut br)?;
                        match sym {
                            0..=15 => lens.push(sym as u8),
                            16 => {
                                let prev = *lens.last()?;
                                let rep = br.read_bits(2)? as usize + 3;
                                for _ in 0..rep {
                                    if lens.len() < total {
                                        lens.push(prev);
                                    }
                                }
                            }
                            17 => {
                                let rep = br.read_bits(3)? as usize + 3;
                                for _ in 0..rep {
                                    if lens.len() < total {
                                        lens.push(0);
                                    }
                                }
                            }
                            18 => {
                                let rep = br.read_bits(7)? as usize + 11;
                                for _ in 0..rep {
                                    if lens.len() < total {
                                        lens.push(0);
                                    }
                                }
                            }
                            _ => return None,
                        }
                    }
                    (
                        ZlibHuffTable::from_code_lengths(&lens[..hlit])?,
                        ZlibHuffTable::from_code_lengths(&lens[hlit..])?,
                    )
                };

                loop {
                    let sym = usize::from(lit_tbl.decode_sym(&mut br)?);
                    if sym < 256 {
                        if out.len() >= max_out {
                            return None;
                        }
                        out.push(sym as u8);
                    } else if sym == 256 {
                        break;
                    } else {
                        let li = sym - 257;
                        if li >= LEN_BASE.len() {
                            return None;
                        }
                        let length = LEN_BASE[li] + br.read_bits(LEN_EXTRA[li])? as usize;
                        let di = usize::from(dist_tbl.decode_sym(&mut br)?);
                        if di >= DIST_BASE.len() {
                            return None;
                        }
                        let dist = DIST_BASE[di] + br.read_bits(DIST_EXTRA[di])? as usize;
                        if dist == 0 || dist > out.len() || out.len().saturating_add(length) > max_out
                        {
                            return None;
                        }
                        for _ in 0..length {
                            let b = out[out.len() - dist];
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

fn decode_pdf_stream_bytes(dict: &[u8], raw_stream: &[u8], max_out: usize) -> Vec<u8> {
    let is_flate = find_dict_name(dict, b"/Filter").as_deref() == Some(b"/FlateDecode")
        || String::from_utf8_lossy(dict).contains("/FlateDecode");
    if !is_flate {
        return raw_stream.to_vec();
    }
    if raw_stream.len() >= 2 {
        let cmf = raw_stream[0];
        let flg = raw_stream[1];
        if (cmf & 0x0F) == 8 && (u16::from(cmf) * 256 + u16::from(flg)) % 31 == 0 {
            let hdr = if (flg & 0x20) != 0 { 6 } else { 2 };
            if raw_stream.len() > hdr {
                if let Some(inflated) = inflate_raw_deflate_bytes(&raw_stream[hdr..], max_out) {
                    return inflated;
                }
            }
        }
    }
    inflate_raw_deflate_bytes(raw_stream, max_out).unwrap_or_else(|| raw_stream.to_vec())
}

/// Expands PDF 1.5+ `/Type /ObjStm` compressed object streams in-place into `doc.objects`
/// so `/AcroForm`, `/Fields`, `/Page`, and `/Annots` inside modern compressed PDFs are fully visible.
fn expand_pdf_object_streams(doc: &mut ParsedPdfDoc) {
    let obj_stm_ids: Vec<u32> = doc
        .objects
        .iter()
        .filter(|(_, o)| find_dict_name(&o.dict_bytes, b"/Type").as_deref() == Some(b"/ObjStm"))
        .map(|(&id, _)| id)
        .collect();

    for stm_id in obj_stm_ids {
        let (n_objs, first_off, decoded) = {
            let Some(stm_obj) = doc.objects.get(&stm_id) else {
                continue;
            };
            let Some(ref raw) = stm_obj.stream_bytes else {
                continue;
            };
            let n = find_dict_direct_int(&stm_obj.dict_bytes, b"/N").unwrap_or(0);
            let first = find_dict_direct_int(&stm_obj.dict_bytes, b"/First").unwrap_or(0);
            if n <= 0 || first < 0 {
                continue;
            }
            let dec = decode_pdf_stream_bytes(&stm_obj.dict_bytes, raw, 8 * 1024 * 1024);
            (n as usize, first as usize, dec)
        };
        if first_off > decoded.len() {
            continue;
        }
        let header_slice = &decoded[..first_off];
        let mut pairs: Vec<(u32, usize)> = Vec::with_capacity(n_objs.min(2048));
        let mut cursor = 0usize;
        for _ in 0..n_objs.min(4096) {
            cursor = skip_pdf_ws_and_comments(header_slice, cursor);
            let Some((obj_num, p1)) = parse_pdf_uint(header_slice, cursor) else {
                break;
            };
            let p2 = skip_pdf_ws_and_comments(header_slice, p1);
            let Some((rel_off, p3)) = parse_pdf_uint(header_slice, p2) else {
                break;
            };
            cursor = p3;
            if let Ok(num_u32) = u32::try_from(obj_num) {
                pairs.push((num_u32, first_off.saturating_add(rel_off as usize)));
            }
        }
        for (idx, &(obj_num, start_abs)) in pairs.iter().enumerate() {
            if doc.objects.contains_key(&obj_num) || start_abs >= decoded.len() {
                continue;
            }
            let end_abs = pairs
                .get(idx + 1)
                .map(|&(_, next_s)| next_s.min(decoded.len()))
                .unwrap_or(decoded.len());
            if end_abs > start_abs {
                doc.objects.insert(
                    obj_num,
                    super::PdfIndirectObj {
                        num: obj_num,
                        gen: 0,
                        dict_bytes: decoded[start_abs..end_abs].to_vec(),
                        stream_bytes: None,
                    },
                );
            }
        }
    }
}

/// Formats a Unicode line into PDF vector text show commands using `/F1` (`/Helvetica`) for pure
/// ASCII and `/F2` (`Type0 /STSong-Light /UniGB-UCS2-H`) for any line containing CJK / Unicode.
fn write_pdf_vector_text_cmd(
    buf: &mut String,
    text: &str,
    x_pt: f64,
    y_pt: f64,
    font_pt: f64,
    rgb: [u8; 3],
) {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return;
    }
    let rf = f64::from(rgb[0]) / 255.0;
    let gf = f64::from(rgb[1]) / 255.0;
    let bf = f64::from(rgb[2]) / 255.0;
    let sz = font_pt.clamp(6.5, 42.0);

    if trimmed.is_ascii() {
        let mut lit = String::with_capacity(trimmed.len() + 4);
        lit.push('(');
        for ch in trimmed.chars() {
            match ch {
                '(' | ')' | '\\' => {
                    lit.push('\\');
                    lit.push(ch);
                }
                c if !c.is_control() => lit.push(c),
                _ => {}
            }
        }
        lit.push(')');
        let _ = writeln!(
            buf,
            "BT {rf:.3} {gf:.3} {bf:.3} rg /F1 {sz:.1} Tf {x_pt:.2} {y_pt:.2} Td {lit} Tj ET"
        );
    } else {
        let mut hex = String::with_capacity(trimmed.len() * 4 + 2);
        hex.push('<');
        for unit in trimmed.encode_utf16() {
            let _ = write!(hex, "{unit:04X}");
        }
        hex.push('>');
        let _ = writeln!(
            buf,
            "BT {rf:.3} {gf:.3} {bf:.3} rg /F2 {sz:.1} Tf {x_pt:.2} {y_pt:.2} Td {hex} Tj ET"
        );
    }
}

fn wrap_unicode_text_lines(text: &str, max_width_pt: f64, font_pt: f64) -> Vec<String> {
    let safe_font = font_pt.max(7.0);
    let max_w = max_width_pt.max(safe_font * 2.0);
    let mut lines = Vec::new();
    for raw_para in text.replace("\r\n", "\n").split('\n') {
        let para = raw_para.trim();
        if para.is_empty() {
            continue;
        }
        let mut cur = String::new();
        let mut cur_w = 0.0f64;
        for ch in para.chars() {
            let ch_w = if ch.is_ascii() {
                safe_font * 0.54
            } else {
                safe_font * 1.02
            };
            if !cur.is_empty() && cur_w + ch_w > max_w {
                lines.push(std::mem::take(&mut cur));
                cur_w = 0.0;
            }
            cur.push(ch);
            cur_w += ch_w;
        }
        if !cur.is_empty() {
            lines.push(cur);
        }
    }
    lines
}

/// Shared vector+image PDF 1.4 assembler registering `/F1` (`Helvetica`) and `/F2`
/// (`STSong-Light` with `/UniGB-UCS2-H` CJK CMap) plus optional per-page JPEG XObjects and
/// optional AcroForm widget dictionaries.
struct VectorCjkPdfPage<'a> {
    width_pt: f64,
    height_pt: f64,
    jpegs: Vec<(&'a [u8], u32, u32, String)>, // (jpeg_bytes, px_w, px_h, xobj_name e.g. "Im0")
    content_stream: String,
    widget_indices: Vec<usize>,
}

struct RebuiltWidgetSpec {
    page_index: usize,
    name: String,
    is_checkbox: bool,
    value: String,
    checked: bool,
    rect_pt: [f32; 4],
}

fn assemble_vector_cjk_pdf_14(
    pages: &[VectorCjkPdfPage<'_>],
    widgets: &[RebuiltWidgetSpec],
    subject_digest: Option<&str>,
) -> Result<Vec<u8>, String> {
    if pages.is_empty() {
        return Err("生成 PDF 至少需要 1 个页面".to_string());
    }
    // Object IDs:
    // 1: Catalog
    // 2: Pages
    // 3: Font F1 (Helvetica)
    // 4: Font F2 (Type0 STSong-Light /UniGB-UCS2-H)
    // 5: CIDFontType0 descendant
    // 6: FontDescriptor
    let mut next_id = 7usize;
    let info_id = subject_digest.map(|_| {
        let id = next_id;
        next_id += 1;
        id
    });

    let mut page_obj_ids = Vec::with_capacity(pages.len());
    let mut page_content_ids = Vec::with_capacity(pages.len());
    let mut page_img_ids: Vec<Vec<usize>> = Vec::with_capacity(pages.len());

    for pg in pages {
        let pid = next_id;
        next_id += 1;
        let cid = next_id;
        next_id += 1;
        let mut iids = Vec::with_capacity(pg.jpegs.len());
        for _ in &pg.jpegs {
            iids.push(next_id);
            next_id += 1;
        }
        page_obj_ids.push(pid);
        page_content_ids.push(cid);
        page_img_ids.push(iids);
    }

    let mut widget_obj_ids = Vec::with_capacity(widgets.len());
    for _ in widgets {
        widget_obj_ids.push(next_id);
        next_id += 1;
    }
    let acroform_id = if widgets.is_empty() {
        None
    } else {
        let id = next_id;
        next_id += 1;
        Some(id)
    };

    let total_objects = next_id - 1;
    let mut offsets = vec![0usize; total_objects + 1];
    let mut out = Vec::with_capacity(pages.len() * 32_768 + 4096);
    out.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");

    // 1: Catalog
    offsets[1] = out.len();
    if let Some(af_id) = acroform_id {
        let _ = writeln!(
            out,
            "1 0 obj\n<< /Type /Catalog /Pages 2 0 R /AcroForm {af_id} 0 R >>\nendobj"
        );
    } else {
        out.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");
    }

    // 2: Pages
    offsets[2] = out.len();
    let _ = write!(out, "2 0 obj\n<< /Type /Pages /Kids [");
    for (i, &pid) in page_obj_ids.iter().enumerate() {
        if i > 0 {
            out.push(b' ');
        }
        let _ = write!(out, "{pid} 0 R");
    }
    let _ = writeln!(out, "] /Count {} >>\nendobj", pages.len());

    // 3..6: Vector Latin & CJK Fonts
    offsets[3] = out.len();
    out.extend_from_slice(
        b"3 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>\nendobj\n",
    );
    offsets[4] = out.len();
    out.extend_from_slice(
        b"4 0 obj\n<< /Type /Font /Subtype /Type0 /BaseFont /STSong-Light /Encoding /UniGB-UCS2-H /DescendantFonts [5 0 R] >>\nendobj\n",
    );
    offsets[5] = out.len();
    out.extend_from_slice(
        b"5 0 obj\n<< /Type /Font /Subtype /CIDFontType0 /BaseFont /STSong-Light /CIDSystemInfo << /Registry (Adobe) /Ordering (GB1) /Supplement 4 >> /FontDescriptor 6 0 R /DW 1000 >>\nendobj\n",
    );
    offsets[6] = out.len();
    out.extend_from_slice(
        b"6 0 obj\n<< /Type /Font /Subtype /FontDescriptor /FontName /STSong-Light /Flags 4 /FontBBox [-25 -254 1000 880] /ItalicAngle 0 /Ascent 880 /Descent -120 /CapHeight 700 /StemV 80 >>\nendobj\n",
    );

    if let (Some(iid), Some(digest_txt)) = (info_id, subject_digest) {
        offsets[iid] = out.len();
        let clean_hex: String = digest_txt
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '-' | '_'))
            .take(120)
            .collect();
        let _ = writeln!(
            out,
            "{iid} 0 obj\n<< /Producer (PinShot) /Subject ({clean_hex}) >>\nendobj"
        );
    }

    for (p_idx, pg) in pages.iter().enumerate() {
        let pid = page_obj_ids[p_idx];
        let cid = page_content_ids[p_idx];
        let iids = &page_img_ids[p_idx];

        let mut xobj_entries = String::new();
        for ((_, _, _, name), &iid) in pg.jpegs.iter().zip(iids.iter()) {
            let _ = write!(xobj_entries, "/{name} {iid} 0 R ");
        }
        let xobj_block = if xobj_entries.is_empty() {
            String::new()
        } else {
            format!("/XObject << {xobj_entries}>> ")
        };

        let mut annots_refs = Vec::new();
        for &w_idx in &pg.widget_indices {
            if let Some(&wid) = widget_obj_ids.get(w_idx) {
                annots_refs.push(format!("{wid} 0 R"));
            }
        }
        for (w_idx, w) in widgets.iter().enumerate() {
            if w.page_index == p_idx {
                let r_str = format!("{} 0 R", widget_obj_ids[w_idx]);
                if !annots_refs.contains(&r_str) {
                    annots_refs.push(r_str);
                }
            }
        }
        let annots_block = if annots_refs.is_empty() {
            String::new()
        } else {
            format!(" /Annots [{}]", annots_refs.join(" "))
        };

        offsets[pid] = out.len();
        let _ = writeln!(
            out,
            "{pid} 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.2} {:.2}] /Resources << /Font << /F1 3 0 R /F2 4 0 R >> {xobj_block}/ProcSet [/PDF /Text /ImageC] >> /Contents {cid} 0 R{annots_block} >>\nendobj",
            pg.width_pt, pg.height_pt
        );

        let stream_bytes = pg.content_stream.as_bytes();
        offsets[cid] = out.len();
        let _ = write!(
            out,
            "{cid} 0 obj\n<< /Length {} >>\nstream\n",
            stream_bytes.len()
        );
        out.extend_from_slice(stream_bytes);
        out.extend_from_slice(b"\nendstream\nendobj\n");

        for ((jpg, w, h, _), &iid) in pg.jpegs.iter().zip(iids.iter()) {
            offsets[iid] = out.len();
            let _ = write!(
                out,
                "{iid} 0 obj\n<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n",
                jpg.len()
            );
            out.extend_from_slice(jpg);
            out.extend_from_slice(b"\nendstream\nendobj\n");
        }
    }

    for (w_idx, w) in widgets.iter().enumerate() {
        let wid = widget_obj_ids[w_idx];
        let pid = page_obj_ids
            .get(w.page_index)
            .copied()
            .unwrap_or(page_obj_ids[0]);
        offsets[wid] = out.len();
        let t_hex = encode_pdf_utf16be_hex(&w.name);
        let [x0, y0, x1, y1] = w.rect_pt;
        if w.is_checkbox {
            let state_name = if w.checked { "/Yes" } else { "/Off" };
            let _ = writeln!(
                out,
                "{wid} 0 obj\n<< /Type /Annot /Subtype /Widget /FT /Btn /T {t_hex} /V {state_name} /AS {state_name} /P {pid} 0 R /Rect [{x0:.2} {y0:.2} {x1:.2} {y1:.2}] >>\nendobj"
            );
        } else {
            let v_hex = encode_pdf_utf16be_hex(&w.value);
            let _ = writeln!(
                out,
                "{wid} 0 obj\n<< /Type /Annot /Subtype /Widget /FT /Tx /T {t_hex} /V {v_hex} /P {pid} 0 R /Rect [{x0:.2} {y0:.2} {x1:.2} {y1:.2}] >>\nendobj"
            );
        }
    }

    if let Some(af_id) = acroform_id {
        offsets[af_id] = out.len();
        let fields_list: Vec<String> = widget_obj_ids.iter().map(|id| format!("{id} 0 R")).collect();
        let _ = writeln!(
            out,
            "{af_id} 0 obj\n<< /Fields [{}] /NeedAppearances false /DR << /Font << /F1 3 0 R /F2 4 0 R >> >> >>\nendobj",
            fields_list.join(" ")
        );
    }

    let xref_offset = out.len();
    let _ = writeln!(out, "xref\n0 {}", total_objects + 1);
    out.extend_from_slice(b"0000000000 65535 f \n");
    for &off in offsets.iter().skip(1) {
        let _ = writeln!(out, "{off:010} 00000 n ");
    }

    let fid = md5_digest(format!("PinShotVecCjkPdf:{total_objects}").as_bytes());
    let mut fid_hex = String::with_capacity(32);
    for b in fid {
        let _ = write!(fid_hex, "{b:02X}");
    }
    let info_entry = info_id
        .map(|id| format!(" /Info {id} 0 R"))
        .unwrap_or_default();
    let _ = write!(
        out,
        "trailer\n<< /Size {} /Root 1 0 R{info_entry} /ID [<{fid_hex}> <{fid_hex}>] >>\nstartxref\n{xref_offset}\n%%EOF\n",
        total_objects + 1
    );
    Ok(out)
}

fn encode_pdf_utf16be_hex(s: &str) -> String {
    if s.is_ascii() {
        let mut out = String::with_capacity(s.len() + 2);
        out.push('(');
        for ch in s.chars() {
            match ch {
                '(' | ')' | '\\' => {
                    out.push('\\');
                    out.push(ch);
                }
                c if !c.is_control() => out.push(c),
                _ => {}
            }
        }
        out.push(')');
        out
    } else {
        let mut out = String::with_capacity(s.len() * 4 + 6);
        out.push_str("<FEFF");
        for u in s.encode_utf16() {
            let _ = write!(out, "{u:04X}");
        }
        out.push('>');
        out
    }
}

// =============================================================================
// 1. Item 12 — Screen Moire Suppression & Dual-Shot Plastic ID Anti-Glare Fusion
// =============================================================================

/// Multi-scale directional periodic-grid & chromatic aliasing suppression filter for photos
/// taken of LCD/OLED monitors, eliminating rainbow subpixel moire fringes while restoring crisp text.
pub fn remove_screen_moire_rgba(rgba: &mut [u8], width: u32, height: u32) {
    let w = width as usize;
    let h = height as usize;
    let total = w.saturating_mul(h);
    if w < 5 || h < 5 || rgba.len() < total.saturating_mul(4) {
        return;
    }

    let mut y_plane = vec![0.0f32; total];
    let mut cb_plane = vec![0.0f32; total];
    let mut cr_plane = vec![0.0f32; total];

    for (idx, px) in rgba[..total * 4].as_chunks::<4>().0.iter().enumerate() {
        let r = f32::from(px[0]);
        let g = f32::from(px[1]);
        let b = f32::from(px[2]);
        y_plane[idx] = 0.299 * r + 0.587 * g + 0.114 * b;
        cb_plane[idx] = 128.0 - 0.168_736 * r - 0.331_264 * g + 0.5 * b;
        cr_plane[idx] = 128.0 + 0.5 * r - 0.418_688 * g - 0.081_312 * b;
    }

    // Stage 1: Two-scale luminance-guided bilateral chroma low-pass filter (suppresses rainbow moire)
    let mut cb_tmp = vec![128.0f32; total];
    let mut cr_tmp = vec![128.0f32; total];
    for &radius in &[2isize, 4isize] {
        // Horizontal pass
        for y in 0..h {
            let row = y * w;
            for x in 0..w {
                let c_idx = row + x;
                let y_ref = y_plane[c_idx];
                let (mut sum_cb, mut sum_cr, mut w_sum) = (0.0f32, 0.0f32, 0.0f32);
                for dx in -radius..=radius {
                    let nx = (x as isize + dx).clamp(0, (w - 1) as isize) as usize;
                    let n_idx = row + nx;
                    let dy_luma = (y_plane[n_idx] - y_ref).abs();
                    let spatial_w = 1.0 / (1.0 + (dx.unsigned_abs() as f32) * 0.35);
                    let range_w = if dy_luma < 26.0 {
                        1.0
                    } else {
                        (26.0 / dy_luma).powi(2)
                    };
                    let wt = spatial_w * range_w;
                    sum_cb += cb_plane[n_idx] * wt;
                    sum_cr += cr_plane[n_idx] * wt;
                    w_sum += wt;
                }
                cb_tmp[c_idx] = sum_cb / w_sum.max(1e-5);
                cr_tmp[c_idx] = sum_cr / w_sum.max(1e-5);
            }
        }
        // Vertical pass
        for y in 0..h {
            for x in 0..w {
                let c_idx = y * w + x;
                let y_ref = y_plane[c_idx];
                let (mut sum_cb, mut sum_cr, mut w_sum) = (0.0f32, 0.0f32, 0.0f32);
                for dy in -radius..=radius {
                    let ny = (y as isize + dy).clamp(0, (h - 1) as isize) as usize;
                    let n_idx = ny * w + x;
                    let dy_luma = (y_plane[n_idx] - y_ref).abs();
                    let spatial_w = 1.0 / (1.0 + (dy.unsigned_abs() as f32) * 0.35);
                    let range_w = if dy_luma < 26.0 {
                        1.0
                    } else {
                        (26.0 / dy_luma).powi(2)
                    };
                    let wt = spatial_w * range_w;
                    sum_cb += cb_tmp[n_idx] * wt;
                    sum_cr += cr_tmp[n_idx] * wt;
                    w_sum += wt;
                }
                cb_plane[c_idx] = sum_cb / w_sum.max(1e-5);
                cr_plane[c_idx] = sum_cr / w_sum.max(1e-5);
            }
        }
    }

    // Stage 2: Directional periodic-grid notch filter on Luminance Y (distinguishes oscillatory
    // pixel-grid interference from monotonic step edges of printed/screen text)
    let mut y_horiz = y_plane.clone();
    for y in 0..h {
        let row = y * w;
        for x in 2..(w - 2) {
            let ym2 = y_plane[row + x - 2];
            let ym1 = y_plane[row + x - 1];
            let yc = y_plane[row + x];
            let yp1 = y_plane[row + x + 1];
            let yp2 = y_plane[row + x + 2];
            let path_energy =
                (ym1 - ym2).abs() + (yc - ym1).abs() + (yp1 - yc).abs() + (yp2 - yp1).abs();
            let net_step = (yp2 - ym2).abs();
            if path_energy > 4.0 {
                // High path_energy with low net_step indicates alternating grid oscillation!
                let periodicity = (1.0 - (net_step / path_energy)).clamp(0.0, 1.0);
                let notch = (ym2 + 2.0 * ym1 + 4.0 * yc + 2.0 * yp1 + yp2) * 0.1;
                let blend = (periodicity * 0.88).clamp(0.0, 0.88);
                y_horiz[row + x] = yc * (1.0 - blend) + notch * blend;
            }
        }
    }

    let mut y_clean = y_horiz.clone();
    for y in 2..(h - 2) {
        for x in 0..w {
            let ym2 = y_horiz[(y - 2) * w + x];
            let ym1 = y_horiz[(y - 1) * w + x];
            let yc = y_horiz[y * w + x];
            let yp1 = y_horiz[(y + 1) * w + x];
            let yp2 = y_horiz[(y + 2) * w + x];
            let path_energy =
                (ym1 - ym2).abs() + (yc - ym1).abs() + (yp1 - yc).abs() + (yp2 - yp1).abs();
            let net_step = (yp2 - ym2).abs();
            if path_energy > 4.0 {
                let periodicity = (1.0 - (net_step / path_energy)).clamp(0.0, 1.0);
                let notch = (ym2 + 2.0 * ym1 + 4.0 * yc + 2.0 * yp1 + yp2) * 0.1;
                let blend = (periodicity * 0.88).clamp(0.0, 0.88);
                y_clean[y * w + x] = yc * (1.0 - blend) + notch * blend;
            }
        }
    }

    // Stage 3: Screen backlight leveling + monotonic text edge restoration
    let bg = LocalPaperBg::estimate(rgba, w, h);
    for y in 0..h {
        let ym = y.saturating_sub(1);
        let yp = (y + 1).min(h - 1);
        for x in 0..w {
            let xm = x.saturating_sub(1);
            let xp = (x + 1).min(w - 1);
            let idx = y * w + x;
            let yc = y_clean[idx];
            let neighbor_avg = (y_clean[ym * w + x]
                + y_clean[yp * w + x]
                + y_clean[y * w + xm]
                + y_clean[y * w + xp])
                * 0.25;
            // Only sharpen strong monotonic glyph strokes, never small residual ripples
            let detail = yc - neighbor_avg;
            let sharpened_y = if detail.abs() > 9.0 {
                yc + detail * 0.42
            } else {
                yc
            };

            let (_, _, _, bg_l) = bg.sample_rgb(x, y);
            let norm_y = if bg_l > 96.0 {
                let ratio = (sharpened_y / bg_l).clamp(0.0, 1.08);
                if ratio >= 0.90 {
                    245.0 + (ratio - 0.90) * 55.0
                } else {
                    ratio * 268.0
                }
            } else {
                sharpened_y
            }
            .clamp(0.0, 255.0);

            // Mild chroma damping on near-white screen background so white stays crisp neutral
            let chroma_damp = if norm_y > 222.0 {
                ((255.0 - norm_y) / 33.0).clamp(0.15, 1.0)
            } else {
                1.0
            };
            let cb_d = (cb_plane[idx] - 128.0) * chroma_damp;
            let cr_d = (cr_plane[idx] - 128.0) * chroma_damp;

            let o = idx * 4;
            rgba[o] = clamp_u8(norm_y + 1.402 * cr_d);
            rgba[o + 1] = clamp_u8(norm_y - 0.344_136 * cb_d - 0.714_136 * cr_d);
            rgba[o + 2] = clamp_u8(norm_y + 1.772 * cb_d);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AntiGlareMergeStats {
    pub shift_x: i32,
    pub shift_y: i32,
    pub replaced_glare_pixels: usize,
    pub glare_ratio_pct: f32,
}

fn compute_glare_weight_map(rgba: &[u8], w: usize, h: usize) -> Vec<f32> {
    let total = w * h;
    let mut luma = vec![0.0f32; total];
    let mut raw_glare = vec![0.0f32; total];

    for (i, px) in rgba[..total * 4].as_chunks::<4>().0.iter().enumerate() {
        let r = f32::from(px[0]);
        let g = f32::from(px[1]);
        let b = f32::from(px[2]);
        let y = 0.299 * r + 0.587 * g + 0.114 * b;
        let max_c = r.max(g).max(b);
        let min_c = r.min(g).min(b);
        let chroma = max_c - min_c;
        luma[i] = y;
        if y > 204.0 && chroma < 46.0 {
            let bright_f = ((y - 204.0) / 44.0).clamp(0.0, 1.0);
            let desat_f = (1.0 - chroma / 46.0).clamp(0.0, 1.0);
            raw_glare[i] = bright_f * desat_f;
        }
    }

    // Separable 7x7 box feathering so glare hotspot boundaries blend seamlessly
    let mut horiz = vec![0.0f32; total];
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let x0 = x.saturating_sub(3);
            let x1 = (x + 3).min(w - 1);
            let mut mx = 0.0f32;
            let mut sum = 0.0f32;
            for item in &raw_glare[row + x0..=row + x1] {
                mx = mx.max(*item);
                sum += *item;
            }
            let avg = sum / ((x1 - x0 + 1) as f32);
            horiz[row + x] = (avg * 0.65 + mx * 0.35).clamp(0.0, 1.0);
        }
    }
    let mut out = vec![0.0f32; total];
    for y in 0..h {
        let y0 = y.saturating_sub(3);
        let y1 = (y + 3).min(h - 1);
        for x in 0..w {
            let mut sum = 0.0f32;
            for ny in y0..=y1 {
                sum += horiz[ny * w + x];
            }
            out[y * w + x] = (sum / ((y1 - y0 + 1) as f32)).clamp(0.0, 1.0);
        }
    }
    out
}

/// Aligns two photos of a laminated ID card / certificate (`shot_a` and `shot_b`, taken from
/// slightly shifted tilt angles) and replaces specular flash/lamp glare hotspots in `shot_a`
/// with clean unsaturated diffuse pixels from `shot_b`.
pub fn merge_anti_glare_dual_shots_rgba(
    shot_a: &[u8],
    w_a: u32,
    h_a: u32,
    shot_b: &[u8],
    w_b: u32,
    h_b: u32,
) -> Result<(Vec<u8>, u32, u32, AntiGlareMergeStats), String> {
    let w = w_a as usize;
    let h = h_a as usize;
    let total = w
        .checked_mul(h)
        .ok_or_else(|| "图像像素尺寸溢出".to_string())?;
    if w < 8 || h < 8 || shot_a.len() < total.saturating_mul(4) {
        return Err("第一张证件照片数据无效或尺寸过小".to_string());
    }
    let wb = w_b as usize;
    let hb = h_b as usize;
    if wb < 8 || hb < 8 || shot_b.len() < wb.saturating_mul(hb).saturating_mul(4) {
        return Err("第二张补光照片数据无效或尺寸过小".to_string());
    }

    // Normalize shot_b dimensions to match shot_a if needed
    let b_resized_buf: Vec<u8>;
    let b_rgba: &[u8] = if w_b == w_a && h_b == h_a {
        &shot_b[..total * 4]
    } else {
        let mut tmp = vec![255u8; total * 4];
        for y in 0..h {
            let sy = (y as f64 / (h - 1).max(1) as f64) * (hb - 1) as f64;
            for x in 0..w {
                let sx = (x as f64 / (w - 1).max(1) as f64) * (wb - 1) as f64;
                let px = bilinear_sample_rgba(shot_b, wb, hb, sx, sy);
                let o = (y * w + x) * 4;
                tmp[o..o + 4].copy_from_slice(&px);
            }
        }
        b_resized_buf = tmp;
        &b_resized_buf
    };

    // Coarse 2D gradient alignment on <= 140px thumbnail (ignoring glare pixels)
    let max_thumb = 140usize;
    let scale = (max_thumb as f64 / (w.max(h) as f64)).min(1.0);
    let tw = ((w as f64 * scale).round() as usize).max(8);
    let th = ((h as f64 * scale).round() as usize).max(8);

    let build_grad_thumb = |src: &[u8]| -> (Vec<f32>, Vec<bool>) {
        let mut lum = vec![0.0f32; tw * th];
        let mut valid = vec![true; tw * th];
        for ty in 0..th {
            let sy = (ty * (h - 1)) / (th - 1).max(1);
            for tx in 0..tw {
                let sx = (tx * (w - 1)) / (tw - 1).max(1);
                let o = (sy * w + sx) * 4;
                let r = f32::from(src[o]);
                let g = f32::from(src[o + 1]);
                let b = f32::from(src[o + 2]);
                let y = 0.299 * r + 0.587 * g + 0.114 * b;
                let ch = r.max(g).max(b) - r.min(g).min(b);
                lum[ty * tw + tx] = y;
                if y > 228.0 && ch < 32.0 {
                    valid[ty * tw + tx] = false;
                }
            }
        }
        let mut grad = vec![0.0f32; tw * th];
        for ty in 1..(th - 1) {
            for tx in 1..(tw - 1) {
                let idx = ty * tw + tx;
                let gx = lum[idx + 1] - lum[idx - 1];
                let gy = lum[idx + tw] - lum[idx - tw];
                grad[idx] = gx.hypot(gy);
            }
        }
        (grad, valid)
    };

    let (grad_a, valid_a) = build_grad_thumb(shot_a);
    let (grad_b, valid_b) = build_grad_thumb(b_rgba);

    let max_shift_t = (tw.min(th) as i32 / 10).clamp(1, 12);
    let mut best_tx = 0i32;
    let mut best_ty = 0i32;
    let mut best_err = f32::MAX;

    for dy in -max_shift_t..=max_shift_t {
        for dx in -max_shift_t..=max_shift_t {
            let mut err_sum = 0.0f32;
            let mut cnt = 0usize;
            for ty in 2..(th - 2) {
                let by = ty as i32 + dy;
                if by < 1 || by >= (th - 1) as i32 {
                    continue;
                }
                for tx in 2..(tw - 2) {
                    let bx = tx as i32 + dx;
                    if bx < 1 || bx >= (tw - 1) as i32 {
                        continue;
                    }
                    let ia = ty * tw + tx;
                    let ib = (by as usize) * tw + (bx as usize);
                    if valid_a[ia] && valid_b[ib] {
                        err_sum += (grad_a[ia] - grad_b[ib]).abs();
                        cnt += 1;
                    }
                }
            }
            if cnt >= (tw * th) / 6 {
                let mean_err =
                    (err_sum / cnt as f32) + ((dx.abs() + dy.abs()) as f32) * 0.04;
                if mean_err < best_err {
                    best_err = mean_err;
                    best_tx = dx;
                    best_ty = dy;
                }
            }
        }
    }

    let shift_x = ((best_tx as f64) / scale).round() as i32;
    let shift_y = ((best_ty as f64) / scale).round() as i32;

    let glare_a = compute_glare_weight_map(shot_a, w, h);
    let glare_b = compute_glare_weight_map(b_rgba, w, h);

    // Compute global exposure ratio on mutually diffuse pixels so replaced regions match lighting
    let (mut sum_la, mut sum_lb) = (0.0f64, 0.0f64);
    let mut diffuse_cnt = 0usize;
    let step = (total / 4096).max(1);
    let mut p = 0usize;
    while p < total {
        let y = p / w;
        let x = p % w;
        let bx = x as i32 + shift_x;
        let by = y as i32 + shift_y;
        if bx >= 0 && bx < w as i32 && by >= 0 && by < h as i32 {
            let bi = (by as usize) * w + (bx as usize);
            if glare_a[p] < 0.05 && glare_b[bi] < 0.05 {
                let oa = p * 4;
                let ob = bi * 4;
                let la = 0.299 * f64::from(shot_a[oa])
                    + 0.587 * f64::from(shot_a[oa + 1])
                    + 0.114 * f64::from(shot_a[oa + 2]);
                let lb = 0.299 * f64::from(b_rgba[ob])
                    + 0.587 * f64::from(b_rgba[ob + 1])
                    + 0.114 * f64::from(b_rgba[ob + 2]);
                if la > 20.0 && lb > 20.0 {
                    sum_la += la;
                    sum_lb += lb;
                    diffuse_cnt += 1;
                }
            }
        }
        p += step;
    }
    let exposure_gain = if diffuse_cnt >= 16 && sum_lb > 1.0 {
        ((sum_la / sum_lb) as f32).clamp(0.78, 1.28)
    } else {
        1.0
    };

    let mut out = shot_a[..total * 4].to_vec();
    let mut replaced_glare_pixels = 0usize;

    for y in 0..h {
        let by = y as i32 + shift_y;
        if by < 0 || by >= h as i32 {
            continue;
        }
        for x in 0..w {
            let bx = x as i32 + shift_x;
            if bx < 0 || bx >= w as i32 {
                continue;
            }
            let ia = y * w + x;
            let ib = (by as usize) * w + (bx as usize);
            let ga = glare_a[ia];
            let gb = glare_b[ib];

            if ga > 0.06 && ga > gb + 0.03 {
                let blend = ((ga - gb) * 1.45).clamp(0.0, 1.0);
                if blend >= 0.15 {
                    replaced_glare_pixels += 1;
                }
                let oa = ia * 4;
                let ob = ib * 4;
                for c in 0..3 {
                    let va = f32::from(shot_a[oa + c]);
                    let vb = (f32::from(b_rgba[ob + c]) * exposure_gain).clamp(0.0, 255.0);
                    out[oa + c] = clamp_u8(va * (1.0 - blend) + vb * blend);
                }
                out[oa + 3] = 255;
            }
        }
    }

    let glare_ratio_pct = ((replaced_glare_pixels as f32 / total.max(1) as f32) * 1000.0).round() / 10.0;
    Ok((
        out,
        w_a,
        h_a,
        AntiGlareMergeStats {
            shift_x,
            shift_y,
            replaced_glare_pixels,
            glare_ratio_pct,
        },
    ))
}

// =============================================================================
// 2. Item 11 — Exam Question Auto-Segmentation, Mistake Bank & Practice A4 PDF
// =============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ExamAnswerSpacing {
    Compact,
    #[default]
    Standard,
    Spacious,
}

impl ExamAnswerSpacing {
    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "compact" | "紧凑" => Self::Compact,
            "spacious" | "loose" | "宽裕" => Self::Spacious,
            _ => Self::Standard,
        }
    }

    pub const fn blank_height_pt(self) -> f64 {
        match self {
            Self::Compact => 78.0,
            Self::Standard => 145.0,
            Self::Spacious => 228.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SegmentedExamQuestion {
    pub index: usize,
    pub question_number: String,
    pub subject_guess: String,
    pub preview_text: String,
    pub full_text: String,
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct MistakeBankItem {
    pub id: String,
    pub title: String,
    pub subject: String,
    pub question_number: String,
    pub ocr_text: String,
    pub note_or_answer: String,
    pub mastery: String,
    pub image_rel_path: String,
    pub image_width: u32,
    pub image_height: u32,
    pub created_at: u64,
    pub updated_at: u64,
    pub preview_frame_id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct MistakeBankIndex {
    pub version: u32,
    pub items: Vec<MistakeBankItem>,
}

fn parse_exam_question_anchor(line: &str) -> Option<(String, bool)> {
    let t = line.trim();
    if t.is_empty() {
        return None;
    }
    // Exclude multiple-choice options A. / B. / C. / D.
    let first = t.chars().next()?;
    if matches!(first, 'A'..='F')
        && t.chars()
            .nth(1)
            .is_some_and(|c| matches!(c, '.' | '、' | '．' | ')' | '）' | ':'))
    {
        return None;
    }

    // 1. Section headers: 一、 二、 三、 ...
    if matches!(
        first,
        '一' | '二' | '三' | '四' | '五' | '六' | '七' | '八' | '九' | '十'
    ) {
        let rest: String = t.chars().skip(1).take(3).collect();
        if rest.starts_with('、') || rest.starts_with('.') || rest.starts_with('．') {
            return Some((first.to_string(), true));
        }
    }

    // 2. Arabic numbered questions: `1.`, `2、`, `12．`, `3)`
    let digits: String = t.chars().take_while(char::is_ascii_digit).collect();
    if !digits.is_empty() && digits.len() <= 3 {
        let after = t[digits.len()..].trim_start();
        if let Some(sep) = after.chars().next() {
            if matches!(sep, '.' | '、' | '．' | ')' | '）' | ':') {
                // Guard against decimal numbers like `3.14`
                let next_after_sep = after[sep.len_utf8()..].chars().next();
                if !next_after_sep.is_some_and(|c| c.is_ascii_digit()) {
                    return Some((digits, false));
                }
            }
        }
    }

    // 3. Parenthesized or bracketed question numbers: `(1)`, `（2）`, `【3】`, `[4]`
    for (open, close) in [('(', ')'), ('（', '）'), ('【', '】'), ('[', ']')] {
        if let Some(inner) = t.strip_prefix(open) {
            if let Some(end) = inner.find(close) {
                let tok = inner[..end].trim();
                if !tok.is_empty()
                    && tok.len() <= 6
                    && (tok.chars().all(|c| c.is_ascii_digit()) || tok.contains("题") || tok.contains("例"))
                {
                    return Some((format!("({tok})"), false));
                }
            }
        }
    }

    // 4. `第1题` / `第 2 题` / `例1` / `练习2` / `题1`
    if let Some(rest) = t.strip_prefix('第') {
        if let Some(ti_pos) = rest.find('题') {
            let mid = rest[..ti_pos].trim();
            if !mid.is_empty() && mid.chars().count() <= 4 {
                return Some((format!("第{mid}题"), false));
            }
        }
    }
    for kw in ["例题", "例", "练习", "变式", "问题", "Question", "Q"] {
        if let Some(rest) = t.strip_prefix(kw) {
            let r = rest.trim_start();
            let num: String = r.chars().take_while(char::is_ascii_digit).collect();
            if !num.is_empty() && num.len() <= 3 {
                return Some((format!("{kw}{num}"), false));
            }
        }
    }

    None
}

fn infer_exam_subject(text: &str) -> String {
    let t = text.trim();
    if t.contains('⇌')
        || t.contains("mol")
        || t.contains("溶液")
        || t.contains("反应")
        || t.contains("化学")
        || t.contains("沉淀")
        || t.contains("离子")
    {
        return "化学".to_string();
    }
    if t.contains("牛顿")
        || t.contains("加速度")
        || t.contains("电路")
        || t.contains("电压")
        || t.contains("磁场")
        || t.contains("动能")
        || t.contains("压强")
        || t.contains("物理")
    {
        return "物理".to_string();
    }
    if t.contains('∫')
        || t.contains('∑')
        || t.contains('√')
        || t.contains("函数")
        || t.contains("方程")
        || t.contains("三角形")
        || t.contains("向量")
        || t.contains("椭圆")
        || t.contains("概率")
        || t.contains("求证")
        || t.contains("已知")
    {
        return "数学".to_string();
    }
    let alpha_cnt = t.chars().filter(char::is_ascii_alphabetic).count();
    let cjk_cnt = t
        .chars()
        .filter(|&c| ('\u{4E00}'..='\u{9FFF}').contains(&c))
        .count();
    if alpha_cnt >= 16 && alpha_cnt > cjk_cnt * 2 {
        return "英语".to_string();
    }
    if t.contains("文言文") || t.contains("阅读下文") || t.contains("古诗") || t.contains("修辞") {
        return "语文".to_string();
    }
    "综合".to_string()
}

/// Automatically detects individual exam question bounding boxes from OCR line boxes using
/// question-number anchors (`1.` / `2、` / `(1)` / `一、` / `第N题`) and vertical whitespace gaps.
pub fn segment_exam_questions_from_boxes(boxes: &[DocOcrLineBox]) -> Vec<SegmentedExamQuestion> {
    let clean_input: Vec<DocOcrLineBox> = boxes
        .iter()
        .filter(|b| !b.text.trim().is_empty())
        .cloned()
        .collect();
    if clean_input.is_empty() {
        return Vec::new();
    }

    let (ordered, is_two_col) = order_boxes_multi_column(&clean_input);
    let mut heights: Vec<f32> = ordered
        .iter()
        .map(|b| (b.bottom - b.top).clamp(0.008, 0.25))
        .collect();
    heights.sort_by(f32::total_cmp);
    let median_h = heights[heights.len() / 2];

    // Estimate left margin per column so indented continuation lines aren't mistaken for anchors
    let col_min_left = ordered
        .iter()
        .map(|b| b.left)
        .fold(1.0f32, f32::min);

    struct RawGroup {
        q_num: String,
        lines: Vec<DocOcrLineBox>,
    }

    let mut groups: Vec<RawGroup> = Vec::new();
    let mut pending_section_hdr: Option<DocOcrLineBox> = None;

    for b in ordered {
        let anchor = parse_exam_question_anchor(&b.text);
        if let Some((label, is_section)) = anchor {
            if is_section {
                pending_section_hdr = Some(b);
                continue;
            }
            let same_col_left = if is_two_col && b.left >= 0.48 {
                b.left <= 0.62
            } else {
                b.left <= col_min_left + 0.16
            };
            if same_col_left || groups.is_empty() {
                let mut init_lines = Vec::new();
                if let Some(sec) = pending_section_hdr.take() {
                    // Only attach section header if in same column and nearby vertically
                    if (b.top - sec.bottom).abs() < 0.14 {
                        init_lines.push(sec);
                    }
                }
                init_lines.push(b);
                groups.push(RawGroup {
                    q_num: label,
                    lines: init_lines,
                });
                continue;
            }
        }

        if let Some(curr) = groups.last_mut() {
            let last_b = &curr.lines[curr.lines.len() - 1];
            let switched_col = is_two_col && last_b.right <= 0.52 && b.left >= 0.48;
            let big_v_gap = !switched_col && (b.top - last_b.bottom) > median_h * 2.6;
            if big_v_gap && curr.lines.iter().map(|l| l.text.chars().count()).sum::<usize>() >= 12 {
                let next_no = (groups.len() + 1).to_string();
                groups.push(RawGroup {
                    q_num: next_no,
                    lines: vec![b],
                });
            } else {
                curr.lines.push(b);
            }
        } else {
            let mut init_lines = Vec::new();
            if let Some(sec) = pending_section_hdr.take() {
                init_lines.push(sec);
            }
            init_lines.push(b);
            groups.push(RawGroup {
                q_num: "1".to_string(),
                lines: init_lines,
            });
        }
    }

    let mut out = Vec::with_capacity(groups.len());
    for g in groups {
        if g.lines.is_empty() {
            continue;
        }
        let mut min_l = 1.0f32;
        let mut min_t = 1.0f32;
        let mut max_r = 0.0f32;
        let mut max_b = 0.0f32;
        let mut texts = Vec::with_capacity(g.lines.len());

        for lb in &g.lines {
            min_l = min_l.min(lb.left);
            min_t = min_t.min(lb.top);
            max_r = max_r.max(lb.right);
            max_b = max_b.max(lb.bottom);
            texts.push(lb.text.trim().to_string());
        }

        let full_text = texts.join("\n");
        if full_text.chars().count() < 2 {
            continue;
        }
        let preview_text: String = full_text.replace('\n', " ").chars().take(90).collect();
        let subject_guess = infer_exam_subject(&full_text);

        // Expand crop box slightly so diagrams/underline blanks right below question text are preserved
        let pad_x = 0.018f32;
        let pad_top = 0.010f32;
        let pad_bot = 0.016f32;
        let left = clamp01_f32(min_l - pad_x);
        let top = clamp01_f32(min_t - pad_top);
        let right = clamp01_f32((max_r + pad_x).max(left + 0.08));
        let bottom = clamp01_f32((max_b + pad_bot).max(top + 0.03));

        out.push(SegmentedExamQuestion {
            index: out.len() + 1,
            question_number: g.q_num,
            subject_guess,
            preview_text,
            full_text,
            left,
            top,
            right,
            bottom,
        });
    }
    out
}

/// Crops a single segmented question region from the exam page RGBA8 buffer and optionally
/// erases student handwriting & red/blue teacher ink marks (`DocScanFilter::EraseHandwriting`).
pub fn crop_and_clean_exam_question_rgba(
    page_rgba: &[u8],
    page_w: u32,
    page_h: u32,
    bounds: (f32, f32, f32, f32),
    erase_handwriting: bool,
) -> Result<BookPageFrame, String> {
    let w = page_w as usize;
    let h = page_h as usize;
    if w < 8 || h < 8 || page_rgba.len() < w.saturating_mul(h).saturating_mul(4) {
        return Err("试卷原图尺寸无效".to_string());
    }
    let (l, t, r, b) = bounds;
    let x0 = (clamp01_f32(l) * (w - 1) as f32).floor() as usize;
    let y0 = (clamp01_f32(t) * (h - 1) as f32).floor() as usize;
    let x1 = ((clamp01_f32(r) * w as f32).ceil() as usize)
        .clamp((x0 + 8).min(w), w);
    let y1 = ((clamp01_f32(b) * h as f32).ceil() as usize)
        .clamp((y0 + 8).min(h), h);

    let cw = x1.saturating_sub(x0).max(2);
    let ch = y1.saturating_sub(y0).max(2);
    let mut crop = vec![255u8; cw * ch * 4];
    for ry in 0..ch {
        let sy = (y0 + ry).min(h - 1);
        for rx in 0..cw {
            let sx = (x0 + rx).min(w - 1);
            let src = (sy * w + sx) * 4;
            let dst = (ry * cw + rx) * 4;
            crop[dst..dst + 4].copy_from_slice(&page_rgba[src..src + 4]);
        }
    }

    if erase_handwriting {
        apply_doc_scan_filter_rgba(&mut crop, cw as u32, ch as u32, DocScanFilter::EraseHandwriting);
    }
    Ok((crop, cw as u32, ch as u32))
}

/// Composes selected `MistakeBankItem`s and their cleaned JPEG crops into a multi-page A4
/// practice exam PDF 1.4 with custom paper title, subject header, configurable blank answer
/// spacing (`紧凑 / 标准 / 宽裕`), and optional end-of-paper answer key & mistake notes.
pub fn compose_mistake_practice_exam_pdf(
    paper_title: &str,
    subject_header: &str,
    items_with_jpegs: &[(MistakeBankItem, Vec<u8>, u32, u32)],
    spacing: ExamAnswerSpacing,
    include_answer_key: bool,
) -> Result<Vec<u8>, String> {
    if items_with_jpegs.is_empty() {
        return Err("请至少勾选 1 道错题再生成练习卷 PDF".to_string());
    }
    let clean_title = if paper_title.trim().is_empty() {
        "错题巩固专项练习卷"
    } else {
        paper_title.trim()
    };
    let clean_header = if subject_header.trim().is_empty() {
        "科目：综合   姓名：____________   日期：____________   得分：________"
    } else {
        subject_header.trim()
    };

    let margin_x = 42.0f64;
    let content_w = A4_PT_W - margin_x * 2.0;
    let top_start_first = A4_PT_H - 46.0;
    let top_start_next = A4_PT_H - 42.0;
    let bottom_limit = 48.0f64;
    let blank_h = spacing.blank_height_pt();

    let mut built_pages: Vec<VectorCjkPdfPage<'_>> = Vec::new();
    let mut cur_stream = String::with_capacity(4096);
    let mut cur_jpegs: Vec<(&[u8], u32, u32, String)> = Vec::new();

    // Draw Page 1 exam paper title & student info header
    let title_est_w = (clean_title.chars().count() as f64) * 16.5;
    let title_x = ((A4_PT_W - title_est_w) * 0.5).clamp(margin_x, A4_PT_W * 0.45);
    write_pdf_vector_text_cmd(&mut cur_stream, clean_title, title_x, top_start_first, 17.0, [15, 23, 42]);
    write_pdf_vector_text_cmd(
        &mut cur_stream,
        clean_header,
        margin_x,
        top_start_first - 24.0,
        10.0,
        [71, 85, 105],
    );
    let rule_y = top_start_first - 34.0;
    let _ = writeln!(
        cur_stream,
        "q 0.78 0.82 0.88 RG 1.1 w {margin_x:.1} {rule_y:.1} m {:.1} {rule_y:.1} l S Q",
        A4_PT_W - margin_x
    );
    let mut cursor_y = rule_y - 16.0;

    fn flush_exam_page<'a>(
        pages: &mut Vec<VectorCjkPdfPage<'a>>,
        stream: &mut String,
        jpegs: &mut Vec<(&'a [u8], u32, u32, String)>,
    ) {
        let p_no = pages.len() + 1;
        let footer = format!("第 {p_no} 页");
        write_pdf_vector_text_cmd(stream, &footer, A4_PT_W * 0.5 - 18.0, 24.0, 9.0, [148, 163, 184]);
        pages.push(VectorCjkPdfPage {
            width_pt: A4_PT_W,
            height_pt: A4_PT_H,
            jpegs: std::mem::take(jpegs),
            content_stream: std::mem::take(stream),
            widget_indices: Vec::new(),
        });
    }

    for (idx, (item, jpg, iw, ih)) in items_with_jpegs.iter().enumerate() {
        if built_pages.len() >= MAX_DOC_EXPORT_PAGES {
            break;
        }
        let q_no = idx + 1;
        let subj = if item.subject.trim().is_empty() {
            "综合"
        } else {
            item.subject.trim()
        };
        let header_line = if item.title.trim().is_empty() {
            format!("第 {q_no} 题  [{subj}]")
        } else {
            format!("第 {q_no} 题  [{subj}]  {}", item.title.trim())
        };

        let aspect = f64::from((*ih).max(1)) / f64::from((*iw).max(1));
        let mut draw_w = content_w.min(f64::from((*iw).max(1)) * 0.58).max(180.0);
        let mut draw_h = (draw_w * aspect).clamp(36.0, 340.0);
        if draw_w * aspect > 340.0 {
            draw_h = 340.0;
            draw_w = (draw_h / aspect.max(0.05)).min(content_w);
        }

        let total_block_h = 20.0 + draw_h + 10.0 + blank_h + 14.0;
        if cursor_y - total_block_h < bottom_limit && !cur_stream.is_empty() && idx > 0 {
            flush_exam_page(&mut built_pages, &mut cur_stream, &mut cur_jpegs);
            cursor_y = top_start_next;
        }

        // Question label pill & title
        write_pdf_vector_text_cmd(
            &mut cur_stream,
            &header_line,
            margin_x,
            cursor_y - 11.0,
            11.0,
            [30, 58, 138],
        );
        cursor_y -= 18.0;

        // Cleaned question image crop XObject
        if jpg.len() >= 4 && jpg[0] == 0xFF && jpg[1] == 0xD8 {
            let xobj_name = format!("ImQ{}", cur_jpegs.len());
            let img_y = (cursor_y - draw_h).max(bottom_limit);
            let _ = writeln!(
                cur_stream,
                "q {draw_w:.2} 0 0 {draw_h:.2} {margin_x:.2} {img_y:.2} cm /{xobj_name} Do Q"
            );
            cur_jpegs.push((jpg.as_slice(), *iw, *ih, xobj_name));
            cursor_y = img_y - 8.0;
        } else if !item.ocr_text.trim().is_empty() {
            for ln in wrap_unicode_text_lines(&item.ocr_text, content_w - 8.0, 10.5).iter().take(8) {
                write_pdf_vector_text_cmd(&mut cur_stream, ln, margin_x + 4.0, cursor_y - 11.0, 10.5, [15, 23, 42]);
                cursor_y -= 14.5;
            }
        }

        // Configurable answer space with subtle ruled dotted lines
        write_pdf_vector_text_cmd(
            &mut cur_stream,
            "作答区：",
            margin_x,
            cursor_y - 10.0,
            8.5,
            [148, 163, 184],
        );
        let line_count = match spacing {
            ExamAnswerSpacing::Compact => 2,
            ExamAnswerSpacing::Standard => 4,
            ExamAnswerSpacing::Spacious => 7,
        };
        let step_y = blank_h / f64::from(line_count + 1);
        let _ = writeln!(cur_stream, "q [2 3] 0 d 0.85 0.88 0.92 RG 0.6 w");
        for li in 1..=line_count {
            let ly = cursor_y - step_y * f64::from(li);
            if ly > bottom_limit {
                let _ = writeln!(
                    cur_stream,
                    "{:.1} {ly:.1} m {:.1} {ly:.1} l S",
                    margin_x + 36.0,
                    A4_PT_W - margin_x
                );
            }
        }
        let _ = writeln!(cur_stream, "Q");
        cursor_y -= blank_h + 12.0;
    }

    if !cur_stream.is_empty() {
        flush_exam_page(&mut built_pages, &mut cur_stream, &mut cur_jpegs);
    }

    // Optional End-of-Paper Answer Key & Mistake Notes Page(s)
    if include_answer_key && built_pages.len() < MAX_DOC_EXPORT_PAGES {
        let notes: Vec<(usize, &MistakeBankItem)> = items_with_jpegs
            .iter()
            .enumerate()
            .map(|(i, (it, _, _, _))| (i + 1, it))
            .filter(|(_, it)| !it.note_or_answer.trim().is_empty() || !it.ocr_text.trim().is_empty())
            .collect();

        if !notes.is_empty() {
            let mut ans_stream = String::with_capacity(4096);
            let mut ans_jpegs: Vec<(&[u8], u32, u32, String)> = Vec::new();
            write_pdf_vector_text_cmd(
                &mut ans_stream,
                "参考答案与错因归纳解析",
                margin_x,
                top_start_next,
                15.0,
                [15, 23, 42],
            );
            let mut ay = top_start_next - 24.0;

            for (q_no, it) in notes {
                let summary_body = if !it.note_or_answer.trim().is_empty() {
                    format!("第 {q_no} 题解析/笔记：{}", it.note_or_answer.trim())
                } else {
                    let stem_snip: String = it.ocr_text.replace('\n', " ").chars().take(120).collect();
                    format!("第 {q_no} 题原题摘录：{stem_snip}")
                };
                let wrapped = wrap_unicode_text_lines(&summary_body, content_w, 10.0);
                let needed = (wrapped.len() as f64) * 14.0 + 10.0;
                if ay - needed < bottom_limit && built_pages.len() + 1 < MAX_DOC_EXPORT_PAGES {
                    flush_exam_page(&mut built_pages, &mut ans_stream, &mut ans_jpegs);
                    ay = top_start_next;
                }
                for ln in wrapped {
                    if ay < bottom_limit {
                        break;
                    }
                    write_pdf_vector_text_cmd(&mut ans_stream, &ln, margin_x, ay, 10.0, [51, 65, 85]);
                    ay -= 14.0;
                }
                ay -= 6.0;
            }
            if !ans_stream.is_empty() && built_pages.len() < MAX_DOC_EXPORT_PAGES {
                flush_exam_page(&mut built_pages, &mut ans_stream, &mut ans_jpegs);
            }
        }
    }

    assemble_vector_cjk_pdf_14(&built_pages, &[], None)
}

// =============================================================================
// 3. Item 13 — Full-Document Layout Translation & Bilingual Side-by-Side PDF
// =============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PdfTranslationExportMode {
    #[default]
    InPlace,
    BilingualSideBySide,
}

impl PdfTranslationExportMode {
    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "bilingualsidebyside" | "bilingual_side_by_side" | "bilingual" | "side_by_side" => {
                Self::BilingualSideBySide
            }
            _ => Self::InPlace,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocLayoutTranslationBlock {
    pub id: String,
    pub page_index: usize,
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub font_size_pt: f32,
    pub color_hex: String,
    pub source_text: String,
    pub translated_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocTranslatedBlockPair {
    pub page_number: usize,
    pub source_text: String,
    pub translated_text: String,
}

pub fn extract_translatable_blocks_from_rich_page(
    page: &NativePdfRichPage,
) -> Vec<DocLayoutTranslationBlock> {
    let pw = page.width_pt.max(1.0);
    let ph = page.height_pt.max(1.0);
    let mut blocks = Vec::new();

    for (idx, para) in page.paragraphs.iter().enumerate() {
        let text = para
            .runs
            .iter()
            .map(|r| r.text.as_str())
            .collect::<Vec<_>>()
            .join("")
            .trim()
            .to_string();
        if text.is_empty() {
            continue;
        }
        let mut min_x = pw;
        let mut min_y = ph;
        let mut max_x = 0.0f32;
        let mut max_y = 0.0f32;
        let mut max_sz = 10.5f32;
        let mut color = "1E293B".to_string();
        for (ri, r) in para.runs.iter().enumerate() {
            min_x = min_x.min(r.x_pt);
            min_y = min_y.min(r.y_top_pt);
            max_x = max_x.max(r.x_pt + r.width_pt);
            max_y = max_y.max(r.y_top_pt + r.height_pt);
            max_sz = max_sz.max(r.font_size_pt);
            if ri == 0 && !r.color_hex.is_empty() {
                color = r.color_hex.clone();
            }
        }
        blocks.push(DocLayoutTranslationBlock {
            id: format!("p{}_b{}", page.page_index + 1, idx + 1),
            page_index: page.page_index,
            left: clamp01_f32(min_x / pw),
            top: clamp01_f32(min_y / ph),
            right: clamp01_f32((max_x / pw).max(min_x / pw + 0.04)),
            bottom: clamp01_f32((max_y / ph).max(min_y / ph + 0.018)),
            font_size_pt: max_sz.clamp(8.0, 28.0),
            color_hex: color,
            source_text: text,
            translated_text: String::new(),
        });
    }
    blocks
}

pub fn extract_translatable_blocks_from_ocr_boxes(
    page_index: usize,
    boxes: &[DocOcrLineBox],
) -> Vec<DocLayoutTranslationBlock> {
    let (ordered, _) = order_boxes_multi_column(boxes);
    let mut blocks = Vec::new();
    for (idx, b) in ordered.iter().enumerate() {
        let t = b.text.trim();
        if t.is_empty() {
            continue;
        }
        let est_pt = ((b.bottom - b.top) * A4_PT_H as f32 * 0.68).clamp(8.5, 24.0);
        blocks.push(DocLayoutTranslationBlock {
            id: format!("p{}_ocr{}", page_index + 1, idx + 1),
            page_index,
            left: clamp01_f32(b.left),
            top: clamp01_f32(b.top),
            right: clamp01_f32(b.right.max(b.left + 0.03)),
            bottom: clamp01_f32(b.bottom.max(b.top + 0.018)),
            font_size_pt: est_pt,
            color_hex: "0F172A".to_string(),
            source_text: t.to_string(),
            translated_text: String::new(),
        });
    }
    blocks
}

/// Builds either **(a) 原版式译文回填 PDF (`InPlace`)** or **(b) 左右双栏原文-译文对照双语 PDF
/// (`BilingualSideBySide`)** with crisp vector CJK & Latin typography over exact layout coordinates.
pub fn build_translated_pdf_document(
    page_jpegs: &[(&[u8], u32, u32)],
    page_dims_pt: &[(f32, f32)],
    blocks: &[DocLayoutTranslationBlock],
    mode: PdfTranslationExportMode,
    target_lang_label: &str,
) -> Result<Vec<u8>, String> {
    if page_jpegs.is_empty() {
        return Err("待导出译文 PDF 的页面为空".to_string());
    }
    let page_count = page_jpegs.len().min(MAX_DOC_EXPORT_PAGES);
    let mut out_pages: Vec<VectorCjkPdfPage<'_>> = Vec::with_capacity(page_count);

    for (p_idx, &(jpg, iw, ih)) in page_jpegs.iter().take(page_count).enumerate() {
        let (pw_raw, ph_raw) = page_dims_pt
            .get(p_idx)
            .copied()
            .unwrap_or((A4_PT_W as f32, A4_PT_H as f32));
        let pw = f64::from(pw_raw.max(200.0));
        let ph = f64::from(ph_raw.max(200.0));

        let page_blocks: Vec<&DocLayoutTranslationBlock> = blocks
            .iter()
            .filter(|b| b.page_index == p_idx)
            .collect();

        match mode {
            PdfTranslationExportMode::InPlace => {
                let mut stream = format!("q {pw:.2} 0 0 {ph:.2} 0 0 cm /Im0 Do Q\n");
                for blk in page_blocks {
                    let tr = blk.translated_text.trim();
                    if tr.is_empty() {
                        continue;
                    }
                    let bx = f64::from(blk.left) * pw;
                    let bw = (f64::from(blk.right - blk.left) * pw).max(24.0);
                    let bh = (f64::from(blk.bottom - blk.top) * ph).max(11.0);
                    let by_top = ph - f64::from(blk.top) * ph;
                    let by_bot = (by_top - bh).max(4.0);

                    // Clean whiteout cover over original text box
                    let _ = writeln!(
                        stream,
                        "q 1 1 1 rg {:.2} {:.2} {:.2} {:.2} re f Q",
                        (bx - 1.5).max(0.0),
                        (by_bot - 1.5).max(0.0),
                        bw + 3.0,
                        bh + 3.0
                    );

                    let mut sz = f64::from(blk.font_size_pt).clamp(7.5, 22.0);
                    let mut wrapped = wrap_unicode_text_lines(tr, bw + 12.0, sz);
                    if wrapped.len() > 1 && (wrapped.len() as f64) * sz * 1.18 > bh * 1.35 {
                        sz = (sz * 0.80).max(7.0);
                        wrapped = wrap_unicode_text_lines(tr, bw + 14.0, sz);
                    }
                    let rgb = parse_rgb_hex_or_default(&blk.color_hex, [15, 23, 42]);
                    let line_step = sz * 1.20;
                    for (li, ln) in wrapped.iter().enumerate() {
                        let ty = by_top - sz * 0.88 - (li as f64) * line_step;
                        if ty < 4.0 {
                            break;
                        }
                        write_pdf_vector_text_cmd(&mut stream, ln, bx, ty, sz, rgb);
                    }
                }
                out_pages.push(VectorCjkPdfPage {
                    width_pt: pw,
                    height_pt: ph,
                    jpegs: vec![(jpg, iw, ih, "Im0".to_string())],
                    content_stream: stream,
                    widget_indices: Vec::new(),
                });
            }
            PdfTranslationExportMode::BilingualSideBySide => {
                let gutter = 22.0f64;
                let total_w = pw * 2.0 + gutter;
                let right_x0 = pw + gutter;
                let mut stream = String::with_capacity(4096);

                // Left pane: original page at 1:1 fidelity
                let _ = writeln!(stream, "q {pw:.2} 0 0 {ph:.2} 0 0 cm /Im0 Do Q");
                // Center vertical divider rule + right pane subtle card border
                let div_x = pw + gutter * 0.5;
                let _ = writeln!(
                    stream,
                    "q 0.82 0.86 0.91 RG 1.0 w {div_x:.2} 18 m {div_x:.2} {:.2} l S Q",
                    ph - 18.0
                );
                let hdr_banner = format!(
                    "双语对照译文（{}）· 第 {} 页",
                    if target_lang_label.trim().is_empty() {
                        "目标语言"
                    } else {
                        target_lang_label.trim()
                    },
                    p_idx + 1
                );
                write_pdf_vector_text_cmd(
                    &mut stream,
                    &hdr_banner,
                    right_x0 + 20.0,
                    ph - 20.0,
                    8.5,
                    [100, 116, 139],
                );

                let mut last_baseline_y = ph - 34.0;
                for blk in page_blocks {
                    let tr = blk.translated_text.trim();
                    if tr.is_empty() {
                        continue;
                    }
                    let bx = right_x0 + (f64::from(blk.left) * pw).clamp(18.0, pw - 48.0);
                    let avail_w = (pw - (bx - right_x0) - 20.0).max(80.0);
                    let target_top_y = ph - f64::from(blk.top) * ph;
                    let sz = f64::from(blk.font_size_pt).clamp(8.5, 20.0);
                    let wrapped = wrap_unicode_text_lines(tr, avail_w, sz);
                    let rgb = parse_rgb_hex_or_default(&blk.color_hex, [15, 23, 42]);

                    let start_y = target_top_y.min(last_baseline_y);
                    let line_step = sz * 1.26;
                    for (li, ln) in wrapped.iter().enumerate() {
                        let ty = start_y - sz * 0.88 - (li as f64) * line_step;
                        if ty < 18.0 {
                            break;
                        }
                        write_pdf_vector_text_cmd(&mut stream, ln, bx, ty, sz, rgb);
                        last_baseline_y = ty - 3.5;
                    }
                }

                out_pages.push(VectorCjkPdfPage {
                    width_pt: total_w,
                    height_pt: ph,
                    jpegs: vec![(jpg, iw, ih, "Im0".to_string())],
                    content_stream: stream,
                    widget_indices: Vec::new(),
                });
            }
        }
    }

    assemble_vector_cjk_pdf_14(&out_pages, &[], None)
}

// =============================================================================
// 4. Item 14 — Multi-Page Contract Straddle Seal (`骑缝章`) & PDF AcroForm Engine
// =============================================================================

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfStraddleSealSpec {
    pub stamp: PdfStampSpec,
    pub y_center_norm: f32,
    pub seal_size_norm: f32,
    pub opacity: f32,
}

impl Default for PdfStraddleSealSpec {
    fn default() -> Self {
        Self {
            stamp: PdfStampSpec {
                shape: PdfStampShape::Circle,
                top_text: "示例科技有限公司".to_string(),
                center_text: String::new(),
                bottom_text: "合同专用章".to_string(),
                color_hex: "#DC2626".to_string(),
                has_star: true,
            },
            y_center_norm: 0.50,
            seal_size_norm: 0.24,
            opacity: 0.88,
        }
    }
}

fn star_inside(dx: f32, dy: f32, outer_r: f32) -> bool {
    if outer_r < 2.0 || dx.hypot(dy) > outer_r {
        return false;
    }
    let inner_r = outer_r * 0.382;
    let mut verts = [(0.0f32, 0.0f32); 10];
    for (i, slot) in verts.iter_mut().enumerate() {
        let ang = -std::f32::consts::FRAC_PI_2 + (i as f32) * std::f32::consts::PI / 5.0;
        let r = if (i & 1) == 0 { outer_r } else { inner_r };
        *slot = (r * ang.cos(), r * ang.sin());
    }
    let mut inside = false;
    let mut j = 9usize;
    for (i, &(xi, yi)) in verts.iter().enumerate() {
        let (xj, yj) = verts[j];
        if ((yi > dy) != (yj > dy)) && (dx < (xj - xi) * (dy - yi) / (yj - yi) + xi) {
            inside = !inside;
        }
        j = i;
    }
    inside
}

#[allow(clippy::too_many_arguments)]
fn plot_seal_glyph_alpha(
    rgba: &mut [u8],
    sw: usize,
    sh: usize,
    cx_px: isize,
    cy_px: isize,
    ch_code: char,
    scale: usize,
    rgb: [u8; 3],
    alpha: u8,
) {
    let sc = scale.clamp(1, 5) as isize;
    if ch_code.is_ascii() {
        let g = super::glyph_5x7(ch_code);
        let ox = cx_px - (5 * sc) / 2;
        let oy = cy_px - (7 * sc) / 2;
        for (ri, &bits) in g.iter().enumerate() {
            for ci in 0..5usize {
                if ((bits >> (4 - ci)) & 1) == 0 {
                    continue;
                }
                for dy in 0..sc {
                    for dx in 0..sc {
                        let px = ox + (ci as isize) * sc + dx;
                        let py = oy + (ri as isize) * sc + dy;
                        if px >= 0 && py >= 0 && (px as usize) < sw && (py as usize) < sh {
                            let o = ((py as usize) * sw + (px as usize)) * 4;
                            rgba[o] = rgb[0];
                            rgba[o + 1] = rgb[1];
                            rgba[o + 2] = rgb[2];
                            rgba[o + 3] = alpha;
                        }
                    }
                }
            }
        }
        return;
    }

    // Structured CJK seal character glyph matrix (9x9 grid centered at cx_px, cy_px)
    let gw = (6 * sc).max(8);
    let ox = cx_px - gw / 2;
    let oy = cy_px - gw / 2;
    let stroke = (sc / 2).max(1);
    let u = ch_code as u32;
    let h1 = u.wrapping_mul(0x9E37_79B9);
    let h2 = u.rotate_left(13).wrapping_mul(0x85EB_CA6B);

    let mut fill_bar = |x0: isize, y0: isize, x1: isize, y1: isize| {
        for py in y0.max(0)..y1.min(sh as isize) {
            for px in x0.max(0)..x1.min(sw as isize) {
                let o = ((py as usize) * sw + (px as usize)) * 4;
                rgba[o] = rgb[0];
                rgba[o + 1] = rgb[1];
                rgba[o + 2] = rgb[2];
                rgba[o + 3] = alpha;
            }
        }
    };

    for s_idx in 0..3isize {
        if ((h1 >> (s_idx * 3)) & 3) != 0 {
            let ry = oy + ((s_idx * 3 + 1) * gw) / 9;
            fill_bar(ox + stroke, ry, ox + gw - stroke, ry + stroke);
        }
    }
    for v_idx in 0..3isize {
        if ((h2 >> (v_idx * 3)) & 3) != 0 {
            let rx = ox + ((v_idx * 3 + 1) * gw) / 9;
            fill_bar(rx, oy + stroke, rx + stroke, oy + gw - stroke);
        }
    }
}

/// Renders a standalone transparent-background RGBA8 official red seal (`seal_w x seal_h`)
/// ready to be sliced vertically into `N` equal strips across multi-page contracts.
pub fn render_master_official_seal_rgba(
    seal_w: usize,
    seal_h: usize,
    spec: &PdfStampSpec,
    opacity: f32,
) -> Vec<u8> {
    let sw = seal_w.max(24);
    let sh = seal_h.max(24);
    let mut rgba = vec![0u8; sw * sh * 4];
    let rgb = parse_rgb_hex_or_default(&spec.color_hex, [220, 38, 38]);
    let alpha_u8 = clamp_u8(opacity.clamp(0.35, 1.0) * 255.0);

    let cx = sw as f32 * 0.5;
    let cy = sh as f32 * 0.5;

    match spec.shape {
        PdfStampShape::Circle | PdfStampShape::Oval => {
            let rx = if spec.shape == PdfStampShape::Circle {
                (sw.min(sh) as f32) * 0.46
            } else {
                sw as f32 * 0.46
            };
            let ry = if spec.shape == PdfStampShape::Circle {
                rx
            } else {
                sh as f32 * 0.44
            };
            let ring_t = (rx.min(ry) * 0.075).clamp(2.2, 8.0);
            let star_r = rx.min(ry) * 0.27;

            for py in 0..sh {
                let dy = py as f32 + 0.5 - cy;
                for px in 0..sw {
                    let dx = px as f32 + 0.5 - cx;
                    let norm_d = ((dx / rx).powi(2) + (dy / ry).powi(2)).sqrt();
                    let px_dist = (norm_d - 1.0).abs() * rx.min(ry);
                    let outer = px_dist <= ring_t * 0.5;
                    let inner = (px_dist - ring_t * 1.2).abs() <= 0.9 && norm_d < 1.0;
                    let star = spec.has_star && star_inside(dx, dy, star_r);
                    if outer || inner || star {
                        let o = (py * sw + px) * 4;
                        rgba[o] = rgb[0];
                        rgba[o + 1] = rgb[1];
                        rgba[o + 2] = rgb[2];
                        rgba[o + 3] = alpha_u8;
                    }
                }
            }

            let sc = ((sw.min(sh) as f32 / 96.0).round() as usize).clamp(1, 4);
            let top_chars: Vec<char> = spec.top_text.trim().chars().take(20).collect();
            if !top_chars.is_empty() {
                let total_span =
                    ((top_chars.len().saturating_sub(1) as f32) * 0.26).clamp(0.4, std::f32::consts::PI * 1.28);
                let start_ang = -std::f32::consts::FRAC_PI_2 - total_span * 0.5;
                let step = if top_chars.len() > 1 {
                    total_span / (top_chars.len() - 1) as f32
                } else {
                    0.0
                };
                for (i, &ch_c) in top_chars.iter().enumerate() {
                    let ang = if top_chars.len() == 1 {
                        -std::f32::consts::FRAC_PI_2
                    } else {
                        start_ang + (i as f32) * step
                    };
                    let gx = (cx + ang.cos() * rx * 0.71).round() as isize;
                    let gy = (cy + ang.sin() * ry * 0.71).round() as isize;
                    plot_seal_glyph_alpha(&mut rgba, sw, sh, gx, gy, ch_c, sc, rgb, alpha_u8);
                }
            }

            let bot_chars: Vec<char> = spec.bottom_text.trim().chars().take(12).collect();
            if !bot_chars.is_empty() {
                let step_x = (7 * sc) as isize;
                let total_w = (bot_chars.len() as isize) * step_x;
                let start_x = (cx.round() as isize) - total_w / 2 + step_x / 2;
                let by = (cy + ry * 0.55).round() as isize;
                for (i, &ch_c) in bot_chars.iter().enumerate() {
                    plot_seal_glyph_alpha(
                        &mut rgba,
                        sw,
                        sh,
                        start_x + (i as isize) * step_x,
                        by,
                        ch_c,
                        sc,
                        rgb,
                        alpha_u8,
                    );
                }
            }
        }
        PdfStampShape::Rect => {
            let bt = ((sw.min(sh) as f32 * 0.065).round() as usize).clamp(2, 8);
            for py in 0..sh {
                for px in 0..sw {
                    let on_border = px < bt || px + bt >= sw || py < bt || py + bt >= sh;
                    if on_border {
                        let o = (py * sw + px) * 4;
                        rgba[o] = rgb[0];
                        rgba[o + 1] = rgb[1];
                        rgba[o + 2] = rgb[2];
                        rgba[o + 3] = alpha_u8;
                    }
                }
            }
            let sc = ((sw.min(sh) as f32 / 90.0).round() as usize).clamp(1, 3);
            let chars: Vec<char> = if !spec.top_text.trim().is_empty() {
                spec.top_text.trim().chars().take(10).collect()
            } else {
                spec.center_text.trim().chars().take(10).collect()
            };
            if !chars.is_empty() {
                let step_x = (7 * sc) as isize;
                let start_x = (cx.round() as isize) - ((chars.len() as isize) * step_x) / 2 + step_x / 2;
                for (i, &ch_c) in chars.iter().enumerate() {
                    plot_seal_glyph_alpha(
                        &mut rgba,
                        sw,
                        sh,
                        start_x + (i as isize) * step_x,
                        cy.round() as isize,
                        ch_c,
                        sc,
                        rgb,
                        alpha_u8,
                    );
                }
            }
        }
    }
    rgba
}

/// Slices a red vector official seal vertically into `N = pages.len()` equal strips and stamps
/// strip `i` flush against the right margin (`x = page_w - strip_w`) of every page `0..N`.
pub fn apply_straddle_seal_across_pages_rgba(
    pages: &mut [BookPageFrame],
    straddle: &PdfStraddleSealSpec,
) {
    let n = pages.len();
    if n == 0 {
        return;
    }
    let ref_min_dim = pages
        .iter()
        .map(|(_, w, h)| (*w).min(*h) as f32)
        .fold(1240.0f32, f32::min)
        .max(200.0);
    let size_norm = straddle.seal_size_norm.clamp(0.10, 0.45);
    let base_h = ((ref_min_dim * size_norm).round() as usize).max(48);
    let base_w = match straddle.stamp.shape {
        PdfStampShape::Circle => base_h,
        PdfStampShape::Oval => ((base_h as f32 * 1.35).round() as usize).max(base_h),
        PdfStampShape::Rect => ((base_h as f32 * 1.25).round() as usize).max(base_h),
    }
    .max(n * 4);

    let master = render_master_official_seal_rgba(
        base_w,
        base_h,
        &straddle.stamp,
        straddle.opacity,
    );
    let y_norm = straddle.y_center_norm.clamp(0.08, 0.92);

    for (page_idx, (page_rgba, pw_u32, ph_u32)) in pages.iter_mut().enumerate() {
        let pw = *pw_u32 as usize;
        let ph = *ph_u32 as usize;
        if pw < 8 || ph < 8 || page_rgba.len() < pw.saturating_mul(ph).saturating_mul(4) {
            continue;
        }
        let sx0 = (page_idx * base_w) / n;
        let sx1 = (((page_idx + 1) * base_w) / n).max(sx0 + 1).min(base_w);
        let strip_w = (sx1 - sx0).min(pw);
        let dst_x0 = pw - strip_w;

        let center_y = (ph as f32 * y_norm).round() as isize;
        let dst_y0 = (center_y - (base_h as isize) / 2).clamp(0, (ph.saturating_sub(base_h)) as isize) as usize;
        let draw_h = base_h.min(ph.saturating_sub(dst_y0));

        for ry in 0..draw_h {
            for rx in 0..strip_w {
                let s_off = (ry * base_w + (sx0 + rx)) * 4;
                let sa = master[s_off + 3];
                if sa == 0 {
                    continue;
                }
                let af = f32::from(sa) / 255.0;
                let inv = 1.0 - af;
                let d_off = ((dst_y0 + ry) * pw + (dst_x0 + rx)) * 4;
                page_rgba[d_off] = clamp_u8(f32::from(master[s_off]) * af + f32::from(page_rgba[d_off]) * inv);
                page_rgba[d_off + 1] =
                    clamp_u8(f32::from(master[s_off + 1]) * af + f32::from(page_rgba[d_off + 1]) * inv);
                page_rgba[d_off + 2] =
                    clamp_u8(f32::from(master[s_off + 2]) * af + f32::from(page_rgba[d_off + 2]) * inv);
                page_rgba[d_off + 3] = 255;
            }
        }
    }
}

// -----------------------------------------------------------------------------
// Interactive PDF AcroForm Inspector & Coordinate Filler + Tamper-Evident Seal
// -----------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PdfAcroFormFieldKind {
    #[default]
    Text,
    Checkbox,
    Choice,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfAcroFormField {
    pub object_num: u32,
    pub name: String,
    pub label: String,
    pub kind: PdfAcroFormFieldKind,
    pub value: String,
    pub checked: bool,
    pub page_index: usize,
    pub rect_pt: [f32; 4],
    pub rect_norm: [f32; 4],
    pub read_only: bool,
    pub options: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct PdfFormFillItem {
    pub name: String,
    pub value: String,
    pub checked: Option<bool>,
}

fn parse_pdf_float_array(dict: &[u8], key: &[u8]) -> Option<Vec<f32>> {
    let pos = find_dict_key_value_pos(dict, key)?;
    if dict.get(pos) != Some(&b'[') {
        return None;
    }
    let end_rel = dict[pos + 1..].iter().position(|&b| b == b']')?;
    let inner = String::from_utf8_lossy(&dict[pos + 1..pos + 1 + end_rel]);
    let nums: Vec<f32> = inner
        .split_whitespace()
        .filter_map(|tok| tok.parse::<f32>().ok())
        .collect();
    if nums.is_empty() {
        None
    } else {
        Some(nums)
    }
}

fn parse_page_mediabox(doc: &ParsedPdfDoc, page_id: u32, fallback_mb: Option<&[u8]>) -> [f32; 4] {
    if let Some(obj) = doc.objects.get(&page_id) {
        if let Some(arr) = parse_pdf_float_array(&obj.dict_bytes, b"/MediaBox") {
            if arr.len() >= 4 {
                return [arr[0], arr[1], arr[2], arr[3]];
            }
        }
    }
    if let Some(mb_raw) = fallback_mb {
        let wrapped = [b"/MediaBox ".as_slice(), mb_raw].concat();
        if let Some(arr) = parse_pdf_float_array(&wrapped, b"/MediaBox") {
            if arr.len() >= 4 {
                return [arr[0], arr[1], arr[2], arr[3]];
            }
        }
    }
    [0.0, 0.0, A4_PT_W as f32, A4_PT_H as f32]
}

fn resolve_dict_or_ref_bytes(doc: &ParsedPdfDoc, dict: &[u8], key: &[u8]) -> Option<Vec<u8>> {
    if let Some(ref_id) = find_dict_ref(dict, key) {
        return doc.objects.get(&ref_id).map(|o| o.dict_bytes.clone());
    }
    let pos = find_dict_key_value_pos(dict, key)?;
    if dict.get(pos..pos + 2) == Some(b"<<") {
        let mut depth = 0usize;
        let mut i = pos;
        while i + 1 < dict.len() {
            if dict[i] == b'<' && dict[i + 1] == b'<' {
                depth += 1;
                i += 2;
            } else if dict[i] == b'>' && dict[i + 1] == b'>' {
                depth -= 1;
                i += 2;
                if depth == 0 {
                    return Some(dict[pos..i].to_vec());
                }
            } else {
                i += 1;
            }
        }
    }
    None
}

fn decode_pdf_field_value_or_name(dict: &[u8], key: &[u8]) -> String {
    if let Some(str_b) = find_dict_string_bytes(dict, key) {
        return decode_pdf_title_string(&str_b);
    }
    if let Some(name_b) = find_dict_name(dict, key) {
        return String::from_utf8_lossy(&name_b)
            .trim_start_matches('/')
            .to_string();
    }
    String::new()
}

struct InheritedFieldCtx {
    name_prefix: String,
    ft: Option<Vec<u8>>,
    value: Option<String>,
    ff: i64,
}

#[allow(clippy::too_many_arguments)]
fn walk_acroform_field_node(
    doc: &ParsedPdfDoc,
    obj_id: u32,
    inherited: &InheritedFieldCtx,
    page_id_to_idx: &HashMap<u32, (usize, [f32; 4])>,
    annot_to_page_idx: &HashMap<u32, (usize, [f32; 4])>,
    visited: &mut HashSet<u32>,
    seen_rects: &mut HashSet<(usize, String)>,
    out: &mut Vec<PdfAcroFormField>,
) {
    if !visited.insert(obj_id) {
        return;
    }
    let Some(obj) = doc.objects.get(&obj_id) else {
        return;
    };
    let dict = &obj.dict_bytes;

    let own_t = find_dict_string_bytes(dict, b"/T")
        .map(|b| decode_pdf_title_string(&b))
        .unwrap_or_default();
    let full_name = match (inherited.name_prefix.is_empty(), own_t.is_empty()) {
        (true, true) => String::new(),
        (true, false) => own_t,
        (false, true) => inherited.name_prefix.clone(),
        (false, false) => format!("{}.{own_t}", inherited.name_prefix),
    };

    let eff_ft = find_dict_name(dict, b"/FT").or_else(|| inherited.ft.clone());
    let own_v = decode_pdf_field_value_or_name(dict, b"/V");
    let eff_v = if !own_v.is_empty() {
        Some(own_v)
    } else {
        inherited.value.clone()
    };
    let eff_ff = find_dict_direct_int(dict, b"/Ff").unwrap_or(inherited.ff);

    let kids = find_dict_array_refs(dict, b"/Kids");
    let has_rect = parse_pdf_float_array(dict, b"/Rect").is_some_and(|r| r.len() >= 4);

    if !kids.is_empty() && !has_rect {
        let next_ctx = InheritedFieldCtx {
            name_prefix: full_name,
            ft: eff_ft,
            value: eff_v,
            ff: eff_ff,
        };
        for kid in kids {
            walk_acroform_field_node(
                doc,
                kid,
                &next_ctx,
                page_id_to_idx,
                annot_to_page_idx,
                visited,
                seen_rects,
                out,
            );
        }
        return;
    }

    // Leaf widget field
    let Some(ft_bytes) = eff_ft else {
        return;
    };
    // Skip pushbuttons (`/Ff` bit 17 = 65536) and signature fields (`/Sig`)
    if ft_bytes == b"/Sig" || (ft_bytes == b"/Btn" && (eff_ff & (1 << 16)) != 0) {
        return;
    }
    let kind = match ft_bytes.as_slice() {
        b"/Btn" => PdfAcroFormFieldKind::Checkbox,
        b"/Ch" => PdfAcroFormFieldKind::Choice,
        _ => PdfAcroFormFieldKind::Text,
    };

    let (page_index, mb) = find_dict_ref(dict, b"/P")
        .and_then(|pid| page_id_to_idx.get(&pid).copied())
        .or_else(|| annot_to_page_idx.get(&obj_id).copied())
        .unwrap_or((0, [0.0, 0.0, A4_PT_W as f32, A4_PT_H as f32]));

    let raw_rect = parse_pdf_float_array(dict, b"/Rect").unwrap_or_else(|| vec![72.0, 700.0, 260.0, 722.0]);
    let (rx0, ry0, rx1, ry1) = if raw_rect.len() >= 4 {
        (
            raw_rect[0].min(raw_rect[2]),
            raw_rect[1].min(raw_rect[3]),
            raw_rect[0].max(raw_rect[2]),
            raw_rect[1].max(raw_rect[3]),
        )
    } else {
        (72.0, 700.0, 260.0, 722.0)
    };

    let pw = (mb[2] - mb[0]).abs().max(1.0);
    let ph = (mb[3] - mb[1]).abs().max(1.0);
    let norm_x = clamp01_f32((rx0 - mb[0]) / pw);
    let norm_y = clamp01_f32((mb[3] - ry1) / ph);
    let norm_w = clamp01_f32((rx1 - rx0) / pw).max(0.01);
    let norm_h = clamp01_f32((ry1 - ry0) / ph).max(0.01);

    let field_name = if full_name.is_empty() {
        format!("field_{obj_id}")
    } else {
        full_name
    };
    let dedup_key = (
        page_index,
        format!("{field_name}:{:.1}:{:.1}", rx0, ry0),
    );
    if !seen_rects.insert(dedup_key) {
        return;
    }

    let label = find_dict_string_bytes(dict, b"/TU")
        .map(|b| decode_pdf_title_string(&b))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| field_name.clone());

    let val_str = eff_v.unwrap_or_default();
    let as_state = decode_pdf_field_value_or_name(dict, b"/AS");
    let checked = if kind == PdfAcroFormFieldKind::Checkbox {
        let probe = if !val_str.is_empty() {
            val_str.as_str()
        } else {
            as_state.as_str()
        };
        !probe.is_empty() && !probe.eq_ignore_ascii_case("Off") && probe != "false" && probe != "0"
    } else {
        false
    };

    out.push(PdfAcroFormField {
        object_num: obj_id,
        name: field_name,
        label,
        kind,
        value: val_str,
        checked,
        page_index,
        rect_pt: [rx0, ry0, rx1, ry1],
        rect_norm: [norm_x, norm_y, norm_w, norm_h],
        read_only: (eff_ff & 1) != 0,
        options: Vec::new(),
    });
}

/// Inspects interactive PDF `/AcroForm` `/Fields` and `/Subtype /Widget` page annotations,
/// returning field names, labels, current values, checkbox states, and normalized page coordinates.
pub fn inspect_pdf_acroform_fields(pdf_bytes: &[u8]) -> Result<Vec<PdfAcroFormField>, String> {
    let mut doc = parse_pdf_doc(pdf_bytes)?;
    if doc.encrypt_num.is_some()
        || find_dict_key_value_pos(&doc.trailer_raw, b"/Encrypt").is_some()
    {
        return Err("该 PDF 已启用打开密码保护，请先解锁后再读取表单字段".to_string());
    }
    expand_pdf_object_streams(&mut doc);

    let ordered_pages = extract_pages_for_doc(&doc);
    let mut page_id_to_idx: HashMap<u32, (usize, [f32; 4])> = HashMap::new();
    let mut annot_to_page_idx: HashMap<u32, (usize, [f32; 4])> = HashMap::new();
    let mut page_widget_refs: Vec<u32> = Vec::new();

    for (idx, (pid, inh_mb, _)) in ordered_pages.iter().enumerate() {
        let mb = parse_page_mediabox(&doc, *pid, inh_mb.as_deref());
        page_id_to_idx.insert(*pid, (idx, mb));
        if let Some(p_obj) = doc.objects.get(pid) {
            for aid in find_dict_array_refs(&p_obj.dict_bytes, b"/Annots") {
                annot_to_page_idx.insert(aid, (idx, mb));
                page_widget_refs.push(aid);
            }
        }
    }

    let mut fields = Vec::new();
    let mut visited = HashSet::new();
    let mut seen_rects = HashSet::new();
    let root_ctx = InheritedFieldCtx {
        name_prefix: String::new(),
        ft: None,
        value: None,
        ff: 0,
    };

    if let Some(root_id) = doc.root_num {
        if let Some(cat) = doc.objects.get(&root_id) {
            if let Some(acro_dict) = resolve_dict_or_ref_bytes(&doc, &cat.dict_bytes, b"/AcroForm")
            {
                for fid in find_dict_array_refs(&acro_dict, b"/Fields") {
                    walk_acroform_field_node(
                        &doc,
                        fid,
                        &root_ctx,
                        &page_id_to_idx,
                        &annot_to_page_idx,
                        &mut visited,
                        &mut seen_rects,
                        &mut fields,
                    );
                }
            }
        }
    }

    // Also discover standalone `/Subtype /Widget` annotations listed directly under page `/Annots`
    for aid in page_widget_refs {
        if let Some(a_obj) = doc.objects.get(&aid) {
            if find_dict_name(&a_obj.dict_bytes, b"/Subtype").as_deref() == Some(b"/Widget")
                || find_dict_name(&a_obj.dict_bytes, b"/FT").is_some()
            {
                walk_acroform_field_node(
                    &doc,
                    aid,
                    &root_ctx,
                    &page_id_to_idx,
                    &annot_to_page_idx,
                    &mut visited,
                    &mut seen_rects,
                    &mut fields,
                );
            }
        }
    }

    fields.sort_by(|a, b| {
        a.page_index
            .cmp(&b.page_index)
            .then_with(|| a.rect_norm[1].total_cmp(&b.rect_norm[1]))
            .then_with(|| a.rect_norm[0].total_cmp(&b.rect_norm[0]))
    });
    Ok(fields)
}

/// Fills interactive PDF AcroForm fields onto rendered page JPEGs with crisp vector CJK/Latin
/// glyphs & vector checkmarks, updates the embedded `/AcroForm` `/Fields` `/V` dictionary entries,
/// and optionally stamps a SHA-256 tamper-evident verification seal footer.
/// Returns `(pdf_bytes, filled_field_count, sha256_digest_hex)`.
pub fn build_filled_acroform_pdf(
    source_pdf_bytes: &[u8],
    page_jpegs: &[(&[u8], u32, u32)],
    page_dims_pt: &[(f32, f32)],
    fields: &[PdfAcroFormField],
    updates: &[PdfFormFillItem],
    add_tamper_seal: bool,
) -> Result<(Vec<u8>, usize, String), String> {
    if !fields.is_empty() {
        if let Ok(inc) = crate::doc_v17_deep::fill_acroform_pdf_lossless_incremental(
            source_pdf_bytes,
            fields,
            updates,
            add_tamper_seal,
        ) {
            return Ok((inc.pdf_bytes, inc.filled_count, inc.sha256_digest));
        }
    }
    if page_jpegs.is_empty() {
        return Err("没有可导出的 PDF 页面".to_string());
    }
    let update_map: HashMap<&str, &PdfFormFillItem> =
        updates.iter().map(|u| (u.name.as_str(), u)).collect();

    let mut merged_fields: Vec<PdfAcroFormField> = fields.to_vec();
    let mut filled_count = 0usize;
    for f in &mut merged_fields {
        if let Some(upd) = update_map.get(f.name.as_str()) {
            match f.kind {
                PdfAcroFormFieldKind::Checkbox => {
                    let next_chk = upd.checked.unwrap_or_else(|| {
                        let low = upd.value.trim().to_ascii_lowercase();
                        matches!(low.as_str(), "true" | "1" | "yes" | "on" | "checked")
                    });
                    f.checked = next_chk;
                    f.value = if next_chk {
                        "Yes".to_string()
                    } else {
                        "Off".to_string()
                    };
                    filled_count += 1;
                }
                PdfAcroFormFieldKind::Text | PdfAcroFormFieldKind::Choice => {
                    f.value = upd.value.clone();
                    if !f.value.trim().is_empty() {
                        filled_count += 1;
                    }
                }
            }
        }
    }

    // Compute deterministic SHA-256 tamper-evident digest over source PDF + canonical filled values
    let mut hasher = Sha256::new();
    hasher.update(b"PinShotFormSealV1:");
    hasher.update(Sha256::digest(source_pdf_bytes));
    for f in &merged_fields {
        hasher.update(f.name.as_bytes());
        hasher.update(b"=");
        if f.kind == PdfAcroFormFieldKind::Checkbox {
            hasher.update(if f.checked { b"1;" } else { b"0;" });
        } else {
            hasher.update(f.value.as_bytes());
            hasher.update(b";");
        }
    }
    let digest_bytes = hasher.finalize();
    let mut sha256_hex = String::with_capacity(64);
    for b in digest_bytes {
        let _ = write!(sha256_hex, "{b:02x}");
    }

    let page_count = page_jpegs.len().min(MAX_DOC_EXPORT_PAGES);
    let mut out_pages: Vec<VectorCjkPdfPage<'_>> = Vec::with_capacity(page_count);
    let mut rebuilt_widgets: Vec<RebuiltWidgetSpec> = Vec::with_capacity(merged_fields.len());

    for (p_idx, &(jpg, iw, ih)) in page_jpegs.iter().take(page_count).enumerate() {
        let (pw_f, ph_f) = page_dims_pt
            .get(p_idx)
            .copied()
            .unwrap_or((A4_PT_W as f32, A4_PT_H as f32));
        let pw = f64::from(pw_f.max(200.0));
        let ph = f64::from(ph_f.max(200.0));

        let mut stream = format!("q {pw:.2} 0 0 {ph:.2} 0 0 cm /Im0 Do Q\n");
        let mut p_widgets = Vec::new();

        for f in merged_fields.iter().filter(|f| f.page_index == p_idx) {
            let [x0_f, y0_f, x1_f, y1_f] = f.rect_pt;
            let (x0, y0, x1, y1) = (
                f64::from(x0_f),
                f64::from(y0_f),
                f64::from(x1_f),
                f64::from(y1_f),
            );
            let box_w = (x1 - x0).max(8.0);
            let box_h = (y1 - y0).max(8.0);

            match f.kind {
                PdfAcroFormFieldKind::Checkbox => {
                    // Clean white interior + crisp checkmark when checked
                    let _ = writeln!(
                        stream,
                        "q 1 1 1 rg {:.2} {:.2} {:.2} {:.2} re f 0.20 0.29 0.42 RG 0.8 w {:.2} {:.2} {:.2} {:.2} re S Q",
                        x0 + 0.8,
                        y0 + 0.8,
                        (box_w - 1.6).max(4.0),
                        (box_h - 1.6).max(4.0),
                        x0 + 0.8,
                        y0 + 0.8,
                        (box_w - 1.6).max(4.0),
                        (box_h - 1.6).max(4.0)
                    );
                    if f.checked {
                        let mx0 = x0 + box_w * 0.20;
                        let my0 = y0 + box_h * 0.50;
                        let mx1 = x0 + box_w * 0.43;
                        let my1 = y0 + box_h * 0.24;
                        let mx2 = x0 + box_w * 0.82;
                        let my2 = y0 + box_h * 0.78;
                        let _ = writeln!(
                            stream,
                            "q 0.06 0.32 0.78 RG 1.8 w 1 J 1 j {mx0:.2} {my0:.2} m {mx1:.2} {my1:.2} l {mx2:.2} {my2:.2} l S Q"
                        );
                    }
                }
                PdfAcroFormFieldKind::Text | PdfAcroFormFieldKind::Choice => {
                    if !f.value.trim().is_empty() {
                        let _ = writeln!(
                            stream,
                            "q 1 1 1 rg {:.2} {:.2} {:.2} {:.2} re f Q",
                            x0 + 0.8,
                            y0 + 0.8,
                            (box_w - 1.6).max(4.0),
                            (box_h - 1.6).max(4.0)
                        );
                        let sz = (box_h * 0.62).clamp(8.0, 15.0);
                        let baseline_y = y0 + (box_h - sz) * 0.5 + sz * 0.14;
                        write_pdf_vector_text_cmd(
                            &mut stream,
                            f.value.trim(),
                            x0 + 3.0,
                            baseline_y,
                            sz,
                            [15, 23, 42],
                        );
                    }
                }
            }

            let w_idx = rebuilt_widgets.len();
            rebuilt_widgets.push(RebuiltWidgetSpec {
                page_index: p_idx,
                name: f.name.clone(),
                is_checkbox: f.kind == PdfAcroFormFieldKind::Checkbox,
                value: f.value.clone(),
                checked: f.checked,
                rect_pt: f.rect_pt,
            });
            p_widgets.push(w_idx);
        }

        if add_tamper_seal && p_idx + 1 == page_count {
            let short_sig = format!(
                "文档防伪签封核验摘要 SHA-256: {}...{}  (共 {} 页)",
                &sha256_hex[..16],
                &sha256_hex[56..],
                page_count
            );
            let _ = writeln!(
                stream,
                "q 0.96 0.97 0.99 rg 0.78 0.83 0.90 RG 0.7 w 28 12 {:.2} 18 re B Q",
                (pw - 56.0).max(120.0)
            );
            write_pdf_vector_text_cmd(&mut stream, &short_sig, 36.0, 17.5, 8.0, [30, 58, 138]);
        }

        out_pages.push(VectorCjkPdfPage {
            width_pt: pw,
            height_pt: ph,
            jpegs: vec![(jpg, iw, ih, "Im0".to_string())],
            content_stream: stream,
            widget_indices: p_widgets,
        });
    }

    let subject_opt = add_tamper_seal.then(|| format!("SHA256:{sha256_hex}"));
    let pdf_out = assemble_vector_cjk_pdf_14(&out_pages, &rebuilt_widgets, subject_opt.as_deref())?;
    Ok((pdf_out, filled_count, sha256_hex))
}

// =============================================================================
// 5. Item 15 — Page-Turn Stillness Auto-Shutter Engine
// =============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AutoShutterPhase {
    #[default]
    Idle,
    MotionDetected,
    Stabilizing,
    Triggered,
    Cooldown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageTurnShutterState {
    pub phase: AutoShutterPhase,
    pub motion_seen_at_ms: u64,
    pub still_since_ms: u64,
    pub last_capture_ms: u64,
    pub capture_count: u32,
    pub stillness_threshold_ms: u64,
    pub cooldown_ms: u64,
    pub min_sharpness: f32,
}

impl Default for PageTurnShutterState {
    fn default() -> Self {
        Self {
            phase: AutoShutterPhase::Idle,
            motion_seen_at_ms: 0,
            still_since_ms: 0,
            last_capture_ms: 0,
            capture_count: 0,
            stillness_threshold_ms: 600,
            cooldown_ms: 1300,
            min_sharpness: 11.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageTurnShutterVerdict {
    pub should_fire: bool,
    pub state: PageTurnShutterState,
    pub motion_score: f32,
    pub sharpness_score: f32,
    pub downsampled_luma: Vec<u8>,
    pub hint_text: String,
}

/// Evaluates live book-scanning camera frames to detect a page-turn motion spike followed by
/// `>= 600ms` stillness AND Laplacian focus sharpness above `min_sharpness`, triggering hands-free
/// continuous book auto-shutter without duplicate captures.
pub fn evaluate_page_turn_auto_shutter(
    prev_luma: &[u8],
    curr_rgba: &[u8],
    width: u32,
    height: u32,
    now_ms: u64,
    mut state: PageTurnShutterState,
) -> PageTurnShutterVerdict {
    let w = width as usize;
    let h = height as usize;
    if w < 16 || h < 16 || curr_rgba.len() < w.saturating_mul(h).saturating_mul(4) {
        return PageTurnShutterVerdict {
            should_fire: false,
            state,
            motion_score: 0.0,
            sharpness_score: 0.0,
            downsampled_luma: Vec::new(),
            hint_text: "等待摄像头画面就绪…".to_string(),
        };
    }

    if state.stillness_threshold_ms == 0 {
        state.stillness_threshold_ms = 600;
    }
    if state.cooldown_ms == 0 {
        state.cooldown_ms = 1300;
    }
    if state.min_sharpness <= 0.5 {
        state.min_sharpness = 11.0;
    }

    let gw = 96usize.min(w);
    let gh = 96usize.min(h);
    let mut curr_luma = vec![0u8; gw * gh];

    for gy in 0..gh {
        let sy = (gy * (h - 1)) / (gh - 1).max(1);
        for gx in 0..gw {
            let sx = (gx * (w - 1)) / (gw - 1).max(1);
            let o = (sy * w + sx) * 4;
            let l = ((u16::from(curr_rgba[o]) * 77
                + u16::from(curr_rgba[o + 1]) * 150
                + u16::from(curr_rgba[o + 2]) * 29)
                >> 8) as u8;
            curr_luma[gy * gw + gx] = l;
        }
    }

    // 4-neighbor Laplacian focus sharpness over central 76% document region
    let x_lo = (gw * 12 / 100).max(1);
    let x_hi = (gw - x_lo).max(x_lo + 1).min(gw - 1);
    let y_lo = (gh * 12 / 100).max(1);
    let y_hi = (gh - y_lo).max(y_lo + 1).min(gh - 1);
    let mut lap_sum = 0.0f32;
    let mut lap_cnt = 0usize;
    for gy in y_lo..y_hi {
        for gx in x_lo..x_hi {
            let c = i32::from(curr_luma[gy * gw + gx]) * 4;
            let n = i32::from(curr_luma[(gy - 1) * gw + gx])
                + i32::from(curr_luma[(gy + 1) * gw + gx])
                + i32::from(curr_luma[gy * gw + gx - 1])
                + i32::from(curr_luma[gy * gw + gx + 1]);
            lap_sum += (c - n).unsigned_abs() as f32;
            lap_cnt += 1;
        }
    }
    let sharpness_score = if lap_cnt > 0 {
        lap_sum / lap_cnt as f32
    } else {
        0.0
    };

    let motion_score = if prev_luma.len() == curr_luma.len() {
        let diff_sum: u64 = prev_luma
            .iter()
            .zip(curr_luma.iter())
            .map(|(&a, &b)| u64::from(a.abs_diff(b)))
            .sum();
        diff_sum as f32 / curr_luma.len() as f32
    } else {
        0.0
    };

    // Cooldown phase after capture -> wait for cooldown expiry, then wait for next page turn
    if state.phase == AutoShutterPhase::Cooldown || state.phase == AutoShutterPhase::Triggered {
        if now_ms >= state.last_capture_ms.saturating_add(state.cooldown_ms) {
            state.phase = AutoShutterPhase::Idle;
            state.motion_seen_at_ms = 0;
            state.still_since_ms = 0;
        } else {
            return PageTurnShutterVerdict {
                should_fire: false,
                state,
                motion_score,
                sharpness_score,
                downsampled_luma: curr_luma,
                hint_text: "已连拍当前页，请翻到下一页…".to_string(),
            };
        }
    }

    const MOTION_SPIKE_THRESHOLD: f32 = 10.5;
    const STILLNESS_THRESHOLD: f32 = 3.8;

    if motion_score >= MOTION_SPIKE_THRESHOLD {
        state.phase = AutoShutterPhase::MotionDetected;
        state.motion_seen_at_ms = now_ms;
        state.still_since_ms = 0;
        return PageTurnShutterVerdict {
            should_fire: false,
            state,
            motion_score,
            sharpness_score,
            downsampled_luma: curr_luma,
            hint_text: "检测到翻页动作，铺平书页后将自动拍摄…".to_string(),
        };
    }

    if matches!(
        state.phase,
        AutoShutterPhase::MotionDetected | AutoShutterPhase::Stabilizing
    ) {
        if motion_score <= STILLNESS_THRESHOLD {
            if state.still_since_ms == 0 || state.phase != AutoShutterPhase::Stabilizing {
                state.phase = AutoShutterPhase::Stabilizing;
                state.still_since_ms = now_ms;
            }
            let elapsed = now_ms.saturating_sub(state.still_since_ms);
            if elapsed >= state.stillness_threshold_ms {
                if sharpness_score >= state.min_sharpness {
                    state.phase = AutoShutterPhase::Cooldown;
                    state.last_capture_ms = now_ms;
                    state.capture_count = state.capture_count.saturating_add(1);
                    state.still_since_ms = 0;
                    let cnt = state.capture_count;
                    return PageTurnShutterVerdict {
                        should_fire: true,
                        state,
                        motion_score,
                        sharpness_score,
                        downsampled_luma: curr_luma,
                        hint_text: format!("清晰稳定，已自动抓拍第 {cnt} 页！"),
                    };
                }
                return PageTurnShutterVerdict {
                    should_fire: false,
                    state,
                    motion_score,
                    sharpness_score,
                    downsampled_luma: curr_luma,
                    hint_text: "书页已静止，正在等待镜头清晰合焦…".to_string(),
                };
            }
            let req_ms = state.stillness_threshold_ms;
            return PageTurnShutterVerdict {
                should_fire: false,
                state,
                motion_score,
                sharpness_score,
                downsampled_luma: curr_luma,
                hint_text: format!("书页稳像对焦中（{elapsed}/{req_ms} ms）…"),
            };
        }
        // Mild residual movement resets stillness timer while keeping MotionDetected armed
        state.phase = AutoShutterPhase::MotionDetected;
        state.still_since_ms = 0;
        return PageTurnShutterVerdict {
            should_fire: false,
            state,
            motion_score,
            sharpness_score,
            downsampled_luma: curr_luma,
            hint_text: "请移开手部并保持书页静止…".to_string(),
        };
    }

    PageTurnShutterVerdict {
        should_fire: false,
        state,
        motion_score,
        sharpness_score,
        downsampled_luma: curr_luma,
        hint_text: "自动翻页连拍待命中：翻动书页并停稳 0.6 秒即可自动快门".to_string(),
    }
}

// =============================================================================
// 6. Item 17 — Native Electronic Vector PDF -> Styled Word / Excel / PPT
// =============================================================================

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativePdfHyperlink {
    pub rect_pt: [f32; 4], // [x0, y0_bottom, x1, y1_bottom]
    pub uri: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativePdfStyledRun {
    pub text: String,
    pub x_pt: f32,
    pub y_top_pt: f32,
    pub width_pt: f32,
    pub height_pt: f32,
    pub font_size_pt: f32,
    pub color_hex: String,
    pub bold: bool,
    pub uri: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativePdfStyledParagraph {
    pub indent_left_twips: i32,
    pub heading_level: u8,
    pub y_top_pt: f32,
    pub runs: Vec<NativePdfStyledRun>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativePdfVectorChart {
    pub page_index: usize,
    pub x_pt: f32,
    pub y_top_pt: f32,
    pub width_pt: f32,
    pub height_pt: f32,
    pub segment_count: usize,
    pub px_w: u32,
    pub px_h: u32,
    #[serde(skip)]
    pub jpeg_bytes: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NativePdfRichPage {
    pub page_index: usize,
    pub width_pt: f32,
    pub height_pt: f32,
    pub has_native_glyphs: bool,
    pub runs: Vec<NativePdfStyledRun>,
    pub paragraphs: Vec<NativePdfStyledParagraph>,
    pub vector_tables: Vec<DocRecognizedTable>,
    pub hyperlinks: Vec<NativePdfHyperlink>,
    #[serde(default)]
    pub vector_charts: Vec<NativePdfVectorChart>,
}

#[derive(Default, Clone)]
struct FontCMapInfo {
    code_to_str: HashMap<u32, String>,
    is_two_byte: bool,
    is_bold: bool,
}

fn parse_hex_u32(raw_hex: &str) -> Option<(u32, usize)> {
    let clean: String = raw_hex.chars().filter(|c| !c.is_whitespace()).collect();
    if clean.is_empty() || clean.len() > 8 {
        return None;
    }
    let val = u32::from_str_radix(&clean, 16).ok()?;
    Some((val, clean.len() / 2))
}

fn decode_cmap_target_hex(raw_hex: &str) -> String {
    let clean: String = raw_hex.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    if clean.len() >= 4 && (clean.len() & 3) == 0 {
        let mut units = Vec::with_capacity(clean.len() / 4);
        let mut i = 0usize;
        while i + 4 <= clean.len() {
            if let Ok(u) = u16::from_str_radix(&clean[i..i + 4], 16) {
                units.push(u);
            }
            i += 4;
        }
        return String::from_utf16_lossy(&units);
    }
    if let Ok(code) = u32::from_str_radix(&clean, 16) {
        if let Some(ch) = char::from_u32(code) {
            return ch.to_string();
        }
    }
    String::new()
}

fn parse_tounicode_cmap(cmap_bytes: &[u8], is_bold: bool) -> FontCMapInfo {
    let text = String::from_utf8_lossy(cmap_bytes);
    let mut info = FontCMapInfo {
        code_to_str: HashMap::new(),
        is_two_byte: text.contains("<0000>") || text.contains("Identity-H") || text.contains("UniGB"),
        is_bold,
    };

    let extract_angle_tokens = |section: &str| -> Vec<String> {
        let mut toks = Vec::new();
        let bytes = section.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() {
            if bytes[i] == b'<' {
                if let Some(rel_end) = bytes[i + 1..].iter().position(|&b| b == b'>') {
                    toks.push(String::from_utf8_lossy(&bytes[i + 1..i + 1 + rel_end]).into_owned());
                    i += rel_end + 2;
                    continue;
                }
            }
            i += 1;
        }
        toks
    };

    let mut cur = 0usize;
    while let Some(rel) = text[cur..].find("beginbfchar") {
        let s = cur + rel + "beginbfchar".len();
        let Some(end_rel) = text[s..].find("endbfchar") else {
            break;
        };
        let toks = extract_angle_tokens(&text[s..s + end_rel]);
        for pair in toks.chunks(2) {
            if pair.len() == 2 {
                if let Some((src_code, byte_len)) = parse_hex_u32(&pair[0]) {
                    if byte_len >= 2 {
                        info.is_two_byte = true;
                    }
                    let dst = decode_cmap_target_hex(&pair[1]);
                    if !dst.is_empty() {
                        info.code_to_str.insert(src_code, dst);
                    }
                }
            }
        }
        cur = s + end_rel + "endbfchar".len();
    }

    let mut r_cur = 0usize;
    while let Some(rel) = text[r_cur..].find("beginbfrange") {
        let s = r_cur + rel + "beginbfrange".len();
        let Some(end_rel) = text[s..].find("endbfrange") else {
            break;
        };
        let toks = extract_angle_tokens(&text[s..s + end_rel]);
        for trip in toks.chunks(3) {
            if trip.len() == 3 {
                if let (Some((lo, b_len)), Some((hi, _))) =
                    (parse_hex_u32(&trip[0]), parse_hex_u32(&trip[1]))
                {
                    if b_len >= 2 {
                        info.is_two_byte = true;
                    }
                    if let Some((dst_base, _)) = parse_hex_u32(&trip[2]) {
                        let span = hi.saturating_sub(lo).min(4096);
                        for step in 0..=span {
                            if let Some(ch) = char::from_u32(dst_base.saturating_add(step)) {
                                info.code_to_str.insert(lo + step, ch.to_string());
                            }
                        }
                    }
                }
            }
        }
        r_cur = s + end_rel + "endbfrange".len();
    }

    info
}

fn build_page_font_cmaps(
    doc: &ParsedPdfDoc,
    page_dict: &[u8],
    inherited_res: Option<&[u8]>,
) -> HashMap<String, FontCMapInfo> {
    let mut map = HashMap::new();
    let res_bytes = resolve_dict_or_ref_bytes(doc, page_dict, b"/Resources")
        .or_else(|| inherited_res.map(|b| b.to_vec()))
        .unwrap_or_default();
    if res_bytes.is_empty() {
        return map;
    }
    let Some(font_dict) = resolve_dict_or_ref_bytes(doc, &res_bytes, b"/Font") else {
        return map;
    };

    let mut i = 0usize;
    while i < font_dict.len() {
        if font_dict[i] == b'/' {
            let mut end = i + 1;
            while end < font_dict.len() && !is_pdf_delim(font_dict[end]) {
                end += 1;
            }
            let font_key = String::from_utf8_lossy(&font_dict[i + 1..end]).into_owned();
            let val_pos = skip_pdf_ws_and_comments(&font_dict, end);
            if let Some((f_obj_num, p1)) = parse_pdf_uint(&font_dict, val_pos) {
                let p2 = skip_pdf_ws_and_comments(&font_dict, p1);
                if let Some((_, p3)) = parse_pdf_uint(&font_dict, p2) {
                    let p4 = skip_pdf_ws_and_comments(&font_dict, p3);
                    if font_dict.get(p4) == Some(&b'R') {
                        if let Ok(fid) = u32::try_from(f_obj_num) {
                            if let Some(f_obj) = doc.objects.get(&fid) {
                                let base_font = find_dict_name(&f_obj.dict_bytes, b"/BaseFont")
                                    .map(|b| String::from_utf8_lossy(&b).to_ascii_lowercase())
                                    .unwrap_or_default();
                                let is_bold =
                                    base_font.contains("bold") || base_font.contains("heavy") || base_font.contains("black");
                                let encoding = find_dict_name(&f_obj.dict_bytes, b"/Encoding")
                                    .map(|b| String::from_utf8_lossy(&b).into_owned())
                                    .unwrap_or_default();

                                if let Some(tu_id) = find_dict_ref(&f_obj.dict_bytes, b"/ToUnicode") {
                                    if let Some(tu_obj) = doc.objects.get(&tu_id) {
                                        if let Some(ref raw_s) = tu_obj.stream_bytes {
                                            let dec = decode_pdf_stream_bytes(
                                                &tu_obj.dict_bytes,
                                                raw_s,
                                                2 * 1024 * 1024,
                                            );
                                            map.insert(font_key, parse_tounicode_cmap(&dec, is_bold));
                                            i = p4 + 1;
                                            continue;
                                        }
                                    }
                                }

                                let is_ucs2 = encoding.contains("UCS2")
                                    || encoding.contains("UTF16")
                                    || encoding.contains("Identity-H");
                                map.insert(
                                    font_key,
                                    FontCMapInfo {
                                        code_to_str: HashMap::new(),
                                        is_two_byte: is_ucs2,
                                        is_bold,
                                    },
                                );
                            }
                        }
                        i = p4 + 1;
                        continue;
                    }
                }
            }
            i = end;
            continue;
        }
        i += 1;
    }
    map
}

fn decode_glyph_bytes_with_font(raw: &[u8], font: Option<&FontCMapInfo>) -> String {
    if raw.len() >= 2 && raw[0] == 0xFE && raw[1] == 0xFF {
        let units: Vec<u16> = raw[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| u16::from_be_bytes(*p))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    if let Some(cmap) = font {
        if !cmap.code_to_str.is_empty() {
            let mut out = String::new();
            if cmap.is_two_byte && raw.len() >= 2 {
                let mut i = 0usize;
                while i + 2 <= raw.len() {
                    let code = u32::from(u16::from_be_bytes([raw[i], raw[i + 1]]));
                    if let Some(mapped) = cmap.code_to_str.get(&code) {
                        out.push_str(mapped);
                    } else if let Some(ch) = char::from_u32(code) {
                        if !ch.is_control() {
                            out.push(ch);
                        }
                    }
                    i += 2;
                }
                if !out.is_empty() {
                    return out;
                }
            } else {
                for &b in raw {
                    if let Some(mapped) = cmap.code_to_str.get(&u32::from(b)) {
                        out.push_str(mapped);
                    } else if !b.is_ascii_control() {
                        out.push(b as char);
                    }
                }
                if !out.is_empty() {
                    return out;
                }
            }
        } else if cmap.is_two_byte && raw.len() >= 2 && (raw.len() & 1) == 0 {
            let units: Vec<u16> = raw
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| u16::from_be_bytes(*p))
                .collect();
            let s = String::from_utf16_lossy(&units);
            if !s.trim().is_empty() {
                return s;
            }
        }
    }
    String::from_utf8_lossy(raw)
        .chars()
        .filter(|&c| !c.is_control() || c == '\t')
        .collect()
}

fn extract_page_link_annotations(doc: &ParsedPdfDoc, page_dict: &[u8]) -> Vec<NativePdfHyperlink> {
    let mut links = Vec::new();
    for aid in find_dict_array_refs(page_dict, b"/Annots") {
        let Some(a_obj) = doc.objects.get(&aid) else {
            continue;
        };
        if find_dict_name(&a_obj.dict_bytes, b"/Subtype").as_deref() != Some(b"/Link") {
            continue;
        }
        let Some(rect) = parse_pdf_float_array(&a_obj.dict_bytes, b"/Rect") else {
            continue;
        };
        if rect.len() < 4 {
            continue;
        }
        let uri_opt = resolve_dict_or_ref_bytes(doc, &a_obj.dict_bytes, b"/A")
            .and_then(|act| find_dict_string_bytes(&act, b"/URI"))
            .or_else(|| find_dict_string_bytes(&a_obj.dict_bytes, b"/URI"))
            .map(|b| decode_pdf_title_string(&b))
            .filter(|u| u.starts_with("http://") || u.starts_with("https://") || u.starts_with("mailto:"));

        if let Some(uri) = uri_opt {
            links.push(NativePdfHyperlink {
                rect_pt: [
                    rect[0].min(rect[2]),
                    rect[1].min(rect[3]),
                    rect[0].max(rect[2]),
                    rect[1].max(rect[3]),
                ],
                uri,
            });
        }
    }
    links
}

#[derive(Debug, Clone)]
enum StreamTok {
    Num(f32),
    Name(String),
    Str(Vec<u8>),
    Arr(Vec<StreamTok>),
    Op(String),
}

fn tokenize_pdf_content_stream(stream: &[u8]) -> Vec<StreamTok> {
    let mut toks = Vec::new();
    let mut arr_stack: Vec<Vec<StreamTok>> = Vec::new();
    let mut i = 0usize;

    let push_tok = |tok: StreamTok,
                    stack: &mut Vec<Vec<StreamTok>>,
                    out: &mut Vec<StreamTok>| {
        if let Some(top) = stack.last_mut() {
            top.push(tok);
        } else {
            out.push(tok);
        }
    };

    while i < stream.len() {
        i = skip_pdf_ws_and_comments(stream, i);
        if i >= stream.len() {
            break;
        }
        let b = stream[i];
        if b == b'(' {
            if let Some((lit, end)) = parse_pdf_literal_string(stream, i) {
                push_tok(StreamTok::Str(lit), &mut arr_stack, &mut toks);
                i = end;
                continue;
            }
            i += 1;
        } else if b == b'<' && stream.get(i + 1) == Some(&b'<') {
            // Skip inline dictionary
            let mut depth = 0usize;
            while i + 1 < stream.len() {
                if stream[i] == b'<' && stream[i + 1] == b'<' {
                    depth += 1;
                    i += 2;
                } else if stream[i] == b'>' && stream[i + 1] == b'>' {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    i += 1;
                }
            }
        } else if b == b'<' {
            if let Some((hx, end)) = parse_pdf_hex_string(stream, i) {
                push_tok(StreamTok::Str(hx), &mut arr_stack, &mut toks);
                i = end;
                continue;
            }
            i += 1;
        } else if b == b'[' {
            arr_stack.push(Vec::new());
            i += 1;
        } else if b == b']' {
            if let Some(done) = arr_stack.pop() {
                push_tok(StreamTok::Arr(done), &mut arr_stack, &mut toks);
            }
            i += 1;
        } else if b == b'/' {
            let mut end = i + 1;
            while end < stream.len() && !is_pdf_delim(stream[end]) {
                end += 1;
            }
            let name = String::from_utf8_lossy(&stream[i + 1..end]).into_owned();
            push_tok(StreamTok::Name(name), &mut arr_stack, &mut toks);
            i = end;
        } else {
            let mut end = i;
            while end < stream.len() && !is_pdf_delim(stream[end]) {
                end += 1;
            }
            let word = String::from_utf8_lossy(&stream[i..end]);
            // Skip inline image `BI ... ID ... EI` binary payload safely
            if word == "BI" {
                if let Some(rel_ei) = stream[end..].windows(4).position(|w| {
                    is_pdf_ws(w[0]) && w[1] == b'E' && w[2] == b'I' && is_pdf_delim(w[3])
                }) {
                    i = end + rel_ei + 3;
                    continue;
                }
            }
            if let Ok(num) = word.parse::<f32>() {
                push_tok(StreamTok::Num(num), &mut arr_stack, &mut toks);
            } else {
                push_tok(StreamTok::Op(word.into_owned()), &mut arr_stack, &mut toks);
            }
            i = end;
        }
    }
    toks
}

#[derive(Clone, Copy)]
struct PdfMat([f32; 6]);

impl Default for PdfMat {
    fn default() -> Self {
        Self([1.0, 0.0, 0.0, 1.0, 0.0, 0.0])
    }
}

impl PdfMat {
    fn mul(self, rhs: Self) -> Self {
        let a = self.0;
        let b = rhs.0;
        Self([
            a[0] * b[0] + a[1] * b[2],
            a[0] * b[1] + a[1] * b[3],
            a[2] * b[0] + a[3] * b[2],
            a[2] * b[1] + a[3] * b[3],
            a[4] * b[0] + a[5] * b[2] + b[4],
            a[4] * b[1] + a[5] * b[3] + b[5],
        ])
    }

    fn transform_pt(self, x: f32, y: f32) -> (f32, f32) {
        let m = self.0;
        (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
    }

    fn y_scale(self) -> f32 {
        self.0[2].hypot(self.0[3]).max(0.01)
    }
}

#[derive(Clone)]
struct PdfGraphicsState {
    ctm: PdfMat,
    fill_rgb: [u8; 3],
    font_key: String,
    font_size: f32,
    leading: f32,
}

impl Default for PdfGraphicsState {
    fn default() -> Self {
        Self {
            ctm: PdfMat::default(),
            fill_rgb: [15, 23, 42],
            font_key: String::new(),
            font_size: 11.0,
            leading: 13.0,
        }
    }
}

#[derive(Clone, Copy)]
struct VectorSegment {
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
}

fn cmyk_to_rgb(c: f32, m: f32, y: f32, k: f32) -> [u8; 3] {
    let inv_k = (1.0 - k.clamp(0.0, 1.0)).clamp(0.0, 1.0);
    [
        clamp_u8((1.0 - c.clamp(0.0, 1.0)) * inv_k * 255.0),
        clamp_u8((1.0 - m.clamp(0.0, 1.0)) * inv_k * 255.0),
        clamp_u8((1.0 - y.clamp(0.0, 1.0)) * inv_k * 255.0),
    ]
}

fn cluster_1d_coords(mut coords: Vec<f32>, tol: f32) -> Vec<f32> {
    coords.retain(|v| v.is_finite());
    coords.sort_by(f32::total_cmp);
    let mut clusters: Vec<(f32, usize)> = Vec::new();
    for v in coords {
        if let Some(last) = clusters.last_mut() {
            if (v - last.0).abs() <= tol {
                let new_cnt = last.1 + 1;
                last.0 = (last.0 * (last.1 as f32) + v) / (new_cnt as f32);
                last.1 = new_cnt;
                continue;
            }
        }
        clusters.push((v, 1));
    }
    clusters.into_iter().map(|(v, _)| v).collect()
}

/// Reconstructs vector-grid tables directly from PDF `re` / `m` / `l` horizontal & vertical
/// ruling segments and assigns overlapping `NativePdfStyledRun`s into exact `(row, col)` cells
/// (including merged cells `<w:gridSpan>` / `DocMergedCellRange`), marking consumed run indices.
fn reconstruct_vector_grid_tables(
    segments: &[VectorSegment],
    runs: &[NativePdfStyledRun],
    consumed_runs: &mut [bool],
) -> Vec<DocRecognizedTable> {
    let mut h_lines: Vec<(f32, f32, f32)> = Vec::new(); // (y_top, x_min, x_max)
    let mut v_lines: Vec<(f32, f32, f32)> = Vec::new(); // (x, y_min, y_max)

    for seg in segments {
        let dx = (seg.x1 - seg.x0).abs();
        let dy = (seg.y1 - seg.y0).abs();
        if dy <= 1.8 && dx >= 24.0 {
            h_lines.push(((seg.y0 + seg.y1) * 0.5, seg.x0.min(seg.x1), seg.x0.max(seg.x1)));
        } else if dx <= 1.8 && dy >= 12.0 {
            v_lines.push(((seg.x0 + seg.x1) * 0.5, seg.y0.min(seg.y1), seg.y0.max(seg.y1)));
        }
    }

    if h_lines.len() < 2 || v_lines.len() < 2 {
        return Vec::new();
    }

    let y_grid = cluster_1d_coords(h_lines.iter().map(|l| l.0).collect(), 3.5);
    let x_grid = cluster_1d_coords(v_lines.iter().map(|l| l.0).collect(), 3.5);

    if y_grid.len() < 2
        || x_grid.len() < 2
        || (y_grid.len() == 2 && x_grid.len() == 2)
        || y_grid.len() > 160
        || x_grid.len() > 32
    {
        return Vec::new();
    }

    let row_cnt = y_grid.len() - 1;
    let col_cnt = x_grid.len() - 1;
    let tbl_x0 = x_grid[0] - 2.0;
    let tbl_x1 = x_grid[col_cnt] + 2.0;
    let tbl_y0 = y_grid[0] - 2.0;
    let tbl_y1 = y_grid[row_cnt] + 2.0;

    // Detect merged horizontal spans where an internal vertical grid line is absent across a cell
    let has_v_wall = |col_edge: usize, r: usize| -> bool {
        let gx = x_grid[col_edge];
        let cy0 = y_grid[r];
        let cy1 = y_grid[r + 1];
        let ch = (cy1 - cy0).max(1.0);
        v_lines.iter().any(|&(vx, vy0, vy1)| {
            (vx - gx).abs() <= 4.0 && (vy1.min(cy1) - vy0.max(cy0)) >= ch * 0.55
        })
    };

    let mut merged_cells: Vec<DocMergedCellRange> = Vec::new();
    for r in 0..row_cnt {
        let mut c = 0usize;
        while c < col_cnt {
            let mut span = 1usize;
            while c + span < col_cnt && !has_v_wall(c + span, r) {
                span += 1;
            }
            if span > 1 {
                merged_cells.push(DocMergedCellRange {
                    start_row: r,
                    start_col: c,
                    row_span: 1,
                    col_span: span,
                });
            }
            c += span;
        }
    }

    let mut cell_runs: Vec<Vec<usize>> = vec![Vec::new(); row_cnt * col_cnt];
    let mut matched_run_indices = Vec::new();

    for (r_idx, run) in runs.iter().enumerate() {
        if consumed_runs[r_idx] {
            continue;
        }
        let cx = run.x_pt + run.width_pt * 0.35;
        let cy = run.y_top_pt + run.height_pt * 0.5;
        if cx < tbl_x0 || cx > tbl_x1 || cy < tbl_y0 || cy > tbl_y1 {
            continue;
        }
        let row_opt = (0..row_cnt).find(|&r| cy >= y_grid[r] - 2.0 && cy <= y_grid[r + 1] + 2.0);
        let col_opt = (0..col_cnt).find(|&c| cx >= x_grid[c] - 2.0 && cx <= x_grid[c + 1] + 2.0);
        if let (Some(r), Some(mut c)) = (row_opt, col_opt) {
            if let Some(mc) = merged_cells
                .iter()
                .find(|m| m.start_row == r && c >= m.start_col && c < m.start_col + m.col_span)
            {
                c = mc.start_col;
            }
            cell_runs[r * col_cnt + c].push(r_idx);
            matched_run_indices.push(r_idx);
        }
    }

    if matched_run_indices.len() < 2 {
        return Vec::new();
    }
    for idx in matched_run_indices {
        consumed_runs[idx] = true;
    }

    let mut rows = vec![vec![String::new(); col_cnt]; row_cnt];
    for (r, row_slot) in rows.iter_mut().enumerate() {
        for (c, cell_slot) in row_slot.iter_mut().enumerate() {
            let mut idxs = std::mem::take(&mut cell_runs[r * col_cnt + c]);
            idxs.sort_by(|&a, &b| {
                runs[a]
                    .y_top_pt
                    .total_cmp(&runs[b].y_top_pt)
                    .then_with(|| runs[a].x_pt.total_cmp(&runs[b].x_pt))
            });
            let mut txt = String::new();
            let mut prev_y: Option<f32> = None;
            for idx in idxs {
                let rn = &runs[idx];
                if let Some(py) = prev_y {
                    if (rn.y_top_pt - py).abs() > rn.height_pt * 0.65 {
                        txt.push('\n');
                    } else if !txt.ends_with(' ') {
                        txt.push(' ');
                    }
                }
                txt.push_str(rn.text.trim());
                prev_y = Some(rn.y_top_pt);
            }
            *cell_slot = txt.trim().to_string();
        }
    }

    vec![DocRecognizedTable {
        rows,
        column_count: col_cnt,
        merged_cells,
    }]
}

/// Parses native electronic PDF page content streams (`BT..ET`, `Tf` font pt size, `Tm`/`Td`/`TD`
/// X/Y coordinates & indentation, `rg`/`k` RGB/CMYK colors, `re`/`m`/`l`/`S` vector table ruling
/// grids, `/ToUnicode` CMap glyphs, and `/Annots` `/URI` clickable hyperlinks).
pub fn extract_native_pdf_rich_pages(pdf_bytes: &[u8]) -> Result<Vec<NativePdfRichPage>, String> {
    let mut doc = parse_pdf_doc(pdf_bytes)?;
    if doc.encrypt_num.is_some()
        || find_dict_key_value_pos(&doc.trailer_raw, b"/Encrypt").is_some()
    {
        return Err("加密 PDF 请先输入密码解锁后再提取矢量版式".to_string());
    }
    expand_pdf_object_streams(&mut doc);

    let ordered_pages = extract_pages_for_doc(&doc);
    let mut rich_pages = Vec::with_capacity(ordered_pages.len());

    for (page_index, (page_id, inh_mb, inh_res)) in ordered_pages.iter().enumerate().take(MAX_DOC_EXPORT_PAGES) {
        let Some(page_obj) = doc.objects.get(page_id) else {
            continue;
        };
        let mb = parse_page_mediabox(&doc, *page_id, inh_mb.as_deref());
        let page_w = (mb[2] - mb[0]).abs().max(72.0);
        let page_h = (mb[3] - mb[1]).abs().max(72.0);

        let font_cmaps = build_page_font_cmaps(&doc, &page_obj.dict_bytes, inh_res.as_deref());
        let hyperlinks = extract_page_link_annotations(&doc, &page_obj.dict_bytes);

        // Collect single or array `/Contents` streams
        let mut content_ids = Vec::new();
        if let Some(single_id) = find_dict_ref(&page_obj.dict_bytes, b"/Contents") {
            content_ids.push(single_id);
        } else {
            content_ids.extend(find_dict_array_refs(&page_obj.dict_bytes, b"/Contents"));
        }

        let mut combined_stream = Vec::new();
        for cid in content_ids {
            if let Some(c_obj) = doc.objects.get(&cid) {
                if let Some(ref raw_s) = c_obj.stream_bytes {
                    let dec = decode_pdf_stream_bytes(&c_obj.dict_bytes, raw_s, 8 * 1024 * 1024);
                    if !combined_stream.is_empty() {
                        combined_stream.push(b'\n');
                    }
                    combined_stream.extend_from_slice(&dec);
                }
            }
        }

        let tokens = tokenize_pdf_content_stream(&combined_stream);
        let mut gs = PdfGraphicsState::default();
        let mut gs_stack: Vec<PdfGraphicsState> = Vec::new();
        let mut operands: Vec<StreamTok> = Vec::new();

        let mut tm = PdfMat::default();
        let mut tlm = PdfMat::default();
        let mut cur_path: Vec<(f32, f32)> = Vec::new();
        let mut pending_segs: Vec<VectorSegment> = Vec::new();
        let mut committed_segs: Vec<VectorSegment> = Vec::new();
        let mut runs: Vec<NativePdfStyledRun> = Vec::new();

        let pop_nums = |ops: &[StreamTok], n: usize| -> Option<Vec<f32>> {
            if ops.len() < n {
                return None;
            }
            let mut v = Vec::with_capacity(n);
            for tok in &ops[ops.len() - n..] {
                if let StreamTok::Num(f) = tok {
                    v.push(*f);
                } else {
                    return None;
                }
            }
            Some(v)
        };

        let emit_run = |raw_bytes: &[u8],
                        gs: &PdfGraphicsState,
                        tm: &mut PdfMat,
                        font_cmaps: &HashMap<String, FontCMapInfo>,
                        hyperlinks: &[NativePdfHyperlink],
                        runs: &mut Vec<NativePdfStyledRun>| {
            let font_info = font_cmaps.get(&gs.font_key);
            let decoded = decode_glyph_bytes_with_font(raw_bytes, font_info);
            if decoded.trim().is_empty() {
                return;
            }
            let total_mat = tm.mul(gs.ctm);
            let (px, py_bottom) = total_mat.transform_pt(0.0, 0.0);
            let eff_pt = (gs.font_size.abs() * total_mat.y_scale()).clamp(6.0, 72.0);
            let est_w = decoded
                .chars()
                .map(|c| if c.is_ascii() { eff_pt * 0.52 } else { eff_pt * 1.0 })
                .sum::<f32>()
                .max(eff_pt * 0.5);

            let x_rel = (px - mb[0]).clamp(0.0, page_w);
            let y_top = (mb[3] - py_bottom - eff_pt * 0.85).clamp(0.0, page_h);
            let mid_x = px + est_w * 0.4;
            let mid_y = py_bottom + eff_pt * 0.35;
            let matched_uri = hyperlinks
                .iter()
                .find(|hl| {
                    mid_x >= hl.rect_pt[0] - 4.0
                        && mid_x <= hl.rect_pt[2] + 4.0
                        && mid_y >= hl.rect_pt[1] - 4.0
                        && mid_y <= hl.rect_pt[3] + 4.0
                })
                .map(|hl| hl.uri.clone());

            let bold = font_info.is_some_and(|f| f.is_bold) || eff_pt >= 15.5;
            runs.push(NativePdfStyledRun {
                text: decoded,
                x_pt: x_rel,
                y_top_pt: y_top,
                width_pt: est_w,
                height_pt: eff_pt * 1.18,
                font_size_pt: (eff_pt * 10.0).round() / 10.0,
                color_hex: rgb_to_hex_upper(gs.fill_rgb),
                bold,
                uri: matched_uri,
            });

            // Advance text matrix X horizontally so consecutive Tj/TJ tokens align naturally
            let scale_x = tm.0[0].abs().max(1.0);
            tm.0[4] += est_w / scale_x;
        };

        for tok in tokens {
            let StreamTok::Op(op) = tok else {
                operands.push(tok);
                continue;
            };

            match op.as_str() {
                "q" => gs_stack.push(gs.clone()),
                "Q" => {
                    if let Some(prev) = gs_stack.pop() {
                        gs = prev;
                    }
                }
                "cm" => {
                    if let Some(v) = pop_nums(&operands, 6) {
                        let m = PdfMat([v[0], v[1], v[2], v[3], v[4], v[5]]);
                        gs.ctm = m.mul(gs.ctm);
                    }
                }
                "rg" => {
                    if let Some(v) = pop_nums(&operands, 3) {
                        gs.fill_rgb = [
                            clamp_u8(v[0].clamp(0.0, 1.0) * 255.0),
                            clamp_u8(v[1].clamp(0.0, 1.0) * 255.0),
                            clamp_u8(v[2].clamp(0.0, 1.0) * 255.0),
                        ];
                    }
                }
                "g" => {
                    if let Some(v) = pop_nums(&operands, 1) {
                        let lum = clamp_u8(v[0].clamp(0.0, 1.0) * 255.0);
                        gs.fill_rgb = [lum, lum, lum];
                    }
                }
                "k" => {
                    if let Some(v) = pop_nums(&operands, 4) {
                        gs.fill_rgb = cmyk_to_rgb(v[0], v[1], v[2], v[3]);
                    }
                }
                "BT" => {
                    tm = PdfMat::default();
                    tlm = PdfMat::default();
                }
                "Tf" => {
                    if operands.len() >= 2 {
                        if let StreamTok::Num(sz) = operands[operands.len() - 1] {
                            gs.font_size = sz;
                        }
                        if let StreamTok::Name(ref fk) = operands[operands.len() - 2] {
                            gs.font_key = fk.clone();
                        }
                    }
                }
                "TL" => {
                    if let Some(v) = pop_nums(&operands, 1) {
                        gs.leading = v[0];
                    }
                }
                "Tm" => {
                    if let Some(v) = pop_nums(&operands, 6) {
                        tm = PdfMat([v[0], v[1], v[2], v[3], v[4], v[5]]);
                        tlm = tm;
                    }
                }
                "Td" | "TD" => {
                    if let Some(v) = pop_nums(&operands, 2) {
                        if op == "TD" {
                            gs.leading = -v[1];
                        }
                        tlm = PdfMat([1.0, 0.0, 0.0, 1.0, v[0], v[1]]).mul(tlm);
                        tm = tlm;
                    }
                }
                "T*" => {
                    tlm = PdfMat([1.0, 0.0, 0.0, 1.0, 0.0, -gs.leading]).mul(tlm);
                    tm = tlm;
                }
                "Tj" | "'" | "\"" => {
                    if op == "'" || op == "\"" {
                        tlm = PdfMat([1.0, 0.0, 0.0, 1.0, 0.0, -gs.leading]).mul(tlm);
                        tm = tlm;
                    }
                    if let Some(StreamTok::Str(ref raw)) = operands.last() {
                        emit_run(raw, &gs, &mut tm, &font_cmaps, &hyperlinks, &mut runs);
                    }
                }
                "TJ" => {
                    if let Some(StreamTok::Arr(ref items)) = operands.last() {
                        for item in items {
                            match item {
                                StreamTok::Str(raw) => {
                                    emit_run(raw, &gs, &mut tm, &font_cmaps, &hyperlinks, &mut runs);
                                }
                                StreamTok::Num(kern) => {
                                    // Large negative PDF kerning (> 180 thousandths of em) represents a word space
                                    let shift = (-*kern / 1000.0) * gs.font_size.abs();
                                    tm.0[4] += shift;
                                    if *kern <= -180.0 {
                                        if let Some(last_r) = runs.last_mut() {
                                            if !last_r.text.ends_with(' ') {
                                                last_r.text.push(' ');
                                            }
                                        }
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }
                "m" => {
                    if let Some(v) = pop_nums(&operands, 2) {
                        let (wx, wy) = gs.ctm.transform_pt(v[0], v[1]);
                        cur_path.clear();
                        cur_path.push((wx - mb[0], mb[3] - wy));
                    }
                }
                "l" => {
                    if let Some(v) = pop_nums(&operands, 2) {
                        let (wx, wy) = gs.ctm.transform_pt(v[0], v[1]);
                        let pt = (wx - mb[0], mb[3] - wy);
                        if let Some(&prev) = cur_path.last() {
                            pending_segs.push(VectorSegment {
                                x0: prev.0,
                                y0: prev.1,
                                x1: pt.0,
                                y1: pt.1,
                            });
                        }
                        cur_path.push(pt);
                    }
                }
                "h" => {
                    if cur_path.len() >= 2 {
                        let first = cur_path[0];
                        let last = cur_path[cur_path.len() - 1];
                        pending_segs.push(VectorSegment {
                            x0: last.0,
                            y0: last.1,
                            x1: first.0,
                            y1: first.1,
                        });
                    }
                }
                "re" => {
                    if let Some(v) = pop_nums(&operands, 4) {
                        let (x0, y0_b) = gs.ctm.transform_pt(v[0], v[1]);
                        let (x1, y1_b) = gs.ctm.transform_pt(v[0] + v[2], v[1] + v[3]);
                        let lx0 = x0 - mb[0];
                        let lx1 = x1 - mb[0];
                        let ty0 = mb[3] - y0_b;
                        let ty1 = mb[3] - y1_b;
                        let rw = (lx1 - lx0).abs();
                        let rh = (ty1 - ty0).abs();
                        // Thin filled bars act as ruling lines; full boxes contribute 4 borders
                        if rh <= 2.4 && rw >= 20.0 {
                            let my = (ty0 + ty1) * 0.5;
                            pending_segs.push(VectorSegment { x0: lx0, y0: my, x1: lx1, y1: my });
                        } else if rw <= 2.4 && rh >= 10.0 {
                            let mx = (lx0 + lx1) * 0.5;
                            pending_segs.push(VectorSegment { x0: mx, y0: ty0, x1: mx, y1: ty1 });
                        } else if rw >= 16.0 && rh >= 8.0 && (rw < page_w * 0.96 || rh < page_h * 0.96) {
                            pending_segs.push(VectorSegment { x0: lx0, y0: ty0, x1: lx1, y1: ty0 });
                            pending_segs.push(VectorSegment { x0: lx0, y0: ty1, x1: lx1, y1: ty1 });
                            pending_segs.push(VectorSegment { x0: lx0, y0: ty0, x1: lx0, y1: ty1 });
                            pending_segs.push(VectorSegment { x0: lx1, y0: ty0, x1: lx1, y1: ty1 });
                        }
                    }
                }
                "S" | "s" | "f" | "F" | "f*" | "B" | "B*" | "b" | "b*" => {
                    committed_segs.append(&mut pending_segs);
                    cur_path.clear();
                }
                "n" => {
                    pending_segs.clear();
                    cur_path.clear();
                }
                _ => {}
            }
            operands.clear();
        }

        let mut consumed = vec![false; runs.len()];
        let vector_tables =
            reconstruct_vector_grid_tables(&committed_segs, &runs, &mut consumed);
        let vector_charts = cluster_and_rasterize_vector_charts(
            page_index,
            &committed_segs,
            &vector_tables,
            page_w,
            page_h,
        );

        // Group non-table runs into styled lines & paragraphs preserving indentation & run styles
        let mut free_runs: Vec<NativePdfStyledRun> = runs
            .iter()
            .enumerate()
            .filter(|&(idx, _)| !consumed[idx])
            .map(|(_, r)| r.clone())
            .collect();
        free_runs.sort_by(|a, b| {
            a.y_top_pt
                .total_cmp(&b.y_top_pt)
                .then_with(|| a.x_pt.total_cmp(&b.x_pt))
        });

        let base_margin_x = free_runs
            .iter()
            .map(|r| r.x_pt)
            .fold(page_w, f32::min)
            .min(72.0);

        let mut paragraphs: Vec<NativePdfStyledParagraph> = Vec::new();
        for run in free_runs {
            if let Some(last_p) = paragraphs.last_mut() {
                if let Some(last_r) = last_p.runs.last_mut() {
                    let same_line =
                        (run.y_top_pt - last_r.y_top_pt).abs() <= last_r.font_size_pt.max(run.font_size_pt) * 0.55;
                    if same_line {
                        let gap = run.x_pt - (last_r.x_pt + last_r.width_pt);
                        if gap > run.font_size_pt * 0.35 && !last_r.text.ends_with(' ') {
                            last_r.text.push(' ');
                        }
                        if last_r.color_hex == run.color_hex
                            && (last_r.font_size_pt - run.font_size_pt).abs() <= 0.6
                            && last_r.bold == run.bold
                            && last_r.uri == run.uri
                        {
                            last_r.text.push_str(&run.text);
                            last_r.width_pt =
                                (run.x_pt + run.width_pt - last_r.x_pt).max(last_r.width_pt);
                        } else {
                            last_p.runs.push(run);
                        }
                        continue;
                    }
                }
            }

            let indent_pt = (run.x_pt - base_margin_x).max(0.0);
            let indent_left_twips = ((indent_pt * 20.0).round() as i32).clamp(0, 7200);
            let heading_level = if run.font_size_pt >= 18.0 {
                1
            } else if run.font_size_pt >= 14.5 && run.bold {
                2
            } else {
                0
            };
            paragraphs.push(NativePdfStyledParagraph {
                indent_left_twips,
                heading_level,
                y_top_pt: run.y_top_pt,
                runs: vec![run],
            });
        }

        let glyph_chars: usize = runs.iter().map(|r| r.text.trim().chars().count()).sum();
        rich_pages.push(NativePdfRichPage {
            page_index,
            width_pt: page_w,
            height_pt: page_h,
            has_native_glyphs: glyph_chars >= 4,
            runs,
            paragraphs,
            vector_tables,
            hyperlinks,
            vector_charts,
        });
    }

    Ok(rich_pages)
}

/// Clusters dense non-table `VectorSegment` islands (charts, axes, diagrams, flowcharts)
/// and rasterizes each cluster onto a crisp white RGBA canvas encoded as JPEG for Word/PPT export.
fn cluster_and_rasterize_vector_charts(
    page_index: usize,
    segments: &[VectorSegment],
    tables: &[DocRecognizedTable],
    page_w: f32,
    page_h: f32,
) -> Vec<NativePdfVectorChart> {
    if segments.len() < 5 {
        return Vec::new();
    }
    // Filter out tiny hairlines or full-page frames, and if a table dominates pure orthogonal lines skip purely table-grid lines
    let has_table = !tables.is_empty();
    let cand_segs: Vec<&VectorSegment> = segments
        .iter()
        .filter(|s| {
            let dx = (s.x1 - s.x0).abs();
            let dy = (s.y1 - s.y0).abs();
            let len = dx.hypot(dy);
            if len < 3.0 || len > page_w.max(page_h) * 0.94 {
                return false;
            }
            // If tables exist on the page, keep diagonal/sloped/short chart strokes & bar rectangles
            if has_table && ((dy <= 1.5 && dx > 120.0) || (dx <= 1.5 && dy > 100.0)) {
                return false;
            }
            true
        })
        .collect();
    if cand_segs.len() < 5 {
        return Vec::new();
    }

    let n = cand_segs.len().min(600);
    let mut visited = vec![false; n];
    let mut charts = Vec::new();
    let prox = 20.0f32;

    for start in 0..n {
        if visited[start] {
            continue;
        }
        visited[start] = true;
        let mut queue = vec![start];
        let mut head = 0usize;
        let mut min_x = cand_segs[start].x0.min(cand_segs[start].x1);
        let mut max_x = cand_segs[start].x0.max(cand_segs[start].x1);
        let mut min_y = cand_segs[start].y0.min(cand_segs[start].y1);
        let mut max_y = cand_segs[start].y0.max(cand_segs[start].y1);

        while head < queue.len() {
            let cur = queue[head];
            head += 1;
            let cs = cand_segs[cur];
            let cx0 = cs.x0.min(cs.x1) - prox;
            let cx1 = cs.x0.max(cs.x1) + prox;
            let cy0 = cs.y0.min(cs.y1) - prox;
            let cy1 = cs.y0.max(cs.y1) + prox;

            for (j, other) in cand_segs.iter().take(n).enumerate() {
                if visited[j] {
                    continue;
                }
                let ox0 = other.x0.min(other.x1);
                let ox1 = other.x0.max(other.x1);
                let oy0 = other.y0.min(other.y1);
                let oy1 = other.y0.max(other.y1);
                if ox1 >= cx0 && ox0 <= cx1 && oy1 >= cy0 && oy0 <= cy1 {
                    visited[j] = true;
                    queue.push(j);
                    min_x = min_x.min(ox0);
                    max_x = max_x.max(ox1);
                    min_y = min_y.min(oy0);
                    max_y = max_y.max(oy1);
                }
            }
        }

        let bw = max_x - min_x;
        let bh = max_y - min_y;
        let has_non_axis = queue.iter().any(|&idx| {
            let s = cand_segs[idx];
            (s.x1 - s.x0).abs() > 2.0 && (s.y1 - s.y0).abs() > 2.0
        });
        if queue.len() >= 5
            && (has_non_axis || queue.len() >= 8)
            && bw >= 36.0
            && bh >= 28.0
            && bw <= page_w * 0.92
            && bh <= page_h * 0.86
            && charts.len() < 4
        {
            let pad = 10.0f32;
            let scale = 2.0f32;
            let px_w = (((bw + pad * 2.0) * scale).ceil() as u32).clamp(96, 1200);
            let px_h = (((bh + pad * 2.0) * scale).ceil() as u32).clamp(72, 1000);
            let sx = (px_w as f32 - pad * 2.0 * scale) / bw.max(1.0);
            let sy = (px_h as f32 - pad * 2.0 * scale) / bh.max(1.0);
            let mut rgba = vec![255u8; (px_w as usize) * (px_h as usize) * 4];
            let ink = [24.0f32, 68.0f32, 152.0f32];
            for &idx in &queue {
                let s = cand_segs[idx];
                let x0 = (s.x0 - min_x) * sx + pad * scale;
                let y0 = (s.y0 - min_y) * sy + pad * scale;
                let x1 = (s.x1 - min_x) * sx + pad * scale;
                let y1 = (s.y1 - min_y) * sy + pad * scale;
                draw_antialiased_segment_rgba(
                    &mut rgba,
                    px_w as usize,
                    px_h as usize,
                    x0,
                    y0,
                    x1,
                    y1,
                    1.35,
                    ink,
                    0.95,
                );
            }
            if let Ok(jpeg_bytes) = encode_rgba_to_jpeg(&rgba, px_w, px_h, 90) {
                charts.push(NativePdfVectorChart {
                    page_index,
                    x_pt: min_x.clamp(0.0, page_w),
                    y_top_pt: min_y.clamp(0.0, page_h),
                    width_pt: bw,
                    height_pt: bh,
                    segment_count: queue.len(),
                    px_w,
                    px_h,
                    jpeg_bytes,
                });
            }
        }
    }

    charts
}

fn render_docx_vector_table_xml(tbl: &DocRecognizedTable) -> String {
    if tbl.rows.is_empty() {
        return String::new();
    }
    let cols = tbl.column_count.max(1);
    let col_w = (9000 / cols).max(600);
    let mut xml = String::with_capacity(2048);
    xml.push_str("    <w:tbl><w:tblPr><w:tblW w:w=\"9000\" w:type=\"dxa\"/><w:tblBorders>\
<w:top w:val=\"single\" w:sz=\"6\" w:space=\"0\" w:color=\"CBD5E1\"/>\
<w:left w:val=\"single\" w:sz=\"6\" w:space=\"0\" w:color=\"CBD5E1\"/>\
<w:bottom w:val=\"single\" w:sz=\"6\" w:space=\"0\" w:color=\"CBD5E1\"/>\
<w:right w:val=\"single\" w:sz=\"6\" w:space=\"0\" w:color=\"CBD5E1\"/>\
<w:insideH w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"E2E8F0\"/>\
<w:insideV w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"E2E8F0\"/>\
</w:tblBorders></w:tblPr><w:tblGrid>");
    for _ in 0..cols {
        let _ = write!(xml, "<w:gridCol w:w=\"{col_w}\"/>");
    }
    xml.push_str("</w:tblGrid>");

    for (r_idx, row) in tbl.rows.iter().enumerate() {
        xml.push_str("<w:tr>");
        let mut c = 0usize;
        while c < cols {
            let span = tbl
                .merged_cells
                .iter()
                .find(|m| m.start_row == r_idx && m.start_col == c)
                .map(|m| m.col_span.max(1))
                .unwrap_or(1)
                .min(cols - c);
            let cell_w = col_w * span;
            let cell_txt = row.get(c).map(String::as_str).unwrap_or("");
            let _ = write!(xml, "<w:tc><w:tcPr><w:tcW w:w=\"{cell_w}\" w:type=\"dxa\"/>");
            if span > 1 {
                let _ = write!(xml, "<w:gridSpan w:val=\"{span}\"/>");
            }
            if r_idx == 0 {
                xml.push_str("<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"F1F5F9\"/>");
            }
            xml.push_str("</w:tcPr><w:p><w:r>");
            if r_idx == 0 {
                xml.push_str("<w:rPr><w:b/><w:sz w:val=\"20\"/><w:szCs w:val=\"20\"/></w:rPr>");
            } else {
                xml.push_str("<w:rPr><w:sz w:val=\"20\"/><w:szCs w:val=\"20\"/></w:rPr>");
            }
            let _ = write!(xml, "<w:t xml:space=\"preserve\">{}</w:t></w:r></w:p></w:tc>", escape_xml(cell_txt));
            c += span;
        }
        xml.push_str("</w:tr>");
    }
    xml.push_str("</w:tbl>\n");
    xml
}

/// Builds a high-fidelity `.docx` Word document from extracted `NativePdfRichPage`s, preserving
/// exact font sizes (`<w:sz>`), RGB colors (`<w:color>`), left indentation (`<w:ind>`),
/// vector-grid tables (`<w:tbl>` with `<w:gridSpan>`), clickable external `<w:hyperlink>`s,
/// deduplicated running `word/header1.xml` & `word/footer1.xml` (with dynamic `PAGE` fields),
/// cross-page sentence joining, and wrapped `<wp:anchor>` vector charts / inline figures!
pub fn build_styled_docx_from_native_pdf(
    title: &str,
    rich_pages: &[NativePdfRichPage],
    fallback_ocr_paragraphs: &HashMap<usize, Vec<String>>,
    fallback_ocr_tables: &HashMap<usize, DocRecognizedTable>,
    page_jpegs: &[(&[u8], u32, u32)],
    include_images: bool,
) -> Result<Vec<u8>, String> {
    if rich_pages.is_empty() && page_jpegs.is_empty() {
        return Err("没有可导出的 PDF 页面内容".to_string());
    }

    let hf_plan = crate::doc_v17_deep::detect_running_headers_footers_and_joins(rich_pages);
    let has_header = hf_plan.header_text.is_some();
    let has_footer = hf_plan.footer_text.is_some() || hf_plan.footer_has_page_num;

    let mut link_url_to_rid: HashMap<String, String> = HashMap::new();
    let mut link_rels_list: Vec<(String, String)> = Vec::new();
    let mut chart_media: Vec<(String, String, &[u8])> = Vec::new();

    let mut register_link = |uri: &str| -> String {
        if let Some(existing) = link_url_to_rid.get(uri) {
            return existing.clone();
        }
        let rid = format!("rIdLink{}", link_rels_list.len() + 1);
        link_url_to_rid.insert(uri.to_string(), rid.clone());
        link_rels_list.push((rid.clone(), uri.to_string()));
        rid
    };

    let mut render_run_xml = |run: &NativePdfStyledRun, force_bold: bool| -> String {
        let half_pts = ((run.font_size_pt * 2.0).round() as i32).clamp(14, 96);
        let color = if run.uri.is_some() && run.color_hex == "0F172A" {
            "004CCD"
        } else {
            run.color_hex.as_str()
        };
        let bold_tag = if run.bold || force_bold { "<w:b/>" } else { "" };
        let u_tag = if run.uri.is_some() {
            "<w:u w:val=\"single\"/>"
        } else {
            ""
        };
        let r_xml = format!(
            "<w:r><w:rPr><w:rFonts w:ascii=\"Calibri\" w:hAnsi=\"Calibri\" w:eastAsia=\"Microsoft YaHei\"/>{bold_tag}{u_tag}<w:color w:val=\"{color}\"/><w:sz w:val=\"{half_pts}\"/><w:szCs w:val=\"{half_pts}\"/></w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r>",
            escape_xml(&run.text)
        );
        if let Some(ref uri) = run.uri {
            let rid = register_link(uri);
            format!("<w:hyperlink r:id=\"{rid}\" w:history=\"1\">{r_xml}</w:hyperlink>")
        } else {
            r_xml
        }
    };

    let mut body_xml = String::with_capacity(8192);
    if !title.trim().is_empty() {
        let _ = writeln!(
            body_xml,
            "    <w:p><w:pPr><w:spacing w:before=\"60\" w:after=\"180\"/></w:pPr><w:r><w:rPr><w:b/><w:color w:val=\"0F172A\"/><w:sz w:val=\"34\"/><w:szCs w:val=\"34\"/></w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>",
            escape_xml(title.trim())
        );
    }

    let total_pages = rich_pages.len().max(page_jpegs.len()).min(MAX_DOC_EXPORT_PAGES);
    let mut open_joined_paragraph = false;

    for p_idx in 0..total_pages {
        let joined_from_prev =
            p_idx > 0 && hf_plan.join_after_page.get(p_idx - 1).copied().unwrap_or(false);
        if p_idx > 0 && !joined_from_prev {
            if open_joined_paragraph {
                body_xml.push_str("</w:p>\n");
                open_joined_paragraph = false;
            }
            body_xml.push_str("    <w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>\n");
        }

        if let Some(rp) = rich_pages.get(p_idx).filter(|p| p.has_native_glyphs) {
            let empty_set = HashSet::new();
            let stripped_set = hf_plan.stripped_para_indices.get(p_idx).unwrap_or(&empty_set);
            let kept_indices: Vec<usize> = (0..rp.paragraphs.len())
                .filter(|idx| !stripped_set.contains(idx))
                .collect();
            let join_to_next = hf_plan.join_after_page.get(p_idx).copied().unwrap_or(false)
                && rp.vector_tables.is_empty()
                && rp.vector_charts.is_empty()
                && !include_images;

            for (pos, &para_idx) in kept_indices.iter().enumerate() {
                let para = &rp.paragraphs[para_idx];
                let is_first_kept = pos == 0;
                let is_last_kept = pos + 1 == kept_indices.len();

                if is_first_kept && joined_from_prev && open_joined_paragraph {
                    // Continue directly inside the previous page's open paragraph
                    let first_text = para.runs.first().map(|r| r.text.as_str()).unwrap_or("");
                    if first_text
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_ascii_alphanumeric())
                    {
                        body_xml.push_str("<w:r><w:t xml:space=\"preserve\"> </w:t></w:r>");
                    }
                    for run in &para.runs {
                        body_xml.push_str(&render_run_xml(run, para.heading_level > 0));
                    }
                    if !(is_last_kept && join_to_next) {
                        body_xml.push_str("</w:p>\n");
                        open_joined_paragraph = false;
                    }
                    continue;
                }

                if open_joined_paragraph {
                    body_xml.push_str("</w:p>\n");
                    open_joined_paragraph = false;
                }

                body_xml.push_str("    <w:p><w:pPr>");
                if para.indent_left_twips > 40 {
                    let _ = write!(body_xml, "<w:ind w:left=\"{}\"/>", para.indent_left_twips);
                }
                let after = if para.heading_level > 0 { 160 } else { 100 };
                let _ = write!(
                    body_xml,
                    "<w:spacing w:after=\"{after}\" w:line=\"300\" w:lineRule=\"auto\"/></w:pPr>"
                );
                for run in &para.runs {
                    body_xml.push_str(&render_run_xml(run, para.heading_level > 0));
                }
                if is_last_kept && join_to_next {
                    open_joined_paragraph = true;
                } else {
                    body_xml.push_str("</w:p>\n");
                }
            }

            if open_joined_paragraph && !join_to_next {
                body_xml.push_str("</w:p>\n");
                open_joined_paragraph = false;
            }

            // Embed rasterized vector chart / diagram islands with floating wrapped `<wp:anchor>` layout
            for chart in &rp.vector_charts {
                if chart.jpeg_bytes.is_empty() {
                    continue;
                }
                let c_num = chart_media.len() + 1;
                let rid = format!("rIdChart{c_num}");
                let fname = format!("chart{c_num}.jpg");
                chart_media.push((rid.clone(), fname.clone(), chart.jpeg_bytes.as_slice()));
                let max_emu_w = 3_400_000.0f64;
                let max_emu_h = 2_600_000.0f64;
                let cw = f64::from(chart.px_w.max(1));
                let ch = f64::from(chart.px_h.max(1));
                let sc = (max_emu_w / cw).min(max_emu_h / ch);
                let cx = ((cw * sc).round() as i64).clamp(600_000, 4_500_000);
                let cy = ((ch * sc).round() as i64).clamp(450_000, 3_600_000);
                let align_right = chart.x_pt > rp.width_pt * 0.42;
                let anchor_xml = crate::doc_v17_deep::render_docx_wrapped_anchor_image_xml(
                    &rid,
                    3000 + c_num,
                    &fname,
                    cx,
                    cy,
                    align_right,
                );
                let _ = writeln!(body_xml, "    <w:p><w:r>{anchor_xml}</w:r></w:p>");
            }

            for tbl in &rp.vector_tables {
                body_xml.push_str(&render_docx_vector_table_xml(tbl));
            }
        } else {
            if open_joined_paragraph {
                body_xml.push_str("</w:p>\n");
                open_joined_paragraph = false;
            }
            if let Some(ocr_paras) = fallback_ocr_paragraphs.get(&p_idx) {
                for para in ocr_paras {
                    let _ = writeln!(
                        body_xml,
                        "    <w:p><w:pPr><w:spacing w:after=\"110\" w:line=\"300\" w:lineRule=\"auto\"/></w:pPr><w:r><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>",
                        escape_xml(para)
                    );
                }
            }
            if let Some(tbl) = fallback_ocr_tables.get(&p_idx) {
                body_xml.push_str(&render_docx_vector_table_xml(tbl));
            }
        }

        if include_images {
            if let Some(&(_, raw_w, raw_h)) = page_jpegs.get(p_idx) {
                let num = p_idx + 1;
                let max_emu_w = 5_733_000.0f64;
                let max_emu_h = 8_229_000.0f64;
                let pw = f64::from(raw_w.max(1));
                let ph = f64::from(raw_h.max(1));
                let sc = (max_emu_w / pw).min(max_emu_h / ph);
                let cx = ((pw * sc).round() as i64).max(914_400);
                let cy = ((ph * sc).round() as i64).max(914_400);
                let _ = writeln!(
                    body_xml,
                    "    <w:p><w:r><w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\">\
<wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:docPr id=\"{num}\" name=\"Page{num}\"/>\
<wp:cNvGraphicFramePr><a:graphicFrameLocks xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" noChangeAspect=\"1\"/></wp:cNvGraphicFramePr>\
<a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\">\
<pic:pic><pic:nvPicPr><pic:cNvPr id=\"{num}\" name=\"image{num}.jpg\"/><pic:cNvPicPr/></pic:nvPicPr>\
<pic:blipFill><a:blip r:embed=\"rIdImg{num}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>\
<pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr>\
</pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"
                );
            }
        }
    }
    if open_joined_paragraph {
        body_xml.push_str("</w:p>\n");
    }

    let mut content_types = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\n\
  <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\n\
  <Default Extension=\"xml\" ContentType=\"application/xml\"/>\n\
  <Default Extension=\"jpg\" ContentType=\"image/jpeg\"/>\n\
  <Default Extension=\"jpeg\" ContentType=\"image/jpeg\"/>\n\
  <Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/>\n\
  <Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/>\n",
    );
    if has_header {
        content_types.push_str(
            "  <Override PartName=\"/word/header1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml\"/>\n",
        );
    }
    if has_footer {
        content_types.push_str(
            "  <Override PartName=\"/word/footer1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml\"/>\n",
        );
    }
    content_types.push_str("</Types>");

    let root_rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n\
  <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/>\n\
</Relationships>";

    let mut doc_rels = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n\
  <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/>\n",
    );
    if has_header {
        doc_rels.push_str(
            "  <Relationship Id=\"rIdHdr1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/header\" Target=\"header1.xml\"/>\n",
        );
    }
    if has_footer {
        doc_rels.push_str(
            "  <Relationship Id=\"rIdFtr1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer\" Target=\"footer1.xml\"/>\n",
        );
    }
    for (rid, fname, _) in &chart_media {
        let _ = writeln!(
            doc_rels,
            "  <Relationship Id=\"{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"media/{fname}\"/>"
        );
    }
    if include_images {
        for idx in 1..=page_jpegs.len().min(total_pages) {
            let _ = writeln!(
                doc_rels,
                "  <Relationship Id=\"rIdImg{idx}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"media/image{idx}.jpg\"/>"
            );
        }
    }
    for (rid, uri) in &link_rels_list {
        let _ = writeln!(
            doc_rels,
            "  <Relationship Id=\"{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink\" Target=\"{}\" TargetMode=\"External\"/>",
            escape_xml(uri)
        );
    }
    doc_rels.push_str("</Relationships>");

    let styles_xml = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<w:styles xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">\n\
  <w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"Calibri\" w:hAnsi=\"Calibri\" w:eastAsia=\"Microsoft YaHei\"/><w:sz w:val=\"22\"/><w:szCs w:val=\"22\"/></w:rPr></w:rPrDefault></w:docDefaults>\n\
  <w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/><w:pPr><w:spacing w:after=\"100\" w:line=\"300\" w:lineRule=\"auto\"/></w:pPr></w:style>\n\
</w:styles>";

    let hdr_ref = if has_header {
        "<w:headerReference w:type=\"default\" r:id=\"rIdHdr1\"/>"
    } else {
        ""
    };
    let ftr_ref = if has_footer {
        "<w:footerReference w:type=\"default\" r:id=\"rIdFtr1\"/>"
    } else {
        ""
    };
    let doc_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" \
xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" \
xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\">\n\
  <w:body>\n{body_xml}\
    <w:sectPr>{hdr_ref}{ftr_ref}<w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1134\" w:right=\"1134\" w:bottom=\"1134\" w:left=\"1134\" w:header=\"708\" w:footer=\"708\" w:gutter=\"0\"/></w:sectPr>\n\
  </w:body>\n\
</w:document>"
    );

    let header_xml = hf_plan
        .header_text
        .as_deref()
        .map(crate::doc_v17_deep::render_word_header_xml);
    let footer_xml = if has_footer {
        Some(crate::doc_v17_deep::render_word_footer_xml(
            hf_plan.footer_text.as_deref(),
            hf_plan.footer_has_page_num,
        ))
    } else {
        None
    };

    let mut entries: Vec<StoredZipEntry<'_>> =
        Vec::with_capacity(7 + page_jpegs.len() + chart_media.len());
    entries.push(StoredZipEntry {
        path: "[Content_Types].xml".to_string(),
        data: content_types.as_bytes(),
    });
    entries.push(StoredZipEntry {
        path: "_rels/.rels".to_string(),
        data: root_rels.as_bytes(),
    });
    entries.push(StoredZipEntry {
        path: "word/_rels/document.xml.rels".to_string(),
        data: doc_rels.as_bytes(),
    });
    entries.push(StoredZipEntry {
        path: "word/styles.xml".to_string(),
        data: styles_xml.as_bytes(),
    });
    entries.push(StoredZipEntry {
        path: "word/document.xml".to_string(),
        data: doc_xml.as_bytes(),
    });
    if let Some(ref hxml) = header_xml {
        entries.push(StoredZipEntry {
            path: "word/header1.xml".to_string(),
            data: hxml.as_bytes(),
        });
    }
    if let Some(ref fxml) = footer_xml {
        entries.push(StoredZipEntry {
            path: "word/footer1.xml".to_string(),
            data: fxml.as_bytes(),
        });
    }
    for (_, fname, bytes) in &chart_media {
        entries.push(StoredZipEntry {
            path: format!("word/media/{fname}"),
            data: bytes,
        });
    }
    if include_images {
        for (idx, &(jpg, _, _)) in page_jpegs.iter().take(total_pages).enumerate() {
            entries.push(StoredZipEntry {
                path: format!("word/media/image{}.jpg", idx + 1),
                data: jpg,
            });
        }
    }
    build_stored_zip(&entries)
}

/// Builds an `.xlsx` workbook directly from native PDF vector-grid tables (or spatial multi-column
/// runs) when native electronic PDF tables/columns are present.
pub fn try_extract_native_pdf_table(rich_pages: &[NativePdfRichPage]) -> Option<DocRecognizedTable> {
    let mut best: Option<DocRecognizedTable> = None;
    for rp in rich_pages {
        for tbl in &rp.vector_tables {
            match best {
                Some(ref mut existing) if existing.column_count == tbl.column_count => {
                    let row_offset = existing.rows.len();
                    existing.rows.extend(tbl.rows.iter().cloned());
                    for mc in &tbl.merged_cells {
                        existing.merged_cells.push(DocMergedCellRange {
                            start_row: mc.start_row + row_offset,
                            start_col: mc.start_col,
                            row_span: mc.row_span,
                            col_span: mc.col_span,
                        });
                    }
                }
                Some(ref mut existing) => {
                    if tbl.rows.len() * tbl.column_count > existing.rows.len() * existing.column_count
                    {
                        *existing = tbl.clone();
                    }
                }
                None => best = Some(tbl.clone()),
            }
        }
    }
    if best.is_some() {
        return best;
    }

    // Fallback: spatial X-column clustering on native styled runs across pages
    let mut all_boxes: Vec<DocOcrLineBox> = Vec::new();
    for (p_idx, rp) in rich_pages.iter().enumerate() {
        if !rp.has_native_glyphs {
            continue;
        }
        let pw = rp.width_pt.max(1.0);
        let ph = rp.height_pt.max(1.0);
        for r in &rp.runs {
            all_boxes.push(DocOcrLineBox {
                text: r.text.clone(),
                left: clamp01_f32(r.x_pt / pw),
                top: (p_idx as f32) + clamp01_f32(r.y_top_pt / ph),
                right: clamp01_f32((r.x_pt + r.width_pt) / pw),
                bottom: (p_idx as f32) + clamp01_f32((r.y_top_pt + r.height_pt) / ph),
            });
        }
    }
    super::reconstruct_table_from_boxes(&all_boxes)
}

pub fn build_styled_xlsx_from_native_pdf(
    sheet_name: &str,
    rich_pages: &[NativePdfRichPage],
) -> Option<Result<Vec<u8>, String>> {
    try_extract_native_pdf_table(rich_pages).map(|tbl| build_xlsx_from_table(sheet_name, &tbl))
}

/// Builds a high-fidelity `.pptx` presentation from native PDF styled runs (with exact font pt
/// sizes, RGB text colors, bold styles, and clickable `<a:hlinkClick>` hyperlinks), falling back
/// per-slide to `fallback_ocr_boxes` on scanned image pages.
pub fn build_styled_pptx_from_native_pdf(
    title: &str,
    rich_pages: &[NativePdfRichPage],
    page_jpegs: &[(&[u8], u32, u32)],
    fallback_ocr_boxes: &[Vec<DocOcrLineBox>],
    mode: PptxLayoutMode,
) -> Result<Vec<u8>, String> {
    let slide_count = page_jpegs.len().max(rich_pages.len()).min(MAX_DOC_EXPORT_PAGES);
    if slide_count == 0 {
        return Err("导出演示文稿需要至少 1 页内容".to_string());
    }
    let embed_images = mode != PptxLayoutMode::EditableTextOnly && !page_jpegs.is_empty();
    let safe_title = escape_xml(if title.trim().is_empty() {
        "演示文稿"
    } else {
        title.trim()
    });

    let mut content_types = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\n\
  <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\n\
  <Default Extension=\"xml\" ContentType=\"application/xml\"/>\n",
    );
    let hf_plan = crate::doc_v17_deep::detect_running_headers_footers_and_joins(rich_pages);
    let any_vector_charts = rich_pages.iter().any(|rp| !rp.vector_charts.is_empty());
    if embed_images || any_vector_charts {
        content_types.push_str(
            "  <Default Extension=\"jpg\" ContentType=\"image/jpeg\"/>\n\
  <Default Extension=\"jpeg\" ContentType=\"image/jpeg\"/>\n",
        );
    }
    content_types.push_str(
        "  <Override PartName=\"/ppt/presentation.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml\"/>\n\
  <Override PartName=\"/ppt/slideMasters/slideMaster1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml\"/>\n\
  <Override PartName=\"/ppt/slideLayouts/slideLayout1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml\"/>\n\
  <Override PartName=\"/ppt/theme/theme1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.theme+xml\"/>\n\
  <Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/>\n\
  <Override PartName=\"/docProps/app.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.extended-properties+xml\"/>\n",
    );
    for idx in 1..=slide_count {
        let _ = writeln!(
            content_types,
            "  <Override PartName=\"/ppt/slides/slide{idx}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slide+xml\"/>"
        );
    }
    content_types.push_str("</Types>");

    let root_rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n\
  <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"ppt/presentation.xml\"/>\n\
  <Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/>\n\
  <Relationship Id=\"rId3\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties\" Target=\"docProps/app.xml\"/>\n\
</Relationships>";

    let core_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\n\
  <dc:title>{safe_title}</dc:title>\n\
  <dc:creator>PinShot</dc:creator>\n\
</cp:coreProperties>"
    );

    let app_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\">\n\
  <Application>PinShot</Application>\n\
  <Slides>{slide_count}</Slides>\n\
</Properties>"
    );

    let mut pres_xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<p:presentation xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\">\n\
  <p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rIdMaster1\"/></p:sldMasterIdLst>\n\
  <p:sldIdLst>\n",
    );
    let mut pres_rels = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n\
  <Relationship Id=\"rIdMaster1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster\" Target=\"slideMasters/slideMaster1.xml\"/>\n",
    );
    for idx in 1..=slide_count {
        let sld_id = 255 + idx;
        let _ = writeln!(pres_xml, "    <p:sldId id=\"{sld_id}\" r:id=\"rIdSlide{idx}\"/>");
        let _ = writeln!(
            pres_rels,
            "  <Relationship Id=\"rIdSlide{idx}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slides/slide{idx}.xml\"/>"
        );
    }
    let _ = writeln!(
        pres_xml,
        "  </p:sldIdLst>\n  <p:sldSz cx=\"{PPTX_SLIDE_CX_EMU}\" cy=\"{PPTX_SLIDE_CY_EMU}\"/>\n  <p:notesSz cx=\"{PPTX_SLIDE_CY_EMU}\" cy=\"9144000\"/>\n</p:presentation>"
    );
    pres_rels.push_str("</Relationships>");

    let margin_emu = 180_000.0;
    let avail_w = (PPTX_SLIDE_CX_EMU as f64) - margin_emu * 2.0;
    let avail_h = (PPTX_SLIDE_CY_EMU as f64) - margin_emu * 2.0;

    let mut slide_xmls = Vec::with_capacity(slide_count);
    let mut slide_rels_xmls = Vec::with_capacity(slide_count);
    let mut chart_zip_media: Vec<(String, &[u8])> = Vec::new();

    for idx in 0..slide_count {
        let num = idx + 1;
        let (pw, ph) = rich_pages
            .get(idx)
            .map(|rp| (f64::from(rp.width_pt.max(1.0)), f64::from(rp.height_pt.max(1.0))))
            .or_else(|| {
                page_jpegs
                    .get(idx)
                    .map(|&(_, w, h)| (f64::from(w.max(1)), f64::from(h.max(1))))
            })
            .unwrap_or((A4_PT_W, A4_PT_H));
        let scale = (avail_w / pw).min(avail_h / ph);
        let cx = ((pw * scale).round() as i64).clamp(914_400, PPTX_SLIDE_CX_EMU);
        let cy = ((ph * scale).round() as i64).clamp(914_400, PPTX_SLIDE_CY_EMU);
        let off_x = (PPTX_SLIDE_CX_EMU - cx) / 2;
        let off_y = (PPTX_SLIDE_CY_EMU - cy) / 2;

        let mut sp_tree = String::with_capacity(2048);
        let mut hlinks: Vec<(String, String)> = Vec::new();
        let mut slide_chart_rels: Vec<(String, String)> = Vec::new();
        let mut shape_id = 3usize;

        if embed_images && idx < page_jpegs.len() {
            let _ = writeln!(
                sp_tree,
                "      <p:pic><p:nvPicPr><p:cNvPr id=\"2\" name=\"SlideImage{num}\"/><p:cNvPicPr><a:picLocks noChangeAspect=\"1\"/></p:cNvPicPr><p:nvPr/></p:nvPicPr>\
<p:blipFill><a:blip r:embed=\"rIdImg1\"/><a:stretch><a:fillRect/></a:stretch></p:blipFill>\
<p:spPr><a:xfrm><a:off x=\"{off_x}\" y=\"{off_y}\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr></p:pic>"
            );
        }

        // Preserve rasterized vector chart / diagram clusters as positioned shapes on slide
        if let Some(rp) = rich_pages.get(idx) {
            for chart in &rp.vector_charts {
                if chart.jpeg_bytes.is_empty() {
                    continue;
                }
                let c_idx = chart_zip_media.len() + 1;
                let fname = format!("chart_{c_idx}.jpg");
                let rid = format!("rIdChart{c_idx}");
                chart_zip_media.push((format!("ppt/media/{fname}"), chart.jpeg_bytes.as_slice()));
                slide_chart_rels.push((rid.clone(), format!("../media/{fname}")));

                let nl = (f64::from(chart.x_pt) / pw).clamp(0.0, 0.92);
                let nt = (f64::from(chart.y_top_pt) / ph).clamp(0.0, 0.92);
                let nw = (f64::from(chart.width_pt) / pw).clamp(0.08, 1.0 - nl);
                let nh = (f64::from(chart.height_pt) / ph).clamp(0.08, 1.0 - nt);
                let sx = (off_x + (nl * cx as f64).round() as i64).clamp(0, PPTX_SLIDE_CX_EMU - 240_000);
                let sy = (off_y + (nt * cy as f64).round() as i64).clamp(0, PPTX_SLIDE_CY_EMU - 180_000);
                let sw = ((nw * cx as f64).round() as i64).clamp(360_000, PPTX_SLIDE_CX_EMU - sx);
                let sh = ((nh * cy as f64).round() as i64).clamp(280_000, PPTX_SLIDE_CY_EMU - sy);
                let _ = writeln!(
                    sp_tree,
                    "      <p:pic><p:nvPicPr><p:cNvPr id=\"{shape_id}\" name=\"VectorChart{c_idx}\"/><p:cNvPicPr><a:picLocks noChangeAspect=\"1\"/></p:cNvPicPr><p:nvPr/></p:nvPicPr>\
<p:blipFill><a:blip r:embed=\"{rid}\"/><a:stretch><a:fillRect/></a:stretch></p:blipFill>\
<p:spPr><a:xfrm><a:off x=\"{sx}\" y=\"{sy}\"/><a:ext cx=\"{sw}\" cy=\"{sh}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr></p:pic>"
                );
                shape_id += 1;
            }
        }

        if mode != PptxLayoutMode::ImageOnly {
            let fill_xml = if mode == PptxLayoutMode::EditableOverlay {
                "<a:solidFill><a:srgbClr val=\"FFFFFF\"><a:alpha val=\"88000\"/></a:srgbClr></a:solidFill>"
            } else {
                "<a:noFill/>"
            };
            let empty_runs = HashSet::new();
            let stripped_runs = hf_plan.stripped_run_indices.get(idx).unwrap_or(&empty_runs);

            if let Some(rp) = rich_pages.get(idx).filter(|p| p.has_native_glyphs) {
                for (r_idx, r) in rp.runs.iter().enumerate() {
                    if stripped_runs.contains(&r_idx) {
                        continue;
                    }
                    let txt = r.text.trim();
                    if txt.is_empty() {
                        continue;
                    }
                    let nl = (f64::from(r.x_pt) / pw).clamp(0.0, 0.97);
                    let nt = (f64::from(r.y_top_pt) / ph).clamp(0.0, 0.97);
                    let nw = (f64::from(r.width_pt) / pw).clamp(0.04, 1.0 - nl);
                    let nh = (f64::from(r.height_pt) / ph).clamp(0.02, 1.0 - nt);

                    let sx = (off_x + (nl * cx as f64).round() as i64).clamp(0, PPTX_SLIDE_CX_EMU - 180_000);
                    let sy = (off_y + (nt * cy as f64).round() as i64).clamp(0, PPTX_SLIDE_CY_EMU - 140_000);
                    let sw = ((nw * cx as f64).round() as i64).max(240_000).min(PPTX_SLIDE_CX_EMU - sx);
                    let sh = ((nh * cy as f64).round() as i64).max(180_000).min(PPTX_SLIDE_CY_EMU - sy);

                    let sz = ((r.font_size_pt * 100.0).round() as i64).clamp(800, 5400);
                    let b_attr = if r.bold { " b=\"1\"" } else { "" };
                    let color = if r.uri.is_some() && r.color_hex == "0F172A" {
                        "004CCD"
                    } else {
                        r.color_hex.as_str()
                    };
                    let hlink_tag = if let Some(ref uri) = r.uri {
                        let rid = format!("rIdHlink{}", hlinks.len() + 1);
                        hlinks.push((rid.clone(), uri.clone()));
                        format!("<a:hlinkClick r:id=\"{rid}\"/>")
                    } else {
                        String::new()
                    };

                    let _ = writeln!(
                        sp_tree,
                        "      <p:sp><p:nvSpPr><p:cNvPr id=\"{shape_id}\" name=\"TextBox{shape_id}\"/><p:cNvSpPr txBox=\"1\"/><p:nvPr/></p:nvSpPr>\
<p:spPr><a:xfrm><a:off x=\"{sx}\" y=\"{sy}\"/><a:ext cx=\"{sw}\" cy=\"{sh}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>{fill_xml}<a:ln><a:noFill/></a:ln></p:spPr>\
<p:txBody><a:bodyPr wrap=\"square\" lIns=\"12000\" tIns=\"6000\" rIns=\"12000\" bIns=\"6000\" anchor=\"ctr\"><a:normAutofit/></a:bodyPr><a:lstStyle/>\
<a:p><a:r><a:rPr lang=\"zh-CN\" altLang=\"en-US\" sz=\"{sz}\"{b_attr} dirty=\"0\"><a:solidFill><a:srgbClr val=\"{color}\"/></a:solidFill><a:latin typeface=\"Calibri\"/><a:ea typeface=\"Microsoft YaHei\"/>{hlink_tag}</a:rPr><a:t>{}</a:t></a:r></a:p></p:txBody></p:sp>",
                        escape_xml(txt)
                    );
                    shape_id += 1;
                }
            } else if let Some(boxes) = fallback_ocr_boxes.get(idx) {
                for bx in boxes {
                    let txt = bx.text.trim();
                    if txt.is_empty() {
                        continue;
                    }
                    let nl = f64::from(bx.left).clamp(0.0, 0.97);
                    let nt = f64::from(bx.top).clamp(0.0, 0.97);
                    let nw = f64::from(bx.right - bx.left).clamp(0.03, 1.0 - nl);
                    let nh = f64::from(bx.bottom - bx.top).clamp(0.018, 1.0 - nt);
                    let sx = (off_x + (nl * cx as f64).round() as i64).clamp(0, PPTX_SLIDE_CX_EMU - 180_000);
                    let sy = (off_y + (nt * cy as f64).round() as i64).clamp(0, PPTX_SLIDE_CY_EMU - 140_000);
                    let sw = ((nw * cx as f64).round() as i64).max(220_000).min(PPTX_SLIDE_CX_EMU - sx);
                    let sh = ((nh * cy as f64).round() as i64).max(180_000).min(PPTX_SLIDE_CY_EMU - sy);
                    let sz = (((sh as f64 / 12_700.0) * 0.68).clamp(9.0, 40.0) * 100.0).round() as i64;
                    let _ = writeln!(
                        sp_tree,
                        "      <p:sp><p:nvSpPr><p:cNvPr id=\"{shape_id}\" name=\"TextBox{shape_id}\"/><p:cNvSpPr txBox=\"1\"/><p:nvPr/></p:nvSpPr>\
<p:spPr><a:xfrm><a:off x=\"{sx}\" y=\"{sy}\"/><a:ext cx=\"{sw}\" cy=\"{sh}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>{fill_xml}<a:ln><a:noFill/></a:ln></p:spPr>\
<p:txBody><a:bodyPr wrap=\"square\" anchor=\"ctr\"><a:normAutofit/></a:bodyPr><a:lstStyle/>\
<a:p><a:r><a:rPr lang=\"zh-CN\" altLang=\"en-US\" sz=\"{sz}\" dirty=\"0\"><a:solidFill><a:srgbClr val=\"1E293B\"/></a:solidFill></a:rPr><a:t>{}</a:t></a:r></a:p></p:txBody></p:sp>",
                        escape_xml(txt)
                    );
                    shape_id += 1;
                }
            }
        }

        slide_xmls.push(format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<p:sld xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\">\n\
  <p:cSld><p:spTree>\n\
    <p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>\n\
    <p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr>\n\
{sp_tree}  </p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>\n\
</p:sld>"
        ));

        let mut rels = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n\
  <Relationship Id=\"rIdLayout\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout\" Target=\"../slideLayouts/slideLayout1.xml\"/>\n",
        );
        if embed_images && idx < page_jpegs.len() {
            let _ = writeln!(
                rels,
                "  <Relationship Id=\"rIdImg1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"../media/image{num}.jpg\"/>"
            );
        }
        for (rid, target) in &slide_chart_rels {
            let _ = writeln!(
                rels,
                "  <Relationship Id=\"{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"{target}\"/>"
            );
        }
        for (rid, uri) in &hlinks {
            let _ = writeln!(
                rels,
                "  <Relationship Id=\"{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink\" Target=\"{}\" TargetMode=\"External\"/>",
                escape_xml(uri)
            );
        }
        rels.push_str("</Relationships>");
        slide_rels_xmls.push(rels);
    }

    let mut entries: Vec<StoredZipEntry<'_>> =
        Vec::with_capacity(11 + slide_count * 3 + chart_zip_media.len());
    entries.push(StoredZipEntry { path: "[Content_Types].xml".to_string(), data: content_types.as_bytes() });
    entries.push(StoredZipEntry { path: "_rels/.rels".to_string(), data: root_rels.as_bytes() });
    entries.push(StoredZipEntry { path: "docProps/core.xml".to_string(), data: core_xml.as_bytes() });
    entries.push(StoredZipEntry { path: "docProps/app.xml".to_string(), data: app_xml.as_bytes() });
    entries.push(StoredZipEntry { path: "ppt/presentation.xml".to_string(), data: pres_xml.as_bytes() });
    entries.push(StoredZipEntry { path: "ppt/_rels/presentation.xml.rels".to_string(), data: pres_rels.as_bytes() });
    entries.push(StoredZipEntry { path: "ppt/slideMasters/slideMaster1.xml".to_string(), data: PPTX_SLIDE_MASTER_XML.as_bytes() });
    entries.push(StoredZipEntry { path: "ppt/slideMasters/_rels/slideMaster1.xml.rels".to_string(), data: PPTX_SLIDE_MASTER_RELS.as_bytes() });
    entries.push(StoredZipEntry { path: "ppt/slideLayouts/slideLayout1.xml".to_string(), data: PPTX_SLIDE_LAYOUT_XML.as_bytes() });
    entries.push(StoredZipEntry { path: "ppt/slideLayouts/_rels/slideLayout1.xml.rels".to_string(), data: PPTX_SLIDE_LAYOUT_RELS.as_bytes() });
    entries.push(StoredZipEntry { path: "ppt/theme/theme1.xml".to_string(), data: PPTX_THEME_XML.as_bytes() });

    for idx in 0..slide_count {
        let num = idx + 1;
        entries.push(StoredZipEntry {
            path: format!("ppt/slides/slide{num}.xml"),
            data: slide_xmls[idx].as_bytes(),
        });
        entries.push(StoredZipEntry {
            path: format!("ppt/slides/_rels/slide{num}.xml.rels"),
            data: slide_rels_xmls[idx].as_bytes(),
        });
        if embed_images {
            if let Some(&(jpg, _, _)) = page_jpegs.get(idx) {
                entries.push(StoredZipEntry {
                    path: format!("ppt/media/image{num}.jpg"),
                    data: jpg,
                });
            }
        }
    }
    for (zip_path, data) in &chart_zip_media {
        entries.push(StoredZipEntry {
            path: zip_path.clone(),
            data,
        });
    }

    build_stored_zip(&entries)
}

/// Computes SHA-256 hex digest of raw document bytes for cloud vault & tamper-evident verification.
pub fn compute_document_sha256_hex(bytes: &[u8]) -> String {
    sha256_hex_bytes(bytes)
}

pub(crate) fn escape_xml_v17(s: &str) -> String {
    escape_xml(s)
}

pub(crate) fn build_stored_zip_v17(items: &[(String, &[u8])]) -> Result<Vec<u8>, String> {
    let entries: Vec<StoredZipEntry<'_>> = items
        .iter()
        .map(|(p, d)| StoredZipEntry {
            path: p.clone(),
            data: d,
        })
        .collect();
    build_stored_zip(&entries)
}

pub(crate) fn pptx_shared_assets_v17() -> (
    i64,
    i64,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
) {
    (
        PPTX_SLIDE_CX_EMU,
        PPTX_SLIDE_CY_EMU,
        PPTX_SLIDE_MASTER_XML,
        PPTX_SLIDE_MASTER_RELS,
        PPTX_SLIDE_LAYOUT_XML,
        PPTX_SLIDE_LAYOUT_RELS,
        PPTX_THEME_XML,
    )
}

// =============================================================================
// Unit Tests
// =============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc_scanner::encode_rgba_to_jpeg;

    #[test]
    fn screen_moire_filter_suppresses_rainbow_chroma_and_grid_oscillations() {
        let (w, h) = (32u32, 32u32);
        let mut rgba = vec![255u8; (w * h * 4) as usize];
        for y in 0..h as usize {
            for x in 0..w as usize {
                let o = (y * w as usize + x) * 4;
                // Alternating red/blue rainbow moire stripes on screen white background
                if (x + y) & 1 == 0 {
                    rgba[o] = 248;
                    rgba[o + 1] = 205;
                    rgba[o + 2] = 245;
                } else {
                    rgba[o] = 202;
                    rgba[o + 1] = 248;
                    rgba[o + 2] = 205;
                }
            }
        }
        apply_doc_scan_filter_rgba(&mut rgba, w, h, DocScanFilter::RemoveScreenMoire);
        let mid = (16 * w as usize + 16) * 4;
        let chroma = rgba[mid].max(rgba[mid + 1]).max(rgba[mid + 2])
            - rgba[mid].min(rgba[mid + 1]).min(rgba[mid + 2]);
        assert!(chroma < 18, "rainbow moire chroma should be suppressed, got {chroma}");
    }

    #[test]
    fn dual_shot_anti_glare_fusion_replaces_specular_hotspot_with_diffuse_shot_b() {
        let (w, h) = (40u32, 40u32);
        let mut shot_a = vec![120u8; (w * h * 4) as usize];
        let mut shot_b = vec![120u8; (w * h * 4) as usize];
        for px in shot_a.as_chunks_mut::<4>().0 {
            *px = [65, 110, 175, 255];
        }
        for px in shot_b.as_chunks_mut::<4>().0 {
            *px = [65, 110, 175, 255];
        }
        // Specular white hotspot in center of shot_a
        for y in 14..24 {
            for x in 14..24 {
                let o = (y * w as usize + x) * 4;
                shot_a[o..o + 4].copy_from_slice(&[253, 254, 255, 255]);
            }
        }
        let (merged, mw, mh, stats) =
            merge_anti_glare_dual_shots_rgba(&shot_a, w, h, &shot_b, w, h).expect("merge ok");
        assert_eq!((mw, mh), (w, h));
        assert!(stats.replaced_glare_pixels >= 50);
        let center_o = (19 * w as usize + 19) * 4;
        assert!(merged[center_o] < 180, "specular glare should be replaced by diffuse pixel");
    }

    #[test]
    fn exam_question_segmentation_and_practice_exam_pdf_work() {
        let boxes = vec![
            DocOcrLineBox {
                text: "一、选择题".to_string(),
                left: 0.08,
                top: 0.05,
                right: 0.35,
                bottom: 0.09,
            },
            DocOcrLineBox {
                text: "1. 已知函数 f(x) = x^2 + 2x，求极小值。".to_string(),
                left: 0.08,
                top: 0.12,
                right: 0.85,
                bottom: 0.16,
            },
            DocOcrLineBox {
                text: "A. -1   B. 0   C. 1   D. 2".to_string(),
                left: 0.10,
                top: 0.18,
                right: 0.72,
                bottom: 0.22,
            },
            DocOcrLineBox {
                text: "2、向稀硫酸中加入 NaOH 溶液发生中和反应。".to_string(),
                left: 0.08,
                top: 0.34,
                right: 0.88,
                bottom: 0.38,
            },
        ];
        let segs = segment_exam_questions_from_boxes(&boxes);
        assert_eq!(segs.len(), 2);
        assert_eq!(segs[0].question_number, "1");
        assert_eq!(segs[0].subject_guess, "数学");
        assert_eq!(segs[1].question_number, "2");
        assert_eq!(segs[1].subject_guess, "化学");

        let page_rgba = vec![245u8; 100 * 100 * 4];
        let (crop, cw, ch) = crop_and_clean_exam_question_rgba(
            &page_rgba,
            100,
            100,
            (segs[0].left, segs[0].top, segs[0].right, segs[0].bottom),
            true,
        )
        .expect("crop question");
        let jpg = encode_rgba_to_jpeg(&crop, cw, ch, 85).expect("jpg");
        let item = MistakeBankItem {
            id: "mk_1".to_string(),
            title: "二次函数极值".to_string(),
            subject: "数学".to_string(),
            question_number: "1".to_string(),
            ocr_text: segs[0].full_text.clone(),
            note_or_answer: "配方法得 (x+1)^2 - 1，最小值为 -1".to_string(),
            mastery: "unmastered".to_string(),
            ..Default::default()
        };
        let pdf = compose_mistake_practice_exam_pdf(
            "期末数学错题重练卷",
            "科目：数学",
            &[(item, jpg, cw, ch)],
            ExamAnswerSpacing::Standard,
            true,
        )
        .expect("compose practice pdf");
        assert!(pdf.starts_with(b"%PDF-1.4"));
    }

    #[test]
    fn multi_page_straddle_seal_stamps_flush_to_right_margin() {
        let mut pages: Vec<BookPageFrame> = (0..3)
            .map(|_| (vec![255u8; 120 * 160 * 4], 120, 160))
            .collect();
        let spec = PdfStraddleSealSpec::default();
        apply_straddle_seal_across_pages_rgba(&mut pages, &spec);

        for (p_idx, (rgba, pw, ph)) in pages.iter().enumerate() {
            let mut right_margin_red_hits = 0usize;
            for y in 0..*ph as usize {
                for x in (*pw as usize - 20)..*pw as usize {
                    let o = (y * (*pw as usize) + x) * 4;
                    if rgba[o] > 180 && rgba[o + 1] < 140 {
                        right_margin_red_hits += 1;
                    }
                }
            }
            assert!(
                right_margin_red_hits > 10,
                "page {p_idx} right margin must carry straddle seal slice"
            );
        }
    }

    #[test]
    fn acroform_inspector_filler_and_native_pdf_stream_extractor_work() {
        let sample_pdf = b"%PDF-1.4\n\
1 0 obj\n<< /Type /Catalog /Pages 2 0 R /AcroForm 6 0 R >>\nendobj\n\
2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n\
3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R /Annots [5 0 R 7 0 R 8 0 R] >>\nendobj\n\
4 0 obj\n<< /Length 215 >>\nstream\n\
BT /F1 18 Tf 0.1 0.2 0.7 rg 72 760 Td (Contract Agreement) Tj ET\n\
0 0 0 RG 1 w 72 600 200 30 re S 272 600 200 30 re S\n\
BT /F1 11 Tf 0 0 0 rg 80 610 Td (ItemA) Tj ET\n\
BT /F1 11 Tf 0 0 0 rg 280 610 Td (1000) Tj ET\n\
endstream\nendobj\n\
5 0 obj\n<< /Type /Annot /Subtype /Link /Rect [72 755 260 782] /A << /S /URI /URI (https://fwpt.cn) >> >>\nendobj\n\
6 0 obj\n<< /Fields [7 0 R 8 0 R] >>\nendobj\n\
7 0 obj\n<< /Type /Annot /Subtype /Widget /FT /Tx /T (party_a) /V (OldCorp) /P 3 0 R /Rect [100 500 280 524] >>\nendobj\n\
8 0 obj\n<< /Type /Annot /Subtype /Widget /FT /Btn /T (agreed) /V /Off /P 3 0 R /Rect [100 460 118 478] >>\nendobj\n\
trailer\n<< /Root 1 0 R >>\n%%EOF\n";

        let fields = inspect_pdf_acroform_fields(sample_pdf).expect("inspect acroform");
        assert_eq!(fields.len(), 2);
        assert_eq!(fields[0].name, "party_a");
        assert_eq!(fields[0].value, "OldCorp");
        assert_eq!(fields[1].name, "agreed");
        assert!(!fields[1].checked);

        let dummy_rgba = vec![255u8; 60 * 84 * 4];
        let jpg = encode_rgba_to_jpeg(&dummy_rgba, 60, 84, 85).expect("jpg");
        let (filled_pdf, filled_cnt, digest) = build_filled_acroform_pdf(
            sample_pdf,
            &[(&jpg, 60, 84)],
            &[(595.0, 842.0)],
            &fields,
            &[
                PdfFormFillItem {
                    name: "party_a".to_string(),
                    value: "新世纪科技".to_string(),
                    checked: None,
                },
                PdfFormFillItem {
                    name: "agreed".to_string(),
                    value: String::new(),
                    checked: Some(true),
                },
            ],
            true,
        )
        .expect("fill acroform");
        assert_eq!(filled_cnt, 2);
        assert_eq!(digest.len(), 64);

        let re_inspected = inspect_pdf_acroform_fields(&filled_pdf).expect("re-inspect filled pdf");
        assert_eq!(re_inspected.len(), 2);
        assert_eq!(re_inspected[0].value, "新世纪科技");
        assert!(re_inspected[1].checked);

        let rich = extract_native_pdf_rich_pages(sample_pdf).expect("extract native rich pdf");
        assert_eq!(rich.len(), 1);
        assert!(rich[0].has_native_glyphs);
        assert_eq!(rich[0].hyperlinks.len(), 1);
        assert_eq!(rich[0].hyperlinks[0].uri, "https://fwpt.cn");
        assert!(!rich[0].vector_tables.is_empty());

        let docx = build_styled_docx_from_native_pdf(
            "Contract",
            &rich,
            &HashMap::new(),
            &HashMap::new(),
            &[(&jpg, 60, 84)],
            false,
        )
        .expect("styled docx");
        assert!(docx.starts_with(b"PK"));
    }

    #[test]
    fn page_turn_stillness_auto_shutter_fires_after_motion_and_600ms_stillness() {
        let (w, h) = (64u32, 64u32);
        let mut page1 = vec![245u8; (w * h * 4) as usize];
        let mut page2 = vec![245u8; (w * h * 4) as usize];
        // Add high-contrast sharp text bars on page2 so Laplacian sharpness passes easily
        for y in (16..48).step_by(4) {
            for x in 12..52 {
                let o1 = (y * w as usize + x) * 4;
                page1[o1..o1 + 3].copy_from_slice(&[20, 20, 20]);
                let o2 = ((y + 2) * w as usize + x) * 4;
                page2[o2..o2 + 3].copy_from_slice(&[15, 15, 15]);
            }
        }

        let st0 = PageTurnShutterState::default();
        let v0 = evaluate_page_turn_auto_shutter(&[], &page1, w, h, 1000, st0);
        assert!(!v0.should_fire);

        // Motion spike during page flip
        let flip_frame = vec![90u8; (w * h * 4) as usize];
        let v1 = evaluate_page_turn_auto_shutter(&v0.downsampled_luma, &flip_frame, w, h, 1200, v0.state);
        assert!(!v1.should_fire);
        assert_eq!(v1.state.phase, AutoShutterPhase::MotionDetected);

        // Page 2 settles at t=1400 (motion spike from flip_frame -> page2)
        let v2 = evaluate_page_turn_auto_shutter(&v1.downsampled_luma, &page2, w, h, 1400, v1.state);
        assert!(!v2.should_fire);

        // Still at t=1500 (start of stillness)
        let v3 = evaluate_page_turn_auto_shutter(&v2.downsampled_luma, &page2, w, h, 1500, v2.state);
        assert!(!v3.should_fire);
        assert_eq!(v3.state.phase, AutoShutterPhase::Stabilizing);

        // Still for 650ms at t=2150 -> auto-shutter FIRES!
        let v4 = evaluate_page_turn_auto_shutter(&v3.downsampled_luma, &page2, w, h, 2150, v3.state);
        assert!(v4.should_fire);
        assert_eq!(v4.state.capture_count, 1);
    }
}
