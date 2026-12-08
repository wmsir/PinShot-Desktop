use crate::state::AppState;
use crate::windows;
use pinshot_core::{
    decode_qr_from_rgba, detect_smart_snap_regions, format_export_file_name,
    render_beautified_rgba, BeautifyConfig, CaptureHistoryKind, CaptureMode, CaptureSessionData,
    ColorSwatchItem, DisplayTargetInfo, ImageExportFormat, LastCaptureRegion, PinWindowMeta,
    PixelColorSample, ProFeatureKey, RectArea,
};
use pinshot_platform::{
    capture_display, capture_window_by_id, copy_rgba_to_clipboard, copy_text_to_clipboard,
    create_color_swatch, crop_rgba, decode_image_bytes, decode_image_file, encode_rgba_image,
    list_displays as platform_list_displays, list_visible_window_rects, now_epoch_ms,
    sample_rgba_color, save_rgba_to_download_dir, RgbaFrame,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter, State};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureActionResponse {
    pub action: String,
    pub success: bool,
    pub saved_path: String,
    pub frame_id: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pin_meta: Option<PinWindowMeta>,
}

#[tauri::command]
pub fn list_displays() -> Result<Vec<DisplayTargetInfo>, String> {
    platform_list_displays().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn start_capture(
    app: AppHandle,
    state: State<'_, AppState>,
    mode: Option<CaptureMode>,
    display_id: Option<u32>,
) -> Result<CaptureSessionData, String> {
    let target_mode = mode.unwrap_or(CaptureMode::Standard);
    if target_mode == CaptureMode::Ocr && !state.is_pro_feature_unlocked(ProFeatureKey::OfflineOcr) {
        state.track_paywall_view(Some(ProFeatureKey::OfflineOcr));
        if let Ok(mut trig) = state.active_paywall_trigger.lock() {
            *trig = Some(ProFeatureKey::OfflineOcr);
        }
        let _ = windows::open_paywall_window(&app);
        return Err("离线 OCR 识字为 Pro 专业版功能，请先开启免费试用或升级".to_string());
    }
    if target_mode == CaptureMode::Scroll
        && !state.is_pro_feature_unlocked(ProFeatureKey::LongScreenshot)
    {
        state.track_paywall_view(Some(ProFeatureKey::LongScreenshot));
        if let Ok(mut trig) = state.active_paywall_trigger.lock() {
            *trig = Some(ProFeatureKey::LongScreenshot);
        }
        let _ = windows::open_paywall_window(&app);
        return Err("滚动长截图为 Pro 专业版功能，请先开启免费试用或升级".to_string());
    }
    if target_mode == CaptureMode::GifRegion
        && !state.is_pro_feature_unlocked(ProFeatureKey::ScreenRecord)
    {
        state.track_paywall_view(Some(ProFeatureKey::ScreenRecord));
        if let Ok(mut trig) = state.active_paywall_trigger.lock() {
            *trig = Some(ProFeatureKey::ScreenRecord);
        }
        let _ = windows::open_paywall_window(&app);
        return Err("区域 GIF 录制为 Pro 专业版功能，请先开启免费试用或升级".to_string());
    }

    let settings = state
        .settings
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default();
    let chosen_display = display_id.or(if settings.selected_display_id >= 0 {
        Some(settings.selected_display_id as u32)
    } else {
        None
    });

    windows::hide_main_window(&app);
    windows::hide_overlay_window(&app);
    thread::sleep(Duration::from_millis(90));

    let (display_info, frame) =
        capture_display(chosen_display).map_err(|e| format!("截屏失败: {e}"))?;
    let window_rects = list_visible_window_rects(
        display_info.x,
        display_info.y,
        display_info.width_px,
        display_info.height_px,
        display_info.scale_factor,
    );
    let smart_snap_rects = if settings.enable_smart_snap && target_mode != CaptureMode::Eyedropper {
        detect_smart_snap_regions(&frame.rgba, frame.width, frame.height)
    } else {
        Vec::new()
    };

    let frame_id = state
        .frames
        .lock()
        .map_err(|_| "frame store lock poisoned".to_string())?
        .insert(frame, "cap");

    let session = CaptureSessionData {
        session_id: format!("cap_{}", uuid::Uuid::new_v4().simple()),
        frame_id,
        display_id: display_info.display_id,
        display_origin_x: display_info.x,
        display_origin_y: display_info.y,
        screen_width_px: display_info.width_px,
        screen_height_px: display_info.height_px,
        scale_factor: display_info.scale_factor,
        mode: target_mode,
        window_rects,
        smart_snap_rects,
        created_at: now_epoch_ms(),
        source_pin_id: None,
    };

    if let Ok(mut active) = state.active_capture.lock() {
        *active = Some(session.clone());
    }
    if let Ok(mut preserved) = state.active_capture_preserved.lock() {
        *preserved = false;
    }

    windows::show_overlay_for_display(&app, &display_info, &session)?;
    Ok(session)
}

#[tauri::command]
pub fn start_window_pick_capture(
    app: AppHandle,
    state: State<'_, AppState>,
    window_id: u32,
) -> Result<CaptureSessionData, String> {
    windows::hide_main_window(&app);
    thread::sleep(Duration::from_millis(80));
    let frame = capture_window_by_id(window_id).map_err(|e| format!("捕获指定窗口失败: {e}"))?;
    open_frame_in_reannotate_overlay(&app, &state, frame, "winpick", None)
}

#[tauri::command]
pub fn open_local_image_for_annotation(
    app: AppHandle,
    state: State<'_, AppState>,
    file_path: String,
) -> Result<CaptureSessionData, String> {
    let mut normalized = file_path.trim().replace("%20", " ");
    if let Some(stripped) = normalized.strip_prefix("file://") {
        normalized = stripped.to_string();
    }
    // Windows file URIs like `file:///C:/path/img.png` leave a leading `/` before `C:`.
    if let Some(rest) = normalized.strip_prefix('/') {
        if rest.len() > 2 && rest.as_bytes()[1] == b':' {
            normalized = rest.to_string();
        }
    }
    let frame = decode_image_file(Path::new(&normalized))
        .map_err(|e| format!("无法解码本地图片（请确认格式为 PNG/JPEG/WebP）: {e}"))?;
    open_frame_in_reannotate_overlay(&app, &state, frame, "local", None)
}

pub fn open_frame_in_reannotate_overlay(
    app: &AppHandle,
    state: &AppState,
    frame: RgbaFrame,
    prefix: &str,
    source_pin_id: Option<String>,
) -> Result<CaptureSessionData, String> {
    let displays = platform_list_displays().unwrap_or_default();
    let display = displays
        .iter()
        .find(|d| d.is_default)
        .or_else(|| displays.first())
        .cloned()
        .unwrap_or(DisplayTargetInfo {
            display_id: 0,
            name: "Primary".to_string(),
            x: 0,
            y: 0,
            width_px: frame.width.max(1280),
            height_px: frame.height.max(720),
            scale_factor: 1.0,
            is_default: true,
        });

    let w = frame.width;
    let h = frame.height;
    let frame_id = state
        .frames
        .lock()
        .map_err(|_| "frame store lock poisoned".to_string())?
        .insert(frame, prefix);

    let session = CaptureSessionData {
        session_id: format!("{prefix}_{}", uuid::Uuid::new_v4().simple()),
        frame_id,
        display_id: display.display_id,
        display_origin_x: display.x,
        display_origin_y: display.y,
        screen_width_px: w,
        screen_height_px: h,
        scale_factor: display.scale_factor,
        mode: CaptureMode::ReAnnotate,
        window_rects: Vec::new(),
        smart_snap_rects: Vec::new(),
        created_at: now_epoch_ms(),
        source_pin_id,
    };

    if let Ok(mut active) = state.active_capture.lock() {
        *active = Some(session.clone());
    }
    windows::show_overlay_for_display(app, &display, &session)?;
    Ok(session)
}

#[tauri::command]
pub fn get_active_capture_session(
    state: State<'_, AppState>,
) -> Result<Option<CaptureSessionData>, String> {
    let guard = state
        .active_capture
        .lock()
        .map_err(|_| "active_capture lock poisoned".to_string())?;
    Ok(guard.clone())
}

#[tauri::command]
pub fn cancel_capture(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    if let Ok(mut preserved) = state.active_capture_preserved.lock() {
        *preserved = false;
    }
    if let Ok(mut active) = state.active_capture.lock() {
        *active = None;
    }
    windows::hide_overlay_window(&app);
    Ok(())
}

#[tauri::command]
pub fn sample_frame_color(
    state: State<'_, AppState>,
    frame_id: String,
    x: u32,
    y: u32,
) -> Result<PixelColorSample, String> {
    let frame = state
        .frames
        .lock()
        .map_err(|_| "frame store lock poisoned".to_string())?
        .get(&frame_id)
        .ok_or_else(|| "目标图像帧不存在或已释放".to_string())?;
    Ok(sample_rgba_color(&frame, x, y))
}

#[tauri::command]
pub fn complete_color_pick(
    app: AppHandle,
    state: State<'_, AppState>,
    sample: PixelColorSample,
    format: String,
) -> Result<ColorSwatchItem, String> {
    let swatch = create_color_swatch(&sample);
    let copy_val = match format.trim().to_ascii_lowercase().as_str() {
        "rgb" => &swatch.rgb,
        "hsl" => &swatch.hsl,
        _ => &swatch.hex,
    };
    copy_text_to_clipboard(copy_val).map_err(|e| format!("复制色值失败: {e}"))?;
    state.add_color_swatch(swatch.clone());
    windows::hide_overlay_window(&app);
    let _ = app.emit("swatches-updated", true);
    Ok(swatch)
}

#[tauri::command]
pub fn get_color_swatches(state: State<'_, AppState>) -> Result<Vec<ColorSwatchItem>, String> {
    let guard = state
        .color_swatches
        .lock()
        .map_err(|_| "color_swatches lock poisoned".to_string())?;
    Ok(guard.clone())
}

#[tauri::command]
pub fn clear_color_swatches(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let mut guard = state
        .color_swatches
        .lock()
        .map_err(|_| "color_swatches lock poisoned".to_string())?;
    guard.clear();
    state.persist_color_swatches(&guard);
    let _ = app.emit("swatches-updated", true);
    Ok(())
}

/// Completes a capture action (`copy`, `save`, `pin`, `ocr`, `qr`) from final annotated PNG bytes.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn complete_capture_action(
    app: AppHandle,
    state: State<'_, AppState>,
    action: String,
    png_bytes: Vec<u8>,
    rect: Option<RectArea>,
    beautify: Option<BeautifyConfig>,
    target_path: Option<String>,
) -> Result<CaptureActionResponse, String> {
    let mut frame = decode_image_bytes(&png_bytes)
        .map_err(|e| format!("解码标注画布图像失败: {e}"))?;

    let mut beautify_applied = false;
    if let Some(cfg) = beautify {
        if cfg.enabled {
            if state.is_pro_feature_unlocked(ProFeatureKey::AdvancedAnnotation) {
                let (rgba, w, h) =
                    render_beautified_rgba(&frame.rgba, frame.width, frame.height, &cfg)?;
                frame = RgbaFrame::new(w, h, rgba).map_err(|e| e.to_string())?;
                beautify_applied = true;
            } else {
                state.track_paywall_view(Some(ProFeatureKey::AdvancedAnnotation));
            }
        }
    }

    let active_session = state
        .active_capture
        .lock()
        .ok()
        .and_then(|g| g.clone());

    if let (Some(r), Some(sess)) = (rect, active_session.as_ref()) {
        if sess.mode != CaptureMode::ReAnnotate && r.width >= 8 && r.height >= 8 {
            let updated_settings = state.settings.lock().ok().map(|mut guard| {
                guard.last_capture_region = Some(LastCaptureRegion {
                    display_id: sess.display_id,
                    region: r,
                });
                state.persist_settings(&guard);
                guard.clone()
            });
            if let Some(s) = updated_settings {
                let _ = app.emit("settings-updated", &s);
            }
        }
    }

    let settings = state
        .settings
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default();

    let act = action.trim().to_ascii_lowercase();
    match act.as_str() {
        "copy" => {
            copy_rgba_to_clipboard(&frame).map_err(|e| format!("复制到剪贴板失败: {e}"))?;
            state.save_capture_to_history_if_enabled(
                &frame,
                "区域截图",
                CaptureHistoryKind::Screenshot,
                "",
            );
            state.increment_completed_capture_count();
            windows::hide_overlay_window(&app);
            windows::maybe_show_tray_toast(
                &app,
                &state,
                "截图已复制",
                "已写入系统剪贴板，可直接粘贴使用",
                "success",
            );
            let _ = app.emit("history-updated", true);
            Ok(CaptureActionResponse {
                action: "copy".to_string(),
                success: true,
                saved_path: String::new(),
                frame_id: String::new(),
                message: "已复制到系统剪贴板".to_string(),
                pin_meta: None,
            })
        }
        "save" => {
            let saved_path = save_frame_with_policy(&frame, "Shot", &settings, target_path.as_deref())?;
            if settings.auto_copy_after_capture {
                let _ = copy_rgba_to_clipboard(&frame);
            }
            state.save_capture_to_history_if_enabled(
                &frame,
                "区域截图",
                CaptureHistoryKind::Screenshot,
                "",
            );
            state.increment_completed_capture_count();
            windows::hide_overlay_window(&app);
            windows::maybe_show_tray_toast(
                &app,
                &state,
                "截图已保存",
                &saved_path,
                "success",
            );
            let _ = app.emit("history-updated", true);
            Ok(CaptureActionResponse {
                action: "save".to_string(),
                success: true,
                saved_path: saved_path.clone(),
                frame_id: String::new(),
                message: format!("已保存至 {saved_path}"),
                pin_meta: None,
            })
        }
        "pin" => {
            let source_pin_id = active_session
                .as_ref()
                .and_then(|s| s.source_pin_id.clone());

            if let Some(existing_pin_id) = source_pin_id {
                state.save_capture_to_history_if_enabled(
                    &frame,
                    "贴图二次标注",
                    CaptureHistoryKind::Screenshot,
                    "",
                );
                let meta = crate::commands::pin::replace_existing_pin_frame(
                    &app,
                    &state,
                    &existing_pin_id,
                    frame,
                )?;
                let updated_fid = meta.frame_id.clone();
                if let Ok(mut active) = state.active_capture.lock() {
                    *active = None;
                }
                state.increment_completed_capture_count();
                windows::hide_overlay_window(&app);
                windows::maybe_show_tray_toast(
                    &app,
                    &state,
                    "贴图已更新",
                    "二次标注已同步更新原置顶贴图",
                    "success",
                );
                let _ = app.emit("history-updated", true);
                return Ok(CaptureActionResponse {
                    action: "pin".to_string(),
                    success: true,
                    saved_path: String::new(),
                    frame_id: updated_fid,
                    message: "已更新原置顶贴图".to_string(),
                    pin_meta: Some(meta),
                });
            }

            if !state.is_pro_feature_unlocked(ProFeatureKey::UnlimitedPin) {
                state.track_paywall_view(Some(ProFeatureKey::UnlimitedPin));
                if let Ok(mut trig) = state.active_paywall_trigger.lock() {
                    *trig = Some(ProFeatureKey::UnlimitedPin);
                }
                if let Ok(mut preserved) = state.active_capture_preserved.lock() {
                    *preserved = true;
                }
                let _ = windows::open_paywall_window(&app);
                return Err("免费版同时支持 1 张置顶贴图，升级 Pro 可解锁无限张贴图".to_string());
            }

            state.save_capture_to_history_if_enabled(
                &frame,
                "贴图截图",
                CaptureHistoryKind::Screenshot,
                "",
            );
            let target_rect = resolve_pin_placement_rect(
                rect,
                active_session.as_ref(),
                frame.width,
                frame.height,
                beautify_applied,
            );
            let frame_id = state
                .frames
                .lock()
                .map_err(|_| "frame store lock poisoned".to_string())?
                .insert_pinned(frame.clone(), "pin");
            let meta = crate::commands::pin::create_and_open_pin(
                &app,
                &state,
                frame_id.clone(),
                frame.width,
                frame.height,
                target_rect,
                false,
                None,
            )?;
            if let Ok(mut active) = state.active_capture.lock() {
                *active = None;
            }
            state.increment_completed_capture_count();
            windows::hide_overlay_window(&app);
            windows::maybe_show_tray_toast(
                &app,
                &state,
                "已置顶贴图",
                "贴图已悬浮置顶，滚轮缩放 / 右键操作",
                "success",
            );
            let _ = app.emit("history-updated", true);
            Ok(CaptureActionResponse {
                action: "pin".to_string(),
                success: true,
                saved_path: String::new(),
                frame_id,
                message: "已置顶贴图到桌面".to_string(),
                pin_meta: Some(meta),
            })
        }
        "ocr" => {
            if !state.is_pro_feature_unlocked(ProFeatureKey::OfflineOcr) {
                state.track_paywall_view(Some(ProFeatureKey::OfflineOcr));
                if let Ok(mut trig) = state.active_paywall_trigger.lock() {
                    *trig = Some(ProFeatureKey::OfflineOcr);
                }
                if let Ok(mut preserved) = state.active_capture_preserved.lock() {
                    *preserved = true;
                }
                let _ = windows::open_paywall_window(&app);
                return Err("0-MB 原生离线 OCR 为 Pro 专业版功能".to_string());
            }
            let frame_id = state
                .frames
                .lock()
                .map_err(|_| "frame store lock poisoned".to_string())?
                .insert(frame.clone(), "ocr");
            let ocr = pinshot_platform::recognize_rgba_offline(&frame, &frame_id)
                .map_err(|e| e.to_string())?;
            state.save_capture_to_history_if_enabled(
                &frame,
                "离线 OCR 识别",
                CaptureHistoryKind::Ocr,
                &ocr.full_text,
            );
            if let Ok(mut active) = state.active_ocr.lock() {
                *active = Some(ocr);
            }
            state.increment_completed_capture_count();
            windows::hide_overlay_window(&app);
            windows::open_ocr_result_window(&app)?;
            windows::maybe_show_tray_toast(
                &app,
                &state,
                "离线 OCR 识别完成",
                "文字已提取并在独立窗口打开",
                "info",
            );
            let _ = app.emit("history-updated", true);
            Ok(CaptureActionResponse {
                action: "ocr".to_string(),
                success: true,
                saved_path: String::new(),
                frame_id,
                message: "离线 OCR 识别完成".to_string(),
                pin_meta: None,
            })
        }
        "qr" => {
            let qr = decode_qr_from_rgba(&frame.rgba, frame.width, frame.height);
            let count = qr.items.len();
            if let Ok(mut active) = state.active_qr.lock() {
                *active = Some(qr);
            }
            let _ = app.emit("qr-result-updated", true);
            Ok(CaptureActionResponse {
                action: "qr".to_string(),
                success: count > 0,
                saved_path: String::new(),
                frame_id: String::new(),
                message: if count > 0 {
                    format!("已识别 {count} 个二维码")
                } else {
                    "未在选区内检测到二维码".to_string()
                },
                pin_meta: None,
            })
        }
        _ => Err(format!("不支持的截图操作类型: {act}")),
    }
}

