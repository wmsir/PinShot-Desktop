//! v1.17.0 Desktop Document & PDF Command Handlers (Items 11-15):
//! - Lossless PDF Incremental AcroForm Update
//! - Cryptographic X.509 / PKCS#7 Digital PDF Signing & Signature Verification
//! - Three-Line / Borderless / Curved Table Dewarp, Multi-Page Split-Table Merge & Handwritten Recognition
//! - Clean Native PDF -> Word/PPT Export (Header/Footer Dedup + Cross-Page Join + Vector Charts)
//! - Projector / Whiteboard / Blackboard Auto-Purify -> Editable `.pptx` & Book Page Auto-Reorder

use crate::commands::capture::normalize_local_image_path;
use crate::state::AppState;
use pinshot_core::doc_scanner::{
    build_filled_acroform_pdf, build_styled_docx_from_native_pdf,
    build_styled_pptx_from_native_pdf, build_xlsx_from_table, clean_and_format_ocr_text,
    decrypt_pdf_14_bytes, extract_inline_figures_with_bounds_rgba, extract_native_pdf_rich_pages,
    inspect_pdf_acroform_fields, inspect_pdf_security, order_boxes_multi_column,
    reconstruct_paragraphs, reconstruct_table_from_boxes, table_to_csv_bytes, table_to_markdown,
    DocOcrLineBox, DocPoint, DocQuad, DocRecognizedTable, PdfFormFillItem, PptxLayoutMode,
    RecognizedFormulaItem, MAX_DOC_EXPORT_PAGES,
};
use pinshot_core::doc_v17_deep::{
    auto_reorder_book_pages_by_printed_number, detect_running_headers_footers_and_joins,
    extract_signing_credentials_from_pem, extract_signing_credentials_from_pkcs12,
    fill_acroform_pdf_lossless_incremental_v18, generate_self_issued_signing_identity,
    generate_self_issued_signing_identity_v18, merge_multipage_split_tables,
    purify_board_or_projector_rgba, purify_board_or_projector_to_pptx,
    recognize_handwritten_formula_from_strokes, recognize_handwritten_formula_or_table_rgba,
    reconstruct_three_line_or_borderless_table, sign_pdf_digital_pkcs7,
    verify_pdf_digital_signatures, BoardSurfaceMode, BookPageNumberEntry,
    GeneratedSigningIdentity, PageTableCandidate, PdfDigitalSignOptions, PdfSignatureVerifyReport,
    PdfVisibleSigStamp,
};
use pinshot_core::clean_cjk_ocr_spaces;
use pinshot_platform::doc_reader::{extract_pdf_page_jpegs_or_render, extract_pdf_text_pages};
use pinshot_platform::{
    decode_image_bytes_pure_rust, decode_image_file, decode_photo_file_universal,
    recognize_rgba_unified, RgbaFrame, MAX_PHOTO_DECODE_DIMENSION,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Component, Path, PathBuf};
use tauri::State;

const MAX_V17_FILE_BYTES: u64 = 128 * 1024 * 1024;

fn read_file_capped_v17(raw_path: &str, label: &str) -> Result<(PathBuf, Vec<u8>), String> {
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
    if meta.len() > MAX_V17_FILE_BYTES {
        return Err(format!("单个{label}文件超过 128 MB 安全上限"));
    }
    let bytes = fs::read(&pb).map_err(|e| format!("读取{label}文件失败: {e}"))?;
    Ok((pb, bytes))
}

fn load_unlocked_pdf_v17(pdf_path: &str, password: Option<&str>) -> Result<(PathBuf, Vec<u8>), String> {
    let (pb, bytes) = read_file_capped_v17(pdf_path, " PDF ")?;
    let summary = inspect_pdf_security(&bytes)?;
    if summary.encrypted {
        let pwd = password.unwrap_or("").trim();
        if pwd.is_empty() {
            return Err("该 PDF 已加密，请先输入打开密码后再操作".to_string());
        }
        let unlocked = decrypt_pdf_14_bytes(&bytes, pwd)?;
        Ok((pb, unlocked))
    } else {
        Ok((pb, bytes))
    }
}

