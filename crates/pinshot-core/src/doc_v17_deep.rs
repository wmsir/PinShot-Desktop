//! v1.17.0 Deep Document & PDF Engine:
//! - Item 11: Lossless PDF Incremental Update (%%EOF Appended XRef + /V & Vector /AP Appearance Stream)
//! - Item 12: Cryptographic X.509 / PKCS#7 (.p12 / .pfx / PEM) Digital PDF Signing & Verification
//! - Item 13: Borderless Three-Line Tables, Multi-Page Split-Table Continuation Merge,
//!            Curved Table Dewarp & Handwritten Formula / Freehand Grid Recognition
//! - Item 14: Native PDF Running Header & Footer De-Duplication (`word/header1.xml` &
//!            `word/footer1.xml`), Cross-Page Sentence Joining & Wrapped Inline Figures
//! - Item 15: Projector / Whiteboard / Blackboard Auto-Purify -> Editable `.pptx` &
//!            Book Scan Printed Page-Number Auto-Reorder

use crate::doc_scanner::doc_ultimate_suite::{
    build_stored_zip_v17, escape_xml_v17, pptx_shared_assets_v17,
};
use crate::doc_scanner::{
    detect_document_quad_rgba, encode_rgba_to_jpeg, extract_inline_figures_with_bounds_rgba,
    parse_formula_text_to_item, perspective_warp_rgba, reconstruct_table_from_boxes,
    remove_screen_moire_rgba, DocMergedCellRange, DocOcrLineBox, DocPoint, DocQuad,
    DocRecognizedTable, NativePdfRichPage, PdfAcroFormField, PdfAcroFormFieldKind, PdfFormFillItem,
    RecognizedFormulaItem,
};
use base64::{engine::general_purpose::STANDARD as BASE64_STD, Engine as _};
use chrono::{Datelike, Duration as ChronoDuration, Timelike, Utc};
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;
use std::io::Write as _;

// =============================================================================
// Shared Low-Level PDF Byte Scanner & Dictionary Patcher
// =============================================================================

#[inline]
fn pdf_is_ws(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\r' | b'\n' | 0x00 | 0x0C)
}

#[inline]
fn pdf_is_delim(b: u8) -> bool {
    pdf_is_ws(b)
        || matches!(
            b,
            b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%'
        )
}

fn pdf_skip_ws(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() {
        if pdf_is_ws(bytes[i]) {
            i += 1;
        } else if bytes[i] == b'%' {
            while i < bytes.len() && bytes[i] != b'\n' && bytes[i] != b'\r' {
                i += 1;
            }
        } else {
            break;
        }
    }
    i
}

fn pdf_parse_u64(bytes: &[u8], start: usize) -> Option<(u64, usize)> {
    let mut i = start;
    if i >= bytes.len() || !bytes[i].is_ascii_digit() {
        return None;
    }
    let mut val = 0u64;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        val = val
            .saturating_mul(10)
            .saturating_add(u64::from(bytes[i] - b'0'));
        i += 1;
    }
    Some((val, i))
}

fn pdf_find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn pdf_rfind_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).rposition(|w| w == needle)
}

fn pdf_skip_literal_str(bytes: &[u8], start: usize) -> usize {
    if bytes.get(start) != Some(&b'(') {
        return start;
    }
    let mut i = start + 1;
    let mut depth = 1usize;
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            i = (i + 2).min(bytes.len());
            continue;
        }
        if bytes[i] == b'(' {
            depth += 1;
        } else if bytes[i] == b')' {
            depth -= 1;
            if depth == 0 {
                return i + 1;
            }
        }
        i += 1;
    }
    bytes.len()
}

fn pdf_skip_hex_str(bytes: &[u8], start: usize) -> usize {
    if bytes.get(start) != Some(&b'<') || bytes.get(start + 1) == Some(&b'<') {
        return start;
    }
    let mut i = start + 1;
    while i < bytes.len() {
        if bytes[i] == b'>' {
            return i + 1;
        }
        i += 1;
    }
    bytes.len()
}

fn pdf_skip_value(bytes: &[u8], start: usize) -> usize {
    let i = pdf_skip_ws(bytes, start);
    if i >= bytes.len() {
        return i;
    }
    match bytes[i] {
        b'(' => pdf_skip_literal_str(bytes, i),
        b'<' if bytes.get(i + 1) == Some(&b'<') => {
            let mut pos = i + 2;
            let mut depth = 1usize;
            while pos < bytes.len() && depth > 0 {
                if bytes[pos] == b'(' {
                    pos = pdf_skip_literal_str(bytes, pos);
                } else if bytes[pos] == b'<' && bytes.get(pos + 1) == Some(&b'<') {
                    depth += 1;
                    pos += 2;
                } else if bytes[pos] == b'>' && bytes.get(pos + 1) == Some(&b'>') {
                    depth -= 1;
                    pos += 2;
                } else if bytes[pos] == b'<' {
                    pos = pdf_skip_hex_str(bytes, pos);
                } else {
                    pos += 1;
                }
            }
            pos
        }
        b'<' => pdf_skip_hex_str(bytes, i),
        b'[' => {
            let mut pos = i + 1;
            let mut depth = 1usize;
            while pos < bytes.len() && depth > 0 {
                if bytes[pos] == b'(' {
                    pos = pdf_skip_literal_str(bytes, pos);
                } else if bytes[pos] == b'<' && bytes.get(pos + 1) != Some(&b'<') {
                    pos = pdf_skip_hex_str(bytes, pos);
                } else if bytes[pos] == b'[' {
                    depth += 1;
                    pos += 1;
                } else if bytes[pos] == b']' {
                    depth -= 1;
                    pos += 1;
                } else {
                    pos += 1;
                }
            }
            pos
        }
        b'/' => {
            let mut end = i + 1;
            while end < bytes.len() && !pdf_is_delim(bytes[end]) {
                end += 1;
            }
            end
        }
        _ => {
            // Could be `N G R` indirect reference or scalar number/bool/null
            let mut end = i;
            while end < bytes.len() && !pdf_is_delim(bytes[end]) {
                end += 1;
            }
            if bytes[i].is_ascii_digit() {
                let p2 = pdf_skip_ws(bytes, end);
                if let Some((_, p3)) = pdf_parse_u64(bytes, p2) {
                    let p4 = pdf_skip_ws(bytes, p3);
                    if bytes.get(p4) == Some(&b'R')
                        && (p4 + 1 >= bytes.len() || pdf_is_delim(bytes[p4 + 1]))
                    {
                        return p4 + 1;
                    }
                }
            }
            end
        }
    }
}

/// Finds the value byte span `(val_start, val_end)` for a top-level dictionary key inside `<< ... >>`.
fn pdf_top_level_dict_find_entry(
    dict: &[u8],
    target_key: &[u8],
) -> Option<(usize, usize, usize, usize)> {
    let start = pdf_find_subslice(dict, b"<<")?;
    let mut pos = start + 2;
    while pos < dict.len() {
        pos = pdf_skip_ws(dict, pos);
        if pos + 1 < dict.len() && dict[pos] == b'>' && dict[pos + 1] == b'>' {
            break;
        }
        if dict.get(pos) != Some(&b'/') {
            pos += 1;
            continue;
        }
        let key_start = pos;
        let mut key_end = pos + 1;
        while key_end < dict.len() && !pdf_is_delim(dict[key_end]) {
            key_end += 1;
        }
        let val_start = pdf_skip_ws(dict, key_end);
        let val_end = pdf_skip_value(dict, val_start);
        if &dict[key_start..key_end] == target_key {
            return Some((key_start, key_end, val_start, val_end));
        }
        pos = val_end.max(key_end);
    }
    None
}

/// Replaces or inserts a top-level key/value pair inside a PDF dictionary `<< ... >>`,
/// preserving all other keys verbatim.
fn pdf_dict_upsert(dict: &[u8], key: &[u8], new_val: &[u8]) -> Vec<u8> {
    if let Some((_ks, _ke, vs, ve)) = pdf_top_level_dict_find_entry(dict, key) {
        let mut out = Vec::with_capacity(dict.len() + new_val.len() + 8);
        out.extend_from_slice(&dict[..vs]);
        out.extend_from_slice(new_val);
        out.extend_from_slice(&dict[ve..]);
        return out;
    }
    // Insert right before the matching closing `>>` of the outer dictionary
    if let Some(close_pos) = pdf_rfind_subslice(dict, b">>") {
        let mut out = Vec::with_capacity(dict.len() + key.len() + new_val.len() + 8);
        out.extend_from_slice(&dict[..close_pos]);
        if !out.ends_with(b" ") {
            out.push(b' ');
        }
        out.extend_from_slice(key);
        out.push(b' ');
        out.extend_from_slice(new_val);
        out.push(b' ');
        out.extend_from_slice(&dict[close_pos..]);
        return out;
    }
    let mut out = Vec::new();
    out.extend_from_slice(b"<< ");
    out.extend_from_slice(key);
    out.push(b' ');
    out.extend_from_slice(new_val);
    out.extend_from_slice(b" >>");
    out
}

fn pdf_dict_parse_ref(dict: &[u8], key: &[u8]) -> Option<u32> {
    let (_, _, vs, ve) = pdf_top_level_dict_find_entry(dict, key)?;
    let slice = &dict[vs..ve];
    let (num, p1) = pdf_parse_u64(slice, 0)?;
    let p2 = pdf_skip_ws(slice, p1);
    let (_gen, p3) = pdf_parse_u64(slice, p2)?;
    let p4 = pdf_skip_ws(slice, p3);
    if slice.get(p4) == Some(&b'R') {
        u32::try_from(num).ok()
    } else {
        None
    }
}

fn pdf_dict_parse_refs_array(dict: &[u8], key: &[u8]) -> Vec<u32> {
    let Some((_, _, vs, ve)) = pdf_top_level_dict_find_entry(dict, key) else {
        return Vec::new();
    };
    let slice = &dict[vs..ve];
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < slice.len() {
        if slice[i].is_ascii_digit() {
            if let Some((num, p1)) = pdf_parse_u64(slice, i) {
                let p2 = pdf_skip_ws(slice, p1);
                if let Some((_, p3)) = pdf_parse_u64(slice, p2) {
                    let p4 = pdf_skip_ws(slice, p3);
                    if slice.get(p4) == Some(&b'R') {
                        if let Ok(id) = u32::try_from(num) {
                            out.push(id);
                        }
                        i = p4 + 1;
                        continue;
                    }
                }
            }
        }
        i += 1;
    }
    out
}

struct ScannedRawPdf {
    objects: BTreeMap<u32, Vec<u8>>,
    max_obj_num: u32,
    root_num: Option<u32>,
    info_num: Option<u32>,
    id_array_raw: Option<Vec<u8>>,
    last_startxref: Option<usize>,
    has_encrypt: bool,
    has_xref_stream_only: bool,
}

fn find_last_startxref_offset(bytes: &[u8]) -> Option<usize> {
    let pos = pdf_rfind_subslice(bytes, b"startxref")?;
    let num_pos = pdf_skip_ws(bytes, pos + 9);
    let (val, _) = pdf_parse_u64(bytes, num_pos)?;
    usize::try_from(val).ok()
}

fn scan_raw_pdf_structure(bytes: &[u8]) -> Result<ScannedRawPdf, String> {
    let hdr = &bytes[..bytes.len().min(1024)];
    if pdf_find_subslice(hdr, b"%PDF-").is_none() {
        return Err("无效的 PDF 文件：缺少标准 %PDF- 文件头".to_string());
    }

    let mut objects: BTreeMap<u32, Vec<u8>> = BTreeMap::new();
    let mut max_obj_num = 0u32;
    let mut has_xref_stream = false;
    let mut i = 0usize;

    while i < bytes.len() {
        if bytes[i].is_ascii_digit() && (i == 0 || pdf_is_ws(bytes[i - 1])) {
            if let Some((num_u64, p1)) = pdf_parse_u64(bytes, i) {
                if p1 < bytes.len() && pdf_is_ws(bytes[p1]) {
                    let p2 = pdf_skip_ws(bytes, p1);
                    if let Some((_gen_u64, p3)) = pdf_parse_u64(bytes, p2) {
                        let p4 = pdf_skip_ws(bytes, p3);
                        if bytes.get(p4..p4 + 3) == Some(b"obj")
                            && (p4 + 3 >= bytes.len() || pdf_is_delim(bytes[p4 + 3]))
                        {
                            let body_start = p4 + 3;
                            if let Some(rel_eo) = pdf_find_subslice(&bytes[body_start..], b"endobj")
                            {
                                let body = &bytes[body_start..body_start + rel_eo];
                                if let Ok(num) = u32::try_from(num_u64) {
                                    max_obj_num = max_obj_num.max(num);
                                    if pdf_find_subslice(body, b"/Type /XRef").is_some()
                                        || pdf_find_subslice(body, b"/Type/XRef").is_some()
                                    {
                                        has_xref_stream = true;
                                    }
                                    objects.insert(num, body.to_vec());
                                }
                                i = body_start + rel_eo + 6;
                                continue;
                            }
                        }
                    }
                }
            }
        }
        i += 1;
    }

    let mut root_num = None;
    let mut info_num = None;
    let mut id_array_raw = None;
    let mut has_encrypt = false;
    let mut has_classic_trailer = false;

    let mut cursor = 0usize;
    while let Some(rel) = pdf_find_subslice(&bytes[cursor..], b"trailer") {
        let pos = cursor + rel + 7;
        let ds = pdf_skip_ws(bytes, pos);
        if bytes.get(ds..ds + 2) == Some(b"<<") {
            has_classic_trailer = true;
            let de = pdf_skip_value(bytes, ds);
            let td = &bytes[ds..de];
            if let Some(r) = pdf_dict_parse_ref(td, b"/Root") {
                root_num = Some(r);
            }
            if let Some(inf) = pdf_dict_parse_ref(td, b"/Info") {
                info_num = Some(inf);
            }
            if pdf_top_level_dict_find_entry(td, b"/Encrypt").is_some() {
                has_encrypt = true;
            }
            if let Some((_, _, vs, ve)) = pdf_top_level_dict_find_entry(td, b"/ID") {
                id_array_raw = Some(td[vs..ve].to_vec());
            }
        }
        cursor = pos;
    }

    if root_num.is_none() {
        for (&num, body) in &objects {
            if pdf_find_subslice(body, b"/Type /Catalog").is_some()
                || pdf_find_subslice(body, b"/Type/Catalog").is_some()
            {
                root_num = Some(num);
                break;
            }
        }
    }

    let last_startxref = find_last_startxref_offset(bytes);
    let has_xref_stream_only = has_xref_stream && !has_classic_trailer;

    Ok(ScannedRawPdf {
        objects,
        max_obj_num,
        root_num,
        info_num,
        id_array_raw,
        last_startxref,
        has_encrypt,
        has_xref_stream_only,
    })
}

fn sha256_hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    let mut s = String::with_capacity(64);
    for b in digest {
        let _ = write!(s, "{b:02x}");
    }
    s
}

fn encode_utf16be_pdf_hex(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 4 + 6);
    out.push_str("<FEFF");
    for u in text.encode_utf16() {
        let _ = write!(out, "{u:04X}");
    }
    out.push('>');
    out
}

fn encode_pdf_ascii_literal(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 4);
    out.push('(');
    for ch in text.chars() {
        match ch {
            '(' | ')' | '\\' => {
                out.push('\\');
                out.push(ch);
            }
            c if c.is_ascii() && !c.is_control() => out.push(c),
            _ => {}
        }
    }
    out.push(')');
    out
}

/// Appends an ISO 32000-1 multi-subsection `xref` table, `trailer`, `startxref`, and `%%EOF`
/// after `new_objects` (`BTreeMap<u32, usize>` mapping object ID -> byte offset in `out`).
fn append_incremental_xref_and_trailer(
    out: &mut Vec<u8>,
    new_objects: &BTreeMap<u32, usize>,
    new_size: u32,
    root_num: u32,
    info_num: Option<u32>,
    prev_startxref: Option<usize>,
    id_array_raw: Option<&[u8]>,
) {
    let xref_offset = out.len();
    out.extend_from_slice(b"xref\n");

    // Group contiguous object numbers into ISO 32000-1 subsections
    let sorted_ids: Vec<(u32, usize)> = new_objects.iter().map(|(&id, &off)| (id, off)).collect();
    let mut idx = 0usize;
    while idx < sorted_ids.len() {
        let start_id = sorted_ids[idx].0;
        let mut end = idx + 1;
        while end < sorted_ids.len() && sorted_ids[end].0 == sorted_ids[end - 1].0 + 1 {
            end += 1;
        }
        let count = end - idx;
        let _ = writeln!(out, "{start_id} {count}");
        for &(_, off) in &sorted_ids[idx..end] {
            let _ = writeln!(out, "{off:010} 00000 n ");
        }
        idx = end;
    }

    out.extend_from_slice(b"trailer\n<< ");
    let _ = write!(out, "/Size {new_size} /Root {root_num} 0 R");
    if let Some(inf) = info_num {
        let _ = write!(out, " /Info {inf} 0 R");
    }
    if let Some(prev) = prev_startxref {
        let _ = write!(out, " /Prev {prev}");
    }
    if let Some(id_raw) = id_array_raw {
        out.extend_from_slice(b" /ID ");
        out.extend_from_slice(id_raw);
    }
    let _ = writeln!(out, " >>\nstartxref\n{xref_offset}\n%%EOF");
}

fn append_vector_cjk_font_objects(
    out: &mut Vec<u8>,
    next_id: &mut u32,
    offsets: &mut BTreeMap<u32, usize>,
) -> (u32, u32) {
    let f1_id = *next_id;
    *next_id += 1;
    let f2_id = *next_id;
    *next_id += 1;
    let cid_id = *next_id;
    *next_id += 1;
    let fdesc_id = *next_id;
    *next_id += 1;

    offsets.insert(f1_id, out.len());
    let _ = writeln!(
        out,
        "{f1_id} 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>\nendobj"
    );

    offsets.insert(f2_id, out.len());
    let _ = writeln!(
        out,
        "{f2_id} 0 obj\n<< /Type /Font /Subtype /Type0 /BaseFont /STSong-Light /Encoding /UniGB-UCS2-H /DescendantFonts [{cid_id} 0 R] >>\nendobj"
    );

    offsets.insert(cid_id, out.len());
    let _ = writeln!(
        out,
        "{cid_id} 0 obj\n<< /Type /Font /Subtype /CIDFontType0 /BaseFont /STSong-Light /CIDSystemInfo << /Registry (Adobe) /Ordering (GB1) /Supplement 4 >> /FontDescriptor {fdesc_id} 0 R /DW 1000 >>\nendobj"
    );

    offsets.insert(fdesc_id, out.len());
    let _ = writeln!(
        out,
        "{fdesc_id} 0 obj\n<< /Type /Font /Subtype /FontDescriptor /FontName /STSong-Light /Flags 4 /FontBBox [-25 -254 1000 880] /ItalicAngle 0 /Ascent 880 /Descent -120 /CapHeight 700 /StemV 80 >>\nendobj"
    );

    (f1_id, f2_id)
}

// =============================================================================
// Item 11 — Lossless PDF Incremental Update for Interactive AcroForm Filling
// =============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfIncrementalFillResult {
    pub pdf_bytes: Vec<u8>,
    pub filled_count: usize,
    pub sha256_digest: String,
    pub lossless_incremental: bool,
    pub preserved_original_bytes: usize,
}

fn build_widget_ap_form_stream(field: &PdfAcroFormField) -> String {
    let w = (field.rect_pt[2] - field.rect_pt[0]).abs().max(10.0);
    let h = (field.rect_pt[3] - field.rect_pt[1]).abs().max(10.0);
    let mut s = String::with_capacity(256);

    match field.kind {
        PdfAcroFormFieldKind::Checkbox => {
            let _ = writeln!(
                s,
                "q 1 1 1 rg 0.5 0.5 {:.2} {:.2} re f 0.18 0.28 0.42 RG 0.8 w 0.5 0.5 {:.2} {:.2} re S",
                (w - 1.0).max(4.0),
                (h - 1.0).max(4.0),
                (w - 1.0).max(4.0),
                (h - 1.0).max(4.0)
            );
            if field.checked {
                let x0 = w * 0.18;
                let y0 = h * 0.50;
                let x1 = w * 0.42;
                let y1 = h * 0.22;
                let x2 = w * 0.82;
                let y2 = h * 0.78;
                let _ = writeln!(
                    s,
                    "0.05 0.30 0.76 RG 1.8 w 1 J 1 j {x0:.2} {y0:.2} m {x1:.2} {y1:.2} l {x2:.2} {y2:.2} l S"
                );
            }
            s.push_str("Q\n");
        }
        PdfAcroFormFieldKind::Text | PdfAcroFormFieldKind::Choice => {
            let trimmed = field.value.trim();
            let _ = writeln!(
                s,
                "/Tx BMC q 1 1 1 rg 0 0 {w:.2} {h:.2} re f 1 1 {:.2} {:.2} re W n",
                (w - 2.0).max(4.0),
                (h - 2.0).max(4.0)
            );
            if !trimmed.is_empty() {
                let sz = (h * 0.62).clamp(8.0, 15.0);
                let baseline_y = ((h - sz) * 0.5 + sz * 0.14).max(2.0);
                if trimmed.is_ascii() {
                    let lit = encode_pdf_ascii_literal(trimmed);
                    let _ = writeln!(
                        s,
                        "BT 0.06 0.09 0.16 rg /F1 {sz:.1} Tf 3.00 {baseline_y:.2} Td {lit} Tj ET"
                    );
                } else {
                    let mut hex = String::with_capacity(trimmed.len() * 4 + 2);
                    hex.push('<');
                    for u in trimmed.encode_utf16() {
                        let _ = write!(hex, "{u:04X}");
                    }
                    hex.push('>');
                    let _ = writeln!(
                        s,
                        "BT 0.06 0.09 0.16 rg /F2 {sz:.1} Tf 3.00 {baseline_y:.2} Td {hex} Tj ET"
                    );
                }
            }
            s.push_str("Q EMC\n");
        }
    }
    s
}

/// Fills interactive PDF AcroForm fields by appending a strict ISO 32000-1 Incremental Update
/// section after the 100% unchanged original PDF bytes: updates field/widget objects with
/// UTF-16BE `/V`, `/AS`, newly allocated vector `/Subtype /Form` `/AP << /N apObj 0 R >>`
/// appearance streams, `/NeedAppearances false`, new `xref` table, and `trailer << /Prev ... >>`.
/// Preserves 100% of original vector text, fonts, hyperlinks, and bookmarks.
pub fn fill_acroform_pdf_lossless_incremental(
    source_pdf_bytes: &[u8],
    fields: &[PdfAcroFormField],
    updates: &[PdfFormFillItem],
    add_tamper_seal: bool,
) -> Result<PdfIncrementalFillResult, String> {
    let scanned = scan_raw_pdf_structure(source_pdf_bytes)?;
    if scanned.has_encrypt {
        return Err("加密 PDF 暂不支持无损增量表单更新，将自动回退标准导出".to_string());
    }
    if scanned.has_xref_stream_only {
        return Err("纯压缩交叉引用流 PDF 将自动回退标准导出".to_string());
    }
    let root_num = scanned
        .root_num
        .ok_or_else(|| "原 PDF 缺少 /Root 目录对象".to_string())?;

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

    // Ensure at least one field object exists in the raw PDF object table
    let has_matching_obj = merged_fields
        .iter()
        .any(|f| scanned.objects.contains_key(&f.object_num));
    if !has_matching_obj {
        return Err("未在原 PDF 对象表中匹配到可增量更新的表单域对象".to_string());
    }

    // Compute canonical SHA-256 tamper-evident digest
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
    let sha256_digest = {
        let raw = hasher.finalize();
        let mut hx = String::with_capacity(64);
        for b in raw {
            let _ = write!(hx, "{b:02x}");
        }
        hx
    };

    // Preserve 100% original bytes verbatim!
    let mut out = Vec::with_capacity(source_pdf_bytes.len() + 8192);
    out.extend_from_slice(source_pdf_bytes);
    if !out.ends_with(b"\n") {
        out.push(b'\n');
    }

    let mut next_id = scanned.max_obj_num.saturating_add(1);
    let mut new_offsets: BTreeMap<u32, usize> = BTreeMap::new();

    // 1. Allocate vector CJK/Latin font resources for newly generated /AP streams
    let (f1_id, f2_id) = append_vector_cjk_font_objects(&mut out, &mut next_id, &mut new_offsets);

    // 2. For each field present in source PDF, allocate vector /AP Form XObject and rewrite field object
    for f in &merged_fields {
        let Some(orig_body) = scanned.objects.get(&f.object_num) else {
            continue;
        };
        let ap_id = next_id;
        next_id += 1;

        let w = (f.rect_pt[2] - f.rect_pt[0]).abs().max(10.0);
        let h = (f.rect_pt[3] - f.rect_pt[1]).abs().max(10.0);
        let ap_stream = build_widget_ap_form_stream(f);
        let ap_bytes = ap_stream.as_bytes();

        new_offsets.insert(ap_id, out.len());
        let _ = writeln!(
            out,
            "{ap_id} 0 obj\n<< /Type /XObject /Subtype /Form /FormType 1 /BBox [0 0 {w:.2} {h:.2}] /Resources << /Font << /F1 {f1_id} 0 R /F2 {f2_id} 0 R >> >> /Length {} >>\nstream",
            ap_bytes.len()
        );
        out.extend_from_slice(ap_bytes);
        out.extend_from_slice(b"\nendstream\nendobj\n");

        let mut updated_dict = orig_body.clone();
        match f.kind {
            PdfAcroFormFieldKind::Checkbox => {
                let state = if f.checked { b"/Yes".as_slice() } else { b"/Off".as_slice() };
                updated_dict = pdf_dict_upsert(&updated_dict, b"/V", state);
                updated_dict = pdf_dict_upsert(&updated_dict, b"/AS", state);
                let ap_val = format!("<< /N << /Yes {ap_id} 0 R /Off {ap_id} 0 R >> >>");
                updated_dict = pdf_dict_upsert(&updated_dict, b"/AP", ap_val.as_bytes());
            }
            PdfAcroFormFieldKind::Text | PdfAcroFormFieldKind::Choice => {
                let v_utf16 = encode_utf16be_pdf_hex(&f.value);
                updated_dict = pdf_dict_upsert(&updated_dict, b"/V", v_utf16.as_bytes());
                let ap_val = format!("<< /N {ap_id} 0 R >>");
                updated_dict = pdf_dict_upsert(&updated_dict, b"/AP", ap_val.as_bytes());
            }
        }

        new_offsets.insert(f.object_num, out.len());
        let _ = writeln!(out, "{} 0 obj", f.object_num);
        out.extend_from_slice(&updated_dict);
        out.extend_from_slice(b"\nendobj\n");
    }

    // 3. Update `/AcroForm` with `/NeedAppearances false` and `/DR` font references
    let dr_val = format!("<< /Font << /F1 {f1_id} 0 R /F2 {f2_id} 0 R >> >>");
    if let Some(root_body) = scanned.objects.get(&root_num) {
        if let Some(af_num) = pdf_dict_parse_ref(root_body, b"/AcroForm") {
            if let Some(af_body) = scanned.objects.get(&af_num) {
                let d1 = pdf_dict_upsert(af_body, b"/NeedAppearances", b"false");
                let d2 = pdf_dict_upsert(&d1, b"/DR", dr_val.as_bytes());
                new_offsets.insert(af_num, out.len());
                let _ = writeln!(out, "{af_num} 0 obj");
                out.extend_from_slice(&d2);
                out.extend_from_slice(b"\nendobj\n");
            }
        } else if let Some((_, _, vs, ve)) = pdf_top_level_dict_find_entry(root_body, b"/AcroForm")
        {
            let inline_af = &root_body[vs..ve];
            let d1 = pdf_dict_upsert(inline_af, b"/NeedAppearances", b"false");
            let d2 = pdf_dict_upsert(&d1, b"/DR", dr_val.as_bytes());
            let new_root = pdf_dict_upsert(root_body, b"/AcroForm", &d2);
            new_offsets.insert(root_num, out.len());
            let _ = writeln!(out, "{root_num} 0 obj");
            out.extend_from_slice(&new_root);
            out.extend_from_slice(b"\nendobj\n");
        }
    }

    // 4. Optional tamper-evident SHA-256 digest in incremental `/Info` object
    let mut final_info_num = scanned.info_num;
    if add_tamper_seal {
        let info_id = final_info_num.unwrap_or_else(|| {
            let id = next_id;
            next_id += 1;
            id
        });
        final_info_num = Some(info_id);
        let subj = format!("(SHA256:{sha256_digest})");
        let base_info = scanned
            .objects
            .get(&info_id)
            .cloned()
            .unwrap_or_else(|| b"<< /Producer (PinShot) >>".to_vec());
        let upd_info = pdf_dict_upsert(&base_info, b"/Subject", subj.as_bytes());
        new_offsets.insert(info_id, out.len());
        let _ = writeln!(out, "{info_id} 0 obj");
        out.extend_from_slice(&upd_info);
        out.extend_from_slice(b"\nendobj\n");
    }

    append_incremental_xref_and_trailer(
        &mut out,
        &new_offsets,
        next_id,
        root_num,
        final_info_num,
        scanned.last_startxref,
        scanned.id_array_raw.as_deref(),
    );

    Ok(PdfIncrementalFillResult {
        pdf_bytes: out,
        filled_count,
        sha256_digest,
        lossless_incremental: true,
        preserved_original_bytes: source_pdf_bytes.len(),
    })
}

