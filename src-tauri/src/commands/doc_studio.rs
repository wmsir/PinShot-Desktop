use crate::commands::capture::normalize_local_image_path;
use crate::media_stream_server::build_safe_media_http_client;
use crate::state::{validate_export_target_path, AppState};
use base64::{engine::general_purpose::STANDARD as BASE64_STD, Engine as _};
use pinshot_core::doc_scanner::{
    apply_doc_scan_filter_rgba, apply_pdf_visual_edits_to_frames,
    apply_signature_and_watermark_rgba, build_contract_diff_report_bytes, build_docx_from_pages,
    build_docx_from_pages_pro, build_invoice_reimbursement_xlsx,
    build_pdf_from_jpegs, build_pptx_from_jpegs, build_pptx_from_pages, build_vcard_30,
    build_xlsx_from_table, clean_and_format_ocr_text, compose_id_card_a4_rgba,
    compress_and_watermark_pdf_bytes, compute_myers_contract_diff, convert_office_to_pdf_bytes,
    decrypt_pdf_14_bytes, decurve_book_page_rgba, detect_countable_objects_rgba,
    detect_document_quad_rgba, encode_rgba_to_jpeg,
    encrypt_existing_pdf_bytes, erase_edge_fingers_rgba, extract_business_card_fields,
    extract_docx_plain_text, extract_inline_figure_jpegs, extract_structured_fields,
    inspect_pdf_security, md5_hex_bytes, merge_pdfs_bytes, order_boxes_multi_column,
    parse_formula_text_to_item, parse_invoice_from_text, perspective_warp_rgba,
    recognize_math_chem_formulas, reconstruct_paragraphs, reconstruct_table_from_boxes,
    render_counted_objects_proof_rgba, sha1_hex_bytes, split_book_spread_rgba,
    split_pdf_by_range_bytes, table_to_csv_bytes, table_to_markdown,
    validate_and_summarize_invoices, BatchInvoiceReport, BookPageFrame, BusinessCardExtractResult,
    BusinessCardFields, ContractDiffReport, CountedObjectMarker, DocOcrLineBox, DocPoint, DocQuad,
    DocRecognizedTable, DocScanFilter, DocStructuredField, FormulaRecognitionResult,
    IdCardLayoutKind, ObjectCountPreset, ObjectCountResult, ParsedInvoiceItem, PdfSecuritySummary,
    PdfVisualPageEdit, PdfVisualPagePreview, PptxLayoutMode, RecognizedFormulaItem,
    MAX_DOC_EXPORT_PAGES,
};
use pinshot_core::media_sources::{
    build_aliyun_complete_upload_payload, build_aliyun_create_folder_payload,
    build_aliyun_create_upload_payload, build_aliyun_download_url_payload,
    build_aliyun_list_payload, build_baidu_chunk_upload_url, build_baidu_create_form,
    build_baidu_filemetas_url, build_baidu_list_url, build_baidu_precreate_form,
    build_cloud_oauth_authorize_url, build_oauth_code_exchange_params,
    build_oauth_refresh_token_params, build_onedrive_children_url, build_onedrive_download_url,
    build_onedrive_upload_url, classify_doc_cloud_category, generate_pkce_verifier_and_challenge,
    normalize_cloud_dir_path, parse_aliyun_create_upload_json, parse_aliyun_download_url_json,
    parse_aliyun_drive_info_json, parse_aliyun_file_list_json, parse_baidu_dlink_json,
    parse_baidu_file_list_json, parse_baidu_precreate_upload_id_json,
    parse_cloud_modified_epoch_sec, parse_oauth_loopback_request_line,
    parse_oauth_token_response_json, parse_onedrive_file_list_json, parse_webdav_propfind_xml,
    percent_encode_query_component, plan_doc_vault_bidirectional_sync, CloudOAuthProvider,
    CloudOAuthTokenBundle, DocCloudEntry, DocVaultManifest, DocVaultSyncFileMeta, DocVaultSyncOp,
    MediaSourceConfig, MediaSourceKind, ALIYUN_OPENAPI_BASE, BAIDU_XPAN_BASE,
    DOC_VAULT_FOLDER_NAME, DOC_VAULT_MANIFEST_NAME, DOC_VAULT_REMOTE_DIR,
};
use pinshot_core::{clean_cjk_ocr_spaces, lowercase_extension, ImageExportFormat, APP_VERSION};
use pinshot_platform::doc_reader::{extract_pdf_page_jpegs_or_render, extract_pdf_text_pages};
use pinshot_platform::{
    copy_rgba_to_clipboard, decode_image_bytes_pure_rust, decode_image_file,
    decode_photo_file_universal, encode_rgba_image, keyring_get_secret, keyring_set_secret,
    now_epoch_ms, parse_ofd_document, recognize_rgba_unified, RgbaFrame,
    MAX_PHOTO_DECODE_DIMENSION,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;
use tauri::State;
use tauri_plugin_opener::OpenerExt;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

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
    #[serde(default)]
    pub formulas: Vec<RecognizedFormulaItem>,
    #[serde(default)]
    pub two_column: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocBookPagePreview {
    pub frame_id: String,
    pub width: u32,
    pub height: u32,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocBookScanResponse {
    pub pages: Vec<DocBookPagePreview>,
    pub split_applied: bool,
    pub erased_finger_pixels: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocCloudOAuthResult {
    pub source_id: String,
    pub provider: String,
    pub authorized: bool,
    pub has_refresh_token: bool,
    pub expires_at_epoch_sec: u64,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct DocVaultSyncReport {
    pub uploaded_count: usize,
    pub downloaded_count: usize,
    pub skipped_count: usize,
    pub conflict_resolved_count: usize,
    pub local_vault_dir: String,
    pub remote_vault_dir: String,
    pub details: Vec<String>,
    pub synced_at_epoch_sec: u64,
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

fn read_binary_file_capped(raw_path: &str, label: &str) -> Result<(PathBuf, Vec<u8>), String> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err(format!("请先选择有效的{label}文件"));
    }
    let pb = PathBuf::from(trimmed);
    let meta =
        fs::metadata(&pb).map_err(|_| format!("{label}文件不存在或无法访问：{}", pb.display()))?;
    if !meta.is_file() {
        return Err(format!("目标路径不是有效的{label}文件：{}", pb.display()));
    }
    if meta.len() == 0 {
        return Err(format!("所选{label}文件为空"));
    }
    if meta.len() > MAX_PDF_INPUT_BYTES {
        return Err(format!("单个{label}文件体积超过 128 MB 安全上限"));
    }
    let bytes = fs::read(&pb).map_err(|e| format!("读取{label}文件失败: {e}"))?;
    Ok((pb, bytes))
}

fn read_pdf_file_capped(raw_path: &str) -> Result<(PathBuf, Vec<u8>), String> {
    read_binary_file_capped(raw_path, " PDF ")
}

fn validate_standalone_export_path(
    raw_path: &str,
    allowed_exts: &[&str],
) -> Result<PathBuf, String> {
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
        merged_cells: Vec::new(),
    }
}

/// Extracts readable text from PDF, OFD, DOCX, Image, or plain text file for Invoice / Contract tools.
fn extract_universal_document_text(
    app_data_dir: &Path,
    ocr_opts: &pinshot_core::OcrRecognizeOptions,
    raw_path: &str,
    tag_prefix: &str,
) -> Result<(String, String), String> {
    let (pb, bytes) = read_binary_file_capped(raw_path, "文档")?;
    let file_name = pb
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("文档")
        .to_string();
    let ext = lowercase_extension(&file_name);

    match ext.as_str() {
        "pdf" => {
            let mut texts = extract_pdf_text_pages(&bytes);
            let combined_direct = texts.join("\n").trim().to_string();
            if combined_direct.chars().count() >= 16 {
                return Ok((file_name, combined_direct));
            }
            if let Ok(pages) = extract_pdf_page_jpegs_or_render(&bytes) {
                texts.clear();
                for (idx, (jpg, _, _)) in pages.iter().take(20).enumerate() {
                    if let Ok(dec) =
                        decode_image_bytes_pure_rust(jpg, Some("jpg"), MAX_PHOTO_DECODE_DIMENSION)
                    {
                        let fid = format!("{tag_prefix}_pdf_{}", idx + 1);
                        let (raw, boxes) =
                            ocr_frame_to_line_boxes(app_data_dir, &dec.frame, &fid, ocr_opts);
                        let para = if boxes.is_empty() {
                            raw
                        } else {
                            let (ord, _) = order_boxes_multi_column(&boxes);
                            reconstruct_paragraphs(&ord)
                        };
                        if !para.trim().is_empty() {
                            texts.push(para);
                        }
                    }
                }
            }
            Ok((file_name, texts.join("\n")))
        }
        "ofd" => {
            let parsed =
                parse_ofd_document(&bytes).map_err(|e| format!("解析 OFD 文档失败: {e}"))?;
            let mut lines = Vec::new();
            for page in &parsed.pages {
                let mut runs = page.texts.clone();
                runs.sort_by(|a, b| {
                    a.y_mm
                        .total_cmp(&b.y_mm)
                        .then_with(|| a.x_mm.total_cmp(&b.x_mm))
                });
                let mut cur_y: Option<f32> = None;
                let mut cur_line = String::new();
                for r in runs {
                    let t = r.text.trim();
                    if t.is_empty() {
                        continue;
                    }
                    if let Some(py) = cur_y {
                        if (r.y_mm - py).abs() > 3.2 {
                            if !cur_line.is_empty() {
                                lines.push(std::mem::take(&mut cur_line));
                            }
                            cur_y = Some(r.y_mm);
                        } else if !cur_line.is_empty() {
                            cur_line.push(' ');
                        }
                    } else {
                        cur_y = Some(r.y_mm);
                    }
                    cur_line.push_str(t);
                }
                if !cur_line.is_empty() {
                    lines.push(cur_line);
                }
            }
            Ok((file_name, lines.join("\n")))
        }
        "docx" => {
            let txt = extract_docx_plain_text(&bytes)?;
            Ok((file_name, txt))
        }
        "txt" | "md" | "markdown" | "csv" => {
            Ok((file_name, String::from_utf8_lossy(&bytes).into_owned()))
        }
        _ => {
            let frame = decode_doc_source_frame(raw_path)?;
            let fid = format!("{tag_prefix}_img");
            let (raw, boxes) = ocr_frame_to_line_boxes(app_data_dir, &frame, &fid, ocr_opts);
            let para = if boxes.is_empty() {
                raw
            } else {
                let (ord, _) = order_boxes_multi_column(&boxes);
                reconstruct_paragraphs(&ord)
            };
            Ok((file_name, para))
        }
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
                if let Ok(ocr) =
                    recognize_rgba_unified(Some(&app_data_dir), &frame, &fid, &ocr_opts)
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
// Commands 9-12: OCR Table & Formula Extraction, XLSX, Rich PPTX & Rich DOCX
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
        let mut all_formulas: Vec<RecognizedFormulaItem> = Vec::new();
        let mut any_two_column = false;

        for (idx, path) in image_paths.iter().enumerate() {
            let frame = decode_doc_source_frame(path)?;
            let fid = format!("doc_tbl_{}", idx + 1);
            let (raw, boxes) = ocr_frame_to_line_boxes(&app_data_dir, &frame, &fid, &ocr_opts);
            let (ordered_boxes, is_2col) = order_boxes_multi_column(&boxes);
            if is_2col {
                any_two_column = true;
            }
            let formula_res = recognize_math_chem_formulas(&boxes);
            for mut f in formula_res.formulas {
                f.id = format!("formula_{}", all_formulas.len() + 1);
                all_formulas.push(f);
            }

            let para = if ordered_boxes.is_empty() {
                raw.clone()
            } else {
                reconstruct_paragraphs(&ordered_boxes)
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
            formulas: all_formulas,
            two_column: any_two_column,
        })
    })
    .await
    .map_err(|e| format!("文档识字与表格提取线程异常: {e}"))?
}

#[tauri::command]
pub async fn doc_recognize_formulas(
    state: State<'_, AppState>,
    image_paths: Vec<String>,
    manual_expression: Option<String>,
) -> Result<FormulaRecognitionResult, String> {
    if let Some(expr) = manual_expression.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let mut formulas = Vec::new();
        for (idx, line) in expr.lines().map(str::trim).filter(|l| !l.is_empty()).enumerate() {
            let fid = format!("formula_{}", idx + 1);
            if let Some(item) = parse_formula_text_to_item(line, &fid, None) {
                formulas.push(item);
            }
        }
        return Ok(FormulaRecognitionResult { formulas });
    }
    if image_paths.is_empty() {
        return Err("请至少选择 1 张含公式的图片或输入公式表达式".to_string());
    }
    let app_data_dir = state.app_data_dir.clone();
    let ocr_opts = state.default_ocr_options();
    tauri::async_runtime::spawn_blocking(move || {
        let mut all = Vec::new();
        for (idx, path) in image_paths.iter().take(MAX_DOC_EXPORT_PAGES).enumerate() {
            let frame = decode_doc_source_frame(path)?;
            let fid = format!("doc_formula_{}", idx + 1);
            let (_, boxes) = ocr_frame_to_line_boxes(&app_data_dir, &frame, &fid, &ocr_opts);
            let res = recognize_math_chem_formulas(&boxes);
            for mut f in res.formulas {
                f.id = format!("formula_{}", all.len() + 1);
                all.push(f);
            }
        }
        Ok::<FormulaRecognitionResult, String>(FormulaRecognitionResult { formulas: all })
    })
    .await
    .map_err(|e| format!("公式识别线程异常: {e}"))?
}

