use crate::commands::capture::{
    clamp_rect_to_bounds, decode_binary_image_payload, extract_raw_ipc_bytes,
    open_frame_in_reannotate_overlay_async, parse_framed_binary_payload, save_frame_with_policy,
    BinaryImageMeta, CaptureActionResponse,
};
use crate::commands::pin::create_and_open_pin;
use crate::state::AppState;
use crate::windows;
use pinshot_core::{
    decode_qr_from_rgba, detect_pii_in_ocr_blocks, encode_rgba_frames_to_pdf,
    format_export_file_name, render_beautified_rgba, stitch_rgba_frames, BeautifyConfig,
    CaptureHistoryItem, CaptureHistoryKind, CaptureSessionData, MultiStitchOptions, OcrResultData,
    PdfExportOptions, PdfPageSizeMode, PiiMatchItem, PinWindowMeta, ProFeatureKey,
    QrScanResultData, RectArea, MAX_PDF_PAGES,
};
use pinshot_platform::{
    copy_rgba_to_clipboard, copy_text_to_clipboard as platform_copy_text, crop_rgba,
    decode_image_bytes, decode_image_file, recognize_rgba_offline, save_bytes_to_download_dir,
    RgbaFrame,
};
use serde::Deserialize;
use std::fs;
use std::path::Path;
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BinaryBeautifyMeta {
    config: BeautifyConfig,
    #[serde(default)]
    pixel_format: Option<String>,
    #[serde(default)]
    width: Option<u32>,
    #[serde(default)]
    height: Option<u32>,
}

async fn check_pro_feature_async(app: &AppHandle, feature: ProFeatureKey) -> Result<bool, String> {
    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        app_bg.state::<AppState>().is_pro_feature_unlocked(feature)
    })
    .await
    .map_err(|e| format!("校验授权状态失败: {e}"))
}

async fn crop_stored_frame_async(
    app: &AppHandle,
    frame_id: String,
    crop_rect: RectArea,
) -> Result<RgbaFrame, String> {
    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let source = st
            .load_frame_or_history(&frame_id)
            .ok_or_else(|| "源图像帧不存在或已释放".to_string())?;
        let safe = clamp_rect_to_bounds(crop_rect, source.width, source.height)
            .ok_or_else(|| "选区超出画面边界，请重新框选".to_string())?;
        crop_rgba(&source, safe).map_err(|e| format!("裁剪选区失败: {e}"))
    })
    .await
    .map_err(|e| format!("裁剪图像线程异常: {e}"))?
}

async fn decode_framed_binary_image_async(raw_bytes: Vec<u8>) -> Result<RgbaFrame, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (meta_bytes, payload_bytes) = parse_framed_binary_payload(&raw_bytes)?;
        let meta: BinaryImageMeta = if meta_bytes.is_empty() {
            BinaryImageMeta::default()
        } else {
            serde_json::from_slice(meta_bytes)
                .map_err(|e| format!("解析二进制图像元数据失败: {e}"))?
        };
        decode_binary_image_payload(
            payload_bytes,
            meta.pixel_format.as_deref(),
            meta.width,
            meta.height,
        )
    })
    .await
    .map_err(|e| format!("解码二进制图像线程异常: {e}"))?
}

async fn finish_ocr_on_frame(
    app: AppHandle,
    state: &AppState,
    frame: RgbaFrame,
) -> Result<OcrResultData, String> {
    let (frame_id, entry) = state
        .frames
        .lock()
        .map_err(|_| "frames lock poisoned".to_string())?
        .insert_and_get_entry(frame.clone(), "ocr");
    tauri::async_runtime::spawn_blocking(move || {
        let _ = entry.encoded_png();
    });

    let fid = frame_id.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        recognize_rgba_offline(&frame, &fid).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("离线 OCR 线程异常: {e}"))??;

    if let Ok(mut active) = state.active_ocr.lock() {
        *active = Some(result.clone());
    }
    windows::open_ocr_result_window(&app)?;
    Ok(result)
}

async fn ensure_ocr_pro_or_paywall(
    app: &AppHandle,
    state: &AppState,
    preserve_capture: bool,
    err_msg: &str,
) -> Result<(), String> {
    if check_pro_feature_async(app, ProFeatureKey::OfflineOcr).await? {
        return Ok(());
    }
    let app_pw = app.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        app_pw
            .state::<AppState>()
            .track_paywall_view(Some(ProFeatureKey::OfflineOcr));
    })
    .await;
    if let Ok(mut trig) = state.active_paywall_trigger.lock() {
        *trig = Some(ProFeatureKey::OfflineOcr);
    }
    if preserve_capture {
        if let Ok(mut preserved) = state.active_capture_preserved.lock() {
            *preserved = true;
        }
    }
    let _ = windows::open_paywall_window(app);
    Err(err_msg.to_string())
}

