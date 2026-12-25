use crate::commands::capture::normalize_local_image_path;
use crate::media_stream_server::build_safe_media_http_client;
use crate::state::{validate_export_target_path, AppState};
use base64::{engine::general_purpose::STANDARD as BASE64_STD, Engine as _};
use pinshot_core::doc_scanner::{
    apply_doc_scan_filter_rgba, apply_signature_and_watermark_rgba, build_docx_from_pages,
    build_docx_from_pages_rich, build_pdf_from_jpegs, build_pptx_from_jpegs,
    build_pptx_from_pages, build_xlsx_from_table, clean_and_format_ocr_text,
    compose_id_card_a4_rgba, compress_and_watermark_pdf_bytes, decrypt_pdf_14_bytes,
    detect_document_quad_rgba, encode_rgba_to_jpeg, encrypt_existing_pdf_bytes,
    extract_structured_fields, inspect_pdf_security, md5_hex_bytes, merge_pdfs_bytes,
    perspective_warp_rgba, reconstruct_paragraphs, reconstruct_table_from_boxes, sha1_hex_bytes,
    split_pdf_by_range_bytes, table_to_csv_bytes, table_to_markdown, DocOcrLineBox, DocPoint,
    DocQuad, DocRecognizedTable, DocScanFilter, DocStructuredField, IdCardLayoutKind,
    PdfSecuritySummary, PptxLayoutMode, MAX_DOC_EXPORT_PAGES,
};
use pinshot_core::media_sources::{
    build_aliyun_complete_upload_payload, build_aliyun_create_upload_payload,
    build_aliyun_download_url_payload, build_aliyun_list_payload, build_baidu_chunk_upload_url,
    build_baidu_create_form, build_baidu_filemetas_url, build_baidu_list_url,
    build_baidu_precreate_form, classify_doc_cloud_category, normalize_cloud_dir_path,
    parse_aliyun_create_upload_json, parse_aliyun_download_url_json, parse_aliyun_drive_info_json,
    parse_aliyun_file_list_json, parse_baidu_dlink_json, parse_baidu_file_list_json,
    parse_baidu_precreate_upload_id_json, parse_webdav_propfind_xml,
    percent_encode_query_component, DocCloudEntry, MediaSourceConfig, MediaSourceKind,
    ALIYUN_OPENAPI_BASE, BAIDU_XPAN_BASE,
};
use pinshot_core::{clean_cjk_ocr_spaces, lowercase_extension, ImageExportFormat, APP_VERSION};
use pinshot_platform::doc_reader::{extract_pdf_page_jpegs_or_render, extract_pdf_text_pages};
use pinshot_platform::{
    copy_rgba_to_clipboard, decode_image_bytes_pure_rust, decode_image_file,
    decode_photo_file_universal, encode_rgba_image, keyring_get_secret, recognize_rgba_unified,
    RgbaFrame, MAX_PHOTO_DECODE_DIMENSION,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;
use tauri::State;

const MAX_PDF_INPUT_BYTES: u64 = 128 * 1024 * 1024;
const MAX_CLOUD_FILE_BYTES: usize = 100 * 1024 * 1024;
const MAX_CLOUD_JSON_BYTES: usize = 12 * 1024 * 1024;
const BAIDU_CHUNK_SIZE_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocOcrTableExtractResponse {
    pub raw_text: String,
    pub formatted_text: String,
    pub table: Option<DocRecognizedTable>,
    pub extracted_fields: Vec<DocStructuredField>,
    pub markdown: String,
    pub csv: String,
    pub page_boxes: Vec<Vec<DocOcrLineBox>>,
    pub char_count: usize,
}

fn decode_doc_source_frame(raw_path: &str) -> Result<RgbaFrame, String> {
    let normalized = normalize_local_image_path(raw_path);
    if normalized.is_empty() {
        return Err("请先选择有效的图片文件".to_string());
    }
    let pb = PathBuf::from(&normalized);
    if !pb.is_file() {
        return Err(format!("目标图片文件不存在或无法访问：{}", pb.display()));
    }
    decode_photo_file_universal(&pb, MAX_PHOTO_DECODE_DIMENSION)
        .map(|decoded| decoded.frame)
        .or_else(|_| decode_image_file(&pb))
        .map_err(|e| format!("无法解码图片文件：{e}"))
}

fn read_pdf_file_capped(raw_path: &str) -> Result<(PathBuf, Vec<u8>), String> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err("请先选择有效的 PDF 文件".to_string());
    }
    let pb = PathBuf::from(trimmed);
    let meta = fs::metadata(&pb).map_err(|_| format!("PDF 文件不存在或无法访问：{}", pb.display()))?;
    if !meta.is_file() {
        return Err(format!("目标路径不是有效的 PDF 文件：{}", pb.display()));
    }
    if meta.len() == 0 {
        return Err("所选 PDF 文件为空".to_string());
    }
    if meta.len() > MAX_PDF_INPUT_BYTES {
        return Err("单个 PDF 文件体积超过 128 MB 安全上限".to_string());
    }
    let bytes = fs::read(&pb).map_err(|e| format!("读取 PDF 文件失败: {e}"))?;
    Ok((pb, bytes))
}

fn validate_standalone_export_path(raw_path: &str, allowed_exts: &[&str]) -> Result<PathBuf, String> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err("导出文件路径不能为空或包含非法字符".to_string());
    }
    if trimmed.starts_with("\\\\") || trimmed.starts_with("//") {
        return Err("出于安全考虑，不允许直接写入网络共享路径".to_string());
    }
    let path = PathBuf::from(trimmed);
    for comp in path.components() {
        if matches!(comp, Component::ParentDir) {
            return Err("导出路径不允许包含上级目录跳转".to_string());
        }
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    if !allowed_exts.iter().any(|allowed| *allowed == ext) {
        return Err(format!(
            "不支持的导出文件扩展名 `.{ext}`，允许类型：{}",
            allowed_exts.join(", ")
        ));
    }
    let norm_lower = trimmed.replace('\\', "/").to_ascii_lowercase();
    for forbidden in [
        "/.ssh/",
        "/start menu/programs/startup/",
        "/launchagents/",
        "/launchdaemons/",
        "/.bashrc",
        "/.zshrc",
        "/.profile",
        "/authorized_keys",
    ] {
        if norm_lower.contains(forbidden) {
            return Err("出于安全考虑，禁止写入系统启动项或敏感配置目录".to_string());
        }
    }
    Ok(path)
}

fn validate_export_directory_path(raw_dir: &str) -> Result<PathBuf, String> {
    let trimmed = raw_dir.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err("导出文件夹路径不能为空或包含非法字符".to_string());
    }
    if trimmed.starts_with("\\\\") || trimmed.starts_with("//") {
        return Err("出于安全考虑，不允许直接写入网络共享路径".to_string());
    }
    let path = PathBuf::from(trimmed);
    for comp in path.components() {
        if matches!(comp, Component::ParentDir) {
            return Err("导出目录不允许包含上级目录跳转".to_string());
        }
    }
    let norm_lower = trimmed.replace('\\', "/").to_ascii_lowercase();
    for forbidden in [
        "/.ssh/",
        "/start menu/programs/startup/",
        "/launchagents/",
        "/launchdaemons/",
    ] {
        if norm_lower.contains(forbidden) {
            return Err("出于安全考虑，禁止写入系统敏感目录".to_string());
        }
    }
    Ok(path)
}

fn write_export_bytes(path: &Path, bytes: &[u8]) -> Result<String, String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() && !parent.exists() {
            fs::create_dir_all(parent).map_err(|e| format!("创建导出目录失败: {e}"))?;
        }
    }
    fs::write(path, bytes).map_err(|e| format!("保存导出文件失败: {e}"))?;
    Ok(path.to_string_lossy().into_owned())
}

fn insert_frame_and_prewarm(
    state: &AppState,
    frame: RgbaFrame,
    prefix: &str,
) -> Result<(String, u32, u32), String> {
    let w = frame.width;
    let h = frame.height;
    let (frame_id, entry) = state
        .frames
        .lock()
        .map_err(|_| "frame store lock poisoned".to_string())?
        .insert_and_get_entry(frame, prefix);

    tauri::async_runtime::spawn_blocking(move || {
        let _ = entry.encoded_png();
    });
    Ok((frame_id, w, h))
}

fn ocr_frame_to_line_boxes(
    app_data_dir: &Path,
    frame: &RgbaFrame,
    fid: &str,
    ocr_opts: &pinshot_core::OcrRecognizeOptions,
) -> (String, Vec<DocOcrLineBox>) {
    let Ok(ocr) = recognize_rgba_unified(Some(app_data_dir), frame, fid, ocr_opts) else {
        return (String::new(), Vec::new());
    };
    let w = frame.width.max(1) as f32;
    let h = frame.height.max(1) as f32;
    let mut boxes = Vec::with_capacity(ocr.blocks.len());
    for blk in &ocr.blocks {
        let cleaned = clean_cjk_ocr_spaces(blk.text.trim());
        if cleaned.is_empty() {
            continue;
        }
        let left = (blk.bounds.x as f32 / w).clamp(0.0, 1.0);
        let top = (blk.bounds.y as f32 / h).clamp(0.0, 1.0);
        let right = ((blk.bounds.x as f32 + blk.bounds.width as f32) / w).clamp(left + 0.01, 1.0);
        let bottom = ((blk.bounds.y as f32 + blk.bounds.height as f32) / h).clamp(top + 0.01, 1.0);
        boxes.push(DocOcrLineBox {
            text: cleaned,
            left,
            top,
            right,
            bottom,
        });
    }
    let raw = clean_cjk_ocr_spaces(ocr.full_text.trim());
    (raw, boxes)
}

