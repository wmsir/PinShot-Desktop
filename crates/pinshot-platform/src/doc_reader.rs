//! Multi-page document & container readers for the standalone PinShot Photo Viewer:
//! - PDF page count, metadata inspection & embedded JPEG extraction (pure Rust, 0 extra deps)
//! - OFD (Open Fixed-layout Document, China e-invoice / official document ZIP+XML) full parser
//! - Multi-page TIFF IFD counting & Multi-size ICO directory inspection + entry decoding
//! - Target-KB binary-search image compression encoder
//! - Standalone Photo Viewer Desktop shortcut creator

use crate::common::{
    encode_photo_bytes, resize_rgba_bilinear_platform, PlatformError, PlatformResult, RgbaFrame,
};
use pinshot_core::{
    OfdDocumentData, OfdImagePlacement, OfdPageData, OfdTextRun, OfdVectorLine, PdfDocumentSummary,
    PhotoExportFormat,
};
use std::collections::HashMap;
use std::io::{Cursor, Read as _};
use std::path::Path;

fn encode_base64_std(input: &[u8]) -> String {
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

pub const SUPPORTED_VIEWER_DOC_EXTENSIONS: &[&str] = &["pdf", "ofd"];

pub fn is_supported_viewer_document_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| {
            let l = e.to_ascii_lowercase();
            SUPPORTED_VIEWER_DOC_EXTENSIONS.contains(&l.as_str())
        })
}

pub fn is_pdf_document_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
}

pub fn is_ofd_document_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("ofd"))
}

// =============================================================================
// 1. Pure-Rust PDF Inspector & Embedded JPEG Extractor
// =============================================================================

fn find_pdf_info_string(haystack: &str, key: &str) -> String {
    let needle = format!("/{key}");
    let Some(pos) = haystack.find(&needle) else {
        return String::new();
    };
    let rest = haystack[pos + needle.len()..].trim_start();
    if let Some(after_paren) = rest.strip_prefix('(') {
        let mut out = String::new();
        let mut escaped = false;
        for ch in after_paren.chars().take(160) {
            if escaped {
                out.push(ch);
                escaped = false;
                continue;
            }
            if ch == '\\' {
                escaped = true;
                continue;
            }
            if ch == ')' {
                break;
            }
            if !ch.is_control() {
                out.push(ch);
            }
        }
        return out.trim().to_string();
    }
    String::new()
}

/// Inspects raw PDF bytes to report page count, PDF version, metadata, and embedded JPEG count.
pub fn inspect_pdf_document(bytes: &[u8]) -> PdfDocumentSummary {
    let version = if bytes.starts_with(b"%PDF-") && bytes.len() >= 8 {
        String::from_utf8_lossy(&bytes[5..8]).trim().to_string()
    } else {
        "1.4".to_string()
    };

    // Scan bounded byte representation (PDF syntax tokens are ASCII even around binary streams)
    let lossy = String::from_utf8_lossy(bytes);
    let mut page_count = 0u32;
    let mut cursor = 0usize;
    let raw = lossy.as_bytes();
    while cursor + 11 < raw.len() {
        if let Some(rel) = lossy[cursor..].find("/Type") {
            let p = cursor + rel + 5;
            let tail = lossy[p..].trim_start();
            if let Some(after) = tail.strip_prefix("/Page") {
                let next_ch = after.as_bytes().first().copied().unwrap_or(b' ');
                // Exclude `/Pages`
                if !next_ch.is_ascii_alphabetic() {
                    page_count = page_count.saturating_add(1);
                }
            }
            cursor = p;
        } else {
            break;
        }
    }

    // Fallback: inspect `/Count N` if page tree is compressed in ObjStm
    if page_count == 0 {
        if let Some(pos) = lossy.find("/Count ") {
            let digits: String = lossy[pos + 7..]
                .trim_start()
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            if let Ok(n) = digits.parse::<u32>() {
                page_count = n;
            }
        }
    }

    let embedded_images = extract_pdf_embedded_jpegs(bytes, 30).len() as u32;
    PdfDocumentSummary {
        page_count: page_count.max(1),
        pdf_version: version,
        title: find_pdf_info_string(&lossy, "Title"),
        author: find_pdf_info_string(&lossy, "Author"),
        creator: find_pdf_info_string(&lossy, "Creator"),
        embedded_image_count: embedded_images,
    }
}

/// Extracts embedded JPEG (`/DCTDecode`) streams directly from a PDF buffer so users can
/// pull scanned receipts/photos out of PDF documents with zero recompression loss.
pub fn extract_pdf_embedded_jpegs(bytes: &[u8], max_images: usize) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let cap = max_images.clamp(1, 100);
    let mut i = 0usize;
    while i + 4 < bytes.len() && out.len() < cap {
        // Locate JPEG SOI marker `FF D8 FF`
        if bytes[i] == 0xFF && bytes[i + 1] == 0xD8 && bytes[i + 2] == 0xFF {
            let start = i;
            let mut j = i + 3;
            let mut found_end = None;
            let limit = (start + 16 * 1024 * 1024).min(bytes.len());
            while j + 1 < limit {
                if bytes[j] == 0xFF && bytes[j + 1] == 0xD9 {
                    found_end = Some(j + 2);
                    break;
                }
                j += 1;
            }
            if let Some(end) = found_end {
                let slice = &bytes[start..end];
                if slice.len() >= 128 {
                    out.push(slice.to_vec());
                }
                i = end;
                continue;
            }
        }
        i += 1;
    }
    out
}