#[tauri::command]
pub async fn run_ocr_on_frame(
    app: AppHandle,
    state: State<'_, AppState>,
    frame_id: String,
) -> Result<OcrResultData, String> {
    ensure_ocr_pro_or_paywall(
        &app,
        &state,
        false,
        "0-MB 原生离线 OCR 识字为 Pro 专业版功能",
    )
    .await?;

    let app_bg = app.clone();
    let fid = frame_id.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let frame = st
            .load_frame_or_history(&fid)
            .ok_or_else(|| "源图像帧不存在或已释放".to_string())?;
        recognize_rgba_offline(&frame, &fid).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("离线 OCR 线程异常: {e}"))??;

    if let Ok(mut active) = state.active_ocr.lock() {
        *active = Some(result.clone());
    }
    windows::open_ocr_result_window(&app)?;
    Ok(result)
}

#[tauri::command]
pub async fn run_ocr_on_png(
    app: AppHandle,
    state: State<'_, AppState>,
    png_bytes: Vec<u8>,
) -> Result<OcrResultData, String> {
    ensure_ocr_pro_or_paywall(
        &app,
        &state,
        false,
        "0-MB 原生离线 OCR 识字为 Pro 专业版功能",
    )
    .await?;

    let frame = tauri::async_runtime::spawn_blocking(move || {
        decode_image_bytes(&png_bytes).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("解码 PNG 线程异常: {e}"))??;

    finish_ocr_on_frame(app, &state, frame).await
}

#[tauri::command]
pub async fn run_ocr_on_binary(
    app: AppHandle,
    state: State<'_, AppState>,
    request: tauri::ipc::Request<'_>,
) -> Result<OcrResultData, String> {
    let raw_bytes = extract_raw_ipc_bytes(request)?;
    ensure_ocr_pro_or_paywall(
        &app,
        &state,
        false,
        "0-MB 原生离线 OCR 识字为 Pro 专业版功能",
    )
    .await?;

    let frame = decode_framed_binary_image_async(raw_bytes).await?;
    finish_ocr_on_frame(app, &state, frame).await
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
pub async fn close_ocr_result_window(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    if let Ok(mut active) = state.active_ocr.lock() {
        *active = None;
    }
    windows::close_window_if_open(&app, windows::WINDOW_OCR_RESULT);
    Ok(())
}

/// Runs 100% offline Smart Privacy Auto-Redaction (native OCR + checksum-verified PII detector)
/// without overwriting any active OCR workbench window.
#[tauri::command]
pub async fn run_smart_auto_redact(
    app: AppHandle,
    state: State<'_, AppState>,
    png_bytes: Vec<u8>,
) -> Result<Vec<PiiMatchItem>, String> {
    ensure_ocr_pro_or_paywall(
        &app,
        &state,
        true,
        "智能敏感信息脱敏为 Pro 专业版功能（手动马赛克/模糊永久免费）",
    )
    .await?;

    tauri::async_runtime::spawn_blocking(move || {
        let frame = decode_image_bytes(&png_bytes).map_err(|e| e.to_string())?;
        let ocr = recognize_rgba_offline(&frame, "pii_scan").map_err(|e| e.to_string())?;
        Ok(detect_pii_in_ocr_blocks(&ocr.blocks, frame.width, frame.height))
    })
    .await
    .map_err(|e| format!("智能脱敏扫描线程异常: {e}"))?
}

/// Zero-IPC region fast path for Smart Privacy Auto-Redaction on an unannotated capture selection.
#[tauri::command]
pub async fn run_smart_auto_redact_region(
    app: AppHandle,
    state: State<'_, AppState>,
    frame_id: String,
    crop_rect: RectArea,
) -> Result<Vec<PiiMatchItem>, String> {
    ensure_ocr_pro_or_paywall(
        &app,
        &state,
        true,
        "智能敏感信息脱敏为 Pro 专业版功能（手动马赛克/模糊永久免费）",
    )
    .await?;

    let frame = crop_stored_frame_async(&app, frame_id, crop_rect).await?;
    tauri::async_runtime::spawn_blocking(move || {
        let ocr = recognize_rgba_offline(&frame, "pii_scan").map_err(|e| e.to_string())?;
        Ok(detect_pii_in_ocr_blocks(&ocr.blocks, frame.width, frame.height))
    })
    .await
    .map_err(|e| format!("智能脱敏扫描线程异常: {e}"))?
}

/// Framed binary IPC fast path for Smart Privacy Auto-Redaction (`rgba` or `png` payload).
#[tauri::command]
pub async fn run_smart_auto_redact_binary(
    app: AppHandle,
    state: State<'_, AppState>,
    request: tauri::ipc::Request<'_>,
) -> Result<Vec<PiiMatchItem>, String> {
    let raw_bytes = extract_raw_ipc_bytes(request)?;
    ensure_ocr_pro_or_paywall(
        &app,
        &state,
        true,
        "智能敏感信息脱敏为 Pro 专业版功能（手动马赛克/模糊永久免费）",
    )
    .await?;

    let frame = decode_framed_binary_image_async(raw_bytes).await?;
    tauri::async_runtime::spawn_blocking(move || {
        let ocr = recognize_rgba_offline(&frame, "pii_scan").map_err(|e| e.to_string())?;
        Ok(detect_pii_in_ocr_blocks(&ocr.blocks, frame.width, frame.height))
    })
    .await
    .map_err(|e| format!("智能脱敏扫描线程异常: {e}"))?
}

#[tauri::command]
pub async fn scan_qr_on_frame(
    app: AppHandle,
    state: State<'_, AppState>,
    frame_id: String,
) -> Result<QrScanResultData, String> {
    let app_bg = app.clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let frame = st
            .load_frame_or_history(&frame_id)
            .ok_or_else(|| "源图像帧不存在或已释放".to_string())?;
        Ok::<_, String>(decode_qr_from_rgba(&frame.rgba, frame.width, frame.height))
    })
    .await
    .map_err(|e| format!("二维码识别线程异常: {e}"))??;

    if let Ok(mut active) = state.active_qr.lock() {
        *active = Some(res.clone());
    }
    let _ = app.emit("qr-result-updated", true);
    Ok(res)
}