/// Re-captures the most recently selected screen region with one click / hotkey (`Ctrl+Alt+R`).
/// When `auto_copy` is true (default), immediately copies the cropped region to clipboard and history;
/// when false, opens the cropped image in the annotation overlay for quick adjustments.
#[tauri::command]
pub fn repeat_last_capture(
    app: AppHandle,
    state: State<'_, AppState>,
    auto_copy: Option<bool>,
) -> Result<CaptureActionResponse, String> {
    let last = state
        .settings
        .lock()
        .map(|s| s.last_capture_region.clone())
        .unwrap_or(None)
        .ok_or_else(|| "尚未记录上次截图选区，请先完成一次区域截图".to_string())?;

    windows::hide_main_window(&app);
    windows::hide_overlay_window(&app);
    thread::sleep(Duration::from_millis(90));

    let displays = platform_list_displays().unwrap_or_default();
    let target_display = if displays.iter().any(|d| d.display_id == last.display_id) {
        Some(last.display_id)
    } else {
        None
    };

    let (_display_info, full_frame) =
        capture_display(target_display).map_err(|e| format!("重复选区截屏失败: {e}"))?;
    let clamped = clamp_rect_to_bounds(last.region, full_frame.width, full_frame.height)
        .ok_or_else(|| "上次截图选区超出当前屏幕范围，请重新框选".to_string())?;
    let cropped = crop_rgba(&full_frame, clamped).map_err(|e| format!("裁剪重复选区失败: {e}"))?;

    if auto_copy.unwrap_or(true) {
        copy_rgba_to_clipboard(&cropped).map_err(|e| format!("复制到剪贴板失败: {e}"))?;
        state.save_capture_to_history_if_enabled(
            &cropped,
            &format!("重复区域截图 ({}×{})", cropped.width, cropped.height),
            CaptureHistoryKind::Screenshot,
            "",
        );
        state.increment_completed_capture_count();
        windows::maybe_show_tray_toast(
            &app,
            &state,
            "已重复截取上次选区",
            &format!("{}×{} 已复制到剪贴板", cropped.width, cropped.height),
            "success",
        );
        let _ = app.emit("history-updated", true);
        Ok(CaptureActionResponse {
            action: "copy".to_string(),
            success: true,
            saved_path: String::new(),
            frame_id: String::new(),
            message: format!(
                "已重复截取上次选区 ({}×{}) 并复制到剪贴板",
                cropped.width, cropped.height
            ),
            pin_meta: None,
        })
    } else {
        let sess = open_frame_in_reannotate_overlay(&app, &state, cropped, "repeat", None)?;
        Ok(CaptureActionResponse {
            action: "overlay".to_string(),
            success: true,
            saved_path: String::new(),
            frame_id: sess.frame_id,
            message: "已在标注画布中打开上次选区截图".to_string(),
            pin_meta: None,
        })
    }
}

