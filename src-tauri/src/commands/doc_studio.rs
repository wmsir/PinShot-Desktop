use crate::commands::capture::normalize_local_image_path;
use crate::media_stream_server::build_safe_media_http_client;
use crate::state::{validate_export_target_path, AppState};
use base64::{engine::general_purpose::STANDARD as BASE64_STD, Engine as _};
use pinshot_core::doc_scanner::{
    apply_doc_scan_filter_rgba, apply_pdf_visual_edits_to_frames,
    apply_signature_and_watermark_rgba, apply_straddle_seal_across_pages_rgba,
    apply_visual_annotations_to_page_rgba, build_contract_diff_report_bytes,
    build_docx_from_pages, build_docx_from_pages_pro, build_filled_acroform_pdf,
    build_invoice_reimbursement_xlsx, build_pdf_from_jpegs, build_pptx_from_jpegs,
    build_pptx_from_pages, build_styled_docx_from_native_pdf, build_styled_pptx_from_native_pdf,
    build_styled_xlsx_from_native_pdf, build_translated_pdf_document, build_vcard_30,
    build_xlsx_from_table, clean_and_format_ocr_text, compose_id_card_a4_rgba,
    compose_mistake_practice_exam_pdf, compress_and_watermark_pdf_bytes,
    compute_document_sha256_hex, compute_myers_contract_diff, convert_office_to_pdf_bytes,
    crop_and_clean_exam_question_rgba, decrypt_pdf_14_bytes, decurve_book_page_rgba,
    detect_countable_objects_rgba, detect_document_quad_rgba, dewarp_curved_book_page_v18,
    encode_rgba_to_jpeg, encrypt_existing_pdf_bytes, erase_edge_fingers_rgba,
    evaluate_page_turn_auto_shutter, export_merged_tables_to_xlsx_v18,
    export_pdf_text_pages_to_rich_doc_v18, extract_business_card_fields, extract_docx_plain_text,
    extract_inline_figure_jpegs, extract_native_pdf_rich_pages, extract_structured_fields,
    extract_translatable_blocks_from_ocr_boxes, extract_translatable_blocks_from_rich_page,
    inspect_pdf_acroform_fields, inspect_pdf_security, md5_hex_bytes,
    merge_anti_glare_dual_shots_rgba, merge_pdfs_bytes, order_boxes_multi_column,
    parse_formula_text_to_item, parse_invoice_from_text, perspective_warp_rgba,
    recognize_math_chem_formulas, reconstruct_paragraphs, reconstruct_table_from_boxes,
    remove_edge_fingers_v18, render_counted_objects_proof_rgba, rotate_rgba_90_multiples,
    segment_exam_questions_from_boxes, sha1_hex_bytes, split_book_spread_rgba,
    split_pdf_by_range_bytes, table_to_csv_bytes, table_to_markdown,
    validate_and_summarize_invoices, AntiGlareMergeStats, BatchInvoiceReport, BookPageFrame,
    BusinessCardExtractResult, BusinessCardFields, ContractDiffReport, CountedObjectMarker,
    DocLayoutTranslationBlock, DocOcrLineBox, DocPoint, DocQuad, DocRecognizedTable, DocScanFilter,
    DocStructuredField, DocTranslatedBlockPair, ExamAnswerSpacing, FormulaRecognitionResult,
    IdCardLayoutKind, MergedXlsxModeV18, MistakeBankIndex, MistakeBankItem, ObjectCountPreset,
    ObjectCountResult, PageTurnShutterState, PageTurnShutterVerdict, ParsedInvoiceItem,
    PdfAcroFormField, PdfFormFillItem, PdfSecuritySummary, PdfStraddleSealSpec,
    PdfTranslationExportMode, PdfVisualPageEdit, PdfVisualPagePreview, PptxLayoutMode,
    RecognizedFormulaItem, SegmentedExamQuestion, MAX_DOC_EXPORT_PAGES,
};
use pinshot_core::media_sources::{
    build_aliyun_complete_upload_payload, build_aliyun_create_folder_payload,
    build_aliyun_create_upload_payload, build_aliyun_download_url_payload,
    build_aliyun_list_payload, build_baidu_chunk_upload_url, build_baidu_create_form,
    build_baidu_filemetas_url, build_baidu_list_url, build_baidu_precreate_form,
    build_cloud_oauth_authorize_url, build_drive115_download_payload, build_drive115_list_url,
    build_dropbox_download_arg_header, build_dropbox_list_payload, build_dropbox_upload_arg_header,
    build_emby_doc_items_url, build_emby_item_download_url, build_google_drive_download_url,
    build_google_drive_list_url, build_oauth_code_exchange_params,
    build_oauth_refresh_token_params, build_onedrive_children_url, build_onedrive_download_url,
    build_onedrive_upload_url, build_quark_download_payload, build_quark_list_url,
    build_tianyi_download_url, build_tianyi_list_url, classify_doc_cloud_category,
    generate_pkce_verifier_and_challenge, normalize_cloud_dir_path, normalize_smb_unc_path,
    parse_aliyun_create_upload_json, parse_aliyun_download_url_json, parse_aliyun_drive_info_json,
    parse_aliyun_file_list_json, parse_baidu_dlink_json, parse_baidu_file_list_json,
    parse_baidu_precreate_upload_id_json, parse_cloud_modified_epoch_sec,
    parse_drive115_download_url_json, parse_drive115_file_list_json, parse_dropbox_file_list_json,
    parse_emby_doc_items_json, parse_google_drive_file_list_json,
    parse_oauth_loopback_request_line, parse_oauth_token_response_json,
    parse_onedrive_file_list_json, parse_quark_download_url_json, parse_quark_file_list_json,
    parse_tianyi_download_url_json, parse_tianyi_file_list_json, parse_webdav_propfind_xml,
    percent_encode_query_component, plan_doc_vault_bidirectional_sync, CloudOAuthProvider,
    CloudOAuthTokenBundle, DocCloudEntry, DocVaultManifest, DocVaultSyncFileMeta, DocVaultSyncOp,
    MediaSourceConfig, MediaSourceKind, ALIYUN_OPENAPI_BASE, BAIDU_XPAN_BASE,
    DOC_VAULT_FOLDER_NAME, DOC_VAULT_MANIFEST_NAME, DOC_VAULT_REMOTE_DIR, DRIVE115_OPENAPI_BASE,
    DROPBOX_API_BASE, DROPBOX_CONTENT_BASE, GOOGLE_DRIVE_API_BASE, GOOGLE_DRIVE_UPLOAD_BASE,
    QUARK_OPENAPI_BASE,
};
use pinshot_core::{
    clean_cjk_ocr_spaces, is_safe_http_url, lowercase_extension, ImageExportFormat, APP_VERSION,
    DEFAULT_FWPT_AUTH_ISSUER, DEFAULT_FWPT_CLIENT_ID,
};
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
use tauri::{Manager, State};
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
                let rich_pages = extract_native_pdf_rich_pages(&bytes).unwrap_or_default();
                let has_any_native = rich_pages.iter().any(|rp| rp.has_native_glyphs);
                let pages = match extract_pdf_page_jpegs_or_render(&bytes) {
                    Ok(p) => p,
                    Err(e) if !has_any_native => return Err(format!("读取 PDF 页面失败：{e}")),
                    Err(_) => Vec::new(),
                };
                let pdf_texts = extract_pdf_text_pages(&bytes);

                if has_any_native {
                    let mut fallback_ocr_paragraphs: HashMap<usize, Vec<String>> = HashMap::new();
                    let mut fallback_ocr_tables: HashMap<usize, DocRecognizedTable> = HashMap::new();
                    let page_total = rich_pages.len().max(pages.len());

                    for idx in 0..page_total {
                        if rich_pages.get(idx).is_some_and(|rp| rp.has_native_glyphs) {
                            continue;
                        }
                        let mut page_text = String::new();
                        if let Some((jpg, _, _)) = pages.get(idx) {
                            if let Ok(decoded) = decode_image_bytes_pure_rust(
                                jpg,
                                Some("jpg"),
                                MAX_PHOTO_DECODE_DIMENSION,
                            ) {
                                let fid = format!("pdf_docx_fb_{}", idx + 1);
                                let (raw, boxes) = ocr_frame_to_line_boxes(
                                    &app_data_dir,
                                    &decoded.frame,
                                    &fid,
                                    &ocr_opts,
                                );
                                if let Some(tbl) = reconstruct_table_from_boxes(&boxes) {
                                    fallback_ocr_tables.insert(idx, tbl);
                                }
                                let (ordered, _) = order_boxes_multi_column(&boxes);
                                page_text = if ordered.is_empty() {
                                    raw
                                } else {
                                    reconstruct_paragraphs(&ordered)
                                };
                            }
                        }
                        if page_text.trim().is_empty() {
                            if let Some(t) = pdf_texts.get(idx) {
                                page_text = t.clone();
                            }
                        }
                        let cleaned = clean_and_format_ocr_text(&page_text);
                        if !cleaned.is_empty() {
                            let lines: Vec<String> = cleaned
                                .lines()
                                .map(str::trim)
                                .filter(|l| !l.is_empty())
                                .map(str::to_string)
                                .collect();
                            if !lines.is_empty() {
                                fallback_ocr_paragraphs.insert(idx, lines);
                            }
                        }
                    }

                    let refs: Vec<(&[u8], u32, u32)> = pages
                        .iter()
                        .map(|(b, w, h)| (b.as_slice(), *w, *h))
                        .collect();
                    let docx = build_styled_docx_from_native_pdf(
                        &stem,
                        &rich_pages,
                        &fallback_ocr_paragraphs,
                        &fallback_ocr_tables,
                        &refs,
                        include_images,
                    )?;
                    return write_export_bytes(&safe_target, &docx);
                }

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
                let rich_pages = extract_native_pdf_rich_pages(&bytes).unwrap_or_default();
                if let Some(native_xlsx_res) = build_styled_xlsx_from_native_pdf(&stem, &rich_pages)
                {
                    let xlsx = native_xlsx_res?;
                    return write_export_bytes(&safe_target, &xlsx);
                }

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
                let rich_pages = extract_native_pdf_rich_pages(&bytes).unwrap_or_default();
                let has_any_native = rich_pages.iter().any(|rp| rp.has_native_glyphs);
                let pages = match extract_pdf_page_jpegs_or_render(&bytes) {
                    Ok(p) => p,
                    Err(e) if !has_any_native => return Err(format!("读取 PDF 页面失败：{e}")),
                    Err(_) => Vec::new(),
                };
                let pdf_texts = extract_pdf_text_pages(&bytes);

                let slide_total = pages.len().max(rich_pages.len());
                let mut page_boxes: Vec<Vec<DocOcrLineBox>> = Vec::with_capacity(slide_total);
                for idx in 0..slide_total {
                    if mode == PptxLayoutMode::ImageOnly
                        || rich_pages.get(idx).is_some_and(|rp| rp.has_native_glyphs)
                    {
                        page_boxes.push(Vec::new());
                        continue;
                    }
                    let mut boxes = Vec::new();
                    if let Some((jpg, _, _)) = pages.get(idx) {
                        if let Ok(decoded) = decode_image_bytes_pure_rust(
                            jpg,
                            Some("jpg"),
                            MAX_PHOTO_DECODE_DIMENSION,
                        ) {
                            let fid = format!("pdf_pptx_{}", idx + 1);
                            let (_, ocr_b) = ocr_frame_to_line_boxes(
                                &app_data_dir,
                                &decoded.frame,
                                &fid,
                                &ocr_opts,
                            );
                            boxes = ocr_b;
                        }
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
                let pptx = if has_any_native {
                    build_styled_pptx_from_native_pdf(&stem, &rich_pages, &refs, &page_boxes, mode)?
                } else {
                    build_pptx_from_pages(&stem, &refs, &page_boxes, mode)?
                };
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
                let rich_pages = extract_native_pdf_rich_pages(&bytes).unwrap_or_default();
                let has_any_native = rich_pages.iter().any(|rp| rp.has_native_glyphs);
                let pages = match extract_pdf_page_jpegs_or_render(&bytes) {
                    Ok(p) => p,
                    Err(e) if !has_any_native => return Err(format!("读取 PDF 页面失败：{e}")),
                    Err(_) => Vec::new(),
                };
                let pdf_texts = extract_pdf_text_pages(&bytes);

                let mut md = format!("# {stem}\n\n");
                let page_total = pages.len().max(rich_pages.len());
                for idx in 0..page_total {
                    if page_total > 1 {
                        md.push_str(&format!("## 第 {} 页\n\n", idx + 1));
                    }
                    if let Some(rp) = rich_pages.get(idx).filter(|p| p.has_native_glyphs) {
                        for para in &rp.paragraphs {
                            let prefix = match para.heading_level {
                                1 => "## ",
                                2 => "### ",
                                _ => "",
                            };
                            let mut line = String::from(prefix);
                            for run in &para.runs {
                                if let Some(ref uri) = run.uri {
                                    line.push_str(&format!("[{}]({uri})", run.text));
                                } else {
                                    line.push_str(&run.text);
                                }
                            }
                            if !line.trim().is_empty() {
                                md.push_str(line.trim());
                                md.push_str("\n\n");
                            }
                        }
                        for tbl in &rp.vector_tables {
                            let tbl_md = table_to_markdown(tbl);
                            if !tbl_md.is_empty() {
                                md.push_str(&tbl_md);
                                md.push_str("\n\n");
                            }
                        }
                        continue;
                    }

                    let mut page_text = String::new();
                    let mut page_tbl_md = String::new();
                    if let Some((jpg, _, _)) = pages.get(idx) {
                        if let Ok(decoded) = decode_image_bytes_pure_rust(
                            jpg,
                            Some("jpg"),
                            MAX_PHOTO_DECODE_DIMENSION,
                        ) {
                            let fid = format!("pdf_md_{}", idx + 1);
                            let (raw, boxes) = ocr_frame_to_line_boxes(
                                &app_data_dir,
                                &decoded.frame,
                                &fid,
                                &ocr_opts,
                            );
                            if let Some(tbl) = reconstruct_table_from_boxes(&boxes) {
                                page_tbl_md = table_to_markdown(&tbl);
                            }
                            page_text = if boxes.is_empty() {
                                raw
                            } else {
                                reconstruct_paragraphs(&boxes)
                            };
                        }
                    }
                    if page_text.trim().is_empty() {
                        if let Some(t) = pdf_texts.get(idx) {
                            page_text = t.clone();
                        }
                    }
                    let cleaned = clean_and_format_ocr_text(&page_text);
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
            "docx"
                | "xlsx"
                | "pptx"
                | "doc"
                | "xls"
                | "ppt"
                | "wps"
                | "et"
                | "dps"
                | "rtf"
                | "epub"
                | "html"
                | "htm"
                | "xhtml"
                | "md"
                | "markdown"
                | "txt"
                | "csv"
        ) {
            return Err(format!(
                "暂不支持转换 `.{ext}` 文件，支持 Word/Excel/PPT/WPS/RTF/EPUB/HTML/Markdown/文本等格式"
            ));
        }
        let pdf_bytes = if matches!(
            ext.as_str(),
            "docx" | "xlsx" | "pptx" | "doc" | "xls" | "ppt" | "wps" | "et" | "dps" | "rtf"
        ) {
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
    is_code_exchange: bool,
) -> Result<CloudOAuthTokenBundle, String> {
    let client = shared_doc_openapi_client()?;
    let endpoint = if is_code_exchange {
        provider.code_exchange_endpoint()
    } else {
        provider.token_endpoint()
    };
    let resp = if matches!(
        provider,
        CloudOAuthProvider::AliyunDrive | CloudOAuthProvider::QuarkDrive
    ) {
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
                            false,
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
    let source_opt = state
        .media_sources
        .lock()
        .map_err(|_| "media sources lock poisoned".to_string())?
        .iter()
        .find(|s| s.id == source_id)
        .cloned();
    let source_kind = source_opt
        .as_ref()
        .map(|s| s.kind)
        .unwrap_or(MediaSourceKind::AliyunDrive);

    let oauth_provider = CloudOAuthProvider::from_str_or_kind(&provider, source_kind)
        .or_else(|| source_opt.as_ref().and_then(CloudOAuthProvider::from_source_config))
        .ok_or_else(|| {
            "网页一键授权支持阿里云盘、百度网盘、OneDrive、夸克网盘、天翼云盘、115 网盘、Google Drive 与 Dropbox".to_string()
        })?;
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
        true,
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

fn is_quark_openapi_source(source: &MediaSourceConfig) -> bool {
    let ep = source.endpoint.trim().to_ascii_lowercase();
    if ep.contains("quark.cn") {
        return true;
    }
    (source.kind == MediaSourceKind::QuarkDrive || source.preset_id == "quark_drive")
        && ep.is_empty()
}

fn is_tianyi_openapi_source(source: &MediaSourceConfig) -> bool {
    let ep = source.endpoint.trim().to_ascii_lowercase();
    if ep.contains("cloud.189.cn") || ep.contains("e.189.cn") {
        return true;
    }
    source.preset_id == "tianyi_cloud" && ep.is_empty()
}

fn is_drive115_openapi_source(source: &MediaSourceConfig) -> bool {
    let ep = source.endpoint.trim().to_ascii_lowercase();
    if ep.contains("115.com") {
        return true;
    }
    source.preset_id == "drive115" && ep.is_empty()
}

fn is_google_drive_source(source: &MediaSourceConfig) -> bool {
    let ep = source.endpoint.trim().to_ascii_lowercase();
    if ep.contains("googleapis.com") {
        return true;
    }
    source.preset_id == "google_drive" && ep.is_empty()
}

fn is_dropbox_source(source: &MediaSourceConfig) -> bool {
    let ep = source.endpoint.trim().to_ascii_lowercase();
    if ep.contains("dropboxapi.com") || ep.contains("dropbox.com") {
        return true;
    }
    source.preset_id == "dropbox" && ep.is_empty()
}

fn resolve_local_or_smb_base_path(source: &MediaSourceConfig) -> Result<PathBuf, String> {
    let ep = source.endpoint.trim();
    if source.kind == MediaSourceKind::Smb {
        let unc = normalize_smb_unc_path(ep)?;
        Ok(PathBuf::from(unc))
    } else {
        Ok(PathBuf::from(ep))
    }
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
        let ep = source.endpoint.trim();
        if !ep.starts_with("http://") && !ep.starts_with("https://") {
            return Err("媒体服务器地址必须为有效的 http:// 或 https:// 地址".to_string());
        }
        let parent = (effective_dir != "/" && !effective_dir.trim().is_empty())
            .then_some(effective_dir);
        let url = build_emby_doc_items_url(ep, &source.username, parent, 200);
        let client = shared_doc_lan_http_client();
        let mut req = client.get(&url);
        if !secret.trim().is_empty() && !has_crlf(secret) {
            req = req.header("X-Emby-Token", secret.trim());
        }
        let resp = req
            .send()
            .await
            .map_err(|e| format!("浏览媒体服务器文档目录失败: {e}"))?;
        let status = resp.status();
        let raw = String::from_utf8_lossy(&read_bounded_bytes(resp, MAX_CLOUD_JSON_BYTES).await?)
            .into_owned();
        if !status.is_success() {
            return Err(format!("媒体服务器目录接口返回 HTTP {status}"));
        }
        return parse_emby_doc_items_json(&source.id, ep, &raw);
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

    // 3b. Quark Drive OpenAPI
    if is_quark_openapi_source(source) {
        if secret.trim().is_empty() || has_crlf(secret) {
            return Err("请先完成夸克网盘授权或填写有效的访问令牌".to_string());
        }
        let client = shared_doc_openapi_client()?;
        let url = build_quark_list_url(effective_dir, 200);
        let mut req = client.get(&url).header("Referer", "https://pan.quark.cn/");
        if secret.contains('=') {
            req = req.header("Cookie", secret.trim());
        } else {
            req = req.header("Authorization", format!("Bearer {}", secret.trim()));
        }
        let resp = req
            .send()
            .await
            .map_err(|e| format!("浏览夸克网盘目录失败: {e}"))?;
        let status = resp.status();
        let raw = String::from_utf8_lossy(&read_bounded_bytes(resp, MAX_CLOUD_JSON_BYTES).await?)
            .into_owned();
        if !status.is_success() {
            return Err(format!("夸克网盘目录接口返回 HTTP {status}"));
        }
        return parse_quark_file_list_json(&source.id, &raw);
    }

    // 3c. Tianyi Cloud OpenAPI
    if is_tianyi_openapi_source(source) {
        if secret.trim().is_empty() || has_crlf(secret) {
            return Err("请先完成天翼云盘授权或填写有效的访问令牌".to_string());
        }
        let client = shared_doc_openapi_client()?;
        let url = build_tianyi_list_url(effective_dir, 200);
        let resp = client
            .get(&url)
            .header("Authorization", format!("Bearer {}", secret.trim()))
            .header("Accept", "application/json;charset=UTF-8")
            .send()
            .await
            .map_err(|e| format!("浏览天翼云盘目录失败: {e}"))?;
        let status = resp.status();
        let raw = String::from_utf8_lossy(&read_bounded_bytes(resp, MAX_CLOUD_JSON_BYTES).await?)
            .into_owned();
        if !status.is_success() {
            return Err(format!("天翼云盘目录接口返回 HTTP {status}"));
        }
        return parse_tianyi_file_list_json(&source.id, &raw);
    }

    // 3d. 115 Drive OpenAPI
    if is_drive115_openapi_source(source) {
        if secret.trim().is_empty() || has_crlf(secret) {
            return Err("请先完成 115 网盘授权或填写有效的访问令牌".to_string());
        }
        let client = shared_doc_openapi_client()?;
        let url = build_drive115_list_url(effective_dir, 200);
        let resp = client
            .get(&url)
            .header("Authorization", format!("Bearer {}", secret.trim()))
            .send()
            .await
            .map_err(|e| format!("浏览 115 网盘目录失败: {e}"))?;
        let status = resp.status();
        let raw = String::from_utf8_lossy(&read_bounded_bytes(resp, MAX_CLOUD_JSON_BYTES).await?)
            .into_owned();
        if !status.is_success() {
            return Err(format!("115 网盘目录接口返回 HTTP {status}"));
        }
        return parse_drive115_file_list_json(&source.id, &raw);
    }

    // 3e. Google Drive API v3
    if is_google_drive_source(source) {
        if secret.trim().is_empty() || has_crlf(secret) {
            return Err("请先完成 Google Drive 授权或填写有效的访问令牌".to_string());
        }
        let client = shared_doc_openapi_client()?;
        let url = build_google_drive_list_url(effective_dir, 200);
        let resp = client
            .get(&url)
            .header("Authorization", format!("Bearer {}", secret.trim()))
            .send()
            .await
            .map_err(|e| format!("浏览 Google Drive 目录失败: {e}"))?;
        let status = resp.status();
        let raw = String::from_utf8_lossy(&read_bounded_bytes(resp, MAX_CLOUD_JSON_BYTES).await?)
            .into_owned();
        if !status.is_success() {
            return Err(format!("Google Drive 目录接口返回 HTTP {status}"));
        }
        return parse_google_drive_file_list_json(&source.id, &raw);
    }

    // 3f. Dropbox API v2
    if is_dropbox_source(source) {
        if secret.trim().is_empty() || has_crlf(secret) {
            return Err("请先完成 Dropbox 授权或填写有效的访问令牌".to_string());
        }
        let client = shared_doc_openapi_client()?;
        let payload = build_dropbox_list_payload(effective_dir);
        let resp = client
            .post(format!("{DROPBOX_API_BASE}/files/list_folder"))
            .header("Authorization", format!("Bearer {}", secret.trim()))
            .json(&payload)
            .send()
            .await
            .map_err(|e| format!("浏览 Dropbox 目录失败: {e}"))?;
        let status = resp.status();
        if status.as_u16() == 409 {
            return Ok(Vec::new());
        }
        let raw = String::from_utf8_lossy(&read_bounded_bytes(resp, MAX_CLOUD_JSON_BYTES).await?)
            .into_owned();
        if !status.is_success() {
            return Err(format!("Dropbox 目录接口返回 HTTP {status}"));
        }
        return parse_dropbox_file_list_json(&source.id, &raw);
    }

    // 4. Local Folder / SMB / Local Synced Cloud Folder
    let ep = source.endpoint.trim();
    if matches!(source.kind, MediaSourceKind::LocalFolder | MediaSourceKind::Smb)
        || (!ep.starts_with("http://") && !ep.starts_with("https://"))
    {
        let base = resolve_local_or_smb_base_path(source)?;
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
    if matches!(source.kind, MediaSourceKind::Emby | MediaSourceKind::Jellyfin) {
        let ep = source.endpoint.trim();
        let dl_url = build_emby_item_download_url(ep, remote_path);
        let client = shared_doc_lan_http_client();
        let mut req = client.get(&dl_url);
        if !secret.trim().is_empty() && !has_crlf(secret) {
            req = req.header("X-Emby-Token", secret.trim());
        }
        let resp = req
            .send()
            .await
            .map_err(|e| format!("从媒体服务器下载文档失败: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("媒体服务器文档下载返回 HTTP {}", resp.status()));
        }
        return read_bounded_bytes(resp, MAX_CLOUD_FILE_BYTES).await;
    }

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

    if is_quark_openapi_source(source) {
        if secret.trim().is_empty() || has_crlf(secret) {
            return Err("缺少有效的夸克网盘访问令牌".to_string());
        }
        let client = shared_doc_openapi_client()?;
        let payload = build_quark_download_payload(remote_path);
        let mut req = client
            .post(format!("{QUARK_OPENAPI_BASE}/file/download?pr=ucpro&fr=pc"))
            .header("Referer", "https://pan.quark.cn/")
            .json(&payload);
        if secret.contains('=') {
            req = req.header("Cookie", secret.trim());
        } else {
            req = req.header("Authorization", format!("Bearer {}", secret.trim()));
        }
        let resp = req
            .send()
            .await
            .map_err(|e| format!("获取夸克网盘下载直链失败: {e}"))?;
        let raw =
            String::from_utf8_lossy(&read_bounded_bytes(resp, 1024 * 1024).await?).into_owned();
        let dl_url = parse_quark_download_url_json(&raw)?;
        let mut dl_req = client.get(&dl_url).header("Referer", "https://pan.quark.cn/");
        if secret.contains('=') {
            dl_req = dl_req.header("Cookie", secret.trim());
        }
        let file_resp = dl_req
            .send()
            .await
            .map_err(|e| format!("下载夸克网盘文件失败: {e}"))?;
        if !file_resp.status().is_success() {
            return Err(format!("夸克网盘下载返回 HTTP {}", file_resp.status()));
        }
        return read_bounded_bytes(file_resp, MAX_CLOUD_FILE_BYTES).await;
    }

    if is_tianyi_openapi_source(source) {
        if secret.trim().is_empty() || has_crlf(secret) {
            return Err("缺少有效的天翼云盘访问令牌".to_string());
        }
        let client = shared_doc_openapi_client()?;
        let meta_url = build_tianyi_download_url(remote_path);
        let resp = client
            .get(&meta_url)
            .header("Authorization", format!("Bearer {}", secret.trim()))
            .header("Accept", "application/json;charset=UTF-8")
            .send()
            .await
            .map_err(|e| format!("获取天翼云盘下载直链失败: {e}"))?;
        let raw =
            String::from_utf8_lossy(&read_bounded_bytes(resp, 1024 * 1024).await?).into_owned();
        let dl_url = parse_tianyi_download_url_json(&raw)?;
        let file_resp = client
            .get(&dl_url)
            .send()
            .await
            .map_err(|e| format!("下载天翼云盘文件失败: {e}"))?;
        if !file_resp.status().is_success() {
            return Err(format!("天翼云盘下载返回 HTTP {}", file_resp.status()));
        }
        return read_bounded_bytes(file_resp, MAX_CLOUD_FILE_BYTES).await;
    }

    if is_drive115_openapi_source(source) {
        if secret.trim().is_empty() || has_crlf(secret) {
            return Err("缺少有效的 115 网盘访问令牌".to_string());
        }
        let client = shared_doc_openapi_client()?;
        let payload = build_drive115_download_payload(remote_path);
        let resp = client
            .post(format!("{DRIVE115_OPENAPI_BASE}/ufile/downurl"))
            .header("Authorization", format!("Bearer {}", secret.trim()))
            .json(&payload)
            .send()
            .await
            .map_err(|e| format!("获取 115 网盘下载直链失败: {e}"))?;
        let raw =
            String::from_utf8_lossy(&read_bounded_bytes(resp, 1024 * 1024).await?).into_owned();
        let dl_url = parse_drive115_download_url_json(&raw)?;
        let file_resp = client
            .get(&dl_url)
            .send()
            .await
            .map_err(|e| format!("下载 115 网盘文件失败: {e}"))?;
        if !file_resp.status().is_success() {
            return Err(format!("115 网盘下载返回 HTTP {}", file_resp.status()));
        }
        return read_bounded_bytes(file_resp, MAX_CLOUD_FILE_BYTES).await;
    }

    if is_google_drive_source(source) {
        if secret.trim().is_empty() || has_crlf(secret) {
            return Err("缺少有效的 Google Drive 访问令牌".to_string());
        }
        let client = shared_doc_openapi_client()?;
        let url = build_google_drive_download_url(remote_path);
        let resp = client
            .get(&url)
            .header("Authorization", format!("Bearer {}", secret.trim()))
            .send()
            .await
            .map_err(|e| format!("下载 Google Drive 文件失败: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Google Drive 下载返回 HTTP {}", resp.status()));
        }
        return read_bounded_bytes(resp, MAX_CLOUD_FILE_BYTES).await;
    }

    if is_dropbox_source(source) {
        if secret.trim().is_empty() || has_crlf(secret) {
            return Err("缺少有效的 Dropbox 访问令牌".to_string());
        }
        let client = shared_doc_openapi_client()?;
        let arg = build_dropbox_download_arg_header(remote_path);
        let resp = client
            .post(format!("{DROPBOX_CONTENT_BASE}/files/download"))
            .header("Authorization", format!("Bearer {}", secret.trim()))
            .header("Dropbox-API-Arg", arg)
            .send()
            .await
            .map_err(|e| format!("下载 Dropbox 文件失败: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Dropbox 下载返回 HTTP {}", resp.status()));
        }
        return read_bounded_bytes(resp, MAX_CLOUD_FILE_BYTES).await;
    }

    let ep = source.endpoint.trim();
    if matches!(source.kind, MediaSourceKind::LocalFolder | MediaSourceKind::Smb)
        || (!ep.starts_with("http://") && !ep.starts_with("https://"))
    {
        let base = resolve_local_or_smb_base_path(source)?;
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

    if matches!(source.kind, MediaSourceKind::Emby | MediaSourceKind::Jellyfin) {
        return Err("媒体服务器仅支持文档浏览与下载，暂不支持直接上传文件".to_string());
    }

    if is_google_drive_source(source) {
        if secret.trim().is_empty() || has_crlf(secret) {
            return Err("缺少有效的 Google Drive 访问令牌".to_string());
        }
        let client = shared_doc_openapi_client()?;
        let parent = remote_dir.trim();
        let meta = if parent.is_empty() || parent == "/" || parent == "root" {
            serde_json::json!({ "name": file_name })
        } else {
            serde_json::json!({ "name": file_name, "parents": [parent] })
        };
        let boundary = "pinshot_gdrive_v18_boundary";
        let mut body = Vec::with_capacity(file_bytes.len() + 512);
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{}\r\n--{boundary}\r\nContent-Type: application/octet-stream\r\n\r\n",
                meta
            )
            .as_bytes(),
        );
        body.extend_from_slice(&file_bytes);
        body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
        let resp = client
            .post(format!("{GOOGLE_DRIVE_UPLOAD_BASE}/files?uploadType=multipart"))
            .header("Authorization", format!("Bearer {}", secret.trim()))
            .header(
                "Content-Type",
                format!("multipart/related; boundary={boundary}"),
            )
            .body(body)
            .send()
            .await
            .map_err(|e| format!("上传至 Google Drive 失败: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Google Drive 上传返回 HTTP {}", resp.status()));
        }
        return Ok(format!("已成功上传至 Google Drive：{file_name}"));
    }

    if is_dropbox_source(source) {
        if secret.trim().is_empty() || has_crlf(secret) {
            return Err("缺少有效的 Dropbox 访问令牌".to_string());
        }
        let client = shared_doc_openapi_client()?;
        let arg = build_dropbox_upload_arg_header(remote_dir, file_name);
        let resp = client
            .post(format!("{DROPBOX_CONTENT_BASE}/files/upload"))
            .header("Authorization", format!("Bearer {}", secret.trim()))
            .header("Dropbox-API-Arg", arg)
            .header("Content-Type", "application/octet-stream")
            .body(file_bytes)
            .send()
            .await
            .map_err(|e| format!("上传至 Dropbox 失败: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Dropbox 上传返回 HTTP {}", resp.status()));
        }
        return Ok(format!("已成功上传至 Dropbox：{file_name}"));
    }

    if is_quark_openapi_source(source)
        || is_tianyi_openapi_source(source)
        || is_drive115_openapi_source(source)
    {
        return Err(
            "该网盘直连模式当前仅支持目录浏览与高速下载；如需回传文件，请改用 WebDAV 网关或本地同步目录"
                .to_string(),
        );
    }

    let ep = source.endpoint.trim();
    if matches!(source.kind, MediaSourceKind::LocalFolder | MediaSourceKind::Smb)
        || (!ep.starts_with("http://") && !ep.starts_with("https://"))
    {
        let base = resolve_local_or_smb_base_path(source)?;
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

    if is_onedrive_graph_source(source) || is_dropbox_source(source) {
        return Ok(DOC_VAULT_REMOTE_DIR.to_string());
    }

    if is_google_drive_source(source) {
        let root_items = cloud_list_dir_with_source(source, secret, "root").await?;
        if let Some(found) = root_items
            .into_iter()
            .find(|e| e.is_dir && e.name == DOC_VAULT_FOLDER_NAME)
        {
            return Ok(found.id);
        }
        let client = shared_doc_openapi_client()?;
        let resp = client
            .post(format!("{GOOGLE_DRIVE_API_BASE}/files"))
            .header("Authorization", format!("Bearer {}", secret.trim()))
            .json(&serde_json::json!({
                "name": DOC_VAULT_FOLDER_NAME,
                "mimeType": "application/vnd.google-apps.folder",
            }))
            .send()
            .await
            .map_err(|e| format!("创建 Google Drive 文档保险箱目录失败: {e}"))?;
        let raw =
            String::from_utf8_lossy(&read_bounded_bytes(resp, 1024 * 1024).await?).into_owned();
        let val: serde_json::Value = serde_json::from_str(&raw).unwrap_or_default();
        if let Some(fid) = val
            .get("id")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
        {
            return Ok(fid.to_string());
        }
        return Err("未能创建或定位 Google Drive 文档同步目录".to_string());
    }

    let ep = source.endpoint.trim();
    if matches!(source.kind, MediaSourceKind::LocalFolder | MediaSourceKind::Smb)
        || (!ep.starts_with("http://") && !ep.starts_with("https://"))
    {
        let base = resolve_local_or_smb_base_path(source)?;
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

// =============================================================================
// Items 11–17 Ultimate Deep Parity & Official OneID Personal Cloud Vault
// =============================================================================

const MAX_ONEID_VAULT_FILE_BYTES: u64 = 25 * 1024 * 1024;
const VAULT_SUPPORTED_SYNC_EXTS: &[&str] = &[
    "pdf", "docx", "xlsx", "pptx", "png", "jpg", "jpeg", "webp", "txt", "vcf",
];

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct PersonalVaultQuotaResponse {
    pub ok: bool,
    pub account_logged_in: bool,
    pub account_name: String,
    pub account_email: String,
    pub is_pro: bool,
    pub used_bytes: u64,
    pub quota_bytes: u64,
    pub max_upload_bytes: u64,
    pub item_count: usize,
    pub trash_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct PersonalVaultItem {
    pub id: String,
    pub name: String,
    pub folder_path: String,
    pub mime_type: String,
    pub ext: String,
    pub size_bytes: u64,
    pub sha256: String,
    pub created_at: u64,
    pub updated_at: u64,
    pub trashed_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct PersonalVaultListResponse {
    pub ok: bool,
    pub folder: String,
    pub folders: Vec<String>,
    pub items: Vec<PersonalVaultItem>,
    pub used_bytes: u64,
    pub quota_bytes: u64,
    pub item_count: usize,
    pub trash_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct PersonalVaultMkdirResponse {
    pub ok: bool,
    pub folder_path: String,
    pub folders: Vec<String>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct PersonalVaultUploadApiEnvelope {
    ok: bool,
    item: Option<PersonalVaultItem>,
    error: Option<String>,
}

#[derive(Deserialize, Default)]
struct OneIdVaultTokenRefreshResponse {
    access_token: Option<String>,
    refresh_token: Option<String>,
    expires_in: Option<u64>,
}

fn shared_oneid_vault_http_client() -> Result<&'static reqwest::Client, String> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .connect_timeout(std::time::Duration::from_secs(15))
                .timeout(std::time::Duration::from_secs(90))
                .redirect(reqwest::redirect::Policy::none())
                .user_agent(format!("PinShot-Desktop/{APP_VERSION}"))
                .build()
                .map_err(|e| format!("初始化个人云空间连接失败: {e}"))
        })
        .as_ref()
        .map_err(Clone::clone)
}

async fn parse_vault_json_response<T: serde::de::DeserializeOwned>(
    resp: reqwest::Response,
    max_bytes: usize,
    action_label: &str,
) -> Result<T, String> {
    let status = resp.status();
    let raw = read_bounded_bytes(resp, max_bytes).await?;
    if !status.is_success() {
        if let Ok(val) = serde_json::from_slice::<serde_json::Value>(&raw) {
            if let Some(err_msg) = val
                .get("error")
                .or_else(|| val.get("message"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                return Err(err_msg.to_string());
            }
        }
        let snippet: String = String::from_utf8_lossy(&raw)
            .chars()
            .filter(|c| !c.is_control())
            .take(120)
            .collect();
        if snippet.trim().is_empty() {
            return Err(format!("{action_label}失败（HTTP {status}）"));
        }
        return Err(format!("{action_label}失败（HTTP {status}）：{}", snippet.trim()));
    }
    serde_json::from_slice::<T>(&raw)
        .map_err(|e| format!("解析{action_label}响应数据失败: {e}"))
}

async fn resolve_oneid_vault_context(
    app: &tauri::AppHandle,
) -> Result<(String, crate::state::StoredFwptAccountSession, bool), String> {
    let app_bg = app.clone();
    let (server_url, session_opt, is_pro) = tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let url = st.effective_license_server_url();
        let sess = st.load_fwpt_account_session();
        let pro = st.resolve_entitlement_status().is_pro;
        (url, sess, pro)
    })
    .await
    .map_err(|e| format!("读取通行证状态异常: {e}"))?;

    if !is_safe_http_url(&server_url) {
        return Err("个人云空间服务地址必须使用安全的 http:// 或 https:// 协议".to_string());
    }
    let mut session = session_opt
        .filter(|s| !s.access_token.trim().is_empty())
        .ok_or_else(|| "请先登录官方通行证账号，登录即用免配置个人云空间".to_string())?;

    let now_ms = now_epoch_ms();
    if session.expires_at > 0
        && now_ms.saturating_add(60_000) >= session.expires_at
        && !session.refresh_token.trim().is_empty()
    {
        let client = shared_oneid_vault_http_client()?;
        let token_ep = format!("{}/token", DEFAULT_FWPT_AUTH_ISSUER.trim_end_matches('/'));
        let payload = serde_json::json!({
            "grant_type": "refresh_token",
            "client_id": DEFAULT_FWPT_CLIENT_ID,
            "refresh_token": session.refresh_token,
        });
        if let Ok(resp) = client.post(token_ep).json(&payload).send().await {
            if resp.status().is_success() {
                if let Ok(raw) = read_bounded_bytes(resp, 512 * 1024).await {
                    if let Ok(parsed) =
                        serde_json::from_slice::<OneIdVaultTokenRefreshResponse>(&raw)
                    {
                        if let Some(new_acc) = parsed
                            .access_token
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                        {
                            session.access_token = new_acc;
                            if let Some(new_ref) = parsed
                                .refresh_token
                                .map(|s| s.trim().to_string())
                                .filter(|s| !s.is_empty())
                            {
                                session.refresh_token = new_ref;
                            }
                            session.expires_at = now_epoch_ms()
                                .saturating_add(parsed.expires_in.unwrap_or(3600) * 1000);
                            let saved_copy = session.clone();
                            let app_save = app.clone();
                            let _ = tauri::async_runtime::spawn_blocking(move || {
                                let _ = app_save
                                    .state::<AppState>()
                                    .save_fwpt_account_session(&saved_copy);
                            })
                            .await;
                        }
                    }
                }
            }
        }
    }

    Ok((server_url.trim_end_matches('/').to_string(), session, is_pro))
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PersonalVaultClientSession {
    pub logged_in: bool,
    pub server_url: String,
    pub access_token: String,
    pub account_name: String,
    pub account_email: String,
    pub is_pro: bool,
}

#[tauri::command]
pub async fn doc_vault_get_client_session(
    app: tauri::AppHandle,
) -> Result<PersonalVaultClientSession, String> {
    match resolve_oneid_vault_context(&app).await {
        Ok((base_url, session, is_pro)) => Ok(PersonalVaultClientSession {
            logged_in: true,
            server_url: base_url,
            access_token: session.access_token,
            account_name: session.name,
            account_email: session.email,
            is_pro,
        }),
        Err(_) => Ok(PersonalVaultClientSession {
            logged_in: false,
            server_url: "https://fwpt.cn/pinshot-api".to_string(),
            ..Default::default()
        }),
    }
}

#[tauri::command]
pub async fn doc_vault_get_quota(
    app: tauri::AppHandle,
) -> Result<PersonalVaultQuotaResponse, String> {
    let (base_url, session, local_is_pro) = match resolve_oneid_vault_context(&app).await {
        Ok(ctx) => ctx,
        Err(_) => {
            return Ok(PersonalVaultQuotaResponse {
                ok: true,
                account_logged_in: false,
                quota_bytes: 500 * 1024 * 1024,
                max_upload_bytes: MAX_ONEID_VAULT_FILE_BYTES,
                ..Default::default()
            });
        }
    };

    let client = shared_oneid_vault_http_client()?;
    let resp = client
        .get(format!("{base_url}/api/v1/vault/quota"))
        .bearer_auth(&session.access_token)
        .send()
        .await
        .map_err(|e| format!("查询个人云空间配额失败: {e}"))?;

    let mut quota: PersonalVaultQuotaResponse =
        parse_vault_json_response(resp, 512 * 1024, "查询个人云空间配额").await?;
    quota.account_logged_in = true;
    quota.account_name = session.name;
    quota.account_email = session.email;
    if local_is_pro {
        quota.is_pro = true;
    }
    if quota.max_upload_bytes == 0 {
        quota.max_upload_bytes = MAX_ONEID_VAULT_FILE_BYTES;
    }
    Ok(quota)
}

#[tauri::command]
pub async fn doc_vault_list(
    app: tauri::AppHandle,
    folder: Option<String>,
    include_trash: Option<bool>,
) -> Result<PersonalVaultListResponse, String> {
    let (base_url, session, _) = resolve_oneid_vault_context(&app).await?;
    let clean_folder = folder
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("/");
    let trash_flag = if include_trash.unwrap_or(false) {
        "1"
    } else {
        "0"
    };
    let url = format!(
        "{base_url}/api/v1/vault/list?folder={}&includeTrash={trash_flag}",
        percent_encode_query_component(clean_folder)
    );
    let client = shared_oneid_vault_http_client()?;
    let resp = client
        .get(url)
        .bearer_auth(&session.access_token)
        .send()
        .await
        .map_err(|e| format!("获取个人云空间文件列表失败: {e}"))?;
    parse_vault_json_response(resp, MAX_CLOUD_JSON_BYTES, "获取个人云空间列表").await
}

#[tauri::command]
pub async fn doc_vault_mkdir(
    app: tauri::AppHandle,
    folder_path: String,
) -> Result<PersonalVaultMkdirResponse, String> {
    let trimmed = folder_path.trim();
    if trimmed.is_empty() || trimmed == "/" {
        return Err("请输入有效的云空间文件夹名称".to_string());
    }
    let (base_url, session, _) = resolve_oneid_vault_context(&app).await?;
    let client = shared_oneid_vault_http_client()?;
    let resp = client
        .post(format!("{base_url}/api/v1/vault/mkdir"))
        .bearer_auth(&session.access_token)
        .json(&serde_json::json!({ "folderPath": trimmed }))
        .send()
        .await
        .map_err(|e| format!("创建云空间文件夹失败: {e}"))?;
    parse_vault_json_response(resp, 512 * 1024, "创建云空间文件夹").await
}

async fn upload_bytes_to_oneid_vault(
    base_url: &str,
    access_token: &str,
    folder_path: &str,
    file_name: &str,
    file_bytes: &[u8],
) -> Result<PersonalVaultItem, String> {
    let client = shared_oneid_vault_http_client()?;
    let payload = serde_json::json!({
        "fileName": file_name,
        "folderPath": folder_path,
        "dataBase64": BASE64_STD.encode(file_bytes),
    });
    let resp = client
        .post(format!("{base_url}/api/v1/vault/upload"))
        .bearer_auth(access_token)
        .json(&payload)
        .send()
        .await
        .map_err(|e| format!("上传文档至个人云空间失败: {e}"))?;
    let env: PersonalVaultUploadApiEnvelope =
        parse_vault_json_response(resp, 1024 * 1024, "上传个人云空间文档").await?;
    if !env.ok {
        return Err(env
            .error
            .unwrap_or_else(|| "个人云空间未确认上传成功".to_string()));
    }
    env.item
        .ok_or_else(|| "个人云空间未返回上传文档信息".to_string())
}

async fn download_bytes_from_oneid_vault(
    base_url: &str,
    access_token: &str,
    item_id: &str,
) -> Result<Vec<u8>, String> {
    let clean_id: String = item_id
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        .take(80)
        .collect();
    if clean_id.is_empty() {
        return Err("无效的云空间文档标识".to_string());
    }
    let client = shared_oneid_vault_http_client()?;
    let resp = client
        .get(format!("{base_url}/api/v1/vault/download/{clean_id}"))
        .bearer_auth(access_token)
        .send()
        .await
        .map_err(|e| format!("从个人云空间下载文档失败: {e}"))?;
    let status = resp.status();
    let bytes = read_bounded_bytes(resp, (MAX_ONEID_VAULT_FILE_BYTES as usize) + 1024).await?;
    if !status.is_success() {
        if let Ok(val) = serde_json::from_slice::<serde_json::Value>(&bytes) {
            if let Some(msg) = val.get("error").and_then(|v| v.as_str()) {
                return Err(msg.to_string());
            }
        }
        return Err(format!("下载云空间文档失败（HTTP {status}）"));
    }
    Ok(bytes)
}

#[tauri::command]
pub async fn doc_vault_upload_file(
    app: tauri::AppHandle,
    local_path: String,
    folder_path: Option<String>,
) -> Result<PersonalVaultItem, String> {
    let (base_url, session, _) = resolve_oneid_vault_context(&app).await?;
    let target_folder = folder_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("/")
        .to_string();

    let (file_name, file_bytes) = tauri::async_runtime::spawn_blocking(move || {
        let pb = PathBuf::from(local_path.trim());
        let meta =
            fs::metadata(&pb).map_err(|_| format!("待上传文件不存在：{}", pb.display()))?;
        if !meta.is_file() {
            return Err("所选上传路径不是有效文件".to_string());
        }
        if meta.len() == 0 {
            return Err("不能上传空白文件".to_string());
        }
        if meta.len() > MAX_ONEID_VAULT_FILE_BYTES {
            return Err("单个云空间文档最大支持 25 MB".to_string());
        }
        let fname = pb
            .file_name()
            .and_then(|s| s.to_str())
            .map(sanitize_cache_file_name)
            .unwrap_or_else(|| "document.pdf".to_string());
        let ext = lowercase_extension(&fname);
        if !VAULT_SUPPORTED_SYNC_EXTS.contains(&ext.as_str()) {
            return Err(format!(
                "个人云空间支持上传 PDF、Word、Excel、PPT、常见图片、TXT 与 VCF 名片（当前 `.{ext}`）"
            ));
        }
        let bytes = fs::read(&pb).map_err(|e| format!("读取本地文件失败: {e}"))?;
        Ok::<(String, Vec<u8>), String>((fname, bytes))
    })
    .await
    .map_err(|e| format!("读取上传文件线程异常: {e}"))??;

    upload_bytes_to_oneid_vault(
        &base_url,
        &session.access_token,
        &target_folder,
        &file_name,
        &file_bytes,
    )
    .await
}

#[tauri::command]
pub async fn doc_vault_download_file(
    app: tauri::AppHandle,
    item_id: String,
    file_name: String,
    target_path: Option<String>,
) -> Result<String, String> {
    let (base_url, session, _) = resolve_oneid_vault_context(&app).await?;
    let safe_name = sanitize_cache_file_name(&file_name);
    let ext = lowercase_extension(&safe_name);

    let dest_path = if let Some(tp) = target_path.as_deref().map(str::trim).filter(|s| !s.is_empty())
    {
        if !ext.is_empty() && VAULT_SUPPORTED_SYNC_EXTS.contains(&ext.as_str()) {
            validate_standalone_export_path(tp, VAULT_SUPPORTED_SYNC_EXTS)?
        } else {
            validate_standalone_export_path(tp, &["pdf", "docx", "xlsx", "pptx", "png", "jpg", "jpeg", "webp", "txt", "vcf"])?
        }
    } else {
        let app_dir = app.state::<AppState>().app_data_dir.clone();
        app_dir.join("doc_cloud_cache").join(format!(
            "{}_{}",
            &uuid::Uuid::new_v4().simple().to_string()[..8],
            safe_name
        ))
    };

    let bytes = download_bytes_from_oneid_vault(&base_url, &session.access_token, &item_id).await?;
    tauri::async_runtime::spawn_blocking(move || write_export_bytes(&dest_path, &bytes))
        .await
        .map_err(|e| format!("写入云空间下载文件线程异常: {e}"))?
}

#[tauri::command]
pub async fn doc_vault_trash_action(
    app: tauri::AppHandle,
    item_id: String,
    action: String,
) -> Result<serde_json::Value, String> {
    let clean_id: String = item_id
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        .take(80)
        .collect();
    if clean_id.is_empty() {
        return Err("无效的云空间文档标识".to_string());
    }
    let (base_url, session, _) = resolve_oneid_vault_context(&app).await?;
    let client = shared_oneid_vault_http_client()?;
    let act = action.trim().to_ascii_lowercase();
    let req = match act.as_str() {
        "trash" => client.post(format!("{base_url}/api/v1/vault/trash/{clean_id}")),
        "restore" => client.post(format!("{base_url}/api/v1/vault/restore/{clean_id}")),
        "purge" | "delete" => client.delete(format!("{base_url}/api/v1/vault/purge/{clean_id}")),
        _ => return Err(format!("不支持的云空间回收站操作：{action}")),
    };
    let resp = req
        .bearer_auth(&session.access_token)
        .send()
        .await
        .map_err(|e| format!("执行云空间文件操作失败: {e}"))?;
    parse_vault_json_response(resp, 512 * 1024, "云空间回收站操作").await
}

#[tauri::command]
pub async fn doc_vault_sync_local_folder(
    app: tauri::AppHandle,
    local_dir: Option<String>,
    remote_folder: Option<String>,
) -> Result<DocVaultSyncReport, String> {
    let (base_url, session, _) = resolve_oneid_vault_context(&app).await?;
    let default_vault_dir = app
        .state::<AppState>()
        .app_data_dir
        .join(DOC_VAULT_FOLDER_NAME);
    let local_vault = match local_dir.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(custom) => validate_export_directory_path(custom)?,
        None => default_vault_dir,
    };
    if !local_vault.exists() {
        fs::create_dir_all(&local_vault)
            .map_err(|e| format!("创建本地云同步目录失败: {e}"))?;
    }

    let remote_dir = remote_folder
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("/扫描归档")
        .to_string();

    if remote_dir != "/" {
        let client = shared_oneid_vault_http_client()?;
        let _ = client
            .post(format!("{base_url}/api/v1/vault/mkdir"))
            .bearer_auth(&session.access_token)
            .json(&serde_json::json!({ "folderPath": &remote_dir }))
            .send()
            .await;
    }

    let list_res = doc_vault_list(app.clone(), Some(remote_dir.clone()), Some(false)).await?;
    let mut remote_by_name: HashMap<String, PersonalVaultItem> = HashMap::new();
    for item in list_res.items {
        if item.trashed_at > 0 {
            continue;
        }
        remote_by_name
            .entry(item.name.clone())
            .and_modify(|existing| {
                if item.updated_at > existing.updated_at {
                    *existing = item.clone();
                }
            })
            .or_insert(item);
    }

    let local_scan_dir = local_vault.clone();
    let local_files = tauri::async_runtime::spawn_blocking(move || {
        let mut found: Vec<(String, PathBuf, u64, String)> = Vec::new();
        let rd =
            fs::read_dir(&local_scan_dir).map_err(|e| format!("扫描本地同步目录失败: {e}"))?;
        for entry in rd.flatten() {
            let p = entry.path();
            if !p.is_file() {
                continue;
            }
            let raw_name = entry.file_name().to_string_lossy().into_owned();
            if raw_name.starts_with('.') || raw_name == DOC_VAULT_MANIFEST_NAME {
                continue;
            }
            let ext = lowercase_extension(&raw_name);
            if !VAULT_SUPPORTED_SYNC_EXTS.contains(&ext.as_str()) {
                continue;
            }
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.len() == 0 || meta.len() > MAX_ONEID_VAULT_FILE_BYTES {
                continue;
            }
            let mtime_ms = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            if let Ok(bytes) = fs::read(&p) {
                let sha = compute_document_sha256_hex(&bytes);
                found.push((sanitize_cache_file_name(&raw_name), p, mtime_ms, sha));
            }
        }
        Ok::<Vec<(String, PathBuf, u64, String)>, String>(found)
    })
    .await
    .map_err(|e| format!("扫描本地同步目录线程异常: {e}"))??;

    let mut report = DocVaultSyncReport {
        local_vault_dir: local_vault.to_string_lossy().into_owned(),
        remote_vault_dir: remote_dir.clone(),
        synced_at_epoch_sec: now_epoch_ms() / 1000,
        ..Default::default()
    };

    let mut seen_names: std::collections::HashSet<String> = std::collections::HashSet::new();
    for (name, path, local_mtime_ms, local_sha) in &local_files {
        seen_names.insert(name.clone());
        if let Some(rem) = remote_by_name.get(name) {
            if rem.sha256.eq_ignore_ascii_case(local_sha) {
                report.skipped_count += 1;
                continue;
            }
            if *local_mtime_ms >= rem.updated_at {
                let bytes = fs::read(path).map_err(|e| format!("读取本地文件失败: {e}"))?;
                upload_bytes_to_oneid_vault(
                    &base_url,
                    &session.access_token,
                    &remote_dir,
                    name,
                    &bytes,
                )
                .await?;
                let _ = doc_vault_trash_action(app.clone(), rem.id.clone(), "trash".to_string()).await;
                report.uploaded_count += 1;
                report.conflict_resolved_count += 1;
                report.details.push(format!("↑ 更新云端：{name}"));
            } else {
                let bytes =
                    download_bytes_from_oneid_vault(&base_url, &session.access_token, &rem.id)
                        .await?;
                let dest = local_vault.join(name);
                write_export_bytes(&dest, &bytes)?;
                report.downloaded_count += 1;
                report.conflict_resolved_count += 1;
                report.details.push(format!("↓ 拉取较新云端版本：{name}"));
            }
        } else {
            let bytes = fs::read(path).map_err(|e| format!("读取本地文件失败: {e}"))?;
            upload_bytes_to_oneid_vault(
                &base_url,
                &session.access_token,
                &remote_dir,
                name,
                &bytes,
            )
            .await?;
            report.uploaded_count += 1;
            report.details.push(format!("↑ 已上传：{name}"));
        }
    }

    for (name, rem) in &remote_by_name {
        if seen_names.contains(name) {
            continue;
        }
        let bytes =
            download_bytes_from_oneid_vault(&base_url, &session.access_token, &rem.id).await?;
        let safe_name = sanitize_cache_file_name(name);
        let dest = local_vault.join(&safe_name);
        write_export_bytes(&dest, &bytes)?;
        report.downloaded_count += 1;
        report.details.push(format!("↓ 已下载：{safe_name}"));
    }

    Ok(report)
}

// -----------------------------------------------------------------------------
// Item 11 — Exam Paper Auto-Segmentation, Mistake Bank & Practice A4 PDF
// -----------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractedExamQuestionCard {
    pub index: usize,
    pub question_number: String,
    pub subject_guess: String,
    pub preview_text: String,
    pub full_text: String,
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub frame_id: String,
    pub crop_width: u32,
    pub crop_height: u32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveMistakeItemRequest {
    pub id: Option<String>,
    pub source_file_path: Option<String>,
    pub frame_id: Option<String>,
    pub bounds: Option<[f32; 4]>,
    pub erase_handwriting: Option<bool>,
    pub title: String,
    pub subject: String,
    pub question_number: String,
    pub ocr_text: String,
    pub note_or_answer: String,
    pub mastery: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComposeMistakeExamRequest {
    pub item_ids: Vec<String>,
    pub paper_title: String,
    pub subject_header: String,
    pub answer_spacing: String,
    pub include_answer_key: bool,
    pub target_path: String,
}

fn mistake_bank_root_dir(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join("mistake_bank")
}

fn clean_mistake_item_id(raw: &str) -> String {
    raw.trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        .take(48)
        .collect()
}

fn load_mistake_bank_index(app_data_dir: &Path) -> MistakeBankIndex {
    let idx_path = mistake_bank_root_dir(app_data_dir).join("index.json");
    fs::read_to_string(&idx_path)
        .ok()
        .and_then(|s| serde_json::from_str::<MistakeBankIndex>(&s).ok())
        .unwrap_or(MistakeBankIndex {
            version: 1,
            items: Vec::new(),
        })
}

fn save_mistake_bank_index(app_data_dir: &Path, index: &MistakeBankIndex) -> Result<(), String> {
    let root = mistake_bank_root_dir(app_data_dir);
    fs::create_dir_all(&root).map_err(|e| format!("创建错题本目录失败: {e}"))?;
    let idx_path = root.join("index.json");
    let tmp_path = root.join("index.json.tmp");
    let bytes =
        serde_json::to_vec_pretty(index).map_err(|e| format!("序列化错题本索引失败: {e}"))?;
    fs::write(&tmp_path, &bytes).map_err(|e| format!("写入错题本索引临时文件失败: {e}"))?;
    if fs::rename(&tmp_path, &idx_path).is_err() {
        fs::write(&idx_path, &bytes).map_err(|e| format!("更新错题本索引失败: {e}"))?;
        let _ = fs::remove_file(&tmp_path);
    }
    Ok(())
}

#[tauri::command]
pub async fn doc_extract_exam_questions(
    state: State<'_, AppState>,
    file_path: String,
    erase_handwriting: Option<bool>,
) -> Result<Vec<ExtractedExamQuestionCard>, String> {
    let app_data_dir = state.app_data_dir.clone();
    let ocr_opts = state.default_ocr_options();
    let do_erase = erase_handwriting.unwrap_or(true);

    let segmented_crops = tauri::async_runtime::spawn_blocking(move || {
        let src = decode_doc_source_frame(&file_path)?;
        let (raw, mut boxes) =
            ocr_frame_to_line_boxes(&app_data_dir, &src, "exam_seg", &ocr_opts);
        if boxes.is_empty() && !raw.trim().is_empty() {
            boxes = synthetic_line_boxes_from_text(&raw);
        }
        let mut questions = segment_exam_questions_from_boxes(&boxes);
        if questions.is_empty() {
            questions.push(SegmentedExamQuestion {
                index: 1,
                question_number: "1".to_string(),
                subject_guess: "综合".to_string(),
                preview_text: if raw.trim().is_empty() {
                    "整页题目图像".to_string()
                } else {
                    raw.chars().take(80).collect()
                },
                full_text: raw,
                left: 0.03,
                top: 0.03,
                right: 0.97,
                bottom: 0.97,
            });
        }

        let mut out = Vec::with_capacity(questions.len());
        for q in questions.into_iter().take(40) {
            let (rgba, cw, ch) = crop_and_clean_exam_question_rgba(
                &src.rgba,
                src.width,
                src.height,
                (q.left, q.top, q.right, q.bottom),
                do_erase,
            )?;
            let rf = RgbaFrame::new(cw, ch, rgba).map_err(|e| e.to_string())?;
            out.push((q, rf));
        }
        Ok::<Vec<(SegmentedExamQuestion, RgbaFrame)>, String>(out)
    })
    .await
    .map_err(|e| format!("试卷自动切题线程异常: {e}"))??;

    let mut cards = Vec::with_capacity(segmented_crops.len());
    for (q, rf) in segmented_crops {
        let (frame_id, crop_width, crop_height) =
            insert_frame_and_prewarm(&state, rf, "examcrop")?;
        cards.push(ExtractedExamQuestionCard {
            index: q.index,
            question_number: q.question_number,
            subject_guess: q.subject_guess,
            preview_text: q.preview_text,
            full_text: q.full_text,
            left: q.left,
            top: q.top,
            right: q.right,
            bottom: q.bottom,
            frame_id,
            crop_width,
            crop_height,
        });
    }
    Ok(cards)
}

#[tauri::command]
pub async fn doc_list_mistake_bank(
    state: State<'_, AppState>,
    subject: Option<String>,
) -> Result<Vec<MistakeBankItem>, String> {
    let app_data_dir = state.app_data_dir.clone();
    let subj_filter = subject
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "all" && *s != "全部")
        .map(str::to_string);

    let loaded = tauri::async_runtime::spawn_blocking(move || {
        let root = mistake_bank_root_dir(&app_data_dir);
        let idx = load_mistake_bank_index(&app_data_dir);
        let mut pairs: Vec<(MistakeBankItem, Option<RgbaFrame>)> = Vec::new();
        for item in idx.items {
            if let Some(ref sf) = subj_filter {
                if !item.subject.eq_ignore_ascii_case(sf) {
                    continue;
                }
            }
            let crop_path = root.join(&item.image_rel_path);
            let decoded = fs::read(&crop_path)
                .ok()
                .and_then(|jpg| {
                    decode_image_bytes_pure_rust(&jpg, Some("jpg"), MAX_PHOTO_DECODE_DIMENSION).ok()
                })
                .map(|d| d.frame);
            pairs.push((item, decoded));
        }
        pairs
    })
    .await
    .map_err(|e| format!("读取错题本列表线程异常: {e}"))?;

    let mut out = Vec::with_capacity(loaded.len());
    for (mut item, frame_opt) in loaded {
        let already_in_mem = !item.preview_frame_id.is_empty()
            && state
                .frames
                .lock()
                .ok()
                .and_then(|s| s.get(&item.preview_frame_id))
                .is_some();
        if !already_in_mem {
            if let Some(rf) = frame_opt {
                if let Ok((fid, w, h)) = insert_frame_and_prewarm(&state, rf, "mistake") {
                    item.preview_frame_id = fid;
                    item.image_width = w;
                    item.image_height = h;
                }
            }
        }
        out.push(item);
    }
    Ok(out)
}

#[tauri::command]
pub async fn doc_save_mistake_item(
    state: State<'_, AppState>,
    request: SaveMistakeItemRequest,
) -> Result<MistakeBankItem, String> {
    let app_data_dir = state.app_data_dir.clone();
    let frame_from_store = request
        .frame_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|fid| state.load_frame_or_history(fid));

    let (saved_item, new_preview_frame) = tauri::async_runtime::spawn_blocking(move || {
        let root = mistake_bank_root_dir(&app_data_dir);
        let crops_dir = root.join("crops");
        fs::create_dir_all(&crops_dir).map_err(|e| format!("创建错题切片目录失败: {e}"))?;

        let mut index = load_mistake_bank_index(&app_data_dir);
        let now_ms = now_epoch_ms();
        let requested_id = request
            .id
            .as_deref()
            .map(clean_mistake_item_id)
            .filter(|s| !s.is_empty());

        // Metadata-only update on an existing mistake item
        if frame_from_store.is_none()
            && request
                .source_file_path
                .as_deref()
                .unwrap_or("")
                .trim()
                .is_empty()
        {
            if let Some(ref target_id) = requested_id {
                if let Some(existing) = index.items.iter_mut().find(|it| it.id == *target_id) {
                    existing.title = request.title.trim().to_string();
                    if !request.subject.trim().is_empty() {
                        existing.subject = request.subject.trim().to_string();
                    }
                    if !request.question_number.trim().is_empty() {
                        existing.question_number = request.question_number.trim().to_string();
                    }
                    existing.ocr_text = request.ocr_text.trim().to_string();
                    existing.note_or_answer = request.note_or_answer.trim().to_string();
                    if let Some(ref m) = request.mastery {
                        if !m.trim().is_empty() {
                            existing.mastery = m.trim().to_string();
                        }
                    }
                    existing.updated_at = now_ms;
                    let cloned = existing.clone();
                    save_mistake_bank_index(&app_data_dir, &index)?;
                    return Ok::<(MistakeBankItem, Option<RgbaFrame>), String>((cloned, None));
                }
            }
        }

        let target_frame: RgbaFrame = if let Some(rf) = frame_from_store {
            (*rf).clone()
        } else if let Some(src_path) = request
            .source_file_path
            .as_ref()
            .filter(|s| !s.trim().is_empty())
        {
            let src = decode_doc_source_frame(src_path)?;
            let bounds = request.bounds.unwrap_or([0.0, 0.0, 1.0, 1.0]);
            let (rgba, cw, ch) = crop_and_clean_exam_question_rgba(
                &src.rgba,
                src.width,
                src.height,
                (bounds[0], bounds[1], bounds[2], bounds[3]),
                request.erase_handwriting.unwrap_or(true),
            )?;
            RgbaFrame::new(cw, ch, rgba).map_err(|e| e.to_string())?
        } else {
            return Err("请先切题或选择错题图像后再存入错题本".to_string());
        };

        let item_id = requested_id.unwrap_or_else(|| {
            format!("mk_{}", &uuid::Uuid::new_v4().simple().to_string()[..12])
        });
        let rel_path = format!("crops/{item_id}.jpg");
        let jpg_bytes = encode_rgba_to_jpeg(
            &target_frame.rgba,
            target_frame.width,
            target_frame.height,
            90,
        )?;
        fs::write(root.join(&rel_path), &jpg_bytes)
            .map_err(|e| format!("保存错题高清题面失败: {e}"))?;

        let clean_subj = if request.subject.trim().is_empty() {
            "综合".to_string()
        } else {
            request.subject.trim().to_string()
        };
        let clean_title = if request.title.trim().is_empty() {
            let snip: String = request
                .ocr_text
                .trim()
                .replace('\n', " ")
                .chars()
                .take(28)
                .collect();
            if snip.is_empty() {
                format!("{clean_subj}错题 {}", request.question_number.trim())
            } else {
                snip
            }
        } else {
            request.title.trim().to_string()
        };

        let created_at = index
            .items
            .iter()
            .find(|it| it.id == item_id)
            .map(|it| it.created_at)
            .unwrap_or(now_ms);
        index.items.retain(|it| it.id != item_id);

        let new_item = MistakeBankItem {
            id: item_id,
            title: clean_title,
            subject: clean_subj,
            question_number: if request.question_number.trim().is_empty() {
                "1".to_string()
            } else {
                request.question_number.trim().to_string()
            },
            ocr_text: request.ocr_text.trim().to_string(),
            note_or_answer: request.note_or_answer.trim().to_string(),
            mastery: request
                .mastery
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("unmastered")
                .to_string(),
            image_rel_path: rel_path,
            image_width: target_frame.width,
            image_height: target_frame.height,
            created_at,
            updated_at: now_ms,
            preview_frame_id: String::new(),
        };
        index.items.insert(0, new_item.clone());
        save_mistake_bank_index(&app_data_dir, &index)?;
        Ok::<(MistakeBankItem, Option<RgbaFrame>), String>((new_item, Some(target_frame)))
    })
    .await
    .map_err(|e| format!("保存错题记录线程异常: {e}"))??;

    let mut out = saved_item;
    if let Some(rf) = new_preview_frame {
        let (fid, _, _) = insert_frame_and_prewarm(&state, rf, "mistake")?;
        out.preview_frame_id = fid;
    }
    Ok(out)
}

#[tauri::command]
pub async fn doc_delete_mistake_item(
    state: State<'_, AppState>,
    item_id: String,
) -> Result<bool, String> {
    let clean_id = clean_mistake_item_id(&item_id);
    if clean_id.is_empty() {
        return Err("无效的错题标识".to_string());
    }
    let app_data_dir = state.app_data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let root = mistake_bank_root_dir(&app_data_dir);
        let mut index = load_mistake_bank_index(&app_data_dir);
        let prev_len = index.items.len();
        let mut removed_rel = Vec::new();
        index.items.retain(|it| {
            if it.id == clean_id {
                removed_rel.push(it.image_rel_path.clone());
                false
            } else {
                true
            }
        });
        if index.items.len() != prev_len {
            save_mistake_bank_index(&app_data_dir, &index)?;
            for rel in removed_rel {
                if rel.starts_with("crops/") && !rel.contains("..") {
                    let _ = fs::remove_file(root.join(rel));
                }
            }
            Ok::<bool, String>(true)
        } else {
            Ok(false)
        }
    })
    .await
    .map_err(|e| format!("删除错题记录线程异常: {e}"))?
}

#[tauri::command]
pub async fn doc_compose_mistake_exam_pdf(
    state: State<'_, AppState>,
    request: ComposeMistakeExamRequest,
) -> Result<String, String> {
    if request.item_ids.is_empty() {
        return Err("请至少勾选 1 道错题后再排版导出练习卷".to_string());
    }
    let safe_target = validate_standalone_export_path(&request.target_path, &["pdf"])?;
    let app_data_dir = state.app_data_dir.clone();
    let spacing = ExamAnswerSpacing::from_str_lossy(&request.answer_spacing);

    tauri::async_runtime::spawn_blocking(move || {
        let root = mistake_bank_root_dir(&app_data_dir);
        let index = load_mistake_bank_index(&app_data_dir);
        let by_id: HashMap<&str, &MistakeBankItem> =
            index.items.iter().map(|it| (it.id.as_str(), it)).collect();

        let mut selected: Vec<(MistakeBankItem, Vec<u8>, u32, u32)> = Vec::new();
        for raw_id in request.item_ids.iter().take(MAX_DOC_EXPORT_PAGES) {
            let cid = clean_mistake_item_id(raw_id);
            if let Some(&item) = by_id.get(cid.as_str()) {
                let jpg = if item.image_rel_path.starts_with("crops/")
                    && !item.image_rel_path.contains("..")
                {
                    fs::read(root.join(&item.image_rel_path)).unwrap_or_default()
                } else {
                    Vec::new()
                };
                selected.push((
                    item.clone(),
                    jpg,
                    item.image_width.max(100),
                    item.image_height.max(60),
                ));
            }
        }
        if selected.is_empty() {
            return Err("未在错题本中找到所选错题，请刷新列表后重试".to_string());
        }
        let pdf_bytes = compose_mistake_practice_exam_pdf(
            &request.paper_title,
            &request.subject_header,
            &selected,
            spacing,
            request.include_answer_key,
        )?;
        write_export_bytes(&safe_target, &pdf_bytes)
    })
    .await
    .map_err(|e| format!("排版导出错题练习卷线程异常: {e}"))?
}

// -----------------------------------------------------------------------------
// Item 12 — Plastic ID Dual-Shot Anti-Glare Fusion Command
// -----------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AntiGlareMergeResponse {
    pub frame_id: String,
    pub width: u32,
    pub height: u32,
    pub stats: AntiGlareMergeStats,
    pub saved_path: String,
}

