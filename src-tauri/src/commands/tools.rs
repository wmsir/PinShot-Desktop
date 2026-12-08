use crate::commands::capture::{
    open_frame_in_reannotate_overlay, save_frame_with_policy, CaptureActionResponse,
};
use crate::commands::pin::create_and_open_pin;
use crate::state::AppState;
use crate::windows;
use pinshot_core::{
    decode_qr_from_rgba, detect_pii_in_ocr_blocks, encode_rgba_frames_to_pdf,
    format_export_file_name, render_beautified_rgba, stitch_rgba_frames, BeautifyConfig,
    CaptureHistoryItem, CaptureHistoryKind, CaptureSessionData, MultiStitchOptions, OcrResultData,
    PdfExportOptions, PdfPageSizeMode, PiiMatchItem, PinWindowMeta, ProFeatureKey,
    QrScanResultData, MAX_PDF_PAGES,
};
use pinshot_platform::{
    copy_rgba_to_clipboard, copy_text_to_clipboard as platform_copy_text, decode_image_bytes,
    decode_image_file, recognize_rgba_offline, save_bytes_to_download_dir, RgbaFrame,
};
use std::fs;
use std::path::Path;
use tauri::{AppHandle, Emitter, State};

#[tauri::command]
pub fn run_ocr_on_frame(
    app: AppHandle,
    state: State<'_, AppState>,
    frame_id: String,
) -> Result<OcrResultData, String> {
    if !state.is_pro_feature_unlocked(ProFeatureKey::OfflineOcr) {
        state.track_paywall_view(Some(ProFeatureKey::OfflineOcr));
        if let Ok(mut trig) = state.active_paywall_trigger.lock() {
            *trig = Some(ProFeatureKey::OfflineOcr);
        }
        let _ = windows::open_paywall_window(&app);
        return Err("0-MB 原生离线 OCR 识字为 Pro 专业版功能".to_string());
    }

    let frame = state
        .load_frame_or_history(&frame_id)
        .ok_or_else(|| "源图像帧不存在或已释放".to_string())?;

    let result = recognize_rgba_offline(&frame, &frame_id).map_err(|e| e.to_string())?;
    if let Ok(mut active) = state.active_ocr.lock() {
        *active = Some(result.clone());
    }
    windows::open_ocr_result_window(&app)?;
    Ok(result)
}

#[tauri::command]
pub fn run_ocr_on_png(
    app: AppHandle,
    state: State<'_, AppState>,
    png_bytes: Vec<u8>,
) -> Result<OcrResultData, String> {
    if !state.is_pro_feature_unlocked(ProFeatureKey::OfflineOcr) {
        state.track_paywall_view(Some(ProFeatureKey::OfflineOcr));
        if let Ok(mut trig) = state.active_paywall_trigger.lock() {
            *trig = Some(ProFeatureKey::OfflineOcr);
        }
        let _ = windows::open_paywall_window(&app);
        return Err("0-MB 原生离线 OCR 识字为 Pro 专业版功能".to_string());
    }

    let frame = decode_image_bytes(&png_bytes).map_err(|e| e.to_string())?;
    let frame_id = state
        .frames
        .lock()
        .map_err(|_| "frames lock poisoned".to_string())?
        .insert(frame.clone(), "ocr");
    let result = recognize_rgba_offline(&frame, &frame_id).map_err(|e| e.to_string())?;
    if let Ok(mut active) = state.active_ocr.lock() {
        *active = Some(result.clone());
    }
    windows::open_ocr_result_window(&app)?;
    Ok(result)
}

#[tauri::command]
pub fn get_active_ocr_result(state: State<'_, AppState>) -> Result<Option<OcrResultData>, String> {
    let guard = state
        .active_ocr
        .lock()
        .map_err(|_| "active_ocr lock poisoned".to_string())?;
    Ok(guard.clone())
}