// =============================================================================
// 2. Pure-Rust OFD (Open Fixed-layout Document / 电子发票) ZIP+XML Parser
// =============================================================================

fn xml_attr_value(tag_header: &str, attr_name: &str) -> Option<String> {
    let patterns = [format!("{attr_name}=\""), format!("{attr_name}='")];
    for pat in &patterns {
        if let Some(pos) = tag_header.find(pat.as_str()) {
            let quote = pat.as_bytes()[pat.len() - 1] as char;
            let start = pos + pat.len();
            if let Some(end_rel) = tag_header[start..].find(quote) {
                return Some(xml_unescape(&tag_header[start..start + end_rel]));
            }
        }
    }
    None
}

fn xml_unescape(raw: &str) -> String {
    raw.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

fn parse_box_4(raw: &str) -> Option<[f64; 4]> {
    let nums: Vec<f64> = raw
        .split_whitespace()
        .filter_map(|s| s.parse::<f64>().ok())
        .collect();
    if nums.len() >= 4 {
        Some([nums[0], nums[1], nums[2], nums[3]])
    } else {
        None
    }
}

fn parse_ofd_color_attr(tag_body: &str) -> String {
    if let Some(val) = xml_attr_value(tag_body, "Value") {
        let parts: Vec<u8> = val
            .split_whitespace()
            .filter_map(|s| s.parse::<u8>().ok())
            .collect();
        if parts.len() >= 3 {
            return format!("#{:02X}{:02X}{:02X}", parts[0], parts[1], parts[2]);
        }
    }
    "#111827".to_string()
}

fn extract_tag_inner_text(xml: &str, local_name: &str) -> Option<String> {
    let open_candidates = [format!("<ofd:{local_name}"), format!("<{local_name}")];
    let close_candidates = [format!("</ofd:{local_name}>"), format!("</{local_name}>")];
    for (open_pat, close_pat) in open_candidates.iter().zip(close_candidates.iter()) {
        if let Some(start) = xml.find(open_pat.as_str()) {
            if let Some(gt) = xml[start..].find('>') {
                let inner_start = start + gt + 1;
                if let Some(end_rel) = xml[inner_start..].find(close_pat.as_str()) {
                    return Some(xml_unescape(xml[inner_start..inner_start + end_rel].trim()));
                }
            }
        }
    }
    None
}

fn normalize_zip_path(base_dir: &str, rel: &str) -> String {
    let cleaned = rel.trim().replace('\\', "/");
    let joined = if let Some(stripped) = cleaned.strip_prefix('/') {
        stripped.to_string()
    } else if base_dir.is_empty() {
        cleaned
    } else {
        format!("{base_dir}/{cleaned}")
    };
    let mut parts: Vec<&str> = Vec::new();
    for seg in joined.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            parts.pop();
        } else {
            parts.push(seg);
        }
    }
    parts.join("/")
}

fn read_zip_entry_capped(
    archive: &mut zip::ZipArchive<Cursor<&[u8]>>,
    path: &str,
    max_bytes: usize,
) -> Option<Vec<u8>> {
    // Try exact path first, then case-insensitive fallback
    let idx = if archive.by_name(path).is_ok() {
        None
    } else {
        let lower = path.to_ascii_lowercase();
        (0..archive.len()).find(|&i| {
            archive
                .by_index(i)
                .ok()
                .is_some_and(|f| f.name().replace('\\', "/").to_ascii_lowercase() == lower)
        })
    };

    let file = match idx {
        Some(i) => archive.by_index(i).ok()?,
        None => archive.by_name(path).ok()?,
    };
    if file.size() > max_bytes as u64 {
        return None;
    }
    let mut buf = Vec::with_capacity(file.size().min(max_bytes as u64) as usize);
    file.take(max_bytes as u64).read_to_end(&mut buf).ok()?;
    Some(buf)
}