#[tauri::command]
pub async fn doc_merge_anti_glare_shots(
    state: State<'_, AppState>,
    shot_a_path: String,
    shot_b_path: String,
    target_path: Option<String>,
) -> Result<AntiGlareMergeResponse, String> {
    let safe_target = match target_path.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(tp) => Some(validate_standalone_export_path(tp, &["png", "jpg", "jpeg"])?),
        None => None,
    };

    let (merged_frame, stats, saved_path) = tauri::async_runtime::spawn_blocking(move || {
        let frame_a = decode_doc_source_frame(&shot_a_path)?;
        let frame_b = decode_doc_source_frame(&shot_b_path)?;
        let (rgba, mw, mh, merge_stats) = merge_anti_glare_dual_shots_rgba(
            &frame_a.rgba,
            frame_a.width,
            frame_a.height,
            &frame_b.rgba,
            frame_b.width,
            frame_b.height,
        )?;
        let rf = RgbaFrame::new(mw, mh, rgba).map_err(|e| e.to_string())?;
        let saved = if let Some(dest) = safe_target {
            let ext = lowercase_extension(&dest.to_string_lossy());
            let fmt = if ext == "jpg" || ext == "jpeg" {
                ImageExportFormat::Jpeg
            } else {
                ImageExportFormat::Png
            };
            let encoded = encode_rgba_image(&rf, fmt, 94)
                .map_err(|e| format!("编码去反光证件图失败: {e}"))?;
            write_export_bytes(&dest, &encoded)?
        } else {
            String::new()
        };
        Ok::<(RgbaFrame, AntiGlareMergeStats, String), String>((rf, merge_stats, saved))
    })
    .await
    .map_err(|e| format!("塑封证件双拍去反光合成线程异常: {e}"))??;

    let (frame_id, width, height) = insert_frame_and_prewarm(&state, merged_frame, "antiglare")?;
    Ok(AntiGlareMergeResponse {
        frame_id,
        width,
        height,
        stats,
        saved_path,
    })
}

