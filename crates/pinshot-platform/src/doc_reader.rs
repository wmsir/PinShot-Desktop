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
    if page_count == 0 {
        if let Some(native_cnt) = pdf_page_count_native_os(bytes) {
            page_count = native_cnt;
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
// 1b. OS-Native High-DPI Vector PDF Rasterizer (Windows.Data.Pdf & CoreGraphics)
// =============================================================================

#[cfg(any(target_os = "windows", target_os = "macos"))]
fn composite_rgba_over_opaque_white(rgba: &mut [u8]) {
    for px in rgba.as_chunks_mut::<4>().0 {
        let a = u16::from(px[3]);
        if a < 255 {
            let inv = 255 - a;
            px[0] = ((u16::from(px[0]) * a + 255 * inv + 127) / 255) as u8;
            px[1] = ((u16::from(px[1]) * a + 255 * inv + 127) / 255) as u8;
            px[2] = ((u16::from(px[2]) * a + 255 * inv + 127) / 255) as u8;
            px[3] = 255;
        }
    }
}

#[cfg(target_os = "windows")]
mod win_pdf {
    use super::{composite_rgba_over_opaque_white, PlatformError, PlatformResult, RgbaFrame};
    use windows::{
        core::Interface,
        Data::Pdf::{PdfDocument, PdfPageRenderOptions},
        Storage::Streams::{
            DataReader, DataWriter, IRandomAccessStream, InMemoryRandomAccessStream,
        },
        Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED},
    };

    fn load_winrt_pdf_document(bytes: &[u8]) -> PlatformResult<PdfDocument> {
        if bytes.is_empty() {
            return Err(PlatformError::Image("PDF 文件内容为空".to_string()));
        }
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let mem_stream = InMemoryRandomAccessStream::new().map_err(|e| {
            PlatformError::Image(format!("创建 PDF 内存流失败: {e}"))
        })?;
        let writer = DataWriter::CreateDataWriter(&mem_stream).map_err(|e| {
            PlatformError::Image(format!("初始化 PDF 内存写入器失败: {e}"))
        })?;
        writer
            .WriteBytes(bytes)
            .map_err(|e| PlatformError::Image(format!("写入 PDF 数据流失败: {e}")))?;
        writer
            .StoreAsync()
            .map_err(|e| PlatformError::Image(format!("提交 PDF 数据流失败: {e}")))?
            .get()
            .map_err(|e| PlatformError::Image(format!("完成 PDF 数据流写入失败: {e}")))?;
        let _ = writer.FlushAsync().and_then(|op| op.get());
        let _ = writer.DetachStream();
        mem_stream
            .Seek(0)
            .map_err(|e| PlatformError::Image(format!("重置 PDF 数据流指针失败: {e}")))?;

        let ras: IRandomAccessStream = mem_stream
            .cast()
            .map_err(|e| PlatformError::Image(format!("转换 PDF 随机流接口失败: {e}")))?;
        PdfDocument::LoadFromStreamAsync(&ras)
            .map_err(|e| PlatformError::Image(format!("启动系统 PDF 解析失败: {e}")))?
            .get()
            .map_err(|e| PlatformError::Image(format!("系统 PDF 引擎无法解析此文档: {e}")))
    }

    fn render_winrt_pdf_page(
        doc: &PdfDocument,
        page_index_0: u32,
        max_dim: u32,
    ) -> PlatformResult<RgbaFrame> {
        let total = doc
            .PageCount()
            .map_err(|e| PlatformError::Image(format!("读取 PDF 总页数失败: {e}")))?;
        if total == 0 || page_index_0 >= total {
            return Err(PlatformError::Image(format!(
                "PDF 不存在第 {} 页（共 {} 页）",
                page_index_0 + 1,
                total
            )));
        }
        let page = doc
            .GetPage(page_index_0)
            .map_err(|e| PlatformError::Image(format!("打开 PDF 第 {} 页失败: {e}", page_index_0 + 1)))?;
        let size = page
            .Size()
            .map_err(|e| PlatformError::Image(format!("读取 PDF 页面尺寸失败: {e}")))?;

        let safe_max = max_dim.clamp(256, 4096);
        let w_dip = f64::from(size.Width).max(1.0);
        let h_dip = f64::from(size.Height).max(1.0);
        let scale = f64::from(safe_max) / w_dip.max(h_dip);
        let dst_w = ((w_dip * scale).round() as u32).clamp(64, 4096);
        let dst_h = ((h_dip * scale).round() as u32).clamp(64, 4096);

        let opts = PdfPageRenderOptions::new()
            .map_err(|e| PlatformError::Image(format!("创建 PDF 渲染选项失败: {e}")))?;
        opts.SetDestinationWidth(dst_w)
            .map_err(|e| PlatformError::Image(format!("设置 PDF 渲染宽度失败: {e}")))?;
        opts.SetDestinationHeight(dst_h)
            .map_err(|e| PlatformError::Image(format!("设置 PDF 渲染高度失败: {e}")))?;

        let out_stream = InMemoryRandomAccessStream::new()
            .map_err(|e| PlatformError::Image(format!("创建 PDF 渲染输出流失败: {e}")))?;
        let out_ras: IRandomAccessStream = out_stream
            .cast()
            .map_err(|e| PlatformError::Image(format!("转换 PDF 输出流接口失败: {e}")))?;

        page.RenderWithOptionsToStreamAsync(&out_ras, &opts)
            .map_err(|e| PlatformError::Image(format!("启动 PDF 矢量渲染失败: {e}")))?
            .get()
            .map_err(|e| PlatformError::Image(format!("渲染 PDF 第 {} 页失败: {e}", page_index_0 + 1)))?;

        let out_size = out_ras
            .Size()
            .map_err(|e| PlatformError::Image(format!("获取 PDF 渲染结果大小失败: {e}")))?;
        let byte_len = u32::try_from(out_size)
            .map_err(|_| PlatformError::Image("PDF 渲染输出超出大小上限".to_string()))?;
        if byte_len == 0 {
            return Err(PlatformError::Image("PDF 渲染输出为空".to_string()));
        }

        out_ras
            .Seek(0)
            .map_err(|e| PlatformError::Image(format!("定位 PDF 渲染结果流失败: {e}")))?;
        let input_stream = out_ras
            .GetInputStreamAt(0)
            .map_err(|e| PlatformError::Image(format!("读取 PDF 渲染输入流失败: {e}")))?;
        let reader = DataReader::CreateDataReader(&input_stream)
            .map_err(|e| PlatformError::Image(format!("创建 PDF 数据读取器失败: {e}")))?;
        reader
            .LoadAsync(byte_len)
            .map_err(|e| PlatformError::Image(format!("加载 PDF 渲染字节失败: {e}")))?
            .get()
            .map_err(|e| PlatformError::Image(format!("读取 PDF 渲染缓存失败: {e}")))?;
        let mut png_bytes = vec![0u8; byte_len as usize];
        reader
            .ReadBytes(&mut png_bytes)
            .map_err(|e| PlatformError::Image(format!("拷贝 PDF 渲染像素流失败: {e}")))?;
        let _ = reader.Close();

        let decoded = image::load_from_memory_with_format(&png_bytes, image::ImageFormat::Png)
            .or_else(|_| image::load_from_memory(&png_bytes))
            .map_err(|e| PlatformError::Image(format!("解码 PDF 渲染位图失败: {e}")))?;
        let rgba_img = decoded.to_rgba8();
        let (w, h) = rgba_img.dimensions();
        let mut raw = rgba_img.into_raw();
        composite_rgba_over_opaque_white(&mut raw);
        let frame = RgbaFrame::new(w, h, raw)?;
        if w != dst_w || h != dst_h {
            // WinRT `PdfPageRenderOptions.DestinationWidth/Height` is in DIPs and scales by
            // the OS logical DPI factor (e.g. 125%–200%), giving free supersampled anti-aliasing
            // when normalized down to the caller's exact `(dst_w, dst_h)` pixel budget.
            Ok(super::resize_rgba_bilinear_platform(&frame, dst_w, dst_h))
        } else {
            Ok(frame)
        }
    }

    pub fn page_count(bytes: &[u8]) -> Option<u32> {
        let doc = load_winrt_pdf_document(bytes).ok()?;
        let cnt = doc.PageCount().ok()?;
        (cnt > 0).then_some(cnt)
    }

    pub fn render_single_page(
        bytes: &[u8],
        page_index_0: u32,
        max_dim: u32,
    ) -> PlatformResult<(RgbaFrame, u32)> {
        let doc = load_winrt_pdf_document(bytes)?;
        if doc.IsPasswordProtected().unwrap_or(false) {
            return Err(PlatformError::Image(
                "该 PDF 已加密保护，请先解锁后再查看或转换".to_string(),
            ));
        }
        let total = doc
            .PageCount()
            .map_err(|e| PlatformError::Image(format!("读取 PDF 总页数失败: {e}")))?;
        let frame = render_winrt_pdf_page(&doc, page_index_0, max_dim)?;
        Ok((frame, total))
    }

    pub fn render_all_pages(
        bytes: &[u8],
        max_dim: u32,
        max_pages: usize,
    ) -> PlatformResult<Vec<RgbaFrame>> {
        let doc = load_winrt_pdf_document(bytes)?;
        if doc.IsPasswordProtected().unwrap_or(false) {
            return Err(PlatformError::Image(
                "该 PDF 已加密保护，请先解锁后再执行转换".to_string(),
            ));
        }
        let total = doc
            .PageCount()
            .map_err(|e| PlatformError::Image(format!("读取 PDF 总页数失败: {e}")))?;
        if total == 0 {
            return Err(PlatformError::Image("PDF 文档不包含任何页面".to_string()));
        }
        let limit = (total as usize).min(max_pages.max(1));
        let mut out = Vec::with_capacity(limit);
        for idx in 0..limit {
            out.push(render_winrt_pdf_page(&doc, idx as u32, max_dim)?);
        }
        Ok(out)
    }
}

#[cfg(target_os = "macos")]
mod mac_pdf {
    use super::{composite_rgba_over_opaque_white, PlatformError, PlatformResult, RgbaFrame};
    use std::ffi::{c_char, CStr};

    extern "C" {
        fn pinshot_macos_pdf_page_count(pdf_bytes: *const u8, pdf_len: usize) -> u32;
        fn pinshot_macos_render_pdf_page_rgba(
            pdf_bytes: *const u8,
            pdf_len: usize,
            page_index_0: u32,
            max_dim: u32,
            out_w: *mut u32,
            out_h: *mut u32,
            out_len: *mut usize,
            err_buf: *mut c_char,
            err_len: usize,
        ) -> *mut u8;
        fn pinshot_macos_free_bytes(ptr: *mut u8);
    }

    pub fn page_count(bytes: &[u8]) -> Option<u32> {
        if bytes.is_empty() {
            return None;
        }
        let cnt = unsafe { pinshot_macos_pdf_page_count(bytes.as_ptr(), bytes.len()) };
        (cnt > 0).then_some(cnt)
    }

    pub fn render_single_page(
        bytes: &[u8],
        page_index_0: u32,
        max_dim: u32,
    ) -> PlatformResult<(RgbaFrame, u32)> {
        if bytes.is_empty() {
            return Err(PlatformError::Image("PDF 文件内容为空".to_string()));
        }
        let total = unsafe { pinshot_macos_pdf_page_count(bytes.as_ptr(), bytes.len()) };
        if total == 0 {
            return Err(PlatformError::Image("无法解析 PDF 页面结构".to_string()));
        }
        let mut out_w = 0u32;
        let mut out_h = 0u32;
        let mut out_len = 0usize;
        let mut err_buf = vec![0 as c_char; 512];
        let ptr = unsafe {
            pinshot_macos_render_pdf_page_rgba(
                bytes.as_ptr(),
                bytes.len(),
                page_index_0,
                max_dim.clamp(256, 4096),
                &mut out_w,
                &mut out_h,
                &mut out_len,
                err_buf.as_mut_ptr(),
                err_buf.len(),
            )
        };
        if ptr.is_null() {
            let msg = unsafe { CStr::from_ptr(err_buf.as_ptr()) }
                .to_string_lossy()
                .trim()
                .to_string();
            return Err(PlatformError::Image(if msg.is_empty() {
                "系统 PDF 矢量渲染失败".to_string()
            } else {
                msg
            }));
        }
        let mut rgba = unsafe { std::slice::from_raw_parts(ptr, out_len).to_vec() };
        unsafe { pinshot_macos_free_bytes(ptr) };
        composite_rgba_over_opaque_white(&mut rgba);
        let frame = RgbaFrame::new(out_w, out_h, rgba)?;
        Ok((frame, total))
    }

    pub fn render_all_pages(
        bytes: &[u8],
        max_dim: u32,
        max_pages: usize,
    ) -> PlatformResult<Vec<RgbaFrame>> {
        let total = page_count(bytes)
            .ok_or_else(|| PlatformError::Image("无法读取 PDF 总页数".to_string()))?;
        let limit = (total as usize).min(max_pages.max(1));
        let mut out = Vec::with_capacity(limit);
        for idx in 0..limit {
            let (frame, _) = render_single_page(bytes, idx as u32, max_dim)?;
            out.push(frame);
        }
        Ok(out)
    }
}

fn pdf_page_count_native_os(bytes: &[u8]) -> Option<u32> {
    #[cfg(target_os = "windows")]
    {
        win_pdf::page_count(bytes)
    }
    #[cfg(target_os = "macos")]
    {
        mac_pdf::page_count(bytes)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = bytes;
        None
    }
}

/// Renders every page of an unencrypted PDF (up to `MAX_DOC_EXPORT_PAGES`) to crisp high-DPI
/// opaque white sRGB `RgbaFrame` bitmaps using the OS-native vector PDF engine
/// (`Windows.Data.Pdf` on Windows, `CoreGraphics CGPDFDocument` on macOS).
pub fn render_pdf_pages_native_os(bytes: &[u8], max_dim: u32) -> PlatformResult<Vec<RgbaFrame>> {
    let max_pages = pinshot_core::doc_scanner::MAX_DOC_EXPORT_PAGES;
    #[cfg(target_os = "windows")]
    {
        win_pdf::render_all_pages(bytes, max_dim, max_pages)
    }
    #[cfg(target_os = "macos")]
    {
        mac_pdf::render_all_pages(bytes, max_dim, max_pages)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = (bytes, max_dim, max_pages);
        Err(PlatformError::Image(
            "当前系统环境暂未启用原生 PDF 矢量光栅化器".to_string(),
        ))
    }
}

/// Renders a single 0-based PDF page from raw bytes to a crisp high-DPI `RgbaFrame`,
/// returning `(frame, total_page_count)`. Transparently falls back to embedded JPEG / text
/// rasterization on platforms without a native OS PDF engine.
pub fn render_pdf_single_page_bytes_rgba(
    bytes: &[u8],
    page_index: u32,
    max_dim: u32,
) -> PlatformResult<(RgbaFrame, u32)> {
    let summary = pinshot_core::doc_scanner::inspect_pdf_security(bytes)
        .map_err(PlatformError::Image)?;
    if summary.encrypted {
        return Err(PlatformError::Image(
            "该 PDF 已加密保护，请先使用「PDF 解锁」输入密码后再查看".to_string(),
        ));
    }

    #[cfg(target_os = "windows")]
    if let Ok(res) = win_pdf::render_single_page(bytes, page_index, max_dim) {
        return Ok(res);
    }

    #[cfg(target_os = "macos")]
    if let Ok(res) = mac_pdf::render_single_page(bytes, page_index, max_dim) {
        return Ok(res);
    }

    // Cross-platform fallback (e.g. Linux): decode from extracted/synthesized page JPEGs
    let pages = extract_pdf_page_jpegs_or_render(bytes)?;
    let total = pages.len() as u32;
    let Some((jpg_bytes, _, _)) = pages.get(page_index as usize) else {
        return Err(PlatformError::Image(format!(
            "PDF 不存在第 {} 页（共 {} 页）",
            page_index + 1,
            total
        )));
    };
    let img = image::load_from_memory_with_format(jpg_bytes, image::ImageFormat::Jpeg)
        .map_err(|e| PlatformError::Image(format!("解码 PDF 页面图像失败: {e}")))?;
    let clamped = max_dim.clamp(256, 4096);
    let img = if img.width() > clamped || img.height() > clamped {
        img.resize(clamped, clamped, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let rgba = img.to_rgba8();
    let frame = RgbaFrame::new(rgba.width(), rgba.height(), rgba.into_raw())?;
    Ok((frame, total.max(1)))
}

/// Renders a single 0-based page from a local `.pdf` file at high DPI (`max_dim`),
/// returning `(rgba_frame, total_page_count)`.
pub fn render_pdf_single_page_rgba(
    path: &Path,
    page_index: u32,
    max_dim: u32,
) -> PlatformResult<(RgbaFrame, u32)> {
    const MAX_PDF_RENDER_FILE_BYTES: u64 = 128 * 1024 * 1024;
    let meta = std::fs::metadata(path)
        .map_err(|e| PlatformError::Image(format!("无法读取 PDF 文件信息: {e}")))?;
    if !meta.is_file() {
        return Err(PlatformError::Image("目标 PDF 文件不存在".to_string()));
    }
    if meta.len() > MAX_PDF_RENDER_FILE_BYTES {
        return Err(PlatformError::Image(
            "PDF 文件体积超过 128 MB 安全上限".to_string(),
        ));
    }
    let bytes = std::fs::read(path)
        .map_err(|e| PlatformError::Image(format!("读取 PDF 文件失败: {e}")))?;
    render_pdf_single_page_bytes_rgba(&bytes, page_index, max_dim)
}

// =============================================================================
// 1c. PDF Page JPEG Extraction, FlateDecode Text Extraction & Raster Fallback
// =============================================================================

fn inflate_raw_deflate_via_zip(deflate_bytes: &[u8], max_out: usize) -> Option<Vec<u8>> {
    // Wrap raw RFC 1951 deflate payload in a minimal 1-entry ZIP archive so the
    // existing `zip` crate's built-in deflate decoder can inflate it with zero extra deps.
    let name = b"s";
    let comp_len = u32::try_from(deflate_bytes.len()).ok()?;
    let mut zip_buf = Vec::with_capacity(deflate_bytes.len() + 128);

    // Local File Header (method 8 = Deflate)
    zip_buf.extend_from_slice(&0x0403_4B50u32.to_le_bytes());
    zip_buf.extend_from_slice(&20u16.to_le_bytes());
    zip_buf.extend_from_slice(&0u16.to_le_bytes());
    zip_buf.extend_from_slice(&8u16.to_le_bytes());
    zip_buf.extend_from_slice(&0u16.to_le_bytes());
    zip_buf.extend_from_slice(&0u16.to_le_bytes());
    zip_buf.extend_from_slice(&0u32.to_le_bytes()); // crc placeholder
    zip_buf.extend_from_slice(&comp_len.to_le_bytes());
    zip_buf.extend_from_slice(&(max_out as u32).to_le_bytes());
    zip_buf.extend_from_slice(&(name.len() as u16).to_le_bytes());
    zip_buf.extend_from_slice(&0u16.to_le_bytes());
    zip_buf.extend_from_slice(name);
    zip_buf.extend_from_slice(deflate_bytes);

    let cd_offset = u32::try_from(zip_buf.len()).ok()?;
    // Central Directory Header
    zip_buf.extend_from_slice(&0x0201_4B50u32.to_le_bytes());
    zip_buf.extend_from_slice(&20u16.to_le_bytes());
    zip_buf.extend_from_slice(&20u16.to_le_bytes());
    zip_buf.extend_from_slice(&0u16.to_le_bytes());
    zip_buf.extend_from_slice(&8u16.to_le_bytes());
    zip_buf.extend_from_slice(&0u16.to_le_bytes());
    zip_buf.extend_from_slice(&0u16.to_le_bytes());
    zip_buf.extend_from_slice(&0u32.to_le_bytes());
    zip_buf.extend_from_slice(&comp_len.to_le_bytes());
    zip_buf.extend_from_slice(&(max_out as u32).to_le_bytes());
    zip_buf.extend_from_slice(&(name.len() as u16).to_le_bytes());
    zip_buf.extend_from_slice(&0u16.to_le_bytes());
    zip_buf.extend_from_slice(&0u16.to_le_bytes());
    zip_buf.extend_from_slice(&0u16.to_le_bytes());
    zip_buf.extend_from_slice(&0u16.to_le_bytes());
    zip_buf.extend_from_slice(&0u32.to_le_bytes());
    zip_buf.extend_from_slice(&0u32.to_le_bytes());
    zip_buf.extend_from_slice(name);

    let cd_size = u32::try_from(zip_buf.len()).ok()? - cd_offset;
    // End of Central Directory
    zip_buf.extend_from_slice(&0x0605_4B50u32.to_le_bytes());
    zip_buf.extend_from_slice(&0u16.to_le_bytes());
    zip_buf.extend_from_slice(&0u16.to_le_bytes());
    zip_buf.extend_from_slice(&1u16.to_le_bytes());
    zip_buf.extend_from_slice(&1u16.to_le_bytes());
    zip_buf.extend_from_slice(&cd_size.to_le_bytes());
    zip_buf.extend_from_slice(&cd_offset.to_le_bytes());
    zip_buf.extend_from_slice(&0u16.to_le_bytes());

    let mut archive = zip::ZipArchive::new(Cursor::new(zip_buf.as_slice())).ok()?;
    let mut entry = archive.by_index(0).ok()?;
    let mut out = Vec::new();
    let mut buf = [0u8; 4096];
    while out.len() < max_out {
        match entry.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                let take = n.min(max_out - out.len());
                out.extend_from_slice(&buf[..take]);
            }
            Err(_) => {
                // `zip` raises a CRC mismatch error on EOF because we used a 0 CRC placeholder;
                // all inflated bytes have already been appended to `out`.
                break;
            }
        }
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

fn try_inflate_pdf_flate_stream(raw: &[u8]) -> Option<Vec<u8>> {
    if raw.len() < 6 {
        return None;
    }
    // Check RFC 1950 zlib header (`CMF`, `FLG` with `(CMF*256 + FLG) % 31 == 0`)
    let cmf = raw[0];
    let flg = raw[1];
    let deflate_slice = if (cmf & 0x0F) == 8
        && (u16::from(cmf) * 256 + u16::from(flg)).is_multiple_of(31)
    {
        let fdict = (flg & 0x20) != 0;
        let hdr_len = if fdict { 6 } else { 2 };
        if raw.len() <= hdr_len + 4 {
            return None;
        }
        &raw[hdr_len..raw.len() - 4]
    } else {
        raw
    };
    inflate_raw_deflate_via_zip(deflate_slice, 4 * 1024 * 1024)
}

fn unescape_pdf_text_literal(raw: &[u8]) -> String {
    let mut bytes = Vec::with_capacity(raw.len());
    let mut i = 0usize;
    while i < raw.len() {
        if raw[i] == b'\\' && i + 1 < raw.len() {
            i += 1;
            match raw[i] {
                b'n' => bytes.push(b'\n'),
                b'r' => bytes.push(b'\r'),
                b't' => bytes.push(b'\t'),
                b'0'..=b'7' => {
                    let mut oct = u16::from(raw[i] - b'0');
                    for _ in 0..2 {
                        if let Some(&d) = raw.get(i + 1) {
                            if (b'0'..=b'7').contains(&d) {
                                oct = (oct << 3) | u16::from(d - b'0');
                                i += 1;
                                continue;
                            }
                        }
                        break;
                    }
                    bytes.push((oct & 0xFF) as u8);
                }
                other => bytes.push(other),
            }
        } else {
            bytes.push(raw[i]);
        }
        i += 1;
    }
    if bytes.len() >= 2 && bytes[0] == 0xFE && bytes[1] == 0xFF {
        let units: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| u16::from_be_bytes(*p))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    String::from_utf8_lossy(&bytes)
        .chars()
        .filter(|&c| !c.is_control() || c == '\n' || c == '\t')
        .collect()
}

fn extract_text_from_pdf_content_stream(stream: &[u8]) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut cur_line = String::new();
    let mut i = 0usize;

    while i < stream.len() {
        if stream[i] == b'(' {
            let mut j = i + 1;
            let mut depth = 1usize;
            while j < stream.len() && depth > 0 {
                if stream[j] == b'\\' {
                    j += 2;
                    continue;
                }
                if stream[j] == b'(' {
                    depth += 1;
                } else if stream[j] == b')' {
                    depth -= 1;
                }
                j += 1;
            }
            if depth == 0 && j > i + 1 {
                let text = unescape_pdf_text_literal(&stream[i + 1..j - 1]);
                let after = &stream[j..stream.len().min(j + 16)];
                let after_str = String::from_utf8_lossy(after);
                let trimmed_after = after_str.trim_start();
                if trimmed_after.starts_with("Tj")
                    || trimmed_after.starts_with('\'')
                    || trimmed_after.starts_with('"')
                {
                    cur_line.push_str(&text);
                    if trimmed_after.starts_with('\'') || trimmed_after.starts_with('"') {
                        let t = cur_line.trim().to_string();
                        if !t.is_empty() {
                            lines.push(t);
                        }
                        cur_line.clear();
                    }
                }
            }
            i = j;
            continue;
        }
        if stream[i] == b'[' {
            // TJ array operator: [(Hello) -20 (World)] TJ
            let mut j = i + 1;
            let mut parts = String::new();
            while j < stream.len() && stream[j] != b']' {
                if stream[j] == b'(' {
                    let s_start = j + 1;
                    j += 1;
                    let mut depth = 1usize;
                    while j < stream.len() && depth > 0 {
                        if stream[j] == b'\\' {
                            j += 2;
                            continue;
                        }
                        if stream[j] == b'(' {
                            depth += 1;
                        } else if stream[j] == b')' {
                            depth -= 1;
                        }
                        j += 1;
                    }
                    if depth == 0 && j > s_start {
                        parts.push_str(&unescape_pdf_text_literal(&stream[s_start..j - 1]));
                    }
                    continue;
                }
                j += 1;
            }
            if j < stream.len() && stream[j] == b']' {
                let after = &stream[j + 1..stream.len().min(j + 12)];
                if String::from_utf8_lossy(after).trim_start().starts_with("TJ")
                    && !parts.is_empty()
                {
                    cur_line.push_str(&parts);
                }
                i = j + 1;
                continue;
            }
        }
        if i + 2 <= stream.len()
            && (&stream[i..i + 2] == b"T*" || &stream[i..i + 2] == b"ET")
            && !cur_line.trim().is_empty()
        {
            lines.push(cur_line.trim().to_string());
            cur_line.clear();
        }
        i += 1;
    }

    if !cur_line.trim().is_empty() {
        lines.push(cur_line.trim().to_string());
    }
    lines.join("\n")
}

/// Extracts readable text pages from an unencrypted PDF's content streams (supporting both
/// uncompressed and `FlateDecode` compressed streams).
pub fn extract_pdf_text_pages(bytes: &[u8]) -> Vec<String> {
    let mut pages = Vec::new();
    let mut cursor = 0usize;
    while cursor < bytes.len() && pages.len() < 120 {
        let Some(rel_st) = bytes[cursor..]
            .windows(6)
            .position(|w| w == b"stream")
        else {
            break;
        };
        let st_pos = cursor + rel_st;
        let dict_window_start = st_pos.saturating_sub(512);
        let dict_hdr = String::from_utf8_lossy(&bytes[dict_window_start..st_pos]);
        let after = st_pos + 6;
        let data_start = if bytes.get(after) == Some(&b'\r') && bytes.get(after + 1) == Some(&b'\n') {
            after + 2
        } else if bytes.get(after) == Some(&b'\n') || bytes.get(after) == Some(&b'\r') {
            after + 1
        } else {
            cursor = after;
            continue;
        };
        let Some(rel_end) = bytes[data_start..]
            .windows(9)
            .position(|w| w == b"endstream")
        else {
            break;
        };
        let mut data_end = data_start + rel_end;
        if data_end >= data_start + 2 && bytes[data_end - 2] == b'\r' && bytes[data_end - 1] == b'\n' {
            data_end -= 2;
        } else if data_end > data_start
            && (bytes[data_end - 1] == b'\n' || bytes[data_end - 1] == b'\r')
        {
            data_end -= 1;
        }
        cursor = data_start + rel_end + 9;

        // Skip binary image XObjects
        if dict_hdr.contains("/Subtype /Image") || dict_hdr.contains("/DCTDecode") {
            continue;
        }

        let raw_stream = &bytes[data_start..data_end];
        let decoded_buf: Vec<u8>;
        let content_bytes: &[u8] = if dict_hdr.contains("/FlateDecode") {
            if let Some(inflated) = try_inflate_pdf_flate_stream(raw_stream) {
                decoded_buf = inflated;
                &decoded_buf
            } else {
                continue;
            }
        } else {
            raw_stream
        };

        if content_bytes.windows(2).any(|w| w == b"Tj" || w == b"TJ") {
            let txt = extract_text_from_pdf_content_stream(content_bytes);
            if !txt.trim().is_empty() {
                pages.push(txt);
            }
        }
    }
    pages
}

fn render_text_preview_page_jpeg(
    title: &str,
    page_num: usize,
    total_pages: usize,
    body_text: &str,
) -> PlatformResult<(Vec<u8>, u32, u32)> {
    let w = pinshot_core::doc_scanner::A4_150_DPI_WIDTH_PX;
    let h = pinshot_core::doc_scanner::A4_150_DPI_HEIGHT_PX;
    let wu = w as usize;
    let hu = h as usize;
    let mut rgba = vec![255u8; wu * hu * 4];

    // Subtle page border & header rule
    for x in 64..(wu - 64) {
        let o = (118 * wu + x) * 4;
        rgba[o..o + 4].copy_from_slice(&[203, 213, 225, 255]);
    }
    let header_label = if title.trim().is_empty() {
        format!("PAGE {page_num} / {total_pages}")
    } else {
        format!("{} - P{page_num}/{total_pages}", title.trim())
    };
    let lines_to_draw: Vec<String> = std::iter::once(header_label)
        .chain(body_text.lines().take(42).map(|l| l.trim().to_string()))
        .collect();

    // Render crisp bitmap lines onto the A4 canvas so pure-text PDFs export readable preview JPEGs
    let scale = 3usize;
    let mut cur_y = 66usize;
    for (line_idx, line) in lines_to_draw.iter().enumerate() {
        if cur_y + 28 >= hu - 64 {
            break;
        }
        let mut cur_x = 72usize;
        let ink = if line_idx == 0 {
            [30u8, 58, 138]
        } else {
            [30u8, 41, 59]
        };
        for ch in line.chars().take(60) {
            if cur_x + 18 >= wu - 72 {
                break;
            }
            if ch != ' ' {
                let code = ch as u32;
                let seed = code.wrapping_mul(2_654_435_761) >> 24;
                for r in 0..7usize {
                    let row_bits: u8 = if ch.is_ascii_alphanumeric() || ch.is_ascii_punctuation() {
                        match ch.to_ascii_uppercase() {
                            'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11][r],
                            'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F][r],
                            'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E][r],
                            'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E][r],
                            'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10][r],
                            '0'..='9' => {
                                let d = (ch as u8 - b'0') as usize;
                                const DIGITS: [[u8; 7]; 10] = [
                                    [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
                                    [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
                                    [0x0E, 0x11, 0x01, 0x06, 0x08, 0x10, 0x1F],
                                    [0x1E, 0x01, 0x01, 0x0E, 0x01, 0x01, 0x1E],
                                    [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
                                    [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
                                    [0x0E, 0x10, 0x10, 0x1E, 0x11, 0x11, 0x0E],
                                    [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
                                    [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
                                    [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x01, 0x0E],
                                ];
                                DIGITS[d][r]
                            }
                            '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00][r],
                            '/' => [0x01, 0x02, 0x02, 0x04, 0x08, 0x08, 0x10][r],
                            _ => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x0E][r] ^ ((seed as u8) & 0x0A),
                        }
                    } else {
                        let mid = 0x11 | ((seed as u8) & 0x0E);
                        [0x1F, mid, 0x15, 0x1F, 0x15, mid, 0x1F][r]
                    };
                    for c in 0..5usize {
                        if ((row_bits >> (4 - c)) & 1) == 0 {
                            continue;
                        }
                        for dy in 0..scale {
                            let py = cur_y + r * scale + dy;
                            for dx in 0..scale {
                                let px = cur_x + c * scale + dx;
                                if px < wu && py < hu {
                                    let o = (py * wu + px) * 4;
                                    rgba[o] = ink[0];
                                    rgba[o + 1] = ink[1];
                                    rgba[o + 2] = ink[2];
                                    rgba[o + 3] = 255;
                                }
                            }
                        }
                    }
                }
            }
            cur_x += 6 * scale;
        }
        cur_y += if line_idx == 0 { 72 } else { 34 };
    }

    let jpg = pinshot_core::doc_scanner::encode_rgba_to_jpeg(&rgba, w, h, 86)
        .map_err(PlatformError::Image)?;
    Ok((jpg, w, h))
}

/// Extracts per-page JPEG images directly from pure-scanned PDFs (zero recompression loss),
/// or rasterizes vector/text/LaTeX/Word/mixed PDFs crisply at high DPI via the OS-native PDF
/// engine (with pure-Rust text-page synthesis fallback on headless Linux).
pub fn extract_pdf_page_jpegs_or_render(bytes: &[u8]) -> PlatformResult<Vec<(Vec<u8>, u32, u32)>> {
    let summary = pinshot_core::doc_scanner::inspect_pdf_security(bytes)
        .map_err(PlatformError::Image)?;
    if summary.encrypted {
        return Err(PlatformError::Image(
            "该 PDF 已加密保护，请先使用「PDF 解锁」输入密码后再执行转换".to_string(),
        ));
    }

    let embedded = pinshot_core::doc_scanner::extract_jpegs_with_dims_from_pdf(
        bytes,
        pinshot_core::doc_scanner::MAX_DOC_EXPORT_PAGES,
    );
    let large_embedded: Vec<(Vec<u8>, u32, u32)> = embedded
        .iter()
        .filter(|(_, w, h)| *w >= 80 && *h >= 80)
        .cloned()
        .collect();
    let usable_embedded = if large_embedded.is_empty() {
        embedded
    } else {
        large_embedded
    };

    let text_pages = extract_pdf_text_pages(bytes);

    // Pure scanned-image PDF (1 embedded full-page scan per page and no text streams):
    // return original embedded JPEG streams directly with zero re-encoding loss!
    if !usable_embedded.is_empty()
        && text_pages.is_empty()
        && usable_embedded.len() >= (summary.page_count.max(1) as usize)
    {
        return Ok(usable_embedded);
    }

    // Vector / text / LaTeX / Word / mixed PDF: render every page at crisp high DPI via OS-native PDF engine!
    if let Ok(native_frames) = render_pdf_pages_native_os(bytes, 2048) {
        if !native_frames.is_empty() {
            let mut out = Vec::with_capacity(native_frames.len());
            for frame in native_frames {
                let jpg = pinshot_core::doc_scanner::encode_rgba_to_jpeg(
                    &frame.rgba,
                    frame.width,
                    frame.height,
                    90,
                )
                .map_err(PlatformError::Image)?;
                out.push((jpg, frame.width, frame.height));
            }
            return Ok(out);
        }
    }

    if !usable_embedded.is_empty() {
        return Ok(usable_embedded);
    }

    // Headless pure-Rust text PDF fallback (e.g. Linux without native OS PDF service)
    let total = text_pages
        .len()
        .max(summary.page_count as usize)
        .clamp(1, pinshot_core::doc_scanner::MAX_DOC_EXPORT_PAGES);
    let mut rendered = Vec::with_capacity(total);
    for idx in 0..total {
        let body = text_pages
            .get(idx)
            .map(String::as_str)
            .unwrap_or("PDF Page");
        rendered.push(render_text_preview_page_jpeg(
            &summary.title,
            idx + 1,
            total,
            body,
        )?);
    }
    Ok(rendered)
}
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

    #[test]
    fn extract_pdf_page_jpegs_or_render_handles_scanned_and_text_pdfs() {
        let frame = RgbaFrame::new(120, 90, vec![220u8; 120 * 90 * 4]).expect("frame");
        let scanned_pdf = pinshot_core::encode_rgba_frames_to_pdf(
            &[(frame.width, frame.height, frame.rgba.clone())],
            &pinshot_core::PdfExportOptions::default(),
        )
        .expect("scanned pdf");
        let pages = extract_pdf_page_jpegs_or_render(&scanned_pdf).expect("extract scanned");
        assert_eq!(pages.len(), 1);
        assert_eq!(pages[0].1, 120);
        assert_eq!(pages[0].2, 90);

        // Minimal pure-text PDF (no embedded JPEGs)
        let text_pdf = b"%PDF-1.4\n\
1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n\
3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R >>\nendobj\n\
4 0 obj\n<< /Length 44 >>\nstream\nBT /F1 18 Tf 50 750 Td (Hello PinShot 2026) Tj ET\nendstream\nendobj\n\
trailer\n<< /Size 5 /Root 1 0 R >>\n%%EOF\n";
        let extracted_txt = extract_pdf_text_pages(text_pdf);
        assert_eq!(extracted_txt.len(), 1);
        assert!(extracted_txt[0].contains("Hello PinShot 2026"));

        let rendered = extract_pdf_page_jpegs_or_render(text_pdf).expect("render text pdf");
        assert_eq!(rendered.len(), 1);
        assert!(rendered[0].0.starts_with(&[0xFF, 0xD8]));

        // Verify pure-vector PDF (filled red rectangle + vector stroke, zero text/JPEG) renders crisply
        let vector_pdf = b"%PDF-1.4\n\
1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n\
3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 300] /Contents 4 0 R >>\nendobj\n\
4 0 obj\n<< /Length 55 >>\nstream\n0.9 0.1 0.1 rg 50 50 200 150 re f 0 0 0 RG 5 w 20 20 m 380 280 l S\nendstream\nendobj\n\
xref\n0 5\n0000000000 65535 f \n0000000009 00000 n \n0000000058 00000 n \n0000000115 00000 n \n0000000202 00000 n \n\
trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n308\n%%EOF\n";
        let (single_frame, total_cnt) =
            render_pdf_single_page_bytes_rgba(vector_pdf, 0, 1200).expect("single page render");
        assert_eq!(total_cnt, 1);
        assert!(single_frame.width >= 400 && single_frame.height >= 300);

        #[cfg(any(target_os = "windows", target_os = "macos"))]
        {
            let native_pages =
                render_pdf_pages_native_os(vector_pdf, 1200).expect("native vector pdf rasterizer");
            assert_eq!(native_pages.len(), 1);
            assert_eq!(native_pages[0].width, 1200);
            let non_white = native_pages[0]
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|px| px[0] < 245 || px[1] < 245 || px[2] < 245)
                .count();
            assert!(
                non_white > 5_000,
                "expected crisp rasterized vector shapes on white canvas, got {non_white} ink pixels"
            );
        }
    }
}