#[tauri::command]
pub async fn doc_book_scan_process(
    state: State<'_, AppState>,
    file_path: String,
    split_spread: bool,
    right_to_left: bool,
    decurve_spine: bool,
    erase_fingers: bool,
    filter: DocScanFilter,
) -> Result<DocBookScanResponse, String> {
    let (raw_pages, split_applied, erased_total) =
        tauri::async_runtime::spawn_blocking(move || {
            let src = decode_doc_source_frame(&file_path)?;
            let mut work_pages: Vec<(Vec<u8>, u32, u32, String)> = if split_spread {
                let [p1, p2] =
                    split_book_spread_rgba(&src.rgba, src.width, src.height, right_to_left)?;
                let (l1, l2) = if right_to_left {
                    ("第 1 页（右页）".to_string(), "第 2 页（左页）".to_string())
                } else {
                    ("第 1 页（左页）".to_string(), "第 2 页（右页）".to_string())
                };
                vec![(p1.0, p1.1, p1.2, l1), (p2.0, p2.1, p2.2, l2)]
            } else {
                vec![(
                    src.rgba,
                    src.width,
                    src.height,
                    "单页曲面展平成片".to_string(),
                )]
            };

            let mut total_erased = 0usize;
            for page in &mut work_pages {
                if erase_fingers {
                    total_erased += erase_edge_fingers_rgba(&mut page.0, page.1, page.2);
                }
                if decurve_spine {
                    let (unwarped, uw, uh) = decurve_book_page_rgba(&page.0, page.1, page.2)?;
                    page.0 = unwarped;
                    page.1 = uw;
                    page.2 = uh;
                }
                apply_doc_scan_filter_rgba(&mut page.0, page.1, page.2, filter);
            }

            let mut frames = Vec::with_capacity(work_pages.len());
            for (rgba, w, h, label) in work_pages {
                let rf = RgbaFrame::new(w, h, rgba).map_err(|e| e.to_string())?;
                frames.push((rf, label));
            }
            Ok::<(Vec<(RgbaFrame, String)>, bool, usize), String>((
                frames,
                split_spread,
                total_erased,
            ))
        })
        .await
        .map_err(|e| format!("书籍拆页与曲面展平线程异常: {e}"))??;

    let mut pages = Vec::with_capacity(raw_pages.len());
    for (rf, label) in raw_pages {
        let (frame_id, width, height) = insert_frame_and_prewarm(&state, rf, "docbook")?;
        pages.push(DocBookPagePreview {
            frame_id,
            width,
            height,
            label,
        });
    }

    Ok(DocBookScanResponse {
        pages,
        split_applied,
        erased_finger_pixels: erased_total,
    })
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
        let mut cropped_figures: Vec<(Vec<u8>, u32, u32)> = Vec::new();
        let mut is_two_column = false;

        for (idx, path) in image_paths.iter().enumerate() {
            let frame = decode_doc_source_frame(path)?;
            if run_ocr {
                let fid = format!("doc_docx_rich_{}", idx + 1);
                let (raw, boxes) = ocr_frame_to_line_boxes(&app_data_dir, &frame, &fid, &ocr_opts);
                let (ordered, page_2col) = order_boxes_multi_column(&boxes);
                if page_2col {
                    is_two_column = true;
                }
                if !include_images && cropped_figures.len() < 8 {
                    let figs = extract_inline_figure_jpegs(
                        &frame.rgba,
                        frame.width,
                        frame.height,
                        &boxes,
                    );
                    cropped_figures.extend(figs);
                }
                let para_block = if ordered.is_empty() {
                    raw
                } else {
                    reconstruct_paragraphs(&ordered)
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

        if paragraphs.is_empty() && tables.is_empty() && encoded.is_empty() && cropped_figures.is_empty() {
            paragraphs.push("（未在所选图片中识别到文字内容）".to_string());
        }

        let refs: Vec<(&[u8], u32, u32)> = encoded
            .iter()
            .map(|(b, w, h)| (b.as_slice(), *w, *h))
            .collect();
        let fig_refs: Vec<(&[u8], u32, u32)> = cropped_figures
            .iter()
            .map(|(b, w, h)| (b.as_slice(), *w, *h))
            .collect();
        let docx_bytes = build_docx_from_pages_pro(
            &title,
            &paragraphs,
            &tables,
            &refs,
            include_images,
            is_two_column,
            &fig_refs,
        )?;
        write_export_bytes(&safe_target, &docx_bytes)
    })
    .await
    .map_err(|e| format!("导出可编辑 Word 线程异常: {e}"))?
}

// =============================================================================
// Full PDF Toolkit, Reverse Office -> PDF & Visual PDF Page Editor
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
                let mut cropped_figures = Vec::new();
                let mut any_two_col = false;

                for (idx, (jpg, _, _)) in pages.iter().enumerate() {
                    let mut page_text = String::new();
                    if let Ok(decoded) =
                        decode_image_bytes_pure_rust(jpg, Some("jpg"), MAX_PHOTO_DECODE_DIMENSION)
                    {
                        let fid = format!("pdf_docx_{}", idx + 1);
                        let (raw, boxes) =
                            ocr_frame_to_line_boxes(&app_data_dir, &decoded.frame, &fid, &ocr_opts);
                        let (ordered, is_2col) = order_boxes_multi_column(&boxes);
                        if is_2col {
                            any_two_col = true;
                        }
                        if !include_images && cropped_figures.len() < 8 {
                            cropped_figures.extend(extract_inline_figure_jpegs(
                                &decoded.frame.rgba,
                                decoded.frame.width,
                                decoded.frame.height,
                                &boxes,
                            ));
                        }
                        if let Some(tbl) = reconstruct_table_from_boxes(&boxes) {
                            tables.push(tbl);
                        }
                        page_text = if ordered.is_empty() {
                            raw
                        } else {
                            reconstruct_paragraphs(&ordered)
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
                if paragraphs.is_empty()
                    && tables.is_empty()
                    && !include_images
                    && cropped_figures.is_empty()
                {
                    paragraphs.push(
                        "（该 PDF 为纯图像版式，请勾选保留页面图像或安装高精度识字包）".to_string(),
                    );
                }
                let refs: Vec<(&[u8], u32, u32)> = pages
                    .iter()
                    .map(|(b, w, h)| (b.as_slice(), *w, *h))
                    .collect();
                let fig_refs: Vec<(&[u8], u32, u32)> = cropped_figures
                    .iter()
                    .map(|(b, w, h)| (b.as_slice(), *w, *h))
                    .collect();
                let docx = build_docx_from_pages_pro(
                    &stem,
                    &paragraphs,
                    &tables,
                    &refs,
                    include_images,
                    any_two_col,
                    &fig_refs,
                )?;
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

struct TempDirCleanup(PathBuf);
impl Drop for TempDirCleanup {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn try_convert_office_via_headless_cli(src_path: &Path) -> Option<Vec<u8>> {
    let candidates: &[&str] = if cfg!(target_os = "windows") {
        &[
            "soffice",
            "C:\\Program Files\\LibreOffice\\program\\soffice.exe",
            "C:\\Program Files (x86)\\LibreOffice\\program\\soffice.exe",
        ]
    } else if cfg!(target_os = "macos") {
        &[
            "/Applications/LibreOffice.app/Contents/MacOS/soffice",
            "soffice",
            "libreoffice",
        ]
    } else {
        &["libreoffice", "soffice", "/usr/bin/libreoffice", "/usr/bin/soffice"]
    };

    let tmp_dir = std::env::temp_dir().join(format!(
        "pinshot_office2pdf_{}",
        &uuid::Uuid::new_v4().simple().to_string()[..12]
    ));
    fs::create_dir_all(&tmp_dir).ok()?;
    let _guard = TempDirCleanup(tmp_dir.clone());
    let profile_arg = format!(
        "-env:UserInstallation=file:///{}",
        tmp_dir
            .join("profile")
            .to_string_lossy()
            .replace('\\', "/")
            .trim_start_matches('/')
    );

    for &bin in candidates {
        if bin.contains(['/', '\\']) && !Path::new(bin).is_file() {
            continue;
        }
        let mut cmd = std::process::Command::new(bin);
        cmd.args([
            "--headless",
            "--nologo",
            "--nofirststartwizard",
            "--norestore",
            &profile_arg,
            "--convert-to",
            "pdf",
            "--outdir",
        ])
        .arg(&tmp_dir)
        .arg(src_path);

        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }

        if let Ok(status) = cmd.status() {
            if status.success() {
                let stem = src_path.file_stem()?.to_string_lossy();
                let out_pdf = tmp_dir.join(format!("{stem}.pdf"));
                if let Ok(pdf_bytes) = fs::read(&out_pdf) {
                    if pdf_bytes.starts_with(b"%PDF-") {
                        return Some(pdf_bytes);
                    }
                }
            }
        }
    }
    None
}

#[tauri::command]
pub async fn doc_office_to_pdf(office_path: String, target_path: String) -> Result<String, String> {
    let safe_target = validate_standalone_export_path(&target_path, &["pdf"])?;
    tauri::async_runtime::spawn_blocking(move || {
        let (src_pb, raw_bytes) = read_binary_file_capped(&office_path, "办公文档")?;
        let ext = lowercase_extension(&office_path);
        if !matches!(
            ext.as_str(),
            "docx" | "xlsx" | "pptx" | "md" | "markdown" | "txt" | "csv"
        ) {
            return Err(format!(
                "暂不支持转换 `.{ext}` 文件，请选择 Word (.docx)、Excel (.xlsx)、PPT (.pptx) 或文本文件"
            ));
        }
        let pdf_bytes = if matches!(ext.as_str(), "docx" | "xlsx" | "pptx") {
            match try_convert_office_via_headless_cli(&src_pb) {
                Some(native_pdf) => native_pdf,
                None => convert_office_to_pdf_bytes(&raw_bytes, &ext)?,
            }
        } else {
            convert_office_to_pdf_bytes(&raw_bytes, &ext)?
        };
        write_export_bytes(&safe_target, &pdf_bytes)
    })
    .await
    .map_err(|e| format!("办公文档转 PDF 线程异常: {e}"))?
}

fn load_unlocked_pdf_bytes(pdf_path: &str, password: Option<&str>) -> Result<Vec<u8>, String> {
    let (_, bytes) = read_pdf_file_capped(pdf_path)?;
    let summary = inspect_pdf_security(&bytes)?;
    if summary.encrypted {
        let pwd = password.unwrap_or("").trim();
        if pwd.is_empty() {
            return Err("该 PDF 已设置打开密码，请先输入解锁密码后再进行可视化页面编辑".to_string());
        }
        decrypt_pdf_14_bytes(&bytes, pwd)
    } else {
        Ok(bytes)
    }
}

#[tauri::command]
pub async fn doc_pdf_render_pages_preview(
    state: State<'_, AppState>,
    pdf_path: String,
    password: Option<String>,
) -> Result<Vec<PdfVisualPagePreview>, String> {
    let frames = tauri::async_runtime::spawn_blocking(move || {
        let bytes = load_unlocked_pdf_bytes(&pdf_path, password.as_deref())?;
        let page_jpegs = extract_pdf_page_jpegs_or_render(&bytes)
            .map_err(|e| format!("提取 PDF 页面预览失败：{e}"))?;
        let mut decoded_pages = Vec::with_capacity(page_jpegs.len());
        for (idx, (jpg, _, _)) in page_jpegs.iter().take(MAX_DOC_EXPORT_PAGES).enumerate() {
            let dec = decode_image_bytes_pure_rust(jpg, Some("jpg"), MAX_PHOTO_DECODE_DIMENSION)
                .map_err(|e| format!("解码第 {} 页预览图像失败：{e}", idx + 1))?;
            decoded_pages.push((idx, dec.frame));
        }
        Ok::<Vec<(usize, RgbaFrame)>, String>(decoded_pages)
    })
    .await
    .map_err(|e| format!("渲染 PDF 可视化预览线程异常: {e}"))??;

    let mut out = Vec::with_capacity(frames.len());
    for (page_index, rf) in frames {
        let (frame_id, width, height) = insert_frame_and_prewarm(&state, rf, "pdfedit")?;
        out.push(PdfVisualPagePreview {
            page_index,
            frame_id,
            width,
            height,
        });
    }
    Ok(out)
}

#[tauri::command]
pub async fn doc_load_image_preview_frame(
    state: State<'_, AppState>,
    file_path: String,
) -> Result<PdfVisualPagePreview, String> {
    let rf = tauri::async_runtime::spawn_blocking(move || decode_doc_source_frame(&file_path))
        .await
        .map_err(|e| format!("读取插入图片线程异常: {e}"))??;
    let (frame_id, width, height) = insert_frame_and_prewarm(&state, rf, "pdfins")?;
    Ok(PdfVisualPagePreview {
        page_index: 0,
        frame_id,
        width,
        height,
    })
}

#[tauri::command]
pub async fn doc_pdf_apply_visual_edits(
    pdf_path: String,
    password: Option<String>,
    edits: Vec<PdfVisualPageEdit>,
    watermark_text: Option<String>,
    target_path: String,
) -> Result<String, String> {
    if edits.is_empty() {
        return Err("请至少保留 1 页后再导出 PDF".to_string());
    }
    let safe_target = validate_standalone_export_path(&target_path, &["pdf"])?;
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = load_unlocked_pdf_bytes(&pdf_path, password.as_deref())?;
        let page_jpegs = extract_pdf_page_jpegs_or_render(&bytes)
            .map_err(|e| format!("读取 PDF 源页面失败：{e}"))?;
        let mut source_frames: Vec<BookPageFrame> = Vec::with_capacity(page_jpegs.len());
        for (idx, (jpg, _, _)) in page_jpegs.iter().take(MAX_DOC_EXPORT_PAGES).enumerate() {
            let dec = decode_image_bytes_pure_rust(jpg, Some("jpg"), MAX_PHOTO_DECODE_DIMENSION)
                .map_err(|e| format!("解码原 PDF 第 {} 页失败：{e}", idx + 1))?;
            source_frames.push((dec.frame.rgba, dec.frame.width, dec.frame.height));
        }

        let mut inserted_map: HashMap<String, BookPageFrame> = HashMap::new();
        for ed in &edits {
            if let Some(p) = ed.insert_image_path.as_ref().filter(|s| !s.trim().is_empty()) {
                if !inserted_map.contains_key(p.as_str()) {
                    let frame = decode_doc_source_frame(p)?;
                    inserted_map.insert(p.clone(), (frame.rgba, frame.width, frame.height));
                }
            }
        }

        let out_pdf = apply_pdf_visual_edits_to_frames(
            &source_frames,
            &edits,
            &inserted_map,
            watermark_text.as_deref(),
        )?;
        write_export_bytes(&safe_target, &out_pdf)
    })
    .await
    .map_err(|e| format!("保存可视化编辑 PDF 线程异常: {e}"))?
}

// =============================================================================
// 4 Vertical Pro Tools Commands (Invoices / Contract Diff / Counter / vCard)
// =============================================================================

#[tauri::command]
pub async fn doc_batch_invoices_to_xlsx(
    state: State<'_, AppState>,
    file_paths: Vec<String>,
    target_path: Option<String>,
) -> Result<BatchInvoiceReport, String> {
    if file_paths.is_empty() {
        return Err("请至少选择 1 份电子发票或发票扫描照片".to_string());
    }
    if file_paths.len() > 200 {
        return Err("单次最多支持批量解析 200 张发票".to_string());
    }
    let safe_target = match target_path.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(tp) => Some(validate_standalone_export_path(tp, &["xlsx"])?),
        None => None,
    };
    let app_data_dir = state.app_data_dir.clone();
    let ocr_opts = state.default_ocr_options();

    tauri::async_runtime::spawn_blocking(move || {
        let mut parsed_items: Vec<ParsedInvoiceItem> = Vec::with_capacity(file_paths.len());
        for (idx, path) in file_paths.iter().enumerate() {
            let tag = format!("inv_{}", idx + 1);
            let (fname, text) =
                extract_universal_document_text(&app_data_dir, &ocr_opts, path, &tag)?;
            let item = parse_invoice_from_text(&fname, &text);
            parsed_items.push(item);
        }
        let mut report = validate_and_summarize_invoices(parsed_items);
        if let Some(dest) = safe_target {
            let xlsx_bytes = build_invoice_reimbursement_xlsx(&report)?;
            report.saved_path = write_export_bytes(&dest, &xlsx_bytes)?;
        }
        Ok::<BatchInvoiceReport, String>(report)
    })
    .await
    .map_err(|e| format!("批量发票解析与汇总表生成线程异常: {e}"))?
}

#[tauri::command]
pub async fn doc_compare_contracts(
    state: State<'_, AppState>,
    left_path: String,
    right_path: String,
    export_format: Option<String>,
    target_path: Option<String>,
) -> Result<ContractDiffReport, String> {
    let fmt_opt = export_format
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase);
    let safe_target = match (
        fmt_opt.as_deref(),
        target_path.as_deref().map(str::trim).filter(|s| !s.is_empty()),
    ) {
        (Some("html" | "htm"), Some(tp)) => {
            Some(("html".to_string(), validate_standalone_export_path(tp, &["html", "htm"])?))
        }
        (Some("docx"), Some(tp)) => {
            Some(("docx".to_string(), validate_standalone_export_path(tp, &["docx"])?))
        }
        (Some("pdf"), Some(tp)) => {
            Some(("pdf".to_string(), validate_standalone_export_path(tp, &["pdf"])?))
        }
        (_, Some(tp)) => {
            let ext = lowercase_extension(tp);
            let allowed: &[&str] = match ext.as_str() {
                "docx" => &["docx"],
                "pdf" => &["pdf"],
                _ => &["html", "htm"],
            };
            Some((ext, validate_standalone_export_path(tp, allowed)?))
        }
        _ => None,
    };

    let app_data_dir = state.app_data_dir.clone();
    let ocr_opts = state.default_ocr_options();

    tauri::async_runtime::spawn_blocking(move || {
        let (left_name, left_txt) =
            extract_universal_document_text(&app_data_dir, &ocr_opts, &left_path, "contract_l")?;
        let (right_name, right_txt) =
            extract_universal_document_text(&app_data_dir, &ocr_opts, &right_path, "contract_r")?;
        let mut report = compute_myers_contract_diff(&left_name, &left_txt, &right_name, &right_txt);
        if let Some((fmt, dest)) = safe_target {
            let report_bytes = build_contract_diff_report_bytes(&report, &fmt)?;
            report.saved_report_path = write_export_bytes(&dest, &report_bytes)?;
        }
        Ok::<ContractDiffReport, String>(report)
    })
    .await
    .map_err(|e| format!("合同比对防篡改线程异常: {e}"))?
}