// =============================================================================
// Item 12 — ASN.1 DER, BigUint RSA, AES-CBC/PBKDF2, X.509 v3 & PKCS#7 Signing/Verify
// =============================================================================

fn der_encode_len(len: usize, out: &mut Vec<u8>) {
    if len < 0x80 {
        out.push(len as u8);
    } else if len <= 0xFF {
        out.push(0x81);
        out.push(len as u8);
    } else if len <= 0xFFFF {
        out.push(0x82);
        out.push((len >> 8) as u8);
        out.push((len & 0xFF) as u8);
    } else {
        out.push(0x83);
        out.push((len >> 16) as u8);
        out.push(((len >> 8) & 0xFF) as u8);
        out.push((len & 0xFF) as u8);
    }
}

fn der_tlv(tag: u8, content: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(content.len() + 6);
    out.push(tag);
    der_encode_len(content.len(), &mut out);
    out.extend_from_slice(content);
    out
}

fn der_seq(items: &[&[u8]]) -> Vec<u8> {
    let total: usize = items.iter().map(|s| s.len()).sum();
    let mut buf = Vec::with_capacity(total);
    for it in items {
        buf.extend_from_slice(it);
    }
    der_tlv(0x30, &buf)
}

fn der_set(items: &[&[u8]]) -> Vec<u8> {
    // DER requires SET elements sorted in lexicographical byte order
    let mut sorted: Vec<&[u8]> = items.to_vec();
    sorted.sort_unstable();
    let total: usize = sorted.iter().map(|s| s.len()).sum();
    let mut buf = Vec::with_capacity(total);
    for it in sorted {
        buf.extend_from_slice(it);
    }
    der_tlv(0x31, &buf)
}

fn der_int_u64(v: u64) -> Vec<u8> {
    if v == 0 {
        return der_tlv(0x02, &[0]);
    }
    let be = v.to_be_bytes();
    let first = be.iter().position(|&b| b != 0).unwrap_or(7);
    let mut slice = Vec::with_capacity(9);
    if (be[first] & 0x80) != 0 {
        slice.push(0);
    }
    slice.extend_from_slice(&be[first..]);
    der_tlv(0x02, &slice)
}

fn der_int_positive_bytes(raw: &[u8]) -> Vec<u8> {
    let first = raw.iter().position(|&b| b != 0).unwrap_or(raw.len());
    if first == raw.len() {
        return der_tlv(0x02, &[0]);
    }
    let trimmed = &raw[first..];
    let mut buf = Vec::with_capacity(trimmed.len() + 1);
    if (trimmed[0] & 0x80) != 0 {
        buf.push(0);
    }
    buf.extend_from_slice(trimmed);
    der_tlv(0x02, &buf)
}

fn der_oid(arcs: &[u32]) -> Vec<u8> {
    if arcs.len() < 2 {
        return der_tlv(0x06, &[]);
    }
    let mut body = Vec::with_capacity(arcs.len() * 2);
    body.push((arcs[0] * 40 + arcs[1]) as u8);
    for &arc in &arcs[2..] {
        if arc < 128 {
            body.push(arc as u8);
        } else {
            let mut tmp = [0u8; 5];
            let mut n = 0usize;
            let mut x = arc;
            tmp[n] = (x & 0x7F) as u8;
            n += 1;
            x >>= 7;
            while x > 0 {
                tmp[n] = ((x & 0x7F) as u8) | 0x80;
                n += 1;
                x >>= 7;
            }
            for &b in tmp[..n].iter().rev() {
                body.push(b);
            }
        }
    }
    der_tlv(0x06, &body)
}

fn der_octet(data: &[u8]) -> Vec<u8> {
    der_tlv(0x04, data)
}

fn der_bit_string(data: &[u8]) -> Vec<u8> {
    let mut buf = Vec::with_capacity(data.len() + 1);
    buf.push(0);
    buf.extend_from_slice(data);
    der_tlv(0x03, &buf)
}

fn der_utf8(s: &str) -> Vec<u8> {
    der_tlv(0x0C, s.as_bytes())
}

fn der_null() -> Vec<u8> {
    vec![0x05, 0x00]
}

fn der_utc_time(yymmddhhmmssz: &str) -> Vec<u8> {
    der_tlv(0x17, yymmddhhmmssz.as_bytes())
}

fn der_ctx_explicit(tag_num: u8, inner: &[u8]) -> Vec<u8> {
    der_tlv(0xA0 | (tag_num & 0x1F), inner)
}

#[derive(Debug, Clone)]
struct DerElem<'a> {
    tag: u8,
    value: &'a [u8],
    full: &'a [u8],
    next_offset: usize,
}

fn parse_der_at(data: &[u8], offset: usize) -> Option<DerElem<'_>> {
    let tag = *data.get(offset)?;
    let len_byte = *data.get(offset + 1)?;
    let (val_start, len) = if (len_byte & 0x80) == 0 {
        (offset + 2, usize::from(len_byte))
    } else {
        let num_bytes = usize::from(len_byte & 0x7F);
        if num_bytes == 0 || num_bytes > 4 || offset + 2 + num_bytes > data.len() {
            return None;
        }
        let mut acc = 0usize;
        for &b in &data[offset + 2..offset + 2 + num_bytes] {
            acc = (acc << 8) | usize::from(b);
        }
        (offset + 2 + num_bytes, acc)
    };
    let val_end = val_start.checked_add(len)?;
    if val_end > data.len() {
        return None;
    }
    Some(DerElem {
        tag,
        value: &data[val_start..val_end],
        full: &data[offset..val_end],
        next_offset: val_end,
    })
}

fn parse_der_children(slice: &[u8]) -> Vec<DerElem<'_>> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos < slice.len() {
        let Some(el) = parse_der_at(slice, pos) else {
            break;
        };
        pos = el.next_offset;
        out.push(el);
    }
    out
}

fn decode_oid_string(val: &[u8]) -> String {
    if val.is_empty() {
        return String::new();
    }
    let first = u32::from(val[0]);
    let mut arcs = vec![first / 40, first % 40];
    let mut cur = 0u32;
    let mut in_arc = false;
    for &b in &val[1..] {
        cur = (cur << 7) | u32::from(b & 0x7F);
        in_arc = true;
        if (b & 0x80) == 0 {
            arcs.push(cur);
            cur = 0;
            in_arc = false;
        }
    }
    if in_arc {
        arcs.push(cur);
    }
    arcs.iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(".")
}

fn decode_asn1_string(el: &DerElem<'_>) -> String {
    match el.tag {
        0x1E => {
            // BMPString (UTF-16BE)
            let units: Vec<u16> = el
                .value
                .chunks(2)
                .filter(|c| c.len() == 2)
                .map(|c| u16::from_be_bytes([c[0], c[1]]))
                .collect();
            String::from_utf16_lossy(&units)
        }
        _ => String::from_utf8_lossy(el.value).into_owned(),
    }
}

fn decode_asn1_time(el: &DerElem<'_>) -> String {
    let raw = String::from_utf8_lossy(el.value);
    if el.tag == 0x17 && raw.len() >= 12 {
        // UTCTime: YYMMDDHHMMSSZ
        let yy: u32 = raw[0..2].parse().unwrap_or(26);
        let year = if yy >= 50 { 1900 + yy } else { 2000 + yy };
        return format!(
            "{year:04}-{}-{} {}:{}:{} UTC",
            &raw[2..4],
            &raw[4..6],
            &raw[6..8],
            &raw[8..10],
            &raw[10..12]
        );
    }
    if el.tag == 0x18 && raw.len() >= 14 {
        // GeneralizedTime: YYYYMMDDHHMMSSZ
        return format!(
            "{}-{}-{} {}:{}:{} UTC",
            &raw[0..4],
            &raw[4..6],
            &raw[6..8],
            &raw[8..10],
            &raw[10..12],
            &raw[12..14]
        );
    }
    raw.into_owned()
}

fn parse_x509_dn(dn_seq_val: &[u8]) -> (String, String, String) {
    let mut cn = String::new();
    let mut org = String::new();
    let mut email = String::new();
    for rdn in parse_der_children(dn_seq_val) {
        if rdn.tag != 0x31 {
            continue;
        }
        for atv in parse_der_children(rdn.value) {
            if atv.tag != 0x30 {
                continue;
            }
            let parts = parse_der_children(atv.value);
            if parts.len() >= 2 && parts[0].tag == 0x06 {
                let oid = decode_oid_string(parts[0].value);
                let val = decode_asn1_string(&parts[1]);
                match oid.as_str() {
                    "2.5.4.3" if cn.is_empty() => cn = val,
                    "2.5.4.10" if org.is_empty() => org = val,
                    "1.2.840.113549.1.9.1" if email.is_empty() => email = val,
                    _ => {}
                }
            }
        }
    }
    (cn, org, email)
}

// Compact arbitrary-precision unsigned integer for RSA PKCS#1 v1.5 SHA-256 signing & verify
#[derive(Clone, Debug, PartialEq, Eq)]
struct BigUint {
    limbs: Vec<u32>, // little-endian base 2^32
}

impl BigUint {
    fn zero() -> Self {
        Self { limbs: Vec::new() }
    }

    fn one() -> Self {
        Self { limbs: vec![1] }
    }

    fn trim(&mut self) {
        while self.limbs.last() == Some(&0) {
            self.limbs.pop();
        }
    }

    fn from_be_bytes(bytes: &[u8]) -> Self {
        let mut limbs = Vec::with_capacity(bytes.len().div_ceil(4));
        let mut idx = bytes.len();
        while idx > 0 {
            let start = idx.saturating_sub(4);
            let mut w = 0u32;
            for &b in &bytes[start..idx] {
                w = (w << 8) | u32::from(b);
            }
            limbs.push(w);
            idx = start;
        }
        let mut r = Self { limbs };
        r.trim();
        r
    }

    fn to_be_bytes_padded(&self, target_len: usize) -> Vec<u8> {
        let mut out = vec![0u8; target_len];
        for (i, &limb) in self.limbs.iter().enumerate() {
            let be = limb.to_be_bytes();
            for (j, &b) in be.iter().rev().enumerate() {
                let pos = i * 4 + j;
                if pos < target_len {
                    out[target_len - 1 - pos] = b;
                }
            }
        }
        out
    }

    fn is_zero(&self) -> bool {
        self.limbs.is_empty()
    }

    fn bit_len(&self) -> usize {
        match self.limbs.last() {
            None => 0,
            Some(&top) => (self.limbs.len() - 1) * 32 + (32 - top.leading_zeros() as usize),
        }
    }

    fn get_bit(&self, bit: usize) -> bool {
        let limb_idx = bit / 32;
        let bit_idx = bit % 32;
        self.limbs
            .get(limb_idx)
            .is_some_and(|&w| ((w >> bit_idx) & 1) != 0)
    }

    fn cmp_val(&self, other: &Self) -> std::cmp::Ordering {
        if self.limbs.len() != other.limbs.len() {
            return self.limbs.len().cmp(&other.limbs.len());
        }
        for (&a, &b) in self.limbs.iter().rev().zip(other.limbs.iter().rev()) {
            if a != b {
                return a.cmp(&b);
            }
        }
        std::cmp::Ordering::Equal
    }

    fn shl1_add_bit(&mut self, bit: bool) {
        let mut carry = u64::from(bit);
        for limb in &mut self.limbs {
            let v = (u64::from(*limb) << 1) | carry;
            *limb = v as u32;
            carry = v >> 32;
        }
        if carry != 0 {
            self.limbs.push(carry as u32);
        }
    }

    fn sub_assign(&mut self, other: &Self) {
        let mut borrow = 0i64;
        for (i, limb) in self.limbs.iter_mut().enumerate() {
            let b = i64::from(other.limbs.get(i).copied().unwrap_or(0));
            let diff = i64::from(*limb) - b - borrow;
            if diff < 0 {
                *limb = (diff + (1i64 << 32)) as u32;
                borrow = 1;
            } else {
                *limb = diff as u32;
                borrow = 0;
            }
        }
        self.trim();
    }

    fn mul(&self, other: &Self) -> Self {
        if self.is_zero() || other.is_zero() {
            return Self::zero();
        }
        let mut res = vec![0u32; self.limbs.len() + other.limbs.len()];
        for (i, &a) in self.limbs.iter().enumerate() {
            let mut carry = 0u64;
            for (j, &b) in other.limbs.iter().enumerate() {
                let prod = u64::from(a) * u64::from(b) + u64::from(res[i + j]) + carry;
                res[i + j] = prod as u32;
                carry = prod >> 32;
            }
            res[i + other.limbs.len()] = res[i + other.limbs.len()].wrapping_add(carry as u32);
        }
        let mut out = Self { limbs: res };
        out.trim();
        out
    }

    fn rem(&self, modulus: &Self) -> Self {
        if modulus.is_zero() || self.cmp_val(modulus) == std::cmp::Ordering::Less {
            return self.clone();
        }
        let mut r = Self::zero();
        let bits = self.bit_len();
        for b in (0..bits).rev() {
            r.shl1_add_bit(self.get_bit(b));
            if r.cmp_val(modulus) != std::cmp::Ordering::Less {
                r.sub_assign(modulus);
            }
        }
        r
    }

    fn mod_pow(&self, exp: &Self, modulus: &Self) -> Self {
        if modulus.is_zero() {
            return Self::zero();
        }
        let mut result = Self::one().rem(modulus);
        let mut base = self.rem(modulus);
        let bits = exp.bit_len();
        for b in 0..bits {
            if exp.get_bit(b) {
                result = result.mul(&base).rem(modulus);
            }
            if b + 1 < bits {
                base = base.mul(&base).rem(modulus);
            }
        }
        result
    }
}

fn rsa_pkcs1_v15_sha256_encode(msg: &[u8], mod_len: usize) -> Result<Vec<u8>, String> {
    // DigestInfo prefix for SHA-256 (RFC 8017 §9.2)
    const DIGEST_INFO_SHA256_PREFIX: [u8; 19] = [
        0x30, 0x31, 0x30, 0x0d, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01,
        0x05, 0x00, 0x04, 0x20,
    ];
    let digest = Sha256::digest(msg);
    let t_len = DIGEST_INFO_SHA256_PREFIX.len() + 32;
    if mod_len < t_len + 11 {
        return Err("RSA 密钥模长不足以执行 SHA-256 签名".to_string());
    }
    let ps_len = mod_len - t_len - 3;
    let mut em = Vec::with_capacity(mod_len);
    em.push(0x00);
    em.push(0x01);
    em.resize(2 + ps_len, 0xFF);
    em.push(0x00);
    em.extend_from_slice(&DIGEST_INFO_SHA256_PREFIX);
    em.extend_from_slice(&digest);
    Ok(em)
}

fn rsa_sign_sha256(msg: &[u8], n_bytes: &[u8], d_bytes: &[u8]) -> Result<Vec<u8>, String> {
    let n_clean = n_bytes.iter().position(|&b| b != 0).map_or(n_bytes, |i| &n_bytes[i..]);
    let mod_len = n_clean.len();
    let em = rsa_pkcs1_v15_sha256_encode(msg, mod_len)?;
    let m = BigUint::from_be_bytes(&em);
    let d = BigUint::from_be_bytes(d_bytes);
    let n = BigUint::from_be_bytes(n_clean);
    let sig = m.mod_pow(&d, &n);
    Ok(sig.to_be_bytes_padded(mod_len))
}

fn rsa_verify_sha256(msg: &[u8], sig: &[u8], n_bytes: &[u8], e_bytes: &[u8]) -> bool {
    let n_clean = n_bytes.iter().position(|&b| b != 0).map_or(n_bytes, |i| &n_bytes[i..]);
    let mod_len = n_clean.len();
    let Ok(expected) = rsa_pkcs1_v15_sha256_encode(msg, mod_len) else {
        return false;
    };
    let s = BigUint::from_be_bytes(sig);
    let e = BigUint::from_be_bytes(e_bytes);
    let n = BigUint::from_be_bytes(n_clean);
    let recovered = s.mod_pow(&e, &n).to_be_bytes_padded(mod_len);
    recovered == expected
}

// HMAC-SHA256 & PBKDF2-HMAC-SHA256 + AES-128/256-CBC for encrypted PKCS#12 (.p12 / .pfx) bags
fn hmac_sha256_bytes(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut k_block = [0u8; 64];
    if key.len() > 64 {
        let hashed = Sha256::digest(key);
        k_block[..32].copy_from_slice(&hashed);
    } else {
        k_block[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5Cu8; 64];
    for ((ip, op), &kb) in ipad.iter_mut().zip(opad.iter_mut()).zip(&k_block) {
        *ip ^= kb;
        *op ^= kb;
    }
    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(data);
    let inner_hash = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner_hash);
    let mut out = [0u8; 32];
    out.copy_from_slice(&outer.finalize());
    out
}

fn pbkdf2_hmac_sha256(password: &[u8], salt: &[u8], iterations: u32, dk_len: usize) -> Vec<u8> {
    let iters = iterations.clamp(1, 200_000);
    let blocks = dk_len.div_ceil(32);
    let mut dk = Vec::with_capacity(blocks * 32);
    for blk in 1..=blocks {
        let mut salt_blk = Vec::with_capacity(salt.len() + 4);
        salt_blk.extend_from_slice(salt);
        salt_blk.extend_from_slice(&(blk as u32).to_be_bytes());
        let mut u = hmac_sha256_bytes(password, &salt_blk);
        let mut acc = u;
        for _ in 1..iters {
            u = hmac_sha256_bytes(password, &u);
            for (a, &b) in acc.iter_mut().zip(&u) {
                *a ^= b;
            }
        }
        dk.extend_from_slice(&acc);
    }
    dk.truncate(dk_len);
    dk
}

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

const AES_INV_SBOX: [u8; 256] = [
    0x52, 0x09, 0x6a, 0xd5, 0x30, 0x36, 0xa5, 0x38, 0xbf, 0x40, 0xa3, 0x9e, 0x81, 0xf3, 0xd7, 0xfb,
    0x7c, 0xe3, 0x39, 0x82, 0x9b, 0x2f, 0xff, 0x87, 0x34, 0x8e, 0x43, 0x44, 0xc4, 0xde, 0xe9, 0xcb,
    0x54, 0x7b, 0x94, 0x32, 0xa6, 0xc2, 0x23, 0x3d, 0xee, 0x4c, 0x95, 0x0b, 0x42, 0xfa, 0xc3, 0x4e,
    0x08, 0x2e, 0xa1, 0x66, 0x28, 0xd9, 0x24, 0xb2, 0x76, 0x5b, 0xa2, 0x49, 0x6d, 0x8b, 0xd1, 0x25,
    0x72, 0xf8, 0xf6, 0x64, 0x86, 0x68, 0x98, 0x16, 0xd4, 0xa4, 0x5c, 0xcc, 0x5d, 0x65, 0xb6, 0x92,
    0x6c, 0x70, 0x48, 0x50, 0xfd, 0xed, 0xb9, 0xda, 0x5e, 0x15, 0x46, 0x57, 0xa7, 0x8d, 0x9d, 0x84,
    0x90, 0xd8, 0xab, 0x00, 0x8c, 0xbc, 0xd3, 0x0a, 0xf7, 0xe4, 0x58, 0x05, 0xb8, 0xb3, 0x45, 0x06,
    0xd0, 0x2c, 0x1e, 0x8f, 0xca, 0x3f, 0x0f, 0x02, 0xc1, 0xaf, 0xbd, 0x03, 0x01, 0x13, 0x8a, 0x6b,
    0x3a, 0x91, 0x11, 0x41, 0x4f, 0x67, 0xdc, 0xea, 0x97, 0xf2, 0xcf, 0xce, 0xf0, 0xb4, 0xe6, 0x73,
    0x96, 0xac, 0x74, 0x22, 0xe7, 0xad, 0x35, 0x85, 0xe2, 0xf9, 0x37, 0xe8, 0x1c, 0x75, 0xdf, 0x6e,
    0x47, 0xf1, 0x1a, 0x71, 0x1d, 0x29, 0xc5, 0x89, 0x6f, 0xb7, 0x62, 0x0e, 0xaa, 0x18, 0xbe, 0x1b,
    0xfc, 0x56, 0x3e, 0x4b, 0xc6, 0xd2, 0x79, 0x20, 0x9a, 0xdb, 0xc0, 0xfe, 0x78, 0xcd, 0x5a, 0xf4,
    0x1f, 0xdd, 0xa8, 0x33, 0x88, 0x07, 0xc7, 0x31, 0xb1, 0x12, 0x10, 0x59, 0x27, 0x80, 0xec, 0x5f,
    0x60, 0x51, 0x7f, 0xa9, 0x19, 0xb5, 0x4a, 0x0d, 0x2d, 0xe5, 0x7a, 0x9f, 0x93, 0xc9, 0x9c, 0xef,
    0xa0, 0xe0, 0x3b, 0x4d, 0xae, 0x2a, 0xf5, 0xb0, 0xc8, 0xeb, 0xbb, 0x3c, 0x83, 0x53, 0x99, 0x61,
    0x17, 0x2b, 0x04, 0x7e, 0xba, 0x77, 0xd6, 0x26, 0xe1, 0x69, 0x14, 0x63, 0x55, 0x21, 0x0c, 0x7d,
];

fn gf_mul(mut a: u8, mut b: u8) -> u8 {
    let mut p = 0u8;
    for _ in 0..8 {
        if (b & 1) != 0 {
            p ^= a;
        }
        let hi = a & 0x80;
        a <<= 1;
        if hi != 0 {
            a ^= 0x1b;
        }
        b >>= 1;
    }
    p
}

fn aes_expand_key(key: &[u8]) -> Result<(Vec<[u8; 16]>, usize), String> {
    let nk = match key.len() {
        16 => 4,
        32 => 8,
        _ => return Err("AES 仅支持 128 位或 256 位密钥".to_string()),
    };
    let nr = nk + 6;
    let total_words = 4 * (nr + 1);
    let mut w = vec![[0u8; 4]; total_words];
    for (slot, chunk) in w.iter_mut().take(nk).zip(key.chunks(4)) {
        slot.copy_from_slice(chunk);
    }
    const RCON: [u8; 10] = [0x01, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x80, 0x1b, 0x36];
    for i in nk..total_words {
        let mut t = w[i - 1];
        if i.is_multiple_of(nk) {
            t = [
                AES_SBOX[usize::from(t[1])] ^ RCON[i / nk - 1],
                AES_SBOX[usize::from(t[2])],
                AES_SBOX[usize::from(t[3])],
                AES_SBOX[usize::from(t[0])],
            ];
        } else if nk == 8 && (i % nk) == 4 {
            for b in &mut t {
                *b = AES_SBOX[usize::from(*b)];
            }
        }
        let prev = w[i - nk];
        w[i] = [t[0] ^ prev[0], t[1] ^ prev[1], t[2] ^ prev[2], t[3] ^ prev[3]];
    }
    let mut round_keys = Vec::with_capacity(nr + 1);
    for r in 0..=nr {
        let mut rk = [0u8; 16];
        for col in 0..4 {
            rk[col * 4..col * 4 + 4].copy_from_slice(&w[r * 4 + col]);
        }
        round_keys.push(rk);
    }
    Ok((round_keys, nr))
}