fn synthetic_line_boxes_from_text(text: &str) -> Vec<DocOcrLineBox> {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .take(40)
        .collect();
    let count = lines.len().max(1);
    let step = (0.84f32 / count as f32).clamp(0.024, 0.065);
    lines
        .into_iter()
        .enumerate()
        .map(|(i, line)| {
            let top = (0.06 + i as f32 * step).min(0.92);
            let bottom = (top + step * 0.78).min(0.98);
            DocOcrLineBox {
                text: line.to_string(),
                left: 0.06,
                top,
                right: 0.94,
                bottom,
            }
        })
        .collect()
}

fn merge_or_pick_best_table(best: &mut Option<DocRecognizedTable>, incoming: DocRecognizedTable) {
    match best {
        Some(existing) if existing.column_count == incoming.column_count => {
            let skip_hdr = existing
                .rows
                .first()
                .is_some_and(|h| incoming.rows.first() == Some(h));
            existing
                .rows
                .extend(incoming.rows.into_iter().skip(usize::from(skip_hdr)));
        }
        Some(existing) => {
            if incoming.rows.len() * incoming.column_count
                > existing.rows.len() * existing.column_count
            {
                *existing = incoming;
            }
        }
        None => {
            *best = Some(incoming);
        }
    }
}

fn encode_form_urlencoded(pairs: &[(String, String)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| {
            format!(
                "{}={}",
                percent_encode_query_component(k),
                percent_encode_query_component(v)
            )
        })
        .collect::<Vec<_>>()
        .join("&")
}

fn fallback_table_from_plain_text(text: &str) -> DocRecognizedTable {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut max_cols = 1usize;
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let cells: Vec<String> = if line.contains('\t') {
            line.split('\t').map(|s| s.trim().to_string()).collect()
        } else if line.contains('|') {
            line.trim_matches('|')
                .split('|')
                .map(|s| s.trim().to_string())
                .collect()
        } else if line.contains("  ") {
            line.split("  ")
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect()
        } else {
            vec![line.to_string()]
        };
        if !cells.is_empty() {
            max_cols = max_cols.max(cells.len());
            rows.push(cells);
        }
    }
    if rows.is_empty() {
        rows.push(vec!["未识别到表格数据".to_string()]);
    }
    DocRecognizedTable {
        rows,
        column_count: max_cols,
    }
}

// =============================================================================
// Existing 8 Commands (Backwards-Compatible & Enhanced)
// =============================================================================

#[tauri::command]
pub async fn doc_auto_detect_quad(file_path: String) -> Result<DocQuad, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let frame = decode_doc_source_frame(&file_path)?;
        Ok::<DocQuad, String>(detect_document_quad_rgba(
            &frame.rgba,
            frame.width,
            frame.height,
        ))
    })
    .await
    .map_err(|e| format!("文档边缘检测线程异常: {e}"))?
}