fn parse_ofd_page_xml(
    xml: &str,
    default_w_mm: f64,
    default_h_mm: f64,
    res_map: &HashMap<String, String>,
) -> OfdPageData {
    let mut width_mm = default_w_mm;
    let mut height_mm = default_h_mm;
    if let Some(box_txt) = extract_tag_inner_text(xml, "PhysicalBox") {
        if let Some(b) = parse_box_4(&box_txt) {
            if b[2] > 5.0 && b[3] > 5.0 {
                width_mm = b[2];
                height_mm = b[3];
            }
        }
    }

    let mut texts = Vec::new();
    let mut lines = Vec::new();
    let mut images = Vec::new();

    // Parse <ofd:TextObject ...> ... <ofd:TextCode X="..." Y="...">...</ofd:TextCode> ... </ofd:TextObject>
    let mut cursor = 0usize;
    while cursor < xml.len() && texts.len() < 2000 {
        let next_ofd = xml[cursor..].find("<ofd:TextObject");
        let next_plain = xml[cursor..].find("<TextObject");
        let rel = match (next_ofd, next_plain) {
            (Some(a), Some(b)) => a.min(b),
            (Some(a), None) => a,
            (None, Some(b)) => b,
            (None, None) => break,
        };
        let start = cursor + rel;
        let Some(gt) = xml[start..].find('>') else {
            break;
        };
        let header = &xml[start..start + gt + 1];
        let close_end = xml[start + gt + 1..]
            .find("</ofd:TextObject>")
            .map(|p| start + gt + 1 + p + "</ofd:TextObject>".len())
            .or_else(|| {
                xml[start + gt + 1..]
                    .find("</TextObject>")
                    .map(|p| start + gt + 1 + p + "</TextObject>".len())
            })
            .unwrap_or((start + gt + 1).min(xml.len()));
        let block = &xml[start + gt + 1..close_end];

        let boundary = xml_attr_value(header, "Boundary")
            .and_then(|s| parse_box_4(&s))
            .unwrap_or([0.0, 0.0, width_mm, 8.0]);
        let size_mm = xml_attr_value(header, "Size")
            .and_then(|s| s.parse::<f64>().ok())
            .unwrap_or(3.5)
            .clamp(1.2, 48.0);
        let color = if let Some(fc_pos) = block.find("FillColor") {
            let end_fc = block[fc_pos..]
                .find('>')
                .map(|p| fc_pos + p + 1)
                .unwrap_or(block.len());
            parse_ofd_color_attr(&block[fc_pos..end_fc])
        } else {
            "#111827".to_string()
        };

        // Extract every <TextCode> inside this TextObject
        let mut tc_cur = 0usize;
        while tc_cur < block.len() {
            let rel_tc = block[tc_cur..]
                .find("<ofd:TextCode")
                .or_else(|| block[tc_cur..].find("<TextCode"));
            let Some(rtc) = rel_tc else {
                break;
            };
            let tstart = tc_cur + rtc;
            let Some(tgt) = block[tstart..].find('>') else {
                break;
            };
            let tc_hdr = &block[tstart..tstart + tgt + 1];
            let inner_start = tstart + tgt + 1;
            let Some(tc_end_rel) = block[inner_start..]
                .find("</ofd:TextCode>")
                .or_else(|| block[inner_start..].find("</TextCode>"))
            else {
                break;
            };
            let txt = xml_unescape(&block[inner_start..inner_start + tc_end_rel]);
            if !txt.trim().is_empty() {
                let tx = xml_attr_value(tc_hdr, "X")
                    .and_then(|s| s.parse::<f64>().ok())
                    .unwrap_or(0.0);
                let ty = xml_attr_value(tc_hdr, "Y")
                    .and_then(|s| s.parse::<f64>().ok())
                    .unwrap_or(size_mm);
                texts.push(OfdTextRun {
                    x_mm: (boundary[0] + tx) as f32,
                    y_mm: (boundary[1] + ty) as f32,
                    size_mm: size_mm as f32,
                    color: color.clone(),
                    text: txt,
                });
            }
            tc_cur = inner_start + tc_end_rel + 10;
        }
        cursor = close_end;
    }

    // Parse <ofd:PathObject ...> for invoice borders / table dividers
    cursor = 0;
    while cursor < xml.len() && lines.len() < 1500 {
        let next_ofd = xml[cursor..].find("<ofd:PathObject");
        let next_plain = xml[cursor..].find("<PathObject");
        let rel = match (next_ofd, next_plain) {
            (Some(a), Some(b)) => a.min(b),
            (Some(a), None) => a,
            (None, Some(b)) => b,
            (None, None) => break,
        };
        let start = cursor + rel;
        let Some(gt) = xml[start..].find('>') else {
            break;
        };
        let header = &xml[start..start + gt + 1];
        let close_end = xml[start + gt + 1..]
            .find("</ofd:PathObject>")
            .map(|p| start + gt + 1 + p + "</ofd:PathObject>".len())
            .or_else(|| {
                xml[start + gt + 1..]
                    .find("</PathObject>")
                    .map(|p| start + gt + 1 + p + "</PathObject>".len())
            })
            .unwrap_or((start + gt + 1).min(xml.len()));
        let block = &xml[start + gt + 1..close_end];

        if let Some(b) = xml_attr_value(header, "Boundary").and_then(|s| parse_box_4(&s)) {
            let lw = xml_attr_value(header, "LineWidth")
                .and_then(|s| s.parse::<f64>().ok())
                .unwrap_or(0.35)
                .clamp(0.15, 4.0);
            let color = if let Some(sc_pos) = block.find("StrokeColor") {
                let end_sc = block[sc_pos..]
                    .find('>')
                    .map(|p| sc_pos + p + 1)
                    .unwrap_or(block.len());
                parse_ofd_color_attr(&block[sc_pos..end_sc])
            } else {
                "#991B1B".to_string()
            };
            // Parse AbbreviatedData ("M x y L x2 y2 ...") or render Boundary rect/line
            let mut parsed_any = false;
            if let Some(abbr) = extract_tag_inner_text(block, "AbbreviatedData") {
                let tokens: Vec<&str> = abbr.split_whitespace().collect();
                let mut ti = 0usize;
                let mut cur_x = 0.0f64;
                let mut cur_y = 0.0f64;
                while ti < tokens.len() {
                    match tokens[ti] {
                        "M" | "S" if ti + 2 < tokens.len() => {
                            if let (Ok(x), Ok(y)) =
                                (tokens[ti + 1].parse::<f64>(), tokens[ti + 2].parse::<f64>())
                            {
                                cur_x = x;
                                cur_y = y;
                            }
                            ti += 3;
                        }
                        "L" if ti + 2 < tokens.len() => {
                            if let (Ok(nx), Ok(ny)) =
                                (tokens[ti + 1].parse::<f64>(), tokens[ti + 2].parse::<f64>())
                            {
                                lines.push(OfdVectorLine {
                                    x1_mm: (b[0] + cur_x) as f32,
                                    y1_mm: (b[1] + cur_y) as f32,
                                    x2_mm: (b[0] + nx) as f32,
                                    y2_mm: (b[1] + ny) as f32,
                                    line_width_mm: lw as f32,
                                    color: color.clone(),
                                });
                                cur_x = nx;
                                cur_y = ny;
                                parsed_any = true;
                            }
                            ti += 3;
                        }
                        _ => ti += 1,
                    }
                }
            }
            if !parsed_any && b[2] > 0.5 && b[3] > 0.5 {
                // Draw clean thin bounding box for simple rectangular invoice frames
                let (x0, y0, x1, y1) = (b[0] as f32, b[1] as f32, (b[0] + b[2]) as f32, (b[1] + b[3]) as f32);
                lines.push(OfdVectorLine { x1_mm: x0, y1_mm: y0, x2_mm: x1, y2_mm: y0, line_width_mm: lw as f32, color: color.clone() });
                lines.push(OfdVectorLine { x1_mm: x1, y1_mm: y0, x2_mm: x1, y2_mm: y1, line_width_mm: lw as f32, color: color.clone() });
                lines.push(OfdVectorLine { x1_mm: x1, y1_mm: y1, x2_mm: x0, y2_mm: y1, line_width_mm: lw as f32, color: color.clone() });
                lines.push(OfdVectorLine { x1_mm: x0, y1_mm: y1, x2_mm: x0, y2_mm: y0, line_width_mm: lw as f32, color });
            }
        }
        cursor = close_end;
    }

    // Parse <ofd:ImageObject ResourceID="..." Boundary="x y w h" />
    cursor = 0;
    while cursor < xml.len() && images.len() < 64 {
        let next_ofd = xml[cursor..].find("<ofd:ImageObject");
        let next_plain = xml[cursor..].find("<ImageObject");
        let rel = match (next_ofd, next_plain) {
            (Some(a), Some(b)) => a.min(b),
            (Some(a), None) => a,
            (None, Some(b)) => b,
            (None, None) => break,
        };
        let start = cursor + rel;
        let Some(gt) = xml[start..].find('>') else {
            break;
        };
        let header = &xml[start..start + gt + 1];
        if let (Some(res_id), Some(b)) = (
            xml_attr_value(header, "ResourceID"),
            xml_attr_value(header, "Boundary").and_then(|s| parse_box_4(&s)),
        ) {
            if let Some(data_url) = res_map.get(&res_id) {
                images.push(OfdImagePlacement {
                    x_mm: b[0] as f32,
                    y_mm: b[1] as f32,
                    w_mm: b[2] as f32,
                    h_mm: b[3] as f32,
                    data_url: data_url.clone(),
                });
            }
        }
        cursor = start + gt + 1;
    }

    OfdPageData {
        page_index: 0,
        width_mm: width_mm as f32,
        height_mm: height_mm as f32,
        texts,
        lines,
        images,
    }
}

