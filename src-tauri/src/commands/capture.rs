use crate::commands::upload::{
    ensure_cloud_upload_pro, ensure_upload_configured_fast, upload_rgba_with_active_config,
};
use crate::state::AppState;
use crate::windows;
use pinshot_core::{
    apply_hdr_soft_tone_map_rgba, decode_qr_from_rgba, detect_smart_snap_regions,
    format_export_file_name, render_beautified_rgba, AppSettings, BeautifyConfig,
    BeautifyFrameStyle, CaptureHistoryKind, CaptureMode, CaptureSessionData, ColorSwatchItem,
    CornerToastPayload, DisplayTargetInfo, ImageExportFormat, ImageUploadResult,
    LastCaptureRegion, OcrEngineMode, PinWindowMeta, PixelColorSample, ProFeatureKey,
    QuickAccessItem, RectArea,
};
use pinshot_platform::desktop_env::TempCleanWallpaperGuard;
use pinshot_platform::file_drag::start_native_file_drag;
use pinshot_platform::{
    are_desktop_icons_hidden, capture_display, capture_window_by_id, copy_rgba_to_clipboard,
    copy_text_to_clipboard, create_color_swatch, crop_rgba, decode_image_bytes, decode_image_file,
    encode_rgba_image, get_cursor_position_physical, inspect_ppocr_install,
    list_displays as platform_list_displays, list_visible_window_rects, move_file_to_trash,
    now_epoch_ms, sample_rgba_color, save_rgba_to_dir, select_display_for_cursor,
    set_desktop_icons_hidden, warmup_ppocr_sessions, RgbaFrame,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;

/// RAII guard that temporarily hides OS desktop icons for a clutter-free capture and
/// unconditionally restores them on Drop.
struct AutoHideDesktopIconsGuard {
    should_restore: bool,
}

impl AutoHideDesktopIconsGuard {
    async fn engage_if_enabled(enabled: bool) -> Self {
        if !enabled {
            return Self { should_restore: false };
        }
        let hid_now = tauri::async_runtime::spawn_blocking(|| {
            if !are_desktop_icons_hidden() {
                set_desktop_icons_hidden(true).unwrap_or(false)
            } else {
                false
            }
        })
        .await
        .unwrap_or(false);
        if hid_now {
            tokio::time::sleep(Duration::from_millis(45)).await;
        }
        Self {
            should_restore: hid_now,
        }
    }
}

impl Drop for AutoHideDesktopIconsGuard {
    fn drop(&mut self) {
        if self.should_restore {
            let _ = set_desktop_icons_hidden(false);
        }
    }
}

/// RAII single-flight guard preventing concurrent re-entrant screen captures from racing
/// window hide/show state or wedging the Windows overlay compositor.
struct CaptureInFlightGuard<'a>(&'a AtomicBool);

impl<'a> CaptureInFlightGuard<'a> {
    fn try_acquire(flag: &'a AtomicBool) -> Option<Self> {
        flag.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .ok()
            .map(|_| Self(flag))
    }
}

impl Drop for CaptureInFlightGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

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

/// Shared metadata header for binary-framed image commands (`[u32_le meta_len][json][payload]`).
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct BinaryImageMeta {
    pub pixel_format: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BinaryCaptureActionMeta {
    action: String,
    #[serde(default)]
    pixel_format: Option<String>,
    #[serde(default)]
    width: Option<u32>,
    #[serde(default)]
    height: Option<u32>,
    #[serde(default)]
    rect: Option<RectArea>,
    #[serde(default)]
    beautify: Option<BeautifyConfig>,
    #[serde(default)]
    target_path: Option<String>,
}

/// Extracts owned `Vec<u8>` bytes synchronously from a Tauri v2 raw binary IPC request
/// BEFORE any `.await` point so `Request<'_>` never crosses an async suspension boundary.
pub fn extract_raw_ipc_bytes(request: tauri::ipc::Request<'_>) -> Result<Vec<u8>, String> {
    match request.body() {
        tauri::ipc::InvokeBody::Raw(bytes) => Ok(bytes.clone()),
        _ => Err("二进制图像载荷格式无效（需要 Uint8Array）".to_string()),
    }
}

/// Decodes a framed binary IPC payload: `[u32_le meta_len][meta_json_utf8][binary_payload]`.
pub fn parse_framed_binary_payload(raw: &[u8]) -> Result<(&[u8], &[u8]), String> {
    if raw.len() < 4 {
        return Err("二进制帧头不完整（少于 4 字节）".to_string());
    }
    let meta_len = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]) as usize;
    let payload_start = 4usize
        .checked_add(meta_len)
        .ok_or_else(|| "二进制帧元数据长度溢出".to_string())?;
    if payload_start > raw.len() {
        return Err(format!(
            "二进制帧元数据长度越界（声明 {meta_len} 字节，实际总长 {} 字节）",
            raw.len()
        ));
    }
    Ok((&raw[4..payload_start], &raw[payload_start..]))
}

/// Decodes raw RGBA8 (`pixel_format == Some("rgba")`, zero PNG decode overhead!) or encoded PNG bytes.
pub fn decode_binary_image_payload(
    payload: &[u8],
    pixel_format: Option<&str>,
    width: Option<u32>,
    height: Option<u32>,
) -> Result<RgbaFrame, String> {
    let fmt = pixel_format
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_else(|| "png".to_string());
    match fmt.as_str() {
        "rgba" | "rgba8" => {
            let w = width
                .filter(|&v| v > 0)
                .ok_or_else(|| "RGBA 二进制载荷缺少有效宽度".to_string())?;
            let h = height
                .filter(|&v| v > 0)
                .ok_or_else(|| "RGBA 二进制载荷缺少有效高度".to_string())?;
            let expected = (w as usize)
                .checked_mul(h as usize)
                .and_then(|n| n.checked_mul(4))
                .ok_or_else(|| "RGBA 图像尺寸溢出".to_string())?;
            if payload.len() != expected {
                return Err(format!(
                    "RGBA 字节数不匹配：期望 {expected} 字节 ({w}×{h}×4)，实际 {} 字节",
                    payload.len()
                ));
            }
            RgbaFrame::new(w, h, payload.to_vec()).map_err(|e| format!("构造 RGBA 帧失败: {e}"))
        }
        "png" | "" => decode_image_bytes(payload).map_err(|e| format!("解码图像载荷失败: {e}")),
        other => Err(format!("不支持的图像像素格式: {other}")),
    }
}

#[tauri::command]
pub async fn list_displays() -> Result<Vec<DisplayTargetInfo>, String> {
    tauri::async_runtime::spawn_blocking(|| platform_list_displays().map_err(|e| e.to_string()))
        .await
        .map_err(|e| format!("枚举显示器任务失败: {e}"))?
}

#[tauri::command]
pub async fn start_capture(
    app: AppHandle,
    state: State<'_, AppState>,
    mode: Option<CaptureMode>,
    display_id: Option<u32>,
) -> Result<CaptureSessionData, String> {
    let target_mode = mode.unwrap_or(CaptureMode::Standard);
    let required_feature = match target_mode {
        CaptureMode::Ocr => Some((
            ProFeatureKey::OfflineOcr,
            "离线 OCR 识字为 Pro 专业版功能，请先开启免费试用或升级",
        )),
        CaptureMode::Scroll => Some((
            ProFeatureKey::LongScreenshot,
            "滚动长截图为 Pro 专业版功能，请先开启免费试用或升级",
        )),
        CaptureMode::GifRegion => Some((
            ProFeatureKey::ScreenRecord,
            "区域 GIF 录制为 Pro 专业版功能，请先开启免费试用或升级",
        )),
        CaptureMode::RecordFullscreen => Some((
            ProFeatureKey::ScreenRecord,
            "全屏录屏为 Pro 专业版功能，请先开启免费试用或升级",
        )),
        CaptureMode::RecordRegion => Some((
            ProFeatureKey::ScreenRecord,
            "区域录屏为 Pro 专业版功能，请先开启免费试用或升级",
        )),
        _ => None,
    };

    if let Some((feature, err_msg)) = required_feature {
        let app_check = app.clone();
        let unlocked = tauri::async_runtime::spawn_blocking(move || {
            app_check
                .state::<AppState>()
                .is_pro_feature_unlocked(feature)
        })
        .await
        .map_err(|e| format!("校验授权状态失败: {e}"))?;
        if !unlocked {
            let app_pw = app.clone();
            let _ = tauri::async_runtime::spawn_blocking(move || {
                app_pw.state::<AppState>().track_paywall_view(Some(feature));
            })
            .await;
            if let Ok(mut trig) = state.active_paywall_trigger.lock() {
                *trig = Some(feature);
            }
            let _ = windows::open_paywall_window(&app);
            return Err(err_msg.to_string());
        }
    }

    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();

    // Warm up PP-OCRv5 ONNX sessions in the background while the user drags the OCR selection box
    if target_mode == CaptureMode::Ocr && settings.ocr_engine_mode != OcrEngineMode::Native {
        let app_data_dir = state.app_data_dir.clone();
        tauri::async_runtime::spawn_blocking(move || {
            if inspect_ppocr_install(&app_data_dir).installed {
                let _ = warmup_ppocr_sessions(&app_data_dir);
            }
        });
    }
    let chosen_display = display_id.or(if settings.selected_display_id >= 0 {
        Some(settings.selected_display_id as u32)
    } else {
        None
    });

    let Some(_capture_guard) = CaptureInFlightGuard::try_acquire(&state.capture_in_flight) else {
        if let Ok(active) = state.active_capture.lock() {
            if let Some(existing) = active.clone() {
                return Ok(existing);
            }
        }
        return Err("正在准备截屏画面，请稍候".to_string());
    };

    let any_hidden = windows::hide_windows_for_screen_capture(&app);
    windows::wait_for_compositor_after_hide(any_hidden).await;
    let _desktop_icons_guard =
        AutoHideDesktopIconsGuard::engage_if_enabled(settings.auto_hide_desktop_icons_on_capture)
            .await;
    let _clean_wallpaper_guard = if settings.auto_clean_wallpaper_on_capture {
        let color = settings.clean_wallpaper_color.clone();
        let cache_dir = state.app_data_dir.join("cache");
        let guard = tauri::async_runtime::spawn_blocking(move || {
            TempCleanWallpaperGuard::engage(true, &color, &cache_dir)
        })
        .await
        .ok();
        if guard.as_ref().is_some_and(|g| g.is_active()) {
            tokio::time::sleep(Duration::from_millis(60)).await;
        }
        guard
    } else {
        None
    };

    let enable_smart_snap = settings.enable_smart_snap
        && !matches!(
            target_mode,
            CaptureMode::Eyedropper | CaptureMode::RecordFullscreen
        );
    let hdr_tone_map = settings.hdr_tone_mapping_enabled;
    let (display_info, frame, window_rects, smart_snap_rects, available_displays) =
        tokio::time::timeout(
            Duration::from_secs(12),
            tauri::async_runtime::spawn_blocking(move || {
                let (display_info, mut frame) =
                    capture_display(chosen_display).map_err(|e| format!("截屏失败: {e}"))?;
                if hdr_tone_map {
                    apply_hdr_soft_tone_map_rgba(&mut frame.rgba);
                }
                // Smart-snap edge analysis scans every pixel (~8M on 4K); run it in parallel with
                // window-rect enumeration and display listing so the overlay appears sooner.
                let frame_ref = &frame;
                let (window_rects, smart_snap_rects, available_displays) =
                    std::thread::scope(|scope| {
                        let snap_job = enable_smart_snap.then(|| {
                            scope.spawn(move || {
                                detect_smart_snap_regions(
                                    &frame_ref.rgba,
                                    frame_ref.width,
                                    frame_ref.height,
                                )
                            })
                        });
                        let window_rects = list_visible_window_rects(
                            display_info.x,
                            display_info.y,
                            display_info.width_px,
                            display_info.height_px,
                            display_info.scale_factor,
                        );
                        let available_displays = platform_list_displays().unwrap_or_default();
                        let smart_snap_rects =
                            snap_job.and_then(|job| job.join().ok()).unwrap_or_default();
                        (window_rects, smart_snap_rects, available_displays)
                    });
                Ok::<_, String>((
                    display_info,
                    frame,
                    window_rects,
                    smart_snap_rects,
                    available_displays,
                ))
            }),
        )
        .await
        .map_err(|_| "截屏超时，请重试（若系统显示驱动繁忙，请稍候再试）".to_string())?
        .map_err(|e| format!("截屏后台线程异常: {e}"))??;

    let (frame_id, entry) = state
        .frames
        .lock()
        .map_err(|_| "frame store lock poisoned".to_string())?
        .insert_and_get_entry(frame, "cap");

    // Pre-warm fast PNG encoding immediately in parallel while overlay reveals & WebView paints.
    tauri::async_runtime::spawn_blocking(move || {
        let _ = entry.encoded_png();
    });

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
        available_displays,
    };

    let prev_cap_fid = state
        .active_capture
        .lock()
        .ok()
        .and_then(|mut active| active.replace(session.clone()).map(|prev| prev.frame_id));
    if let Some(old_fid) = prev_cap_fid {
        let _ = state.release_frame_if_unreferenced(&old_fid);
    }
    if let Ok(mut preserved) = state.active_capture_preserved.lock() {
        *preserved = false;
    }

    windows::show_overlay_for_display(&app, &display_info, &session)?;
    Ok(session)
}