// -----------------------------------------------------------------------------
// Item 13 — Full-Document PDF / Batch Scan Layout & Bilingual Translation
// -----------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocTranslatePdfRequest {
    pub pdf_path: Option<String>,
    pub image_paths: Option<Vec<String>>,
    pub password: Option<String>,
    pub target_lang: String,
    pub export_mode: String,
    pub target_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocTranslatePdfResponse {
    pub saved_path: String,
    pub page_count: usize,
    pub translated_block_count: usize,
    pub provider_label: String,
    pub export_mode: String,
    pub preview_pairs: Vec<DocTranslatedBlockPair>,
}

#[tauri::command]
pub async fn doc_translate_pdf_document(
    app: tauri::AppHandle,
    request: DocTranslatePdfRequest,
) -> Result<DocTranslatePdfResponse, String> {
    let safe_target = validate_standalone_export_path(&request.target_path, &["pdf"])?;
    let mode = PdfTranslationExportMode::from_str_lossy(&request.export_mode);
    let target_lang = if request.target_lang.trim().is_empty() {
        "zh-CN".to_string()
    } else {
        request.target_lang.trim().to_string()
    };

    let app_ctx = app.clone();
    let (app_data_dir, ocr_opts, trans_cfg, trans_secret) =
        tauri::async_runtime::spawn_blocking(move || {
            let st = app_ctx.state::<AppState>();
            let dir = st.app_data_dir.clone();
            let opts = st.default_ocr_options();
            let cfg = st
                .settings
                .lock()
                .map(|s| s.translation_config.clone())
                .unwrap_or_default();
            let sec = st.load_translation_secret().unwrap_or_default();
            (dir, opts, cfg, sec)
        })
        .await
        .map_err(|e| format!("读取文档翻译配置异常: {e}"))?;

    let pdf_opt = request
        .pdf_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let img_list = request.image_paths.unwrap_or_default();
    let pwd_opt = request.password.clone();

    let (page_jpegs, page_dims_pt, mut layout_blocks) =
        tauri::async_runtime::spawn_blocking(move || {
            if let Some(ref p_path) = pdf_opt {
                let bytes = load_unlocked_pdf_bytes(p_path, pwd_opt.as_deref())?;
                let rich_pages = extract_native_pdf_rich_pages(&bytes).unwrap_or_default();
                let rendered = extract_pdf_page_jpegs_or_render(&bytes)
                    .map_err(|e| format!("渲染待翻译 PDF 页面失败：{e}"))?;
                let pdf_texts = extract_pdf_text_pages(&bytes);

                let mut jpegs = Vec::with_capacity(rendered.len());
                let mut dims = Vec::with_capacity(rendered.len());
                let mut blocks = Vec::new();

                for (idx, (jpg, iw, ih)) in rendered.into_iter().take(40).enumerate() {
                    let aspect = (ih.max(1) as f32) / (iw.max(1) as f32);
                    let fallback_pt = (595.28, (595.28 * aspect).clamp(320.0, 1400.0));
                    let (pw, ph) = rich_pages
                        .get(idx)
                        .map(|rp| (rp.width_pt, rp.height_pt))
                        .unwrap_or(fallback_pt);
                    dims.push((pw, ph));

                    let mut page_blks = rich_pages
                        .get(idx)
                        .filter(|rp| rp.has_native_glyphs)
                        .map(extract_translatable_blocks_from_rich_page)
                        .unwrap_or_default();

                    if page_blks.is_empty() {
                        if let Ok(dec) = decode_image_bytes_pure_rust(
                            &jpg,
                            Some("jpg"),
                            MAX_PHOTO_DECODE_DIMENSION,
                        ) {
                            let fid = format!("pdf_tr_{}", idx + 1);
                            let (_, ocr_b) = ocr_frame_to_line_boxes(
                                &app_data_dir,
                                &dec.frame,
                                &fid,
                                &ocr_opts,
                            );
                            page_blks = extract_translatable_blocks_from_ocr_boxes(idx, &ocr_b);
                        }
                    }
                    if page_blks.is_empty() {
                        if let Some(txt) = pdf_texts.get(idx).filter(|s| !s.trim().is_empty()) {
                            let syn = synthetic_line_boxes_from_text(txt);
                            page_blks = extract_translatable_blocks_from_ocr_boxes(idx, &syn);
                        }
                    }
                    blocks.extend(page_blks);
                    jpegs.push((jpg, iw, ih));
                }
                Ok::<
                    (
                        Vec<(Vec<u8>, u32, u32)>,
                        Vec<(f32, f32)>,
                        Vec<DocLayoutTranslationBlock>,
                    ),
                    String,
                >((jpegs, dims, blocks))
            } else if !img_list.is_empty() {
                let mut jpegs = Vec::with_capacity(img_list.len());
                let mut dims = Vec::with_capacity(img_list.len());
                let mut blocks = Vec::new();
                for (idx, img_p) in img_list.iter().take(40).enumerate() {
                    let frame = decode_doc_source_frame(img_p)?;
                    let fid = format!("img_tr_{}", idx + 1);
                    let (raw, mut ocr_b) =
                        ocr_frame_to_line_boxes(&app_data_dir, &frame, &fid, &ocr_opts);
                    if ocr_b.is_empty() && !raw.trim().is_empty() {
                        ocr_b = synthetic_line_boxes_from_text(&raw);
                    }
                    blocks.extend(extract_translatable_blocks_from_ocr_boxes(idx, &ocr_b));
                    let aspect = (frame.height.max(1) as f32) / (frame.width.max(1) as f32);
                    dims.push((595.28, (595.28 * aspect).clamp(320.0, 1400.0)));
                    let jpg = encode_rgba_to_jpeg(&frame.rgba, frame.width, frame.height, 88)?;
                    jpegs.push((jpg, frame.width, frame.height));
                }
                Ok((jpegs, dims, blocks))
            } else {
                Err("请先选择一份 PDF 文档或多张扫描件图片进行全文版式翻译".to_string())
            }
        })
        .await
        .map_err(|e| format!("解析待翻译文档版式线程异常: {e}"))??;

    if layout_blocks.is_empty() {
        return Err("未在文档页面中提取到可翻译的文本段落".to_string());
    }

    let mut provider_label = String::from("双语版式翻译");
    let mut tr_map: HashMap<String, String> = HashMap::with_capacity(layout_blocks.len());

    for chunk in layout_blocks.chunks(24) {
        let inputs: Vec<(String, String)> = chunk
            .iter()
            .map(|b| {
                let clipped: String = b.source_text.trim().chars().take(1200).collect();
                (b.id.clone(), clipped)
            })
            .filter(|(_, s)| !s.is_empty())
            .collect();
        if inputs.is_empty() {
            continue;
        }
        let (translated_items, label) =
            crate::commands::translate::translate_cues_with_zero_config_fallback(
                &trans_cfg,
                &trans_secret,
                &inputs,
                &target_lang,
            )
            .await?;
        provider_label = label;
        for item in translated_items {
            tr_map.insert(item.id, item.translated_text);
        }
    }

    let mut translated_block_count = 0usize;
    let mut preview_pairs = Vec::new();
    for blk in &mut layout_blocks {
        let tr = tr_map
            .remove(&blk.id)
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| blk.source_text.clone());
        blk.translated_text = tr.clone();
        translated_block_count += 1;
        if preview_pairs.len() < 60 {
            preview_pairs.push(DocTranslatedBlockPair {
                page_number: blk.page_index + 1,
                source_text: blk.source_text.clone(),
                translated_text: tr,
            });
        }
    }

    let page_count = page_jpegs.len();
    let target_lang_clone = target_lang.clone();
    let saved_path = tauri::async_runtime::spawn_blocking(move || {
        let refs: Vec<(&[u8], u32, u32)> = page_jpegs
            .iter()
            .map(|(b, w, h)| (b.as_slice(), *w, *h))
            .collect();
        let pdf_out = build_translated_pdf_document(
            &refs,
            &page_dims_pt,
            &layout_blocks,
            mode,
            &target_lang_clone,
        )?;
        write_export_bytes(&safe_target, &pdf_out)
    })
    .await
    .map_err(|e| format!("合成双语对照 PDF 线程异常: {e}"))??;

    Ok(DocTranslatePdfResponse {
        saved_path,
        page_count,
        translated_block_count,
        provider_label,
        export_mode: match mode {
            PdfTranslationExportMode::InPlace => "inPlace".to_string(),
            PdfTranslationExportMode::BilingualSideBySide => "bilingualSideBySide".to_string(),
        },
        preview_pairs,
    })
}