/// Safely clamps a saved capture rectangle inside the active display pixel bounds.
pub fn clamp_rect_to_bounds(rect: RectArea, width_px: u32, height_px: u32) -> Option<RectArea> {
    if width_px == 0 || height_px == 0 || rect.width == 0 || rect.height == 0 {
        return None;
    }
    let max_w_i32 = i32::try_from(width_px).unwrap_or(i32::MAX);
    let max_h_i32 = i32::try_from(height_px).unwrap_or(i32::MAX);
    if rect.x >= max_w_i32 || rect.y >= max_h_i32 {
        return None;
    }
    let x = rect.x.max(0);
    let y = rect.y.max(0);
    let neg_dx = if rect.x < 0 { rect.x.unsigned_abs() } else { 0 };
    let neg_dy = if rect.y < 0 { rect.y.unsigned_abs() } else { 0 };
    let rem_w = rect.width.saturating_sub(neg_dx);
    let rem_h = rect.height.saturating_sub(neg_dy);
    let avail_w = width_px.saturating_sub(x as u32);
    let avail_h = height_px.saturating_sub(y as u32);
    let width = rem_w.min(avail_w);
    let height = rem_h.min(avail_h);
    if width == 0 || height == 0 {
        return None;
    }
    Some(RectArea {
        x,
        y,
        width,
        height,
    })
}