#[tauri::command]
pub async fn doc_scan_enhance_file(
    state: State<'_, AppState>,
    file_path: String,
    quad: DocQuad,
    filter: DocScanFilter,
    signature_strokes: Option<Vec<Vec<DocPoint>>>,
    watermark_text: Option<String>,
) -> Result<serde_json::Value, String> {
    let frame = tauri::async_runtime::spawn_blocking(move || {
        let src = decode_doc_source_frame(&file_path)?;
        let (mut warped, out_w, out_h) =
            perspective_warp_rgba(&src.rgba, src.width, src.height, &quad)?;
        apply_doc_scan_filter_rgba(&mut warped, out_w, out_h, filter);
        let strokes = signature_strokes.unwrap_or_default();
        let wm = watermark_text.unwrap_or_default();
        if !strokes.is_empty() || !wm.trim().is_empty() {
            apply_signature_and_watermark_rgba(&mut warped, out_w, out_h, &strokes, &wm);
        }
        RgbaFrame::new(out_w, out_h, warped).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("文档扫描增强线程异常: {e}"))??;

    let (frame_id, width, height) = insert_frame_and_prewarm(&state, frame, "docscan")?;
    Ok(serde_json::json!({
        "frameId": frame_id,
        "width": width,
        "height": height,
    }))
}

#[tauri::command]
pub async fn doc_compose_id_card_a4(
    state: State<'_, AppState>,
    front_path: String,
    back_path: Option<String>,
    layout_kind: IdCardLayoutKind,
    watermark_text: String,
) -> Result<serde_json::Value, String> {
    let frame = tauri::async_runtime::spawn_blocking(move || {
        let front = decode_doc_source_frame(&front_path)?;
        let back = match back_path {
            Some(ref p) if !p.trim().is_empty() => Some(decode_doc_source_frame(p)?),
            _ => None,
        };
        let back_ref = back
            .as_ref()
            .map(|b| (b.rgba.as_slice(), b.width, b.height));
        let (sheet, out_w, out_h) = compose_id_card_a4_rgba(
            (&front.rgba, front.width, front.height),
            back_ref,
            layout_kind,
            &watermark_text,
        )?;
        RgbaFrame::new(out_w, out_h, sheet).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("证件 A4 拼版线程异常: {e}"))??;

    let (frame_id, width, height) = insert_frame_and_prewarm(&state, frame, "docid")?;
    Ok(serde_json::json!({
        "frameId": frame_id,
        "width": width,
        "height": height,
    }))
}

#[tauri::command]
pub async fn doc_export_pptx(
    image_paths: Vec<String>,
    title: String,
    target_path: String,
) -> Result<String, String> {
    if image_paths.is_empty() {
        return Err("请至少选择 1 张图片以导出 PPT 演示文稿".to_string());
    }
    if image_paths.len() > MAX_DOC_EXPORT_PAGES {
        return Err(format!("单次最多支持导出 {MAX_DOC_EXPORT_PAGES} 页 PPT"));
    }
    let safe_target = validate_standalone_export_path(&target_path, &["pptx"])?;

    tauri::async_runtime::spawn_blocking(move || {
        let mut encoded: Vec<(Vec<u8>, u32, u32)> = Vec::with_capacity(image_paths.len());
        for path in &image_paths {
            let frame = decode_doc_source_frame(path)?;
            let jpg = encode_rgba_to_jpeg(&frame.rgba, frame.width, frame.height, 88)?;
            encoded.push((jpg, frame.width, frame.height));
        }
        let refs: Vec<(&[u8], u32, u32)> = encoded
            .iter()
            .map(|(bytes, w, h)| (bytes.as_slice(), *w, *h))
            .collect();
        let pptx_bytes = build_pptx_from_jpegs(&title, &refs)?;
        write_export_bytes(&safe_target, &pptx_bytes)
    })
    .await
    .map_err(|e| format!("导出 PPT 线程异常: {e}"))?
}

#[tauri::command]
pub async fn doc_export_docx(
    state: State<'_, AppState>,
    image_paths: Vec<String>,
    title: String,
    run_ocr: bool,
    target_path: String,
) -> Result<String, String> {
    if image_paths.is_empty() {
        return Err("请至少选择 1 张图片以导出 Word 文档".to_string());
    }
    if image_paths.len() > MAX_DOC_EXPORT_PAGES {
        return Err(format!("单次最多支持导出 {MAX_DOC_EXPORT_PAGES} 页文档"));
    }
    let app_data_dir = state.app_data_dir.clone();
    let ocr_opts = state.default_ocr_options();
    let safe_target = validate_export_target_path(&target_path, &["docx"], &app_data_dir)?;

    tauri::async_runtime::spawn_blocking(move || {
        let mut paragraphs: Vec<String> = Vec::new();
        let mut encoded: Vec<(Vec<u8>, u32, u32)> = Vec::with_capacity(image_paths.len());

        for (idx, path) in image_paths.iter().enumerate() {
            let frame = decode_doc_source_frame(path)?;
            if run_ocr {
                let fid = format!("doc_ocr_{}", idx + 1);
                if let Ok(ocr) = recognize_rgba_unified(Some(&app_data_dir), &frame, &fid, &ocr_opts)
                {
                    let trimmed = ocr.full_text.trim();
                    if !trimmed.is_empty() {
                        if image_paths.len() > 1 {
                            paragraphs.push(format!("--- 第 {} 页 ---", idx + 1));
                        }
                        for line in trimmed.lines() {
                            let clean = line.trim();
                            if !clean.is_empty() {
                                paragraphs.push(clean.to_string());
                            }
                        }
                    }
                }
            }
            let jpg = encode_rgba_to_jpeg(&frame.rgba, frame.width, frame.height, 86)?;
            encoded.push((jpg, frame.width, frame.height));
        }

        let refs: Vec<(&[u8], u32, u32)> = encoded
            .iter()
            .map(|(bytes, w, h)| (bytes.as_slice(), *w, *h))
            .collect();
        let docx_bytes = build_docx_from_pages(&title, &paragraphs, &refs)?;
        write_export_bytes(&safe_target, &docx_bytes)
    })
    .await
    .map_err(|e| format!("导出 Word 线程异常: {e}"))?
}

#[tauri::command]
pub async fn doc_export_encrypted_pdf(
    image_paths: Vec<String>,
    password: String,
    target_path: String,
) -> Result<String, String> {
    if image_paths.is_empty() {
        return Err("请至少选择 1 张图片以导出 PDF 文档".to_string());
    }
    if image_paths.len() > MAX_DOC_EXPORT_PAGES {
        return Err(format!("单次最多支持导出 {MAX_DOC_EXPORT_PAGES} 页 PDF"));
    }
    let safe_target = validate_standalone_export_path(&target_path, &["pdf"])?;

    tauri::async_runtime::spawn_blocking(move || {
        let mut encoded: Vec<(Vec<u8>, u32, u32)> = Vec::with_capacity(image_paths.len());
        for path in &image_paths {
            let frame = decode_doc_source_frame(path)?;
            let jpg = encode_rgba_to_jpeg(&frame.rgba, frame.width, frame.height, 88)?;
            encoded.push((jpg, frame.width, frame.height));
        }
        let refs: Vec<(&[u8], u32, u32)> = encoded
            .iter()
            .map(|(bytes, w, h)| (bytes.as_slice(), *w, *h))
            .collect();
        let pwd_opt = if password.trim().is_empty() {
            None
        } else {
            Some(password.trim())
        };
        let pdf_bytes = build_pdf_from_jpegs(&refs, pwd_opt)?;
        write_export_bytes(&safe_target, &pdf_bytes)
    })
    .await
    .map_err(|e| format!("导出 PDF 线程异常: {e}"))?
}

#[tauri::command]
pub async fn doc_save_frame_to_file(
    state: State<'_, AppState>,
    frame_id: String,
    format: String,
    password: String,
    target_path: String,
) -> Result<String, String> {
    let fid = frame_id.trim().to_string();
    let frame = state
        .load_frame_or_history(&fid)
        .ok_or_else(|| "未找到对应的文档图像帧，请重新生成预览".to_string())?;
    let app_data_dir = state.app_data_dir.clone();
    let fmt_lower = format.trim().to_ascii_lowercase();

    let allowed_exts: &[&str] = match fmt_lower.as_str() {
        "png" => &["png"],
        "jpg" | "jpeg" => &["jpg", "jpeg"],
        "pdf" => &["pdf"],
        "pptx" => &["pptx"],
        "docx" => &["docx"],
        _ => return Err(format!("不支持的导出格式：{format}")),
    };
    let safe_target = validate_export_target_path(&target_path, allowed_exts, &app_data_dir)?;

    tauri::async_runtime::spawn_blocking(move || {
        let stem = safe_target
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("扫描文档")
            .to_string();

        let bytes = match fmt_lower.as_str() {
            "png" => encode_rgba_image(&frame, ImageExportFormat::Png, 95)
                .map_err(|e| format!("编码 PNG 失败: {e}"))?,
            "jpg" | "jpeg" => encode_rgba_image(&frame, ImageExportFormat::Jpeg, 92)
                .map_err(|e| format!("编码 JPG 失败: {e}"))?,
            "pdf" => {
                let jpg = encode_rgba_to_jpeg(&frame.rgba, frame.width, frame.height, 90)?;
                let pwd_opt = if password.trim().is_empty() {
                    None
                } else {
                    Some(password.trim())
                };
                build_pdf_from_jpegs(&[(&jpg, frame.width, frame.height)], pwd_opt)?
            }
            "pptx" => {
                let jpg = encode_rgba_to_jpeg(&frame.rgba, frame.width, frame.height, 90)?;
                build_pptx_from_jpegs(&stem, &[(&jpg, frame.width, frame.height)])?
            }
            "docx" => {
                let jpg = encode_rgba_to_jpeg(&frame.rgba, frame.width, frame.height, 90)?;
                build_docx_from_pages(&stem, &[], &[(&jpg, frame.width, frame.height)])?
            }
            _ => return Err(format!("不支持的导出格式：{fmt_lower}")),
        };

        write_export_bytes(&safe_target, &bytes)
    })
    .await
    .map_err(|e| format!("保存文档文件线程异常: {e}"))?
}

#[tauri::command]
pub async fn doc_copy_frame_to_clipboard(
    state: State<'_, AppState>,
    frame_id: String,
) -> Result<(), String> {
    let fid = frame_id.trim().to_string();
    let frame = state
        .load_frame_or_history(&fid)
        .ok_or_else(|| "未找到对应的文档图像帧，请重新生成预览".to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        copy_rgba_to_clipboard(&frame).map_err(|e| format!("复制到剪贴板失败: {e}"))
    })
    .await
    .map_err(|e| format!("复制剪贴板线程异常: {e}"))?
}

// =============================================================================
// New Commands 1-4: OCR Table Extraction, XLSX, Rich Editable PPTX & DOCX
// =============================================================================

#[tauri::command]
pub async fn doc_ocr_table_extract(
    state: State<'_, AppState>,
    image_paths: Vec<String>,
) -> Result<DocOcrTableExtractResponse, String> {
    if image_paths.is_empty() {
        return Err("请至少选择 1 张图片进行识字与表格提取".to_string());
    }
    if image_paths.len() > MAX_DOC_EXPORT_PAGES {
        return Err(format!("单次最多支持批量识别 {MAX_DOC_EXPORT_PAGES} 页"));
    }
    let app_data_dir = state.app_data_dir.clone();
    let ocr_opts = state.default_ocr_options();

    tauri::async_runtime::spawn_blocking(move || {
        let mut raw_pages: Vec<String> = Vec::new();
        let mut formatted_pages: Vec<String> = Vec::new();
        let mut page_boxes: Vec<Vec<DocOcrLineBox>> = Vec::with_capacity(image_paths.len());
        let mut best_table: Option<DocRecognizedTable> = None;

        for (idx, path) in image_paths.iter().enumerate() {
            let frame = decode_doc_source_frame(path)?;
            let fid = format!("doc_tbl_{}", idx + 1);
            let (raw, boxes) = ocr_frame_to_line_boxes(&app_data_dir, &frame, &fid, &ocr_opts);
            let para = if boxes.is_empty() {
                raw.clone()
            } else {
                reconstruct_paragraphs(&boxes)
            };
            let cleaned = clean_and_format_ocr_text(&para);
            if !raw.is_empty() {
                raw_pages.push(raw);
            }
            if !cleaned.is_empty() {
                if image_paths.len() > 1 {
                    formatted_pages.push(format!("## 第 {} 页\n{cleaned}", idx + 1));
                } else {
                    formatted_pages.push(cleaned);
                }
            }
            if let Some(tbl) = reconstruct_table_from_boxes(&boxes) {
                merge_or_pick_best_table(&mut best_table, tbl);
            }
            page_boxes.push(boxes);
        }

        let raw_text = raw_pages.join("\n\n");
        let formatted_text = formatted_pages.join("\n\n");
        let extracted_fields = extract_structured_fields(if formatted_text.is_empty() {
            &raw_text
        } else {
            &formatted_text
        });
        let markdown = best_table
            .as_ref()
            .map(table_to_markdown)
            .unwrap_or_default();
        let csv = best_table
            .as_ref()
            .map(|t| {
                let bytes = table_to_csv_bytes(t);
                String::from_utf8_lossy(bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes))
                    .into_owned()
            })
            .unwrap_or_default();
        let char_count = formatted_text.chars().filter(|c| !c.is_whitespace()).count();

        Ok::<DocOcrTableExtractResponse, String>(DocOcrTableExtractResponse {
            raw_text,
            formatted_text,
            table: best_table,
            extracted_fields,
            markdown,
            csv,
            page_boxes,
            char_count,
        })
    })
    .await
    .map_err(|e| format!("文档识字与表格提取线程异常: {e}"))?
}

#[tauri::command]
pub async fn doc_export_xlsx(
    sheet_name: String,
    table: DocRecognizedTable,
    target_path: String,
) -> Result<String, String> {
    if table.rows.is_empty() {
        return Err("表格内容为空，请先识别表格或填入至少一行数据".to_string());
    }
    let safe_target = validate_standalone_export_path(&target_path, &["xlsx"])?;
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = build_xlsx_from_table(&sheet_name, &table)?;
        write_export_bytes(&safe_target, &bytes)
    })
    .await
    .map_err(|e| format!("导出 Excel 表格线程异常: {e}"))?
}

#[tauri::command]
pub async fn doc_export_pptx_rich(
    state: State<'_, AppState>,
    image_paths: Vec<String>,
    title: String,
    mode: String,
    run_ocr: bool,
    target_path: String,
) -> Result<String, String> {
    if image_paths.is_empty() {
        return Err("请至少选择 1 张图片以导出可编辑 PPT".to_string());
    }
    if image_paths.len() > MAX_DOC_EXPORT_PAGES {
        return Err(format!("单次最多支持导出 {MAX_DOC_EXPORT_PAGES} 页 PPT"));
    }
    let app_data_dir = state.app_data_dir.clone();
    let ocr_opts = state.default_ocr_options();
    let safe_target = validate_export_target_path(&target_path, &["pptx"], &app_data_dir)?;
    let layout_mode = PptxLayoutMode::from_str_lossy(&mode);

    tauri::async_runtime::spawn_blocking(move || {
        let mut encoded: Vec<(Vec<u8>, u32, u32)> = Vec::with_capacity(image_paths.len());
        let mut page_boxes: Vec<Vec<DocOcrLineBox>> = Vec::with_capacity(image_paths.len());

        for (idx, path) in image_paths.iter().enumerate() {
            let frame = decode_doc_source_frame(path)?;
            if run_ocr && layout_mode != PptxLayoutMode::ImageOnly {
                let fid = format!("doc_pptx_{}", idx + 1);
                let (_, boxes) = ocr_frame_to_line_boxes(&app_data_dir, &frame, &fid, &ocr_opts);
                page_boxes.push(boxes);
            } else {
                page_boxes.push(Vec::new());
            }
            let jpg = encode_rgba_to_jpeg(&frame.rgba, frame.width, frame.height, 88)?;
            encoded.push((jpg, frame.width, frame.height));
        }

        let refs: Vec<(&[u8], u32, u32)> = encoded
            .iter()
            .map(|(b, w, h)| (b.as_slice(), *w, *h))
            .collect();
        let pptx_bytes = build_pptx_from_pages(&title, &refs, &page_boxes, layout_mode)?;
        write_export_bytes(&safe_target, &pptx_bytes)
    })
    .await
    .map_err(|e| format!("导出可编辑 PPT 线程异常: {e}"))?
}