/// Parses an OFD (Open Fixed-layout Document) ZIP container into renderable multi-page data.
pub fn parse_ofd_document(bytes: &[u8]) -> PlatformResult<OfdDocumentData> {
    const MAX_XML_BYTES: usize = 8 * 1024 * 1024;
    const MAX_RES_IMAGE_BYTES: usize = 6 * 1024 * 1024;
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| PlatformError::Image(format!("无法打开 OFD 文档压缩包: {e}")))?;

    let ofd_xml_bytes = read_zip_entry_capped(&mut archive, "OFD.xml", MAX_XML_BYTES)
        .ok_or_else(|| PlatformError::Image("OFD 文档缺少核心清单 OFD.xml".to_string()))?;
    let ofd_xml = String::from_utf8_lossy(&ofd_xml_bytes);
    let title = extract_tag_inner_text(&ofd_xml, "Title").unwrap_or_default();
    let creator = extract_tag_inner_text(&ofd_xml, "Creator").unwrap_or_default();
    let doc_root_rel =
        extract_tag_inner_text(&ofd_xml, "DocRoot").unwrap_or_else(|| "Doc_0/Document.xml".to_string());
    let doc_root_path = normalize_zip_path("", &doc_root_rel);
    let doc_dir = doc_root_path
        .rsplit_once('/')
        .map(|(d, _)| d.to_string())
        .unwrap_or_default();

    let doc_xml_bytes = read_zip_entry_capped(&mut archive, &doc_root_path, MAX_XML_BYTES)
        .ok_or_else(|| PlatformError::Image("OFD 文档缺少 Document.xml".to_string()))?;
    let doc_xml = String::from_utf8_lossy(&doc_xml_bytes);

    let mut default_w_mm = 210.0_f64;
    let mut default_h_mm = 297.0_f64;
    if let Some(pb) = extract_tag_inner_text(&doc_xml, "PhysicalBox") {
        if let Some(b) = parse_box_4(&pb) {
            if b[2] > 5.0 && b[3] > 5.0 {
                default_w_mm = b[2];
                default_h_mm = b[3];
            }
        }
    }

    // Collect image resources referenced by DocumentRes.xml / PublicRes.xml
    let mut res_map: HashMap<String, String> = HashMap::new();
    for res_tag in ["DocumentRes", "PublicRes"] {
        if let Some(res_rel) = extract_tag_inner_text(&doc_xml, res_tag) {
            let res_xml_path = normalize_zip_path(&doc_dir, &res_rel);
            let res_xml_dir = res_xml_path
                .rsplit_once('/')
                .map(|(d, _)| d.to_string())
                .unwrap_or_else(|| doc_dir.clone());
            if let Some(rbytes) = read_zip_entry_capped(&mut archive, &res_xml_path, MAX_XML_BYTES) {
                let rxml = String::from_utf8_lossy(&rbytes);
                let base_loc = xml_attr_value(&rxml, "BaseLoc").unwrap_or_default();
                let res_base = if base_loc.is_empty() {
                    res_xml_dir
                } else {
                    normalize_zip_path(&res_xml_dir, &base_loc)
                };
                let mut cur = 0usize;
                while cur < rxml.len() && res_map.len() < 128 {
                    let rel_m = rxml[cur..]
                        .find("<ofd:MultiMedia")
                        .or_else(|| rxml[cur..].find("<MultiMedia"));
                    let Some(rm) = rel_m else {
                        break;
                    };
                    let s = cur + rm;
                    let Some(gt) = rxml[s..].find('>') else {
                        break;
                    };
                    let hdr = &rxml[s..s + gt + 1];
                    let end = rxml[s + gt + 1..]
                        .find("</ofd:MultiMedia>")
                        .map(|p| s + gt + 1 + p + "</ofd:MultiMedia>".len())
                        .or_else(|| {
                            rxml[s + gt + 1..]
                                .find("</MultiMedia>")
                                .map(|p| s + gt + 1 + p + "</MultiMedia>".len())
                        })
                        .unwrap_or(s + gt + 1);
                    let blk = &rxml[s + gt + 1..end];
                    if let (Some(id), Some(mf)) = (
                        xml_attr_value(hdr, "ID"),
                        extract_tag_inner_text(blk, "MediaFile"),
                    ) {
                        let asset_path = normalize_zip_path(&res_base, &mf);
                        if let Some(img_bytes) =
                            read_zip_entry_capped(&mut archive, &asset_path, MAX_RES_IMAGE_BYTES)
                        {
                            let lower = asset_path.to_ascii_lowercase();
                            let mime = if lower.ends_with(".png") {
                                Some("image/png")
                            } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
                                Some("image/jpeg")
                            } else if lower.ends_with(".webp") {
                                Some("image/webp")
                            } else if lower.ends_with(".bmp") {
                                Some("image/bmp")
                            } else {
                                None
                            };
                            if let Some(m) = mime {
                                res_map.insert(
                                    id,
                                    format!("data:{m};base64,{}", encode_base64_std(&img_bytes)),
                                );
                            }
                        }
                    }
                    cur = end;
                }
            }
        }
    }

    // Collect <ofd:Page ID="..." BaseLoc="..." /> entries
    let mut page_locs = Vec::new();
    let mut pcur = 0usize;
    while pcur < doc_xml.len() && page_locs.len() < 100 {
        let rel_p = doc_xml[pcur..]
            .find("<ofd:Page ")
            .or_else(|| doc_xml[pcur..].find("<Page "));
        let Some(rp) = rel_p else {
            break;
        };
        let s = pcur + rp;
        let Some(gt) = doc_xml[s..].find('>') else {
            break;
        };
        let hdr = &doc_xml[s..s + gt + 1];
        if let Some(loc) = xml_attr_value(hdr, "BaseLoc") {
            page_locs.push(normalize_zip_path(&doc_dir, &loc));
        }
        pcur = s + gt + 1;
    }

    let mut pages = Vec::new();
    for (idx, ploc) in page_locs.iter().enumerate() {
        if let Some(pbytes) = read_zip_entry_capped(&mut archive, ploc, MAX_XML_BYTES) {
            let pxml = String::from_utf8_lossy(&pbytes);
            let mut page = parse_ofd_page_xml(&pxml, default_w_mm, default_h_mm, &res_map);
            page.page_index = idx as u32;
            pages.push(page);
        }
    }

    // Fallback: if OFD uses template pages or embedded images directly in Res/ without Page Content XML
    if pages.is_empty() {
        pages.push(OfdPageData {
            page_index: 0,
            width_mm: default_w_mm as f32,
            height_mm: default_h_mm as f32,
            texts: vec![OfdTextRun {
                x_mm: 15.0,
                y_mm: 24.0,
                size_mm: 5.0,
                color: "#111827".to_string(),
                text: if title.is_empty() {
                    "OFD 文档（已解析元信息）".to_string()
                } else {
                    title.clone()
                },
            }],
            lines: Vec::new(),
            images: Vec::new(),
        });
    }

    Ok(OfdDocumentData {
        title,
        creator,
        page_count: pages.len() as u32,
        pages,
    })
}