pub fn save_frame_with_policy(
    frame: &RgbaFrame,
    type_tag: &str,
    settings: &pinshot_core::AppSettings,
    explicit_target_path: Option<&str>,
) -> Result<String, String> {
    let format = settings.export_format;
    if let Some(path_str) = explicit_target_path {
        let trimmed = path_str.trim();
        if !trimmed.is_empty() {
            let fmt = infer_format_from_path(trimmed).unwrap_or(format);
            let bytes = encode_rgba_image(frame, fmt, settings.jpeg_quality)
                .map_err(|e| format!("编码图片失败: {e}"))?;
            fs::write(trimmed, &bytes).map_err(|e| format!("写入文件失败: {e}"))?;
            return Ok(trimmed.to_string());
        }
    }

    let base_name = format_export_file_name(&settings.filename_template, type_tag, None, None);
    let saved = save_rgba_to_download_dir(frame, &base_name, format, settings.jpeg_quality)
        .map_err(|e| format!("保存到下载目录失败: {e}"))?;
    Ok(saved.to_string_lossy().into_owned())
}

fn infer_format_from_path(path: &str) -> Option<ImageExportFormat> {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        Some(ImageExportFormat::Jpeg)
    } else if lower.ends_with(".webp") {
        Some(ImageExportFormat::Webp)
    } else if lower.ends_with(".png") {
        Some(ImageExportFormat::Png)
    } else {
        None
    }
}

