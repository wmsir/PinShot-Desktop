use crate::commands::capture::normalize_local_image_path;
use crate::state::{validate_export_target_path, AppState};
use pinshot_core::doc_scanner::{
    apply_doc_scan_filter_rgba, build_docx_from_pages, build_pdf_from_jpegs,
    build_pptx_from_jpegs, compose_id_card_a4_rgba, detect_document_quad_rgba,
    encode_rgba_to_jpeg, perspective_warp_rgba, DocQuad, DocScanFilter, IdCardLayoutKind,
    MAX_DOC_EXPORT_PAGES,
};
use pinshot_core::ImageExportFormat;
use pinshot_platform::{
    copy_rgba_to_clipboard, decode_image_file, decode_photo_file_universal, encode_rgba_image,
    recognize_rgba_unified, RgbaFrame, MAX_PHOTO_DECODE_DIMENSION,
};
use std::fs;
use std::path::{Path, PathBuf};
use tauri::State;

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
        if matches!(comp, std::path::Component::ParentDir) {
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
) -> Result<serde_json::Value, String> {
    let frame = tauri::async_runtime::spawn_blocking(move || {
        let src = decode_doc_source_frame(&file_path)?;
        let (mut warped, out_w, out_h) =
            perspective_warp_rgba(&src.rgba, src.width, src.height, &quad)?;
        apply_doc_scan_filter_rgba(&mut warped, out_w, out_h, filter);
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