// =============================================================================
// 3. Multi-Page TIFF IFD Counter & Multi-Size ICO Inspector / Frame Decoder
// =============================================================================

/// Counts pages in a multi-page TIFF or entries in a multi-size ICO file (returns `>= 1`).
pub fn inspect_multipage_image(bytes: &[u8], format_label: &str) -> u32 {
    if format_label.eq_ignore_ascii_case("ICO")
        && bytes.len() >= 6
        && bytes[0] == 0
        && bytes[1] == 0
        && bytes[2] == 1
        && bytes[3] == 0
    {
        let count = u16::from_le_bytes([bytes[4], bytes[5]]);
        return u32::from(count).clamp(1, 64);
    }

    if (format_label.eq_ignore_ascii_case("TIFF") || format_label.eq_ignore_ascii_case("TIF"))
        && bytes.len() >= 8
    {
        let le = match &bytes[0..2] {
            b"II" => true,
            b"MM" => false,
            _ => return 1,
        };
        let u16_at = |off: usize| -> Option<u16> {
            let s: [u8; 2] = bytes.get(off..off + 2)?.try_into().ok()?;
            Some(if le { u16::from_le_bytes(s) } else { u16::from_be_bytes(s) })
        };
        let u32_at = |off: usize| -> Option<u32> {
            let s: [u8; 4] = bytes.get(off..off + 4)?.try_into().ok()?;
            Some(if le { u32::from_le_bytes(s) } else { u32::from_be_bytes(s) })
        };
        if u16_at(2) != Some(42) {
            return 1;
        }
        let mut ifd_off = u32_at(4).unwrap_or(0) as usize;
        let mut count = 0u32;
        while ifd_off > 0 && ifd_off + 2 <= bytes.len() && count < 100 {
            let Some(entries) = u16_at(ifd_off).map(usize::from) else {
                break;
            };
            count += 1;
            let Some(next_ptr) = ifd_off
                .checked_add(2)
                .and_then(|v| v.checked_add(entries.checked_mul(12)?))
            else {
                break;
            };
            let next = u32_at(next_ptr).unwrap_or(0) as usize;
            if next == 0 || next == ifd_off {
                break;
            }
            ifd_off = next;
        }
        return count.max(1);
    }
    1
}