#[tauri::command]
pub async fn doc_auto_count_objects(
    state: State<'_, AppState>,
    file_path: String,
    preset: String,
    sensitivity: Option<f32>,
) -> Result<ObjectCountResult, String> {
    let preset_enum = ObjectCountPreset::from_str_lossy(&preset);
    let sens = sensitivity.unwrap_or(0.55).clamp(0.15, 0.95);
    let (markers, proof_frame) = tauri::async_runtime::spawn_blocking(move || {
        let src = decode_doc_source_frame(&file_path)?;
        let detected = detect_countable_objects_rgba(
            &src.rgba,
            src.width,
            src.height,
            preset_enum,
            sens,
        );
        let (proof_rgba, pw, ph) =
            render_counted_objects_proof_rgba(&src.rgba, src.width, src.height, &detected);
        let rf = RgbaFrame::new(pw, ph, proof_rgba).map_err(|e| e.to_string())?;
        Ok::<(Vec<CountedObjectMarker>, RgbaFrame), String>((detected, rf))
    })
    .await
    .map_err(|e| format!("拍照自动计数线程异常: {e}"))??;

    let (preview_frame_id, width, height) = insert_frame_and_prewarm(&state, proof_frame, "doccnt")?;
    Ok(ObjectCountResult {
        total_count: markers.len(),
        preset,
        markers,
        preview_frame_id,
        width,
        height,
    })
}