/// Switches the active capture overlay live to another monitor (`display_id`), preserving
/// the current capture mode while recapturing and relocating across Windows mixed-DPI displays.
#[tauri::command]
pub async fn switch_capture_display(
    app: AppHandle,
    state: State<'_, AppState>,
    display_id: u32,
) -> Result<CaptureSessionData, String> {
    let Some(_capture_guard) = CaptureInFlightGuard::try_acquire(&state.capture_in_flight) else {
        return Err("正在准备截屏画面，请稍候".to_string());
    };
    let target_mode = state
        .active_capture
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|s| s.mode))
        .unwrap_or(CaptureMode::Standard);
    let (enable_smart_snap, hdr_tone_map) = state
        .settings
        .lock()
        .map(|s| {
            (
                s.enable_smart_snap
                    && !matches!(
                        target_mode,
                        CaptureMode::Eyedropper | CaptureMode::RecordFullscreen
                    ),
                s.hdr_tone_mapping_enabled,
            )
        })
        .unwrap_or((
            !matches!(
                target_mode,
                CaptureMode::Eyedropper | CaptureMode::RecordFullscreen
            ),
            false,
        ));

    let was_overlay_vis = windows::is_overlay_window_visible(&app);
    windows::hide_overlay_window_silent(&app);
    windows::wait_for_compositor_after_hide(was_overlay_vis).await;

    let capture_result = tokio::time::timeout(
        Duration::from_secs(12),
        tauri::async_runtime::spawn_blocking(move || {
            let available_displays = platform_list_displays().unwrap_or_default();
            let (display_info, mut frame) = capture_display(Some(display_id))
                .map_err(|e| format!("切换显示器截屏失败: {e}"))?;
            if hdr_tone_map {
                apply_hdr_soft_tone_map_rgba(&mut frame.rgba);
            }
            let window_rects = list_visible_window_rects(
                display_info.x,
                display_info.y,
                display_info.width_px,
                display_info.height_px,
                display_info.scale_factor,
            );
            let smart_snap_rects = if enable_smart_snap {
                detect_smart_snap_regions(&frame.rgba, frame.width, frame.height)
            } else {
                Vec::new()
            };
            Ok::<_, String>((
                display_info,
                frame,
                window_rects,
                smart_snap_rects,
                available_displays,
            ))
        }),
    )
    .await;

    let (display_info, frame, window_rects, smart_snap_rects, available_displays) =
        match capture_result {
            Ok(Ok(Ok(data))) => data,
            Ok(Ok(Err(err))) => {
                // Recover the previously active overlay so the user is never stranded with an invisible session.
                if let Some(win) = app.get_webview_window(windows::WINDOW_OVERLAY) {
                    let _ = win.set_always_on_top(true);
                    let _ = win.show();
                    windows::focus_window_foreground(&win);
                }
                return Err(err);
            }
            Ok(Err(err)) => {
                if let Some(win) = app.get_webview_window(windows::WINDOW_OVERLAY) {
                    let _ = win.set_always_on_top(true);
                    let _ = win.show();
                    windows::focus_window_foreground(&win);
                }
                return Err(format!("切换显示器截屏线程异常: {err}"));
            }
            Err(_) => {
                if let Some(win) = app.get_webview_window(windows::WINDOW_OVERLAY) {
                    let _ = win.set_always_on_top(true);
                    let _ = win.show();
                    windows::focus_window_foreground(&win);
                }
                return Err("切换显示器截屏超时，请稍后重试".to_string());
            }
        };

    let (frame_id, entry) = state
        .frames
        .lock()
        .map_err(|_| "frame store lock poisoned".to_string())?
        .insert_and_get_entry(frame, "cap");

    tauri::async_runtime::spawn_blocking(move || {
        let _ = entry.encoded_png();
    });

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
        available_displays,
    };

    let prev_cap_fid = state
        .active_capture
        .lock()
        .ok()
        .and_then(|mut active| active.replace(session.clone()).map(|prev| prev.frame_id));
    if let Some(old_fid) = prev_cap_fid {
        let _ = state.release_frame_if_unreferenced(&old_fid);
    }
    if let Ok(mut preserved) = state.active_capture_preserved.lock() {
        *preserved = false;
    }

    windows::show_overlay_for_display(&app, &display_info, &session)?;
    Ok(session)
}

#[tauri::command]
pub async fn start_window_pick_capture(
    app: AppHandle,
    state: State<'_, AppState>,
    window_id: u32,
) -> Result<CaptureSessionData, String> {
    let Some(_capture_guard) = CaptureInFlightGuard::try_acquire(&state.capture_in_flight) else {
        return Err("正在准备截屏画面，请稍候".to_string());
    };
    let any_hidden = windows::hide_windows_for_screen_capture(&app);
    windows::wait_for_compositor_after_hide(any_hidden).await;
    let frame = tauri::async_runtime::spawn_blocking(move || {
        capture_window_by_id(window_id).map_err(|e| format!("捕获指定窗口失败: {e}"))
    })
    .await
    .map_err(|e| format!("窗口捕获线程异常: {e}"))??;
    open_frame_in_reannotate_overlay_async(&app, &state, frame, "winpick", None).await
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn percent_decode_uri_utf8(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_nibble(bytes[i + 1]), hex_nibble(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
}

/// Normalizes a local image file path or `file://` URI for `open_local_image_for_annotation`.
/// - Raw filesystem paths are returned verbatim (preserving literal `%20`, `+`, and CJK characters).
/// - `file://` URIs undergo UTF-8 `%XX` percent-decoding (preserving `+` literally), strip
///   `localhost` authority, preserve UNC shares as `//host/share/...`, and strip the leading `/`
///   before Windows drive letters (`C:/...`).
pub(crate) fn normalize_local_image_path(raw: &str) -> String {
    let trimmed = raw.trim();
    if !trimmed
        .as_bytes()
        .get(..7)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(b"file://"))
    {
        return trimmed.to_string();
    }
    let after_scheme = &trimmed[7..];
    let (is_unc, uri_path) = if after_scheme.starts_with('/') {
        (false, after_scheme)
    } else if after_scheme
        .as_bytes()
        .get(..10)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(b"localhost/"))
    {
        (false, &after_scheme[9..])
    } else {
        (true, after_scheme)
    };

    let decoded = percent_decode_uri_utf8(uri_path);
    if is_unc {
        return format!("//{decoded}");
    }
    if let Some(rest) = decoded.strip_prefix('/') {
        let bytes = rest.as_bytes();
        if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
            return rest.to_string();
        }
    }
    decoded
}

#[tauri::command]
pub async fn open_local_image_for_annotation(
    app: AppHandle,
    state: State<'_, AppState>,
    file_path: String,
) -> Result<CaptureSessionData, String> {
    let frame = tauri::async_runtime::spawn_blocking(move || {
        let normalized = normalize_local_image_path(&file_path);
        decode_image_file(Path::new(&normalized))
            .map_err(|e| format!("无法解码该图片文件：{e}"))
    })
    .await
    .map_err(|e| format!("解码本地图片线程异常: {e}"))??;

    open_frame_in_reannotate_overlay_async(&app, &state, frame, "local", None).await
}