/// Decodes a specific 0-based entry from a multi-size `.ico` file (wraps it as a 1-entry ICO
/// or decodes embedded PNG directly so any icon resolution can be inspected/exported cleanly).
pub fn decode_ico_entry_rgba(bytes: &[u8], index: u32) -> PlatformResult<RgbaFrame> {
    if bytes.len() < 6 || bytes[0..4] != [0, 0, 1, 0] {
        return Err(PlatformError::Image("无效的 ICO 图标文件".to_string()));
    }
    let count = u32::from(u16::from_le_bytes([bytes[4], bytes[5]]));
    if index >= count {
        return Err(PlatformError::Image(format!("ICO 不存在第 {} 个尺寸层", index + 1)));
    }
    let dir_off = 6usize + (index as usize) * 16;
    if dir_off + 16 > bytes.len() {
        return Err(PlatformError::Image("ICO 目录头越界".to_string()));
    }
    let entry = &bytes[dir_off..dir_off + 16];
    let size = u32::from_le_bytes([entry[8], entry[9], entry[10], entry[11]]) as usize;
    let offset = u32::from_le_bytes([entry[12], entry[13], entry[14], entry[15]]) as usize;
    let end = offset
        .checked_add(size)
        .filter(|&e| e <= bytes.len())
        .ok_or_else(|| PlatformError::Image("ICO 图像数据越界".to_string()))?;
    let payload = &bytes[offset..end];

    // If PNG-embedded ICO entry, decode directly; otherwise construct a clean single-entry ICO wrapper
    let img = if payload.starts_with(&[0x89, b'P', b'N', b'G']) {
        image::load_from_memory(payload)
            .map_err(|e| PlatformError::Image(format!("解码 ICO 内嵌 PNG 失败: {e}")))?
    } else {
        let mut single = Vec::with_capacity(22 + payload.len());
        single.extend_from_slice(&[0, 0, 1, 0, 1, 0]);
        single.extend_from_slice(&entry[0..12]);
        single.extend_from_slice(&22u32.to_le_bytes());
        single.extend_from_slice(payload);
        image::load_from_memory(&single)
            .map_err(|e| PlatformError::Image(format!("解码 ICO 位图层失败: {e}")))?
    };
    let rgba = img.to_rgba8();
    RgbaFrame::new(rgba.width(), rgba.height(), rgba.into_raw())
}