#[tauri::command]
pub async fn doc_export_docx_rich(
    state: State<'_, AppState>,
    image_paths: Vec<String>,
    title: String,
    run_ocr: bool,
    include_images: bool,
    target_path: String,
) -> Result<String, String> {
    if image_paths.is_empty() {
        return Err("请至少选择 1 张图片以导出可编辑 Word 文档".to_string());
    }
    if image_paths.len() > MAX_DOC_EXPORT_PAGES {
        return Err(format!("单次最多支持导出 {MAX_DOC_EXPORT_PAGES} 页文档"));
    }
    let app_data_dir = state.app_data_dir.clone();
    let ocr_opts = state.default_ocr_options();
    let safe_target = validate_export_target_path(&target_path, &["docx"], &app_data_dir)?;

    tauri::async_runtime::spawn_blocking(move || {
        let mut paragraphs: Vec<String> = Vec::new();
        let mut tables: Vec<DocRecognizedTable> = Vec::new();
        let mut encoded: Vec<(Vec<u8>, u32, u32)> = Vec::with_capacity(image_paths.len());

        for (idx, path) in image_paths.iter().enumerate() {
            let frame = decode_doc_source_frame(path)?;
            if run_ocr {
                let fid = format!("doc_docx_rich_{}", idx + 1);
                let (raw, boxes) = ocr_frame_to_line_boxes(&app_data_dir, &frame, &fid, &ocr_opts);
                let para_block = if boxes.is_empty() {
                    raw
                } else {
                    reconstruct_paragraphs(&boxes)
                };
                let cleaned = clean_and_format_ocr_text(&para_block);
                if !cleaned.is_empty() {
                    if image_paths.len() > 1 {
                        paragraphs.push(format!("## 第 {} 页", idx + 1));
                    }
                    for line in cleaned.lines() {
                        let t = line.trim();
                        if !t.is_empty() {
                            paragraphs.push(t.to_string());
                        }
                    }
                }
                if let Some(tbl) = reconstruct_table_from_boxes(&boxes) {
                    tables.push(tbl);
                }
            }
            if include_images {
                let jpg = encode_rgba_to_jpeg(&frame.rgba, frame.width, frame.height, 86)?;
                encoded.push((jpg, frame.width, frame.height));
            }
        }

        if paragraphs.is_empty() && tables.is_empty() && encoded.is_empty() {
            paragraphs.push("（未在所选图片中识别到文字内容）".to_string());
        }

        let refs: Vec<(&[u8], u32, u32)> = encoded
            .iter()
            .map(|(b, w, h)| (b.as_slice(), *w, *h))
            .collect();
        let docx_bytes =
            build_docx_from_pages_rich(&title, &paragraphs, &tables, &refs, include_images)?;
        write_export_bytes(&safe_target, &docx_bytes)
    })
    .await
    .map_err(|e| format!("导出可编辑 Word 线程异常: {e}"))?
}

// =============================================================================
// New Commands 5-11: Full PDF Toolkit & Multi-Format Converter
// =============================================================================

#[tauri::command]
pub async fn doc_pdf_inspect(pdf_path: String) -> Result<PdfSecuritySummary, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (_, bytes) = read_pdf_file_capped(&pdf_path)?;
        inspect_pdf_security(&bytes)
    })
    .await
    .map_err(|e| format!("检测 PDF 元信息线程异常: {e}"))?
}

#[tauri::command]
pub async fn doc_pdf_split(
    pdf_path: String,
    page_range: String,
    target_path: String,
) -> Result<String, String> {
    let safe_target = validate_standalone_export_path(&target_path, &["pdf"])?;
    tauri::async_runtime::spawn_blocking(move || {
        let (_, bytes) = read_pdf_file_capped(&pdf_path)?;
        let out_bytes = split_pdf_by_range_bytes(&bytes, &page_range)?;
        write_export_bytes(&safe_target, &out_bytes)
    })
    .await
    .map_err(|e| format!("拆分 PDF 线程异常: {e}"))?
}

#[tauri::command]
pub async fn doc_pdf_merge(
    pdf_paths: Vec<String>,
    target_path: String,
) -> Result<String, String> {
    if pdf_paths.len() < 2 {
        return Err("请至少选择 2 份 PDF 文档进行合并".to_string());
    }
    if pdf_paths.len() > 40 {
        return Err("单次最多支持合并 40 份 PDF 文档".to_string());
    }
    let safe_target = validate_standalone_export_path(&target_path, &["pdf"])?;
    tauri::async_runtime::spawn_blocking(move || {
        let mut buffers: Vec<Vec<u8>> = Vec::with_capacity(pdf_paths.len());
        let mut total_bytes = 0usize;
        for p in &pdf_paths {
            let (_, b) = read_pdf_file_capped(p)?;
            total_bytes = total_bytes.saturating_add(b.len());
            if total_bytes > 256 * 1024 * 1024 {
                return Err("待合并 PDF 总体积超过 256 MB 安全上限".to_string());
            }
            buffers.push(b);
        }
        let slices: Vec<&[u8]> = buffers.iter().map(Vec::as_slice).collect();
        let merged = merge_pdfs_bytes(&slices)?;
        write_export_bytes(&safe_target, &merged)
    })
    .await
    .map_err(|e| format!("合并 PDF 线程异常: {e}"))?
}

#[tauri::command]
pub async fn doc_pdf_compress_watermark(
    pdf_path: String,
    quality: u8,
    watermark_text: String,
    target_path: String,
) -> Result<String, String> {
    let safe_target = validate_standalone_export_path(&target_path, &["pdf"])?;
    tauri::async_runtime::spawn_blocking(move || {
        let (_, bytes) = read_pdf_file_capped(&pdf_path)?;
        let out_bytes = compress_and_watermark_pdf_bytes(&bytes, quality, &watermark_text)?;
        write_export_bytes(&safe_target, &out_bytes)
    })
    .await
    .map_err(|e| format!("PDF 压缩与水印处理线程异常: {e}"))?
}

#[tauri::command]
pub async fn doc_pdf_encrypt(
    pdf_path: String,
    password: String,
    target_path: String,
) -> Result<String, String> {
    let safe_target = validate_standalone_export_path(&target_path, &["pdf"])?;
    tauri::async_runtime::spawn_blocking(move || {
        let (_, bytes) = read_pdf_file_capped(&pdf_path)?;
        let out_bytes = encrypt_existing_pdf_bytes(&bytes, &password)?;
        write_export_bytes(&safe_target, &out_bytes)
    })
    .await
    .map_err(|e| format!("加密 PDF 线程异常: {e}"))?
}

#[tauri::command]
pub async fn doc_pdf_unlock(
    pdf_path: String,
    password: String,
    target_path: String,
) -> Result<String, String> {
    let safe_target = validate_standalone_export_path(&target_path, &["pdf"])?;
    tauri::async_runtime::spawn_blocking(move || {
        let (_, bytes) = read_pdf_file_capped(&pdf_path)?;
        let out_bytes = decrypt_pdf_14_bytes(&bytes, &password)?;
        write_export_bytes(&safe_target, &out_bytes)
    })
    .await
    .map_err(|e| format!("解锁 PDF 线程异常: {e}"))?
}