pub async fn open_frame_in_reannotate_overlay_async(
    app: &AppHandle,
    state: &AppState,
    frame: RgbaFrame,
    prefix: &str,
    source_pin_id: Option<String>,
) -> Result<CaptureSessionData, String> {
    let w = frame.width;
    let h = frame.height;
    let pin_anchor = source_pin_id.as_deref().and_then(|pid| {
        state
            .pins
            .lock()
            .ok()
            .and_then(|pins| pins.iter().find(|p| p.pin_id == pid).map(|p| (p.x, p.y)))
    });
    let display = tauri::async_runtime::spawn_blocking(move || {
        let displays = platform_list_displays().unwrap_or_default();
        let target_pt = pin_anchor.or_else(get_cursor_position_physical);
        select_display_for_cursor(&displays, target_pt)
            .and_then(|cid| displays.iter().find(|d| d.display_id == cid))
            .or_else(|| displays.iter().find(|d| d.is_default))
            .or_else(|| displays.first())
            .cloned()
            .unwrap_or(DisplayTargetInfo {
                display_id: 0,
                name: "Primary".to_string(),
                x: 0,
                y: 0,
                width_px: w.max(1280),
                height_px: h.max(720),
                scale_factor: 1.0,
                is_default: true,
            })
    })
    .await
    .map_err(|e| format!("查询显示器线程异常: {e}"))?;

    let (frame_id, entry) = state
        .frames
        .lock()
        .map_err(|_| "frame store lock poisoned".to_string())?
        .insert_and_get_entry(frame, prefix);

    tauri::async_runtime::spawn_blocking(move || {
        let _ = entry.encoded_png();
    });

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
        available_displays: Vec::new(),
    };

    let prev_fid = state
        .active_capture
        .lock()
        .ok()
        .and_then(|mut active| active.replace(session.clone()).map(|prev| prev.frame_id));
    if let Some(old_fid) = prev_fid {
        let _ = state.release_frame_if_unreferenced(&old_fid);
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
    let prev_fid = state
        .active_capture
        .lock()
        .ok()
        .and_then(|mut active| active.take().map(|s| s.frame_id));
    if let Some(old_fid) = prev_fid {
        let _ = state.release_frame_if_unreferenced(&old_fid);
    }
    windows::hide_overlay_window(&app);
    Ok(())
}

/// Explicitly activates OS keyboard & CJK IME foreground focus on the capture overlay window
/// (called when opening inline text annotation so typing works reliably even after global hotkey activation).
#[tauri::command]
pub async fn focus_overlay_window(app: AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window(windows::WINDOW_OVERLAY) {
        windows::focus_window_foreground(&win);
    }
    Ok(())
}

static DELAYED_CAPTURE_GEN: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

/// Starts a delayed screenshot after a visible non-focus-stealing corner countdown so users can
/// open hover menus, tooltips, or context popups before the screen freezes.
/// Re-triggering supersedes any earlier countdown cleanly instead of spawning overlapping timers.
#[tauri::command]
pub async fn start_delayed_capture(
    app: AppHandle,
    state: State<'_, AppState>,
    delay_seconds: Option<u32>,
    mode: Option<CaptureMode>,
    display_id: Option<u32>,
) -> Result<CaptureSessionData, String> {
    let my_gen = DELAYED_CAPTURE_GEN
        .fetch_add(1, std::sync::atomic::Ordering::SeqCst)
        .wrapping_add(1);
    let default_secs = state
        .settings
        .lock()
        .map(|s| s.default_delay_seconds)
        .unwrap_or(3);
    let secs = delay_seconds.unwrap_or(default_secs).clamp(1, 30);

    windows::hide_main_window(&app);
    windows::hide_overlay_window_silent(&app);
    windows::hide_clipboard_popup_window(&app);

    for remaining in (1..=secs).rev() {
        if DELAYED_CAPTURE_GEN.load(std::sync::atomic::Ordering::SeqCst) != my_gen {
            return Err("延时截图已取消或被新任务替换".to_string());
        }
        let payload = CornerToastPayload {
            title: format!("延时截图倒计时 · {remaining} 秒"),
            subtitle: "请展开目标菜单、弹窗或悬停界面".to_string(),
            kind: "info".to_string(),
        };
        let _ = windows::show_corner_toast(&app, Arc::clone(&state.toast_generation), &payload);
        tokio::time::sleep(Duration::from_secs(1)).await;
    }

    if DELAYED_CAPTURE_GEN.load(std::sync::atomic::Ordering::SeqCst) != my_gen {
        return Err("延时截图已取消或被新任务替换".to_string());
    }
    if windows::is_overlay_window_visible(&app) {
        return Err("已有正在进行的截图会话，已跳过延时截屏".to_string());
    }

    if let Some(toast_win) = app.get_webview_window(windows::WINDOW_TOAST) {
        windows::disable_dwm_transitions(&toast_win);
        let toast_vis = toast_win.is_visible().unwrap_or(false);
        let _ = toast_win.hide();
        windows::wait_for_compositor_after_hide(toast_vis).await;
    }

    start_capture(app, state, mode, display_id).await
}

/// Loads a previously saved screenshot from local history directly into the active overlay
/// for quick `,` / `.` history stepping during capture review.
#[tauri::command]
pub async fn load_history_frame_into_overlay(
    app: AppHandle,
    state: State<'_, AppState>,
    history_id: String,
) -> Result<CaptureSessionData, String> {
    let app_bg = app.clone();
    let hid = history_id.clone();
    let frame = tauri::async_runtime::spawn_blocking(move || {
        app_bg
            .state::<AppState>()
            .load_frame_or_history(&hid)
            .ok_or_else(|| "历史截图原图不存在或已被清理".to_string())
    })
    .await
    .map_err(|e| format!("读取历史截图线程异常: {e}"))??;

    open_frame_in_reannotate_overlay_async(&app, &state, (*frame).clone(), "hist_nav", None).await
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

fn nearest_tailwind_token_from_hex(hex: &str) -> String {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() != 6 {
        return format!("bg-[{hex}]");
    }
    let Ok(r) = u8::from_str_radix(&clean[0..2], 16) else {
        return format!("bg-[{hex}]");
    };
    let Ok(g) = u8::from_str_radix(&clean[2..4], 16) else {
        return format!("bg-[{hex}]");
    };
    let Ok(b) = u8::from_str_radix(&clean[4..6], 16) else {
        return format!("bg-[{hex}]");
    };
    const PALETTE: &[(&str, u8, u8, u8)] = &[
        ("white", 255, 255, 255),
        ("black", 0, 0, 0),
        ("slate-50", 248, 250, 252),
        ("slate-100", 241, 245, 249),
        ("slate-200", 226, 232, 240),
        ("slate-300", 203, 213, 225),
        ("slate-400", 148, 163, 184),
        ("slate-500", 100, 116, 139),
        ("slate-600", 71, 85, 105),
        ("slate-700", 51, 65, 85),
        ("slate-800", 30, 41, 59),
        ("slate-900", 15, 23, 42),
        ("slate-950", 2, 6, 23),
        ("gray-200", 229, 231, 235),
        ("gray-500", 107, 114, 128),
        ("gray-800", 31, 41, 55),
        ("red-400", 248, 113, 113),
        ("red-500", 239, 68, 68),
        ("red-600", 220, 38, 38),
        ("orange-400", 251, 146, 60),
        ("orange-500", 249, 115, 22),
        ("amber-400", 251, 191, 36),
        ("amber-500", 245, 158, 11),
        ("yellow-400", 250, 204, 21),
        ("lime-500", 132, 204, 22),
        ("green-500", 34, 197, 94),
        ("emerald-400", 52, 211, 153),
        ("emerald-500", 16, 185, 129),
        ("teal-500", 20, 184, 166),
        ("cyan-400", 34, 211, 238),
        ("cyan-500", 6, 182, 212),
        ("sky-400", 56, 189, 248),
        ("sky-500", 14, 165, 233),
        ("blue-500", 59, 130, 246),
        ("blue-600", 37, 99, 235),
        ("indigo-500", 99, 102, 241),
        ("indigo-600", 79, 70, 229),
        ("violet-500", 139, 92, 246),
        ("purple-500", 168, 85, 247),
        ("fuchsia-500", 217, 70, 239),
        ("pink-500", 236, 72, 153),
        ("rose-500", 244, 63, 94),
    ];
    let mut best_name = "slate-500";
    let mut best_dist = i64::MAX;
    for &(name, pr, pg, pb) in PALETTE {
        let dr = i64::from(r) - i64::from(pr);
        let dg = i64::from(g) - i64::from(pg);
        let db = i64::from(b) - i64::from(pb);
        let dist = dr * dr + dg * dg + db * db;
        if dist < best_dist {
            best_dist = dist;
            best_name = name;
        }
    }
    if best_dist <= 1800 {
        best_name.to_string()
    } else {
        format!("bg-[#{clean}]")
    }
}

/// Formats a `ColorSwatchItem` into the requested clipboard representation
/// (`hex`, `hex_no_hash` / `hexnohash`, `rgb`, `hsl`, `tailwind`).
pub fn format_swatch_copy_value(swatch: &ColorSwatchItem, format: &str) -> String {
    match format.trim().to_ascii_lowercase().as_str() {
        "hex_no_hash" | "hexnohash" => swatch.hex.trim_start_matches('#').to_string(),
        "rgb" => swatch.rgb.clone(),
        "hsl" => swatch.hsl.clone(),
        "tailwind" => nearest_tailwind_token_from_hex(&swatch.hex),
        _ => swatch.hex.clone(),
    }
}

#[tauri::command]
pub async fn complete_color_pick(
    app: AppHandle,
    state: State<'_, AppState>,
    sample: PixelColorSample,
    format: String,
    keep_open: Option<bool>,
) -> Result<ColorSwatchItem, String> {
    let swatch = create_color_swatch(&sample);
    let copy_val = format_swatch_copy_value(&swatch, &format);
    let copy_val_clip = copy_val.clone();
    tauri::async_runtime::spawn_blocking(move || {
        copy_text_to_clipboard(&copy_val_clip).map_err(|e| format!("复制色值失败: {e}"))
    })
    .await
    .map_err(|e| format!("复制色值线程异常: {e}"))??;

    let stay_open = keep_open.unwrap_or(false);
    if !stay_open {
        let prev_fid = state
            .active_capture
            .lock()
            .ok()
            .and_then(|mut active| active.take().map(|s| s.frame_id));
        if let Some(old_fid) = prev_fid {
            let _ = state.release_frame_if_unreferenced(&old_fid);
        }
        windows::hide_overlay_window(&app);
    }

    let app_bg = app.clone();
    let swatch_bg = swatch.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        st.add_color_swatch(swatch_bg);
        let _ = app_bg.emit("swatches-updated", true);
        if !stay_open {
            windows::maybe_show_tray_toast(&app_bg, &st, "色值已复制", &copy_val, "success");
        }
    });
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
pub async fn delete_color_swatch(
    app: AppHandle,
    swatch_id: String,
) -> Result<Vec<ColorSwatchItem>, String> {
    let app_bg = app.clone();
    let remaining = tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let mut guard = st
            .color_swatches
            .lock()
            .map_err(|_| "color_swatches lock poisoned".to_string())?;
        guard.retain(|s| s.id != swatch_id);
        st.persist_color_swatches(&guard);
        Ok::<Vec<ColorSwatchItem>, String>(guard.clone())
    })
    .await
    .map_err(|e| format!("删除色板线程异常: {e}"))??;
    let _ = app.emit("swatches-updated", true);
    Ok(remaining)
}