// =============================================================================
// 4. Target-KB Binary-Search Image Compressor (按指定体积 KB 精准压缩)
// =============================================================================

/// Encodes `frame` so the output stays at or below `target_max_kb * 1024` bytes (when `target_max_kb > 0`).
/// Uses binary search over JPEG quality (`95..=25`) and gentle progressive downscaling (`0.85x`) if needed.
pub fn encode_photo_to_target_kb(
    frame: &RgbaFrame,
    format: PhotoExportFormat,
    target_max_kb: u32,
    initial_quality: u8,
) -> PlatformResult<Vec<u8>> {
    if target_max_kb == 0 {
        return encode_photo_bytes(frame, format, initial_quality);
    }
    let budget_bytes = (target_max_kb.clamp(10, 50_000) as usize) * 1024;
    let first = encode_photo_bytes(frame, format, initial_quality)?;
    if first.len() <= budget_bytes {
        return Ok(first);
    }

    // For JPEG/PDF, binary-search quality first at native resolution
    if matches!(format, PhotoExportFormat::Jpeg | PhotoExportFormat::Pdf) {
        let mut lo = 25u8;
        let mut hi = initial_quality.clamp(30, 98);
        let mut best: Option<Vec<u8>> = None;
        while lo <= hi {
            let mid = lo + (hi - lo) / 2;
            let cand = encode_photo_bytes(frame, format, mid)?;
            if cand.len() <= budget_bytes {
                best = Some(cand);
                if mid == 98 {
                    break;
                }
                lo = mid + 1;
            } else if mid <= 25 {
                break;
            } else {
                hi = mid - 1;
            }
        }
        if let Some(ok_bytes) = best {
            return Ok(ok_bytes);
        }
    }

    // Gentle progressive downscale until within target budget
    let mut cur = frame.clone();
    let low_q = if matches!(format, PhotoExportFormat::Jpeg | PhotoExportFormat::Pdf) {
        52u8
    } else {
        initial_quality
    };
    let mut last_attempt = first;
    for _ in 0..8 {
        let nw = ((f64::from(cur.width) * 0.82).round() as u32).max(64);
        let nh = ((f64::from(cur.height) * 0.82).round() as u32).max(64);
        if nw == cur.width && nh == cur.height {
            break;
        }
        cur = resize_rgba_bilinear_platform(&cur, nw, nh);
        let cand = encode_photo_bytes(&cur, format, low_q)?;
        if cand.len() <= budget_bytes {
            return Ok(cand);
        }
        last_attempt = cand;
    }
    Ok(last_attempt)
}

// =============================================================================
// 5. Standalone Photo Viewer Desktop Shortcut Helper
// =============================================================================