#[tauri::command]
pub async fn doc_save_counted_proof_image(
    state: State<'_, AppState>,
    file_path: String,
    markers: Vec<CountedObjectMarker>,
    target_path: Option<String>,
) -> Result<ObjectCountResult, String> {
    let safe_target = match target_path.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(tp) => Some(validate_standalone_export_path(tp, &["png", "jpg", "jpeg"])?),
        None => None,
    };
    let normalized_markers: Vec<CountedObjectMarker> = markers
        .into_iter()
        .enumerate()
        .map(|(i, mut m)| {
            m.id = i + 1;
            m
        })
        .collect();
    let markers_clone = normalized_markers.clone();

    let proof_frame = tauri::async_runtime::spawn_blocking(move || {
        let src = decode_doc_source_frame(&file_path)?;
        let (proof_rgba, pw, ph) =
            render_counted_objects_proof_rgba(&src.rgba, src.width, src.height, &markers_clone);
        let rf = RgbaFrame::new(pw, ph, proof_rgba).map_err(|e| e.to_string())?;
        if let Some(dest) = safe_target {
            let ext = lowercase_extension(&dest.to_string_lossy());
            let fmt = if ext == "jpg" || ext == "jpeg" {
                ImageExportFormat::Jpeg
            } else {
                ImageExportFormat::Png
            };
            let encoded =
                encode_rgba_image(&rf, fmt, 94).map_err(|e| format!("编码计数凭证图失败: {e}"))?;
            write_export_bytes(&dest, &encoded)?;
        }
        Ok::<RgbaFrame, String>(rf)
    })
    .await
    .map_err(|e| format!("生成计数凭证图线程异常: {e}"))??;

    let (preview_frame_id, width, height) = insert_frame_and_prewarm(&state, proof_frame, "doccnt")?;
    Ok(ObjectCountResult {
        total_count: normalized_markers.len(),
        preset: "custom".to_string(),
        markers: normalized_markers,
        preview_frame_id,
        width,
        height,
    })
}