#[tauri::command]
pub async fn doc_pdf_convert(
    state: State<'_, AppState>,
    pdf_path: String,
    target_format: String,
    layout_mode: Option<String>,
    target_path: String,
) -> Result<String, String> {
    let fmt = target_format.trim().to_ascii_lowercase();
    let app_data_dir = state.app_data_dir.clone();
    let ocr_opts = state.default_ocr_options();

    match fmt.as_str() {
        "images" => {
            let safe_dir = validate_export_directory_path(&target_path)?;
            tauri::async_runtime::spawn_blocking(move || {
                let (src_pb, bytes) = read_pdf_file_capped(&pdf_path)?;
                let stem = src_pb
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("pdf_page");
                let pages = extract_pdf_page_jpegs_or_render(&bytes)
                    .map_err(|e| format!("提取 PDF 页面图像失败：{e}"))?;
                if !safe_dir.exists() {
                    fs::create_dir_all(&safe_dir).map_err(|e| format!("创建输出目录失败: {e}"))?;
                }
                for (idx, (jpg, _, _)) in pages.iter().enumerate() {
                    let fname = format!("{stem}_page_{:03}.jpg", idx + 1);
                    fs::write(safe_dir.join(fname), jpg)
                        .map_err(|e| format!("写入第 {} 页图片失败: {e}", idx + 1))?;
                }
                Ok::<String, String>(format!(
                    "{}（已导出 {} 张高清页面图片）",
                    safe_dir.display(),
                    pages.len()
                ))
            })
            .await
            .map_err(|e| format!("PDF 转图片线程异常: {e}"))?
        }
        "docx" => {
            let safe_target = validate_export_target_path(&target_path, &["docx"], &app_data_dir)?;
            let include_images = layout_mode
                .as_deref()
                .map(PptxLayoutMode::from_str_lossy)
                != Some(PptxLayoutMode::EditableTextOnly);
            tauri::async_runtime::spawn_blocking(move || {
                let (src_pb, bytes) = read_pdf_file_capped(&pdf_path)?;
                let stem = src_pb
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("PDF转换文档")
                    .to_string();
                let pages = extract_pdf_page_jpegs_or_render(&bytes)
                    .map_err(|e| format!("读取 PDF 页面失败：{e}"))?;
                let pdf_texts = extract_pdf_text_pages(&bytes);

                let mut paragraphs = Vec::new();
                let mut tables = Vec::new();
                for (idx, (jpg, _, _)) in pages.iter().enumerate() {
                    let mut page_text = String::new();
                    if let Ok(decoded) =
                        decode_image_bytes_pure_rust(jpg, Some("jpg"), MAX_PHOTO_DECODE_DIMENSION)
                    {
                        let fid = format!("pdf_docx_{}", idx + 1);
                        let (raw, boxes) =
                            ocr_frame_to_line_boxes(&app_data_dir, &decoded.frame, &fid, &ocr_opts);
                        if let Some(tbl) = reconstruct_table_from_boxes(&boxes) {
                            tables.push(tbl);
                        }
                        page_text = if boxes.is_empty() {
                            raw
                        } else {
                            reconstruct_paragraphs(&boxes)
                        };
                    }
                    if page_text.trim().is_empty() {
                        if let Some(t) = pdf_texts.get(idx) {
                            page_text = t.clone();
                        }
                    }
                    let cleaned = clean_and_format_ocr_text(&page_text);
                    if !cleaned.is_empty() {
                        if pages.len() > 1 {
                            paragraphs.push(format!("## 第 {} 页", idx + 1));
                        }
                        for line in cleaned.lines() {
                            let l = line.trim();
                            if !l.is_empty() {
                                paragraphs.push(l.to_string());
                            }
                        }
                    }
                }
                if paragraphs.is_empty() && tables.is_empty() && !include_images {
                    paragraphs.push("（该 PDF 为纯图像版式，请勾选保留页面图像或安装高精度识字包）".to_string());
                }
                let refs: Vec<(&[u8], u32, u32)> = pages
                    .iter()
                    .map(|(b, w, h)| (b.as_slice(), *w, *h))
                    .collect();
                let docx =
                    build_docx_from_pages_rich(&stem, &paragraphs, &tables, &refs, include_images)?;
                write_export_bytes(&safe_target, &docx)
            })
            .await
            .map_err(|e| format!("PDF 转 Word 线程异常: {e}"))?
        }
        "xlsx" => {
            let safe_target = validate_export_target_path(&target_path, &["xlsx"], &app_data_dir)?;
            tauri::async_runtime::spawn_blocking(move || {
                let (src_pb, bytes) = read_pdf_file_capped(&pdf_path)?;
                let stem = src_pb
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("PDF表格")
                    .to_string();
                let pages = extract_pdf_page_jpegs_or_render(&bytes)
                    .map_err(|e| format!("读取 PDF 页面失败：{e}"))?;
                let pdf_texts = extract_pdf_text_pages(&bytes);

                let mut combined_table: Option<DocRecognizedTable> = None;
                let mut fallback_text = String::new();

                for (idx, (jpg, _, _)) in pages.iter().enumerate() {
                    if let Ok(decoded) =
                        decode_image_bytes_pure_rust(jpg, Some("jpg"), MAX_PHOTO_DECODE_DIMENSION)
                    {
                        let fid = format!("pdf_xlsx_{}", idx + 1);
                        let (raw, boxes) =
                            ocr_frame_to_line_boxes(&app_data_dir, &decoded.frame, &fid, &ocr_opts);
                        if !raw.is_empty() {
                            fallback_text.push_str(&raw);
                            fallback_text.push('\n');
                        }
                        if let Some(tbl) = reconstruct_table_from_boxes(&boxes) {
                            merge_or_pick_best_table(&mut combined_table, tbl);
                        }
                    }
                    if let Some(t) = pdf_texts.get(idx) {
                        fallback_text.push_str(t);
                        fallback_text.push('\n');
                    }
                }

                let final_table =
                    combined_table.unwrap_or_else(|| fallback_table_from_plain_text(&fallback_text));
                let xlsx = build_xlsx_from_table(&stem, &final_table)?;
                write_export_bytes(&safe_target, &xlsx)
            })
            .await
            .map_err(|e| format!("PDF 转 Excel 线程异常: {e}"))?
        }
        "pptx" => {
            let safe_target = validate_export_target_path(&target_path, &["pptx"], &app_data_dir)?;
            let mode = layout_mode
                .as_deref()
                .map(PptxLayoutMode::from_str_lossy)
                .unwrap_or(PptxLayoutMode::EditableOverlay);
            tauri::async_runtime::spawn_blocking(move || {
                let (src_pb, bytes) = read_pdf_file_capped(&pdf_path)?;
                let stem = src_pb
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("PDF演示文稿")
                    .to_string();
                let pages = extract_pdf_page_jpegs_or_render(&bytes)
                    .map_err(|e| format!("读取 PDF 页面失败：{e}"))?;
                let pdf_texts = extract_pdf_text_pages(&bytes);

                let mut page_boxes: Vec<Vec<DocOcrLineBox>> = Vec::with_capacity(pages.len());
                for (idx, (jpg, _, _)) in pages.iter().enumerate() {
                    if mode == PptxLayoutMode::ImageOnly {
                        page_boxes.push(Vec::new());
                        continue;
                    }
                    let mut boxes = Vec::new();
                    if let Ok(decoded) =
                        decode_image_bytes_pure_rust(jpg, Some("jpg"), MAX_PHOTO_DECODE_DIMENSION)
                    {
                        let fid = format!("pdf_pptx_{}", idx + 1);
                        let (_, ocr_b) =
                            ocr_frame_to_line_boxes(&app_data_dir, &decoded.frame, &fid, &ocr_opts);
                        boxes = ocr_b;
                    }
                    if boxes.is_empty() {
                        if let Some(t) = pdf_texts.get(idx) {
                            boxes = synthetic_line_boxes_from_text(t);
                        }
                    }
                    page_boxes.push(boxes);
                }

                let refs: Vec<(&[u8], u32, u32)> = pages
                    .iter()
                    .map(|(b, w, h)| (b.as_slice(), *w, *h))
                    .collect();
                let pptx = build_pptx_from_pages(&stem, &refs, &page_boxes, mode)?;
                write_export_bytes(&safe_target, &pptx)
            })
            .await
            .map_err(|e| format!("PDF 转 PPT 线程异常: {e}"))?
        }
        "markdown" | "md" => {
            let safe_target =
                validate_export_target_path(&target_path, &["md", "markdown"], &app_data_dir)?;
            tauri::async_runtime::spawn_blocking(move || {
                let (src_pb, bytes) = read_pdf_file_capped(&pdf_path)?;
                let stem = src_pb
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("PDF文档")
                    .to_string();
                let pages = extract_pdf_page_jpegs_or_render(&bytes)
                    .map_err(|e| format!("读取 PDF 页面失败：{e}"))?;
                let pdf_texts = extract_pdf_text_pages(&bytes);

                let mut md = format!("# {stem}\n\n");
                for (idx, (jpg, _, _)) in pages.iter().enumerate() {
                    let mut page_text = String::new();
                    let mut page_tbl_md = String::new();
                    if let Ok(decoded) =
                        decode_image_bytes_pure_rust(jpg, Some("jpg"), MAX_PHOTO_DECODE_DIMENSION)
                    {
                        let fid = format!("pdf_md_{}", idx + 1);
                        let (raw, boxes) =
                            ocr_frame_to_line_boxes(&app_data_dir, &decoded.frame, &fid, &ocr_opts);
                        if let Some(tbl) = reconstruct_table_from_boxes(&boxes) {
                            page_tbl_md = table_to_markdown(&tbl);
                        }
                        page_text = if boxes.is_empty() {
                            raw
                        } else {
                            reconstruct_paragraphs(&boxes)
                        };
                    }
                    if page_text.trim().is_empty() {
                        if let Some(t) = pdf_texts.get(idx) {
                            page_text = t.clone();
                        }
                    }
                    let cleaned = clean_and_format_ocr_text(&page_text);
                    if pages.len() > 1 {
                        md.push_str(&format!("## 第 {} 页\n\n", idx + 1));
                    }
                    if !cleaned.is_empty() {
                        md.push_str(&cleaned);
                        md.push_str("\n\n");
                    }
                    if !page_tbl_md.is_empty() {
                        md.push_str(&page_tbl_md);
                        md.push_str("\n\n");
                    }
                }
                write_export_bytes(&safe_target, md.as_bytes())
            })
            .await
            .map_err(|e| format!("PDF 转 Markdown 线程异常: {e}"))?
        }
        _ => Err(format!("不支持的 PDF 转换目标格式：{target_format}")),
    }
}

// =============================================================================
// New Commands 12-14: Cloud Document Library (Local/SMB/WebDAV/Aliyun/Baidu/Quark)
// =============================================================================

fn shared_doc_lan_http_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| build_safe_media_http_client(45))
}

fn is_public_https_url(url: &reqwest::Url) -> bool {
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    let lower = host.to_ascii_lowercase();
    let unbracketed = lower.trim_matches(['[', ']']);
    !unbracketed.is_empty()
        && unbracketed != "localhost"
        && !unbracketed.ends_with(".localhost")
        && !unbracketed.ends_with(".local")
        && !unbracketed.ends_with(".internal")
        && unbracketed.parse::<std::net::IpAddr>().is_err()
}