#[tauri::command]
pub fn close_ocr_result_window(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    if let Ok(mut active) = state.active_ocr.lock() {
        *active = None;
    }
    windows::close_window_if_open(&app, windows::WINDOW_OCR_RESULT);
    Ok(())
}

/// Runs 100% offline Smart Privacy Auto-Redaction (native OCR + checksum-verified PII detector)
/// without overwriting any active OCR workbench window.
#[tauri::command]
pub fn run_smart_auto_redact(
    app: AppHandle,
    state: State<'_, AppState>,
    png_bytes: Vec<u8>,
) -> Result<Vec<PiiMatchItem>, String> {
    if !state.is_pro_feature_unlocked(ProFeatureKey::OfflineOcr) {
        state.track_paywall_view(Some(ProFeatureKey::OfflineOcr));
        if let Ok(mut trig) = state.active_paywall_trigger.lock() {
            *trig = Some(ProFeatureKey::OfflineOcr);
        }
        if let Ok(mut preserved) = state.active_capture_preserved.lock() {
            *preserved = true;
        }
        let _ = windows::open_paywall_window(&app);
        return Err("智能敏感信息脱敏为 Pro 专业版功能（手动马赛克/模糊永久免费）".to_string());
    }

    let frame = decode_image_bytes(&png_bytes).map_err(|e| e.to_string())?;
    let ocr = recognize_rgba_offline(&frame, "pii_scan").map_err(|e| e.to_string())?;
    Ok(detect_pii_in_ocr_blocks(&ocr.blocks, frame.width, frame.height))
}

#[tauri::command]
pub fn scan_qr_on_frame(
    app: AppHandle,
    state: State<'_, AppState>,
    frame_id: String,
) -> Result<QrScanResultData, String> {
    let frame = state
        .load_frame_or_history(&frame_id)
        .ok_or_else(|| "源图像帧不存在或已释放".to_string())?;
    let res = decode_qr_from_rgba(&frame.rgba, frame.width, frame.height);
    if let Ok(mut active) = state.active_qr.lock() {
        *active = Some(res.clone());
    }
    let _ = app.emit("qr-result-updated", true);
    Ok(res)
}

#[tauri::command]
pub fn scan_qr_on_png(
    app: AppHandle,
    state: State<'_, AppState>,
    png_bytes: Vec<u8>,
) -> Result<QrScanResultData, String> {
    let frame = decode_image_bytes(&png_bytes).map_err(|e| e.to_string())?;
    let res = decode_qr_from_rgba(&frame.rgba, frame.width, frame.height);
    if let Ok(mut active) = state.active_qr.lock() {
        *active = Some(res.clone());
    }
    let _ = app.emit("qr-result-updated", true);
    Ok(res)
}

#[tauri::command]
pub fn get_active_qr_result(state: State<'_, AppState>) -> Result<Option<QrScanResultData>, String> {
    let guard = state
        .active_qr
        .lock()
        .map_err(|_| "active_qr lock poisoned".to_string())?;
    Ok(guard.clone())
}

#[tauri::command]
pub fn copy_text_to_clipboard(text: String) -> Result<(), String> {
    platform_copy_text(&text).map_err(|e| format!("复制文本失败: {e}"))
}

#[tauri::command]
pub fn save_text_file(
    state: State<'_, AppState>,
    content: String,
    target_path: Option<String>,
    prefix: Option<String>,
) -> Result<String, String> {
    if let Some(path_str) = target_path {
        let trimmed = path_str.trim();
        if !trimmed.is_empty() {
            fs::write(trimmed, content.as_bytes()).map_err(|e| format!("写入文本文件失败: {e}"))?;
            return Ok(trimmed.to_string());
        }
    }
    let settings = state
        .settings
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default();
    let tag = prefix
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Text");
    let base = format_export_file_name(&settings.filename_template, tag, None, None);
    let file_name = format!("{base}.txt");
    let saved = save_bytes_to_download_dir(content.as_bytes(), &file_name)
        .map_err(|e| format!("保存文本文件失败: {e}"))?;
    Ok(saved.to_string_lossy().into_owned())
}