#[tauri::command]
pub async fn scan_qr_on_png(
    app: AppHandle,
    state: State<'_, AppState>,
    png_bytes: Vec<u8>,
) -> Result<QrScanResultData, String> {
    let res = tauri::async_runtime::spawn_blocking(move || {
        let frame = decode_image_bytes(&png_bytes).map_err(|e| e.to_string())?;
        Ok::<_, String>(decode_qr_from_rgba(&frame.rgba, frame.width, frame.height))
    })
    .await
    .map_err(|e| format!("二维码识别线程异常: {e}"))??;

    if let Ok(mut active) = state.active_qr.lock() {
        *active = Some(res.clone());
    }
    let _ = app.emit("qr-result-updated", true);
    Ok(res)
}

/// Zero-IPC region fast path for offline QR scanning on an unannotated capture selection.
#[tauri::command]
pub async fn scan_qr_on_region(
    app: AppHandle,
    state: State<'_, AppState>,
    frame_id: String,
    crop_rect: RectArea,
) -> Result<QrScanResultData, String> {
    let frame = crop_stored_frame_async(&app, frame_id, crop_rect).await?;
    let res = tauri::async_runtime::spawn_blocking(move || {
        decode_qr_from_rgba(&frame.rgba, frame.width, frame.height)
    })
    .await
    .map_err(|e| format!("二维码识别线程异常: {e}"))?;

    if let Ok(mut active) = state.active_qr.lock() {
        *active = Some(res.clone());
    }
    let _ = app.emit("qr-result-updated", true);
    Ok(res)
}

/// Framed binary IPC fast path for offline QR scanning (`rgba` or `png` payload).
#[tauri::command]
pub async fn scan_qr_on_binary(
    app: AppHandle,
    state: State<'_, AppState>,
    request: tauri::ipc::Request<'_>,
) -> Result<QrScanResultData, String> {
    let raw_bytes = extract_raw_ipc_bytes(request)?;
    let frame = decode_framed_binary_image_async(raw_bytes).await?;
    let res = tauri::async_runtime::spawn_blocking(move || {
        decode_qr_from_rgba(&frame.rgba, frame.width, frame.height)
    })
    .await
    .map_err(|e| format!("二维码识别线程异常: {e}"))?;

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
pub async fn copy_text_to_clipboard(text: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        platform_copy_text(&text).map_err(|e| format!("复制文本失败: {e}"))
    })
    .await
    .map_err(|e| format!("复制文本线程异常: {e}"))?
}