fn shared_doc_openapi_client() -> Result<&'static reqwest::Client, String> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            let redirect_policy = reqwest::redirect::Policy::custom(|attempt| {
                if attempt.previous().len() >= 6 {
                    return attempt.error("网盘下载重定向次数过多");
                }
                if !is_public_https_url(attempt.url()) {
                    return attempt.error("网盘重定向目标不是安全的 HTTPS 地址");
                }
                attempt.follow()
            });
            reqwest::Client::builder()
                .connect_timeout(std::time::Duration::from_secs(20))
                .read_timeout(std::time::Duration::from_secs(90))
                .redirect(redirect_policy)
                .user_agent(format!("PinShot-Desktop/{APP_VERSION}"))
                .build()
                .map_err(|e| format!("初始化云盘安全客户端失败: {e}"))
        })
        .as_ref()
        .map_err(|e| e.clone())
}

fn load_source_and_secret(
    state: &AppState,
    source_id: &str,
) -> Result<(MediaSourceConfig, String), String> {
    let source = state
        .media_sources
        .lock()
        .map_err(|_| "media sources lock poisoned".to_string())?
        .iter()
        .find(|s| s.id == source_id)
        .cloned()
        .ok_or_else(|| "找不到指定的云盘 / NAS 连接配置".to_string())?;
    let clean: String = source
        .id
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .take(64)
        .collect();
    let key = format!("media_source_secret_v1_{clean}");
    let secret = keyring_get_secret(&key, Some(&state.app_data_dir)).unwrap_or_default();
    Ok((source, secret))
}

fn has_crlf(s: &str) -> bool {
    s.chars().any(|c| c == '\r' || c == '\n' || c == '\0')
}

fn basic_auth_header(username: &str, secret: &str) -> Option<(String, String)> {
    if (username.trim().is_empty() && secret.trim().is_empty())
        || has_crlf(username)
        || has_crlf(secret)
    {
        return None;
    }
    let creds = format!("{}:{}", username.trim(), secret);
    Some((
        "Authorization".to_string(),
        format!("Basic {}", BASE64_STD.encode(creds.as_bytes())),
    ))
}

fn extract_url_origin(url: &str) -> String {
    let trimmed = url.trim();
    if let Some(scheme_end) = trimmed.find("://") {
        let after = &trimmed[scheme_end + 3..];
        if let Some(slash) = after.find('/') {
            return trimmed[..scheme_end + 3 + slash].to_string();
        }
    }
    trimmed.trim_end_matches('/').to_string()
}

fn join_doc_webdav_url(endpoint: &str, sub_path: &str) -> String {
    let base = endpoint.trim().trim_end_matches('/');
    let clean_sub = normalize_cloud_dir_path(sub_path);
    if clean_sub == "/" {
        return format!("{base}/");
    }
    if let Ok(parsed) = reqwest::Url::parse(base) {
        let ep_path = parsed.path().trim_end_matches('/');
        if !ep_path.is_empty()
            && (clean_sub == ep_path || clean_sub.starts_with(&format!("{ep_path}/")))
        {
            let origin = extract_url_origin(base);
            let encoded_segs: Vec<String> = clean_sub
                .split('/')
                .filter(|s| !s.is_empty())
                .map(percent_encode_query_component)
                .collect();
            return format!("{origin}/{}", encoded_segs.join("/"));
        }
    }
    let encoded_segs: Vec<String> = clean_sub
        .split('/')
        .filter(|s| !s.is_empty())
        .map(percent_encode_query_component)
        .collect();
    format!("{base}/{}", encoded_segs.join("/"))
}

fn is_aliyun_openapi_source(source: &MediaSourceConfig) -> bool {
    if source.kind != MediaSourceKind::AliyunDrive {
        return false;
    }
    let ep = source.endpoint.trim().to_ascii_lowercase();
    ep.is_empty()
        || ep.contains("alipan.com")
        || ep.contains("aliyundrive.com")
        || ep.starts_with("openapi://")
}

fn is_baidu_openapi_source(source: &MediaSourceConfig) -> bool {
    if source.kind != MediaSourceKind::BaiduNetdisk {
        return false;
    }
    let ep = source.endpoint.trim().to_ascii_lowercase();
    ep.is_empty() || ep.contains("pan.baidu.com") || ep.contains("baidu.com")
}

async fn read_bounded_bytes(mut resp: reqwest::Response, max_bytes: usize) -> Result<Vec<u8>, String> {
    let mut buf = Vec::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("读取远端数据流中断: {e}"))?
    {
        if buf.len().saturating_add(chunk.len()) > max_bytes {
            return Err(format!(
                "远端文件体积超过安全上限（{} MB）",
                max_bytes / (1024 * 1024)
            ));
        }
        buf.extend_from_slice(&chunk);
    }
    Ok(buf)
}

async fn resolve_aliyun_drive_id(
    client: &reqwest::Client,
    source: &MediaSourceConfig,
    token: &str,
) -> Result<String, String> {
    let hint = source.username.trim();
    if !hint.is_empty()
        && hint.len() <= 32
        && hint.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Ok(hint.to_string());
    }
    let resp = client
        .post(format!("{ALIYUN_OPENAPI_BASE}/adrive/v1.0/user/getDriveInfo"))
        .header("Authorization", format!("Bearer {}", token.trim()))
        .json(&serde_json::json!({}))
        .send()
        .await
        .map_err(|e| format!("请求阿里云盘 getDriveInfo 失败: {e}"))?;
    let status = resp.status();
    let raw = String::from_utf8_lossy(&read_bounded_bytes(resp, 1024 * 1024).await?).into_owned();
    if !status.is_success() {
        return Err(format!("阿里云盘认证失败（HTTP {status}），请检查 Access Token"));
    }
    parse_aliyun_drive_info_json(&raw)
}

fn resolve_safe_local_doc_path(base: &Path, sub_path: &str) -> Result<PathBuf, String> {
    let canon_base = fs::canonicalize(base)
        .map_err(|_| format!("文档目录不可访问：{}", base.display()))?;
    let trimmed = sub_path.trim();
    if trimmed.is_empty() || trimmed == "/" {
        return Ok(canon_base);
    }
    let raw_p = Path::new(trimmed);
    let cand = if raw_p.is_absolute() {
        raw_p.to_path_buf()
    } else {
        let mut rel = PathBuf::new();
        for comp in raw_p.components() {
            match comp {
                Component::Normal(s) => rel.push(s),
                Component::CurDir => {}
                Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                    return Err("不允许越权访问配置根目录以外的路径".to_string());
                }
            }
        }
        canon_base.join(rel)
    };
    let canon_target = fs::canonicalize(&cand)
        .map_err(|_| format!("目标路径不存在或不可访问：{}", cand.display()))?;
    if !canon_target.starts_with(&canon_base) {
        return Err("不允许越权访问配置根目录以外的路径".to_string());
    }
    Ok(canon_target)
}

fn sanitize_cache_file_name(raw_name: &str) -> String {
    let base = Path::new(raw_name)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("cloud_doc.bin");
    let cleaned: String = base
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                c
            }
        })
        .take(120)
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    if trimmed.is_empty() {
        "cloud_doc.bin".to_string()
    } else {
        trimmed.to_string()
    }
}