#[tauri::command]
pub fn beautify_png_preview(
    state: State<'_, AppState>,
    png_bytes: Vec<u8>,
    config: BeautifyConfig,
) -> Result<String, String> {
    let frame = decode_image_bytes(&png_bytes).map_err(|e| e.to_string())?;
    let (rgba, w, h) = render_beautified_rgba(&frame.rgba, frame.width, frame.height, &config)?;
    let beautified = RgbaFrame::new(w, h, rgba).map_err(|e| e.to_string())?;
    let frame_id = state
        .frames
        .lock()
        .map_err(|_| "frames lock poisoned".to_string())?
        .insert(beautified, "beautify");
    Ok(frame_id)
}

// --- History & Multi-Image Collage Stitching ---

#[tauri::command]
pub fn list_history(state: State<'_, AppState>) -> Result<Vec<CaptureHistoryItem>, String> {
    let guard = state
        .history
        .lock()
        .map_err(|_| "history lock poisoned".to_string())?;
    Ok(guard.clone())
}

#[tauri::command]
pub fn delete_history_item(
    app: AppHandle,
    state: State<'_, AppState>,
    history_id: String,
) -> Result<(), String> {
    let mut guard = state
        .history
        .lock()
        .map_err(|_| "history lock poisoned".to_string())?;
    if let Some(pos) = guard.iter().position(|h| h.id == history_id) {
        let removed = guard.remove(pos);
        if !removed.file_path.is_empty() {
            let _ = fs::remove_file(&removed.file_path);
        }
        if let Some(thumb) = &removed.thumbnail_path {
            let _ = fs::remove_file(thumb);
        }
        state.persist_history(&guard);
    }
    let _ = app.emit("history-updated", true);
    Ok(())
}

#[tauri::command]
pub fn clear_all_history(app: AppHandle, state: State<'_, AppState>) -> Result<u32, String> {
    let mut count = 0u32;
    {
        let mut guard = state
            .history
            .lock()
            .map_err(|_| "history lock poisoned".to_string())?;
        for item in guard.drain(..) {
            if !item.file_path.is_empty() && fs::remove_file(&item.file_path).is_ok() {
                count = count.saturating_add(1);
            }
            if let Some(thumb) = &item.thumbnail_path {
                let _ = fs::remove_file(thumb);
            }
        }
        state.persist_history(&guard);
    }
    count = count.saturating_add(state.prune_orphaned_history_files());
    let _ = app.emit("history-updated", true);
    Ok(count)
}

#[tauri::command]
pub fn re_edit_history_item(
    app: AppHandle,
    state: State<'_, AppState>,
    history_id: String,
) -> Result<CaptureSessionData, String> {
    let item = state
        .history
        .lock()
        .map_err(|_| "history lock poisoned".to_string())?
        .iter()
        .find(|h| h.id == history_id)
        .cloned()
        .ok_or_else(|| "未找到目标历史记录".to_string())?;

    if matches!(item.kind, CaptureHistoryKind::Recording | CaptureHistoryKind::Gif) {
        return Err("视频或 GIF 记录不支持图片标注重编辑".to_string());
    }
    let frame = decode_image_file(Path::new(&item.file_path))
        .map_err(|e| format!("读取历史图片失败: {e}"))?;
    open_frame_in_reannotate_overlay(&app, &state, frame, "reedit", None)
}