#[tauri::command]
pub async fn save_text_file(
    state: State<'_, AppState>,
    content: String,
    target_path: Option<String>,
    prefix: Option<String>,
) -> Result<String, String> {
    let settings = state
        .settings
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(path_str) = target_path {
            let trimmed = path_str.trim();
            if !trimmed.is_empty() {
                fs::write(trimmed, content.as_bytes())
                    .map_err(|e| format!("写入文本文件失败: {e}"))?;
                return Ok(trimmed.to_string());
            }
        }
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
    })
    .await
    .map_err(|e| format!("保存文本文件线程异常: {e}"))?
}

#[tauri::command]
pub async fn beautify_png_preview(
    state: State<'_, AppState>,
    png_bytes: Vec<u8>,
    config: BeautifyConfig,
) -> Result<String, String> {
    let beautified = tauri::async_runtime::spawn_blocking(move || {
        let frame = decode_image_bytes(&png_bytes).map_err(|e| e.to_string())?;
        let (rgba, w, h) = render_beautified_rgba(&frame.rgba, frame.width, frame.height, &config)?;
        RgbaFrame::new(w, h, rgba).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("美化预览线程异常: {e}"))??;

    let (frame_id, entry) = state
        .frames
        .lock()
        .map_err(|_| "frames lock poisoned".to_string())?
        .insert_and_get_entry(beautified, "beautify");
    tauri::async_runtime::spawn_blocking(move || {
        let _ = entry.encoded_png();
    });
    Ok(frame_id)
}

/// Framed binary IPC fast path for Beautify preview (`meta = { config, pixelFormat, width, height }`).
#[tauri::command]
pub async fn beautify_binary_preview(
    state: State<'_, AppState>,
    request: tauri::ipc::Request<'_>,
) -> Result<String, String> {
    let raw_bytes = extract_raw_ipc_bytes(request)?;

    let beautified = tauri::async_runtime::spawn_blocking(move || {
        let (meta_bytes, payload_bytes) = parse_framed_binary_payload(&raw_bytes)?;
        let meta: BinaryBeautifyMeta = serde_json::from_slice(meta_bytes)
            .map_err(|e| format!("解析美化预览元数据失败: {e}"))?;
        let frame = decode_binary_image_payload(
            payload_bytes,
            meta.pixel_format.as_deref(),
            meta.width,
            meta.height,
        )?;
        let (rgba, w, h) =
            render_beautified_rgba(&frame.rgba, frame.width, frame.height, &meta.config)?;
        RgbaFrame::new(w, h, rgba).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("美化预览线程异常: {e}"))??;

    let (frame_id, entry) = state
        .frames
        .lock()
        .map_err(|_| "frames lock poisoned".to_string())?
        .insert_and_get_entry(beautified, "beautify");
    tauri::async_runtime::spawn_blocking(move || {
        let _ = entry.encoded_png();
    });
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
pub async fn delete_history_item(app: AppHandle, history_id: String) -> Result<(), String> {
    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let mut guard = st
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
            st.persist_history(&guard);
        }
        Ok::<(), String>(())
    })
    .await
    .map_err(|e| format!("删除历史记录线程异常: {e}"))??;

    let _ = app.emit("history-updated", true);
    Ok(())
}

#[tauri::command]
pub async fn clear_all_history(app: AppHandle) -> Result<u32, String> {
    let app_bg = app.clone();
    let count = tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let mut count = 0u32;
        {
            let mut guard = st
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
            st.persist_history(&guard);
        }
        Ok::<u32, String>(count.saturating_add(st.prune_orphaned_history_files()))
    })
    .await
    .map_err(|e| format!("清空历史记录线程异常: {e}"))??;

    let _ = app.emit("history-updated", true);
    Ok(count)
}

#[tauri::command]
pub async fn re_edit_history_item(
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
    let path = item.file_path;
    let frame = tauri::async_runtime::spawn_blocking(move || {
        decode_image_file(Path::new(&path)).map_err(|e| format!("读取历史图片失败: {e}"))
    })
    .await
    .map_err(|e| format!("读取历史图片线程异常: {e}"))??;

    open_frame_in_reannotate_overlay_async(&app, &state, frame, "reedit", None).await
}