/// Computes global desktop pin placement coordinates: offsets fullscreen captures by display origin
/// (for negative/multi-monitor setups) and adopts beautified canvas dimensions when beautify is active.
pub fn resolve_pin_placement_rect(
    rect: Option<RectArea>,
    session: Option<&CaptureSessionData>,
    final_width: u32,
    final_height: u32,
    beautify_applied: bool,
) -> Option<RectArea> {
    let mut r = rect?;
    if let Some(s) = session {
        if s.mode != CaptureMode::ReAnnotate {
            r.x = r.x.saturating_add(s.display_origin_x);
            r.y = r.y.saturating_add(s.display_origin_y);
        }
    }
    if beautify_applied {
        r.width = final_width.max(80);
        r.height = final_height.max(60);
    }
    Some(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pin_placement_offsets_by_negative_monitor_origin_and_uses_beautified_size() {
        let session = CaptureSessionData {
            session_id: "cap_1".to_string(),
            frame_id: "f_1".to_string(),
            display_id: 2,
            display_origin_x: -1920,
            display_origin_y: -100,
            screen_width_px: 1920,
            screen_height_px: 1080,
            scale_factor: 1.0,
            mode: CaptureMode::Standard,
            window_rects: Vec::new(),
            smart_snap_rects: Vec::new(),
            created_at: 0,
            source_pin_id: None,
        };
        let placed = resolve_pin_placement_rect(
            Some(RectArea {
                x: 200,
                y: 150,
                width: 400,
                height: 300,
            }),
            Some(&session),
            520,
            420,
            true,
        )
        .expect("placed rect");
        assert_eq!(
            placed,
            RectArea {
                x: -1720,
                y: 50,
                width: 520,
                height: 420
            }
        );
    }

    #[test]
    fn clamp_rect_to_bounds_handles_normal_overflow_and_out_of_range() {
        // Strictly inside bounds
        let inside = clamp_rect_to_bounds(
            RectArea {
                x: 100,
                y: 80,
                width: 400,
                height: 300,
            },
            1920,
            1080,
        )
        .expect("inside rect");
        assert_eq!(
            inside,
            RectArea {
                x: 100,
                y: 80,
                width: 400,
                height: 300
            }
        );

        // Overflows right & bottom when display resolution shrinks
        let clipped = clamp_rect_to_bounds(
            RectArea {
                x: 1000,
                y: 600,
                width: 500,
                height: 400,
            },
            1280,
            720,
        )
        .expect("clipped rect");
        assert_eq!(
            clipped,
            RectArea {
                x: 1000,
                y: 600,
                width: 280,
                height: 120
            }
        );

        // Completely off-screen
        assert!(clamp_rect_to_bounds(
            RectArea {
                x: 2000,
                y: 100,
                width: 200,
                height: 200
            },
            1920,
            1080
        )
        .is_none());
    }
}