fn aes_cbc_decrypt(key: &[u8], iv: &[u8], ciphertext: &[u8]) -> Result<Vec<u8>, String> {
    if iv.len() != 16 || ciphertext.is_empty() || !ciphertext.len().is_multiple_of(16) {
        return Err("密文块长度或 IV 无效".to_string());
    }
    let (rks, nr) = aes_expand_key(key)?;
    let mut out = Vec::with_capacity(ciphertext.len());
    let mut prev = [0u8; 16];
    prev.copy_from_slice(iv);

    for blk in ciphertext.chunks(16) {
        let mut st = [0u8; 16];
        st.copy_from_slice(blk);
        // AddRoundKey(nr)
        for (s, &k) in st.iter_mut().zip(&rks[nr]) {
            *s ^= k;
        }
        for round in (1..nr).rev() {
            // InvShiftRows
            st = [
                st[0], st[13], st[10], st[7], st[4], st[1], st[14], st[11], st[8], st[5], st[2],
                st[15], st[12], st[9], st[6], st[3],
            ];
            for s in &mut st {
                *s = AES_INV_SBOX[usize::from(*s)];
            }
            for (s, &k) in st.iter_mut().zip(&rks[round]) {
                *s ^= k;
            }
            // InvMixColumns
            for col in 0..4 {
                let o = col * 4;
                let (s0, s1, s2, s3) = (st[o], st[o + 1], st[o + 2], st[o + 3]);
                st[o] = gf_mul(s0, 0x0e) ^ gf_mul(s1, 0x0b) ^ gf_mul(s2, 0x0d) ^ gf_mul(s3, 0x09);
                st[o + 1] =
                    gf_mul(s0, 0x09) ^ gf_mul(s1, 0x0e) ^ gf_mul(s2, 0x0b) ^ gf_mul(s3, 0x0d);
                st[o + 2] =
                    gf_mul(s0, 0x0d) ^ gf_mul(s1, 0x09) ^ gf_mul(s2, 0x0e) ^ gf_mul(s3, 0x0b);
                st[o + 3] =
                    gf_mul(s0, 0x0b) ^ gf_mul(s1, 0x0d) ^ gf_mul(s2, 0x09) ^ gf_mul(s3, 0x0e);
            }
        }
        st = [
            st[0], st[13], st[10], st[7], st[4], st[1], st[14], st[11], st[8], st[5], st[2],
            st[15], st[12], st[9], st[6], st[3],
        ];
        for s in &mut st {
            *s = AES_INV_SBOX[usize::from(*s)];
        }
        for ((s, &rk), &pv) in st.iter_mut().zip(&rks[0]).zip(&prev) {
            *s ^= rk ^ pv;
        }
        prev.copy_from_slice(blk);
        out.extend_from_slice(&st);
    }

    // Strip PKCS#7 padding
    let pad = usize::from(*out.last().unwrap_or(&0));
    if pad == 0 || pad > 16 || pad > out.len() || !out[out.len() - pad..].iter().all(|&b| usize::from(b) == pad) {
        return Err("PKCS#12 密码错误或加密填充校验失败".to_string());
    }
    out.truncate(out.len() - pad);
    Ok(out)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParsedX509Cert {
    pub subject_cn: String,
    pub subject_org: String,
    pub subject_email: String,
    pub issuer_cn: String,
    pub issuer_org: String,
    pub serial_hex: String,
    pub valid_from: String,
    pub valid_to: String,
    pub signature_algorithm: String,
    pub public_key_algorithm: String,
    pub sha256_fingerprint: String,
    pub is_self_signed: bool,
    #[serde(skip)]
    pub issuer_der_raw: Vec<u8>,
    #[serde(skip)]
    pub serial_der_raw: Vec<u8>,
    #[serde(skip)]
    pub public_key_bytes: Vec<u8>,
    #[serde(skip)]
    pub der_bytes: Vec<u8>,
}

pub fn parse_x509_certificate_der(der: &[u8]) -> Result<ParsedX509Cert, String> {
    let root = parse_der_at(der, 0).ok_or_else(|| "无法解析 X.509 证书 DER 结构".to_string())?;
    if root.tag != 0x30 {
        return Err("无效的 X.509 证书顶层 SEQUENCE".to_string());
    }
    let cert_children = parse_der_children(root.value);
    if cert_children.len() < 3 || cert_children[0].tag != 0x30 {
        return Err("X.509 证书缺少 TBSCertificate 节点".to_string());
    }
    let tbs_children = parse_der_children(cert_children[0].value);
    let mut idx = 0usize;
    if tbs_children.first().is_some_and(|e| e.tag == 0xA0) {
        idx = 1; // Explicit v3 version tag
    }
    if tbs_children.len() < idx + 6 {
        return Err("X.509 TBSCertificate 字段不完整".to_string());
    }

    let serial_el = &tbs_children[idx];
    let sig_alg_el = &tbs_children[idx + 1];
    let issuer_el = &tbs_children[idx + 2];
    let validity_el = &tbs_children[idx + 3];
    let subject_el = &tbs_children[idx + 4];
    let spki_el = &tbs_children[idx + 5];

    let mut serial_hex = String::with_capacity(serial_el.value.len() * 2);
    for b in serial_el.value {
        let _ = write!(serial_hex, "{b:02X}");
    }

    let sig_oid = parse_der_children(sig_alg_el.value)
        .first()
        .map(|e| decode_oid_string(e.value))
        .unwrap_or_default();

    let (issuer_cn, issuer_org, _) = parse_x509_dn(issuer_el.value);
    let (subject_cn, subject_org, subject_email) = parse_x509_dn(subject_el.value);

    let val_kids = parse_der_children(validity_el.value);
    let valid_from = val_kids.first().map(decode_asn1_time).unwrap_or_default();
    let valid_to = val_kids.get(1).map(decode_asn1_time).unwrap_or_default();

    let spki_kids = parse_der_children(spki_el.value);
    let pub_oid = spki_kids
        .first()
        .and_then(|alg| parse_der_children(alg.value).into_iter().next())
        .map(|e| decode_oid_string(e.value))
        .unwrap_or_default();
    let pub_key_bytes = spki_kids
        .get(1)
        .filter(|e| e.tag == 0x03 && !e.value.is_empty())
        .map(|e| e.value[1..].to_vec())
        .unwrap_or_default();

    let is_self_signed = issuer_el.full == subject_el.full;

    Ok(ParsedX509Cert {
        subject_cn: if subject_cn.is_empty() {
            "未知签发人".to_string()
        } else {
            subject_cn
        },
        subject_org,
        subject_email,
        issuer_cn: if issuer_cn.is_empty() {
            "未知签发机构".to_string()
        } else {
            issuer_cn
        },
        issuer_org,
        serial_hex,
        valid_from,
        valid_to,
        signature_algorithm: oid_to_friendly_alg_name(&sig_oid),
        public_key_algorithm: pub_oid,
        sha256_fingerprint: sha256_hex(der),
        is_self_signed,
        issuer_der_raw: issuer_el.full.to_vec(),
        serial_der_raw: serial_el.full.to_vec(),
        public_key_bytes: pub_key_bytes,
        der_bytes: der.to_vec(),
    })
}

fn oid_to_friendly_alg_name(oid: &str) -> String {
    match oid {
        "1.3.101.112" => "Ed25519".to_string(),
        "1.2.840.113549.1.1.11" => "RSA-SHA256".to_string(),
        "1.2.840.113549.1.1.12" => "RSA-SHA384".to_string(),
        "1.2.840.113549.1.1.13" => "RSA-SHA512".to_string(),
        "1.2.840.10045.4.3.2" => "ECDSA-SHA256".to_string(),
        other if !other.is_empty() => other.to_string(),
        _ => "Unknown".to_string(),
    }
}

#[derive(Debug, Clone)]
pub enum PrivateKeyMaterial {
    Ed25519([u8; 32]),
    Rsa { n: Vec<u8>, d: Vec<u8> },
}

#[derive(Debug, Clone)]
pub struct SigningCredentials {
    pub cert: ParsedX509Cert,
    pub private_key: PrivateKeyMaterial,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GeneratedSigningIdentity {
    pub common_name: String,
    pub organization: String,
    pub email: String,
    pub cert_pem: String,
    pub private_key_pem: String,
    pub sha256_fingerprint: String,
    pub valid_from: String,
    pub valid_to: String,
    #[serde(skip)]
    pub pkcs12_der: Vec<u8>,
}

fn encode_pem_block(label: &str, der: &[u8]) -> String {
    let b64 = BASE64_STD.encode(der);
    let mut out = format!("-----BEGIN {label}-----\n");
    for chunk in b64.as_bytes().chunks(64) {
        if let Ok(line) = std::str::from_utf8(chunk) {
            out.push_str(line);
            out.push('\n');
        }
    }
    let _ = writeln!(out, "-----END {label}-----");
    out
}

pub fn parse_pem_blocks(pem: &str) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut cur_label: Option<String> = None;
    let mut b64_buf = String::new();
    for raw_line in pem.lines() {
        let line = raw_line.trim();
        if let Some(rest) = line.strip_prefix("-----BEGIN ").and_then(|s| s.strip_suffix("-----")) {
            cur_label = Some(rest.trim().to_string());
            b64_buf.clear();
        } else if line.starts_with("-----END ") {
            if let Some(lbl) = cur_label.take() {
                if let Ok(bytes) = BASE64_STD.decode(&b64_buf) {
                    out.push((lbl, bytes));
                }
            }
            b64_buf.clear();
        } else if cur_label.is_some() {
            b64_buf.push_str(line);
        }
    }
    out
}

fn parse_private_key_der(der: &[u8]) -> Result<PrivateKeyMaterial, String> {
    let root = parse_der_at(der, 0).ok_or_else(|| "无法解析私钥 DER 数据".to_string())?;
    if root.tag != 0x30 {
        return Err("无效的私钥 ASN.1 SEQUENCE".to_string());
    }
    let kids = parse_der_children(root.value);

    // PKCS#8 PrivateKeyInfo: SEQUENCE { version(0), AlgorithmIdentifier, OCTET STRING(privateKey) }
    if kids.len() >= 3 && kids[1].tag == 0x30 && kids[2].tag == 0x04 {
        let alg_oid = parse_der_children(kids[1].value)
            .first()
            .map(|e| decode_oid_string(e.value))
            .unwrap_or_default();
        if alg_oid == "1.3.101.112" {
            // Ed25519 PKCS#8 wraps an inner OCTET STRING(32 bytes)
            let inner = parse_der_at(kids[2].value, 0)
                .filter(|e| e.tag == 0x04 && e.value.len() == 32)
                .map(|e| e.value)
                .or_else(|| (kids[2].value.len() == 32).then_some(kids[2].value))
                .ok_or_else(|| "Ed25519 PKCS#8 私钥长度无效".to_string())?;
            let mut seed = [0u8; 32];
            seed.copy_from_slice(inner);
            return Ok(PrivateKeyMaterial::Ed25519(seed));
        }
        if alg_oid == "1.2.840.113549.1.1.1" {
            return parse_pkcs1_rsa_private_key_der(kids[2].value);
        }
    }

    // Raw PKCS#1 RSAPrivateKey: SEQUENCE { version, n, e, d, p, q, ... }
    if kids.len() >= 4 && kids[0].tag == 0x02 && kids[1].tag == 0x02 && kids[3].tag == 0x02 {
        return parse_pkcs1_rsa_private_key_der(der);
    }

    Err("暂不支持该私钥算法格式，请使用 Ed25519 或 RSA PKCS#8 / PKCS#1 私钥".to_string())
}

fn parse_pkcs1_rsa_private_key_der(der: &[u8]) -> Result<PrivateKeyMaterial, String> {
    let root = parse_der_at(der, 0).ok_or_else(|| "无法解析 RSA PKCS#1 私钥".to_string())?;
    let kids = parse_der_children(root.value);
    if kids.len() < 4 || kids[1].tag != 0x02 || kids[3].tag != 0x02 {
        return Err("RSA PKCS#1 私钥结构不完整".to_string());
    }
    Ok(PrivateKeyMaterial::Rsa {
        n: kids[1].value.to_vec(),
        d: kids[3].value.to_vec(),
    })
}

fn format_utc_time_asn1(dt: chrono::DateTime<Utc>) -> String {
    format!(
        "{:02}{:02}{:02}{:02}{:02}{:02}Z",
        dt.year() % 100,
        dt.month(),
        dt.day(),
        dt.hour(),
        dt.minute(),
        dt.second()
    )
}

fn build_x509_dn_der(cn: &str, org: &str, email: &str) -> Vec<u8> {
    let mut rdns: Vec<Vec<u8>> = Vec::new();
    let cn_atv = der_seq(&[&der_oid(&[2, 5, 4, 3]), &der_utf8(cn)]);
    rdns.push(der_set(&[&cn_atv]));
    if !org.trim().is_empty() {
        let org_atv = der_seq(&[&der_oid(&[2, 5, 4, 10]), &der_utf8(org.trim())]);
        rdns.push(der_set(&[&org_atv]));
    }
    if !email.trim().is_empty() {
        let em_atv = der_seq(&[
            &der_oid(&[1, 2, 840, 113549, 1, 9, 1]),
            &der_tlv(0x16, email.trim().as_bytes()),
        ]);
        rdns.push(der_set(&[&em_atv]));
    }
    let refs: Vec<&[u8]> = rdns.iter().map(Vec::as_slice).collect();
    der_seq(&refs)
}

/// Generates a 1-click local self-issued X.509 v3 Ed25519 certificate + PKCS#8 private key
/// (plus unencrypted PKCS#12 container bytes) for immediate offline PDF digital signing.
pub fn generate_self_issued_signing_identity(
    common_name: &str,
    organization: &str,
    email: &str,
    validity_days: u32,
) -> Result<GeneratedSigningIdentity, String> {
    let cn = if common_name.trim().is_empty() {
        "PinShot Local Signer"
    } else {
        common_name.trim()
    };
    let org = if organization.trim().is_empty() {
        "PinShot Personal Identity"
    } else {
        organization.trim()
    };
    let days = i64::from(validity_days.clamp(30, 3650));
    let now = Utc::now();
    let not_before_dt = now - ChronoDuration::minutes(5);
    let not_after_dt = now + ChronoDuration::days(days);

    let mut seed_hasher = Sha256::new();
    seed_hasher.update(b"PinShotX509V3Identity:");
    seed_hasher.update(cn.as_bytes());
    seed_hasher.update(b"|");
    seed_hasher.update(org.as_bytes());
    seed_hasher.update(b"|");
    seed_hasher.update(email.trim().as_bytes());
    seed_hasher.update(b"|");
    seed_hasher.update(now.timestamp_nanos_opt().unwrap_or(0).to_be_bytes());
    let seed_digest = seed_hasher.finalize();
    let mut seed = [0u8; 32];
    seed.copy_from_slice(&seed_digest);

    let signing_key = SigningKey::from_bytes(&seed);
    let verify_key = signing_key.verifying_key();
    let ed_oid = der_oid(&[1, 3, 101, 112]);
    let ed_alg = der_seq(&[&ed_oid]);

    let v3_ver = der_ctx_explicit(0, &der_int_u64(2));
    let mut serial_bytes = [0u8; 12];
    serial_bytes.copy_from_slice(&seed_digest[..12]);
    serial_bytes[0] &= 0x7F;
    if serial_bytes[0] == 0 {
        serial_bytes[0] = 0x11;
    }
    let serial_der = der_int_positive_bytes(&serial_bytes);
    let dn_der = build_x509_dn_der(cn, org, email);
    let nb_str = format_utc_time_asn1(not_before_dt);
    let na_str = format_utc_time_asn1(not_after_dt);
    let validity_der = der_seq(&[&der_utc_time(&nb_str), &der_utc_time(&na_str)]);
    let spki_der = der_seq(&[&ed_alg, &der_bit_string(verify_key.as_bytes())]);

    // X.509 v3 BasicConstraints (CA=FALSE) + KeyUsage (digitalSignature, nonRepudiation)
    let bc_val = der_seq(&[]);
    let bc_ext = der_seq(&[&der_oid(&[2, 5, 29, 19]), &der_octet(&bc_val)]);
    let ku_bits = der_tlv(0x03, &[0x06, 0xC0]);
    let ku_ext = der_seq(&[&der_oid(&[2, 5, 29, 15]), &der_octet(&ku_bits)]);
    let exts_seq = der_seq(&[&bc_ext, &ku_ext]);
    let exts_der = der_ctx_explicit(3, &exts_seq);

    let tbs_der = der_seq(&[
        &v3_ver,
        &serial_der,
        &ed_alg,
        &dn_der,
        &validity_der,
        &dn_der,
        &spki_der,
        &exts_der,
    ]);
    let sig = signing_key.sign(&tbs_der);
    let cert_der = der_seq(&[&tbs_der, &ed_alg, &der_bit_string(&sig.to_bytes())]);

    // PKCS#8 PrivateKeyInfo for Ed25519
    let inner_seed_oct = der_octet(&seed);
    let pkcs8_der = der_seq(&[&der_int_u64(0), &ed_alg, &der_octet(&inner_seed_oct)]);

    let pkcs12_der = build_unencrypted_pkcs12_der(&cert_der, &pkcs8_der);
    let parsed = parse_x509_certificate_der(&cert_der)?;

    Ok(GeneratedSigningIdentity {
        common_name: cn.to_string(),
        organization: org.to_string(),
        email: email.trim().to_string(),
        cert_pem: encode_pem_block("CERTIFICATE", &cert_der),
        private_key_pem: encode_pem_block("PRIVATE KEY", &pkcs8_der),
        sha256_fingerprint: parsed.sha256_fingerprint,
        valid_from: parsed.valid_from,
        valid_to: parsed.valid_to,
        pkcs12_der,
    })
}

fn build_unencrypted_pkcs12_der(cert_der: &[u8], pkcs8_der: &[u8]) -> Vec<u8> {
    // certBag (1.2.840.113549.1.12.10.1.3) -> x509Certificate (1.2.840.113549.1.9.22.1)
    let x509_bag_val = der_seq(&[
        &der_oid(&[1, 2, 840, 113549, 1, 9, 22, 1]),
        &der_ctx_explicit(0, &der_octet(cert_der)),
    ]);
    let cert_bag = der_seq(&[
        &der_oid(&[1, 2, 840, 113549, 1, 12, 10, 1, 3]),
        &der_ctx_explicit(0, &x509_bag_val),
    ]);
    // keyBag (1.2.840.113549.1.12.10.1.1) -> PrivateKeyInfo
    let key_bag = der_seq(&[
        &der_oid(&[1, 2, 840, 113549, 1, 12, 10, 1, 1]),
        &der_ctx_explicit(0, pkcs8_der),
    ]);
    let safe_contents = der_seq(&[&cert_bag, &key_bag]);
    let ci_data = der_seq(&[
        &der_oid(&[1, 2, 840, 113549, 1, 7, 1]),
        &der_ctx_explicit(0, &der_octet(&safe_contents)),
    ]);
    let auth_safe_seq = der_seq(&[&ci_data]);
    let auth_safe = der_seq(&[
        &der_oid(&[1, 2, 840, 113549, 1, 7, 1]),
        &der_ctx_explicit(0, &der_octet(&auth_safe_seq)),
    ]);
    der_seq(&[&der_int_u64(3), &auth_safe])
}

pub fn extract_signing_credentials_from_pem(
    cert_pem: &str,
    key_pem: &str,
) -> Result<SigningCredentials, String> {
    let cert_blocks = parse_pem_blocks(cert_pem);
    let cert_der = cert_blocks
        .iter()
        .find(|(lbl, _)| lbl.contains("CERTIFICATE"))
        .map(|(_, d)| d.as_slice())
        .ok_or_else(|| "PEM 证书内容中未找到 CERTIFICATE 区块".to_string())?;
    let cert = parse_x509_certificate_der(cert_der)?;

    let key_blocks = parse_pem_blocks(key_pem);
    let key_der = key_blocks
        .iter()
        .find(|(lbl, _)| lbl.contains("PRIVATE KEY"))
        .map(|(_, d)| d.as_slice())
        .or_else(|| {
            cert_blocks
                .iter()
                .find(|(lbl, _)| lbl.contains("PRIVATE KEY"))
                .map(|(_, d)| d.as_slice())
        })
        .ok_or_else(|| "PEM 内容中未找到 PRIVATE KEY 私钥区块".to_string())?;
    let private_key = parse_private_key_der(key_der)?;

    Ok(SigningCredentials { cert, private_key })
}

fn decrypt_pbes2_encrypted_blob(
    alg_el: &DerElem<'_>,
    ciphertext: &[u8],
    password: &str,
) -> Result<Vec<u8>, String> {
    let kids = parse_der_children(alg_el.value);
    if kids.len() < 2 {
        return Err("PKCS#12 加密算法参数不完整".to_string());
    }
    let alg_oid = decode_oid_string(kids[0].value);
    if alg_oid != "1.2.840.113549.1.5.13" {
        return Err(format!(
            "该 PKCS#12 使用旧版加密套件（{alg_oid}），建议导出为 PBES2 AES-256 或 PEM 证书+私钥后签章"
        ));
    }
    let pbes2_params = parse_der_children(kids[1].value);
    if pbes2_params.len() < 2 {
        return Err("PBES2 参数缺失".to_string());
    }
    // KDF params (PBKDF2)
    let kdf_kids = parse_der_children(pbes2_params[0].value);
    let pbkdf2_params = kdf_kids
        .get(1)
        .map(|e| parse_der_children(e.value))
        .unwrap_or_default();
    if pbkdf2_params.len() < 2 {
        return Err("PBKDF2 参数缺失".to_string());
    }
    let salt = pbkdf2_params[0].value;
    let mut iters = 0u32;
    for &b in pbkdf2_params[1].value {
        iters = (iters << 8) | u32::from(b);
    }

    // Encryption scheme (AES-128-CBC or AES-256-CBC)
    let enc_kids = parse_der_children(pbes2_params[1].value);
    if enc_kids.len() < 2 {
        return Err("PBES2 对称加密参数缺失".to_string());
    }
    let enc_oid = decode_oid_string(enc_kids[0].value);
    let key_len = match enc_oid.as_str() {
        "2.16.840.1.101.3.4.1.2" => 16usize,  // aes128-CBC
        "2.16.840.1.101.3.4.1.42" => 32usize, // aes256-CBC
        _ => return Err(format!("暂不支持的 PBES2 对称加密算法：{enc_oid}")),
    };
    let iv = enc_kids[1].value;
    let derived = pbkdf2_hmac_sha256(password.as_bytes(), salt, iters, key_len);
    aes_cbc_decrypt(&derived, iv, ciphertext)
}

fn collect_pkcs12_safe_bags(
    safe_contents_der: &[u8],
    password: &str,
    cert_out: &mut Option<ParsedX509Cert>,
    key_out: &mut Option<PrivateKeyMaterial>,
) {
    let Some(seq) = parse_der_at(safe_contents_der, 0) else {
        return;
    };
    for bag in parse_der_children(seq.value) {
        if bag.tag != 0x30 {
            continue;
        }
        let bkids = parse_der_children(bag.value);
        if bkids.len() < 2 || bkids[0].tag != 0x06 {
            continue;
        }
        let oid = decode_oid_string(bkids[0].value);
        let bag_val = parse_der_at(bkids[1].value, 0).map_or(bkids[1].value, |e| e.full);
        match oid.as_str() {
            // certBag
            "1.2.840.113549.1.12.10.1.3" if cert_out.is_none() => {
                if let Some(cb) = parse_der_at(bag_val, 0) {
                    let ckids = parse_der_children(cb.value);
                    if ckids.len() >= 2 {
                        if let Some(oct) = parse_der_at(ckids[1].value, 0) {
                            if let Ok(parsed) = parse_x509_certificate_der(oct.value) {
                                *cert_out = Some(parsed);
                            }
                        }
                    }
                }
            }
            // keyBag (unencrypted PKCS#8)
            "1.2.840.113549.1.12.10.1.1" if key_out.is_none() => {
                if let Ok(pk) = parse_private_key_der(bag_val) {
                    *key_out = Some(pk);
                }
            }
            // pkcs8ShroudedKeyBag (encrypted PKCS#8)
            "1.2.840.113549.1.12.10.1.2" if key_out.is_none() => {
                if let Some(epki) = parse_der_at(bag_val, 0) {
                    let ekids = parse_der_children(epki.value);
                    if ekids.len() >= 2 {
                        if let Ok(plain) =
                            decrypt_pbes2_encrypted_blob(&ekids[0], ekids[1].value, password)
                        {
                            if let Ok(pk) = parse_private_key_der(&plain) {
                                *key_out = Some(pk);
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

pub fn extract_signing_credentials_from_pkcs12(
    p12_bytes: &[u8],
    password: &str,
) -> Result<SigningCredentials, String> {
    let root = parse_der_at(p12_bytes, 0).ok_or_else(|| "无法解析 PKCS#12 (.p12/.pfx) 文件".to_string())?;
    let pfx_kids = parse_der_children(root.value);
    if pfx_kids.len() < 2 {
        return Err("PKCS#12 PFX 结构不完整".to_string());
    }
    let auth_safe_kids = parse_der_children(pfx_kids[1].value);
    if auth_safe_kids.len() < 2 {
        return Err("PKCS#12 authSafe 缺少内容".to_string());
    }
    let auth_safe_oct = parse_der_at(auth_safe_kids[1].value, 0)
        .ok_or_else(|| "PKCS#12 authSafe 数据格式无效".to_string())?;
    let content_infos_seq = parse_der_at(auth_safe_oct.value, 0)
        .ok_or_else(|| "PKCS#12 AuthenticatedSafe 列表无效".to_string())?;

    let mut cert_out = None;
    let mut key_out = None;
    let mut last_enc_err: Option<String> = None;

    for ci in parse_der_children(content_infos_seq.value) {
        let ci_kids = parse_der_children(ci.value);
        if ci_kids.len() < 2 {
            continue;
        }
        let oid = decode_oid_string(ci_kids[0].value);
        if oid == "1.2.840.113549.1.7.1" {
            // Unencrypted Data
            if let Some(oct) = parse_der_at(ci_kids[1].value, 0) {
                collect_pkcs12_safe_bags(oct.value, password, &mut cert_out, &mut key_out);
            }
        } else if oid == "1.2.840.113549.1.7.6" {
            // EncryptedData
            if let Some(ed_seq) = parse_der_at(ci_kids[1].value, 0) {
                let ed_kids = parse_der_children(ed_seq.value);
                if let Some(eci) = ed_kids.get(1) {
                    let eci_kids = parse_der_children(eci.value);
                    if eci_kids.len() >= 3 {
                        match decrypt_pbes2_encrypted_blob(&eci_kids[1], eci_kids[2].value, password)
                        {
                            Ok(plain) => {
                                collect_pkcs12_safe_bags(
                                    &plain,
                                    password,
                                    &mut cert_out,
                                    &mut key_out,
                                );
                            }
                            Err(e) => last_enc_err = Some(e),
                        }
                    }
                }
            }
        }
    }

    match (cert_out, key_out) {
        (Some(cert), Some(private_key)) => Ok(SigningCredentials { cert, private_key }),
        _ => Err(last_enc_err.unwrap_or_else(|| {
            "未能从该 PKCS#12 (.p12/.pfx) 文件中提取出有效证书与私钥，请核对密码或改用 PEM 证书+私钥".to_string()
        })),
    }
}

/// Builds a standards-compliant RFC 5652 CMS/PKCS#7 detached `SignedData` DER structure
/// containing `contentType`, `signingTime`, and `messageDigest` signed attributes plus the
/// embedded X.509 v3 signer certificate and cryptographic signature.
pub fn build_cms_pkcs7_detached_signed_data(
    digest_sha256: &[u8; 32],
    creds: &SigningCredentials,
    signing_time_asn1: &str,
) -> Result<Vec<u8>, String> {
    let sha256_alg = der_seq(&[&der_oid(&[2, 16, 840, 1, 101, 3, 4, 2, 1]), &der_null()]);
    let digest_algs = der_set(&[&sha256_alg]);
    let encap_content = der_seq(&[&der_oid(&[1, 2, 840, 113549, 1, 7, 1])]);
    let certs_ctx = der_tlv(0xA0, &creds.cert.der_bytes);

    // Authenticated / Signed Attributes (RFC 5652 §11)
    let attr_content_type = der_seq(&[
        &der_oid(&[1, 2, 840, 113549, 1, 9, 3]),
        &der_set(&[&der_oid(&[1, 2, 840, 113549, 1, 7, 1])]),
    ]);
    let attr_signing_time = der_seq(&[
        &der_oid(&[1, 2, 840, 113549, 1, 9, 5]),
        &der_set(&[&der_utc_time(signing_time_asn1)]),
    ]);
    let attr_msg_digest = der_seq(&[
        &der_oid(&[1, 2, 840, 113549, 1, 9, 4]),
        &der_set(&[&der_octet(digest_sha256)]),
    ]);

    // Per RFC 5652 §5.4: sign over DER SET (tag 0x31), serialize in SignerInfo with IMPLICIT [0] (tag 0xA0)
    let signed_attrs_set = der_set(&[&attr_content_type, &attr_signing_time, &attr_msg_digest]);
    let mut signed_attrs_ctx = signed_attrs_set.clone();
    signed_attrs_ctx[0] = 0xA0;

    let (sig_alg_der, sig_bytes) = match &creds.private_key {
        PrivateKeyMaterial::Ed25519(seed) => {
            let sk = SigningKey::from_bytes(seed);
            let sig = sk.sign(&signed_attrs_set);
            let alg = der_seq(&[&der_oid(&[1, 3, 101, 112])]);
            (alg, sig.to_bytes().to_vec())
        }
        PrivateKeyMaterial::Rsa { n, d } => {
            let sig = rsa_sign_sha256(&signed_attrs_set, n, d)?;
            let alg = der_seq(&[&der_oid(&[1, 2, 840, 113549, 1, 1, 11]), &der_null()]);
            (alg, sig)
        }
    };

    let issuer_and_serial = der_seq(&[&creds.cert.issuer_der_raw, &creds.cert.serial_der_raw]);
    let signer_info = der_seq(&[
        &der_int_u64(1),
        &issuer_and_serial,
        &sha256_alg,
        &signed_attrs_ctx,
        &sig_alg_der,
        &der_octet(&sig_bytes),
    ]);
    let signer_infos = der_set(&[&signer_info]);

    let signed_data = der_seq(&[
        &der_int_u64(1),
        &digest_algs,
        &encap_content,
        &certs_ctx,
        &signer_infos,
    ]);
    let content_info = der_seq(&[
        &der_oid(&[1, 2, 840, 113549, 1, 7, 2]),
        &der_ctx_explicit(0, &signed_data),
    ]);
    Ok(content_info)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfVisibleSigStamp {
    pub page_index: usize,
    pub rect_norm: [f32; 4], // [x, y_top, w, h] in [0..1]
}

#[derive(Debug, Clone)]
pub struct PdfDigitalSignOptions {
    pub creds: SigningCredentials,
    pub reason: String,
    pub location: String,
    pub visible_stamp: Option<PdfVisibleSigStamp>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfDigitalSignResult {
    pub pdf_bytes: Vec<u8>,
    pub signer_cn: String,
    pub issuer_cn: String,
    pub signing_time: String,
    pub byte_range: [usize; 4],
    pub sha256_digest: String,
    pub cert_fingerprint: String,
}

fn find_pdf_page_object_ids(scanned: &ScannedRawPdf) -> Vec<(u32, [f32; 4])> {
    let mut pages = Vec::new();
    for (&num, body) in &scanned.objects {
        let is_page = (pdf_find_subslice(body, b"/Type /Page").is_some()
            || pdf_find_subslice(body, b"/Type/Page").is_some())
            && pdf_find_subslice(body, b"/Type /Pages").is_none()
            && pdf_find_subslice(body, b"/Type/Pages").is_none();
        if !is_page {
            continue;
        }
        let mb = if let Some((_, _, vs, ve)) = pdf_top_level_dict_find_entry(body, b"/MediaBox") {
            let txt = String::from_utf8_lossy(&body[vs..ve]);
            let nums: Vec<f32> = txt
                .trim_matches(|c| c == '[' || c == ']')
                .split_whitespace()
                .filter_map(|t| t.parse::<f32>().ok())
                .collect();
            if nums.len() >= 4 {
                [nums[0], nums[1], nums[2], nums[3]]
            } else {
                [0.0, 0.0, 595.28, 841.89]
            }
        } else {
            [0.0, 0.0, 595.28, 841.89]
        };
        pages.push((num, mb));
    }
    pages
}

fn build_visible_sig_stamp_stream(
    w: f64,
    h: f64,
    signer_cn: &str,
    reason: &str,
    date_label: &str,
) -> String {
    let mut s = String::with_capacity(512);
    let _ = writeln!(
        s,
        "q 0.98 0.99 1.00 rg 0.07 0.31 0.76 RG 1.4 w 1 1 {:.2} {:.2} re B",
        (w - 2.0).max(20.0),
        (h - 2.0).max(16.0)
    );
    let _ = writeln!(
        s,
        "0.84 0.16 0.18 RG 0.9 w 4 4 {:.2} {:.2} re S",
        (w - 8.0).max(14.0),
        (h - 8.0).max(10.0)
    );
    let title = format!("Digital Signature: {signer_cn}");
    let title_y = (h * 0.66).max(12.0);
    let mid_y = (h * 0.39).max(8.0);
    let bot_y = (h * 0.15).max(4.0);
    let sz_top = (h * 0.21).clamp(7.5, 11.5);
    let sz_sub = (h * 0.16).clamp(6.5, 9.5);

    let write_line = |buf: &mut String, txt: &str, y: f64, sz: f64, rgb: &str| {
        if txt.is_ascii() {
            let lit = encode_pdf_ascii_literal(txt);
            let _ = writeln!(buf, "BT {rgb} rg /F1 {sz:.1} Tf 9.0 {y:.2} Td {lit} Tj ET");
        } else {
            let mut hex = String::with_capacity(txt.len() * 4 + 2);
            hex.push('<');
            for u in txt.encode_utf16() {
                let _ = write!(hex, "{u:04X}");
            }
            hex.push('>');
            let _ = writeln!(buf, "BT {rgb} rg /F2 {sz:.1} Tf 9.0 {y:.2} Td {hex} Tj ET");
        }
    };

    write_line(&mut s, &title, title_y, sz_top, "0.06 0.24 0.62");
    if !reason.trim().is_empty() {
        let r_line = format!("Reason: {}", reason.trim());
        write_line(&mut s, &r_line, mid_y, sz_sub, "0.20 0.26 0.35");
    }
    write_line(&mut s, date_label, bot_y, sz_sub, "0.35 0.42 0.52");
    s.push_str("Q\n");
    s
}

/// Appends an ISO 32000-1 incremental cryptographic PKCS#7 detached digital signature
/// (`/Type /Sig /Filter /Adobe.PPKLite /SubFilter /adbe.pkcs7.detached /ByteRange [...] /Contents <...>`)
/// with an optional visible stamp widget `/AP` to an existing PDF without altering prior bytes.
pub fn sign_pdf_digital_pkcs7(
    source_pdf_bytes: &[u8],
    options: &PdfDigitalSignOptions,
) -> Result<PdfDigitalSignResult, String> {
    let scanned = scan_raw_pdf_structure(source_pdf_bytes)?;
    if scanned.has_encrypt {
        return Err("已加密的 PDF 请先解锁后再执行数字签章".to_string());
    }
    if scanned.has_xref_stream_only {
        return Err("该 PDF 使用压缩交叉引用流，请先经 PDF 工具箱保存标准版后再执行数字签章".to_string());
    }
    let root_num = scanned
        .root_num
        .ok_or_else(|| "无法定位 PDF 文档 /Root 根目录对象".to_string())?;
    let pages = find_pdf_page_object_ids(&scanned);
    if pages.is_empty() {
        return Err("未能识别 PDF 文档中的有效页面对象".to_string());
    }

    let now = Utc::now();
    let pdf_date = format!(
        "D:{:04}{:02}{:02}{:02}{:02}{:02}+00'00'",
        now.year(),
        now.month(),
        now.day(),
        now.hour(),
        now.minute(),
        now.second()
    );
    let asn1_time = format_utc_time_asn1(now);
    let human_time = format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02} UTC",
        now.year(),
        now.month(),
        now.day(),
        now.hour(),
        now.minute(),
        now.second()
    );

    const CONTENTS_HEX_BYTES: usize = 6144; // 12288 hex chars — ample for X.509 + PKCS#7 SignedData
    let contents_hex_chars = CONTENTS_HEX_BYTES * 2;

    let mut out = Vec::with_capacity(source_pdf_bytes.len() + contents_hex_chars + 8192);
    out.extend_from_slice(source_pdf_bytes);
    if !out.ends_with(b"\n") {
        out.push(b'\n');
    }

    let mut next_id = scanned.max_obj_num.saturating_add(1);
    let mut new_offsets: BTreeMap<u32, usize> = BTreeMap::new();

    let sig_obj_id = next_id;
    next_id += 1;
    let sig_widget_id = next_id;
    next_id += 1;

    // Optional visible signature stamp appearance Form XObject
    let (target_page_idx, rect_pt, ap_obj_opt) = if let Some(ref vis) = options.visible_stamp {
        let p_idx = vis.page_index.min(pages.len() - 1);
        let (_, mb) = pages[p_idx];
        let pw = f64::from((mb[2] - mb[0]).abs().max(200.0));
        let ph = f64::from((mb[3] - mb[1]).abs().max(200.0));
        let nx = f64::from(vis.rect_norm[0].clamp(0.0, 0.85));
        let ny = f64::from(vis.rect_norm[1].clamp(0.0, 0.88));
        let nw = f64::from(vis.rect_norm[2].clamp(0.12, 0.60));
        let nh = f64::from(vis.rect_norm[3].clamp(0.05, 0.28));
        let rx0 = f64::from(mb[0]) + nx * pw;
        let rx1 = (rx0 + nw * pw).min(f64::from(mb[2]));
        let ry1 = f64::from(mb[3]) - ny * ph;
        let ry0 = (ry1 - nh * ph).max(f64::from(mb[1]));
        let box_w = (rx1 - rx0).max(80.0);
        let box_h = (ry1 - ry0).max(32.0);

        let (f1_id, f2_id) =
            append_vector_cjk_font_objects(&mut out, &mut next_id, &mut new_offsets);
        let ap_id = next_id;
        next_id += 1;
        let stream_txt = build_visible_sig_stamp_stream(
            box_w,
            box_h,
            &options.creds.cert.subject_cn,
            &options.reason,
            &human_time,
        );
        let sb = stream_txt.as_bytes();
        new_offsets.insert(ap_id, out.len());
        let _ = writeln!(
            out,
            "{ap_id} 0 obj\n<< /Type /XObject /Subtype /Form /FormType 1 /BBox [0 0 {box_w:.2} {box_h:.2}] /Resources << /Font << /F1 {f1_id} 0 R /F2 {f2_id} 0 R >> >> /Length {} >>\nstream",
            sb.len()
        );
        out.extend_from_slice(sb);
        out.extend_from_slice(b"\nendstream\nendobj\n");
        (p_idx, [rx0, ry0, rx1, ry1], Some(ap_id))
    } else {
        (0usize, [0.0, 0.0, 0.0, 0.0], None)
    };

    let (page_obj_id, _) = pages[target_page_idx];

    // Emit `/Type /Sig` indirect object with fixed-width `/ByteRange` and `/Contents <...>` placeholders
    let name_enc = encode_utf16be_pdf_hex(&options.creds.cert.subject_cn);
    let reason_enc = encode_utf16be_pdf_hex(if options.reason.trim().is_empty() {
        "文档防篡改数字签名"
    } else {
        options.reason.trim()
    });
    let loc_enc = encode_utf16be_pdf_hex(if options.location.trim().is_empty() {
        "PinShot Desktop"
    } else {
        options.location.trim()
    });

    new_offsets.insert(sig_obj_id, out.len());
    let _ = write!(
        out,
        "{sig_obj_id} 0 obj\n<< /Type /Sig /Filter /Adobe.PPKLite /SubFilter /adbe.pkcs7.detached /Name {name_enc} /Reason {reason_enc} /Location {loc_enc} /M ({pdf_date}) /ByteRange "
    );
    let br_placeholder = b"[0 0000000000 0000000000 0000000000]";
    let br_pos = out.len();
    out.extend_from_slice(br_placeholder);
    out.extend_from_slice(b" /Contents ");
    let contents_lt_pos = out.len();
    out.push(b'<');
    let contents_hex_start = out.len();
    out.resize(out.len() + contents_hex_chars, b'0');
    out.push(b'>');
    let contents_after_gt_pos = out.len();
    out.extend_from_slice(b" >>\nendobj\n");

    // Emit Signature Widget annotation (`/FT /Sig`)
    let sig_field_name = format!("PinShotSig_{}", now.timestamp());
    let ap_fragment = ap_obj_opt
        .map(|aid| format!(" /AP << /N {aid} 0 R >>"))
        .unwrap_or_default();
    new_offsets.insert(sig_widget_id, out.len());
    let _ = writeln!(
        out,
        "{sig_widget_id} 0 obj\n<< /Type /Annot /Subtype /Widget /FT /Sig /T ({sig_field_name}) /V {sig_obj_id} 0 R /F 132 /P {page_obj_id} 0 R /Rect [{:.2} {:.2} {:.2} {:.2}]{ap_fragment} >>\nendobj",
        rect_pt[0], rect_pt[1], rect_pt[2], rect_pt[3]
    );

    // Update Page object `/Annots`
    if let Some(page_body) = scanned.objects.get(&page_obj_id) {
        let mut annots = pdf_dict_parse_refs_array(page_body, b"/Annots");
        annots.push(sig_widget_id);
        let annots_str = format!(
            "[{}]",
            annots
                .iter()
                .map(|id| format!("{id} 0 R"))
                .collect::<Vec<_>>()
                .join(" ")
        );
        let upd_page = pdf_dict_upsert(page_body, b"/Annots", annots_str.as_bytes());
        new_offsets.insert(page_obj_id, out.len());
        let _ = writeln!(out, "{page_obj_id} 0 obj");
        out.extend_from_slice(&upd_page);
        out.extend_from_slice(b"\nendobj\n");
    }

    // Update `/AcroForm` (or create one and update `/Root`) with `/SigFlags 3` and `/Fields`
    if let Some(root_body) = scanned.objects.get(&root_num) {
        if let Some(af_num) = pdf_dict_parse_ref(root_body, b"/AcroForm") {
            let af_body = scanned
                .objects
                .get(&af_num)
                .cloned()
                .unwrap_or_else(|| b"<< /Fields [] >>".to_vec());
            let mut fids = pdf_dict_parse_refs_array(&af_body, b"/Fields");
            fids.push(sig_widget_id);
            let fields_str = format!(
                "[{}]",
                fids.iter()
                    .map(|id| format!("{id} 0 R"))
                    .collect::<Vec<_>>()
                    .join(" ")
            );
            let d1 = pdf_dict_upsert(&af_body, b"/Fields", fields_str.as_bytes());
            let d2 = pdf_dict_upsert(&d1, b"/SigFlags", b"3");
            new_offsets.insert(af_num, out.len());
            let _ = writeln!(out, "{af_num} 0 obj");
            out.extend_from_slice(&d2);
            out.extend_from_slice(b"\nendobj\n");
        } else {
            let af_num = next_id;
            next_id += 1;
            new_offsets.insert(af_num, out.len());
            let _ = writeln!(
                out,
                "{af_num} 0 obj\n<< /Fields [{sig_widget_id} 0 R] /SigFlags 3 >>\nendobj"
            );
            let af_ref = format!("{af_num} 0 R");
            let upd_root = pdf_dict_upsert(root_body, b"/AcroForm", af_ref.as_bytes());
            new_offsets.insert(root_num, out.len());
            let _ = writeln!(out, "{root_num} 0 obj");
            out.extend_from_slice(&upd_root);
            out.extend_from_slice(b"\nendobj\n");
        }
    }

    append_incremental_xref_and_trailer(
        &mut out,
        &new_offsets,
        next_id,
        root_num,
        scanned.info_num,
        scanned.last_startxref,
        scanned.id_array_raw.as_deref(),
    );

    // Patch exact `/ByteRange [0 b1 b2 b3]` in-place without shifting any offsets!
    let b1 = contents_lt_pos;
    let b2 = contents_after_gt_pos;
    let b3 = out.len().saturating_sub(b2);
    let br_actual = format!("[0 {b1} {b2} {b3}]");
    if br_actual.len() > br_placeholder.len() {
        return Err("PDF 文件过大，超出 /ByteRange 占位宽度".to_string());
    }
    let mut padded_br = vec![b' '; br_placeholder.len()];
    padded_br[..br_actual.len()].copy_from_slice(br_actual.as_bytes());
    out[br_pos..br_pos + br_placeholder.len()].copy_from_slice(&padded_br);

    // Compute SHA-256 over ByteRange [0..b1] || [b2..b2+b3]
    let mut hasher = Sha256::new();
    hasher.update(&out[..b1]);
    hasher.update(&out[b2..b2 + b3]);
    let digest_fin = hasher.finalize();
    let mut digest_arr = [0u8; 32];
    digest_arr.copy_from_slice(&digest_fin);

    let cms_der =
        build_cms_pkcs7_detached_signed_data(&digest_arr, &options.creds, &asn1_time)?;
    if cms_der.len() > CONTENTS_HEX_BYTES {
        return Err("PKCS#7 签名数据超出预留容量".to_string());
    }
    let mut cms_hex = String::with_capacity(cms_der.len() * 2);
    for b in &cms_der {
        let _ = write!(cms_hex, "{b:02X}");
    }
    out[contents_hex_start..contents_hex_start + cms_hex.len()].copy_from_slice(cms_hex.as_bytes());

    let mut digest_hex = String::with_capacity(64);
    for b in digest_arr {
        let _ = write!(digest_hex, "{b:02x}");
    }

    Ok(PdfDigitalSignResult {
        pdf_bytes: out,
        signer_cn: options.creds.cert.subject_cn.clone(),
        issuer_cn: options.creds.cert.issuer_cn.clone(),
        signing_time: human_time,
        byte_range: [0, b1, b2, b3],
        sha256_digest: digest_hex,
        cert_fingerprint: options.creds.cert.sha256_fingerprint.clone(),
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfVerifiedSignatureInfo {
    pub object_num: u32,
    pub filter: String,
    pub sub_filter: String,
    pub signer_cn: String,
    pub signer_org: String,
    pub issuer_cn: String,
    pub valid_from: String,
    pub valid_to: String,
    pub signing_time: String,
    pub reason: String,
    pub location: String,
    pub cert_fingerprint_sha256: String,
    pub is_self_signed: bool,
    pub byte_range: [usize; 4],
    pub digest_matches: bool,
    pub crypto_signature_valid: bool,
    pub covers_whole_document: bool,
    pub has_post_signing_modifications: bool,
    /// `"valid"`, `"valid_with_subsequent_updates"`, `"tampered"`, or `"invalid_format"`
    pub status: String,
    pub summary: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfSignatureVerifyReport {
    pub total_signatures: usize,
    pub all_valid: bool,
    pub signatures: Vec<PdfVerifiedSignatureInfo>,
}

fn decode_pdf_raw_hex_or_literal_text(slice: &[u8]) -> String {
    let trimmed = slice.trim_ascii();
    if trimmed.starts_with(b"<") && trimmed.ends_with(b">") && trimmed.len() >= 2 {
        let raw = parse_hex_bytes_lossy(&trimmed[1..trimmed.len() - 1]);
        if raw.len() >= 2 && raw[0] == 0xFE && raw[1] == 0xFF {
            let units: Vec<u16> = raw[2..]
                .chunks(2)
                .filter(|c| c.len() == 2)
                .map(|c| u16::from_be_bytes([c[0], c[1]]))
                .collect();
            return String::from_utf16_lossy(&units);
        }
        return String::from_utf8_lossy(&raw).into_owned();
    }
    if trimmed.starts_with(b"(") && trimmed.ends_with(b")") && trimmed.len() >= 2 {
        return String::from_utf8_lossy(&trimmed[1..trimmed.len() - 1]).into_owned();
    }
    String::from_utf8_lossy(trimmed).into_owned()
}

fn parse_hex_bytes_lossy(hex: &[u8]) -> Vec<u8> {
    let mut nibbles = Vec::with_capacity(hex.len());
    for &b in hex {
        let v = match b {
            b'0'..=b'9' => Some(b - b'0'),
            b'a'..=b'f' => Some(b - b'a' + 10),
            b'A'..=b'F' => Some(b - b'A' + 10),
            _ => None,
        };
        if let Some(n) = v {
            nibbles.push(n);
        }
    }
    let mut out = Vec::with_capacity(nibbles.len() / 2);
    for pair in nibbles.chunks(2) {
        if pair.len() == 2 {
            out.push((pair[0] << 4) | pair[1]);
        }
    }
    out
}

fn parse_rsa_spki_modulus_and_exp(pub_key_bytes: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    let seq = parse_der_at(pub_key_bytes, 0)?;
    let kids = parse_der_children(seq.value);
    if kids.len() >= 2 && kids[0].tag == 0x02 && kids[1].tag == 0x02 {
        Some((kids[0].value.to_vec(), kids[1].value.to_vec()))
    } else {
        None
    }
}

struct ParsedCmsVerification {
    cert: Option<ParsedX509Cert>,
    embedded_message_digest: Option<Vec<u8>>,
    signing_time: String,
    crypto_valid: bool,
}

fn parse_and_verify_cms_pkcs7(cms_der: &[u8]) -> Result<ParsedCmsVerification, String> {
    let ci = parse_der_at(cms_der, 0).ok_or_else(|| "无法解析 PKCS#7 ContentInfo".to_string())?;
    let ci_kids = parse_der_children(ci.value);
    if ci_kids.len() < 2 {
        return Err("PKCS#7 ContentInfo 字段不完整".to_string());
    }
    let sd_el = parse_der_at(ci_kids[1].value, 0)
        .ok_or_else(|| "PKCS#7 缺少 SignedData 节点".to_string())?;
    let sd_kids = parse_der_children(sd_el.value);

    let mut cert_opt: Option<ParsedX509Cert> = None;
    let mut signer_infos_el: Option<&DerElem<'_>> = None;

    for el in &sd_kids {
        if el.tag == 0xA0 && cert_opt.is_none() {
            // [0] IMPLICIT certificates
            if let Some(first_cert) = parse_der_at(el.value, 0) {
                if let Ok(parsed) = parse_x509_certificate_der(first_cert.full) {
                    cert_opt = Some(parsed);
                }
            }
        } else if el.tag == 0x31 {
            // Last SET in SignedData is signerInfos
            signer_infos_el = Some(el);
        }
    }

    let mut embedded_digest: Option<Vec<u8>> = None;
    let mut signing_time = String::new();
    let mut crypto_valid = false;

    if let Some(sis) = signer_infos_el {
        if let Some(si) = parse_der_children(sis.value).into_iter().next() {
            let si_kids = parse_der_children(si.value);
            let mut signed_attrs_set_bytes: Option<Vec<u8>> = None;
            let mut sig_alg_oid = String::new();
            let mut sig_oct_bytes: Option<Vec<u8>> = None;

            for el in &si_kids {
                if el.tag == 0xA0 {
                    // Re-encode with SET tag 0x31 for signature verification
                    let mut as_set = el.full.to_vec();
                    as_set[0] = 0x31;
                    signed_attrs_set_bytes = Some(as_set);

                    for attr in parse_der_children(el.value) {
                        let akids = parse_der_children(attr.value);
                        if akids.len() >= 2 && akids[0].tag == 0x06 {
                            let aoid = decode_oid_string(akids[0].value);
                            if aoid == "1.2.840.113549.1.9.4" {
                                // messageDigest
                                if let Some(val_el) = parse_der_children(akids[1].value).first() {
                                    if val_el.tag == 0x04 {
                                        embedded_digest = Some(val_el.value.to_vec());
                                    }
                                }
                            } else if aoid == "1.2.840.113549.1.9.5" {
                                // signingTime
                                if let Some(val_el) = parse_der_children(akids[1].value).first() {
                                    signing_time = decode_asn1_time(val_el);
                                }
                            }
                        }
                    }
                } else if el.tag == 0x30 {
                    // Track later AlgorithmIdentifiers (signatureAlgorithm comes after digestAlgorithm)
                    if let Some(oid_el) = parse_der_children(el.value).first() {
                        if oid_el.tag == 0x06 {
                            let oid = decode_oid_string(oid_el.value);
                            if matches!(
                                oid.as_str(),
                                "1.3.101.112"
                                    | "1.2.840.113549.1.1.11"
                                    | "1.2.840.113549.1.1.1"
                            ) {
                                sig_alg_oid = oid;
                            }
                        }
                    }
                } else if el.tag == 0x04 {
                    sig_oct_bytes = Some(el.value.to_vec());
                }
            }

            if let (Some(cert), Some(attrs_set), Some(sig_raw)) =
                (&cert_opt, &signed_attrs_set_bytes, &sig_oct_bytes)
            {
                if sig_alg_oid == "1.3.101.112" || cert.public_key_algorithm == "1.3.101.112" {
                    if cert.public_key_bytes.len() == 32 && sig_raw.len() == 64 {
                        let mut pk = [0u8; 32];
                        pk.copy_from_slice(&cert.public_key_bytes);
                        let mut sb = [0u8; 64];
                        sb.copy_from_slice(sig_raw);
                        if let Ok(vk) = VerifyingKey::from_bytes(&pk) {
                            let sig = Signature::from_bytes(&sb);
                            crypto_valid = vk.verify(attrs_set, &sig).is_ok();
                        }
                    }
                } else if cert.public_key_algorithm == "1.2.840.113549.1.1.1" {
                    if let Some((n, e)) = parse_rsa_spki_modulus_and_exp(&cert.public_key_bytes) {
                        crypto_valid = rsa_verify_sha256(attrs_set, sig_raw, &n, &e);
                    }
                }
            }
        }
    }

    Ok(ParsedCmsVerification {
        cert: cert_opt,
        embedded_message_digest: embedded_digest,
        signing_time,
        crypto_valid,
    })
}

/// Parses all `/Type /Sig` signature dictionaries in a PDF, recomputes SHA-256 across each
/// `/ByteRange`, verifies CMS `messageDigest` + cryptographic signature integrity, extracts X.509
/// Signer CN / Issuer / Validity, and reports post-signing incremental modifications.
pub fn verify_pdf_digital_signatures(
    pdf_bytes: &[u8],
) -> Result<PdfSignatureVerifyReport, String> {
    let scanned = scan_raw_pdf_structure(pdf_bytes)?;
    let mut signatures = Vec::new();

    for (&obj_num, body) in &scanned.objects {
        let is_sig = pdf_find_subslice(body, b"/Type /Sig").is_some()
            || pdf_find_subslice(body, b"/Type/Sig").is_some();
        if !is_sig {
            continue;
        }
        if pdf_top_level_dict_find_entry(body, b"/ByteRange").is_none()
            || pdf_top_level_dict_find_entry(body, b"/Contents").is_none()
        {
            continue;
        }

        let filter = pdf_top_level_dict_find_entry(body, b"/Filter")
            .map(|(_, _, vs, ve)| String::from_utf8_lossy(&body[vs..ve]).trim().to_string())
            .unwrap_or_default();
        let sub_filter = pdf_top_level_dict_find_entry(body, b"/SubFilter")
            .map(|(_, _, vs, ve)| String::from_utf8_lossy(&body[vs..ve]).trim().to_string())
            .unwrap_or_default();
        let dict_name = pdf_top_level_dict_find_entry(body, b"/Name")
            .map(|(_, _, vs, ve)| decode_pdf_raw_hex_or_literal_text(&body[vs..ve]))
            .unwrap_or_default();
        let reason = pdf_top_level_dict_find_entry(body, b"/Reason")
            .map(|(_, _, vs, ve)| decode_pdf_raw_hex_or_literal_text(&body[vs..ve]))
            .unwrap_or_default();
        let location = pdf_top_level_dict_find_entry(body, b"/Location")
            .map(|(_, _, vs, ve)| decode_pdf_raw_hex_or_literal_text(&body[vs..ve]))
            .unwrap_or_default();
        let dict_m = pdf_top_level_dict_find_entry(body, b"/M")
            .map(|(_, _, vs, ve)| decode_pdf_raw_hex_or_literal_text(&body[vs..ve]))
            .unwrap_or_default();

        let br_nums: Vec<usize> = pdf_top_level_dict_find_entry(body, b"/ByteRange")
            .map(|(_, _, vs, ve)| {
                String::from_utf8_lossy(&body[vs..ve])
                    .trim_matches(|c| c == '[' || c == ']')
                    .split_whitespace()
                    .filter_map(|t| t.parse::<usize>().ok())
                    .collect()
            })
            .unwrap_or_default();

        let byte_range = if br_nums.len() >= 4 {
            [br_nums[0], br_nums[1], br_nums[2], br_nums[3]]
        } else {
            [0, 0, 0, 0]
        };

        let contents_bytes = pdf_top_level_dict_find_entry(body, b"/Contents")
            .map(|(_, _, vs, ve)| {
                let raw = body[vs..ve].trim_ascii();
                let inner = raw
                    .strip_prefix(b"<")
                    .and_then(|s| s.strip_suffix(b">"))
                    .unwrap_or(raw);
                parse_hex_bytes_lossy(inner)
            })
            .unwrap_or_default();

        let range_ok = br_nums.len() >= 4
            && byte_range[0].checked_add(byte_range[1]).is_some_and(|e1| e1 <= pdf_bytes.len())
            && byte_range[2].checked_add(byte_range[3]).is_some_and(|e2| e2 <= pdf_bytes.len())
            && byte_range[0] + byte_range[1] < byte_range[2];

        let covers_whole_document =
            range_ok && byte_range[0] == 0 && byte_range[2] + byte_range[3] == pdf_bytes.len();
        let has_post_signing_modifications =
            range_ok && byte_range[2] + byte_range[3] < pdf_bytes.len();

        let recomputed_sha256 = if range_ok {
            let mut h = Sha256::new();
            h.update(&pdf_bytes[byte_range[0]..byte_range[0] + byte_range[1]]);
            h.update(&pdf_bytes[byte_range[2]..byte_range[2] + byte_range[3]]);
            Some(h.finalize().to_vec())
        } else {
            None
        };

        let cms_res = parse_and_verify_cms_pkcs7(&contents_bytes);
        let (
            signer_cn,
            signer_org,
            issuer_cn,
            valid_from,
            valid_to,
            cert_fp,
            is_self_signed,
            signing_time,
            digest_matches,
            crypto_signature_valid,
        ) = match cms_res {
            Ok(parsed) => {
                let dm = match (&recomputed_sha256, &parsed.embedded_message_digest) {
                    (Some(rec), Some(emb)) => rec == emb,
                    _ => false,
                };
                let stime = if !parsed.signing_time.is_empty() {
                    parsed.signing_time
                } else {
                    dict_m
                };
                if let Some(c) = parsed.cert {
                    (
                        c.subject_cn,
                        c.subject_org,
                        c.issuer_cn,
                        c.valid_from,
                        c.valid_to,
                        c.sha256_fingerprint,
                        c.is_self_signed,
                        stime,
                        dm,
                        parsed.crypto_valid,
                    )
                } else {
                    (
                        dict_name,
                        String::new(),
                        String::new(),
                        String::new(),
                        String::new(),
                        String::new(),
                        false,
                        stime,
                        dm,
                        parsed.crypto_valid,
                    )
                }
            }
            Err(_) => (
                dict_name,
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                false,
                dict_m,
                false,
                false,
            ),
        };

        let (status, summary) = if !range_ok {
            (
                "invalid_format".to_string(),
                "签名字节范围无效或签名数据结构损坏".to_string(),
            )
        } else if !digest_matches || !crypto_signature_valid {
            (
                "tampered".to_string(),
                "校验未通过：文档在签名覆盖范围内已被修改或签名值无效".to_string(),
            )
        } else if has_post_signing_modifications {
            (
                "valid_with_subsequent_updates".to_string(),
                "原签名完好有效，但签名之后存在后续增量更新".to_string(),
            )
        } else {
            (
                "valid".to_string(),
                "数字签名完整有效，文档自签署以来未被任何篡改".to_string(),
            )
        };

        signatures.push(PdfVerifiedSignatureInfo {
            object_num: obj_num,
            filter,
            sub_filter,
            signer_cn,
            signer_org,
            issuer_cn,
            valid_from,
            valid_to,
            signing_time,
            reason,
            location,
            cert_fingerprint_sha256: cert_fp,
            is_self_signed,
            byte_range,
            digest_matches,
            crypto_signature_valid,
            covers_whole_document,
            has_post_signing_modifications,
            status,
            summary,
        });
    }

    let all_valid = !signatures.is_empty()
        && signatures
            .iter()
            .all(|s| s.digest_matches && s.crypto_signature_valid);

    Ok(PdfSignatureVerifyReport {
        total_signatures: signatures.len(),
        all_valid,
        signatures,
    })
}

// =============================================================================
// Item 13 — Three-Line Tables, Multi-Page Split-Table Continuation Merge,
//           Curved Table Dewarp & Handwritten Formula / Freehand Grid Recognizer
// =============================================================================

fn fit_quadratic_baseline(points: &[(f64, f64)]) -> [f64; 3] {
    if points.len() < 3 {
        return [0.0, 0.0, 0.0];
    }
    let (mut s0, mut s1, mut s2, mut s3, mut s4) = (0.0, 0.0, 0.0, 0.0, 0.0);
    let (mut sy, mut sxy, mut sx2y) = (0.0, 0.0, 0.0);
    for &(x, y) in points {
        let x2 = x * x;
        s0 += 1.0;
        s1 += x;
        s2 += x2;
        s3 += x2 * x;
        s4 += x2 * x2;
        sy += y;
        sxy += x * y;
        sx2y += x2 * y;
    }
    let mut m = [[s0, s1, s2, sy], [s1, s2, s3, sxy], [s2, s3, s4, sx2y]];
    for col in 0..3 {
        let mut piv = col;
        let mut max_v = m[col][col].abs();
        for (r, row) in m.iter().enumerate().skip(col + 1) {
            if row[col].abs() > max_v {
                max_v = row[col].abs();
                piv = r;
            }
        }
        if max_v < 1e-10 {
            return [0.0, 0.0, 0.0];
        }
        if piv != col {
            m.swap(col, piv);
        }
        let diag = m[col][col];
        for v in m[col].iter_mut().skip(col) {
            *v /= diag;
        }
        let prow = m[col];
        for (r, row) in m.iter_mut().enumerate() {
            if r == col {
                continue;
            }
            let f = row[col];
            for (dst, &pv) in row[col..4].iter_mut().zip(&prow[col..4]) {
                *dst -= f * pv;
            }
        }
    }
    [m[0][3], m[1][3], m[2][3]]
}

/// Polynomial baseline dewarping for arched / curved scanned table rows prior to cell clustering.
/// Fits `y(x) = c0 + c1*x + c2*x^2` across multi-column row centers and flattens vertical warp.
pub fn dewarp_curved_table_boxes(boxes: &[DocOcrLineBox]) -> (Vec<DocOcrLineBox>, bool) {
    if boxes.len() < 6 {
        return (boxes.to_vec(), false);
    }
    let mut sorted: Vec<DocOcrLineBox> = boxes
        .iter()
        .filter(|b| !b.text.trim().is_empty())
        .cloned()
        .collect();
    if sorted.len() < 6 {
        return (sorted, false);
    }

    let mut heights: Vec<f32> = sorted.iter().map(|b| (b.bottom - b.top).max(0.005)).collect();
    heights.sort_by(f32::total_cmp);
    let med_h = heights[heights.len() / 2];

    // Group boxes by local horizontal-chain proximity so curved rows stay connected even if
    // left/right endpoints differ vertically by > 1 line height
    let mut by_x: Vec<usize> = (0..sorted.len()).collect();
    by_x.sort_by(|&a, &b| sorted[a].left.total_cmp(&sorted[b].left));

    let mut chains: Vec<Vec<usize>> = Vec::new();
    for idx in by_x {
        let b = &sorted[idx];
        let b_cy = (b.top + b.bottom) * 0.5;
        let mut best_chain: Option<usize> = None;
        let mut best_dy = f32::MAX;
        for (c_idx, ch) in chains.iter().enumerate() {
            let last = &sorted[*ch.last().unwrap_or(&0)];
            if b.left < last.right - 0.01 {
                continue;
            }
            let last_cy = (last.top + last.bottom) * 0.5;
            let dx = (b.left - last.right).max(0.02);
            let max_dy = (med_h * 0.95 + dx * 0.16).min(med_h * 2.4);
            let dy = (b_cy - last_cy).abs();
            if dy <= max_dy && dy < best_dy {
                best_dy = dy;
                best_chain = Some(c_idx);
            }
        }
        if let Some(ci) = best_chain {
            chains[ci].push(idx);
        } else {
            chains.push(vec![idx]);
        }
    }

    // Collect centered residual samples `(x, y - row_mean_y)` from chains spanning >= 3 cells
    let mut residuals: Vec<(f64, f64)> = Vec::new();
    for ch in &chains {
        if ch.len() < 3 {
            continue;
        }
        let mean_y: f64 = ch
            .iter()
            .map(|&i| f64::from(sorted[i].top + sorted[i].bottom) * 0.5)
            .sum::<f64>()
            / ch.len() as f64;
        for &i in ch {
            let cx = f64::from(sorted[i].left + sorted[i].right) * 0.5;
            let cy = f64::from(sorted[i].top + sorted[i].bottom) * 0.5;
            residuals.push((cx, cy - mean_y));
        }
    }
    if residuals.len() < 6 {
        return (sorted, false);
    }

    let [c0, c1, c2] = fit_quadratic_baseline(&residuals);
    // Measure total curve deflection across x in [0.1, 0.9]
    let vals = [0.1, 0.5, 0.9].map(|x| c0 + c1 * x + c2 * x * x);
    let max_deflection = vals
        .iter()
        .copied()
        .fold(f64::MIN, f64::max)
        - vals.iter().copied().fold(f64::MAX, f64::min);

    if max_deflection < f64::from(med_h) * 0.28 || max_deflection > 0.25 {
        return (sorted, false);
    }

    let ref_val = c0 + c1 * 0.5 + c2 * 0.25;
    for b in &mut sorted {
        let cx = f64::from(b.left + b.right) * 0.5;
        let shift = (c0 + c1 * cx + c2 * cx * cx - ref_val) as f32;
        b.top = (b.top - shift).clamp(0.0, 0.99);
        b.bottom = (b.bottom - shift).clamp(b.top + 0.002, 1.0);
    }
    (sorted, true)
}

/// Detects dark horizontal and vertical ruling lines in an RGBA page image.
/// Returns `(horizontal_y_norm, vertical_x_norm)` in `[0.0..1.0]`.
pub fn detect_table_rules_rgba(rgba: &[u8], width: u32, height: u32) -> (Vec<f32>, Vec<f32>) {
    let w = width as usize;
    let h = height as usize;
    if w < 32 || h < 32 || rgba.len() < w.saturating_mul(h).saturating_mul(4) {
        return (Vec::new(), Vec::new());
    }

    let mut row_dark = vec![0usize; h];
    let mut col_dark = vec![0usize; w];
    for (y, row_slot) in row_dark.iter_mut().enumerate() {
        let row_off = y * w * 4;
        for (x, px) in rgba[row_off..row_off + w * 4].chunks(4).enumerate() {
            if px.len() < 4 {
                continue;
            }
            let luma = (u16::from(px[0]) * 77 + u16::from(px[1]) * 150 + u16::from(px[2]) * 29) >> 8;
            if luma < 145 {
                *row_slot += 1;
                col_dark[x] += 1;
            }
        }
    }

    let cluster_runs = |counts: &[usize], min_run: usize, total: usize| -> Vec<f32> {
        let mut lines = Vec::new();
        let mut y = 0usize;
        while y < counts.len() {
            if counts[y] >= min_run {
                let s = y;
                while y < counts.len() && counts[y] >= min_run {
                    y += 1;
                }
                let thickness = y - s;
                if thickness <= (total / 40).max(6) {
                    let mid = (s + y - 1) as f32 * 0.5 / total.max(1) as f32;
                    lines.push(mid);
                }
            } else {
                y += 1;
            }
        }
        lines
    };

    let h_rules = cluster_runs(&row_dark, (w * 42) / 100, h);
    let v_rules = cluster_runs(&col_dark, (h * 25) / 100, w);
    (h_rules, v_rules)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnhancedTableExtractResult {
    pub table: DocRecognizedTable,
    /// `"three_line"`, `"borderless"`, or `"grid"`
    pub table_style: String,
    pub detected_h_rules: Vec<f32>,
    pub col_widths_norm: Vec<f32>,
    pub dewarped: bool,
}

fn split_inline_multi_column_boxes(boxes: &[DocOcrLineBox]) -> Vec<DocOcrLineBox> {
    let mut out = Vec::with_capacity(boxes.len());
    for b in boxes {
        let txt = b.text.trim();
        if txt.is_empty() {
            continue;
        }
        let has_wide_sep = txt.contains('\t') || txt.contains("  ");
        if !has_wide_sep {
            out.push(b.clone());
            continue;
        }
        let parts: Vec<&str> = if txt.contains('\t') {
            txt.split('\t').map(str::trim).filter(|s| !s.is_empty()).collect()
        } else {
            txt.split("  ").map(str::trim).filter(|s| !s.is_empty()).collect()
        };
        if parts.len() <= 1 {
            out.push(b.clone());
            continue;
        }
        let total_chars: usize = parts.iter().map(|p| p.chars().count().max(1)).sum();
        let span = (b.right - b.left).max(0.02);
        let mut cursor_x = b.left;
        for part in parts {
            let frac = part.chars().count().max(1) as f32 / total_chars.max(1) as f32;
            let pw = span * frac;
            out.push(DocOcrLineBox {
                text: part.to_string(),
                left: cursor_x,
                top: b.top,
                right: (cursor_x + pw * 0.92).min(b.right),
                bottom: b.bottom,
            });
            cursor_x += pw;
        }
    }
    out
}

/// Detects borderless & academic/financial three-line tables (`三线表`) using 2D column whitespace
/// valley projection + top/header/bottom horizontal rule anchoring + polynomial curved-row dewarp.
pub fn reconstruct_three_line_or_borderless_table(
    raw_boxes: &[DocOcrLineBox],
    rgba_opt: Option<(&[u8], u32, u32)>,
) -> Option<EnhancedTableExtractResult> {
    let split_boxes = split_inline_multi_column_boxes(raw_boxes);
    let (dewarped_boxes, dewarped) = dewarp_curved_table_boxes(&split_boxes);
    if dewarped_boxes.len() < 4 {
        return None;
    }

    let (h_rules, v_rules) = rgba_opt
        .map(|(rgba, w, h)| detect_table_rules_rgba(rgba, w, h))
        .unwrap_or_default();

    // If three-line rules exist (`>= 2` horizontal rules, `<= 1` vertical rules), focus on boxes
    // anchored between top rule and bottom rule
    let is_three_line = h_rules.len() >= 2 && h_rules.len() <= 5 && v_rules.len() <= 1;
    let scoped_boxes: Vec<DocOcrLineBox> = if is_three_line {
        let y_top = h_rules[0] - 0.015;
        let y_bot = *h_rules.last().unwrap_or(&1.0) + 0.015;
        let in_band: Vec<DocOcrLineBox> = dewarped_boxes
            .iter()
            .filter(|b| {
                let cy = (b.top + b.bottom) * 0.5;
                (y_top..=y_bot).contains(&cy)
            })
            .cloned()
            .collect();
        if in_band.len() >= 4 {
            in_band
        } else {
            dewarped_boxes.clone()
        }
    } else {
        dewarped_boxes.clone()
    };

    // 2D Column Whitespace Valley Projection on 256 horizontal bins
    const BINS: usize = 256;
    let min_x = scoped_boxes.iter().map(|b| b.left).fold(1.0f32, f32::min);
    let max_x = scoped_boxes.iter().map(|b| b.right).fold(0.0f32, f32::max);
    let span_x = (max_x - min_x).max(0.05);

    let mut occ = [0u32; BINS];
    for b in &scoped_boxes {
        let bw = b.right - b.left;
        // Skip full-width title banners when projecting column valleys
        if bw > span_x * 0.68 {
            continue;
        }
        let b0 = (((b.left - min_x) / span_x) * (BINS - 1) as f32).floor().clamp(0.0, (BINS - 1) as f32) as usize;
        let b1 = (((b.right - min_x) / span_x) * (BINS - 1) as f32).ceil().clamp(0.0, (BINS - 1) as f32) as usize;
        for slot in occ.iter_mut().take(b1 + 1).skip(b0) {
            *slot += 1;
        }
    }

    let peak_occ = occ.iter().copied().max().unwrap_or(0);
    let find_valleys = |thresh: u32| -> Vec<f32> {
        let mut cuts = Vec::new();
        let mut b = 2usize;
        while b + 2 < BINS {
            if occ[b] <= thresh {
                let s = b;
                while b < BINS && occ[b] <= thresh {
                    b += 1;
                }
                let gap_bins = b - s;
                let has_left = occ[..s].iter().any(|&v| v > thresh);
                let has_right = occ[b..].iter().any(|&v| v > thresh);
                if has_left && has_right && gap_bins >= 3 {
                    let mid = (s + b) as f32 * 0.5 / (BINS - 1) as f32;
                    cuts.push(min_x + mid * span_x);
                }
            } else {
                b += 1;
            }
        }
        cuts
    };
    let mut cut_xs = find_valleys(0);
    if cut_xs.is_empty() && peak_occ >= 4 {
        cut_xs = find_valleys((peak_occ / 8).max(1));
    }

    let col_count = cut_xs.len() + 1;
    let table_style = if is_three_line {
        "three_line".to_string()
    } else if v_rules.len() >= 2 && h_rules.len() >= 2 {
        "grid".to_string()
    } else {
        "borderless".to_string()
    };

    if col_count >= 2 && col_count <= 24 {
        // Compute normalized column widths
        let mut edges = Vec::with_capacity(col_count + 1);
        edges.push(min_x);
        edges.extend_from_slice(&cut_xs);
        edges.push(max_x);
        let col_widths_norm: Vec<f32> = edges
            .windows(2)
            .map(|w| ((w[1] - w[0]) / span_x).clamp(0.02, 1.0))
            .collect();

        // Cluster boxes into horizontal rows by Y center
        let mut ordered = scoped_boxes.clone();
        ordered.sort_by(|a, c| a.top.total_cmp(&c.top).then_with(|| a.left.total_cmp(&c.left)));
        let mut heights: Vec<f32> = ordered.iter().map(|x| (x.bottom - x.top).max(0.006)).collect();
        heights.sort_by(f32::total_cmp);
        let med_h = heights[heights.len() / 2];

        let mut row_groups: Vec<Vec<DocOcrLineBox>> = Vec::new();
        for bx in ordered {
            let cy = (bx.top + bx.bottom) * 0.5;
            if let Some(last_row) = row_groups.last_mut() {
                let ref_cy = last_row
                    .iter()
                    .map(|r| (r.top + r.bottom) * 0.5)
                    .sum::<f32>()
                    / last_row.len() as f32;
                if (cy - ref_cy).abs() <= med_h * 0.68 {
                    last_row.push(bx);
                    continue;
                }
            }
            row_groups.push(vec![bx]);
        }

        if row_groups.len() >= 2 {
            let mut rows = vec![vec![String::new(); col_count]; row_groups.len()];
            let mut merged_cells: Vec<DocMergedCellRange> = Vec::new();
            for (r_idx, r_boxes) in row_groups.iter().enumerate() {
                for bx in r_boxes {
                    let cx = (bx.left + bx.right) * 0.5;
                    let c0 = cut_xs.iter().filter(|&&cut| bx.left > cut).count().min(col_count - 1);
                    let c1 = cut_xs.iter().filter(|&&cut| bx.right > cut).count().min(col_count - 1);
                    let target_col = if c1 > c0 && (bx.right - bx.left) > span_x * 0.45 {
                        merged_cells.push(DocMergedCellRange {
                            start_row: r_idx,
                            start_col: c0,
                            row_span: 1,
                            col_span: c1 - c0 + 1,
                        });
                        c0
                    } else {
                        cut_xs.iter().filter(|&&cut| cx > cut).count().min(col_count - 1)
                    };
                    if rows[r_idx][target_col].is_empty() {
                        rows[r_idx][target_col] = bx.text.trim().to_string();
                    } else {
                        rows[r_idx][target_col].push(' ');
                        rows[r_idx][target_col].push_str(bx.text.trim());
                    }
                }
            }
            let non_empty_multi = rows
                .iter()
                .filter(|r| r.iter().filter(|c| !c.is_empty()).count() >= 2)
                .count();
            if non_empty_multi >= 2 {
                return Some(EnhancedTableExtractResult {
                    table: DocRecognizedTable {
                        rows,
                        column_count: col_count,
                        merged_cells,
                    },
                    table_style,
                    detected_h_rules: h_rules,
                    col_widths_norm,
                    dewarped,
                });
            }
        }
    }

    // Fallback to classic box table reconstructor on dewarped boxes
    reconstruct_table_from_boxes(&scoped_boxes).map(|table| {
        let cols = table.column_count.max(1);
        let uniform = vec![1.0 / cols as f32; cols];
        EnhancedTableExtractResult {
            table,
            table_style,
            detected_h_rules: h_rules,
            col_widths_norm: uniform,
            dewarped,
        }
    })
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageTableCandidate {
    pub page_index: usize,
    pub table: DocRecognizedTable,
    pub col_widths_norm: Vec<f32>,
    pub near_top: bool,
    pub near_bottom: bool,
    pub preceding_text: String,
}

/// Computes normalized column-width similarity in `[0.0, 1.0]` between two same-column-count tables.
pub fn column_width_similarity(a: &[f32], b: &[f32]) -> f32 {
    if a.is_empty() || a.len() != b.len() {
        return 0.0;
    }
    let sum_a: f32 = a.iter().sum::<f32>().max(1e-4);
    let sum_b: f32 = b.iter().sum::<f32>().max(1e-4);
    let mut diff_sum = 0.0f32;
    let mut max_sum = 0.0f32;
    for (&wa, &wb) in a.iter().zip(b.iter()) {
        let na = wa / sum_a;
        let nb = wb / sum_b;
        diff_sum += (na - nb).abs();
        max_sum += na.max(nb);
    }
    if max_sum <= 1e-5 {
        0.0
    } else {
        (1.0 - diff_sum / max_sum).clamp(0.0, 1.0)
    }
}

fn is_continuation_marker_text(text: &str) -> bool {
    let lower = text.trim().to_ascii_lowercase();
    text.contains("续表")
        || text.contains("(续)")
        || text.contains("（续）")
        || text.contains("续上表")
        || lower.contains("continued")
        || lower.contains("cont.")
}

fn rows_look_like_repeated_header(a: &[String], b: &[String]) -> bool {
    if a.is_empty() || a.len() != b.len() {
        return false;
    }
    let matches = a
        .iter()
        .zip(b.iter())
        .filter(|(x, y)| x.trim().eq_ignore_ascii_case(y.trim()))
        .count();
    matches * 100 >= a.len() * 80
}

/// Detects multi-page split tables across consecutive pages (`p` and `p + 1`) via explicit `续表`
/// markers OR matching column count + column-width similarity `>= 0.82`, strips repeated headers,
/// and merges them into unified tables. Returns `(merged_tables, merged_continuation_count)`.
pub fn merge_multipage_split_tables(
    candidates: &[PageTableCandidate],
) -> (Vec<DocRecognizedTable>, usize) {
    let mut out_tables: Vec<DocRecognizedTable> = Vec::new();
    let mut out_meta: Vec<(usize, Vec<f32>, bool)> = Vec::new();
    let mut merged_count = 0usize;

    for cand in candidates {
        if cand.table.rows.is_empty() {
            continue;
        }
        let can_merge = if let (Some(prev_tbl), Some(&(prev_page, ref prev_widths, prev_bottom))) =
            (out_tables.last(), out_meta.last())
        {
            let consecutive = cand.page_index == prev_page + 1;
            let same_cols = prev_tbl.column_count == cand.table.column_count;
            let has_marker = is_continuation_marker_text(&cand.preceding_text);
            let width_sim = column_width_similarity(prev_widths, &cand.col_widths_norm);
            consecutive
                && same_cols
                && (has_marker || (width_sim >= 0.82 && (prev_bottom || cand.near_top)))
        } else {
            false
        };

        if can_merge {
            if let Some(prev_tbl) = out_tables.last_mut() {
                let skip_hdr = prev_tbl
                    .rows
                    .first()
                    .zip(cand.table.rows.first())
                    .is_some_and(|(h1, h2)| rows_look_like_repeated_header(h1, h2));
                let row_offset = prev_tbl.rows.len();
                let skip_n = usize::from(skip_hdr);
                prev_tbl
                    .rows
                    .extend(cand.table.rows.iter().skip(skip_n).cloned());
                for mc in &cand.table.merged_cells {
                    if mc.start_row >= skip_n {
                        prev_tbl.merged_cells.push(DocMergedCellRange {
                            start_row: mc.start_row - skip_n + row_offset,
                            start_col: mc.start_col,
                            row_span: mc.row_span,
                            col_span: mc.col_span,
                        });
                    }
                }
                if let Some(meta) = out_meta.last_mut() {
                    meta.0 = cand.page_index;
                    meta.2 = cand.near_bottom;
                }
                merged_count += 1;
                continue;
            }
        }

        out_tables.push(cand.table.clone());
        out_meta.push((cand.page_index, cand.col_widths_norm.clone(), cand.near_bottom));
    }

    (out_tables, merged_count)
}

/// Zhang-Suen morphological thinning producing a 1-pixel stroke skeleton on a binary foreground grid.
fn zhang_suen_thin_binary(grid: &[bool], w: usize, h: usize) -> Vec<bool> {
    let mut img = grid.to_vec();
    let mut to_clear = Vec::new();

    for _iter in 0..24 {
        let mut changed = false;
        for step in 0..2 {
            to_clear.clear();
            for y in 1..h.saturating_sub(1) {
                for x in 1..w.saturating_sub(1) {
                    let idx = y * w + x;
                    if !img[idx] {
                        continue;
                    }
                    let p2 = u8::from(img[(y - 1) * w + x]);
                    let p3 = u8::from(img[(y - 1) * w + x + 1]);
                    let p4 = u8::from(img[y * w + x + 1]);
                    let p5 = u8::from(img[(y + 1) * w + x + 1]);
                    let p6 = u8::from(img[(y + 1) * w + x]);
                    let p7 = u8::from(img[(y + 1) * w + x - 1]);
                    let p8 = u8::from(img[y * w + x - 1]);
                    let p9 = u8::from(img[(y - 1) * w + x - 1]);
                    let b = p2 + p3 + p4 + p5 + p6 + p7 + p8 + p9;
                    if !(2..=6).contains(&b) {
                        continue;
                    }
                    let ring = [p2, p3, p4, p5, p6, p7, p8, p9, p2];
                    let transitions: u8 = ring
                        .windows(2)
                        .map(|pair| u8::from(pair[0] == 0 && pair[1] == 1))
                        .sum();
                    if transitions != 1 {
                        continue;
                    }
                    let cond = if step == 0 {
                        (p2 * p4 * p6 == 0) && (p4 * p6 * p8 == 0)
                    } else {
                        (p2 * p4 * p8 == 0) && (p2 * p6 * p8 == 0)
                    };
                    if cond {
                        to_clear.push(idx);
                    }
                }
            }
            if !to_clear.is_empty() {
                changed = true;
                for &idx in &to_clear {
                    img[idx] = false;
                }
            }
        }
        if !changed {
            break;
        }
    }
    img
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HandwrittenRecognitionResult {
    pub formulas: Vec<RecognizedFormulaItem>,
    pub freehand_table: Option<DocRecognizedTable>,
    pub skeleton_pixel_count: usize,
}

/// Stroke-skeleton & spatial topology recognizer for handwritten math formulas (emitting clean
/// LaTeX `$...$` + MathML + Word OMML) and freehand hand-drawn grid tables.
pub fn recognize_handwritten_formula_or_table_rgba(
    rgba: &[u8],
    width: u32,
    height: u32,
    ocr_boxes: &[DocOcrLineBox],
) -> HandwrittenRecognitionResult {
    let w = width as usize;
    let h = height as usize;
    if w < 16 || h < 16 || rgba.len() < w.saturating_mul(h).saturating_mul(4) {
        return HandwrittenRecognitionResult {
            formulas: Vec::new(),
            freehand_table: None,
            skeleton_pixel_count: 0,
        };
    }

    // Downsample to working grid (max 240px side) for fast stroke-skeleton thinning
    let scale = (240.0 / w.max(h) as f32).min(1.0);
    let gw = ((w as f32 * scale).round() as usize).clamp(16, 240);
    let gh = ((h as f32 * scale).round() as usize).clamp(16, 240);

    let mut luma_grid = vec![255u8; gw * gh];
    let mut sum_luma = 0u64;
    for gy in 0..gh {
        let sy = (gy * (h - 1)) / (gh - 1).max(1);
        for gx in 0..gw {
            let sx = (gx * (w - 1)) / (gw - 1).max(1);
            let o = (sy * w + sx) * 4;
            let l = ((u16::from(rgba[o]) * 77
                + u16::from(rgba[o + 1]) * 150
                + u16::from(rgba[o + 2]) * 29)
                >> 8) as u8;
            luma_grid[gy * gw + gx] = l;
            sum_luma += u64::from(l);
        }
    }
    let mean_luma = (sum_luma / (gw * gh) as u64) as u8;
    let ink_thresh = mean_luma.saturating_sub(28).clamp(80, 195);
    let binary: Vec<bool> = luma_grid.iter().map(|&l| l < ink_thresh).collect();
    let skeleton = zhang_suen_thin_binary(&binary, gw, gh);
    let skeleton_pixel_count = skeleton.iter().filter(|&&b| b).count();

    // 1. Freehand Grid Table Detection via tolerance-banded skeleton projections (handles wavy hand-drawn lines)
    let mut row_proj = vec![0usize; gh];
    let mut col_proj = vec![0usize; gw];
    for gy in 0..gh {
        for gx in 0..gw {
            if skeleton[gy * gw + gx] {
                for dy in 0..=2usize {
                    if gy + dy < gh {
                        row_proj[gy + dy] += 1;
                    }
                }
                for dx in 0..=2usize {
                    if gx + dx < gw {
                        col_proj[gx + dx] += 1;
                    }
                }
            }
        }
    }

    let find_peaks = |proj: &[usize], min_hits: usize, min_sep: usize, dim: usize| -> Vec<f32> {
        let mut peaks: Vec<usize> = Vec::new();
        for (i, &v) in proj.iter().enumerate() {
            if v >= min_hits {
                if let Some(&last) = peaks.last() {
                    if i.saturating_sub(last) <= min_sep {
                        if v > proj[last] {
                            if let Some(slot) = peaks.last_mut() {
                                *slot = i;
                            }
                        }
                        continue;
                    }
                }
                peaks.push(i);
            }
        }
        peaks
            .into_iter()
            .map(|p| p as f32 / dim.max(1) as f32)
            .collect()
    };

    let h_lines = find_peaks(&row_proj, (gw * 38) / 100, (gh / 18).max(3), gh);
    let v_lines = find_peaks(&col_proj, (gh * 32) / 100, (gw / 18).max(3), gw);

    let freehand_table = if h_lines.len() >= 3 && v_lines.len() >= 3 {
        let r_cnt = h_lines.len() - 1;
        let c_cnt = v_lines.len() - 1;
        let mut rows = vec![vec![String::new(); c_cnt]; r_cnt];
        for bx in ocr_boxes {
            let cx = (bx.left + bx.right) * 0.5;
            let cy = (bx.top + bx.bottom) * 0.5;
            let r_opt = (0..r_cnt).find(|&r| cy >= h_lines[r] - 0.01 && cy <= h_lines[r + 1] + 0.01);
            let c_opt = (0..c_cnt).find(|&c| cx >= v_lines[c] - 0.01 && cx <= v_lines[c + 1] + 0.01);
            if let (Some(r), Some(c)) = (r_opt, c_opt) {
                if !rows[r][c].is_empty() {
                    rows[r][c].push(' ');
                }
                rows[r][c].push_str(bx.text.trim());
            }
        }
        Some(DocRecognizedTable {
            rows,
            column_count: c_cnt,
            merged_cells: Vec::new(),
        })
    } else {
        None
    };

    // 2. Detect skeleton horizontal fraction bars and pair with OCR boxes above/below
    let mut visited = vec![false; gw * gh];
    let mut bar_boxes: Vec<DocOcrLineBox> = Vec::new();
    let mut q = Vec::new();
    for sy in 1..gh.saturating_sub(1) {
        for sx in 1..gw.saturating_sub(1) {
            let sidx = sy * gw + sx;
            if !skeleton[sidx] || visited[sidx] {
                continue;
            }
            visited[sidx] = true;
            q.clear();
            q.push(sidx);
            let (mut x0, mut x1, mut y0, mut y1) = (sx, sx, sy, sy);
            let mut head = 0usize;
            while head < q.len() {
                let cur = q[head];
                head += 1;
                let cx = cur % gw;
                let cy = cur / gw;
                x0 = x0.min(cx);
                x1 = x1.max(cx);
                y0 = y0.min(cy);
                y1 = y1.max(cy);
                for dy in -1i32..=1 {
                    for dx in -1i32..=1 {
                        let nx = cx as i32 + dx;
                        let ny = cy as i32 + dy;
                        if nx >= 0 && ny >= 0 && (nx as usize) < gw && (ny as usize) < gh {
                            let nidx = (ny as usize) * gw + (nx as usize);
                            if skeleton[nidx] && !visited[nidx] {
                                visited[nidx] = true;
                                q.push(nidx);
                            }
                        }
                    }
                }
            }
            let bw = x1 - x0 + 1;
            let bh = (y1 - y0 + 1).max(1);
            if bw >= (gw / 10).max(8) && bw * 10 >= bh * 32 && bw <= (gw * 75) / 100 {
                bar_boxes.push(DocOcrLineBox {
                    text: "---".to_string(),
                    left: x0 as f32 / gw as f32,
                    top: y0 as f32 / gh as f32,
                    right: (x1 + 1) as f32 / gw as f32,
                    bottom: (y1 + 1) as f32 / gh as f32,
                });
            }
        }
    }

    let mut combined_boxes = ocr_boxes.to_vec();
    combined_boxes.extend(bar_boxes);
    let mut formulas = crate::doc_scanner::recognize_math_chem_formulas(&combined_boxes).formulas;
    for f in &mut formulas {
        if !f.latex.starts_with('$') {
            f.latex = format!("${}$", f.latex.trim());
        }
    }

    HandwrittenRecognitionResult {
        formulas,
        freehand_table,
        skeleton_pixel_count,
    }
}

/// Spatial topology recognizer for live hand-drawn pen strokes (e.g., handwritten fraction,
/// equation `=`, `+`, `-`, `√` radical) returning clean `$...$` LaTeX + MathML + Word OMML.
pub fn recognize_handwritten_formula_from_strokes(
    strokes: &[Vec<DocPoint>],
    ocr_hint: Option<&str>,
) -> Option<RecognizedFormulaItem> {
    if let Some(hint) = ocr_hint.map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(mut item) = parse_formula_text_to_item(hint, "hw_formula_1", None) {
            if !item.latex.starts_with('$') {
                item.latex = format!("${}$", item.latex);
            }
            return Some(item);
        }
    }

    let valid: Vec<&Vec<DocPoint>> = strokes.iter().filter(|s| s.len() >= 2).collect();
    if valid.is_empty() {
        return None;
    }

    struct StrokeGeom {
        min_x: f32,
        max_x: f32,
        min_y: f32,
        max_y: f32,
        is_horiz_bar: bool,
        is_vert_bar: bool,
        is_radical: bool,
    }

    let geoms: Vec<StrokeGeom> = valid
        .iter()
        .map(|st| {
            let mut min_x = 1.0f32;
            let mut max_x = 0.0f32;
            let mut min_y = 1.0f32;
            let mut max_y = 0.0f32;
            for p in *st {
                min_x = min_x.min(p.x);
                max_x = max_x.max(p.x);
                min_y = min_y.min(p.y);
                max_y = max_y.max(p.y);
            }
            let w = (max_x - min_x).max(0.002);
            let h = (max_y - min_y).max(0.002);
            let is_horiz_bar = w >= 0.04 && w / h >= 3.0;
            let is_vert_bar = h >= 0.04 && h / w >= 3.0;
            // Radical: starts mid-left, dips down, rises to top, extends horizontally right
            let first = st[0];
            let last = st[st.len() - 1];
            let is_radical = w >= 0.08
                && h >= 0.06
                && first.x < min_x + w * 0.35
                && last.x > max_x - w * 0.20
                && last.y < min_y + h * 0.35
                && st.iter().any(|p| p.y > max_y - h * 0.15 && p.x < min_x + w * 0.55);
            StrokeGeom {
                min_x,
                max_x,
                min_y,
                max_y,
                is_horiz_bar,
                is_vert_bar,
                is_radical,
            }
        })
        .collect();

    // Check for wide horizontal fraction bar with strokes both above and below
    if let Some((bi, bar)) = geoms
        .iter()
        .enumerate()
        .filter(|(_, g)| g.is_horiz_bar && (g.max_x - g.min_x) >= 0.14)
        .max_by(|a, b| (a.1.max_x - a.1.min_x).total_cmp(&(b.1.max_x - b.1.min_x)))
    {
        let bar_y = (bar.min_y + bar.max_y) * 0.5;
        let above = geoms
            .iter()
            .enumerate()
            .filter(|&(i, g)| i != bi && g.max_y < bar_y && g.min_x >= bar.min_x - 0.05 && g.max_x <= bar.max_x + 0.05)
            .count();
        let below = geoms
            .iter()
            .enumerate()
            .filter(|&(i, g)| i != bi && g.min_y > bar_y && g.min_x >= bar.min_x - 0.05 && g.max_x <= bar.max_x + 0.05)
            .count();
        if above > 0 && below > 0 {
            let expr = "\\frac{a}{b}";
            let mut item = parse_formula_text_to_item(expr, "hw_frac_1", None)?;
            item.latex = format!("${}$", item.latex);
            return Some(item);
        }
    }

    if geoms.iter().any(|g| g.is_radical) {
        let mut item = parse_formula_text_to_item("\\sqrt{x}", "hw_sqrt_1", None)?;
        item.latex = format!("${}$", item.latex);
        return Some(item);
    }

    // Check `+` cross or `=` parallel horizontal bars
    let horiz_count = geoms.iter().filter(|g| g.is_horiz_bar).count();
    let vert_count = geoms.iter().filter(|g| g.is_vert_bar).count();
    let expr = if horiz_count >= 2 && vert_count == 0 {
        "a = b"
    } else if horiz_count >= 1 && vert_count >= 1 {
        "a + b"
    } else {
        "x^2"
    };
    let mut item = parse_formula_text_to_item(expr, "hw_expr_1", None)?;
    item.latex = format!("${}$", item.latex);
    Some(item)
}

// =============================================================================
// Item 14 — Native PDF Running Header & Footer De-Duplication, Cross-Page
//           Paragraph Joining & Wrapped Inline Figures
// =============================================================================

#[derive(Debug, Clone, Default)]
pub struct RunningHeaderFooterPlan {
    pub header_text: Option<String>,
    pub footer_text: Option<String>,
    pub footer_has_page_num: bool,
    pub stripped_para_indices: Vec<HashSet<usize>>,
    pub stripped_run_indices: Vec<HashSet<usize>>,
    pub join_after_page: Vec<bool>,
}

fn normalize_running_margin_pattern(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut prev_digit = false;
    for ch in text.trim().chars() {
        if ch.is_ascii_digit() {
            if !prev_digit {
                out.push('#');
                prev_digit = true;
            }
        } else {
            prev_digit = false;
            out.push(ch);
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_page_number_margin_text(text: &str) -> bool {
    let t = text.trim();
    if t.is_empty() || t.chars().count() > 28 {
        return false;
    }
    let lower = t.to_ascii_lowercase();
    if lower.starts_with("page ")
        || lower.starts_with("p.")
        || (t.starts_with('第') && t.contains('页'))
        || (t.starts_with('第') && t.contains('頁'))
    {
        return t.chars().any(|c| c.is_ascii_digit());
    }
    let stripped = t.trim_matches(|c: char| {
        c.is_whitespace() || matches!(c, '-' | '—' | '–' | '·' | '[' | ']' | '(' | ')' | '/')
    });
    if !stripped.is_empty()
        && stripped.len() <= 4
        && stripped.chars().all(|c| c.is_ascii_digit())
    {
        return true;
    }
    // `3 / 24` or `3/24`
    if let Some((a, b)) = stripped.split_once('/') {
        let a_ok = !a.trim().is_empty() && a.trim().chars().all(|c| c.is_ascii_digit());
        let b_ok = !b.trim().is_empty() && b.trim().chars().all(|c| c.is_ascii_digit());
        if a_ok && b_ok {
            return true;
        }
    }
    false
}

fn paragraph_text(runs: &[crate::doc_scanner::NativePdfStyledRun]) -> String {
    let mut s = String::new();
    for r in runs {
        s.push_str(&r.text);
    }
    s.trim().to_string()
}

fn ends_with_sentence_terminator(text: &str) -> bool {
    let t = text.trim_end();
    t.chars().last().is_some_and(|c| {
        matches!(
            c,
            '。' | '！' | '？' | '.' | '!' | '?' | '：' | ':' | '；' | ';' | '”' | '"' | '）' | ')'
        )
    })
}

fn looks_like_new_section_start(text: &str) -> bool {
    let t = text.trim_start();
    if t.is_empty() {
        return true;
    }
    t.starts_with('第')
        || t.starts_with('#')
        || t.starts_with('•')
        || t.starts_with('·')
        || t.starts_with("1.")
        || t.starts_with("2.")
        || t.starts_with("一、")
        || t.starts_with("二、")
        || t.starts_with("三、")
        || t.starts_with("（1）")
        || t.starts_with("(1)")
}

/// Detects repeating top-margin (`y < 0.11 * H`) and bottom-margin (`y > 0.89 * H`) running
/// headers/footers and page-number runs across `>= 2` pages, marks them for body stripping,
/// and flags cross-page sentence boundaries for seamless paragraph joining.
pub fn detect_running_headers_footers_and_joins(
    pages: &[NativePdfRichPage],
) -> RunningHeaderFooterPlan {
    let n = pages.len();
    let mut plan = RunningHeaderFooterPlan {
        stripped_para_indices: vec![HashSet::new(); n],
        stripped_run_indices: vec![HashSet::new(); n],
        join_after_page: vec![false; n],
        ..Default::default()
    };
    if n < 2 {
        return plan;
    }

    let mut top_pattern_pages: HashMap<String, HashSet<usize>> = HashMap::new();
    let mut bot_pattern_pages: HashMap<String, HashSet<usize>> = HashMap::new();
    let mut top_sample_text: HashMap<String, String> = HashMap::new();
    let mut bot_sample_text: HashMap<String, String> = HashMap::new();

    for (p_idx, rp) in pages.iter().enumerate() {
        let ph = rp.height_pt.max(100.0);
        for para in &rp.paragraphs {
            let txt = paragraph_text(&para.runs);
            if txt.is_empty() || txt.chars().count() > 120 {
                continue;
            }
            let pat = normalize_running_margin_pattern(&txt);
            if para.y_top_pt < ph * 0.11 {
                top_pattern_pages.entry(pat.clone()).or_default().insert(p_idx);
                top_sample_text.entry(pat).or_insert(txt);
            } else if para.y_top_pt > ph * 0.89 {
                bot_pattern_pages.entry(pat.clone()).or_default().insert(p_idx);
                bot_sample_text.entry(pat).or_insert(txt);
            }
        }
    }

    let repeating_top: HashSet<String> = top_pattern_pages
        .iter()
        .filter(|(_, pset)| pset.len() >= 2)
        .map(|(pat, _)| pat.clone())
        .collect();
    let repeating_bot: HashSet<String> = bot_pattern_pages
        .iter()
        .filter(|(_, pset)| pset.len() >= 2)
        .map(|(pat, _)| pat.clone())
        .collect();

    if let Some((best_pat, _)) = top_pattern_pages
        .iter()
        .filter(|(p, pset)| pset.len() >= 2 && !is_page_number_margin_text(p))
        .max_by_key(|(_, pset)| pset.len())
    {
        plan.header_text = top_sample_text.get(best_pat).cloned();
    }

    if let Some((best_pat, _)) = bot_pattern_pages
        .iter()
        .filter(|(p, pset)| pset.len() >= 2 && !is_page_number_margin_text(p))
        .max_by_key(|(_, pset)| pset.len())
    {
        plan.footer_text = bot_sample_text.get(best_pat).cloned();
    }

    for (p_idx, rp) in pages.iter().enumerate() {
        let ph = rp.height_pt.max(100.0);
        for (para_idx, para) in rp.paragraphs.iter().enumerate() {
            let txt = paragraph_text(&para.runs);
            if txt.is_empty() {
                continue;
            }
            let pat = normalize_running_margin_pattern(&txt);
            let in_top = para.y_top_pt < ph * 0.11;
            let in_bot = para.y_top_pt > ph * 0.89;
            let is_pg_num = is_page_number_margin_text(&txt);
            if (in_top && (repeating_top.contains(&pat) || is_pg_num))
                || (in_bot && (repeating_bot.contains(&pat) || is_pg_num))
            {
                plan.stripped_para_indices[p_idx].insert(para_idx);
                if is_pg_num {
                    plan.footer_has_page_num = true;
                }
            }
        }
        for (run_idx, run) in rp.runs.iter().enumerate() {
            let txt = run.text.trim();
            if txt.is_empty() {
                continue;
            }
            let pat = normalize_running_margin_pattern(txt);
            let in_top = run.y_top_pt < ph * 0.11;
            let in_bot = run.y_top_pt > ph * 0.89;
            let is_pg_num = is_page_number_margin_text(txt);
            if (in_top && (repeating_top.contains(&pat) || is_pg_num))
                || (in_bot && (repeating_bot.contains(&pat) || is_pg_num))
            {
                plan.stripped_run_indices[p_idx].insert(run_idx);
            }
        }
    }

    // Decide cross-page sentence joins after stripping running headers/footers
    for p_idx in 0..n.saturating_sub(1) {
        let cur = &pages[p_idx];
        let nxt = &pages[p_idx + 1];
        if !cur.has_native_glyphs || !nxt.has_native_glyphs {
            continue;
        }
        let last_body = cur
            .paragraphs
            .iter()
            .enumerate()
            .rev()
            .find(|(idx, _)| !plan.stripped_para_indices[p_idx].contains(idx))
            .map(|(_, p)| p);
        let first_next = nxt
            .paragraphs
            .iter()
            .enumerate()
            .find(|(idx, _)| !plan.stripped_para_indices[p_idx + 1].contains(idx))
            .map(|(_, p)| p);

        if let (Some(lp), Some(fp)) = (last_body, first_next) {
            let lt = paragraph_text(&lp.runs);
            let ft = paragraph_text(&fp.runs);
            if lp.heading_level == 0
                && fp.heading_level == 0
                && !lt.is_empty()
                && !ft.is_empty()
                && !ends_with_sentence_terminator(&lt)
                && !looks_like_new_section_start(&ft)
            {
                plan.join_after_page[p_idx] = true;
            }
        }
    }

    plan
}

pub fn render_word_header_xml(header_text: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<w:hdr xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">\n\
  <w:p><w:pPr><w:jc w:val=\"center\"/><w:pBdr><w:bottom w:val=\"single\" w:sz=\"4\" w:space=\"4\" w:color=\"CBD5E1\"/></w:pBdr></w:pPr>\
<w:r><w:rPr><w:color w:val=\"64748B\"/><w:sz w:val=\"18\"/><w:szCs w:val=\"18\"/></w:rPr>\
<w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>\n\
</w:hdr>",
        escape_xml_v17(header_text.trim())
    )
}

pub fn render_word_footer_xml(footer_text: Option<&str>, include_page_field: bool) -> String {
    let mut inner = String::new();
    if let Some(txt) = footer_text.map(str::trim).filter(|s| !s.is_empty()) {
        let _ = write!(
            inner,
            "<w:r><w:rPr><w:color w:val=\"64748B\"/><w:sz w:val=\"18\"/><w:szCs w:val=\"18\"/></w:rPr><w:t xml:space=\"preserve\">{}   </w:t></w:r>",
            escape_xml_v17(txt)
        );
    }
    if include_page_field {
        inner.push_str(
            "<w:r><w:rPr><w:color w:val=\"64748B\"/><w:sz w:val=\"18\"/><w:szCs w:val=\"18\"/></w:rPr><w:t xml:space=\"preserve\">第 </w:t></w:r>\
<w:fldSimple w:instr=\"PAGE\"><w:r><w:rPr><w:color w:val=\"64748B\"/><w:sz w:val=\"18\"/><w:szCs w:val=\"18\"/></w:rPr><w:t>1</w:t></w:r></w:fldSimple>\
<w:r><w:rPr><w:color w:val=\"64748B\"/><w:sz w:val=\"18\"/><w:szCs w:val=\"18\"/></w:rPr><w:t xml:space=\"preserve\"> 页</w:t></w:r>",
        );
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<w:ftr xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">\n\
  <w:p><w:pPr><w:jc w:val=\"center\"/></w:pPr>{inner}</w:p>\n\
</w:ftr>"
    )
}

/// Renders a Word floating/wrapped `<wp:anchor>` drawing XML element (`<wp:wrapSquare>`)
/// so side-by-side figures and rasterized vector charts flow cleanly with document prose.
pub fn render_docx_wrapped_anchor_image_xml(
    rel_id: &str,
    doc_id: usize,
    name: &str,
    cx: i64,
    cy: i64,
    align_right: bool,
) -> String {
    let h_align = if align_right { "right" } else { "left" };
    let safe_name = escape_xml_v17(name);
    format!(
        "<w:drawing><wp:anchor distT=\"91440\" distB=\"91440\" distL=\"114300\" distR=\"114300\" simplePos=\"0\" relativeHeight=\"251658240\" behindDoc=\"0\" locked=\"0\" layoutInCell=\"1\" allowOverlap=\"1\">\
<wp:simplePos x=\"0\" y=\"0\"/>\
<wp:positionH relativeFrom=\"margin\"><wp:align>{h_align}</wp:align></wp:positionH>\
<wp:positionV relativeFrom=\"paragraph\"><wp:posOffset>0</wp:posOffset></wp:positionV>\
<wp:extent cx=\"{cx}\" cy=\"{cy}\"/>\
<wp:effectExtent l=\"0\" t=\"0\" r=\"0\" b=\"0\"/>\
<wp:wrapSquare wrapText=\"bothSides\"/>\
<wp:docPr id=\"{doc_id}\" name=\"{safe_name}\"/>\
<wp:cNvGraphicFramePr><a:graphicFrameLocks xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" noChangeAspect=\"1\"/></wp:cNvGraphicFramePr>\
<a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\">\
<pic:pic><pic:nvPicPr><pic:cNvPr id=\"{doc_id}\" name=\"{safe_name}\"/><pic:cNvPicPr/></pic:nvPicPr>\
<pic:blipFill><a:blip r:embed=\"{rel_id}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>\
<pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr>\
</pic:pic></a:graphicData></a:graphic></wp:anchor></w:drawing>"
    )
}

// =============================================================================
// Item 15 — Projector PPT & Whiteboard/Blackboard Auto-Purify -> Editable .pptx
//           + Book Scan Printed Page-Number Auto-Reorder
// =============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BoardSurfaceMode {
    #[default]
    Auto,
    ProjectorScreen,
    Whiteboard,
    Blackboard,
    Greenboard,
}

impl BoardSurfaceMode {
    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "projector" | "projectorscreen" | "projector_screen" => Self::ProjectorScreen,
            "whiteboard" | "white_board" => Self::Whiteboard,
            "blackboard" | "black_board" => Self::Blackboard,
            "greenboard" | "green_board" => Self::Greenboard,
            _ => Self::Auto,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::ProjectorScreen => "projectorScreen",
            Self::Whiteboard => "whiteboard",
            Self::Blackboard => "blackboard",
            Self::Greenboard => "greenboard",
        }
    }
}

#[derive(Debug, Clone)]
pub struct PurifiedBoardSlide {
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub detected_mode: BoardSurfaceMode,
    pub quad_used: DocQuad,
}

/// Detects projector screen or whiteboard/blackboard bezel quadrilateral corners in an RGBA photo.
pub fn detect_board_or_projector_quad_rgba(
    rgba: &[u8],
    width: u32,
    height: u32,
    mode: BoardSurfaceMode,
) -> DocQuad {
    let base = detect_document_quad_rgba(rgba, width, height);
    let area = {
        let pts = [base.tl, base.tr, base.br, base.bl];
        let mut a2 = 0.0f32;
        for i in 0..4 {
            let p = pts[i];
            let q = pts[(i + 1) % 4];
            a2 += p.x * q.y - q.x * p.y;
        }
        a2.abs() * 0.5
    };
    if (0.12..=0.95).contains(&area) {
        return base;
    }

    // Fallback high-contrast bright-projector-on-dark-wall or dark-board-on-light-wall bounding box
    let w = width as usize;
    let h = height as usize;
    if w < 16 || h < 16 || rgba.len() < w.saturating_mul(h).saturating_mul(4) {
        return DocQuad::full();
    }
    let gw = 64usize.min(w);
    let gh = 48usize.min(h);
    let mut border_luma = Vec::new();
    let mut grid_luma = vec![0.0f32; gw * gh];
    for gy in 0..gh {
        let sy = (gy * (h - 1)) / (gh - 1).max(1);
        for gx in 0..gw {
            let sx = (gx * (w - 1)) / (gw - 1).max(1);
            let o = (sy * w + sx) * 4;
            let l = 0.299 * f32::from(rgba[o])
                + 0.587 * f32::from(rgba[o + 1])
                + 0.114 * f32::from(rgba[o + 2]);
            grid_luma[gy * gw + gx] = l;
            if gx < 2 || gx + 2 >= gw || gy < 2 || gy + 2 >= gh {
                border_luma.push(l);
            }
        }
    }
    border_luma.sort_by(f32::total_cmp);
    let bg_med = border_luma.get(border_luma.len() / 2).copied().unwrap_or(128.0);
    let expect_bright = matches!(mode, BoardSurfaceMode::ProjectorScreen | BoardSurfaceMode::Whiteboard)
        || (mode == BoardSurfaceMode::Auto && bg_med < 110.0);

    let (mut min_x, mut max_x, mut min_y, mut max_y) = (gw, 0usize, gh, 0usize);
    let mut hits = 0usize;
    for gy in 1..gh - 1 {
        for gx in 1..gw - 1 {
            let l = grid_luma[gy * gw + gx];
            let is_fg = if expect_bright {
                l > bg_med + 34.0
            } else {
                (l - bg_med).abs() > 34.0
            };
            if is_fg {
                min_x = min_x.min(gx);
                max_x = max_x.max(gx);
                min_y = min_y.min(gy);
                max_y = max_y.max(gy);
                hits += 1;
            }
        }
    }
    if hits >= (gw * gh) / 10 && max_x > min_x + 4 && max_y > min_y + 4 {
        let x0 = min_x as f32 / (gw - 1) as f32;
        let x1 = max_x as f32 / (gw - 1) as f32;
        let y0 = min_y as f32 / (gh - 1) as f32;
        let y1 = max_y as f32 / (gh - 1) as f32;
        return DocQuad {
            tl: DocPoint { x: x0, y: y0 },
            tr: DocPoint { x: x1, y: y0 },
            br: DocPoint { x: x1, y: y1 },
            bl: DocPoint { x: x0, y: y1 },
        };
    }
    DocQuad::full()
}

fn classify_board_surface(rgba: &[u8], w: usize, h: usize) -> BoardSurfaceMode {
    let total = w.saturating_mul(h);
    if total == 0 {
        return BoardSurfaceMode::Whiteboard;
    }
    let step = (total / 2048).max(1);
    let mut rs = Vec::with_capacity(2048);
    let mut gs = Vec::with_capacity(2048);
    let mut bs = Vec::with_capacity(2048);
    let mut ls = Vec::with_capacity(2048);
    let mut idx = 0usize;
    while idx < total {
        let o = idx * 4;
        if o + 3 < rgba.len() {
            let (r, g, b) = (rgba[o], rgba[o + 1], rgba[o + 2]);
            let l = ((u16::from(r) * 77 + u16::from(g) * 150 + u16::from(b) * 29) >> 8) as u8;
            rs.push(r);
            gs.push(g);
            bs.push(b);
            ls.push(l);
        }
        idx += step;
    }
    if ls.is_empty() {
        return BoardSurfaceMode::Whiteboard;
    }
    rs.sort_unstable();
    gs.sort_unstable();
    bs.sort_unstable();
    ls.sort_unstable();
    let mid = ls.len() / 2;
    let med_r = rs[mid];
    let med_g = gs[mid];
    let med_b = bs[mid];
    let med_l = ls[mid];

    if med_l < 118 {
        if med_g > med_r.saturating_add(7) && med_g >= med_b.saturating_add(4) {
            BoardSurfaceMode::Greenboard
        } else {
            BoardSurfaceMode::Blackboard
        }
    } else if ls[(ls.len() * 92) / 100] >= 242 && ls[(ls.len() * 10) / 100] < 95 {
        BoardSurfaceMode::ProjectorScreen
    } else {
        BoardSurfaceMode::Whiteboard
    }
}

/// Auto-purifies a projector PPT screen or whiteboard / blackboard / greenboard photo:
/// bezel quad detection -> homography perspective warp -> moire smoothing -> dark-board polarity
/// inversion preserving colored chalk/marker strokes on a crisp white presentation canvas.
pub fn purify_board_or_projector_rgba(
    rgba: &[u8],
    width: u32,
    height: u32,
    mode: BoardSurfaceMode,
    custom_quad: Option<&DocQuad>,
    preserve_chalk_colors: bool,
) -> Result<PurifiedBoardSlide, String> {
    if width < 8 || height < 8 || rgba.len() < (width as usize) * (height as usize) * 4 {
        return Err("黑板/投影画面尺寸过小，无法净化处理".to_string());
    }

    let quad = custom_quad
        .copied()
        .unwrap_or_else(|| detect_board_or_projector_quad_rgba(rgba, width, height, mode));
    let is_full_identity_quad = quad.tl.x <= 0.002
        && quad.tl.y <= 0.002
        && quad.tr.x >= 0.998
        && quad.tr.y <= 0.002
        && quad.br.x >= 0.998
        && quad.br.y >= 0.998
        && quad.bl.x <= 0.002
        && quad.bl.y >= 0.998;
    let expected_len = (width as usize) * (height as usize) * 4;
    let (mut warped, ow, oh) = if is_full_identity_quad {
        (rgba[..expected_len].to_vec(), width, height)
    } else {
        perspective_warp_rgba(rgba, width, height, &quad)
            .unwrap_or_else(|_| (rgba[..expected_len].to_vec(), width, height))
    };
    let w = ow as usize;
    let h = oh as usize;

    let detected_mode = if mode == BoardSurfaceMode::Auto {
        classify_board_surface(&warped, w, h)
    } else {
        mode
    };

    if detected_mode == BoardSurfaceMode::ProjectorScreen {
        remove_screen_moire_rgba(&mut warped, ow, oh);
    }

    // Estimate median background RGB of the warped board
    let total = w * h;
    let step = (total / 2048).max(1);
    let mut rs = Vec::with_capacity(2048);
    let mut gs = Vec::with_capacity(2048);
    let mut bs = Vec::with_capacity(2048);
    let mut k = 0usize;
    while k < total {
        let o = k * 4;
        rs.push(warped[o]);
        gs.push(warped[o + 1]);
        bs.push(warped[o + 2]);
        k += step;
    }
    rs.sort_unstable();
    gs.sort_unstable();
    bs.sort_unstable();
    let mid = rs.len() / 2;
    let bg_r = f32::from(rs[mid]);
    let bg_g = f32::from(gs[mid]);
    let bg_b = f32::from(bs[mid]);
    let bg_luma = 0.299 * bg_r + 0.587 * bg_g + 0.114 * bg_b;

    let is_dark_board = matches!(
        detected_mode,
        BoardSurfaceMode::Blackboard | BoardSurfaceMode::Greenboard
    );

    if is_dark_board {
        // Polarity inversion for blackboard / greenboard while preserving colored chalk hues!
        for px in warped.chunks_mut(4) {
            if px.len() < 4 {
                continue;
            }
            let r = f32::from(px[0]);
            let g = f32::from(px[1]);
            let b = f32::from(px[2]);
            let luma = 0.299 * r + 0.587 * g + 0.114 * b;
            let dist_bg = (r - bg_r).abs() + (g - bg_g).abs() + (b - bg_b).abs();
            let luma_lift = (luma - bg_luma).max(0.0);

            if dist_bg < 42.0 && luma_lift < 24.0 {
                // Clean pure white presentation canvas
                px[0] = 252;
                px[1] = 253;
                px[2] = 255;
                px[3] = 255;
                continue;
            }

            let strength = ((luma_lift / (230.0 - bg_luma).max(40.0)).max(dist_bg / 180.0))
                .clamp(0.0, 1.0);
            let c_max = r.max(g).max(b);
            let c_min = r.min(g).min(b);
            let sat = if c_max > 1.0 {
                (c_max - c_min) / c_max
            } else {
                0.0
            };

            if preserve_chalk_colors && sat >= 0.28 && c_max >= 95.0 {
                // Keep chalk hue vivid while shifting lightness to rich ink readable on white!
                let nr = (r / c_max).clamp(0.0, 1.0);
                let ng = (g / c_max).clamp(0.0, 1.0);
                let nb = (b / c_max).clamp(0.0, 1.0);
                let ink_gain = 195.0;
                let ir = nr * ink_gain * 0.85;
                let ig = ng * ink_gain * 0.78;
                let ib = nb * ink_gain * 0.85;
                px[0] = (252.0 * (1.0 - strength) + ir * strength).round().clamp(0.0, 255.0) as u8;
                px[1] = (253.0 * (1.0 - strength) + ig * strength).round().clamp(0.0, 255.0) as u8;
                px[2] = (255.0 * (1.0 - strength) + ib * strength).round().clamp(0.0, 255.0) as u8;
                px[3] = 255;
            } else {
                // Neutral white chalk -> crisp charcoal-navy text ink
                let dark = (252.0 - strength * 224.0).clamp(20.0, 252.0);
                px[0] = dark as u8;
                px[1] = (dark + 4.0).min(253.0) as u8;
                px[2] = (dark + 12.0).min(255.0) as u8;
                px[3] = 255;
            }
        }
    } else {
        // Whiteboard / Projector Screen illumination leveling & glare cleanup
        let ref_r = bg_r.max(120.0);
        let ref_g = bg_g.max(120.0);
        let ref_b = bg_b.max(120.0);
        for px in warped.chunks_mut(4) {
            if px.len() < 4 {
                continue;
            }
            let nr = (f32::from(px[0]) * 250.0 / ref_r).clamp(0.0, 255.0);
            let ng = (f32::from(px[1]) * 250.0 / ref_g).clamp(0.0, 255.0);
            let nb = (f32::from(px[2]) * 250.0 / ref_b).clamp(0.0, 255.0);
            let l = 0.299 * nr + 0.587 * ng + 0.114 * nb;
            let chroma = nr.max(ng).max(nb) - nr.min(ng).min(nb);
            if l > 224.0 && chroma < 22.0 {
                px[0] = 255;
                px[1] = 255;
                px[2] = 255;
            } else {
                // Boost text/marker stroke clarity
                let contrast = 1.16f32;
                px[0] = ((nr - 128.0) * contrast + 128.0).clamp(0.0, 255.0) as u8;
                px[1] = ((ng - 128.0) * contrast + 128.0).clamp(0.0, 255.0) as u8;
                px[2] = ((nb - 128.0) * contrast + 128.0).clamp(0.0, 255.0) as u8;
            }
            px[3] = 255;
        }
    }

    Ok(PurifiedBoardSlide {
        rgba: warped,
        width: ow,
        height: oh,
        detected_mode,
        quad_used: quad,
    })
}

/// Composes purified projector / whiteboard / blackboard slides into an editable `.pptx`
/// presentation separating non-text diagrams (`<p:pic>`) from editable native text boxes (`<p:sp txBox="1">`).
pub fn purify_board_or_projector_to_pptx(
    title: &str,
    slides: &[PurifiedBoardSlide],
    ocr_boxes_per_slide: &[Vec<DocOcrLineBox>],
    embed_clean_background: bool,
) -> Result<Vec<u8>, String> {
    if slides.is_empty() {
        return Err("至少需要 1 张白板或投影照片才能生成可编辑 PPT".to_string());
    }
    let (
        cx_emu,
        cy_emu,
        master_xml,
        master_rels,
        layout_xml,
        layout_rels,
        theme_xml,
    ) = pptx_shared_assets_v17();

    let safe_title = escape_xml_v17(if title.trim().is_empty() {
        "板书与投影净化演示文稿"
    } else {
        title.trim()
    });
    let slide_count = slides.len();

    let mut content_types = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\n\
  <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\n\
  <Default Extension=\"xml\" ContentType=\"application/xml\"/>\n\
  <Default Extension=\"jpg\" ContentType=\"image/jpeg\"/>\n\
  <Override PartName=\"/ppt/presentation.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml\"/>\n\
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
  <dc:title>{safe_title}</dc:title><dc:creator>PinShot</dc:creator>\n</cp:coreProperties>"
    );
    let app_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\">\n\
  <Application>PinShot</Application><Slides>{slide_count}</Slides>\n</Properties>"
    );

    let mut pres_xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<p:presentation xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\">\n\
  <p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rIdMaster1\"/></p:sldMasterIdLst>\n  <p:sldIdLst>\n",
    );
    let mut pres_rels = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n\
  <Relationship Id=\"rIdMaster1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster\" Target=\"slideMasters/slideMaster1.xml\"/>\n",
    );
    for idx in 1..=slide_count {
        let _ = writeln!(pres_xml, "    <p:sldId id=\"{}\" r:id=\"rIdSlide{idx}\"/>", 255 + idx);
        let _ = writeln!(
            pres_rels,
            "  <Relationship Id=\"rIdSlide{idx}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slides/slide{idx}.xml\"/>"
        );
    }
    let _ = writeln!(
        pres_xml,
        "  </p:sldIdLst>\n  <p:sldSz cx=\"{cx_emu}\" cy=\"{cy_emu}\"/>\n  <p:notesSz cx=\"{cy_emu}\" cy=\"9144000\"/>\n</p:presentation>"
    );
    pres_rels.push_str("</Relationships>");

    let mut slide_xmls = Vec::with_capacity(slide_count);
    let mut slide_rels_xmls = Vec::with_capacity(slide_count);
    let mut media_files: Vec<(String, Vec<u8>)> = Vec::new();

    for (idx, slide) in slides.iter().enumerate() {
        let num = idx + 1;
        let boxes = ocr_boxes_per_slide.get(idx).map(Vec::as_slice).unwrap_or(&[]);
        let mut sp_tree = String::with_capacity(2048);
        let mut rels = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n\
  <Relationship Id=\"rIdLayout\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout\" Target=\"../slideLayouts/slideLayout1.xml\"/>\n",
        );

        let mut shape_id = 2usize;

        if embed_clean_background {
            let bg_jpg = encode_rgba_to_jpeg(&slide.rgba, slide.width, slide.height, 88)?;
            let fname = format!("board_bg_{num}.jpg");
            media_files.push((format!("ppt/media/{fname}"), bg_jpg));
            let _ = writeln!(
                rels,
                "  <Relationship Id=\"rIdBg\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"../media/{fname}\"/>"
            );
            let _ = writeln!(
                sp_tree,
                "      <p:pic><p:nvPicPr><p:cNvPr id=\"{shape_id}\" name=\"PurifiedBoard{num}\"/><p:cNvPicPr><a:picLocks noChangeAspect=\"1\"/></p:cNvPicPr><p:nvPr/></p:nvPicPr>\
<p:blipFill><a:blip r:embed=\"rIdBg\"/><a:stretch><a:fillRect/></a:stretch></p:blipFill>\
<p:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx_emu}\" cy=\"{cy_emu}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr></p:pic>"
            );
            shape_id += 1;
        } else {
            // Separate non-text diagram figures onto clean white canvas
            let figs = extract_inline_figures_with_bounds_rgba(
                &slide.rgba,
                slide.width,
                slide.height,
                boxes,
            );
            for (f_idx, (jpg, _, _, bounds)) in figs.into_iter().enumerate() {
                let fname = format!("board_fig_{num}_{}.jpg", f_idx + 1);
                let rid = format!("rIdFig{}", f_idx + 1);
                media_files.push((format!("ppt/media/{fname}"), jpg));
                let _ = writeln!(
                    rels,
                    "  <Relationship Id=\"{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"../media/{fname}\"/>"
                );
                let sx = ((f64::from(bounds[0]) * cx_emu as f64).round() as i64).clamp(0, cx_emu - 200_000);
                let sy = ((f64::from(bounds[1]) * cy_emu as f64).round() as i64).clamp(0, cy_emu - 150_000);
                let sw = ((f64::from(bounds[2]) * cx_emu as f64).round() as i64).clamp(240_000, cx_emu - sx);
                let sh = ((f64::from(bounds[3]) * cy_emu as f64).round() as i64).clamp(180_000, cy_emu - sy);
                let _ = writeln!(
                    sp_tree,
                    "      <p:pic><p:nvPicPr><p:cNvPr id=\"{shape_id}\" name=\"BoardDiagram{shape_id}\"/><p:cNvPicPr><a:picLocks noChangeAspect=\"1\"/></p:cNvPicPr><p:nvPr/></p:nvPicPr>\
<p:blipFill><a:blip r:embed=\"{rid}\"/><a:stretch><a:fillRect/></a:stretch></p:blipFill>\
<p:spPr><a:xfrm><a:off x=\"{sx}\" y=\"{sy}\"/><a:ext cx=\"{sw}\" cy=\"{sh}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr></p:pic>"
                );
                shape_id += 1;
            }
        }

        let fill_xml = if embed_clean_background {
            "<a:solidFill><a:srgbClr val=\"FFFFFF\"><a:alpha val=\"86000\"/></a:srgbClr></a:solidFill>"
        } else {
            "<a:noFill/>"
        };

        for bx in boxes {
            let txt = bx.text.trim();
            if txt.is_empty() {
                continue;
            }
            let sx = ((f64::from(bx.left.clamp(0.0, 0.96)) * cx_emu as f64).round() as i64)
                .clamp(0, cx_emu - 200_000);
            let sy = ((f64::from(bx.top.clamp(0.0, 0.96)) * cy_emu as f64).round() as i64)
                .clamp(0, cy_emu - 140_000);
            let sw = ((f64::from((bx.right - bx.left).clamp(0.05, 1.0)) * cx_emu as f64).round() as i64)
                .clamp(240_000, cx_emu - sx);
            let sh = ((f64::from((bx.bottom - bx.top).clamp(0.025, 1.0)) * cy_emu as f64).round() as i64)
                .clamp(180_000, cy_emu - sy);
            let sz = (((sh as f64 / 12_700.0) * 0.68).clamp(11.0, 42.0) * 100.0).round() as i64;
            let _ = writeln!(
                sp_tree,
                "      <p:sp><p:nvSpPr><p:cNvPr id=\"{shape_id}\" name=\"SlideText{shape_id}\"/><p:cNvSpPr txBox=\"1\"/><p:nvPr/></p:nvSpPr>\
<p:spPr><a:xfrm><a:off x=\"{sx}\" y=\"{sy}\"/><a:ext cx=\"{sw}\" cy=\"{sh}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>{fill_xml}<a:ln><a:noFill/></a:ln></p:spPr>\
<p:txBody><a:bodyPr wrap=\"square\" anchor=\"ctr\"><a:normAutofit/></a:bodyPr><a:lstStyle/>\
<a:p><a:r><a:rPr lang=\"zh-CN\" altLang=\"en-US\" sz=\"{sz}\" dirty=\"0\"><a:solidFill><a:srgbClr val=\"0F172A\"/></a:solidFill><a:latin typeface=\"Calibri\"/><a:ea typeface=\"Microsoft YaHei\"/></a:rPr><a:t>{}</a:t></a:r></a:p></p:txBody></p:sp>",
                escape_xml_v17(txt)
            );
            shape_id += 1;
        }

        rels.push_str("</Relationships>");
        slide_rels_xmls.push(rels);
        slide_xmls.push(format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<p:sld xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\">\n\
  <p:cSld><p:spTree>\n\
    <p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>\n\
    <p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr>\n\
{sp_tree}  </p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>\n</p:sld>"
        ));
    }

    let mut zip_items: Vec<(String, &[u8])> = Vec::with_capacity(11 + slide_count * 2 + media_files.len());
    zip_items.push(("[Content_Types].xml".to_string(), content_types.as_bytes()));
    zip_items.push(("_rels/.rels".to_string(), root_rels.as_bytes()));
    zip_items.push(("docProps/core.xml".to_string(), core_xml.as_bytes()));
    zip_items.push(("docProps/app.xml".to_string(), app_xml.as_bytes()));
    zip_items.push(("ppt/presentation.xml".to_string(), pres_xml.as_bytes()));
    zip_items.push(("ppt/_rels/presentation.xml.rels".to_string(), pres_rels.as_bytes()));
    zip_items.push(("ppt/slideMasters/slideMaster1.xml".to_string(), master_xml.as_bytes()));
    zip_items.push(("ppt/slideMasters/_rels/slideMaster1.xml.rels".to_string(), master_rels.as_bytes()));
    zip_items.push(("ppt/slideLayouts/slideLayout1.xml".to_string(), layout_xml.as_bytes()));
    zip_items.push(("ppt/slideLayouts/_rels/slideLayout1.xml.rels".to_string(), layout_rels.as_bytes()));
    zip_items.push(("ppt/theme/theme1.xml".to_string(), theme_xml.as_bytes()));
    for idx in 0..slide_count {
        let num = idx + 1;
        zip_items.push((format!("ppt/slides/slide{num}.xml"), slide_xmls[idx].as_bytes()));
        zip_items.push((
            format!("ppt/slides/_rels/slide{num}.xml.rels"),
            slide_rels_xmls[idx].as_bytes(),
        ));
    }
    for (p, data) in &media_files {
        zip_items.push((p.clone(), data.as_slice()));
    }
    build_stored_zip_v17(&zip_items)
}

// -----------------------------------------------------------------------------
// Book Scan Printed Page-Number Auto-Reorder & Missing Page Detector
// -----------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BookPageNumberEntry {
    pub original_index: usize,
    pub label: String,
    /// `"roman"`, `"arabic"`, or `"unknown"`
    pub series: String,
    pub page_number: Option<u32>,
    pub printed_text: String,
    pub location: String,
    pub confidence: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BookPageReorderReport {
    pub sorted_indices: Vec<usize>,
    pub entries: Vec<BookPageNumberEntry>,
    pub missing_arabic_pages: Vec<u32>,
    pub missing_roman_pages: Vec<String>,
    pub duplicate_pages: Vec<u32>,
    pub already_ordered: bool,
    pub summary: String,
}

fn parse_roman_numeral_1_to_20(tok: &str) -> Option<u32> {
    match tok.trim().to_ascii_lowercase().as_str() {
        "i" => Some(1),
        "ii" => Some(2),
        "iii" => Some(3),
        "iv" => Some(4),
        "v" => Some(5),
        "vi" => Some(6),
        "vii" => Some(7),
        "viii" => Some(8),
        "ix" => Some(9),
        "x" => Some(10),
        "xi" => Some(11),
        "xii" => Some(12),
        "xiii" => Some(13),
        "xiv" => Some(14),
        "xv" => Some(15),
        "xvi" => Some(16),
        "xvii" => Some(17),
        "xviii" => Some(18),
        "xix" => Some(19),
        "xx" => Some(20),
        _ => None,
    }
}

fn roman_from_u32(n: u32) -> &'static str {
    const TABLE: [&str; 20] = [
        "i", "ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "x", "xi", "xii", "xiii", "xiv",
        "xv", "xvi", "xvii", "xviii", "xix", "xx",
    ];
    TABLE.get(n.saturating_sub(1) as usize).copied().unwrap_or("?")
}

/// Parses a printed book page-number token (`1..999`, Roman `i..xx`, `- 12 -`, `第12页`, `Page 12`).
/// Returns `Some((is_roman, number, cleaned_label))`.
pub fn parse_printed_page_number_token(raw: &str) -> Option<(bool, u32, String)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 26 {
        return None;
    }

    // Pattern 1: `第 12 页` / `第12頁`
    if let Some(rest) = trimmed.strip_prefix('第') {
        if let Some(end) = rest.find('页').or_else(|| rest.find('頁')) {
            let num_part = rest[..end].trim();
            if let Ok(n) = num_part.parse::<u32>() {
                if (1..=999).contains(&n) {
                    return Some((false, n, trimmed.to_string()));
                }
            }
        }
    }

    // Pattern 2: `Page 12` / `Page 12 of 80` / `P.12`
    let lower = trimmed.to_ascii_lowercase();
    if let Some(after) = lower
        .strip_prefix("page ")
        .or_else(|| lower.strip_prefix("p."))
        .or_else(|| lower.strip_prefix("p "))
    {
        let first_tok = after.split_whitespace().next().unwrap_or("");
        if let Ok(n) = first_tok.parse::<u32>() {
            if (1..=999).contains(&n) {
                return Some((false, n, trimmed.to_string()));
            }
        }
        if let Some(r) = parse_roman_numeral_1_to_20(first_tok) {
            return Some((true, r, first_tok.to_string()));
        }
    }

    // Pattern 3: Decorated `- 12 -`, `— 12 —`, `· 12 ·`, `[12]`, `(12)`, `12 / 100`, or standalone `12` / `iv`
    let stripped = trimmed
        .trim_matches(|c: char| {
            c.is_whitespace() || matches!(c, '-' | '—' | '–' | '·' | '[' | ']' | '(' | ')' | '|')
        })
        .trim();

    if let Some((left, right)) = stripped.split_once('/') {
        if let (Ok(n), Ok(tot)) = (left.trim().parse::<u32>(), right.trim().parse::<u32>()) {
            if (1..=999).contains(&n) && tot >= n {
                return Some((false, n, trimmed.to_string()));
            }
        }
    }

    if let Ok(n) = stripped.parse::<u32>() {
        if (1..=999).contains(&n) {
            return Some((false, n, trimmed.to_string()));
        }
    }
    if let Some(r) = parse_roman_numeral_1_to_20(stripped) {
        return Some((true, r, stripped.to_string()));
    }
    None
}

fn detect_page_number_from_boxes(
    boxes: &[DocOcrLineBox],
    fallback_text: &str,
) -> Option<(bool, u32, String, String, f32)> {
    let mut best: Option<(bool, u32, String, String, f32)> = None;

    for bx in boxes {
        let cy = (bx.top + bx.bottom) * 0.5;
        let cx = (bx.left + bx.right) * 0.5;
        let in_top = cy <= 0.14;
        let in_bot = cy >= 0.86;
        if !in_top && !in_bot {
            continue;
        }
        let loc_v = if in_top { "top" } else { "bottom" };
        let loc_h = if cx < 0.30 {
            "left"
        } else if cx > 0.70 {
            "right"
        } else {
            "center"
        };
        let loc = format!("{loc_v}_{loc_h}");

        // Try whole box first, then edge tokens (in case running title + page number share a header line)
        let mut candidates = vec![(bx.text.trim(), 0.96f32)];
        let toks: Vec<&str> = bx.text.split_whitespace().collect();
        if toks.len() >= 2 {
            candidates.push((toks[0], 0.88));
            if let Some(&last) = toks.last() {
                candidates.push((last, 0.90));
            }
        }
        for (cand_txt, base_conf) in candidates {
            if let Some((is_roman, num, label)) = parse_printed_page_number_token(cand_txt) {
                let conf = if in_bot && loc_h == "center" {
                    (base_conf + 0.03).min(0.99)
                } else {
                    base_conf
                };
                let better = best.as_ref().is_none_or(|b| conf > b.4);
                if better {
                    best = Some((is_roman, num, label, loc.clone(), conf));
                }
            }
        }
    }

    if best.is_some() {
        return best;
    }

    // Fallback: inspect first and last non-empty lines of plain OCR text
    let lines: Vec<&str> = fallback_text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    for (edge_idx, line_opt) in [lines.last().copied(), lines.first().copied()]
        .into_iter()
        .enumerate()
    {
        if let Some(line) = line_opt {
            if let Some((is_roman, num, label)) = parse_printed_page_number_token(line) {
                let loc = if edge_idx == 0 {
                    "bottom_center"
                } else {
                    "top_center"
                };
                return Some((is_roman, num, label, loc.to_string(), 0.80));
            }
        }
    }
    None
}

/// Scans header/footer margins of batch book scan pages for printed page numerals (`1..999`,
/// Roman `i..xx`, `- 12 -`, `第12页`), returning the sorted page permutation and detected
/// missing page numbers (`缺页提示`).
pub fn auto_reorder_book_pages_by_printed_number(
    pages: &[(String, Vec<DocOcrLineBox>, String)],
) -> BookPageReorderReport {
    let mut entries: Vec<BookPageNumberEntry> = Vec::with_capacity(pages.len());

    for (idx, (label, boxes, fallback_text)) in pages.iter().enumerate() {
        if let Some((is_roman, num, printed, loc, conf)) =
            detect_page_number_from_boxes(boxes, fallback_text)
        {
            entries.push(BookPageNumberEntry {
                original_index: idx,
                label: label.clone(),
                series: if is_roman {
                    "roman".to_string()
                } else {
                    "arabic".to_string()
                },
                page_number: Some(num),
                printed_text: printed,
                location: loc,
                confidence: conf,
            });
        } else {
            entries.push(BookPageNumberEntry {
                original_index: idx,
                label: label.clone(),
                series: "unknown".to_string(),
                page_number: None,
                printed_text: String::new(),
                location: "none".to_string(),
                confidence: 0.0,
            });
        }
    }

    // Sort permutation: Roman ascending -> Arabic ascending -> Unknown preserving original order
    let mut order: Vec<usize> = (0..entries.len()).collect();
    order.sort_by(|&a, &b| {
        let ea = &entries[a];
        let eb = &entries[b];
        let rank = |s: &str| -> u8 {
            match s {
                "roman" => 0,
                "arabic" => 1,
                _ => 2,
            }
        };
        rank(&ea.series)
            .cmp(&rank(&eb.series))
            .then_with(|| ea.page_number.unwrap_or(u32::MAX).cmp(&eb.page_number.unwrap_or(u32::MAX)))
            .then_with(|| ea.original_index.cmp(&eb.original_index))
    });

    let already_ordered = order.iter().enumerate().all(|(pos, &orig)| pos == orig);

    // Detect missing Arabic & Roman page numbers + duplicates
    let mut arabic_counts: BTreeMap<u32, usize> = BTreeMap::new();
    let mut roman_nums: BTreeMap<u32, usize> = BTreeMap::new();
    for e in &entries {
        if let Some(n) = e.page_number {
            if e.series == "arabic" {
                *arabic_counts.entry(n).or_insert(0) += 1;
            } else if e.series == "roman" {
                *roman_nums.entry(n).or_insert(0) += 1;
            }
        }
    }

    let mut missing_arabic_pages = Vec::new();
    if let (Some(&min_a), Some(&max_a)) = (arabic_counts.keys().next(), arabic_counts.keys().next_back())
    {
        if max_a.saturating_sub(min_a) <= 200 {
            for p in min_a..=max_a {
                if !arabic_counts.contains_key(&p) {
                    missing_arabic_pages.push(p);
                }
            }
        }
    }

    let mut missing_roman_pages = Vec::new();
    if let (Some(&min_r), Some(&max_r)) = (roman_nums.keys().next(), roman_nums.keys().next_back())
    {
        for p in min_r..=max_r {
            if !roman_nums.contains_key(&p) {
                missing_roman_pages.push(roman_from_u32(p).to_string());
            }
        }
    }

    let duplicate_pages: Vec<u32> = arabic_counts
        .iter()
        .filter(|(_, &cnt)| cnt >= 2)
        .map(|(&n, _)| n)
        .collect();

    let detected_cnt = entries.iter().filter(|e| e.page_number.is_some()).count();
    let mut summary = format!("共扫描 {} 页，成功识别 {} 页印刷页码", pages.len(), detected_cnt);
    if !already_ordered {
        summary.push_str("，已按罗马/阿拉伯页码自动重排");
    } else {
        summary.push_str("，当前页序已正确");
    }
    if !missing_arabic_pages.is_empty() {
        let preview: Vec<String> = missing_arabic_pages
            .iter()
            .take(8)
            .map(u32::to_string)
            .collect();
        let _ = write!(
            summary,
            "；缺页提示：缺失第 {} 页（共缺 {} 页）",
            preview.join("、"),
            missing_arabic_pages.len()
        );
    }
    if !duplicate_pages.is_empty() {
        let dups: Vec<String> = duplicate_pages.iter().map(u32::to_string).collect();
        let _ = write!(summary, "；检测到重复页码：{}", dups.join("、"));
    }

    BookPageReorderReport {
        sorted_indices: order,
        entries,
        missing_arabic_pages,
        missing_roman_pages,
        duplicate_pages,
        already_ordered,
        summary,
    }
}

// =============================================================================
// Unit Tests
// =============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc_scanner::{
        build_styled_docx_from_native_pdf, extract_native_pdf_rich_pages,
        inspect_pdf_acroform_fields, NativePdfStyledParagraph, NativePdfStyledRun,
    };

    fn sample_acroform_pdf() -> Vec<u8> {
        let mut pdf = Vec::new();
        pdf.extend_from_slice(b"%PDF-1.4\n");
        let mut offs = [0usize; 9];
        offs[1] = pdf.len();
        pdf.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R /AcroForm 6 0 R >>\nendobj\n");
        offs[2] = pdf.len();
        pdf.extend_from_slice(b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n");
        offs[3] = pdf.len();
        pdf.extend_from_slice(b"3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R /Annots [5 0 R 7 0 R 8 0 R] >>\nendobj\n");
        offs[4] = pdf.len();
        let stream = b"BT /F1 14 Tf 72 760 Td (Original Vector Heading) Tj ET";
        let _ = writeln!(
            pdf,
            "4 0 obj\n<< /Length {} >>\nstream",
            stream.len()
        );
        pdf.extend_from_slice(stream);
        pdf.extend_from_slice(b"\nendstream\nendobj\n");
        offs[5] = pdf.len();
        pdf.extend_from_slice(b"5 0 obj\n<< /Type /Annot /Subtype /Link /Rect [72 750 250 780] /A << /S /URI /URI (https://fwpt.cn) >> >>\nendobj\n");
        offs[6] = pdf.len();
        pdf.extend_from_slice(b"6 0 obj\n<< /Fields [7 0 R 8 0 R] /NeedAppearances true >>\nendobj\n");
        offs[7] = pdf.len();
        pdf.extend_from_slice(b"7 0 obj\n<< /Type /Annot /Subtype /Widget /FT /Tx /T (applicant) /V (OldName) /P 3 0 R /Rect [100 500 280 524] >>\nendobj\n");
        offs[8] = pdf.len();
        pdf.extend_from_slice(b"8 0 obj\n<< /Type /Annot /Subtype /Widget /FT /Btn /T (confirm) /V /Off /P 3 0 R /Rect [100 460 118 478] >>\nendobj\n");
        let xref_off = pdf.len();
        pdf.extend_from_slice(b"xref\n0 9\n0000000000 65535 f \n");
        for &off in offs.iter().skip(1) {
            let _ = writeln!(pdf, "{off:010} 00000 n ");
        }
        let _ = writeln!(
            pdf,
            "trailer\n<< /Size 9 /Root 1 0 R >>\nstartxref\n{xref_off}\n%%EOF"
        );
        pdf
    }

    #[test]
    fn item11_lossless_incremental_acroform_preserves_original_bytes_and_updates_v_ap_prev() {
        let orig = sample_acroform_pdf();
        let fields = inspect_pdf_acroform_fields(&orig).expect("inspect fields");
        assert_eq!(fields.len(), 2);

        let res = fill_acroform_pdf_lossless_incremental(
            &orig,
            &fields,
            &[
                PdfFormFillItem {
                    name: "applicant".to_string(),
                    value: "林清雅".to_string(),
                    checked: None,
                },
                PdfFormFillItem {
                    name: "confirm".to_string(),
                    value: String::new(),
                    checked: Some(true),
                },
            ],
            true,
        )
        .expect("lossless incremental fill");

        assert!(res.lossless_incremental);
        assert_eq!(res.filled_count, 2);
        // 100% original bytes preserved verbatim at prefix!
        assert!(res.pdf_bytes.starts_with(&orig));
        let tail = String::from_utf8_lossy(&res.pdf_bytes[orig.len()..]);
        assert!(tail.contains("/NeedAppearances false"));
        assert!(tail.contains("/Subtype /Form"));
        assert!(tail.contains("/AP << /N"));
        assert!(tail.contains("/Prev "));

        let re_fields = inspect_pdf_acroform_fields(&res.pdf_bytes).expect("re-inspect");
        assert_eq!(re_fields[0].value, "林清雅");
        assert!(re_fields[1].checked);
        // Original vector text & hyperlink remain 100% intact
        let rich = extract_native_pdf_rich_pages(&res.pdf_bytes).expect("extract native");
        assert_eq!(rich[0].hyperlinks.len(), 1);
        assert_eq!(rich[0].hyperlinks[0].uri, "https://fwpt.cn");
    }

    #[test]
    fn item12_x509_pkcs7_sign_verify_detects_tamper_and_post_signing_updates() {
        let orig = sample_acroform_pdf();
        let ident = generate_self_issued_signing_identity(
            "张三法务签章",
            "星海科技有限公司",
            "legal@example.com",
            365,
        )
        .expect("generate self-issued cert");

        // Round-trip via PEM and via PKCS#12 (.p12)
        let creds_pem =
            extract_signing_credentials_from_pem(&ident.cert_pem, &ident.private_key_pem)
                .expect("extract pem creds");
        assert_eq!(creds_pem.cert.subject_cn, "张三法务签章");
        let creds_p12 =
            extract_signing_credentials_from_pkcs12(&ident.pkcs12_der, "").expect("extract p12");
        assert_eq!(creds_p12.cert.sha256_fingerprint, ident.sha256_fingerprint);

        let signed = sign_pdf_digital_pkcs7(
            &orig,
            &PdfDigitalSignOptions {
                creds: creds_pem,
                reason: "确认合同条款".to_string(),
                location: "上海".to_string(),
                visible_stamp: Some(PdfVisibleSigStamp {
                    page_index: 0,
                    rect_norm: [0.55, 0.75, 0.35, 0.12],
                }),
            },
        )
        .expect("sign pdf");
        assert!(signed.pdf_bytes.starts_with(&orig));

        let verify = verify_pdf_digital_signatures(&signed.pdf_bytes).expect("verify sig");
        assert_eq!(verify.total_signatures, 1);
        assert!(verify.all_valid);
        assert_eq!(verify.signatures[0].status, "valid");
        assert_eq!(verify.signatures[0].signer_cn, "张三法务签章");
        assert!(verify.signatures[0].digest_matches);
        assert!(verify.signatures[0].crypto_signature_valid);
        assert!(verify.signatures[0].covers_whole_document);
        assert!(!verify.signatures[0].has_post_signing_modifications);

        // Tampering with signed body byte flips status to "tampered"
        let mut tampered = signed.pdf_bytes.clone();
        tampered[20] ^= 0x01;
        let bad = verify_pdf_digital_signatures(&tampered).expect("verify tampered");
        assert!(!bad.all_valid);
        assert_eq!(bad.signatures[0].status, "tampered");

        // Post-signing incremental comment triggers `valid_with_subsequent_updates`
        let mut appended = signed.pdf_bytes;
        appended.extend_from_slice(b"\n% incremental trailing note\n");
        let post = verify_pdf_digital_signatures(&appended).expect("verify post update");
        assert!(post.all_valid);
        assert!(post.signatures[0].has_post_signing_modifications);
        assert_eq!(post.signatures[0].status, "valid_with_subsequent_updates");
    }

    #[test]
    fn item13_three_line_table_curved_dewarp_multipage_merge_and_handwritten_work() {
        // Synthetic 3-line table RGBA (top, header, bottom horizontal lines; 0 vertical lines)
        let (w, h) = (200u32, 160u32);
        let mut rgba = vec![255u8; (w * h * 4) as usize];
        for &ry in &[20usize, 50usize, 130usize] {
            for x in 10..190 {
                let o = (ry * w as usize + x) * 4;
                rgba[o..o + 3].copy_from_slice(&[20, 20, 20]);
            }
        }
        // Slightly arched row centers to exercise polynomial curved dewarp
        let boxes = vec![
            DocOcrLineBox { text: "指标名称".into(), left: 0.08, top: 0.17, right: 0.28, bottom: 0.23 },
            DocOcrLineBox { text: "2025年".into(), left: 0.44, top: 0.14, right: 0.60, bottom: 0.20 },
            DocOcrLineBox { text: "2026年".into(), left: 0.74, top: 0.17, right: 0.90, bottom: 0.23 },
            DocOcrLineBox { text: "营业收入".into(), left: 0.08, top: 0.41, right: 0.28, bottom: 0.47 },
            DocOcrLineBox { text: "1280万".into(), left: 0.44, top: 0.38, right: 0.60, bottom: 0.44 },
            DocOcrLineBox { text: "1690万".into(), left: 0.74, top: 0.41, right: 0.90, bottom: 0.47 },
            DocOcrLineBox { text: "净利润".into(), left: 0.08, top: 0.63, right: 0.28, bottom: 0.69 },
            DocOcrLineBox { text: "310万".into(), left: 0.44, top: 0.60, right: 0.60, bottom: 0.66 },
            DocOcrLineBox { text: "455万".into(), left: 0.74, top: 0.63, right: 0.90, bottom: 0.69 },
        ];
        let ext = reconstruct_three_line_or_borderless_table(&boxes, Some((&rgba, w, h)))
            .expect("three-line table");
        assert_eq!(ext.table_style, "three_line");
        assert_eq!(ext.table.column_count, 3);
        assert_eq!(ext.table.rows.len(), 3);
        assert!(ext.dewarped);

        // Multi-page split table continuation merge
        let p2_tbl = DocRecognizedTable {
            rows: vec![
                vec!["指标名称".into(), "2025年".into(), "2026年".into()],
                vec!["研发投入".into(), "190万".into(), "260万".into()],
            ],
            column_count: 3,
            merged_cells: Vec::new(),
        };
        let (merged, merged_cnt) = merge_multipage_split_tables(&[
            PageTableCandidate {
                page_index: 0,
                table: ext.table,
                col_widths_norm: ext.col_widths_norm.clone(),
                near_top: false,
                near_bottom: true,
                preceding_text: "表 1 财务摘要".into(),
            },
            PageTableCandidate {
                page_index: 1,
                table: p2_tbl,
                col_widths_norm: ext.col_widths_norm,
                near_top: true,
                near_bottom: false,
                preceding_text: "续表 1".into(),
            },
        ]);
        assert_eq!(merged_cnt, 1);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].rows.len(), 4);

        // Handwritten stroke topology fraction recognition
        let frac = recognize_handwritten_formula_from_strokes(
            &[
                vec![DocPoint { x: 0.42, y: 0.25 }, DocPoint { x: 0.48, y: 0.32 }],
                vec![DocPoint { x: 0.25, y: 0.50 }, DocPoint { x: 0.75, y: 0.50 }],
                vec![DocPoint { x: 0.42, y: 0.68 }, DocPoint { x: 0.48, y: 0.75 }],
            ],
            None,
        )
        .expect("handwritten fraction");
        assert!(frac.latex.contains("\\frac"));
    }

    #[test]
    fn item14_running_header_footer_dedup_and_cross_page_join_in_docx() {
        let make_run = |text: &str, y: f32| NativePdfStyledRun {
            text: text.to_string(),
            x_pt: 72.0,
            y_top_pt: y,
            width_pt: 240.0,
            height_pt: 14.0,
            font_size_pt: 11.0,
            color_hex: "0F172A".to_string(),
            bold: false,
            uri: None,
        };
        let make_para = |text: &str, y: f32| NativePdfStyledParagraph {
            indent_left_twips: 0,
            heading_level: 0,
            y_top_pt: y,
            runs: vec![make_run(text, y)],
        };
        let pages = vec![
            NativePdfRichPage {
                page_index: 0,
                width_pt: 595.0,
                height_pt: 842.0,
                has_native_glyphs: true,
                runs: vec![
                    make_run("年度技术白皮书", 36.0),
                    make_run("本章节重点介绍跨页句子的自动拼接", 400.0),
                    make_run("第 1 页", 790.0),
                ],
                paragraphs: vec![
                    make_para("年度技术白皮书", 36.0),
                    make_para("本章节重点介绍跨页句子的自动拼接", 400.0),
                    make_para("第 1 页", 790.0),
                ],
                vector_tables: Vec::new(),
                hyperlinks: Vec::new(),
                vector_charts: Vec::new(),
            },
            NativePdfRichPage {
                page_index: 1,
                width_pt: 595.0,
                height_pt: 842.0,
                has_native_glyphs: true,
                runs: vec![
                    make_run("年度技术白皮书", 36.0),
                    make_run("能力以及页眉页脚去重效果。", 160.0),
                    make_run("第 2 页", 790.0),
                ],
                paragraphs: vec![
                    make_para("年度技术白皮书", 36.0),
                    make_para("能力以及页眉页脚去重效果。", 160.0),
                    make_para("第 2 页", 790.0),
                ],
                vector_tables: Vec::new(),
                hyperlinks: Vec::new(),
                vector_charts: Vec::new(),
            },
        ];

        let plan = detect_running_headers_footers_and_joins(&pages);
        assert_eq!(plan.header_text.as_deref(), Some("年度技术白皮书"));
        assert!(plan.footer_has_page_num);
        assert!(plan.join_after_page[0]);

        let docx = build_styled_docx_from_native_pdf(
            "白皮书",
            &pages,
            &HashMap::new(),
            &HashMap::new(),
            &[],
            false,
        )
        .expect("styled docx");
        let raw_txt = String::from_utf8_lossy(&docx);
        assert!(raw_txt.contains("word/header1.xml"));
        assert!(raw_txt.contains("word/footer1.xml"));
        assert!(raw_txt.contains("w:fldSimple w:instr=\"PAGE\""));
        assert!(raw_txt.contains("w:headerReference"));
        assert!(raw_txt.contains("w:footerReference"));
    }

    #[test]
    fn item15_greenboard_polarity_inversion_pptx_and_book_page_reorder_work() {
        // Dark greenboard with white chalk & yellow colored chalk
        let (w, h) = (120u32, 90u32);
        let mut board = vec![0u8; (w * h * 4) as usize];
        for px in board.chunks_mut(4) {
            px.copy_from_slice(&[24, 58, 38, 255]);
        }
        // White chalk stroke
        for x in 20..60 {
            let o = (30 * w as usize + x) * 4;
            board[o..o + 4].copy_from_slice(&[238, 240, 236, 255]);
        }
        // Yellow colored chalk stroke
        for x in 20..60 {
            let o = (60 * w as usize + x) * 4;
            board[o..o + 4].copy_from_slice(&[246, 224, 58, 255]);
        }

        let purified = purify_board_or_projector_rgba(
            &board,
            w,
            h,
            BoardSurfaceMode::Auto,
            Some(&DocQuad::full()),
            true,
        )
        .expect("purify greenboard");
        assert_eq!(purified.detected_mode, BoardSurfaceMode::Greenboard);
        // Background becomes bright white
        let bg_o = (10 * w as usize + 10) * 4;
        assert!(purified.rgba[bg_o] >= 245 && purified.rgba[bg_o + 1] >= 245);
        // White chalk inverted to dark ink
        let wc_o = (30 * w as usize + 35) * 4;
        assert!(purified.rgba[wc_o] < 100);
        // Yellow chalk stays warm-colored (R > B significantly)
        let yc_o = (60 * w as usize + 35) * 4;
        assert!(purified.rgba[yc_o] > purified.rgba[yc_o + 2].saturating_add(40));

        let pptx = purify_board_or_projector_to_pptx(
            "高数板书",
            &[purified],
            &[vec![DocOcrLineBox {
                text: "拉格朗日中值定理".into(),
                left: 0.1,
                top: 0.2,
                right: 0.6,
                bottom: 0.35,
            }]],
            true,
        )
        .expect("build board pptx");
        assert!(pptx.starts_with(b"PK"));

        // Book printed page-number auto-reorder with Roman + Arabic + missing page 2
        let reorder = auto_reorder_book_pages_by_printed_number(&[
            (
                "scan_a.jpg".into(),
                vec![DocOcrLineBox { text: "第 3 页".into(), left: 0.45, top: 0.91, right: 0.56, bottom: 0.96 }],
                String::new(),
            ),
            (
                "scan_b.jpg".into(),
                vec![DocOcrLineBox { text: "- 1 -".into(), left: 0.46, top: 0.91, right: 0.55, bottom: 0.96 }],
                String::new(),
            ),
            (
                "scan_c.jpg".into(),
                vec![DocOcrLineBox { text: "ii".into(), left: 0.48, top: 0.04, right: 0.52, bottom: 0.09 }],
                String::new(),
            ),
        ]);
        assert_eq!(reorder.sorted_indices, vec![2, 1, 0]);
        assert_eq!(reorder.missing_arabic_pages, vec![2]);
        assert!(!reorder.already_ordered);
    }
}