#[tauri::command]
pub async fn clear_color_swatches(app: AppHandle) -> Result<(), String> {
    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let mut guard = st
            .color_swatches
            .lock()
            .map_err(|_| "color_swatches lock poisoned".to_string())?;
        guard.clear();
        st.persist_color_swatches(&guard);
        Ok::<(), String>(())
    })
    .await
    .map_err(|e| format!("清空色板线程异常: {e}"))??;
    let _ = app.emit("swatches-updated", true);
    Ok(())
}

/// Spawns non-blocking post-capture housekeeping (fast history PNG write, capture count,
/// settings persistence, event emits, corner toast, background Pro OCR indexing, and optional
/// silent cloud upload) AFTER the overlay is already hidden.
#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_post_capture_housekeeping(
    app: AppHandle,
    frame: Arc<RgbaFrame>,
    history_title: String,
    history_kind: CaptureHistoryKind,
    ocr_preview: String,
    settings_to_emit: Option<AppSettings>,
    toast: Option<(String, String, String)>,
    allow_auto_upload: bool,
) {
    tauri::async_runtime::spawn(async move {
        let app_bg = app.clone();
        let frame_for_upload = Arc::clone(&frame);
        let should_auto_upload = tauri::async_runtime::spawn_blocking(move || {
            let st = app_bg.state::<AppState>();
            let saved = st.save_capture_to_history_if_enabled(
                &frame,
                &history_title,
                history_kind,
                &ocr_preview,
            );
            st.increment_completed_capture_count();
            let current_settings = st.settings.lock().ok().map(|s| s.clone());
            if let Some(ref updated_settings) = current_settings {
                if settings_to_emit.is_some() {
                    let _ = app_bg.emit("settings-updated", updated_settings);
                }
            }
            let _ = app_bg.emit("history-updated", true);
            if let Some((title, subtitle, kind)) = toast {
                windows::maybe_show_tray_toast(&app_bg, &st, &title, &subtitle, &kind);
            }

            // Background offline OCR full-text indexing for Pro history search (zero UI freeze)
            if let Some(saved_item) = saved {
                let auto_index = current_settings
                    .as_ref()
                    .map(|s| s.auto_index_history_ocr)
                    .unwrap_or(true);
                if ocr_preview.trim().is_empty()
                    && matches!(
                        history_kind,
                        CaptureHistoryKind::Screenshot | CaptureHistoryKind::LongScreenshot
                    )
                    && auto_index
                    && st.is_pro_feature_unlocked(ProFeatureKey::OfflineOcr)
                {
                    let _ = st.enqueue_background_ocr(crate::state::BgOcrJob::History {
                        history_id: saved_item.id.clone(),
                        frame: (*frame).clone(),
                    });
                }
            }

            allow_auto_upload
                && current_settings
                    .as_ref()
                    .map(|s| s.image_upload.enabled && s.image_upload.auto_upload_on_capture)
                    .unwrap_or(false)
                && st.is_pro_feature_unlocked(ProFeatureKey::CloudUpload)
        })
        .await
        .unwrap_or(false);

        if should_auto_upload {
            crate::commands::upload::upload_rgba_silently(&app, frame_for_upload).await;
        }
    });
}