fn decode_image_v17(raw_path: &str) -> Result<RgbaFrame, String> {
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

fn validate_export_path_v17(raw_path: &str, allowed_exts: &[&str]) -> Result<PathBuf, String> {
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
            "不支持的导出扩展名 `.{ext}`，允许类型：{}",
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
            return Err("出于安全考虑，禁止写入系统启动项或敏感目录".to_string());
        }
    }
    Ok(path)
}

fn write_bytes_v17(path: &Path, bytes: &[u8]) -> Result<String, String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() && !parent.exists() {
            fs::create_dir_all(parent).map_err(|e| format!("创建导出目录失败: {e}"))?;
        }
    }
    fs::write(path, bytes).map_err(|e| format!("保存导出文件失败: {e}"))?;
    Ok(path.to_string_lossy().into_owned())
}

fn insert_frame_v17(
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

fn ocr_frame_boxes_v17(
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

// =============================================================================
// Item 11 — Lossless PDF Incremental AcroForm Update Command
// =============================================================================

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfFillFormsLosslessRequest {
    pub pdf_path: String,
    pub password: Option<String>,
    pub updates: Vec<PdfFormFillItem>,
    pub add_tamper_seal: bool,
    pub target_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfFillFormsLosslessResponse {
    pub saved_path: String,
    pub filled_count: usize,
    pub sha256_digest: String,
    pub lossless_incremental: bool,
    pub preserved_original_bytes: usize,
}

#[tauri::command]
pub async fn doc_pdf_fill_forms_lossless(
    request: PdfFillFormsLosslessRequest,
) -> Result<PdfFillFormsLosslessResponse, String> {
    let safe_target = validate_export_path_v17(&request.target_path, &["pdf"])?;
    tauri::async_runtime::spawn_blocking(move || {
        let (_, original_bytes) = read_file_capped_v17(&request.pdf_path, " PDF ")?;
        let summary = inspect_pdf_security(&original_bytes)?;
        let unlocked_bytes = if summary.encrypted {
            let pwd = request.password.as_deref().unwrap_or("").trim();
            if pwd.is_empty() {
                decrypt_pdf_14_bytes(&original_bytes, "")
                    .map_err(|_| "该 PDF 已加密，请先输入打开密码后再操作".to_string())?
            } else {
                decrypt_pdf_14_bytes(&original_bytes, pwd)?
            }
        } else {
            original_bytes.clone()
        };
        let fields = inspect_pdf_acroform_fields(&unlocked_bytes)?;
        if fields.is_empty() && !request.add_tamper_seal {
            return Err("该 PDF 未检测到交互式表单字段".to_string());
        }

        if !fields.is_empty() {
            if let Ok(inc) = fill_acroform_pdf_lossless_incremental_v18(
                &original_bytes,
                &fields,
                &request.updates,
                request.add_tamper_seal,
                request.password.as_deref(),
            ) {
                let saved_path = write_bytes_v17(&safe_target, &inc.pdf_bytes)?;
                return Ok(PdfFillFormsLosslessResponse {
                    saved_path,
                    filled_count: inc.filled_count,
                    sha256_digest: inc.sha256_digest,
                    lossless_incremental: true,
                    preserved_original_bytes: inc.preserved_original_bytes,
                });
            }
        }

        // Raster fallback only when lossless incremental update returns an error
        let rich_pages = extract_native_pdf_rich_pages(&unlocked_bytes).unwrap_or_default();
        let page_jpegs = extract_pdf_page_jpegs_or_render(&unlocked_bytes)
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
            &unlocked_bytes,
            &refs,
            &dims_pt,
            &fields,
            &request.updates,
            request.add_tamper_seal,
        )?;
        let saved_path = write_bytes_v17(&safe_target, &filled_pdf)?;
        Ok(PdfFillFormsLosslessResponse {
            saved_path,
            filled_count,
            sha256_digest,
            lossless_incremental: false,
            preserved_original_bytes: 0,
        })
    })
    .await
    .map_err(|e| format!("无损增量填表线程异常: {e}"))?
}

// =============================================================================
// Item 12 — Cryptographic X.509 / PKCS#7 Digital PDF Signing & Verification
// =============================================================================

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerateSigningCertRequest {
    pub common_name: String,
    pub organization: Option<String>,
    pub email: Option<String>,
    pub validity_days: Option<u32>,
}

#[tauri::command]
pub async fn doc_pdf_generate_signing_cert(
    request: GenerateSigningCertRequest,
) -> Result<GeneratedSigningIdentity, String> {
    tauri::async_runtime::spawn_blocking(move || {
        generate_self_issued_signing_identity(
            &request.common_name,
            request.organization.as_deref().unwrap_or(""),
            request.email.as_deref().unwrap_or(""),
            request.validity_days.unwrap_or(365),
        )
    })
    .await
    .map_err(|e| format!("生成本地数字签章证书线程异常: {e}"))?
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerateSigningCertV18Request {
    pub common_name: String,
    pub organization: Option<String>,
    pub email: Option<String>,
    pub validity_days: Option<u32>,
    pub algorithm: Option<String>,
}

#[tauri::command]
pub async fn doc_pdf_generate_signing_cert_v18(
    request: GenerateSigningCertV18Request,
) -> Result<GeneratedSigningIdentity, String> {
    tauri::async_runtime::spawn_blocking(move || {
        generate_self_issued_signing_identity_v18(
            &request.common_name,
            request.organization.as_deref().unwrap_or(""),
            request.email.as_deref().unwrap_or(""),
            request.validity_days.unwrap_or(365),
            request.algorithm.as_deref().unwrap_or("ed25519"),
        )
    })
    .await
    .map_err(|e| format!("生成本地数字签章证书线程异常: {e}"))?
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfDigitalSignRequest {
    pub pdf_path: String,
    pub password: Option<String>,
    /// `"self_issued"`, `"pem"`, or `"pkcs12"`
    pub mode: String,
    pub signer_name: Option<String>,
    pub organization: Option<String>,
    pub email: Option<String>,
    pub algorithm: Option<String>,
    pub cert_pem: Option<String>,
    pub key_pem: Option<String>,
    pub pkcs12_path: Option<String>,
    pub pkcs12_password: Option<String>,
    pub reason: Option<String>,
    pub location: Option<String>,
    pub visible_stamp: Option<PdfVisibleSigStamp>,
    pub target_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfDigitalSignResponse {
    pub saved_path: String,
    pub signer_cn: String,
    pub issuer_cn: String,
    pub signing_time: String,
    pub byte_range: [usize; 4],
    pub sha256_digest: String,
    pub cert_fingerprint: String,
}

#[tauri::command]
pub async fn doc_pdf_sign_digital(
    request: PdfDigitalSignRequest,
) -> Result<PdfDigitalSignResponse, String> {
    let safe_target = validate_export_path_v17(&request.target_path, &["pdf"])?;
    tauri::async_runtime::spawn_blocking(move || {
        let (_, pdf_bytes) = load_unlocked_pdf_v17(&request.pdf_path, request.password.as_deref())?;
        let mode = request.mode.trim().to_ascii_lowercase();

        let creds = match mode.as_str() {
            "pem" => {
                let cert_pem = request
                    .cert_pem
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "请提供有效的 PEM 证书内容".to_string())?;
                let key_pem = request
                    .key_pem
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(cert_pem);
                extract_signing_credentials_from_pem(cert_pem, key_pem)?
            }
            "pkcs12" | "p12" | "pfx" => {
                let p12_path = request
                    .pkcs12_path
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "请选择 .p12 或 .pfx 证书文件".to_string())?;
                let (_, p12_bytes) = read_file_capped_v17(p12_path, "数字证书")?;
                extract_signing_credentials_from_pkcs12(
                    &p12_bytes,
                    request.pkcs12_password.as_deref().unwrap_or(""),
                )?
            }
            _ => {
                let ident = generate_self_issued_signing_identity_v18(
                    request.signer_name.as_deref().unwrap_or("PinShot 签章人"),
                    request.organization.as_deref().unwrap_or("本地个人签章身份"),
                    request.email.as_deref().unwrap_or(""),
                    365,
                    request.algorithm.as_deref().unwrap_or("ed25519"),
                )?;
                extract_signing_credentials_from_pem(&ident.cert_pem, &ident.private_key_pem)?
            }
        };

        let res = sign_pdf_digital_pkcs7(
            &pdf_bytes,
            &PdfDigitalSignOptions {
                creds,
                reason: request
                    .reason
                    .unwrap_or_else(|| "确认文档内容与防篡改签封".to_string()),
                location: request.location.unwrap_or_else(|| "本地桌面签章".to_string()),
                visible_stamp: request.visible_stamp,
            },
        )?;
        let saved_path = write_bytes_v17(&safe_target, &res.pdf_bytes)?;
        Ok(PdfDigitalSignResponse {
            saved_path,
            signer_cn: res.signer_cn,
            issuer_cn: res.issuer_cn,
            signing_time: res.signing_time,
            byte_range: res.byte_range,
            sha256_digest: res.sha256_digest,
            cert_fingerprint: res.cert_fingerprint,
        })
    })
    .await
    .map_err(|e| format!("PDF 数字签章线程异常: {e}"))?
}

#[tauri::command]
pub async fn doc_pdf_verify_signatures(
    pdf_path: String,
) -> Result<PdfSignatureVerifyReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (_, bytes) = read_file_capped_v17(&pdf_path, " PDF ")?;
        verify_pdf_digital_signatures(&bytes)
    })
    .await
    .map_err(|e| format!("验证 PDF 数字签名线程异常: {e}"))?
}