// -----------------------------------------------------------------------------
// Item 14 — Multi-Page Contract Straddle Seal & AcroForm Inspector / Filler
// -----------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfStraddleVisualEditRequest {
    pub pdf_path: String,
    pub password: Option<String>,
    pub edits: Option<Vec<PdfVisualPageEdit>>,
    pub straddle_seal: Option<PdfStraddleSealSpec>,
    pub watermark_text: Option<String>,
    pub add_tamper_seal: Option<bool>,
    pub target_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfStraddleVisualEditResponse {
    pub saved_path: String,
    pub page_count: usize,
    pub straddle_applied: bool,
    pub sha256_digest: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfFillFormsRequest {
    pub pdf_path: String,
    pub password: Option<String>,
    pub updates: Vec<PdfFormFillItem>,
    pub add_tamper_seal: bool,
    pub target_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfFillFormsResponse {
    pub saved_path: String,
    pub filled_count: usize,
    pub sha256_digest: String,
}

#[tauri::command]
pub async fn doc_pdf_stamp_straddle_seal(
    request: PdfStraddleVisualEditRequest,
) -> Result<PdfStraddleVisualEditResponse, String> {
    let safe_target = validate_standalone_export_path(&request.target_path, &["pdf"])?;
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = load_unlocked_pdf_bytes(&request.pdf_path, request.password.as_deref())?;
        let page_jpegs = extract_pdf_page_jpegs_or_render(&bytes)
            .map_err(|e| format!("读取 PDF 源页面失败：{e}"))?;
        let mut source_frames: Vec<BookPageFrame> = Vec::with_capacity(page_jpegs.len());
        for (idx, (jpg, _, _)) in page_jpegs.iter().take(MAX_DOC_EXPORT_PAGES).enumerate() {
            let dec = decode_image_bytes_pure_rust(jpg, Some("jpg"), MAX_PHOTO_DECODE_DIMENSION)
                .map_err(|e| format!("解码原 PDF 第 {} 页失败：{e}", idx + 1))?;
            source_frames.push((dec.frame.rgba, dec.frame.width, dec.frame.height));
        }

        let wm = request
            .watermark_text
            .as_deref()
            .map(str::trim)
            .unwrap_or("");
        let mut composed_pages: Vec<BookPageFrame> = if let Some(ref edits) = request.edits {
            if edits.is_empty() {
                return Err("请至少保留 1 页后再导出 PDF".to_string());
            }
            let mut inserted_map: HashMap<String, BookPageFrame> = HashMap::new();
            for ed in edits {
                if let Some(p) = ed.insert_image_path.as_ref().filter(|s| !s.trim().is_empty()) {
                    if !inserted_map.contains_key(p.as_str()) {
                        let frame = decode_doc_source_frame(p)?;
                        inserted_map.insert(p.clone(), (frame.rgba, frame.width, frame.height));
                    }
                }
            }
            let mut built = Vec::with_capacity(edits.len());
            for (idx, edit) in edits.iter().take(MAX_DOC_EXPORT_PAGES).enumerate() {
                let base_frame: &BookPageFrame = if let Some(img_path) = edit
                    .insert_image_path
                    .as_ref()
                    .filter(|s| !s.trim().is_empty())
                {
                    inserted_map
                        .get(img_path.as_str())
                        .ok_or_else(|| format!("未找到第 {} 页插入的图片数据", idx + 1))?
                } else if let Some(src_idx) = edit.source_page_index {
                    source_frames
                        .get(src_idx)
                        .ok_or_else(|| format!("原 PDF 不存在第 {} 页", src_idx + 1))?
                } else {
                    return Err(format!("第 {} 页缺少有效的数据来源", idx + 1));
                };
                let (mut rgba, pw, ph) = rotate_rgba_90_multiples(
                    &base_frame.0,
                    base_frame.1,
                    base_frame.2,
                    edit.rotation_deg,
                );
                apply_visual_annotations_to_page_rgba(
                    &mut rgba,
                    pw,
                    ph,
                    &edit.annotations,
                    edit.overlay_png_base64.as_deref(),
                );
                if !wm.is_empty() {
                    apply_signature_and_watermark_rgba(&mut rgba, pw, ph, &[], wm);
                }
                built.push((rgba, pw, ph));
            }
            built
        } else {
            if !wm.is_empty() {
                for (rgba, pw, ph) in &mut source_frames {
                    apply_signature_and_watermark_rgba(rgba, *pw, *ph, &[], wm);
                }
            }
            source_frames
        };

        let straddle_applied = if let Some(ref seal) = request.straddle_seal {
            apply_straddle_seal_across_pages_rgba(&mut composed_pages, seal);
            true
        } else {
            false
        };

        let page_count = composed_pages.len();
        let mut encoded_jpegs = Vec::with_capacity(page_count);
        let mut dims_pt = Vec::with_capacity(page_count);
        for (rgba, pw, ph) in &composed_pages {
            let jpg = encode_rgba_to_jpeg(rgba, *pw, *ph, 90)?;
            let aspect = (*ph).max(1) as f32 / (*pw).max(1) as f32;
            dims_pt.push((595.28, (595.28 * aspect).clamp(300.0, 1400.0)));
            encoded_jpegs.push((jpg, *pw, *ph));
        }

        let refs: Vec<(&[u8], u32, u32)> = encoded_jpegs
            .iter()
            .map(|(b, w, h)| (b.as_slice(), *w, *h))
            .collect();

        let (out_pdf, sha256_digest) = if request.add_tamper_seal.unwrap_or(false) {
            let (sealed_pdf, _, digest) =
                build_filled_acroform_pdf(&bytes, &refs, &dims_pt, &[], &[], true)?;
            (sealed_pdf, digest)
        } else {
            let pdf = build_pdf_from_jpegs(&refs, None)?;
            let digest = compute_document_sha256_hex(&pdf);
            (pdf, digest)
        };

        let saved_path = write_export_bytes(&safe_target, &out_pdf)?;
        Ok::<PdfStraddleVisualEditResponse, String>(PdfStraddleVisualEditResponse {
            saved_path,
            page_count,
            straddle_applied,
            sha256_digest,
        })
    })
    .await
    .map_err(|e| format!("合成骑缝章与防伪签封 PDF 线程异常: {e}"))?
}