#[tauri::command]
pub async fn doc_business_card_to_vcf(
    state: State<'_, AppState>,
    file_path: Option<String>,
    override_fields: Option<BusinessCardFields>,
    target_path: Option<String>,
) -> Result<BusinessCardExtractResult, String> {
    let safe_target = match target_path.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(tp) => Some(validate_standalone_export_path(tp, &["vcf"])?),
        None => None,
    };
    let app_data_dir = state.app_data_dir.clone();
    let ocr_opts = state.default_ocr_options();

    tauri::async_runtime::spawn_blocking(move || {
        let fields = if let Some(ov) = override_fields {
            ov
        } else if let Some(p) = file_path.as_ref().filter(|s| !s.trim().is_empty()) {
            let frame = decode_doc_source_frame(p)?;
            let (raw, boxes) =
                ocr_frame_to_line_boxes(&app_data_dir, &frame, "doc_bcard", &ocr_opts);
            extract_business_card_fields(&raw, &boxes)
        } else {
            return Err("请先选择名片图片或填写联系人信息".to_string());
        };

        let vcf_content = build_vcard_30(&fields);
        let saved_path = if let Some(dest) = safe_target {
            write_export_bytes(&dest, vcf_content.as_bytes())?
        } else {
            String::new()
        };

        Ok::<BusinessCardExtractResult, String>(BusinessCardExtractResult {
            fields,
            vcf_content,
            saved_path,
        })
    })
    .await
    .map_err(|e| format!("名片提取与通讯录导出线程异常: {e}"))?
}

// =============================================================================
// Cloud Document Library, OAuth 2.0 PKCE + Auto Refresh & Bidirectional DocVault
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

fn clean_source_key_suffix(source_id: &str) -> String {
    source_id
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .take(64)
        .collect()
}

fn oauth_bundle_keyring_key(source_id: &str) -> String {
    format!("doc_cloud_oauth_v1_{}", clean_source_key_suffix(source_id))
}

fn secret_keyring_key(source_id: &str) -> String {
    format!("media_source_secret_v1_{}", clean_source_key_suffix(source_id))
}

async fn exchange_or_refresh_oauth_token(
    provider: CloudOAuthProvider,
    params: &[(String, String)],
    now_sec: u64,
    fallback_refresh: &str,
    client_id: &str,
    client_secret: &str,
) -> Result<CloudOAuthTokenBundle, String> {
    let client = shared_doc_openapi_client()?;
    let endpoint = provider.token_endpoint();
    let resp = if provider == CloudOAuthProvider::AliyunDrive {
        let mut json_map = serde_json::Map::new();
        for (k, v) in params {
            json_map.insert(k.clone(), serde_json::Value::String(v.clone()));
        }
        client
            .post(endpoint)
            .json(&serde_json::Value::Object(json_map))
            .send()
            .await
            .map_err(|e| format!("请求{}令牌接口失败: {e}", provider.display_name()))?
    } else {
        client
            .post(endpoint)
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body(encode_form_urlencoded(params))
            .send()
            .await
            .map_err(|e| format!("请求{}令牌接口失败: {e}", provider.display_name()))?
    };

    let raw = String::from_utf8_lossy(&read_bounded_bytes(resp, 1024 * 1024).await?).into_owned();
    parse_oauth_token_response_json(
        provider,
        &raw,
        now_sec,
        fallback_refresh,
        client_id,
        client_secret,
    )
}

async fn load_source_and_valid_secret(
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

    let app_dir = state.app_data_dir.clone();
    let oauth_key = oauth_bundle_keyring_key(&source.id);
    let sec_key = secret_keyring_key(&source.id);

    if let Some(bundle_json) = keyring_get_secret(&oauth_key, Some(&app_dir)) {
        if !bundle_json.trim().is_empty() {
            if let Ok(bundle) = serde_json::from_str::<CloudOAuthTokenBundle>(&bundle_json) {
                let now_sec = now_epoch_ms() / 1000;
                if !bundle.is_expired(now_sec) && !bundle.access_token.trim().is_empty() {
                    return Ok((source, bundle.access_token));
                }
                if !bundle.refresh_token.trim().is_empty() {
                    if let Some(provider) =
                        CloudOAuthProvider::from_str_or_kind(&bundle.provider, source.kind)
                    {
                        let params = build_oauth_refresh_token_params(
                            &bundle.client_id,
                            &bundle.client_secret,
                            &bundle.refresh_token,
                        );
                        if let Ok(refreshed) = exchange_or_refresh_oauth_token(
                            provider,
                            &params,
                            now_sec,
                            &bundle.refresh_token,
                            &bundle.client_id,
                            &bundle.client_secret,
                        )
                        .await
                        {
                            if let Ok(serialized) = serde_json::to_string(&refreshed) {
                                let _ = keyring_set_secret(&oauth_key, &serialized, Some(&app_dir));
                            }
                            let _ = keyring_set_secret(
                                &sec_key,
                                &refreshed.access_token,
                                Some(&app_dir),
                            );
                            return Ok((source, refreshed.access_token));
                        }
                    }
                }
            }
        }
    }

    let secret = keyring_get_secret(&sec_key, Some(&app_dir)).unwrap_or_default();
    Ok((source, secret))
}

#[tauri::command]
pub async fn doc_cloud_oauth_authorize(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    source_id: String,
    provider: String,
    client_id: String,
    client_secret: Option<String>,
    timeout_sec: Option<u64>,
) -> Result<DocCloudOAuthResult, String> {
    let source_kind = state
        .media_sources
        .lock()
        .map_err(|_| "media sources lock poisoned".to_string())?
        .iter()
        .find(|s| s.id == source_id)
        .map(|s| s.kind)
        .unwrap_or(MediaSourceKind::AliyunDrive);

    let oauth_provider = CloudOAuthProvider::from_str_or_kind(&provider, source_kind)
        .ok_or_else(|| "网页一键授权仅支持阿里云盘、百度网盘与 OneDrive".to_string())?;
    let cid = client_id.trim().to_string();
    let csec = client_secret.unwrap_or_default().trim().to_string();

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| format!("启动本机安全授权回调端口失败: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("读取回调端口失败: {e}"))?
        .port();
    let redirect_uri = format!("http://127.0.0.1:{port}/oauth/callback");

    let seed = format!(
        "{}:{}:{}",
        uuid::Uuid::new_v4(),
        uuid::Uuid::new_v4(),
        now_epoch_ms()
    );
    let (code_verifier, code_challenge) = generate_pkce_verifier_and_challenge(seed.as_bytes());
    let state_nonce = uuid::Uuid::new_v4().simple().to_string();
    let auth_url = build_cloud_oauth_authorize_url(
        oauth_provider,
        &cid,
        &redirect_uri,
        &state_nonce,
        &code_challenge,
    )?;

    app.opener()
        .open_url(&auth_url, None::<&str>)
        .map_err(|e| format!("无法唤起系统浏览器完成网盘授权: {e}"))?;

    let wait_secs = timeout_sec.unwrap_or(180).clamp(20, 300);
    let auth_code = tokio::time::timeout(std::time::Duration::from_secs(wait_secs), async {
        let (mut socket, _) = listener
            .accept()
            .await
            .map_err(|e| format!("接收网盘授权回调连接失败: {e}"))?;
        let mut req_buf = [0u8; 4096];
        let n = socket
            .read(&mut req_buf)
            .await
            .map_err(|e| format!("读取授权回调请求失败: {e}"))?;
        let head = String::from_utf8_lossy(&req_buf[..n]);
        let parsed = parse_oauth_loopback_request_line(&head, &state_nonce);

        let html_body = match &parsed {
            Ok(_) => "<!DOCTYPE html><html lang=\"zh-CN\"><head><meta charset=\"UTF-8\"><title>授权成功</title></head><body style=\"font-family:system-ui,sans-serif;text-align:center;padding:64px;background:#f8fafc;color:#0f172a;\"><h2>网盘安全授权已完成</h2><p>访问令牌已加密保存至本机钥匙串，您现在可以关闭此页面并返回瞬贴桌面窗口。</p></body></html>",
            Err(_) => "<!DOCTYPE html><html lang=\"zh-CN\"><head><meta charset=\"UTF-8\"><title>授权未完成</title></head><body style=\"font-family:system-ui,sans-serif;text-align:center;padding:64px;background:#fef2f2;color:#991b1b;\"><h2>网盘授权未完成</h2><p>请返回瞬贴桌面窗口查看详细提示并重试。</p></body></html>",
        };
        let http_resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            html_body.len(),
            html_body
        );
        let _ = socket.write_all(http_resp.as_bytes()).await;
        let _ = socket.shutdown().await;
        parsed
    })
    .await
    .map_err(|_| format!("等待浏览器网盘授权超时（{wait_secs} 秒），请确认已在浏览器点击同意授权"))??;

    let now_sec = now_epoch_ms() / 1000;
    let exchange_params = build_oauth_code_exchange_params(
        oauth_provider,
        &cid,
        &csec,
        &auth_code,
        &redirect_uri,
        &code_verifier,
    );
    let bundle = exchange_or_refresh_oauth_token(
        oauth_provider,
        &exchange_params,
        now_sec,
        "",
        &cid,
        &csec,
    )
    .await?;

    let serialized =
        serde_json::to_string(&bundle).map_err(|e| format!("序列化网盘令牌失败: {e}"))?;
    let app_dir = state.app_data_dir.clone();
    if !source_id.trim().is_empty() {
        keyring_set_secret(&oauth_bundle_keyring_key(&source_id), &serialized, Some(&app_dir))
            .map_err(|e| format!("写入系统安全钥匙串失败: {e}"))?;
        keyring_set_secret(
            &secret_keyring_key(&source_id),
            &bundle.access_token,
            Some(&app_dir),
        )
        .map_err(|e| format!("保存访问凭据失败: {e}"))?;

        if let Ok(mut guard) = state.media_sources.lock() {
            if let Some(src) = guard.iter_mut().find(|s| s.id == source_id) {
                src.has_secret = true;
                state.persist_media_sources(&guard);
            }
        }
    }

    Ok(DocCloudOAuthResult {
        source_id,
        provider: bundle.provider.clone(),
        authorized: true,
        has_refresh_token: !bundle.refresh_token.is_empty(),
        expires_at_epoch_sec: bundle.expires_at_epoch_sec,
        message: format!(
            "{}网页授权成功{}",
            oauth_provider.display_name(),
            if bundle.refresh_token.is_empty() {
                ""
            } else {
                "（已启用后台令牌自动续期）"
            }
        ),
    })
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

fn is_onedrive_graph_source(source: &MediaSourceConfig) -> bool {
    if source.kind != MediaSourceKind::OneDrive {
        return false;
    }
    let ep = source.endpoint.trim().to_ascii_lowercase();
    ep.is_empty() || ep.contains("graph.microsoft.com")
}

async fn read_bounded_bytes(
    mut resp: reqwest::Response,
    max_bytes: usize,
) -> Result<Vec<u8>, String> {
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
        && hint
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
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
        return Err(format!("阿里云盘认证失败（HTTP {status}），请检查访问凭据"));
    }
    parse_aliyun_drive_info_json(&raw)
}