// =============================================================================
// Item 13 — Three-Line / Borderless / Curved Table + Split-Table Merge & Handwritten
// =============================================================================

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractTablesProV17Request {
    pub image_paths: Vec<String>,
    pub sheet_name: Option<String>,
    pub export_xlsx_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractTablesProV17Response {
    pub table: Option<DocRecognizedTable>,
    pub tables: Vec<DocRecognizedTable>,
    pub merged_split_pages: usize,
    pub table_style: String,
    pub dewarped: bool,
    pub markdown: String,
    pub csv: String,
    pub saved_path: String,
}

#[tauri::command]
pub async fn doc_extract_tables_pro_v17(
    state: State<'_, AppState>,
    request: ExtractTablesProV17Request,
) -> Result<ExtractTablesProV17Response, String> {
    if request.image_paths.is_empty() {
        return Err("请至少选择 1 张包含表格的图片".to_string());
    }
    let safe_xlsx = match request
        .export_xlsx_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(p) => Some(validate_export_path_v17(p, &["xlsx"])?),
        None => None,
    };
    let app_data_dir = state.app_data_dir.clone();
    let ocr_opts = state.default_ocr_options();
    let sheet_name = request
        .sheet_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("智能提取表格")
        .to_string();

    tauri::async_runtime::spawn_blocking(move || {
        let mut candidates: Vec<PageTableCandidate> = Vec::new();
        let mut last_style = "borderless".to_string();
        let mut any_dewarped = false;

        for (p_idx, img_path) in request.image_paths.iter().take(MAX_DOC_EXPORT_PAGES).enumerate() {
            let frame = decode_image_v17(img_path)?;
            let fid = format!("v17_tbl_{}", p_idx + 1);
            let (raw_txt, boxes) = ocr_frame_boxes_v17(&app_data_dir, &frame, &fid, &ocr_opts);
            if let Some(ext) = reconstruct_three_line_or_borderless_table(
                &boxes,
                Some((&frame.rgba, frame.width, frame.height)),
            ) {
                last_style = ext.table_style;
                if ext.dewarped {
                    any_dewarped = true;
                }
                let min_y = boxes.iter().map(|b| b.top).fold(1.0f32, f32::min);
                let max_y = boxes.iter().map(|b| b.bottom).fold(0.0f32, f32::max);
                let top_lines: String = raw_txt.lines().take(3).collect::<Vec<_>>().join(" ");
                candidates.push(PageTableCandidate {
                    page_index: p_idx,
                    table: ext.table,
                    col_widths_norm: ext.col_widths_norm,
                    near_top: min_y <= 0.28,
                    near_bottom: max_y >= 0.72,
                    preceding_text: top_lines,
                });
            }
        }

        let (tables, merged_split_pages) = merge_multipage_split_tables(&candidates);
        let primary = tables.first().cloned();
        let markdown = primary.as_ref().map(table_to_markdown).unwrap_or_default();
        let csv = primary
            .as_ref()
            .map(|t| {
                let bytes = table_to_csv_bytes(t);
                String::from_utf8_lossy(bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes))
                    .into_owned()
            })
            .unwrap_or_default();

        let saved_path = match (safe_xlsx, primary.as_ref()) {
            (Some(dest), Some(tbl)) => {
                let xlsx = build_xlsx_from_table(&sheet_name, tbl)?;
                write_bytes_v17(&dest, &xlsx)?
            }
            _ => String::new(),
        };

        Ok(ExtractTablesProV17Response {
            table: primary,
            tables,
            merged_split_pages,
            table_style: last_style,
            dewarped: any_dewarped,
            markdown,
            csv,
            saved_path,
        })
    })
    .await
    .map_err(|e| format!("高级表格提取线程异常: {e}"))?
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecognizeHandwrittenV17Request {
    pub image_path: Option<String>,
    pub strokes: Option<Vec<Vec<DocPoint>>>,
    pub ocr_hint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecognizeHandwrittenV17Response {
    pub formulas: Vec<RecognizedFormulaItem>,
    pub freehand_table: Option<DocRecognizedTable>,
    pub skeleton_pixel_count: usize,
}

#[tauri::command]
pub async fn doc_recognize_handwritten_v17(
    state: State<'_, AppState>,
    request: RecognizeHandwrittenV17Request,
) -> Result<RecognizeHandwrittenV17Response, String> {
    let app_data_dir = state.app_data_dir.clone();
    let ocr_opts = state.default_ocr_options();

    tauri::async_runtime::spawn_blocking(move || {
        if let Some(img_path) = request
            .image_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let frame = decode_image_v17(img_path)?;
            let (_, boxes) = ocr_frame_boxes_v17(&app_data_dir, &frame, "v17_hw", &ocr_opts);
            let res = recognize_handwritten_formula_or_table_rgba(
                &frame.rgba,
                frame.width,
                frame.height,
                &boxes,
            );
            return Ok(RecognizeHandwrittenV17Response {
                formulas: res.formulas,
                freehand_table: res.freehand_table,
                skeleton_pixel_count: res.skeleton_pixel_count,
            });
        }

        let strokes = request.strokes.unwrap_or_default();
        let formulas = recognize_handwritten_formula_from_strokes(
            &strokes,
            request.ocr_hint.as_deref(),
        )
        .into_iter()
        .collect();
        Ok(RecognizeHandwrittenV17Response {
            formulas,
            freehand_table: None,
            skeleton_pixel_count: 0,
        })
    })
    .await
    .map_err(|e| format!("手写公式与手绘表格识别线程异常: {e}"))?
}