#[tauri::command]
pub fn pin_history_item(
    app: AppHandle,
    state: State<'_, AppState>,
    history_id: String,
) -> Result<PinWindowMeta, String> {
    if !state.is_pro_feature_unlocked(ProFeatureKey::UnlimitedPin) {
        state.track_paywall_view(Some(ProFeatureKey::UnlimitedPin));
        if let Ok(mut trig) = state.active_paywall_trigger.lock() {
            *trig = Some(ProFeatureKey::UnlimitedPin);
        }
        let _ = windows::open_paywall_window(&app);
        return Err("免费版同时支持 1 张置顶贴图，升级 Pro 可解锁无限张贴图".to_string());
    }

    let item = state
        .history
        .lock()
        .map_err(|_| "history lock poisoned".to_string())?
        .iter()
        .find(|h| h.id == history_id)
        .cloned()
        .ok_or_else(|| "未找到目标历史记录".to_string())?;

    let frame = decode_image_file(Path::new(&item.file_path))
        .map_err(|e| format!("读取历史图片失败: {e}"))?;
    let (w, h) = (frame.width, frame.height);
    let fid = state
        .frames
        .lock()
        .map_err(|_| "frames lock poisoned".to_string())?
        .insert_pinned(frame, "hist_pin");
    create_and_open_pin(&app, &state, fid, w, h, None, false, None)
}

#[tauri::command]
pub fn copy_history_item(state: State<'_, AppState>, history_id: String) -> Result<(), String> {
    let item = state
        .history
        .lock()
        .map_err(|_| "history lock poisoned".to_string())?
        .iter()
        .find(|h| h.id == history_id)
        .cloned()
        .ok_or_else(|| "未找到目标历史记录".to_string())?;
    let frame = decode_image_file(Path::new(&item.file_path))
        .map_err(|e| format!("读取历史图片失败: {e}"))?;
    copy_rgba_to_clipboard(&frame).map_err(|e| format!("复制图片失败: {e}"))
}

#[tauri::command]
pub fn stitch_history_items(
    app: AppHandle,
    state: State<'_, AppState>,
    history_ids: Vec<String>,
    options: MultiStitchOptions,
    action: String,
    target_path: Option<String>,
) -> Result<CaptureActionResponse, String> {
    if !state.is_pro_feature_unlocked(ProFeatureKey::ScreenRecord) {
        state.track_paywall_view(Some(ProFeatureKey::ScreenRecord));
        if let Ok(mut trig) = state.active_paywall_trigger.lock() {
            *trig = Some(ProFeatureKey::ScreenRecord);
        }
        let _ = windows::open_paywall_window(&app);
        return Err("多图拼图为 Pro 专业版功能".to_string());
    }
    if !(2..=6).contains(&history_ids.len()) {
        return Err("请选择 2 至 6 张图片进行拼图".to_string());
    }

    let items = state
        .history
        .lock()
        .map_err(|_| "history lock poisoned".to_string())?
        .clone();

    let mut loaded: Vec<RgbaFrame> = Vec::with_capacity(history_ids.len());
    for id in &history_ids {
        if let Some(item) = items.iter().find(|h| h.id == *id) {
            if !matches!(item.kind, CaptureHistoryKind::Recording | CaptureHistoryKind::Gif) {
                let f = decode_image_file(Path::new(&item.file_path))
                    .map_err(|e| format!("读取拼图素材失败: {e}"))?;
                loaded.push(f);
            }
        }
    }
    if loaded.len() < 2 {
        return Err("有效图片素材不足 2 张".to_string());
    }

    let refs: Vec<(&[u8], u32, u32)> = loaded
        .iter()
        .map(|f| (f.rgba.as_slice(), f.width, f.height))
        .collect();
    let (rgba, w, h) = stitch_rgba_frames(&refs, &options)?;
    let stitched = RgbaFrame::new(w, h, rgba).map_err(|e| e.to_string())?;
    state.save_capture_to_history_if_enabled(
        &stitched,
        &format!("多图拼图 ({} 张)", loaded.len()),
        CaptureHistoryKind::LongScreenshot,
        "",
    );

    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
    let _ = app.emit("history-updated", true);

    match action.trim().to_ascii_lowercase().as_str() {
        "pin" => {
            let fid = state
                .frames
                .lock()
                .map_err(|_| "frames lock poisoned".to_string())?
                .insert_pinned(stitched, "stitch_pin");
            let meta = create_and_open_pin(&app, &state, fid.clone(), w, h, None, false, None)?;
            Ok(CaptureActionResponse {
                action: "pin".to_string(),
                success: true,
                saved_path: String::new(),
                frame_id: fid,
                message: "拼图已置顶贴图".to_string(),
                pin_meta: Some(meta),
            })
        }
        "save" => {
            let saved = save_frame_with_policy(&stitched, "Stitch", &settings, target_path.as_deref())?;
            Ok(CaptureActionResponse {
                action: "save".to_string(),
                success: true,
                saved_path: saved.clone(),
                frame_id: String::new(),
                message: format!("拼图已保存至 {saved}"),
                pin_meta: None,
            })
        }
        _ => {
            copy_rgba_to_clipboard(&stitched).map_err(|e| format!("复制拼图失败: {e}"))?;
            Ok(CaptureActionResponse {
                action: "copy".to_string(),
                success: true,
                saved_path: String::new(),
                frame_id: String::new(),
                message: "拼图已复制到系统剪贴板".to_string(),
                pin_meta: None,
            })
        }
    }
}