#[tauri::command]
pub async fn pin_history_item(
    app: AppHandle,
    state: State<'_, AppState>,
    history_id: String,
) -> Result<PinWindowMeta, String> {
    if !check_pro_feature_async(&app, ProFeatureKey::UnlimitedPin).await? {
        let app_pw = app.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || {
            app_pw
                .state::<AppState>()
                .track_paywall_view(Some(ProFeatureKey::UnlimitedPin));
        })
        .await;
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

    let path = item.file_path;
    let frame = tauri::async_runtime::spawn_blocking(move || {
        decode_image_file(Path::new(&path)).map_err(|e| format!("读取历史图片失败: {e}"))
    })
    .await
    .map_err(|e| format!("读取历史图片线程异常: {e}"))??;

    let (w, h) = (frame.width, frame.height);
    let (fid, entry) = {
        let mut store = state
            .frames
            .lock()
            .map_err(|_| "frames lock poisoned".to_string())?;
        let (fid, ent) = store.insert_and_get_entry(frame, "hist_pin");
        store.mark_pinned(&fid);
        (fid, ent)
    };
    tauri::async_runtime::spawn_blocking(move || {
        let _ = entry.encoded_png();
    });
    create_and_open_pin(&app, &state, fid, w, h, None, false, None)
}

#[tauri::command]
pub async fn copy_history_item(
    state: State<'_, AppState>,
    history_id: String,
) -> Result<(), String> {
    let item = state
        .history
        .lock()
        .map_err(|_| "history lock poisoned".to_string())?
        .iter()
        .find(|h| h.id == history_id)
        .cloned()
        .ok_or_else(|| "未找到目标历史记录".to_string())?;
    let path = item.file_path;
    tauri::async_runtime::spawn_blocking(move || {
        let frame =
            decode_image_file(Path::new(&path)).map_err(|e| format!("读取历史图片失败: {e}"))?;
        copy_rgba_to_clipboard(&frame).map_err(|e| format!("复制图片失败: {e}"))
    })
    .await
    .map_err(|e| format!("复制历史图片线程异常: {e}"))?
}

#[tauri::command]
pub async fn stitch_history_items(
    app: AppHandle,
    state: State<'_, AppState>,
    history_ids: Vec<String>,
    options: MultiStitchOptions,
    action: String,
    target_path: Option<String>,
) -> Result<CaptureActionResponse, String> {
    if !check_pro_feature_async(&app, ProFeatureKey::ScreenRecord).await? {
        let app_pw = app.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || {
            app_pw
                .state::<AppState>()
                .track_paywall_view(Some(ProFeatureKey::ScreenRecord));
        })
        .await;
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
    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();

    let (stitched, loaded_count) = tauri::async_runtime::spawn_blocking(move || {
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
        Ok::<_, String>((stitched, loaded.len()))
    })
    .await
    .map_err(|e| format!("多图拼图线程异常: {e}"))??;

    let (w, h) = (stitched.width, stitched.height);
    let stitched_bg = stitched.clone();
    let app_hist = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        app_hist
            .state::<AppState>()
            .save_capture_to_history_if_enabled(
                &stitched_bg,
                &format!("多图拼图 ({loaded_count} 张)"),
                CaptureHistoryKind::LongScreenshot,
                "",
            );
        let _ = app_hist.emit("history-updated", true);
    });

    match action.trim().to_ascii_lowercase().as_str() {
        "pin" => {
            let (fid, entry) = {
                let mut store = state
                    .frames
                    .lock()
                    .map_err(|_| "frames lock poisoned".to_string())?;
                let (fid, ent) = store.insert_and_get_entry(stitched, "stitch_pin");
                store.mark_pinned(&fid);
                (fid, ent)
            };
            tauri::async_runtime::spawn_blocking(move || {
                let _ = entry.encoded_png();
            });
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
            let saved = tauri::async_runtime::spawn_blocking(move || {
                save_frame_with_policy(&stitched, "Stitch", &settings, target_path.as_deref())
            })
            .await
            .map_err(|e| format!("保存拼图线程异常: {e}"))??;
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
            tauri::async_runtime::spawn_blocking(move || {
                copy_rgba_to_clipboard(&stitched).map_err(|e| format!("复制拼图失败: {e}"))
            })
            .await
            .map_err(|e| format!("复制拼图线程异常: {e}"))??;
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
pub async fn export_history_to_pdf(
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
    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();

    let (saved_path, page_count) = tauri::async_runtime::spawn_blocking(move || {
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
            let base = format_export_file_name(&settings.filename_template, "Export", None, None);
            let file_name = format!("{base}.pdf");
            let saved = save_bytes_to_download_dir(&pdf_bytes, &file_name)
                .map_err(|e| format!("保存 PDF 到下载目录失败: {e}"))?;
            saved.to_string_lossy().into_owned()
        };
        Ok::<_, String>((saved_path, frames.len()))
    })
    .await
    .map_err(|e| format!("导出 PDF 线程异常: {e}"))??;

    windows::maybe_show_tray_toast(
        &app,
        &state,
        "PDF 导出成功",
        &format!("已合并 {page_count} 页并保存至 {saved_path}"),
        "success",
    );
    Ok(saved_path)
}