// =============================================================================
// Item 14 — Native PDF -> Clean Word / PPT (Header/Footer Dedup & Vector Charts)
// =============================================================================

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportPdfCleanOfficeV17Request {
    pub pdf_path: String,
    pub password: Option<String>,
    /// `"docx"` or `"pptx"`
    pub format: String,
    pub layout_mode: Option<String>,
    pub target_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportPdfCleanOfficeV17Response {
    pub saved_path: String,
    pub format: String,
    pub stripped_header: Option<String>,
    pub stripped_footer: Option<String>,
    pub joined_cross_page_paragraphs: usize,
    pub preserved_chart_count: usize,
    pub preserved_figure_count: usize,
}

#[tauri::command]
pub async fn doc_export_pdf_clean_office_v17(
    state: State<'_, AppState>,
    request: ExportPdfCleanOfficeV17Request,
) -> Result<ExportPdfCleanOfficeV17Response, String> {
    let fmt = request.format.trim().to_ascii_lowercase();
    let allowed = if fmt == "pptx" {
        &["pptx"][..]
    } else {
        &["docx"][..]
    };
    let safe_target = validate_export_path_v17(&request.target_path, allowed)?;
    let app_data_dir = state.app_data_dir.clone();
    let ocr_opts = state.default_ocr_options();
    let mode = PptxLayoutMode::from_str_lossy(
        request.layout_mode.as_deref().unwrap_or("editableTextOnly"),
    );

    tauri::async_runtime::spawn_blocking(move || {
        let (src_pb, bytes) = load_unlocked_pdf_v17(&request.pdf_path, request.password.as_deref())?;
        let stem = src_pb
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("精排版导出文档")
            .to_string();

        let rich_pages = extract_native_pdf_rich_pages(&bytes).unwrap_or_default();
        let hf_plan = detect_running_headers_footers_and_joins(&rich_pages);
        let joined_cnt = hf_plan.join_after_page.iter().filter(|&&j| j).count();
        let chart_cnt: usize = rich_pages.iter().map(|p| p.vector_charts.len()).sum();

        let rendered_pages = extract_pdf_page_jpegs_or_render(&bytes).unwrap_or_default();
        let pdf_texts = extract_pdf_text_pages(&bytes);
        let mut fallback_ocr_paras: HashMap<usize, Vec<String>> = HashMap::new();
        let mut fallback_ocr_tables: HashMap<usize, DocRecognizedTable> = HashMap::new();
        let mut fallback_ocr_boxes: Vec<Vec<DocOcrLineBox>> = Vec::new();
        let mut preserved_figure_count = 0usize;

        for (idx, (jpg, _, _)) in rendered_pages.iter().take(MAX_DOC_EXPORT_PAGES).enumerate() {
            if let Ok(dec) =
                decode_image_bytes_pure_rust(jpg, Some("jpg"), MAX_PHOTO_DECODE_DIMENSION)
            {
                let fid = format!("v17_off_{}", idx + 1);
                let (raw, boxes) = ocr_frame_boxes_v17(&app_data_dir, &dec.frame, &fid, &ocr_opts);
                preserved_figure_count += extract_inline_figures_with_bounds_rgba(
                    &dec.frame.rgba,
                    dec.frame.width,
                    dec.frame.height,
                    &boxes,
                )
                .len();

                if !rich_pages.get(idx).is_some_and(|rp| rp.has_native_glyphs) {
                    if let Some(tbl) = reconstruct_table_from_boxes(&boxes) {
                        fallback_ocr_tables.insert(idx, tbl);
                    }
                    let (ordered, _) = order_boxes_multi_column(&boxes);
                    let mut txt = if ordered.is_empty() {
                        raw
                    } else {
                        reconstruct_paragraphs(&ordered)
                    };
                    if txt.trim().is_empty() {
                        if let Some(pt) = pdf_texts.get(idx) {
                            txt = pt.clone();
                        }
                    }
                    let cleaned = clean_and_format_ocr_text(&txt);
                    let lines: Vec<String> = cleaned
                        .lines()
                        .map(str::trim)
                        .filter(|l| !l.is_empty())
                        .map(str::to_string)
                        .collect();
                    if !lines.is_empty() {
                        fallback_ocr_paras.insert(idx, lines);
                    }
                }
                fallback_ocr_boxes.push(boxes);
            } else {
                fallback_ocr_boxes.push(Vec::new());
            }
        }

        let refs: Vec<(&[u8], u32, u32)> = rendered_pages
            .iter()
            .map(|(b, w, h)| (b.as_slice(), *w, *h))
            .collect();
        let include_images = mode != PptxLayoutMode::EditableTextOnly;

        let out_bytes = if fmt == "pptx" {
            build_styled_pptx_from_native_pdf(
                &stem,
                &rich_pages,
                &refs,
                &fallback_ocr_boxes,
                mode,
            )?
        } else {
            build_styled_docx_from_native_pdf(
                &stem,
                &rich_pages,
                &fallback_ocr_paras,
                &fallback_ocr_tables,
                &refs,
                include_images,
            )?
        };
        let saved_path = write_bytes_v17(&safe_target, &out_bytes)?;

        Ok(ExportPdfCleanOfficeV17Response {
            saved_path,
            format: if fmt == "pptx" {
                "pptx".to_string()
            } else {
                "docx".to_string()
            },
            stripped_header: hf_plan.header_text,
            stripped_footer: hf_plan.footer_text,
            joined_cross_page_paragraphs: joined_cnt,
            preserved_chart_count: chart_cnt,
            preserved_figure_count,
        })
    })
    .await
    .map_err(|e| format!("精排版文档导出线程异常: {e}"))?
}

// =============================================================================
// Item 15 — Projector / Whiteboard / Blackboard Auto-Purify -> .pptx &
//           Book Scan Printed Page-Number Auto-Reorder
// =============================================================================

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PurifyBoardToPptxRequest {
    pub image_paths: Vec<String>,
    pub board_mode: String,
    pub custom_quad: Option<DocQuad>,
    pub preserve_chalk_colors: Option<bool>,
    pub embed_clean_background: Option<bool>,
    pub run_ocr: Option<bool>,
    pub title: Option<String>,
    pub target_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PurifiedBoardPreviewItem {
    pub frame_id: String,
    pub width: u32,
    pub height: u32,
    pub detected_mode: String,
    pub source_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PurifyBoardToPptxResponse {
    pub saved_path: String,
    pub slide_count: usize,
    pub detected_modes: Vec<String>,
    pub preview_frames: Vec<PurifiedBoardPreviewItem>,
}

#[tauri::command]
pub async fn doc_purify_board_to_pptx(
    state: State<'_, AppState>,
    request: PurifyBoardToPptxRequest,
) -> Result<PurifyBoardToPptxResponse, String> {
    if request.image_paths.is_empty() {
        return Err("请至少选择 1 张投影幕布、白板或黑板照片".to_string());
    }
    let safe_target = match request
        .target_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(p) => Some(validate_export_path_v17(p, &["pptx"])?),
        None => None,
    };
    let app_data_dir = state.app_data_dir.clone();
    let ocr_opts = state.default_ocr_options();
    let mode = BoardSurfaceMode::from_str_lossy(&request.board_mode);
    let preserve_colors = request.preserve_chalk_colors.unwrap_or(true);
    let embed_bg = request.embed_clean_background.unwrap_or(false);
    let run_ocr = request.run_ocr.unwrap_or(true);
    let title = request
        .title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("板书与投影净化演示文稿")
        .to_string();

    let (preview_raws, detected_modes, saved_path) =
        tauri::async_runtime::spawn_blocking(move || {
            let mut purified_slides = Vec::with_capacity(request.image_paths.len());
            let mut ocr_boxes_all = Vec::with_capacity(request.image_paths.len());
            let mut modes_out = Vec::with_capacity(request.image_paths.len());
            let mut previews = Vec::with_capacity(request.image_paths.len());

            for (idx, p) in request.image_paths.iter().take(MAX_DOC_EXPORT_PAGES).enumerate() {
                let src = decode_image_v17(p)?;
                let quad_opt = if idx == 0 {
                    request.custom_quad.as_ref()
                } else {
                    None
                };
                let slide = purify_board_or_projector_rgba(
                    &src.rgba,
                    src.width,
                    src.height,
                    mode,
                    quad_opt,
                    preserve_colors,
                )?;
                let rf = RgbaFrame::new(slide.width, slide.height, slide.rgba.clone())
                    .map_err(|e| e.to_string())?;
                let boxes = if run_ocr {
                    let fid = format!("v17_board_{}", idx + 1);
                    ocr_frame_boxes_v17(&app_data_dir, &rf, &fid, &ocr_opts).1
                } else {
                    Vec::new()
                };
                let m_str = slide.detected_mode.as_str().to_string();
                modes_out.push(m_str.clone());
                previews.push((rf, m_str, p.clone()));
                purified_slides.push(slide);
                ocr_boxes_all.push(boxes);
            }

            let saved = if let Some(dest) = safe_target {
                let pptx = purify_board_or_projector_to_pptx(
                    &title,
                    &purified_slides,
                    &ocr_boxes_all,
                    embed_bg,
                )?;
                write_bytes_v17(&dest, &pptx)?
            } else {
                String::new()
            };

            Ok::<(Vec<(RgbaFrame, String, String)>, Vec<String>, String), String>((
                previews, modes_out, saved,
            ))
        })
        .await
        .map_err(|e| format!("黑板白板投影净化线程异常: {e}"))??;

    let mut preview_frames = Vec::with_capacity(preview_raws.len());
    for (rf, detected_mode, source_path) in preview_raws {
        let (frame_id, width, height) = insert_frame_v17(&state, rf, "boardv17")?;
        preview_frames.push(PurifiedBoardPreviewItem {
            frame_id,
            width,
            height,
            detected_mode,
            source_path,
        });
    }

    Ok(PurifyBoardToPptxResponse {
        saved_path,
        slide_count: preview_frames.len(),
        detected_modes,
        preview_frames,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoReorderBookPagesResponse {
    pub sorted_indices: Vec<usize>,
    pub sorted_paths: Vec<String>,
    pub entries: Vec<BookPageNumberEntry>,
    pub missing_arabic_pages: Vec<u32>,
    pub missing_roman_pages: Vec<String>,
    pub duplicate_pages: Vec<u32>,
    pub already_ordered: bool,
    pub summary: String,
}

#[tauri::command]
pub async fn doc_auto_reorder_book_pages(
    state: State<'_, AppState>,
    image_paths: Vec<String>,
) -> Result<AutoReorderBookPagesResponse, String> {
    if image_paths.is_empty() {
        return Err("请至少选择 2 张拍书扫描页进行印刷页码自动排序".to_string());
    }
    let app_data_dir = state.app_data_dir.clone();
    let ocr_opts = state.default_ocr_options();

    tauri::async_runtime::spawn_blocking(move || {
        let mut page_inputs: Vec<(String, Vec<DocOcrLineBox>, String)> =
            Vec::with_capacity(image_paths.len());
        let capped: Vec<String> = image_paths
            .into_iter()
            .take(MAX_DOC_EXPORT_PAGES)
            .collect();

        for (idx, path) in capped.iter().enumerate() {
            let frame = decode_image_v17(path)?;
            let fid = format!("v17_bookord_{}", idx + 1);
            let (raw_text, boxes) = ocr_frame_boxes_v17(&app_data_dir, &frame, &fid, &ocr_opts);
            let label = Path::new(path)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(path)
                .to_string();
            page_inputs.push((label, boxes, raw_text));
        }

        let report = auto_reorder_book_pages_by_printed_number(&page_inputs);
        let sorted_paths: Vec<String> = report
            .sorted_indices
            .iter()
            .filter_map(|&idx| capped.get(idx).cloned())
            .collect();

        Ok(AutoReorderBookPagesResponse {
            sorted_indices: report.sorted_indices,
            sorted_paths,
            entries: report.entries,
            missing_arabic_pages: report.missing_arabic_pages,
            missing_roman_pages: report.missing_roman_pages,
            duplicate_pages: report.duplicate_pages,
            already_ordered: report.already_ordered,
            summary: report.summary,
        })
    })
    .await
    .map_err(|e| format!("书籍印刷页码自动排序线程异常: {e}"))?
}