/// Exports 1..=50 selected image history items into a pure-Rust multi-page PDF 1.4 document.
#[tauri::command]
pub fn export_history_to_pdf(
    app: AppHandle,
    state: State<'_, AppState>,
    history_ids: Vec<String>,
    page_size_mode: String,
    target_path: Option<String>,
) -> Result<String, String> {
    if history_ids.is_empty() {
        return Err("请至少选择 1 张历史图片导出 PDF".to_string());
    }
    if history_ids.len() > MAX_PDF_PAGES {
        return Err(format!("单次最多支持导出 {MAX_PDF_PAGES} 页 PDF"));
    }

    let items = state
        .history
        .lock()
        .map_err(|_| "history lock poisoned".to_string())?
        .clone();

    let mut frames: Vec<(u32, u32, Vec<u8>)> = Vec::with_capacity(history_ids.len());
    for id in &history_ids {
        if let Some(item) = items.iter().find(|h| h.id == *id) {
            if item.kind != CaptureHistoryKind::Recording && !item.file_path.is_empty() {
                let decoded = decode_image_file(Path::new(&item.file_path))
                    .map_err(|e| format!("读取历史图片失败: {e}"))?;
                frames.push((decoded.width, decoded.height, decoded.rgba));
            }
        }
    }
    if frames.is_empty() {
        return Err("所选历史记录中不包含可导出的图片素材".to_string());
    }

    let mode = match page_size_mode.trim().to_ascii_lowercase().as_str() {
        "a4_portrait" | "a4" | "a4portrait" => PdfPageSizeMode::A4Portrait,
        _ => PdfPageSizeMode::FitImage,
    };
    let opts = PdfExportOptions {
        page_size_mode: mode,
        ..PdfExportOptions::default()
    };
    let pdf_bytes = encode_rgba_frames_to_pdf(&frames, &opts)?;

    let saved_path = if let Some(path_str) = target_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        fs::write(path_str, &pdf_bytes).map_err(|e| format!("写入 PDF 文件失败: {e}"))?;
        path_str.to_string()
    } else {
        let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
        let base = format_export_file_name(&settings.filename_template, "Export", None, None);
        let file_name = format!("{base}.pdf");
        let saved = save_bytes_to_download_dir(&pdf_bytes, &file_name)
            .map_err(|e| format!("保存 PDF 到下载目录失败: {e}"))?;
        saved.to_string_lossy().into_owned()
    };

    windows::maybe_show_tray_toast(
        &app,
        &state,
        "PDF 导出成功",
        &format!("已合并 {} 页并保存至 {}", frames.len(), saved_path),
        "success",
    );
    Ok(saved_path)
}