#[tauri::command]
pub async fn doc_pdf_inspect_forms(
    pdf_path: String,
    password: Option<String>,
) -> Result<Vec<PdfAcroFormField>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = load_unlocked_pdf_bytes(&pdf_path, password.as_deref())?;
        inspect_pdf_acroform_fields(&bytes)
    })
    .await
    .map_err(|e| format!("识别 PDF 表单字段线程异常: {e}"))?
}

#[tauri::command]
pub async fn doc_pdf_fill_forms(
    request: PdfFillFormsRequest,
) -> Result<PdfFillFormsResponse, String> {
    let safe_target = validate_standalone_export_path(&request.target_path, &["pdf"])?;
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = load_unlocked_pdf_bytes(&request.pdf_path, request.password.as_deref())?;
        let fields = inspect_pdf_acroform_fields(&bytes)?;
        if fields.is_empty() && !request.add_tamper_seal {
            return Err("该 PDF 文档未包含可填写的交互式表单字段".to_string());
        }
        let rich_pages = extract_native_pdf_rich_pages(&bytes).unwrap_or_default();
        let page_jpegs = extract_pdf_page_jpegs_or_render(&bytes)
            .map_err(|e| format!("渲染 PDF 表单底图失败：{e}"))?;
        let dims_pt: Vec<(f32, f32)> = page_jpegs
            .iter()
            .enumerate()
            .map(|(idx, (_, iw, ih))| {
                let aspect = (*ih).max(1) as f32 / (*iw).max(1) as f32;
                let fallback_pt = (595.28, (595.28 * aspect).clamp(300.0, 1400.0));
                rich_pages
                    .get(idx)
                    .map(|rp| (rp.width_pt, rp.height_pt))
                    .unwrap_or(fallback_pt)
            })
            .collect();
        let refs: Vec<(&[u8], u32, u32)> = page_jpegs
            .iter()
            .map(|(b, w, h)| (b.as_slice(), *w, *h))
            .collect();

        let (filled_pdf, filled_count, sha256_digest) = build_filled_acroform_pdf(
            &bytes,
            &refs,
            &dims_pt,
            &fields,
            &request.updates,
            request.add_tamper_seal,
        )?;
        let saved_path = write_export_bytes(&safe_target, &filled_pdf)?;
        Ok::<PdfFillFormsResponse, String>(PdfFillFormsResponse {
            saved_path,
            filled_count,
            sha256_digest,
        })
    })
    .await
    .map_err(|e| format!("填写并导出 PDF 表单线程异常: {e}"))?
}