fn resolve_safe_local_doc_path(base: &Path, sub_path: &str) -> Result<PathBuf, String> {
    let canon_base =
        fs::canonicalize(base).map_err(|_| format!("文档目录不可访问：{}", base.display()))?;
    let trimmed = sub_path.trim();
    if trimmed.is_empty() || trimmed == "/" {
        return Ok(canon_base);
    }
    let raw_p = Path::new(trimmed);
    let cand = if raw_p.is_absolute() && !trimmed.starts_with('/') {
        raw_p.to_path_buf()
    } else {
        let mut rel = PathBuf::new();
        for comp in Path::new(trimmed.trim_start_matches(['/', '\\'])).components() {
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
    let canon_target =
        fs::canonicalize(&cand).map_err(|_| format!("目标路径不存在或不可访问：{}", cand.display()))?;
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

async fn cloud_list_dir_with_source(
    source: &MediaSourceConfig,
    secret: &str,
    effective_dir: &str,
) -> Result<Vec<DocCloudEntry>, String> {
    if matches!(source.kind, MediaSourceKind::Emby | MediaSourceKind::Jellyfin) {
        return Err("媒体服务器不支持文档目录浏览，请选择网盘、WebDAV、SMB 或本地目录".to_string());
    }

    // 1. Aliyun Drive OpenAPI
    if is_aliyun_openapi_source(source) {
        if secret.trim().is_empty() || has_crlf(secret) {
            return Err("请先在网盘配置中完成阿里云盘授权或填写有效令牌".to_string());
        }
        let client = shared_doc_openapi_client()?;
        let drive_id = resolve_aliyun_drive_id(client, source, secret).await?;
        let payload = build_aliyun_list_payload(&drive_id, effective_dir, 100, None);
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
    if is_baidu_openapi_source(source) {
        if secret.trim().is_empty() || has_crlf(secret) {
            return Err("请先在网盘配置中完成百度网盘授权或填写有效令牌".to_string());
        }
        let client = shared_doc_openapi_client()?;
        let url = build_baidu_list_url(secret, effective_dir, 200);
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

    // 3. OneDrive Microsoft Graph OpenAPI
    if is_onedrive_graph_source(source) {
        if secret.trim().is_empty() || has_crlf(secret) {
            return Err("请先完成 OneDrive 授权或填写有效的访问令牌".to_string());
        }
        let client = shared_doc_openapi_client()?;
        let url = build_onedrive_children_url(effective_dir);
        let resp = client
            .get(&url)
            .header("Authorization", format!("Bearer {}", secret.trim()))
            .send()
            .await
            .map_err(|e| format!("浏览 OneDrive 目录失败: {e}"))?;
        let status = resp.status();
        if status.as_u16() == 404 {
            return Ok(Vec::new());
        }
        let raw = String::from_utf8_lossy(&read_bounded_bytes(resp, MAX_CLOUD_JSON_BYTES).await?)
            .into_owned();
        if !status.is_success() {
            return Err(format!("OneDrive 目录接口返回 HTTP {status}"));
        }
        return parse_onedrive_file_list_json(&source.id, effective_dir, &raw);
    }

    // 4. Local Folder / SMB / Local Synced Cloud Folder
    let ep = source.endpoint.trim();
    if matches!(source.kind, MediaSourceKind::LocalFolder | MediaSourceKind::Smb)
        || (!ep.starts_with("http://") && !ep.starts_with("https://"))
    {
        let base = PathBuf::from(ep);
        let sid = source.id.clone();
        let dir_owned = effective_dir.to_string();
        return tauri::async_runtime::spawn_blocking(move || {
            let target = resolve_safe_local_doc_path(&base, &dir_owned)?;
            let rd = fs::read_dir(&target).map_err(|e| format!("读取本地/共享目录失败: {e}"))?;
            let mut out = Vec::new();
            for entry in rd.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.starts_with('.') {
                    continue;
                }
                let p = entry.path();
                let meta = entry.metadata().ok();
                let is_dir = p.is_dir();
                let size_bytes = meta.as_ref().map(|m| m.len()).unwrap_or(0);
                let modified_at = meta
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs().to_string())
                    .unwrap_or_default();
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
                    modified_at,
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

    // 5. WebDAV HTTP Gateway
    let url = join_doc_webdav_url(ep, effective_dir);
    let client = shared_doc_lan_http_client();
    let method = reqwest::Method::from_bytes(b"PROPFIND").map_err(|e| e.to_string())?;
    let mut req = client.request(method, &url).header("Depth", "1");
    if let Some((k, v)) = basic_auth_header(&source.username, secret) {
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
    let remote_entries = parse_webdav_propfind_xml(&xml, effective_dir);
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

async fn cloud_download_bytes_with_source(
    source: &MediaSourceConfig,
    secret: &str,
    remote_path: &str,
    file_name: &str,
) -> Result<Vec<u8>, String> {
    if is_aliyun_openapi_source(source) {
        if secret.trim().is_empty() || has_crlf(secret) {
            return Err("缺少有效的阿里云盘访问令牌".to_string());
        }
        let client = shared_doc_openapi_client()?;
        let drive_id = resolve_aliyun_drive_id(client, source, secret).await?;
        let payload = build_aliyun_download_url_payload(&drive_id, remote_path);
        let resp = client
            .post(format!(
                "{ALIYUN_OPENAPI_BASE}/adrive/v1.0/openFile/getDownloadUrl"
            ))
            .header("Authorization", format!("Bearer {}", secret.trim()))
            .json(&payload)
            .send()
            .await
            .map_err(|e| format!("获取阿里云盘下载直链失败: {e}"))?;
        let status = resp.status();
        let raw =
            String::from_utf8_lossy(&read_bounded_bytes(resp, 1024 * 1024).await?).into_owned();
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
            return Err(format!(
                "阿里云盘文件下载返回 HTTP {}",
                file_resp.status()
            ));
        }
        return read_bounded_bytes(file_resp, MAX_CLOUD_FILE_BYTES).await;
    }

    if is_baidu_openapi_source(source) {
        if secret.trim().is_empty() || has_crlf(secret) {
            return Err("缺少有效的百度网盘访问令牌".to_string());
        }
        let client = shared_doc_openapi_client()?;
        let fs_id: u64 = if let Ok(parsed_id) = remote_path.trim().parse::<u64>() {
            parsed_id
        } else {
            let parent_dir = remote_path
                .rsplit_once('/')
                .map(|(p, _)| if p.is_empty() { "/" } else { p })
                .unwrap_or("/");
            let list_url = build_baidu_list_url(secret, parent_dir, 200);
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
                .ok_or_else(|| "未能在百度网盘目录中定位该文件".to_string())?
        };

        let meta_url = build_baidu_filemetas_url(secret, fs_id);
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
        return read_bounded_bytes(file_resp, MAX_CLOUD_FILE_BYTES).await;
    }

    if is_onedrive_graph_source(source) {
        if secret.trim().is_empty() || has_crlf(secret) {
            return Err("缺少有效的 OneDrive 访问令牌".to_string());
        }
        let client = shared_doc_openapi_client()?;
        let url = build_onedrive_download_url(remote_path);
        let resp = client
            .get(&url)
            .header("Authorization", format!("Bearer {}", secret.trim()))
            .send()
            .await
            .map_err(|e| format!("下载 OneDrive 文件失败: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("OneDrive 下载返回 HTTP {}", resp.status()));
        }
        return read_bounded_bytes(resp, MAX_CLOUD_FILE_BYTES).await;
    }

    let ep = source.endpoint.trim();
    if matches!(source.kind, MediaSourceKind::LocalFolder | MediaSourceKind::Smb)
        || (!ep.starts_with("http://") && !ep.starts_with("https://"))
    {
        let base = PathBuf::from(ep);
        let r_owned = remote_path.to_string();
        return tauri::async_runtime::spawn_blocking(move || {
            let src = resolve_safe_local_doc_path(&base, &r_owned)?;
            let meta = fs::metadata(&src).map_err(|e| format!("无法访问文件: {e}"))?;
            if !meta.is_file() || meta.len() > MAX_CLOUD_FILE_BYTES as u64 {
                return Err("目标文件无效或体积超过 100 MB 限制".to_string());
            }
            fs::read(&src).map_err(|e| format!("读取共享文件失败: {e}"))
        })
        .await
        .map_err(|e| format!("读取本地共享文档线程异常: {e}"))?;
    }

    let url = join_doc_webdav_url(ep, remote_path);
    let client = shared_doc_lan_http_client();
    let mut req = client.get(&url);
    if let Some((k, v)) = basic_auth_header(&source.username, secret) {
        req = req.header(k, v);
    }
    let resp = req
        .send()
        .await
        .map_err(|e| format!("下载 WebDAV 文档失败: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("下载文档失败（HTTP {}）", resp.status()));
    }
    read_bounded_bytes(resp, MAX_CLOUD_FILE_BYTES).await
}

async fn cloud_upload_bytes_with_source(
    source: &MediaSourceConfig,
    secret: &str,
    remote_dir: &str,
    file_name: &str,
    file_bytes: Vec<u8>,
) -> Result<String, String> {
    if is_aliyun_openapi_source(source) {
        if secret.trim().is_empty() || has_crlf(secret) {
            return Err("缺少有效的阿里云盘访问令牌".to_string());
        }
        let client = shared_doc_openapi_client()?;
        let drive_id = resolve_aliyun_drive_id(client, source, secret).await?;
        let sha1 = sha1_hex_bytes(&file_bytes);
        let create_payload = build_aliyun_create_upload_payload(
            &drive_id,
            remote_dir,
            file_name,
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
                return Err(format!(
                    "阿里云盘分片写入失败（HTTP {}）",
                    put_resp.status()
                ));
            }
            let comp_payload =
                build_aliyun_complete_upload_payload(&drive_id, &file_id, &upload_id);
            let comp_resp = client
                .post(format!(
                    "{ALIYUN_OPENAPI_BASE}/adrive/v1.0/openFile/complete"
                ))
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

    if is_baidu_openapi_source(source) {
        if secret.trim().is_empty() || has_crlf(secret) {
            return Err("缺少有效的百度网盘访问令牌".to_string());
        }
        let client = shared_doc_openapi_client()?;
        let norm_dir = normalize_cloud_dir_path(if remote_dir.trim().is_empty() {
            &source.root_path
        } else {
            remote_dir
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
        let pre_form =
            build_baidu_precreate_form(&remote_full, file_bytes.len() as u64, &block_md5s);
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
            let chunk_url = build_baidu_chunk_upload_url(secret, &remote_full, &upload_id, seq);
            let part =
                reqwest::multipart::Part::bytes(chunk.to_vec()).file_name(file_name.to_string());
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

    if is_onedrive_graph_source(source) {
        if secret.trim().is_empty() || has_crlf(secret) {
            return Err("缺少有效的 OneDrive 访问令牌".to_string());
        }
        let client = shared_doc_openapi_client()?;
        let put_url = build_onedrive_upload_url(remote_dir, file_name);
        let resp = client
            .put(&put_url)
            .header("Authorization", format!("Bearer {}", secret.trim()))
            .body(file_bytes)
            .send()
            .await
            .map_err(|e| format!("上传至 OneDrive 失败: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("OneDrive 上传返回 HTTP {}", resp.status()));
        }
        return Ok(format!("已成功上传至 OneDrive：{file_name}"));
    }

    let ep = source.endpoint.trim();
    if matches!(source.kind, MediaSourceKind::LocalFolder | MediaSourceKind::Smb)
        || (!ep.starts_with("http://") && !ep.starts_with("https://"))
    {
        let base = PathBuf::from(ep);
        let rdir = remote_dir.to_string();
        let fname = file_name.to_string();
        return tauri::async_runtime::spawn_blocking(move || {
            let canon_base = fs::canonicalize(&base)
                .map_err(|_| format!("文档目录不可访问：{}", base.display()))?;
            let sub_rel = rdir.trim().trim_start_matches(['/', '\\']);
            let target_dir = if sub_rel.is_empty() {
                canon_base.clone()
            } else {
                let joined = canon_base.join(sub_rel);
                if !joined.exists() {
                    fs::create_dir_all(&joined)
                        .map_err(|e| format!("创建同步子目录失败: {e}"))?;
                }
                let canon_j = fs::canonicalize(&joined)
                    .map_err(|e| format!("校验同步子目录失败: {e}"))?;
                if !canon_j.starts_with(&canon_base) {
                    return Err("不允许越权访问根目录以外的路径".to_string());
                }
                canon_j
            };
            let dest = target_dir.join(&fname);
            write_export_bytes(&dest, &file_bytes)?;
            Ok::<String, String>(format!("已保存至目标目录：{}", dest.display()))
        })
        .await
        .map_err(|e| format!("写入本地共享目录线程异常: {e}"))?;
    }

    let norm_dir = normalize_cloud_dir_path(if remote_dir.trim().is_empty() {
        &source.root_path
    } else {
        remote_dir
    });
    let target_sub = if norm_dir == "/" {
        format!("/{file_name}")
    } else {
        format!("{norm_dir}/{file_name}")
    };
    let put_url = join_doc_webdav_url(ep, &target_sub);
    let client = shared_doc_lan_http_client();
    let mut req = client.put(&put_url).body(file_bytes);
    if let Some((k, v)) = basic_auth_header(&source.username, secret) {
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

async fn ensure_remote_doc_vault_dir(
    source: &MediaSourceConfig,
    secret: &str,
) -> Result<String, String> {
    if is_aliyun_openapi_source(source) {
        let client = shared_doc_openapi_client()?;
        let drive_id = resolve_aliyun_drive_id(client, source, secret).await?;
        let root_items = cloud_list_dir_with_source(source, secret, "root").await?;
        if let Some(found) = root_items
            .into_iter()
            .find(|e| e.is_dir && e.name == DOC_VAULT_FOLDER_NAME)
        {
            return Ok(found.id);
        }
        let payload = build_aliyun_create_folder_payload(&drive_id, "root", DOC_VAULT_FOLDER_NAME);
        let resp = client
            .post(format!("{ALIYUN_OPENAPI_BASE}/adrive/v1.0/openFile/create"))
            .header("Authorization", format!("Bearer {}", secret.trim()))
            .json(&payload)
            .send()
            .await
            .map_err(|e| format!("创建阿里云盘文档保险箱目录失败: {e}"))?;
        let raw =
            String::from_utf8_lossy(&read_bounded_bytes(resp, 1024 * 1024).await?).into_owned();
        let val: serde_json::Value = serde_json::from_str(&raw).unwrap_or_default();
        if let Some(fid) = val
            .get("file_id")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
        {
            return Ok(fid.to_string());
        }
        return Err("未能创建或定位阿里云盘 /PinShot-DocVault 目录".to_string());
    }

    if is_baidu_openapi_source(source) {
        let base_root = normalize_cloud_dir_path(if source.root_path.trim().is_empty() {
            "/apps/pinshot"
        } else {
            &source.root_path
        });
        let vault = if base_root == "/" {
            DOC_VAULT_REMOTE_DIR.to_string()
        } else {
            format!("{base_root}/{DOC_VAULT_FOLDER_NAME}")
        };
        return Ok(vault);
    }

    if is_onedrive_graph_source(source) {
        return Ok(DOC_VAULT_REMOTE_DIR.to_string());
    }

    let ep = source.endpoint.trim();
    if matches!(source.kind, MediaSourceKind::LocalFolder | MediaSourceKind::Smb)
        || (!ep.starts_with("http://") && !ep.starts_with("https://"))
    {
        let base = PathBuf::from(ep);
        let _ = fs::create_dir_all(base.join(DOC_VAULT_FOLDER_NAME));
        return Ok(DOC_VAULT_FOLDER_NAME.to_string());
    }

    // WebDAV: issue MKCOL for /PinShot-DocVault (ignore 405 Method Not Allowed when already exists)
    let base_root = normalize_cloud_dir_path(&source.root_path);
    let vault_path = if base_root == "/" {
        DOC_VAULT_REMOTE_DIR.to_string()
    } else {
        format!("{base_root}/{DOC_VAULT_FOLDER_NAME}")
    };
    let mkcol_url = join_doc_webdav_url(ep, &vault_path);
    if let Ok(method) = reqwest::Method::from_bytes(b"MKCOL") {
        let client = shared_doc_lan_http_client();
        let mut req = client.request(method, &mkcol_url);
        if let Some((k, v)) = basic_auth_header(&source.username, secret) {
            req = req.header(k, v);
        }
        let _ = req.send().await;
    }
    Ok(vault_path)
}

#[tauri::command]
pub async fn doc_cloud_list_dir(
    state: State<'_, AppState>,
    source_id: String,
    dir_path: String,
) -> Result<Vec<DocCloudEntry>, String> {
    let (source, secret) = load_source_and_valid_secret(state.inner(), &source_id).await?;
    let effective_dir = if dir_path.trim().is_empty() {
        if source.root_path.trim().is_empty() {
            "/".to_string()
        } else {
            source.root_path.clone()
        }
    } else {
        dir_path
    };
    cloud_list_dir_with_source(&source, &secret, &effective_dir).await
}

#[tauri::command]
pub async fn doc_cloud_download_file(
    state: State<'_, AppState>,
    source_id: String,
    remote_path: String,
    file_name: String,
) -> Result<String, String> {
    let (source, secret) = load_source_and_valid_secret(state.inner(), &source_id).await?;
    let cache_dir = state.app_data_dir.join("doc_cloud_cache");
    let safe_name = sanitize_cache_file_name(&file_name);
    let dest_path = cache_dir.join(format!(
        "{}_{}",
        &uuid::Uuid::new_v4().simple().to_string()[..8],
        safe_name
    ));
    let bytes = cloud_download_bytes_with_source(&source, &secret, &remote_path, &file_name).await?;
    tauri::async_runtime::spawn_blocking(move || write_export_bytes(&dest_path, &bytes))
        .await
        .map_err(|e| format!("保存云盘下载缓存线程异常: {e}"))?
}

#[tauri::command]
pub async fn doc_cloud_upload_file(
    state: State<'_, AppState>,
    source_id: String,
    remote_dir: String,
    local_path: String,
) -> Result<String, String> {
    let (source, secret) = load_source_and_valid_secret(state.inner(), &source_id).await?;
    let lp = PathBuf::from(local_path.trim());
    let (file_name, file_bytes) = tauri::async_runtime::spawn_blocking(move || {
        let meta =
            fs::metadata(&lp).map_err(|_| format!("本地待上传文件不存在：{}", lp.display()))?;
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

    cloud_upload_bytes_with_source(&source, &secret, &remote_dir, &file_name, file_bytes).await
}

#[tauri::command]
pub async fn doc_cloud_sync_vault(
    state: State<'_, AppState>,
    source_id: String,
    local_dir: Option<String>,
) -> Result<DocVaultSyncReport, String> {
    let (source, secret) = load_source_and_valid_secret(state.inner(), &source_id).await?;
    let local_vault = match local_dir.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(custom) => validate_export_directory_path(custom)?,
        None => state.app_data_dir.join(DOC_VAULT_FOLDER_NAME),
    };
    if !local_vault.exists() {
        fs::create_dir_all(&local_vault)
            .map_err(|e| format!("创建本地文档同步目录失败: {e}"))?;
    }

    let remote_vault = ensure_remote_doc_vault_dir(&source, &secret).await?;
    let remote_entries = cloud_list_dir_with_source(&source, &secret, &remote_vault)
        .await
        .unwrap_or_default();

    let local_vault_clone = local_vault.clone();
    let (local_metas, prev_manifest) = tauri::async_runtime::spawn_blocking(move || {
        let manifest_path = local_vault_clone.join(DOC_VAULT_MANIFEST_NAME);
        let prev: Option<DocVaultManifest> = fs::read_to_string(&manifest_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok());

        let mut items = Vec::new();
        let rd = fs::read_dir(&local_vault_clone)
            .map_err(|e| format!("扫描本地文档目录失败: {e}"))?;
        for entry in rd.flatten() {
            let p = entry.path();
            if !p.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || name == DOC_VAULT_MANIFEST_NAME {
                continue;
            }
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.len() == 0 || meta.len() > MAX_CLOUD_FILE_BYTES as u64 {
                continue;
            }
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let sha1 = fs::read(&p).map(|b| sha1_hex_bytes(&b)).unwrap_or_default();
            items.push(DocVaultSyncFileMeta {
                name,
                remote_id_or_path: String::new(),
                size_bytes: meta.len(),
                modified_epoch_sec: mtime,
                sha1,
            });
        }
        Ok::<(Vec<DocVaultSyncFileMeta>, Option<DocVaultManifest>), String>((items, prev))
    })
    .await
    .map_err(|e| format!("扫描本地同步目录线程异常: {e}"))??;

    let remote_metas: Vec<DocVaultSyncFileMeta> = remote_entries
        .iter()
        .filter(|e| !e.is_dir && e.name != DOC_VAULT_MANIFEST_NAME && !e.name.starts_with('.'))
        .map(|e| DocVaultSyncFileMeta {
            name: e.name.clone(),
            remote_id_or_path: e.path.clone(),
            size_bytes: e.size_bytes,
            modified_epoch_sec: parse_cloud_modified_epoch_sec(&e.modified_at),
            sha1: String::new(),
        })
        .collect();

    let ops = plan_doc_vault_bidirectional_sync(&local_metas, &remote_metas, prev_manifest.as_ref());

    let mut report = DocVaultSyncReport {
        local_vault_dir: local_vault.to_string_lossy().into_owned(),
        remote_vault_dir: DOC_VAULT_REMOTE_DIR.to_string(),
        synced_at_epoch_sec: now_epoch_ms() / 1000,
        ..Default::default()
    };
    let mut final_manifest = DocVaultManifest {
        version: 1,
        updated_at_epoch_sec: report.synced_at_epoch_sec,
        entries: std::collections::BTreeMap::new(),
    };

    for op in ops {
        match op {
            DocVaultSyncOp::UploadLocalToRemote {
                name,
                is_conflict_lww,
            } => {
                let safe_name = sanitize_cache_file_name(&name);
                let lp = local_vault.join(&safe_name);
                let Ok(bytes) = fs::read(&lp) else {
                    continue;
                };
                let sha1 = sha1_hex_bytes(&bytes);
                let sz = bytes.len() as u64;
                cloud_upload_bytes_with_source(&source, &secret, &remote_vault, &safe_name, bytes)
                    .await?;
                report.uploaded_count += 1;
                if is_conflict_lww {
                    report.conflict_resolved_count += 1;
                }
                report.details.push(format!("↑ 已上传：{safe_name}"));
                final_manifest.entries.insert(
                    safe_name.clone(),
                    DocVaultSyncFileMeta {
                        name: safe_name,
                        remote_id_or_path: String::new(),
                        size_bytes: sz,
                        modified_epoch_sec: report.synced_at_epoch_sec,
                        sha1,
                    },
                );
            }
            DocVaultSyncOp::DownloadRemoteToLocal {
                name,
                remote_id_or_path,
                is_conflict_lww,
            } => {
                let safe_name = sanitize_cache_file_name(&name);
                let bytes = cloud_download_bytes_with_source(
                    &source,
                    &secret,
                    &remote_id_or_path,
                    &safe_name,
                )
                .await?;
                let sha1 = sha1_hex_bytes(&bytes);
                let sz = bytes.len() as u64;
                let dest = local_vault.join(&safe_name);
                write_export_bytes(&dest, &bytes)?;
                report.downloaded_count += 1;
                if is_conflict_lww {
                    report.conflict_resolved_count += 1;
                }
                report.details.push(format!("↓ 已下载：{safe_name}"));
                final_manifest.entries.insert(
                    safe_name.clone(),
                    DocVaultSyncFileMeta {
                        name: safe_name,
                        remote_id_or_path,
                        size_bytes: sz,
                        modified_epoch_sec: report.synced_at_epoch_sec,
                        sha1,
                    },
                );
            }
            DocVaultSyncOp::SkipAlreadySynced { name } => {
                report.skipped_count += 1;
                if let Some(lm) = local_metas.iter().find(|m| m.name == name) {
                    final_manifest.entries.insert(name, lm.clone());
                }
            }
        }
    }

    if let Ok(manifest_bytes) = serde_json::to_vec_pretty(&final_manifest) {
        let local_manifest_path = local_vault.join(DOC_VAULT_MANIFEST_NAME);
        let _ = fs::write(&local_manifest_path, &manifest_bytes);
        let _ = cloud_upload_bytes_with_source(
            &source,
            &secret,
            &remote_vault,
            DOC_VAULT_MANIFEST_NAME,
            manifest_bytes,
        )
        .await;
    }

    Ok(report)
}