#[tauri::command]
pub async fn doc_cloud_list_dir(
    state: State<'_, AppState>,
    source_id: String,
    dir_path: String,
) -> Result<Vec<DocCloudEntry>, String> {
    let (source, secret) = {
        let st_ref = state.inner();
        load_source_and_secret(st_ref, &source_id)?
    };
    let effective_dir = if dir_path.trim().is_empty() {
        if source.root_path.trim().is_empty() {
            "/".to_string()
        } else {
            source.root_path.clone()
        }
    } else {
        dir_path
    };

    if matches!(source.kind, MediaSourceKind::Emby | MediaSourceKind::Jellyfin) {
        return Err("Emby / Jellyfin 为媒体服务器，文档库浏览请选用本地、SMB、WebDAV、阿里云盘、百度网盘或夸克网盘".to_string());
    }

    // 1. Aliyun Drive OpenAPI
    if is_aliyun_openapi_source(&source) {
        if secret.trim().is_empty() || has_crlf(&secret) {
            return Err("请先在网盘配置中填写有效的阿里云盘 Access Token".to_string());
        }
        let client = shared_doc_openapi_client()?;
        let drive_id = resolve_aliyun_drive_id(client, &source, &secret).await?;
        let payload = build_aliyun_list_payload(&drive_id, &effective_dir, 100, None);
        let resp = client
            .post(format!("{ALIYUN_OPENAPI_BASE}/adrive/v1.0/openFile/list"))
            .header("Authorization", format!("Bearer {}", secret.trim()))
            .json(&payload)
            .send()
            .await
            .map_err(|e| format!("浏览阿里云盘目录失败: {e}"))?;
        let status = resp.status();
        let raw = String::from_utf8_lossy(&read_bounded_bytes(resp, MAX_CLOUD_JSON_BYTES).await?)
            .into_owned();
        if !status.is_success() {
            return Err(format!("阿里云盘目录接口返回 HTTP {status}"));
        }
        return parse_aliyun_file_list_json(&source.id, &raw);
    }

    // 2. Baidu Netdisk OpenAPI
    if is_baidu_openapi_source(&source) {
        if secret.trim().is_empty() || has_crlf(&secret) {
            return Err("请先在网盘配置中填写有效的百度网盘 Access Token".to_string());
        }
        let client = shared_doc_openapi_client()?;
        let url = build_baidu_list_url(&secret, &effective_dir, 200);
        let resp = client
            .get(&url)
            .header("User-Agent", "pan.baidu.com")
            .send()
            .await
            .map_err(|e| format!("浏览百度网盘目录失败: {e}"))?;
        let status = resp.status();
        let raw = String::from_utf8_lossy(&read_bounded_bytes(resp, MAX_CLOUD_JSON_BYTES).await?)
            .into_owned();
        if !status.is_success() {
            return Err(format!("百度网盘目录接口返回 HTTP {status}"));
        }
        return parse_baidu_file_list_json(&source.id, &raw);
    }

    // 3. Local Folder / SMB / Local Synced Cloud Folder
    let ep = source.endpoint.trim();
    if matches!(source.kind, MediaSourceKind::LocalFolder | MediaSourceKind::Smb)
        || (!ep.starts_with("http://") && !ep.starts_with("https://"))
    {
        let base = PathBuf::from(ep);
        let sid = source.id.clone();
        return tauri::async_runtime::spawn_blocking(move || {
            let target = resolve_safe_local_doc_path(&base, &effective_dir)?;
            let rd = fs::read_dir(&target).map_err(|e| format!("读取本地/共享目录失败: {e}"))?;
            let mut out = Vec::new();
            for entry in rd.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.starts_with('.') {
                    continue;
                }
                let p = entry.path();
                let is_dir = p.is_dir();
                let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
                let ext = if is_dir {
                    String::new()
                } else {
                    lowercase_extension(&name)
                };
                let category = classify_doc_cloud_category(&name, is_dir);
                let full_str = p.to_string_lossy().into_owned();
                out.push(DocCloudEntry {
                    id: full_str.clone(),
                    source_id: sid.clone(),
                    name,
                    path: full_str,
                    is_dir,
                    size_bytes,
                    modified_at: String::new(),
                    ext,
                    category,
                    download_url: String::new(),
                });
            }
            out.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.cmp(&b.name)));
            Ok::<Vec<DocCloudEntry>, String>(out)
        })
        .await
        .map_err(|e| format!("列出本地文档目录线程异常: {e}"))?;
    }

    // 4. WebDAV / AList / Quark / OneDrive HTTP Gateway
    let url = join_doc_webdav_url(ep, &effective_dir);
    let client = shared_doc_lan_http_client();
    let method = reqwest::Method::from_bytes(b"PROPFIND").map_err(|e| e.to_string())?;
    let mut req = client.request(method, &url).header("Depth", "1");
    if let Some((k, v)) = basic_auth_header(&source.username, &secret) {
        req = req.header(k, v);
    }
    let resp = req
        .send()
        .await
        .map_err(|e| format!("浏览 WebDAV 文档目录失败: {e}"))?;
    let status = resp.status();
    if !status.is_success() && status.as_u16() != 207 {
        return Err(format!("WebDAV 目录返回 HTTP {status}"));
    }
    let xml = String::from_utf8_lossy(&read_bounded_bytes(resp, MAX_CLOUD_JSON_BYTES).await?)
        .into_owned();
    let remote_entries = parse_webdav_propfind_xml(&xml, &effective_dir);
    let out = remote_entries
        .into_iter()
        .map(|re| {
            let ext = if re.is_dir {
                String::new()
            } else {
                lowercase_extension(&re.name)
            };
            let category = classify_doc_cloud_category(&re.name, re.is_dir);
            DocCloudEntry {
                id: re.path.clone(),
                source_id: source.id.clone(),
                name: re.name,
                path: re.path,
                is_dir: re.is_dir,
                size_bytes: re.size_bytes,
                modified_at: re.last_modified,
                ext,
                category,
                download_url: String::new(),
            }
        })
        .collect();
    Ok(out)
}