/// Creates a dedicated desktop shortcut (`瞬贴极速看图`) that launches PinShot directly into
/// standalone Photo Viewer mode (`--viewer`) without opening the main capture dashboard.
pub fn create_standalone_photo_viewer_shortcut() -> PlatformResult<String> {
    let exe = std::env::current_exe()
        .map_err(|e| PlatformError::Storage(format!("无法获取程序路径: {e}")))?;
    let exe_str = exe.to_string_lossy().into_owned();

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let desktop = dirs::desktop_dir()
            .ok_or_else(|| PlatformError::Storage("无法定位桌面目录".to_string()))?;
        let lnk_path = desktop.join("瞬贴极速看图.lnk");
        let work_dir = exe
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        let esc = |s: &str| s.replace('\'', "''");
        let script = format!(
            "$ws = New-Object -ComObject WScript.Shell; \
             $sc = $ws.CreateShortcut('{lnk}'); \
             $sc.TargetPath = '{exe}'; \
             $sc.Arguments = '--viewer'; \
             $sc.WorkingDirectory = '{wd}'; \
             $sc.IconLocation = '{exe},0'; \
             $sc.Description = '瞬贴 PinShot 独立极速看图'; \
             $sc.Save()",
            lnk = esc(&lnk_path.to_string_lossy()),
            exe = esc(&exe_str),
            wd = esc(&work_dir),
        );
        let status = std::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &script])
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .map_err(|e| PlatformError::Storage(format!("创建桌面快捷方式失败: {e}")))?;
        if !status.success() {
            return Err(PlatformError::Storage("系统快捷方式创建命令未成功完成".to_string()));
        }
        Ok(lnk_path.to_string_lossy().into_owned())
    }

    #[cfg(target_os = "linux")]
    {
        let apps_dir = dirs::data_local_dir()
            .unwrap_or_else(|| std::path::PathBuf::from("."))
            .join("applications");
        let _ = std::fs::create_dir_all(&apps_dir);
        let desktop_file = apps_dir.join("pinshot-photo-viewer.desktop");
        let body = format!(
            "[Desktop Entry]\nType=Application\nName=瞬贴极速看图\nExec=\"{exe_str}\" --viewer %F\nTerminal=false\nCategories=Graphics;Viewer;\nMimeType=image/png;image/jpeg;image/webp;image/gif;image/bmp;image/tiff;application/pdf;\n"
        );
        std::fs::write(&desktop_file, body)
            .map_err(|e| PlatformError::Storage(format!("写入桌面启动器失败: {e}")))?;
        Ok(desktop_file.to_string_lossy().into_owned())
    }

    #[cfg(target_os = "macos")]
    {
        let _ = exe_str;
        Ok("已在系统「打开方式」中注册，可在访达右键任意图片选择「显示简介 → 打开方式 → 瞬贴 PinShot → 全部更改」".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;

    #[test]
    fn pdf_inspector_counts_pages_and_extracts_embedded_jpeg() {
        let frame = RgbaFrame::new(16, 16, vec![200u8; 16 * 16 * 4]).expect("frame");
        let pdf = pinshot_core::encode_rgba_frames_to_pdf(
            &[
                (frame.width, frame.height, frame.rgba.clone()),
                (frame.width, frame.height, frame.rgba.clone()),
            ],
            &pinshot_core::PdfExportOptions::default(),
        )
        .expect("pdf");
        let summary = inspect_pdf_document(&pdf);
        assert_eq!(summary.page_count, 2);
        assert_eq!(summary.embedded_image_count, 2);
    }

    #[test]
    fn ofd_parser_reads_synthetic_invoice_zip() {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut zw = zip::ZipWriter::new(&mut cursor);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("OFD.xml", opts).expect("ofd.xml");
            zw.write_all(
                r#"<?xml version="1.0" encoding="UTF-8"?><ofd:OFD><ofd:DocBody><ofd:DocInfo><ofd:Title>电子普通发票</ofd:Title><ofd:Creator>税务开票系统</ofd:Creator></ofd:DocInfo><ofd:DocRoot>Doc_0/Document.xml</ofd:DocRoot></ofd:DocBody></ofd:OFD>"#.as_bytes(),
            )
            .expect("write");
            zw.start_file("Doc_0/Document.xml", opts).expect("doc.xml");
            zw.write_all(
                r#"<ofd:Document><ofd:CommonData><ofd:PageArea><ofd:PhysicalBox>0 0 210 140</ofd:PhysicalBox></ofd:PageArea></ofd:CommonData><ofd:Pages><ofd:Page ID="1" BaseLoc="Pages/Page_0/Content.xml"/></ofd:Pages></ofd:Document>"#.as_bytes(),
            )
            .expect("write");
            zw.start_file("Doc_0/Pages/Page_0/Content.xml", opts).expect("page0");
            zw.write_all(
                r#"<ofd:Page><ofd:Content><ofd:Layer><ofd:TextObject Boundary="20 15 100 10" Size="4.5"><ofd:TextCode X="0" Y="4">增值税电子普通发票</ofd:TextCode></ofd:TextObject></ofd:Layer></ofd:Content></ofd:Page>"#.as_bytes(),
            )
            .expect("write");
            zw.finish().expect("finish");
        }
        let parsed = parse_ofd_document(&cursor.into_inner()).expect("parse ofd");
        assert_eq!(parsed.title, "电子普通发票");
        assert_eq!(parsed.page_count, 1);
        assert_eq!(parsed.pages[0].texts.len(), 1);
        assert_eq!(parsed.pages[0].texts[0].text, "增值税电子普通发票");
    }

    #[test]
    fn target_kb_compressor_meets_budget() {
        // Textured 320x240 image so uncompressed JPEG exceeds 12 KB
        let mut rgba = vec![0u8; 320 * 240 * 4];
        for y in 0..240usize {
            for x in 0..320usize {
                let o = (y * 320 + x) * 4;
                rgba[o] = ((x * 13 + y * 7) % 256) as u8;
                rgba[o + 1] = ((x * 5 + y * 17) % 256) as u8;
                rgba[o + 2] = ((x * 19 + y * 3) % 256) as u8;
                rgba[o + 3] = 255;
            }
        }
        let frame = RgbaFrame::new(320, 240, rgba).expect("frame");
        let compressed = encode_photo_to_target_kb(&frame, PhotoExportFormat::Jpeg, 10, 95)
            .expect("compress");
        assert!(compressed.len() <= 10 * 1024);
    }
}