/// Shared non-blocking executor for `complete_capture_region_action`,
/// `complete_capture_action_binary`, and legacy `complete_capture_action`.
async fn execute_capture_action(
    app: AppHandle,
    state: &AppState,
    mut frame: RgbaFrame,
    action: String,
    rect: Option<RectArea>,
    beautify: Option<BeautifyConfig>,
    target_path: Option<String>,
) -> Result<CaptureActionResponse, String> {
    let mut beautify_applied = false;
    if let Some(cfg) = beautify {
        if cfg.enabled {
            let app_check = app.clone();
            let unlocked = tauri::async_runtime::spawn_blocking(move || {
                app_check
                    .state::<AppState>()
                    .is_pro_feature_unlocked(ProFeatureKey::AdvancedAnnotation)
            })
            .await
            .map_err(|e| format!("校验美化授权失败: {e}"))?;
            if unlocked {
                frame = tauri::async_runtime::spawn_blocking(move || {
                    let (rgba, w, h) =
                        render_beautified_rgba(&frame.rgba, frame.width, frame.height, &cfg)?;
                    RgbaFrame::new(w, h, rgba).map_err(|e| e.to_string())
                })
                .await
                .map_err(|e| format!("美化渲染线程异常: {e}"))??;
                beautify_applied = true;
            } else {
                let app_pw = app.clone();
                let _ = tauri::async_runtime::spawn_blocking(move || {
                    app_pw
                        .state::<AppState>()
                        .track_paywall_view(Some(ProFeatureKey::AdvancedAnnotation));
                })
                .await;
            }
        }
    }

    let active_session = state.active_capture.lock().ok().and_then(|g| g.clone());

    // Update `last_capture_region` in memory immediately (<1us) and persist in background task.
    let mut updated_settings_for_emit: Option<AppSettings> = None;
    if let (Some(r), Some(sess)) = (rect, active_session.as_ref()) {
        if sess.mode != CaptureMode::ReAnnotate && r.width >= 8 && r.height >= 8 {
            if let Ok(mut guard) = state.settings.lock() {
                guard.last_capture_region = Some(LastCaptureRegion {
                    display_id: sess.display_id,
                    region: r,
                });
                updated_settings_for_emit = Some(guard.clone());
            }
        }
    }

    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();

    let act = action.trim().to_ascii_lowercase();
    if !beautify_applied
        && settings.window_capture_shadow_padding
        && active_session
            .as_ref()
            .is_some_and(|s| s.mode == CaptureMode::WindowPick)
        && act != "ocr"
        && act != "qr"
    {
        let win_shadow = BeautifyConfig {
            enabled: true,
            transparent_bg: true,
            padding_px: 28,
            corner_radius_px: 10,
            shadow_blur_px: 26,
            frame_style: BeautifyFrameStyle::None,
            show_window_chrome: false,
            inset_px: 0,
            ..Default::default()
        };
        let (next_frame, applied) = tauri::async_runtime::spawn_blocking(move || {
            match render_beautified_rgba(&frame.rgba, frame.width, frame.height, &win_shadow)
                .and_then(|(rgba, w, h)| RgbaFrame::new(w, h, rgba).map_err(|e| e.to_string()))
            {
                Ok(shadowed) => (shadowed, true),
                Err(_) => (frame, false),
            }
        })
        .await
        .map_err(|e| format!("窗口阴影渲染线程异常: {e}"))?;
        frame = next_frame;
        if applied {
            beautify_applied = true;
        }
    }

    let frame = Arc::new(frame);
    match act.as_str() {
        "copy" => {
            let frame_clip = Arc::clone(&frame);
            tauri::async_runtime::spawn_blocking(move || {
                copy_rgba_to_clipboard(&frame_clip).map_err(|e| format!("复制到剪贴板失败: {e}"))
            })
            .await
            .map_err(|e| format!("复制剪贴板线程异常: {e}"))??;

            // Instant overlay dismiss before background history PNG encode & toast.
            let done_cap_fid = state
                .active_capture
                .lock()
                .ok()
                .and_then(|mut active| active.take().map(|s| s.frame_id));
            if let Some(old_fid) = done_cap_fid {
                let _ = state.release_frame_if_unreferenced(&old_fid);
            }
            windows::hide_overlay_window(&app);
            let qa_fid = if settings.show_quick_access_overlay {
                push_and_open_quick_access(
                    &app,
                    state,
                    Arc::clone(&frame),
                    "区域截图",
                    "已复制到剪贴板",
                    "",
                    &settings,
                )
            } else {
                String::new()
            };
            spawn_post_capture_housekeeping(
                app,
                frame,
                "区域截图".to_string(),
                CaptureHistoryKind::Screenshot,
                String::new(),
                updated_settings_for_emit,
                if settings.show_quick_access_overlay {
                    None
                } else {
                    Some((
                        "截图已复制".to_string(),
                        "已写入系统剪贴板，可直接粘贴使用".to_string(),
                        "success".to_string(),
                    ))
                },
                true,
            );

            Ok(CaptureActionResponse {
                action: "copy".to_string(),
                success: true,
                saved_path: String::new(),
                frame_id: qa_fid,
                message: "已复制到系统剪贴板".to_string(),
                pin_meta: None,
            })
        }
        "save" => {
            let frame_save = Arc::clone(&frame);
            let settings_save = settings.clone();
            let target_clone = target_path.clone();
            let default_dir = state.effective_images_dir();
            let saved_path = tauri::async_runtime::spawn_blocking(move || {
                let saved = save_frame_with_policy(
                    &frame_save,
                    "Shot",
                    &settings_save,
                    target_clone.as_deref(),
                    &default_dir,
                )?;
                if settings_save.auto_copy_after_capture {
                    let _ = copy_rgba_to_clipboard(&frame_save);
                }
                Ok::<String, String>(saved)
            })
            .await
            .map_err(|e| format!("保存截图线程异常: {e}"))??;

            // Instant overlay dismiss before background history PNG encode & toast.
            let done_cap_fid = state
                .active_capture
                .lock()
                .ok()
                .and_then(|mut active| active.take().map(|s| s.frame_id));
            if let Some(old_fid) = done_cap_fid {
                let _ = state.release_frame_if_unreferenced(&old_fid);
            }
            windows::hide_overlay_window(&app);
            let qa_fid = if settings.show_quick_access_overlay {
                push_and_open_quick_access(
                    &app,
                    state,
                    Arc::clone(&frame),
                    "区域截图",
                    "已保存至本地",
                    &saved_path,
                    &settings,
                )
            } else {
                String::new()
            };
            spawn_post_capture_housekeeping(
                app,
                frame,
                "区域截图".to_string(),
                CaptureHistoryKind::Screenshot,
                String::new(),
                updated_settings_for_emit,
                if settings.show_quick_access_overlay {
                    None
                } else {
                    Some((
                        "截图已保存".to_string(),
                        saved_path.clone(),
                        "success".to_string(),
                    ))
                },
                true,
            );

            Ok(CaptureActionResponse {
                action: "save".to_string(),
                success: true,
                saved_path: saved_path.clone(),
                frame_id: qa_fid,
                message: format!("已保存至 {saved_path}"),
                pin_meta: None,
            })
        }
        "pin" => {
            let source_pin_id = active_session
                .as_ref()
                .and_then(|s| s.source_pin_id.clone());

            if let Some(existing_pin_id) = source_pin_id {
                let meta = crate::commands::pin::replace_existing_pin_frame(
                    &app,
                    state,
                    &existing_pin_id,
                    (*frame).clone(),
                )?;
                let updated_fid = meta.frame_id.clone();
                if settings.auto_copy_after_capture {
                    let frame_clip = Arc::clone(&frame);
                    let _ = tauri::async_runtime::spawn_blocking(move || {
                        let _ = copy_rgba_to_clipboard(&frame_clip);
                    })
                    .await;
                }
                let done_cap_fid = state
                    .active_capture
                    .lock()
                    .ok()
                    .and_then(|mut active| active.take().map(|s| s.frame_id));
                if let Some(old_fid) = done_cap_fid {
                    let _ = state.release_frame_if_unreferenced(&old_fid);
                }
                windows::hide_overlay_window(&app);
                spawn_post_capture_housekeeping(
                    app,
                    frame,
                    "贴图二次标注".to_string(),
                    CaptureHistoryKind::Screenshot,
                    String::new(),
                    updated_settings_for_emit,
                    Some((
                        "贴图已更新".to_string(),
                        "二次标注已同步更新原置顶贴图".to_string(),
                        "success".to_string(),
                    )),
                    false,
                );
                return Ok(CaptureActionResponse {
                    action: "pin".to_string(),
                    success: true,
                    saved_path: String::new(),
                    frame_id: updated_fid,
                    message: "已更新原置顶贴图".to_string(),
                    pin_meta: Some(meta),
                });
            }

            let app_check = app.clone();
            let unlocked = tauri::async_runtime::spawn_blocking(move || {
                app_check
                    .state::<AppState>()
                    .is_pro_feature_unlocked(ProFeatureKey::UnlimitedPin)
            })
            .await
            .map_err(|e| format!("校验贴图授权失败: {e}"))?;

            if !unlocked {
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
                if let Ok(mut preserved) = state.active_capture_preserved.lock() {
                    *preserved = true;
                }
                let _ = windows::open_paywall_window(&app);
                return Err("免费版同时支持 5 张置顶贴图，升级专业版可解锁不限张数贴图".to_string());
            }

            let target_rect = resolve_pin_placement_rect(
                rect,
                active_session.as_ref(),
                frame.width,
                frame.height,
                beautify_applied,
            );
            let (frame_id, entry) = {
                let mut store = state
                    .frames
                    .lock()
                    .map_err(|_| "frame store lock poisoned".to_string())?;
                let (fid, ent) = store.insert_and_get_entry((*frame).clone(), "pin");
                store.mark_pinned(&fid);
                (fid, ent)
            };
            tauri::async_runtime::spawn_blocking(move || {
                let _ = entry.encoded_png();
            });

            let meta = match crate::commands::pin::create_and_open_pin(
                &app,
                state,
                frame_id.clone(),
                frame.width,
                frame.height,
                target_rect,
                false,
                None,
            ) {
                Ok(m) => m,
                Err(err) => {
                    let _ = state.release_frame_if_unreferenced(&frame_id);
                    return Err(err);
                }
            };
            if settings.auto_copy_after_capture {
                let frame_clip = Arc::clone(&frame);
                let _ = tauri::async_runtime::spawn_blocking(move || {
                    let _ = copy_rgba_to_clipboard(&frame_clip);
                })
                .await;
            }
            let done_cap_fid = state
                .active_capture
                .lock()
                .ok()
                .and_then(|mut active| active.take().map(|s| s.frame_id));
            if let Some(old_fid) = done_cap_fid {
                let _ = state.release_frame_if_unreferenced(&old_fid);
            }
            windows::hide_overlay_window(&app);
            spawn_post_capture_housekeeping(
                app,
                frame,
                "贴图截图".to_string(),
                CaptureHistoryKind::Screenshot,
                String::new(),
                updated_settings_for_emit,
                Some((
                    "已置顶贴图".to_string(),
                    "贴图已悬浮置顶，滚轮缩放 / 右键操作".to_string(),
                    "success".to_string(),
                )),
                false,
            );
            Ok(CaptureActionResponse {
                action: "pin".to_string(),
                success: true,
                saved_path: String::new(),
                frame_id,
                message: "已置顶贴图到桌面".to_string(),
                pin_meta: Some(meta),
            })
        }
        "dock" => {
            let dock_title = format!("截图 ({}×{})", frame.width, frame.height);
            let dock_state = crate::commands::split::push_frame_into_split_dock(
                &app,
                state,
                (*frame).clone(),
                dock_title,
                None,
            )?;
            let added_fid = dock_state
                .items
                .first()
                .map(|it| it.frame_id.clone())
                .unwrap_or_default();
            let done_cap_fid = state
                .active_capture
                .lock()
                .ok()
                .and_then(|mut active| active.take().map(|s| s.frame_id));
            if let Some(old_fid) = done_cap_fid {
                let _ = state.release_frame_if_unreferenced(&old_fid);
            }
            windows::hide_overlay_window(&app);
            spawn_post_capture_housekeeping(
                app,
                frame,
                "分屏参考截图".to_string(),
                CaptureHistoryKind::Screenshot,
                String::new(),
                updated_settings_for_emit,
                Some((
                    "已加入侧边分屏停靠栏".to_string(),
                    "在单显示器侧边常驻对照，可一键双图对比".to_string(),
                    "success".to_string(),
                )),
                false,
            );
            Ok(CaptureActionResponse {
                action: "dock".to_string(),
                success: true,
                saved_path: String::new(),
                frame_id: added_fid,
                message: "已加入侧边分屏停靠栏".to_string(),
                pin_meta: None,
            })
        }
        "ocr" => {
            let app_check = app.clone();
            let unlocked = tauri::async_runtime::spawn_blocking(move || {
                app_check
                    .state::<AppState>()
                    .is_pro_feature_unlocked(ProFeatureKey::OfflineOcr)
            })
            .await
            .map_err(|e| format!("校验 OCR 授权失败: {e}"))?;

            if !unlocked {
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
                if let Ok(mut preserved) = state.active_capture_preserved.lock() {
                    *preserved = true;
                }
                let _ = windows::open_paywall_window(&app);
                return Err("0-MB 原生离线 OCR 为 Pro 专业版功能".to_string());
            }

            let (frame_id, entry) = state
                .frames
                .lock()
                .map_err(|_| "frame store lock poisoned".to_string())?
                .insert_and_get_entry((*frame).clone(), "ocr");
            tauri::async_runtime::spawn_blocking(move || {
                let _ = entry.encoded_png();
            });

            let frame_ocr = Arc::clone(&frame);
            let fid_ocr = frame_id.clone();
            let app_ocr = app.clone();
            let ocr = tauri::async_runtime::spawn_blocking(move || {
                app_ocr
                    .state::<AppState>()
                    .recognize_frame_ocr(&frame_ocr, &fid_ocr, None)
            })
            .await
            .map_err(|e| format!("离线 OCR 线程异常: {e}"))??;

            let ocr_text = ocr.full_text.clone();
            let prev_ocr_fid = state
                .active_ocr
                .lock()
                .ok()
                .and_then(|mut active| active.replace(ocr).map(|o| o.source_frame_id));
            if let Some(old_ocr_fid) = prev_ocr_fid {
                if old_ocr_fid != frame_id {
                    let _ = state.release_frame_if_unreferenced(&old_ocr_fid);
                }
            }
            let done_cap_fid = state
                .active_capture
                .lock()
                .ok()
                .and_then(|mut active| active.take().map(|s| s.frame_id));
            if let Some(old_fid) = done_cap_fid {
                let _ = state.release_frame_if_unreferenced(&old_fid);
            }
            windows::hide_overlay_window(&app);
            windows::open_ocr_result_window(&app)?;
            let _ = app.emit("ocr-result-updated", true);
            spawn_post_capture_housekeeping(
                app,
                frame,
                "离线 OCR 识别".to_string(),
                CaptureHistoryKind::Ocr,
                ocr_text,
                updated_settings_for_emit,
                Some((
                    "离线 OCR 识别完成".to_string(),
                    "文字已提取并在独立窗口打开".to_string(),
                    "info".to_string(),
                )),
                false,
            );
            Ok(CaptureActionResponse {
                action: "ocr".to_string(),
                success: true,
                saved_path: String::new(),
                frame_id,
                message: "离线 OCR 识别完成".to_string(),
                pin_meta: None,
            })
        }
        "ocr_silent" => {
            let app_check = app.clone();
            let unlocked = tauri::async_runtime::spawn_blocking(move || {
                app_check
                    .state::<AppState>()
                    .is_pro_feature_unlocked(ProFeatureKey::OfflineOcr)
            })
            .await
            .map_err(|e| format!("校验 OCR 授权失败: {e}"))?;

            if !unlocked {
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
                if let Ok(mut preserved) = state.active_capture_preserved.lock() {
                    *preserved = true;
                }
                let _ = windows::open_paywall_window(&app);
                return Err("离线极速识字为 Pro 专业版功能".to_string());
            }

            let frame_ocr = Arc::clone(&frame);
            let app_ocr = app.clone();
            let merge_lines = settings.ocr_silent_merge_lines;
            let ocr = tauri::async_runtime::spawn_blocking(move || {
                app_ocr
                    .state::<AppState>()
                    .recognize_frame_ocr(&frame_ocr, "ocr_silent", None)
            })
            .await
            .map_err(|e| format!("极速静默识字线程异常: {e}"))??;

            let raw_text = ocr.full_text.trim().to_string();
            let final_text = if merge_lines {
                pinshot_core::merge_pdf_broken_lines(&raw_text)
            } else {
                raw_text
            };
            let char_count = final_text.chars().count();
            if !final_text.is_empty() {
                let copy_str = final_text.clone();
                let _ = tauri::async_runtime::spawn_blocking(move || {
                    copy_text_to_clipboard(&copy_str)
                })
                .await;
            }
            let done_cap_fid = state
                .active_capture
                .lock()
                .ok()
                .and_then(|mut active| active.take().map(|s| s.frame_id));
            if let Some(old_fid) = done_cap_fid {
                let _ = state.release_frame_if_unreferenced(&old_fid);
            }
            windows::hide_overlay_window(&app);
            let preview_snippet: String = final_text.chars().take(42).collect();
            let toast_body = if char_count == 0 {
                "选区内未检测到可识别文字".to_string()
            } else {
                format!("已提取 {char_count} 字并直接复制：{preview_snippet}")
            };
            spawn_post_capture_housekeeping(
                app,
                frame,
                "极速静默识字".to_string(),
                CaptureHistoryKind::Ocr,
                final_text,
                updated_settings_for_emit,
                Some(("极速识字已复制".to_string(), toast_body.clone(), "success".to_string())),
                false,
            );
            Ok(CaptureActionResponse {
                action: "ocr_silent".to_string(),
                success: true,
                saved_path: String::new(),
                frame_id: String::new(),
                message: toast_body,
                pin_meta: None,
            })
        }
        "qr" => {
            let frame_qr = Arc::clone(&frame);
            let qr = tauri::async_runtime::spawn_blocking(move || {
                decode_qr_from_rgba(&frame_qr.rgba, frame_qr.width, frame_qr.height)
            })
            .await
            .map_err(|e| format!("二维码识别线程异常: {e}"))?;
            let count = qr.items.len();
            if let Ok(mut active) = state.active_qr.lock() {
                *active = Some(qr);
            }
            if updated_settings_for_emit.is_some() {
                let app_bg = app.clone();
                tauri::async_runtime::spawn_blocking(move || {
                    let st = app_bg.state::<AppState>();
                    let updated_s = {
                        let Ok(guard) = st.settings.lock() else {
                            return;
                        };
                        st.persist_settings(&guard);
                        guard.clone()
                    };
                    let _ = app_bg.emit("settings-updated", &updated_s);
                });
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

/// Zero-IPC fast path for unannotated region captures: crops directly from the in-memory
/// `PixelFrameStore` `Arc<RgbaFrame>` (<1ms, zero frontend canvas export or pixel transfer!).
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn complete_capture_region_action(
    app: AppHandle,
    state: State<'_, AppState>,
    frame_id: String,
    crop_rect: RectArea,
    action: String,
    rect: Option<RectArea>,
    beautify: Option<BeautifyConfig>,
    target_path: Option<String>,
) -> Result<CaptureActionResponse, String> {
    let source = state
        .frames
        .lock()
        .map_err(|_| "frame store lock poisoned".to_string())?
        .get(&frame_id)
        .ok_or_else(|| "源截屏图像帧不存在或已释放".to_string())?;

    let cropped = tauri::async_runtime::spawn_blocking(move || {
        let safe_rect = clamp_rect_to_bounds(crop_rect, source.width, source.height)
            .ok_or_else(|| "截图选区超出画面边界，请重新框选".to_string())?;
        crop_rgba(&source, safe_rect).map_err(|e| format!("裁剪选区图像失败: {e}"))
    })
    .await
    .map_err(|e| format!("选区裁剪线程异常: {e}"))??;

    execute_capture_action(
        app,
        &state,
        cropped,
        action,
        rect.or(Some(crop_rect)),
        beautify,
        target_path,
    )
    .await
}

/// Raw binary IPC fast path for annotated captures: receives framed `[u32_le meta_len][json][rgba|png]`
/// directly as `InvokeBody::Raw` (zero JSON `number[]` serialization!).
#[tauri::command]
pub async fn complete_capture_action_binary(
    app: AppHandle,
    state: State<'_, AppState>,
    request: tauri::ipc::Request<'_>,
) -> Result<CaptureActionResponse, String> {
    let raw_bytes = extract_raw_ipc_bytes(request)?;

    let (meta, frame) = tauri::async_runtime::spawn_blocking(move || {
        let (meta_bytes, payload_bytes) = parse_framed_binary_payload(&raw_bytes)?;
        let meta: BinaryCaptureActionMeta = serde_json::from_slice(meta_bytes)
            .map_err(|e| format!("解析二进制截图元数据失败: {e}"))?;
        let frame = decode_binary_image_payload(
            payload_bytes,
            meta.pixel_format.as_deref(),
            meta.width,
            meta.height,
        )?;
        Ok::<_, String>((meta, frame))
    })
    .await
    .map_err(|e| format!("解码二进制截图线程异常: {e}"))??;

    execute_capture_action(
        app,
        &state,
        frame,
        meta.action,
        meta.rect,
        meta.beautify,
        meta.target_path,
    )
    .await
}

/// Legacy compatibility command accepting PNG bytes directly; delegates to the async executor.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn complete_capture_action(
    app: AppHandle,
    state: State<'_, AppState>,
    action: String,
    png_bytes: Vec<u8>,
    rect: Option<RectArea>,
    beautify: Option<BeautifyConfig>,
    target_path: Option<String>,
) -> Result<CaptureActionResponse, String> {
    let frame = tauri::async_runtime::spawn_blocking(move || {
        decode_image_bytes(&png_bytes).map_err(|e| format!("解码标注画布图像失败: {e}"))
    })
    .await
    .map_err(|e| format!("解码画布线程异常: {e}"))??;

    execute_capture_action(app, &state, frame, action, rect, beautify, target_path).await
}

/// Re-captures the most recently selected screen region with one click / hotkey (`Ctrl+Alt+R`).
/// When `auto_copy` is true (default), immediately copies the cropped region to clipboard and history;
/// when false, opens the cropped image in the annotation overlay for quick adjustments.
#[tauri::command]
pub async fn repeat_last_capture(
    app: AppHandle,
    state: State<'_, AppState>,
    auto_copy: Option<bool>,
) -> Result<CaptureActionResponse, String> {
    let last = state
        .settings
        .lock()
        .map(|s| s.last_capture_region)
        .unwrap_or(None)
        .ok_or_else(|| "尚未记录上次截图选区，请先完成一次区域截图".to_string())?;

    let Some(_capture_guard) = CaptureInFlightGuard::try_acquire(&state.capture_in_flight) else {
        return Err("正在准备截屏画面，请稍候".to_string());
    };

    let settings_snap = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
    let hdr_tone_map = settings_snap.hdr_tone_mapping_enabled;

    let any_hidden = windows::hide_windows_for_screen_capture(&app);
    windows::wait_for_compositor_after_hide(any_hidden).await;
    let _desktop_icons_guard = AutoHideDesktopIconsGuard::engage_if_enabled(
        settings_snap.auto_hide_desktop_icons_on_capture,
    )
    .await;

    let cropped = tokio::time::timeout(
        Duration::from_secs(12),
        tauri::async_runtime::spawn_blocking(move || {
            let displays = platform_list_displays().unwrap_or_default();
            if !displays.iter().any(|d| d.display_id == last.display_id) {
                return Err("上次截图所在的显示器已断开，请重新框选截图".to_string());
            }
            let (_display_info, mut full_frame) = capture_display(Some(last.display_id))
                .map_err(|e| format!("重复选区截屏失败: {e}"))?;
            if hdr_tone_map {
                apply_hdr_soft_tone_map_rgba(&mut full_frame.rgba);
            }
            let clamped = clamp_rect_to_bounds(last.region, full_frame.width, full_frame.height)
                .ok_or_else(|| "上次截图选区超出当前屏幕范围，请重新框选".to_string())?;
            crop_rgba(&full_frame, clamped).map_err(|e| format!("裁剪重复选区失败: {e}"))
        }),
    )
    .await
    .map_err(|_| "重复选区截屏超时，请稍后重试".to_string())?
    .map_err(|e| format!("重复选区截屏线程异常: {e}"))??;

    if auto_copy.unwrap_or(true) {
        let w = cropped.width;
        let h = cropped.height;
        let frame = Arc::new(cropped);
        let frame_clip = Arc::clone(&frame);
        tauri::async_runtime::spawn_blocking(move || {
            copy_rgba_to_clipboard(&frame_clip).map_err(|e| format!("复制到剪贴板失败: {e}"))
        })
        .await
        .map_err(|e| format!("复制重复选区线程异常: {e}"))??;

        let qa_fid = if settings_snap.show_quick_access_overlay {
            push_and_open_quick_access(
                &app,
                &state,
                Arc::clone(&frame),
                &format!("重复区域截图 ({w}×{h})"),
                "已重复截取并复制",
                "",
                &settings_snap,
            )
        } else {
            String::new()
        };

        spawn_post_capture_housekeeping(
            app,
            frame,
            format!("重复区域截图 ({w}×{h})"),
            CaptureHistoryKind::Screenshot,
            String::new(),
            None,
            if settings_snap.show_quick_access_overlay {
                None
            } else {
                Some((
                    "已重复截取上次选区".to_string(),
                    format!("{w}×{h} 已复制到剪贴板"),
                    "success".to_string(),
                ))
            },
            true,
        );
        Ok(CaptureActionResponse {
            action: "copy".to_string(),
            success: true,
            saved_path: String::new(),
            frame_id: qa_fid,
            message: format!("已重复截取上次选区 ({w}×{h}) 并复制到剪贴板"),
            pin_meta: None,
        })
    } else {
        let sess =
            open_frame_in_reannotate_overlay_async(&app, &state, cropped, "repeat", None).await?;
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
    default_dir: &Path,
) -> Result<String, String> {
    let format = settings.export_format;
    if let Some(path_str) = explicit_target_path {
        let trimmed = path_str.trim();
        if !trimmed.is_empty() {
            let app_data_dir = crate::state::registered_app_data_dir()
                .unwrap_or_else(|| default_dir.to_path_buf());
            let safe_target = crate::state::validate_export_target_path(
                trimmed,
                &["png", "jpg", "jpeg", "webp"],
                &app_data_dir,
            )?;
            let fmt = infer_format_from_path(trimmed).unwrap_or(format);
            let bytes = encode_rgba_image(frame, fmt, settings.jpeg_quality)
                .map_err(|e| format!("编码图片失败: {e}"))?;
            fs::write(&safe_target, &bytes).map_err(|e| format!("写入文件失败: {e}"))?;
            return Ok(safe_target.to_string_lossy().into_owned());
        }
    }

    let base_name = format_export_file_name(&settings.filename_template, type_tag, None, None);
    let saved = save_rgba_to_dir(
        default_dir,
        frame,
        &base_name,
        format,
        settings.jpeg_quality,
    )
    .map_err(|e| format!("保存到图片存储目录失败: {e}"))?;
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

/// Inserts a newly captured frame into `AppState.frames`, pushes a Quick Access preview card,
/// and opens the corner floating Quick Access window without stealing focus.
fn push_and_open_quick_access(
    app: &AppHandle,
    state: &AppState,
    frame: Arc<RgbaFrame>,
    title: &str,
    action_label: &str,
    saved_path: &str,
    settings: &AppSettings,
) -> String {
    let w = frame.width;
    let h = frame.height;
    let (frame_id, entry) = match state.frames.lock() {
        Ok(mut store) => store.insert_and_get_entry((*frame).clone(), "qa"),
        Err(_) => return String::new(),
    };
    tauri::async_runtime::spawn_blocking(move || {
        let _ = entry.encoded_png();
    });
    let fmt_label = match settings.export_format {
        ImageExportFormat::Png => "PNG",
        ImageExportFormat::Jpeg => "JPG",
        ImageExportFormat::Webp => "WEBP",
    };
    let now = now_epoch_ms();
    let item = QuickAccessItem {
        id: format!("qa_{}_{}", now, &frame_id[frame_id.len().saturating_sub(6)..]),
        frame_id: frame_id.clone(),
        history_id: String::new(),
        saved_path: saved_path.to_string(),
        title: title.to_string(),
        width: w,
        height: h,
        action_label: action_label.to_string(),
        format_label: fmt_label.to_string(),
        media_kind: "image".to_string(),
        duration_sec: None,
        created_at: now,
    };
    let items = state.push_quick_access_item(item);
    let _ = windows::open_quick_access_window(app, settings.quick_access_corner);
    let _ = app.emit("quick-access-updated", &items);
    frame_id
}

/// Pushes a newly exported MP4 recording or GIF clip into the floating Quick Access stack
/// so users can drag-out, quick-trim, reveal in folder, or dismiss without opening the main window.
#[allow(clippy::too_many_arguments)]
pub(crate) fn push_media_to_quick_access(
    app: &AppHandle,
    state: &AppState,
    frame: Arc<RgbaFrame>,
    title: &str,
    action_label: &str,
    saved_path: &str,
    media_kind: &str,
    duration_sec: Option<f64>,
) -> String {
    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
    if !settings.show_quick_access_overlay {
        return String::new();
    }
    let w = frame.width;
    let h = frame.height;
    let (frame_id, entry) = match state.frames.lock() {
        Ok(mut store) => store.insert_and_get_entry((*frame).clone(), "qa"),
        Err(_) => return String::new(),
    };
    tauri::async_runtime::spawn_blocking(move || {
        let _ = entry.encoded_png();
    });
    let fmt_label = if media_kind == "video" {
        "MP4"
    } else if media_kind == "gif" {
        "GIF"
    } else {
        "PNG"
    };
    let now = now_epoch_ms();
    let item = QuickAccessItem {
        id: format!("qa_{}_{}", now, &frame_id[frame_id.len().saturating_sub(6)..]),
        frame_id: frame_id.clone(),
        history_id: String::new(),
        saved_path: saved_path.to_string(),
        title: title.to_string(),
        width: w,
        height: h,
        action_label: action_label.to_string(),
        format_label: fmt_label.to_string(),
        media_kind: media_kind.to_string(),
        duration_sec,
        created_at: now,
    };
    let items = state.push_quick_access_item(item);
    let _ = windows::open_quick_access_window(app, settings.quick_access_corner);
    let _ = app.emit("quick-access-updated", &items);
    frame_id
}

fn find_quick_access_item(state: &AppState, item_id: &str) -> Result<QuickAccessItem, String> {
    let id = item_id.trim();
    state
        .quick_access_items
        .lock()
        .map_err(|_| "quick_access_items lock poisoned".to_string())?
        .iter()
        .find(|it| it.id == id)
        .cloned()
        .ok_or_else(|| "快速访问卡片已过期或关闭".to_string())
}

#[tauri::command]
pub fn get_quick_access_items(state: State<'_, AppState>) -> Result<Vec<QuickAccessItem>, String> {
    state
        .quick_access_items
        .lock()
        .map(|g| g.clone())
        .map_err(|_| "quick_access_items lock poisoned".to_string())
}

#[tauri::command]
pub fn dismiss_quick_access_item(
    app: AppHandle,
    state: State<'_, AppState>,
    item_id: String,
) -> Result<Vec<QuickAccessItem>, String> {
    let mut removed_fid: Option<String> = None;
    let remaining = {
        let mut list = state
            .quick_access_items
            .lock()
            .map_err(|_| "quick_access_items lock poisoned".to_string())?;
        if let Some(pos) = list.iter().position(|it| it.id == item_id.trim()) {
            removed_fid = Some(list.remove(pos).frame_id);
        }
        list.clone()
    };
    if let Some(fid) = removed_fid {
        let _ = state.release_frame_if_unreferenced(&fid);
    }
    if remaining.is_empty() {
        windows::hide_quick_access_window(&app);
    }
    let _ = app.emit("quick-access-updated", &remaining);
    Ok(remaining)
}

#[tauri::command]
pub fn close_quick_access_overlay(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let fids: Vec<String> = if let Ok(mut list) = state.quick_access_items.lock() {
        list.drain(..).map(|it| it.frame_id).collect()
    } else {
        Vec::new()
    };
    for fid in fids {
        let _ = state.release_frame_if_unreferenced(&fid);
    }
    windows::hide_quick_access_window(&app);
    let _ = app.emit("quick-access-updated", Vec::<QuickAccessItem>::new());
    Ok(())
}

#[tauri::command]
pub async fn quick_access_copy_item(
    app: AppHandle,
    state: State<'_, AppState>,
    item_id: String,
) -> Result<(), String> {
    let item = find_quick_access_item(&state, &item_id)?;
    let frame = state
        .load_frame_or_history(&item.frame_id)
        .ok_or_else(|| "图像帧已释放，请在历史记录中操作".to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        copy_rgba_to_clipboard(&frame).map_err(|e| format!("复制失败: {e}"))
    })
    .await
    .map_err(|e| format!("复制线程异常: {e}"))??;
    if let Ok(mut list) = state.quick_access_items.lock() {
        if let Some(entry) = list.iter_mut().find(|it| it.id == item.id) {
            entry.action_label = "已复制到剪贴板".to_string();
        }
        let _ = app.emit("quick-access-updated", &*list);
    }
    Ok(())
}

#[tauri::command]
pub async fn quick_access_save_item(
    app: AppHandle,
    state: State<'_, AppState>,
    item_id: String,
    target_path: Option<String>,
) -> Result<String, String> {
    let item = find_quick_access_item(&state, &item_id)?;
    let frame = state
        .load_frame_or_history(&item.frame_id)
        .ok_or_else(|| "图像帧已释放，请在历史记录中保存".to_string())?;
    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
    let default_dir = state.effective_images_dir();
    let saved = tauri::async_runtime::spawn_blocking(move || {
        save_frame_with_policy(&frame, "Shot", &settings, target_path.as_deref(), &default_dir)
    })
    .await
    .map_err(|e| format!("保存线程异常: {e}"))??;
    if let Ok(mut list) = state.quick_access_items.lock() {
        if let Some(entry) = list.iter_mut().find(|it| it.id == item.id) {
            entry.saved_path = saved.clone();
            entry.action_label = "已保存至本地".to_string();
        }
        let _ = app.emit("quick-access-updated", &*list);
    }
    Ok(saved)
}

#[tauri::command]
pub async fn quick_access_pin_item(
    app: AppHandle,
    state: State<'_, AppState>,
    item_id: String,
) -> Result<PinWindowMeta, String> {
    let item = find_quick_access_item(&state, &item_id)?;
    let frame = state
        .load_frame_or_history(&item.frame_id)
        .ok_or_else(|| "图像帧已释放".to_string())?;
    let app_check = app.clone();
    let unlocked = tauri::async_runtime::spawn_blocking(move || {
        app_check
            .state::<AppState>()
            .is_pro_feature_unlocked(ProFeatureKey::UnlimitedPin)
    })
    .await
    .map_err(|e| format!("校验贴图授权失败: {e}"))?;
    if !unlocked {
        let _ = windows::open_paywall_window(&app);
        return Err("免费版同时支持 5 张置顶贴图，升级专业版可解锁不限张数贴图".to_string());
    }
    let (fid, entry) = {
        let mut store = state
            .frames
            .lock()
            .map_err(|_| "frame store lock poisoned".to_string())?;
        let (f, ent) = store.insert_and_get_entry((*frame).clone(), "pin");
        store.mark_pinned(&f);
        (f, ent)
    };
    tauri::async_runtime::spawn_blocking(move || {
        let _ = entry.encoded_png();
    });
    let meta = crate::commands::pin::create_and_open_pin(
        &app,
        &state,
        fid,
        frame.width,
        frame.height,
        None,
        false,
        None,
    )?;
    let _ = dismiss_quick_access_item(app, state, item_id);
    Ok(meta)
}

#[tauri::command]
pub async fn quick_access_annotate_item(
    app: AppHandle,
    state: State<'_, AppState>,
    item_id: String,
) -> Result<CaptureSessionData, String> {
    let item = find_quick_access_item(&state, &item_id)?;
    let frame = state
        .load_frame_or_history(&item.frame_id)
        .ok_or_else(|| "图像帧已释放".to_string())?;
    windows::hide_quick_access_window(&app);
    open_frame_in_reannotate_overlay_async(&app, &state, (*frame).clone(), "qa_edit", None).await
}

#[tauri::command]
pub async fn quick_access_ocr_item(
    app: AppHandle,
    state: State<'_, AppState>,
    item_id: String,
) -> Result<(), String> {
    let item = find_quick_access_item(&state, &item_id)?;
    let app_check = app.clone();
    let unlocked = tauri::async_runtime::spawn_blocking(move || {
        app_check
            .state::<AppState>()
            .is_pro_feature_unlocked(ProFeatureKey::OfflineOcr)
    })
    .await
    .map_err(|e| format!("校验 OCR 授权失败: {e}"))?;
    if !unlocked {
        let _ = windows::open_paywall_window(&app);
        return Err("离线文字识别为 Pro 专业版功能".to_string());
    }
    let frame = state
        .load_frame_or_history(&item.frame_id)
        .ok_or_else(|| "图像帧已释放".to_string())?;
    let fid = item.frame_id.clone();
    let app_ocr = app.clone();
    let ocr = tauri::async_runtime::spawn_blocking(move || {
        app_ocr.state::<AppState>().recognize_frame_ocr(&frame, &fid, None)
    })
    .await
    .map_err(|e| format!("OCR 识别线程异常: {e}"))??;
    if let Ok(mut active) = state.active_ocr.lock() {
        *active = Some(ocr);
    }
    windows::open_ocr_result_window(&app)?;
    let _ = app.emit("ocr-result-updated", true);
    Ok(())
}

#[tauri::command]
pub async fn quick_access_upload_item(
    app: AppHandle,
    state: State<'_, AppState>,
    item_id: String,
) -> Result<ImageUploadResult, String> {
    let item = find_quick_access_item(&state, &item_id)?;
    ensure_cloud_upload_pro(&app, false).await?;
    ensure_upload_configured_fast(&state)?;
    let frame = state
        .load_frame_or_history(&item.frame_id)
        .ok_or_else(|| "图像帧已释放".to_string())?;
    let result = upload_rgba_with_active_config(&app, &frame, "Shot").await?;
    if let Ok(mut list) = state.quick_access_items.lock() {
        if let Some(entry) = list.iter_mut().find(|it| it.id == item.id) {
            entry.action_label = "已上传图床并复制链接".to_string();
        }
        let _ = app.emit("quick-access-updated", &*list);
    }
    Ok(result)
}

#[tauri::command]
pub fn quick_access_reveal_item(
    app: AppHandle,
    state: State<'_, AppState>,
    item_id: String,
) -> Result<(), String> {
    let item = find_quick_access_item(&state, &item_id)?;
    let path_str = item.saved_path.trim();
    if path_str.is_empty() {
        return Err("当前截图尚未保存为本地文件，请先点击「保存」".to_string());
    }
    let pb = PathBuf::from(path_str);
    if !pb.is_file() {
        return Err("文件已被移动或删除".to_string());
    }
    app.opener()
        .reveal_item_in_dir(&pb)
        .map_err(|e| format!("打开文件所在位置失败: {e}"))
}

#[tauri::command]
pub async fn quick_access_delete_item(
    app: AppHandle,
    state: State<'_, AppState>,
    item_id: String,
) -> Result<Vec<QuickAccessItem>, String> {
    let item = find_quick_access_item(&state, &item_id)?;
    let saved = item.saved_path.trim().to_string();
    if !saved.is_empty() {
        let pb = PathBuf::from(saved);
        if pb.is_file() {
            let _ = tauri::async_runtime::spawn_blocking(move || move_file_to_trash(&pb)).await;
        }
    }
    dismiss_quick_access_item(app, state, item_id)
}

/// Materializes a Quick Access screenshot/video/GIF to a real local file path and initiates
/// native OS file drag-and-drop so the user can drop it directly into chat apps, browsers, or desktop.
#[tauri::command]
pub async fn start_quick_access_file_drag(
    state: State<'_, AppState>,
    item_id: String,
) -> Result<(), String> {
    let item = find_quick_access_item(&state, &item_id)?;
    let existing_path = item.saved_path.trim().to_string();
    let target_file = if !existing_path.is_empty() && Path::new(&existing_path).is_file() {
        PathBuf::from(existing_path)
    } else {
        let frame = state
            .load_frame_or_history(&item.frame_id)
            .ok_or_else(|| "图像帧已释放，无法拖出文件".to_string())?;
        let drag_dir = state.app_data_dir.join("cache").join("drag_out");
        let _ = fs::create_dir_all(&drag_dir);
        let safe_id: String = item
            .id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .collect();
        let file_path = drag_dir.join(format!("PinShot_{safe_id}.png"));
        let out_copy = file_path.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let png = encode_rgba_image(&frame, ImageExportFormat::Png, 95)
                .map_err(|e| format!("生成待拖出图片失败: {e}"))?;
            fs::write(&out_copy, png).map_err(|e| format!("写入待拖出文件失败: {e}"))
        })
        .await
        .map_err(|e| format!("拖出准备线程异常: {e}"))??;
        file_path
    };

    tauri::async_runtime::spawn_blocking(move || {
        start_native_file_drag(&target_file).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("拖出文件线程异常: {e}"))?
}

/// Opens a Quick Access video/GIF item inside the video preview & trim studio.
#[tauri::command]
pub async fn quick_access_open_video_editor(
    app: AppHandle,
    state: State<'_, AppState>,
    item_id: String,
) -> Result<(), String> {
    let item = find_quick_access_item(&state, &item_id)?;
    let path_str = item.saved_path.trim().to_string();
    if path_str.is_empty() || !Path::new(&path_str).is_file() {
        return Err("视频文件未找到或已被移除".to_string());
    }
    windows::hide_quick_access_window(&app);
    let _ = crate::commands::media::open_video_export_studio(app, state, path_str).await?;
    Ok(())
}

/// Switches the active capture overlay session into a standalone resizable desktop Annotator window.
#[tauri::command]
pub async fn open_standalone_annotator(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let active = state
        .active_capture
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .ok_or_else(|| "当前没有可标注的截图会话".to_string())?;
    windows::hide_overlay_window(&app);
    windows::open_annotator_window(&app)?;
    let _ = app.emit_to(windows::WINDOW_ANNOTATOR, "capture-session-updated", &active);
    Ok(())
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
            available_displays: Vec::new(),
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

    #[test]
    fn parse_framed_binary_payload_handles_utf8_meta_and_rejects_corrupt_frames() {
        let meta = r#"{"action":"copy","targetPath":"C:\\截图\\测试.png"}"#;
        let meta_bytes = meta.as_bytes();
        let payload = [10u8, 20, 30, 255, 40, 50, 60, 255];
        let mut framed = Vec::new();
        framed.extend_from_slice(&(meta_bytes.len() as u32).to_le_bytes());
        framed.extend_from_slice(meta_bytes);
        framed.extend_from_slice(&payload);

        let (parsed_meta, parsed_payload) =
            parse_framed_binary_payload(&framed).expect("valid framed binary");
        assert_eq!(parsed_meta, meta_bytes);
        assert_eq!(parsed_payload, &payload);

        // Truncated header (<4 bytes)
        assert!(parse_framed_binary_payload(&[1, 2, 3]).is_err());
        // Declared meta_len exceeds total length
        let mut oob = Vec::new();
        oob.extend_from_slice(&999u32.to_le_bytes());
        oob.extend_from_slice(b"{}");
        assert!(parse_framed_binary_payload(&oob).is_err());
    }

    #[test]
    fn decode_binary_image_payload_supports_zero_decode_rgba_png_and_rejects_bad_inputs() {
        // Direct RGBA8 zero-decode path
        let rgba = vec![12u8, 34, 56, 255, 78, 90, 123, 255];
        let direct = decode_binary_image_payload(&rgba, Some("rgba"), Some(2), Some(1))
            .expect("direct rgba decode");
        assert_eq!(direct.width, 2);
        assert_eq!(direct.height, 1);
        assert_eq!(direct.rgba, rgba);

        // PNG encoded path
        let png_bytes = pinshot_platform::encode_rgba_png_fast(&direct).expect("encode fast png");
        let from_png = decode_binary_image_payload(&png_bytes, Some("png"), None, None)
            .expect("png payload decode");
        assert_eq!(from_png.width, 2);
        assert_eq!(from_png.height, 1);
        assert_eq!(from_png.rgba, rgba);

        // Error cases: wrong length, missing dimensions, invalid format, corrupt PNG
        assert!(decode_binary_image_payload(&rgba[..4], Some("rgba"), Some(2), Some(1)).is_err());
        assert!(decode_binary_image_payload(&rgba, Some("rgba"), None, Some(1)).is_err());
        assert!(decode_binary_image_payload(&rgba, Some("bmp"), Some(2), Some(1)).is_err());
        assert!(decode_binary_image_payload(b"not-a-png", Some("png"), None, None).is_err());
    }

    #[test]
    fn format_swatch_copy_value_supports_hex_hex_no_hash_rgb_and_hsl() {
        let swatch = ColorSwatchItem {
            id: "sw_1".to_string(),
            hex: "#2563EB".to_string(),
            rgb: "rgb(37, 99, 235)".to_string(),
            hsl: "hsl(221, 83%, 53%)".to_string(),
            created_at: 1,
        };
        assert_eq!(format_swatch_copy_value(&swatch, "hex"), "#2563EB");
        assert_eq!(format_swatch_copy_value(&swatch, "hex_no_hash"), "2563EB");
        assert_eq!(format_swatch_copy_value(&swatch, "HexNoHash"), "2563EB");
        assert_eq!(format_swatch_copy_value(&swatch, "rgb"), "rgb(37, 99, 235)");
        assert_eq!(
            format_swatch_copy_value(&swatch, "hsl"),
            "hsl(221, 83%, 53%)"
        );
        assert_eq!(format_swatch_copy_value(&swatch, "unknown"), "#2563EB");
    }

    #[test]
    fn normalize_local_image_path_decodes_cjk_file_uris_and_preserves_raw_paths() {
        // Windows file:/// URI with UTF-8 CJK percent-encoding, spaces, and literal '+'
        assert_eq!(
            normalize_local_image_path(
                "file:///C:/Users/%E5%BC%A0%E4%B8%89/My%20Shots/a+b%20%E6%88%AA%E5%9B%BE.png"
            ),
            "C:/Users/张三/My Shots/a+b 截图.png"
        );
        // Encoded drive colon
        assert_eq!(
            normalize_local_image_path("file:///D%3A/%E5%9B%BE%E7%89%87/shot.webp"),
            "D:/图片/shot.webp"
        );
        // macOS file:/// URI and file://localhost/ authority
        assert_eq!(
            normalize_local_image_path(
                "file:///Users/alice/%E6%A1%8C%E9%9D%A2/a+b%20%E5%9B%BE.png"
            ),
            "/Users/alice/桌面/a+b 图.png"
        );
        assert_eq!(
            normalize_local_image_path("file://localhost/Users/alice/%E5%9B%BE.png"),
            "/Users/alice/图.png"
        );
        assert_eq!(
            normalize_local_image_path("file://localhost/C:/Users/%E5%9B%BE.png"),
            "C:/Users/图.png"
        );
        // Windows UNC share URIs (ASCII & non-ASCII host)
        assert_eq!(
            normalize_local_image_path("file://nas01/share/%E6%88%AA%E5%9B%BE/a%20b.png"),
            "//nas01/share/截图/a b.png"
        );
        assert_eq!(
            normalize_local_image_path("file://服务器/share/%E5%9B%BE.png"),
            "//服务器/share/图.png"
        );
        // Raw filesystem paths with literal '%20' and '+' must stay completely untouched
        assert_eq!(
            normalize_local_image_path(r"  C:\Users\张三\shot%20final+1.png  "),
            r"C:\Users\张三\shot%20final+1.png"
        );
        assert_eq!(
            normalize_local_image_path("/Users/alice/Desktop/report%20100%.png"),
            "/Users/alice/Desktop/report%20100%.png"
        );
        // Malformed percent sequences in file:// URIs do not panic and stay literal
        assert_eq!(
            normalize_local_image_path("file:///tmp/bad%ZZname%2.png"),
            "/tmp/bad%ZZname%2.png"
        );
    }
}