#[tauri::command]
pub async fn doc_cloud_download_file(
    state: State<'_, AppState>,
    source_id: String,
    remote_path: String,
    file_name: String,
) -> Result<String, String> {
    let (source, secret) = {
        let st_ref = state.inner();
        load_source_and_secret(st_ref, &source_id)?
    };
    let cache_dir = state.app_data_dir.join("doc_cloud_cache");
    let safe_name = sanitize_cache_file_name(&file_name);
    let dest_path = cache_dir.join(format!(
        "{}_{}",
        &uuid::Uuid::new_v4().simple().to_string()[..8],
        safe_name
    ));

    // 1. Aliyun Drive OpenAPI
    if is_aliyun_openapi_source(&source) {
        if secret.trim().is_empty() || has_crlf(&secret) {
            return Err("缺少有效的阿里云盘 Access Token".to_string());
        }
        let client = shared_doc_openapi_client()?;
        let drive_id = resolve_aliyun_drive_id(client, &source, &secret).await?;
        let payload = build_aliyun_download_url_payload(&drive_id, &remote_path);
        let resp = client
            .post(format!("{ALIYUN_OPENAPI_BASE}/adrive/v1.0/openFile/getDownloadUrl"))
            .header("Authorization", format!("Bearer {}", secret.trim()))
            .json(&payload)
            .send()
            .await
            .map_err(|e| format!("获取阿里云盘下载直链失败: {e}"))?;
        let status = resp.status();
        let raw = String::from_utf8_lossy(&read_bounded_bytes(resp, 1024 * 1024).await?).into_owned();
        if !status.is_success() {
            return Err(format!("阿里云盘下载直链接口返回 HTTP {status}"));
        }
        let dl_url = parse_aliyun_download_url_json(&raw)?;
        let file_resp = client
            .get(&dl_url)
            .send()
            .await
            .map_err(|e| format!("下载阿里云盘文件失败: {e}"))?;
        if !file_resp.status().is_success() {
            return Err(format!("阿里云盘文件下载返回 HTTP {}", file_resp.status()));
        }
        let bytes = read_bounded_bytes(file_resp, MAX_CLOUD_FILE_BYTES).await?;
        return tauri::async_runtime::spawn_blocking(move || write_export_bytes(&dest_path, &bytes))
            .await
            .map_err(|e| format!("写入云盘缓存文件线程异常: {e}"))?;
    }

    // 2. Baidu Netdisk OpenAPI
    if is_baidu_openapi_source(&source) {
        if secret.trim().is_empty() || has_crlf(&secret) {
            return Err("缺少有效的百度网盘 Access Token".to_string());
        }
        let client = shared_doc_openapi_client()?;
        let fs_id: u64 = if let Ok(parsed_id) = remote_path.trim().parse::<u64>() {
            parsed_id
        } else {
            let parent_dir = remote_path
                .rsplit_once('/')
                .map(|(p, _)| if p.is_empty() { "/" } else { p })
                .unwrap_or("/");
            let list_url = build_baidu_list_url(&secret, parent_dir, 200);
            let lr = client
                .get(&list_url)
                .header("User-Agent", "pan.baidu.com")
                .send()
                .await
                .map_err(|e| format!("检索百度网盘文件 ID 失败: {e}"))?;
            let raw = String::from_utf8_lossy(&read_bounded_bytes(lr, MAX_CLOUD_JSON_BYTES).await?)
                .into_owned();
            let entries = parse_baidu_file_list_json(&source.id, &raw)?;
            entries
                .into_iter()
                .find(|e| e.path == remote_path || e.name == file_name)
                .and_then(|e| e.id.parse::<u64>().ok())
                .ok_or_else(|| "未能在百度网盘目录中定位该文件 fs_id".to_string())?
        };

        let meta_url = build_baidu_filemetas_url(&secret, fs_id);
        let meta_resp = client
            .get(&meta_url)
            .header("User-Agent", "pan.baidu.com")
            .send()
            .await
            .map_err(|e| format!("获取百度网盘下载链接失败: {e}"))?;
        let raw_meta =
            String::from_utf8_lossy(&read_bounded_bytes(meta_resp, 2 * 1024 * 1024).await?)
                .into_owned();
        let dlink = parse_baidu_dlink_json(&raw_meta)?;
        let sep = if dlink.contains('?') { '&' } else { '?' };
        let signed_dl = format!(
            "{dlink}{sep}access_token={}",
            percent_encode_query_component(secret.trim())
        );
        let file_resp = client
            .get(&signed_dl)
            .header("User-Agent", "pan.baidu.com")
            .send()
            .await
            .map_err(|e| format!("下载百度网盘文件失败: {e}"))?;
        if !file_resp.status().is_success() {
            return Err(format!("百度网盘下载返回 HTTP {}", file_resp.status()));
        }
        let bytes = read_bounded_bytes(file_resp, MAX_CLOUD_FILE_BYTES).await?;
        return tauri::async_runtime::spawn_blocking(move || write_export_bytes(&dest_path, &bytes))
            .await
            .map_err(|e| format!("写入云盘缓存文件线程异常: {e}"))?;
    }

    // 3. Local Folder / SMB / Local Synced Drive
    let ep = source.endpoint.trim();
    if matches!(source.kind, MediaSourceKind::LocalFolder | MediaSourceKind::Smb)
        || (!ep.starts_with("http://") && !ep.starts_with("https://"))
    {
        let base = PathBuf::from(ep);
        return tauri::async_runtime::spawn_blocking(move || {
            let src = resolve_safe_local_doc_path(&base, &remote_path)?;
            let meta = fs::metadata(&src).map_err(|e| format!("无法访问文件: {e}"))?;
            if !meta.is_file() || meta.len() > MAX_CLOUD_FILE_BYTES as u64 {
                return Err("目标文件无效或体积超过 100 MB 限制".to_string());
            }
            let bytes = fs::read(&src).map_err(|e| format!("读取共享文件失败: {e}"))?;
            write_export_bytes(&dest_path, &bytes)
        })
        .await
        .map_err(|e| format!("复制本地文档线程异常: {e}"))?;
    }

    // 4. WebDAV / AList / Quark / OneDrive HTTP Download
    let url = join_doc_webdav_url(ep, &remote_path);
    let client = shared_doc_lan_http_client();
    let mut req = client.get(&url);
    if let Some((k, v)) = basic_auth_header(&source.username, &secret) {
        req = req.header(k, v);
    }
    let resp = req
        .send()
        .await
        .map_err(|e| format!("下载 WebDAV 文档失败: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("下载文档失败（HTTP {}）", resp.status()));
    }
    let bytes = read_bounded_bytes(resp, MAX_CLOUD_FILE_BYTES).await?;
    tauri::async_runtime::spawn_blocking(move || write_export_bytes(&dest_path, &bytes))
        .await
        .map_err(|e| format!("保存下载缓存线程异常: {e}"))?
}

#[tauri::command]
pub async fn doc_cloud_upload_file(
    state: State<'_, AppState>,
    source_id: String,
    remote_dir: String,
    local_path: String,
) -> Result<String, String> {
    let (source, secret) = {
        let st_ref = state.inner();
        load_source_and_secret(st_ref, &source_id)?
    };
    let lp = PathBuf::from(local_path.trim());
    let (file_name, file_bytes) = tauri::async_runtime::spawn_blocking(move || {
        let meta = fs::metadata(&lp)
            .map_err(|_| format!("本地待上传文件不存在：{}", lp.display()))?;
        if !meta.is_file() {
            return Err("所选上传路径不是有效文件".to_string());
        }
        if meta.len() == 0 {
            return Err("不能上传空文件".to_string());
        }
        if meta.len() > MAX_CLOUD_FILE_BYTES as u64 {
            return Err("单个上传文件体积超过 100 MB 安全上限".to_string());
        }
        let fname = lp
            .file_name()
            .and_then(|s| s.to_str())
            .map(sanitize_cache_file_name)
            .unwrap_or_else(|| "document.pdf".to_string());
        let data = fs::read(&lp).map_err(|e| format!("读取本地文件失败: {e}"))?;
        Ok::<(String, Vec<u8>), String>((fname, data))
    })
    .await
    .map_err(|e| format!("读取本地上传文件线程异常: {e}"))??;

    // 1. Aliyun Drive OpenAPI Upload
    if is_aliyun_openapi_source(&source) {
        if secret.trim().is_empty() || has_crlf(&secret) {
            return Err("缺少有效的阿里云盘 Access Token".to_string());
        }
        let client = shared_doc_openapi_client()?;
        let drive_id = resolve_aliyun_drive_id(client, &source, &secret).await?;
        let sha1 = sha1_hex_bytes(&file_bytes);
        let create_payload = build_aliyun_create_upload_payload(
            &drive_id,
            &remote_dir,
            &file_name,
            file_bytes.len() as u64,
            Some(&sha1),
        );
        let create_resp = client
            .post(format!("{ALIYUN_OPENAPI_BASE}/adrive/v1.0/openFile/create"))
            .header("Authorization", format!("Bearer {}", secret.trim()))
            .json(&create_payload)
            .send()
            .await
            .map_err(|e| format!("初始化阿里云盘上传失败: {e}"))?;
        let status = create_resp.status();
        let raw =
            String::from_utf8_lossy(&read_bounded_bytes(create_resp, 1024 * 1024).await?)
                .into_owned();
        if !status.is_success() {
            return Err(format!("阿里云盘创建上传任务返回 HTTP {status}"));
        }
        let (file_id, upload_id, upload_url, rapid_upload) =
            parse_aliyun_create_upload_json(&raw)?;
        if !rapid_upload {
            if upload_url.is_empty() {
                return Err("阿里云盘未返回有效的分片上传地址".to_string());
            }
            let put_resp = client
                .put(&upload_url)
                .body(file_bytes)
                .send()
                .await
                .map_err(|e| format!("上传文件内容到阿里云盘失败: {e}"))?;
            if !put_resp.status().is_success() {
                return Err(format!("阿里云盘分片写入失败（HTTP {}）", put_resp.status()));
            }
            let comp_payload = build_aliyun_complete_upload_payload(&drive_id, &file_id, &upload_id);
            let comp_resp = client
                .post(format!("{ALIYUN_OPENAPI_BASE}/adrive/v1.0/openFile/complete"))
                .header("Authorization", format!("Bearer {}", secret.trim()))
                .json(&comp_payload)
                .send()
                .await
                .map_err(|e| format!("提交阿里云盘上传完成状态失败: {e}"))?;
            if !comp_resp.status().is_success() {
                return Err(format!(
                    "阿里云盘确认上传完成失败（HTTP {}）",
                    comp_resp.status()
                ));
            }
        }
        return Ok(format!("已成功上传至阿里云盘：{file_name}"));
    }

    // 2. Baidu Netdisk OpenAPI 3-Step Upload (precreate -> superfile2 -> create)
    if is_baidu_openapi_source(&source) {
        if secret.trim().is_empty() || has_crlf(&secret) {
            return Err("缺少有效的百度网盘 Access Token".to_string());
        }
        let client = shared_doc_openapi_client()?;
        let norm_dir = normalize_cloud_dir_path(if remote_dir.trim().is_empty() {
            &source.root_path
        } else {
            &remote_dir
        });
        let remote_full = if norm_dir == "/" {
            format!("/{file_name}")
        } else {
            format!("{norm_dir}/{file_name}")
        };
        let block_md5s: Vec<String> = file_bytes
            .chunks(BAIDU_CHUNK_SIZE_BYTES)
            .map(md5_hex_bytes)
            .collect();

        let pre_url = format!(
            "{BAIDU_XPAN_BASE}/file?method=precreate&access_token={}",
            percent_encode_query_component(secret.trim())
        );
        let pre_form = build_baidu_precreate_form(&remote_full, file_bytes.len() as u64, &block_md5s);
        let pre_resp = client
            .post(&pre_url)
            .header("User-Agent", "pan.baidu.com")
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body(encode_form_urlencoded(&pre_form))
            .send()
            .await
            .map_err(|e| format!("百度网盘预上传失败: {e}"))?;
        let pre_raw =
            String::from_utf8_lossy(&read_bounded_bytes(pre_resp, 1024 * 1024).await?).into_owned();
        let upload_id = parse_baidu_precreate_upload_id_json(&pre_raw)?;

        for (seq, chunk) in file_bytes.chunks(BAIDU_CHUNK_SIZE_BYTES).enumerate() {
            let chunk_url =
                build_baidu_chunk_upload_url(&secret, &remote_full, &upload_id, seq);
            let part = reqwest::multipart::Part::bytes(chunk.to_vec())
                .file_name(file_name.clone());
            let form = reqwest::multipart::Form::new().part("file", part);
            let up_resp = client
                .post(&chunk_url)
                .header("User-Agent", "pan.baidu.com")
                .multipart(form)
                .send()
                .await
                .map_err(|e| format!("百度网盘分片 {} 上传失败: {e}", seq + 1))?;
            if !up_resp.status().is_success() {
                return Err(format!(
                    "百度网盘分片 {} 上传返回 HTTP {}",
                    seq + 1,
                    up_resp.status()
                ));
            }
        }

        let create_url = format!(
            "{BAIDU_XPAN_BASE}/file?method=create&access_token={}",
            percent_encode_query_component(secret.trim())
        );
        let create_form = build_baidu_create_form(
            &remote_full,
            file_bytes.len() as u64,
            &upload_id,
            &block_md5s,
        );
        let create_resp = client
            .post(&create_url)
            .header("User-Agent", "pan.baidu.com")
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body(encode_form_urlencoded(&create_form))
            .send()
            .await
            .map_err(|e| format!("提交百度网盘文件创建失败: {e}"))?;
        let create_raw =
            String::from_utf8_lossy(&read_bounded_bytes(create_resp, 1024 * 1024).await?)
                .into_owned();
        let val: serde_json::Value = serde_json::from_str(&create_raw).unwrap_or_default();
        let errno = val.get("errno").and_then(|v| v.as_i64()).unwrap_or(0);
        if errno != 0 {
            return Err(format!("百度网盘合并文件失败（errno={errno}）"));
        }
        return Ok(format!("已成功上传至百度网盘：{remote_full}"));
    }

    // 3. Local Folder / SMB / Local Synced Drive
    let ep = source.endpoint.trim();
    if matches!(source.kind, MediaSourceKind::LocalFolder | MediaSourceKind::Smb)
        || (!ep.starts_with("http://") && !ep.starts_with("https://"))
    {
        let base = PathBuf::from(ep);
        return tauri::async_runtime::spawn_blocking(move || {
            let target_dir = resolve_safe_local_doc_path(&base, &remote_dir)?;
            let dest = target_dir.join(&file_name);
            write_export_bytes(&dest, &file_bytes)?;
            Ok::<String, String>(format!("已保存至目标目录：{}", dest.display()))
        })
        .await
        .map_err(|e| format!("写入本地共享目录线程异常: {e}"))?;
    }

    // 4. WebDAV / AList / Quark / OneDrive HTTP PUT
    let norm_dir = normalize_cloud_dir_path(if remote_dir.trim().is_empty() {
        &source.root_path
    } else {
        &remote_dir
    });
    let target_sub = if norm_dir == "/" {
        format!("/{file_name}")
    } else {
        format!("{norm_dir}/{file_name}")
    };
    let put_url = join_doc_webdav_url(ep, &target_sub);
    let client = shared_doc_lan_http_client();
    let mut req = client.put(&put_url).body(file_bytes);
    if let Some((k, v)) = basic_auth_header(&source.username, &secret) {
        req = req.header(k, v);
    }
    let resp = req
        .send()
        .await
        .map_err(|e| format!("上传文档至 WebDAV 失败: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("WebDAV 上传返回 HTTP {}", resp.status()));
    }
    Ok(format!("已成功上传至网盘：{target_sub}"))
}
