//! Pure Rust multi-page PDF 1.4 image exporter with exact byte-offset `xref` table
//! and `/DCTDecode` (`/DeviceRGB`) JPEG image XObjects — zero external PDF dependencies.

use image::codecs::jpeg::JpegEncoder;
use image::ExtendedColorType;
use serde::{Deserialize, Serialize};
use std::io::Write as _;

pub const MAX_PDF_PAGES: usize = 50;
pub const A4_WIDTH_PT: f64 = 595.28;
pub const A4_HEIGHT_PT: f64 = 841.89;
const MAX_PDF_PAGE_DIM_PT: f64 = 14_400.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PdfPageSizeMode {
    #[default]
    FitImage,
    A4Portrait,
    A4Landscape,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PdfExportOptions {
    pub page_size_mode: PdfPageSizeMode,
    pub margin_pt: f32,
    pub jpeg_quality: u8,
}

impl Default for PdfExportOptions {
    fn default() -> Self {
        Self {
            page_size_mode: PdfPageSizeMode::FitImage,
            margin_pt: 24.0,
            jpeg_quality: 88,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PdfPageInput {
    pub width_px: u32,
    pub height_px: u32,
    pub jpeg_bytes: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PdfPageGeometry {
    pub page_width_pt: f64,
    pub page_height_pt: f64,
    pub draw_x_pt: f64,
    pub draw_y_pt: f64,
    pub draw_width_pt: f64,
    pub draw_height_pt: f64,
}

/// Computes MediaBox dimensions and centered image placement transform in PDF points (1/72 in).
pub fn compute_pdf_page_geometry(
    width_px: u32,
    height_px: u32,
    opts: &PdfExportOptions,
) -> PdfPageGeometry {
    let margin = f64::from(opts.margin_pt).clamp(0.0, 144.0);
    let w_px = f64::from(width_px.max(1));
    let h_px = f64::from(height_px.max(1));

    match opts.page_size_mode {
        PdfPageSizeMode::FitImage => {
            // Standard 96 DPI -> 72 pt/inch scaling, clamped to PDF 1.4 14,400 pt user-space limit.
            let raw_w = w_px * 0.75;
            let raw_h = h_px * 0.75;
            let max_content = (MAX_PDF_PAGE_DIM_PT - margin * 2.0).max(72.0);
            let fit = (max_content / raw_w).min(max_content / raw_h).min(1.0);
            let draw_w = (raw_w * fit).max(1.0);
            let draw_h = (raw_h * fit).max(1.0);
            PdfPageGeometry {
                page_width_pt: draw_w + margin * 2.0,
                page_height_pt: draw_h + margin * 2.0,
                draw_x_pt: margin,
                draw_y_pt: margin,
                draw_width_pt: draw_w,
                draw_height_pt: draw_h,
            }
        }
        PdfPageSizeMode::A4Portrait => {
            let avail_w = (A4_WIDTH_PT - margin * 2.0).max(36.0);
            let avail_h = (A4_HEIGHT_PT - margin * 2.0).max(36.0);
            let scale = (avail_w / w_px).min(avail_h / h_px);
            let draw_w = (w_px * scale).max(1.0);
            let draw_h = (h_px * scale).max(1.0);
            PdfPageGeometry {
                page_width_pt: A4_WIDTH_PT,
                page_height_pt: A4_HEIGHT_PT,
                draw_x_pt: (A4_WIDTH_PT - draw_w) * 0.5,
                draw_y_pt: (A4_HEIGHT_PT - draw_h) * 0.5,
                draw_width_pt: draw_w,
                draw_height_pt: draw_h,
            }
        }
        PdfPageSizeMode::A4Landscape => {
            let avail_w = (A4_HEIGHT_PT - margin * 2.0).max(36.0);
            let avail_h = (A4_WIDTH_PT - margin * 2.0).max(36.0);
            let scale = (avail_w / w_px).min(avail_h / h_px);
            let draw_w = (w_px * scale).max(1.0);
            let draw_h = (h_px * scale).max(1.0);
            PdfPageGeometry {
                page_width_pt: A4_HEIGHT_PT,
                page_height_pt: A4_WIDTH_PT,
                draw_x_pt: (A4_HEIGHT_PT - draw_w) * 0.5,
                draw_y_pt: (A4_WIDTH_PT - draw_h) * 0.5,
                draw_width_pt: draw_w,
                draw_height_pt: draw_h,
            }
        }
    }
}

/// Builds a standards-compliant PDF 1.4 byte buffer containing 1..=50 JPEG image pages
/// with an exact byte-offset `xref` table and `%%EOF` trailer.
pub fn build_pdf_from_jpegs(
    pages: &[PdfPageInput],
    opts: &PdfExportOptions,
) -> Result<Vec<u8>, String> {
    if pages.is_empty() {
        return Err("PDF 导出需要至少 1 张图片".to_string());
    }
    if pages.len() > MAX_PDF_PAGES {
        return Err(format!("单次最多支持导出 {} 页 PDF", MAX_PDF_PAGES));
    }

    let mut estimated_bytes = 2048usize;
    for (idx, page) in pages.iter().enumerate() {
        if page.width_px == 0 || page.height_px == 0 {
            return Err(format!("第 {} 页图片尺寸无效", idx + 1));
        }
        if page.jpeg_bytes.len() < 4 || page.jpeg_bytes[0] != 0xFF || page.jpeg_bytes[1] != 0xD8 {
            return Err(format!("第 {} 页不是有效的 JPEG 图像数据", idx + 1));
        }
        estimated_bytes = estimated_bytes.saturating_add(page.jpeg_bytes.len() + 512);
    }

    let total_objects = 2 + pages.len() * 3;
    let mut offsets = vec![0usize; total_objects + 1];
    let mut out = Vec::with_capacity(estimated_bytes);

    // PDF 1.4 header + recommended 4-byte binary marker comment
    out.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");

    // Object 1: Catalog
    offsets[1] = out.len();
    out.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");

    // Object 2: Pages tree
    offsets[2] = out.len();
    let _ = write!(out, "2 0 obj\n<< /Type /Pages /Kids [");
    for idx in 0..pages.len() {
        let page_obj_id = 3 + idx * 3;
        if idx > 0 {
            out.push(b' ');
        }
        let _ = write!(out, "{page_obj_id} 0 R");
    }
    let _ = writeln!(out, "] /Count {} >>\nendobj", pages.len());

    // Per-page objects: Page (base), Image XObject (base + 1), Content stream (base + 2)
    for (idx, page) in pages.iter().enumerate() {
        let page_id = 3 + idx * 3;
        let img_id = page_id + 1;
        let content_id = page_id + 2;
        let geom = compute_pdf_page_geometry(page.width_px, page.height_px, opts);

        // Page dictionary
        offsets[page_id] = out.len();
        let _ = write!(
            out,
            "{page_id} 0 obj\n\
<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.2} {:.2}] \
/Resources << /XObject << /Im0 {img_id} 0 R >> /ProcSet [/PDF /ImageC] >> \
/Contents {content_id} 0 R >>\n\
endobj\n",
            geom.page_width_pt, geom.page_height_pt
        );

        // Image XObject (/DCTDecode JPEG)
        offsets[img_id] = out.len();
        let _ = write!(
            out,
            "{img_id} 0 obj\n\
<< /Type /XObject /Subtype /Image /Width {} /Height {} \
/ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\n\
stream\n",
            page.width_px,
            page.height_px,
            page.jpeg_bytes.len()
        );
        out.extend_from_slice(&page.jpeg_bytes);
        out.extend_from_slice(b"\nendstream\nendobj\n");

        // Content stream drawing /Im0 at computed transform matrix
        let content = format!(
            "q\n{:.2} 0 0 {:.2} {:.2} {:.2} cm\n/Im0 Do\nQ\n",
            geom.draw_width_pt, geom.draw_height_pt, geom.draw_x_pt, geom.draw_y_pt
        );
        offsets[content_id] = out.len();
        let _ = write!(
            out,
            "{content_id} 0 obj\n<< /Length {} >>\nstream\n{}endstream\nendobj\n",
            content.len(),
            content
        );
    }

    // Exact byte-offset xref table (each entry strictly 20 bytes per PDF 1.4 §3.4.3)
    let xref_offset = out.len();
    let _ = writeln!(out, "xref\n0 {}", total_objects + 1);
    out.extend_from_slice(b"0000000000 65535 f \n");
    for &offset in offsets.iter().skip(1) {
        let _ = writeln!(out, "{offset:010} 00000 n ");
    }

    let _ = write!(
        out,
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
        total_objects + 1,
        xref_offset
    );

    Ok(out)
}

/// Encodes 1..=50 RGBA8 pixel buffers into JPEG (compositing transparency onto white)
/// and packages them into a single multi-page PDF 1.4 document.
pub fn encode_rgba_frames_to_pdf(
    frames: &[(u32, u32, Vec<u8>)],
    opts: &PdfExportOptions,
) -> Result<Vec<u8>, String> {
    if frames.is_empty() {
        return Err("PDF 导出需要至少 1 张图片".to_string());
    }
    if frames.len() > MAX_PDF_PAGES {
        return Err(format!("单次最多支持导出 {} 页 PDF", MAX_PDF_PAGES));
    }

    let quality = opts.jpeg_quality.clamp(40, 98);
    let mut pages = Vec::with_capacity(frames.len());

    for (idx, (width, height, rgba)) in frames.iter().enumerate() {
        if *width == 0 || *height == 0 {
            return Err(format!("第 {} 张图片尺寸无效", idx + 1));
        }
        let pixel_count = (*width as usize)
            .checked_mul(*height as usize)
            .ok_or_else(|| format!("第 {} 张图片尺寸溢出", idx + 1))?;
        let expected_bytes = pixel_count
            .checked_mul(4)
            .ok_or_else(|| format!("第 {} 张图片缓冲区长度溢出", idx + 1))?;
        if rgba.len() < expected_bytes {
            return Err(format!("第 {} 张图片 RGBA 缓冲区长度不足", idx + 1));
        }

        // Alpha-composite onto crisp white background for clean RGB JPEG output.
        let mut rgb = Vec::with_capacity(pixel_count * 3);
        for px in rgba[..expected_bytes].as_chunks::<4>().0 {
            let a = u16::from(px[3]);
            if a == 255 {
                rgb.push(px[0]);
                rgb.push(px[1]);
                rgb.push(px[2]);
            } else {
                let inv = 255 - a;
                rgb.push(((u16::from(px[0]) * a + 255 * inv + 127) / 255) as u8);
                rgb.push(((u16::from(px[1]) * a + 255 * inv + 127) / 255) as u8);
                rgb.push(((u16::from(px[2]) * a + 255 * inv + 127) / 255) as u8);
            }
        }

        let mut jpeg_bytes = Vec::new();
        JpegEncoder::new_with_quality(&mut jpeg_bytes, quality)
            .encode(&rgb, *width, *height, ExtendedColorType::Rgb8)
            .map_err(|e| format!("第 {} 页 JPEG 编码失败: {}", idx + 1, e))?;

        pages.push(PdfPageInput {
            width_px: *width,
            height_px: *height,
            jpeg_bytes,
        });
    }

    build_pdf_from_jpegs(&pages, opts)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_solid_rgba(width: u32, height: u32, color: [u8; 4]) -> Vec<u8> {
        let n = (width as usize) * (height as usize);
        let mut buf = vec![0u8; n * 4];
        for px in buf.as_chunks_mut::<4>().0 {
            *px = color;
        }
        buf
    }

    fn verify_pdf_xref_integrity(pdf: &[u8], expected_pages: usize) {
        assert!(pdf.starts_with(b"%PDF-1.4\n"), "missing %PDF-1.4 header");
        assert!(pdf.ends_with(b"%%EOF\n"), "missing %%EOF trailer");

        let pdf_lossy = String::from_utf8_lossy(pdf);
        let expected_count = format!("/Count {expected_pages}");
        assert!(
            pdf_lossy.contains(&expected_count),
            "missing {expected_count} in Pages dictionary"
        );

        let startxref_pos = pdf_lossy
            .rfind("startxref\n")
            .expect("missing startxref marker");
        let after_startxref = &pdf_lossy[startxref_pos + "startxref\n".len()..];
        let xref_offset: usize = after_startxref
            .lines()
            .next()
            .expect("missing xref offset line")
            .trim()
            .parse()
            .expect("invalid xref offset integer");

        assert!(
            pdf[xref_offset..].starts_with(b"xref\n"),
            "startxref offset {xref_offset} does not point to xref table"
        );

        let xref_text = String::from_utf8_lossy(&pdf[xref_offset..]);
        let mut lines = xref_text.lines();
        assert_eq!(lines.next(), Some("xref"));
        let expected_total_objs = 2 + expected_pages * 3;
        assert_eq!(
            lines.next(),
            Some(format!("0 {}", expected_total_objs + 1).as_str())
        );
        assert_eq!(lines.next(), Some("0000000000 65535 f "));

        for obj_id in 1..=expected_total_objs {
            let entry = lines.next().expect("missing xref entry");
            assert_eq!(entry.len(), 19, "xref line (excluding LF) must be 19 bytes");
            assert!(entry.ends_with(" 00000 n "));
            let obj_offset: usize = entry[..10].parse().expect("10-digit xref byte offset");
            let expected_obj_header = format!("{obj_id} 0 obj\n");
            assert!(
                pdf[obj_offset..].starts_with(expected_obj_header.as_bytes()),
                "xref offset {obj_offset} for object {obj_id} does not start with {expected_obj_header:?}"
            );
        }
    }

    #[test]
    fn encodes_multi_page_rgba_to_valid_pdf14_with_exact_xref_offsets() {
        let f1 = make_solid_rgba(320, 180, [16, 112, 240, 255]);
        let f2 = make_solid_rgba(180, 320, [240, 84, 32, 200]);
        let f3 = make_solid_rgba(240, 240, [24, 180, 96, 255]);

        let opts = PdfExportOptions {
            page_size_mode: PdfPageSizeMode::A4Portrait,
            margin_pt: 24.0,
            jpeg_quality: 85,
        };
        let pdf = encode_rgba_frames_to_pdf(
            &[(320, 180, f1), (180, 320, f2), (240, 240, f3)],
            &opts,
        )
        .expect("encode 3-page PDF");

        verify_pdf_xref_integrity(&pdf, 3);
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("/Filter /DCTDecode"));
        assert!(text.contains("/ColorSpace /DeviceRGB"));
        assert!(text.contains("/MediaBox [0 0 595.28 841.89]"));
    }

    #[test]
    fn computes_a4_and_fit_image_mediabox_geometry_accurately() {
        let a4_opts = PdfExportOptions {
            page_size_mode: PdfPageSizeMode::A4Portrait,
            margin_pt: 24.0,
            jpeg_quality: 88,
        };
        let a4 = compute_pdf_page_geometry(1920, 1080, &a4_opts);
        assert!((a4.page_width_pt - A4_WIDTH_PT).abs() < 0.01);
        assert!((a4.page_height_pt - A4_HEIGHT_PT).abs() < 0.01);
        assert!((a4.draw_width_pt - (A4_WIDTH_PT - 48.0)).abs() < 0.1);
        assert!((a4.draw_x_pt - 24.0).abs() < 0.1);
        assert!(a4.draw_y_pt > 24.0);

        let fit_opts = PdfExportOptions {
            page_size_mode: PdfPageSizeMode::FitImage,
            margin_pt: 20.0,
            jpeg_quality: 88,
        };
        let fit = compute_pdf_page_geometry(800, 600, &fit_opts);
        // 800 * 0.75 = 600 pt, 600 * 0.75 = 450 pt, + 40 pt margins
        assert!((fit.draw_width_pt - 600.0).abs() < 0.01);
        assert!((fit.draw_height_pt - 450.0).abs() < 0.01);
        assert!((fit.page_width_pt - 640.0).abs() < 0.01);
        assert!((fit.page_height_pt - 490.0).abs() < 0.01);
        assert!((fit.draw_x_pt - 20.0).abs() < 0.01);
        assert!((fit.draw_y_pt - 20.0).abs() < 0.01);

        // Build real FitImage 1-page PDF and verify exact xref + MediaBox
        let frame = make_solid_rgba(80, 60, [50, 90, 140, 255]);
        let pdf = encode_rgba_frames_to_pdf(&[(80, 60, frame)], &fit_opts).expect("fit pdf");
        verify_pdf_xref_integrity(&pdf, 1);
        assert!(String::from_utf8_lossy(&pdf).contains("/MediaBox [0 0 100.00 85.00]"));
    }

    #[test]
    fn rejects_empty_zero_dim_invalid_jpeg_and_over_limit_pages() {
        let opts = PdfExportOptions::default();
        assert!(build_pdf_from_jpegs(&[], &opts).is_err());
        assert!(encode_rgba_frames_to_pdf(&[], &opts).is_err());

        // Zero dimensions
        let bad_dim = PdfPageInput {
            width_px: 0,
            height_px: 100,
            jpeg_bytes: vec![0xFF, 0xD8, 0xFF, 0xD9],
        };
        assert!(build_pdf_from_jpegs(&[bad_dim], &opts).is_err());

        // Non-JPEG magic header
        let bad_magic = PdfPageInput {
            width_px: 10,
            height_px: 10,
            jpeg_bytes: b"PNG_NOT_JPEG".to_vec(),
        };
        assert!(build_pdf_from_jpegs(&[bad_magic], &opts).is_err());

        // Exceeds MAX_PDF_PAGES (51 > 50)
        let dummy = PdfPageInput {
            width_px: 10,
            height_px: 10,
            jpeg_bytes: vec![0xFF, 0xD8, 0xFF, 0xD9],
        };
        let too_many = vec![dummy; MAX_PDF_PAGES + 1];
        assert!(build_pdf_from_jpegs(&too_many, &opts).is_err());
    }
}