// -----------------------------------------------------------------------------
// Item 15 — Page-Turn Stillness Auto-Shutter Engine Command
// -----------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvaluatePageTurnRequest {
    pub image_base64: String,
    pub prev_luma: Vec<u8>,
    pub state: PageTurnShutterState,
    pub auto_enhance: Option<bool>,
    pub filter: Option<DocScanFilter>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapturedAutoShutterPage {
    pub file_path: String,
    pub frame_id: String,
    pub width: u32,
    pub height: u32,
    pub page_number: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvaluatePageTurnResponse {
    pub verdict: PageTurnShutterVerdict,
    pub captured_page: Option<CapturedAutoShutterPage>,
}

#[tauri::command]
pub async fn doc_evaluate_page_turn_shutter(
    state: State<'_, AppState>,
    request: EvaluatePageTurnRequest,
) -> Result<EvaluatePageTurnResponse, String> {
    let app_data_dir = state.app_data_dir.clone();
    let (verdict, captured_opt) = tauri::async_runtime::spawn_blocking(move || {
        let trimmed = request.image_base64.trim();
        let raw_b64 = trimmed
            .find(";base64,")
            .map(|pos| &trimmed[pos + 8..])
            .unwrap_or(trimmed);
        let img_bytes = BASE64_STD
            .decode(raw_b64)
            .map_err(|e| format!("解码摄像头预览帧失败: {e}"))?;
        let decoded =
            decode_image_bytes_pure_rust(&img_bytes, None, MAX_PHOTO_DECODE_DIMENSION)
                .map_err(|e| format!("解析摄像头画面失败: {e}"))?;
        let src = decoded.frame;
        let now_ms = now_epoch_ms();
        let verdict = evaluate_page_turn_auto_shutter(
            &request.prev_luma,
            &src.rgba,
            src.width,
            src.height,
            now_ms,
            request.state,
        );

        if !verdict.should_fire {
            return Ok::<(PageTurnShutterVerdict, Option<(PathBuf, RgbaFrame, u32)>), String>((
                verdict, None,
            ));
        }

        let final_frame = if request.auto_enhance.unwrap_or(true) {
            let quad = detect_document_quad_rgba(&src.rgba, src.width, src.height);
            let (mut warped, ow, oh) =
                perspective_warp_rgba(&src.rgba, src.width, src.height, &quad)
                    .unwrap_or_else(|_| (src.rgba.clone(), src.width, src.height));
            let filt = request.filter.unwrap_or(DocScanFilter::ShadowRemove);
            apply_doc_scan_filter_rgba(&mut warped, ow, oh, filt);
            RgbaFrame::new(ow, oh, warped).map_err(|e| e.to_string())?
        } else {
            src
        };

        let out_dir = app_data_dir.join("book_auto_captures");
        fs::create_dir_all(&out_dir).map_err(|e| format!("创建自动连拍缓存目录失败: {e}"))?;
        let page_no = verdict.state.capture_count.max(1);
        let out_file = out_dir.join(format!("auto_page_{now_ms}_{page_no:03}.jpg"));
        let jpg = encode_rgba_to_jpeg(
            &final_frame.rgba,
            final_frame.width,
            final_frame.height,
            91,
        )?;
        fs::write(&out_file, &jpg).map_err(|e| format!("保存自动连拍书页失败: {e}"))?;
        Ok((verdict, Some((out_file, final_frame, page_no))))
    })
    .await
    .map_err(|e| format!("翻页静止自动快门检测线程异常: {e}"))??;

    let captured_page = if let Some((file_pb, rf, page_number)) = captured_opt {
        let (frame_id, width, height) = insert_frame_and_prewarm(&state, rf, "autoshut")?;
        Some(CapturedAutoShutterPage {
            file_path: file_pb.to_string_lossy().into_owned(),
            frame_id,
            width,
            height,
            page_number,
        })
    } else {
        None
    };

    Ok(EvaluatePageTurnResponse {
        verdict,
        captured_page,
    })
}

// =============================================================================
// v1.18 Item 13, 15, 16 Commands — Rich Doc Export, 3D Dewarp/Finger Removal, Multi-Table Merge
// =============================================================================

#[tauri::command]
pub async fn convert_pdf_to_rich_doc_v18(
    state: State<'_, AppState>,
    pdf_path: String,
    password: Option<String>,
    format: String,
    target_path: String,
) -> Result<String, String> {
    let fmt = format.trim().trim_start_matches('.').to_ascii_lowercase();
    let (norm_fmt, allowed_exts): (&str, &[&str]) = match fmt.as_str() {
        "epub" => ("epub", &["epub"]),
        "html" | "htm" => ("html", &["html", "htm"]),
        "rtf" => ("rtf", &["rtf"]),
        _ => {
            return Err("仅支持将 PDF 导出为 EPUB (.epub)、HTML (.html) 或 RTF (.rtf) 格式".to_string());
        }
    };
    let safe_target = validate_standalone_export_path(&target_path, allowed_exts)?;
    let app_data_dir = state.app_data_dir.clone();
    let ocr_opts = state.default_ocr_options();
    let fmt_owned = norm_fmt.to_string();

    tauri::async_runtime::spawn_blocking(move || {
        let bytes = load_unlocked_pdf_bytes(&pdf_path, password.as_deref())?;
        let stem = Path::new(&pdf_path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("PDF转换文档")
            .to_string();
        let mut page_texts = extract_pdf_text_pages(&bytes);
        let has_text = page_texts.iter().any(|t| !t.trim().is_empty());
        if !has_text {
            let rendered = extract_pdf_page_jpegs_or_render(&bytes)
                .map_err(|e| format!("解析 PDF 页面失败：{e}"))?;
            page_texts = Vec::with_capacity(rendered.len());
            for (idx, (jpg, _, _)) in rendered.iter().take(MAX_DOC_EXPORT_PAGES).enumerate() {
                if let Ok(dec) =
                    decode_image_bytes_pure_rust(jpg, Some("jpg"), MAX_PHOTO_DECODE_DIMENSION)
                {
                    let fid = format!("pdf_rich_v18_{}", idx + 1);
                    let (raw, boxes) =
                        ocr_frame_to_line_boxes(&app_data_dir, &dec.frame, &fid, &ocr_opts);
                    let (ordered, _) = order_boxes_multi_column(&boxes);
                    let joined = if ordered.is_empty() {
                        raw
                    } else {
                        reconstruct_paragraphs(&ordered)
                    };
                    page_texts.push(clean_and_format_ocr_text(&joined));
                }
            }
        }
        if page_texts.is_empty() {
            page_texts.push(String::new());
        }
        let doc_bytes = export_pdf_text_pages_to_rich_doc_v18(&stem, &page_texts, &fmt_owned)?;
        write_export_bytes(&safe_target, &doc_bytes)
    })
    .await
    .map_err(|e| format!("PDF 导出富文本文档线程异常: {e}"))?
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BookDewarpV18Request {
    pub file_path: String,
    pub dewarp: bool,
    pub remove_fingers: bool,
    pub target_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BookDewarpV18Response {
    pub frame_id: String,
    pub width: u32,
    pub height: u32,
    pub dewarp_applied: bool,
    pub fingers_removed: usize,
    pub saved_path: String,
}

#[tauri::command]
pub async fn doc_book_dewarp_v18(
    state: State<'_, AppState>,
    request: BookDewarpV18Request,
) -> Result<BookDewarpV18Response, String> {
    let safe_target = match request
        .target_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(tp) => Some(validate_standalone_export_path(tp, &["png", "jpg", "jpeg"])?),
        None => None,
    };

    let (frame, dewarp_applied, fingers_removed, saved_path) =
        tauri::async_runtime::spawn_blocking(move || {
            let src = decode_doc_source_frame(&request.file_path)?;
            let mut cur_rgba = src.rgba;
            let mut cur_w = src.width;
            let mut cur_h = src.height;
            let mut fingers_removed = 0usize;
            let mut dewarp_applied = false;

            if request.remove_fingers {
                let (cleaned, f_rep) = remove_edge_fingers_v18(&cur_rgba, cur_w, cur_h);
                cur_rgba = cleaned;
                fingers_removed = f_rep.regions_removed;
            }
            if request.dewarp {
                let (warped, nw, nh, d_rep) = dewarp_curved_book_page_v18(&cur_rgba, cur_w, cur_h);
                cur_rgba = warped;
                cur_w = nw;
                cur_h = nh;
                dewarp_applied = d_rep.applied;
            }

            let rf = RgbaFrame::new(cur_w, cur_h, cur_rgba).map_err(|e| e.to_string())?;
            let saved = if let Some(dest) = safe_target {
                let ext = lowercase_extension(&dest.to_string_lossy());
                let fmt = if ext == "jpg" || ext == "jpeg" {
                    ImageExportFormat::Jpeg
                } else {
                    ImageExportFormat::Png
                };
                let encoded = encode_rgba_image(&rf, fmt, 94)
                    .map_err(|e| format!("编码展平结果图失败: {e}"))?;
                write_export_bytes(&dest, &encoded)?
            } else {
                String::new()
            };

            Ok::<(RgbaFrame, bool, usize, String), String>((
                rf,
                dewarp_applied,
                fingers_removed,
                saved,
            ))
        })
        .await
        .map_err(|e| format!("书籍曲面展平与消除手指线程异常: {e}"))??;

    let (frame_id, width, height) = insert_frame_and_prewarm(&state, frame, "dewarp18")?;
    Ok(BookDewarpV18Response {
        frame_id,
        width,
        height,
        dewarp_applied,
        fingers_removed,
        saved_path,
    })
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportMergedTablesXlsxV18Request {
    pub tables: Vec<DocRecognizedTable>,
    pub mode: String,
    pub sheet_names: Option<Vec<String>>,
    pub target_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportMergedTablesXlsxV18Response {
    pub saved_path: String,
    pub sheet_count: usize,
    pub total_rows: usize,
    pub deduped_header_rows: usize,
}

#[tauri::command]
pub async fn doc_export_merged_tables_xlsx_v18(
    request: ExportMergedTablesXlsxV18Request,
) -> Result<ExportMergedTablesXlsxV18Response, String> {
    if request.tables.is_empty() {
        return Err("请至少提供 1 张识别表格后再合并导出".to_string());
    }
    let safe_target = validate_standalone_export_path(&request.target_path, &["xlsx"])?;
    tauri::async_runtime::spawn_blocking(move || {
        let mode = MergedXlsxModeV18::from_str_lossy(&request.mode);
        let names = request.sheet_names.unwrap_or_default();
        let (bytes, stats) = export_merged_tables_to_xlsx_v18(&request.tables, mode, &names)?;
        let saved_path = write_export_bytes(&safe_target, &bytes)?;
        Ok(ExportMergedTablesXlsxV18Response {
            saved_path,
            sheet_count: stats.sheet_count,
            total_rows: stats.total_rows,
            deduped_header_rows: stats.deduped_header_rows,
        })
    })
    .await
    .map_err(|e| format!("多表合并导出 Excel 线程异常: {e}"))?
}
