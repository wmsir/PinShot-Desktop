use crate::commands::upload::{
    ensure_cloud_upload_pro, ensure_upload_configured_fast, upload_media_file_for_share,
    upload_rgba_with_active_config,
};
use crate::state::AppState;
use crate::windows;
use base64::{engine::general_purpose::STANDARD as BASE64_STANDARD, Engine as _};
use pinshot_core::{
    analyze_scroll_frame, apply_hdr_soft_tone_map_rgba, compose_scroll_rgba, decode_qr_from_rgba,
    detect_smart_snap_regions, format_export_file_name, render_beautified_rgba, AppSettings,
    BeautifyConfig, CaptureHistoryKind, CaptureMode, CaptureSessionData, ColorSwatchItem,
    CornerToastPayload, DisplayTargetInfo, ImageExportFormat, ImageUploadResult,
    LastCaptureRegion, OcrEngineMode, OcrResultData, PinWindowMeta, PixelColorSample,
    ProFeatureKey, QuickAccessItem, RectArea, ScrollStitchProgress, ScrollStitchStatus,
    SmartSnapCandidate, UploadLinkFormat, WindowSnapRect, DEFAULT_MAX_SCROLL_HEIGHT_PX,
    SCROLL_STATUS_BLANK, SCROLL_STATUS_MATCHED, SCROLL_STATUS_ROLLED_BACK, SCROLL_STATUS_STATIC,
};
use pinshot_platform::desktop_env::TempCleanWallpaperGuard;
use pinshot_platform::file_drag::start_native_file_drag;
use pinshot_platform::{
    are_desktop_icons_hidden, capture_display, capture_display_region,
    capture_virtual_desktop_all_monitors as platform_capture_virtual_desktop_all_monitors,
    capture_window_by_id, compute_global_region_bounds, compute_global_region_center,
    copy_rgba_to_clipboard, copy_text_to_clipboard, create_color_swatch, crop_rgba,
    decode_image_bytes, decode_image_file, encode_rgba_image, encode_rgba_png_fast,
    get_cursor_position_physical, inspect_ppocr_install, is_cursor_inside_global_rect,
    list_displays as platform_list_displays, list_visible_window_rects, move_cursor_physical,
    move_file_to_trash, now_epoch_ms, sample_rgba_color, save_rgba_to_dir,
    scroll_wheel_2axis as platform_scroll_wheel_2axis, scroll_wheel_down,
    scroll_wheel_horizontal as platform_scroll_wheel_horizontal, select_display_for_cursor,
    set_desktop_icons_hidden, warmup_ppocr_sessions, RgbaFrame,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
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

/// Public DTO describing a simultaneously frozen monitor snapshot in an active capture session.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FrozenCaptureDisplayInfo {
    pub display_id: u32,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width_px: u32,
    pub height_px: u32,
    pub scale_factor: f64,
    pub is_default: bool,
    pub is_active: bool,
    pub frame_id: String,
    pub captured_at: u64,
}

struct FrozenDisplaySnapshot {
    display: DisplayTargetInfo,
    frame: Arc<RgbaFrame>,
    frame_id: String,
    window_rects: Vec<WindowSnapRect>,
    smart_snap_rects: Vec<SmartSnapCandidate>,
    captured_at: u64,
}

static FROZEN_DISPLAY_SNAPSHOTS: OnceLock<Mutex<HashMap<u32, FrozenDisplaySnapshot>>> =
    OnceLock::new();

fn frozen_display_snapshots_slot() -> &'static Mutex<HashMap<u32, FrozenDisplaySnapshot>> {
    FROZEN_DISPLAY_SNAPSHOTS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn clear_frozen_display_snapshots(state: &AppState) {
    let drained: Vec<String> = frozen_display_snapshots_slot()
        .lock()
        .map(|mut map| map.drain().map(|(_, snap)| snap.frame_id).collect())
        .unwrap_or_default();
    for fid in drained {
        let _ = state.release_frame_if_unreferenced(&fid);
    }
}

fn sorted_frozen_display_targets(
    map: &HashMap<u32, FrozenDisplaySnapshot>,
) -> Vec<DisplayTargetInfo> {
    let mut displays: Vec<DisplayTargetInfo> =
        map.values().map(|snap| snap.display.clone()).collect();
    displays.sort_by(|a, b| {
        b.is_default
            .cmp(&a.is_default)
            .then_with(|| a.x.cmp(&b.x))
            .then_with(|| a.y.cmp(&b.y))
            .then_with(|| a.display_id.cmp(&b.display_id))
    });
    displays
}

fn activate_frozen_display_snapshot(
    app: &AppHandle,
    state: &AppState,
    target_display_id: u32,
) -> Result<Option<CaptureSessionData>, String> {
    let (display_info, frame_id, window_rects, smart_snap_rects, available_displays) = {
        let mut map = frozen_display_snapshots_slot()
            .lock()
            .map_err(|_| "frozen display cache lock poisoned".to_string())?;
        let Some(snap) = map.get_mut(&target_display_id) else {
            return Ok(None);
        };
        let has_in_store = state
            .frames
            .lock()
            .is_ok_and(|store| store.get(&snap.frame_id).is_some());
        if !has_in_store {
            let (new_fid, entry) = state
                .frames
                .lock()
                .map_err(|_| "frame store lock poisoned".to_string())?
                .insert_and_get_entry((*snap.frame).clone(), "cap_frz");
            snap.frame_id = new_fid;
            tauri::async_runtime::spawn_blocking(move || {
                let _ = entry.encoded_png();
            });
        }
        let d = snap.display.clone();
        let fid = snap.frame_id.clone();
        let wrects = snap.window_rects.clone();
        let srects = snap.smart_snap_rects.clone();
        let all_displays = sorted_frozen_display_targets(&map);
        (d, fid, wrects, srects, all_displays)
    };

    let target_mode = state
        .active_capture
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|s| s.mode))
        .unwrap_or(CaptureMode::Standard);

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
        let still_frozen = frozen_display_snapshots_slot()
            .lock()
            .is_ok_and(|map| map.values().any(|s| s.frame_id == old_fid));
        if !still_frozen {
            let _ = state.release_frame_if_unreferenced(&old_fid);
        }
    }
    if let Ok(mut preserved) = state.active_capture_preserved.lock() {
        *preserved = false;
    }

    windows::relocate_overlay_for_frozen_display(app, &display_info, &session)?;
    Ok(Some(session))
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

    clear_frozen_display_snapshots(&state);

    let enable_smart_snap = settings.enable_smart_snap
        && !matches!(
            target_mode,
            CaptureMode::Eyedropper | CaptureMode::RecordFullscreen
        );
    let hdr_tone_map = settings.hdr_tone_mapping_enabled;

    type CapturedDisplayBundle = (
        DisplayTargetInfo,
        RgbaFrame,
        Vec<WindowSnapRect>,
        Vec<SmartSnapCandidate>,
    );

    let (primary_display_id, captured_bundles, available_displays) = tokio::time::timeout(
        Duration::from_secs(12),
        tauri::async_runtime::spawn_blocking(move || {
            let available_displays = platform_list_displays().unwrap_or_default();
            if available_displays.len() > 1 {
                let target_id = chosen_display
                    .or_else(|| {
                        select_display_for_cursor(
                            &available_displays,
                            get_cursor_position_physical(),
                        )
                    })
                    .or_else(|| {
                        available_displays
                            .iter()
                            .find(|d| d.is_default)
                            .map(|d| d.display_id)
                    })
                    .unwrap_or(available_displays[0].display_id);

                // Simultaneously capture ALL connected monitors at the exact instant capture
                // starts so hover menus and transient popups stay frozen on every display.
                let bundles: Vec<CapturedDisplayBundle> = std::thread::scope(|scope| {
                    let jobs: Vec<_> = available_displays
                        .iter()
                        .map(|disp| {
                            let disp_id = disp.display_id;
                            scope.spawn(move || -> Option<CapturedDisplayBundle> {
                                let (display_info, mut frame) =
                                    capture_display(Some(disp_id)).ok()?;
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
                                    detect_smart_snap_regions(
                                        &frame.rgba,
                                        frame.width,
                                        frame.height,
                                    )
                                } else {
                                    Vec::new()
                                };
                                Some((display_info, frame, window_rects, smart_snap_rects))
                            })
                        })
                        .collect();
                    jobs.into_iter()
                        .filter_map(|job| job.join().ok().flatten())
                        .collect()
                });

                if !bundles.is_empty() {
                    let resolved_primary = if bundles.iter().any(|b| b.0.display_id == target_id) {
                        target_id
                    } else {
                        bundles[0].0.display_id
                    };
                    return Ok::<_, String>((resolved_primary, bundles, available_displays));
                }
            }

            let (display_info, mut frame) =
                capture_display(chosen_display).map_err(|e| format!("截屏失败: {e}"))?;
            if hdr_tone_map {
                apply_hdr_soft_tone_map_rgba(&mut frame.rgba);
            }
            let frame_ref = &frame;
            let (window_rects, smart_snap_rects) = std::thread::scope(|scope| {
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
                let smart_snap_rects =
                    snap_job.and_then(|job| job.join().ok()).unwrap_or_default();
                (window_rects, smart_snap_rects)
            });
            let pid = display_info.display_id;
            let fallback_avail = if available_displays.is_empty() {
                vec![display_info.clone()]
            } else {
                available_displays
            };
            Ok::<_, String>((
                pid,
                vec![(display_info, frame, window_rects, smart_snap_rects)],
                fallback_avail,
            ))
        }),
    )
    .await
    .map_err(|_| "截屏超时，请重试（若系统显示驱动繁忙，请稍候再试）".to_string())?
    .map_err(|e| format!("截屏后台线程异常: {e}"))??;

    let captured_at = now_epoch_ms();
    let mut primary_tuple: Option<(
        DisplayTargetInfo,
        String,
        Vec<WindowSnapRect>,
        Vec<SmartSnapCandidate>,
    )> = None;
    let mut frozen_map: HashMap<u32, FrozenDisplaySnapshot> = HashMap::new();

    for (d_info, frame, w_rects, s_rects) in captured_bundles {
        let is_primary = d_info.display_id == primary_display_id;
        let prefix = if is_primary { "cap" } else { "cap_frz" };
        let (fid, entry) = state
            .frames
            .lock()
            .map_err(|_| "frame store lock poisoned".to_string())?
            .insert_and_get_entry(frame, prefix);
        let frame_arc = Arc::clone(&entry.frame);
        // Pre-warm fast PNG encoding immediately in parallel while overlay reveals & WebView paints.
        tauri::async_runtime::spawn_blocking(move || {
            let _ = entry.encoded_png();
        });
        if is_primary {
            primary_tuple = Some((d_info.clone(), fid.clone(), w_rects.clone(), s_rects.clone()));
        }
        frozen_map.insert(
            d_info.display_id,
            FrozenDisplaySnapshot {
                display: d_info,
                frame: frame_arc,
                frame_id: fid,
                window_rects: w_rects,
                smart_snap_rects: s_rects,
                captured_at,
            },
        );
    }

    if let Ok(mut slot) = frozen_display_snapshots_slot().lock() {
        *slot = frozen_map;
    }

    let (display_info, frame_id, window_rects, smart_snap_rects) =
        primary_tuple.ok_or_else(|| "未能获取主显示器截屏画面".to_string())?;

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
        created_at: captured_at,
        source_pin_id: None,
        available_displays,
    };

    let prev_cap_fid = state
        .active_capture
        .lock()
        .ok()
        .and_then(|mut active| active.replace(session.clone()).map(|prev| prev.frame_id));
    if let Some(old_fid) = prev_cap_fid {
        let still_frozen = frozen_display_snapshots_slot()
            .lock()
            .is_ok_and(|map| map.values().any(|s| s.frame_id == old_fid));
        if !still_frozen {
            let _ = state.release_frame_if_unreferenced(&old_fid);
        }
    }
    if let Ok(mut preserved) = state.active_capture_preserved.lock() {
        *preserved = false;
    }

    windows::show_overlay_for_display(&app, &display_info, &session)?;
    Ok(session)
}

/// Lists all displays simultaneously frozen during the current capture session.
#[tauri::command]
pub async fn list_frozen_capture_displays(
    state: State<'_, AppState>,
) -> Result<Vec<FrozenCaptureDisplayInfo>, String> {
    let active_display_id = state
        .active_capture
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|s| s.display_id));
    let map = frozen_display_snapshots_slot()
        .lock()
        .map_err(|_| "frozen display cache lock poisoned".to_string())?;
    let mut list: Vec<FrozenCaptureDisplayInfo> = map
        .values()
        .map(|snap| FrozenCaptureDisplayInfo {
            display_id: snap.display.display_id,
            name: snap.display.name.clone(),
            x: snap.display.x,
            y: snap.display.y,
            width_px: snap.display.width_px,
            height_px: snap.display.height_px,
            scale_factor: snap.display.scale_factor,
            is_default: snap.display.is_default,
            is_active: active_display_id == Some(snap.display.display_id),
            frame_id: snap.frame_id.clone(),
            captured_at: snap.captured_at,
        })
        .collect();
    list.sort_by(|a, b| {
        b.is_default
            .cmp(&a.is_default)
            .then_with(|| a.x.cmp(&b.x))
            .then_with(|| a.y.cmp(&b.y))
            .then_with(|| a.display_id.cmp(&b.display_id))
    });
    Ok(list)
}

/// Instantly switches the capture overlay to another monitor's pre-frozen snapshot so hover
/// menus and transient popups captured across every display remain intact.
#[tauri::command]
pub async fn switch_frozen_capture_display(
    app: AppHandle,
    state: State<'_, AppState>,
    display_id: String,
) -> Result<CaptureSessionData, String> {
    let trimmed = display_id.trim();
    let parsed_id = trimmed.parse::<u32>().ok().or_else(|| {
        frozen_display_snapshots_slot().lock().ok().and_then(|map| {
            map.values()
                .find(|s| s.display.name.eq_ignore_ascii_case(trimmed))
                .map(|s| s.display.display_id)
        })
    });
    let target_id = parsed_id.ok_or_else(|| format!("无效的显示器标识: {display_id}"))?;
    if let Some(session) = activate_frozen_display_snapshot(&app, &state, target_id)? {
        return Ok(session);
    }
    switch_capture_display(app, state, target_id).await
}

/// Switches the active capture overlay live to another monitor (`display_id`), preserving
/// the current capture mode. Uses pre-frozen simultaneous display snapshots when available.
#[tauri::command]
pub async fn switch_capture_display(
    app: AppHandle,
    state: State<'_, AppState>,
    display_id: u32,
) -> Result<CaptureSessionData, String> {
    if let Some(frozen_session) = activate_frozen_display_snapshot(&app, &state, display_id)? {
        return Ok(frozen_session);
    }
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
pub async fn cancel_capture(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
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
    clear_frozen_display_snapshots(&state);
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
    let _ = app.emit("capture-session-cleared", true);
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
                link_history_item_to_recent_annotation_project(
                    &app_bg,
                    &st.app_data_dir,
                    &saved_item.id,
                    &saved_item.file_path,
                    saved_item.width,
                    saved_item.height,
                );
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
///
/// Responsiveness invariant: once Pro gating passes for overlay-finishing actions (`copy`, `save`,
/// `pin`, `dock`, `ocr`, `ocr_silent`), immediately clear `active_capture` and call
/// `windows::hide_overlay_window(&app)` BEFORE slow beautify/shadow rendering, clipboard CF_DIB+PNG
/// encoding, disk I/O, pin window creation, or OCR inference so clicking any screenshot button
/// responds in < 16ms instead of freezing the screen.
async fn execute_capture_action(
    app: AppHandle,
    state: &AppState,
    mut frame: RgbaFrame,
    action: String,
    rect: Option<RectArea>,
    beautify: Option<BeautifyConfig>,
    target_path: Option<String>,
) -> Result<CaptureActionResponse, String> {
    let act = action.trim().to_ascii_lowercase();
    let active_session = state.active_capture.lock().ok().and_then(|g| g.clone());
    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();

    let source_pin_id = active_session
        .as_ref()
        .and_then(|s| s.source_pin_id.clone());

    // 1. Validate Pro gates BEFORE hiding overlay so non-Pro users never lose annotations.
    if act == "pin" && source_pin_id.is_none() {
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
    } else if act == "ocr" || act == "ocr_silent" {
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
            return Err(if act == "ocr_silent" {
                "离线极速识字为 Pro 专业版功能".to_string()
            } else {
                "0-MB 原生离线 OCR 为 Pro 专业版功能".to_string()
            });
        }
    }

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

    // 2. Instant <16ms overlay dismiss BEFORE heavy post-processing (beautify, shadow blur,
    //    clipboard encode, disk write, pin window build, or OCR inference).
    let dismiss_overlay_early = matches!(
        act.as_str(),
        "copy" | "save" | "pin" | "dock" | "ocr" | "ocr_silent"
    );
    if dismiss_overlay_early {
        let done_cap_fid = state
            .active_capture
            .lock()
            .ok()
            .and_then(|mut active| active.take().map(|s| s.frame_id));
        if let Some(old_fid) = done_cap_fid {
            let _ = state.release_frame_if_unreferenced(&old_fid);
        }
        clear_frozen_display_snapshots(&state);
        windows::hide_overlay_window(&app);
    }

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

    let is_window_capture_session = active_session.as_ref().is_some_and(|s| {
        s.mode == CaptureMode::WindowPick || s.session_id.starts_with("winpick_")
    });
    if !beautify_applied
        && settings.window_capture_shadow_padding
        && is_window_capture_session
        && act != "ocr"
        && act != "ocr_silent"
        && act != "qr"
    {
        let (next_frame, applied) = tauri::async_runtime::spawn_blocking(move || {
            match render_isolated_window_alpha_shadow(&frame, 12, 44, 18.0) {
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
            if let Err(err) = tauri::async_runtime::spawn_blocking(move || {
                copy_rgba_to_clipboard(&frame_clip).map_err(|e| format!("复制到剪贴板失败: {e}"))
            })
            .await
            .map_err(|e| format!("复制剪贴板线程异常: {e}"))
            .and_then(|r| r)
            {
                windows::show_action_result_toast(&app, state, "复制截图失败", &err, "warning");
                return Err(err);
            }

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
            record_recent_capture_correlation(
                active_session.as_ref().map(|s| s.session_id.as_str()),
                &qa_fid,
                "",
                frame.width,
                frame.height,
            );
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
            let saved_path = match tauri::async_runtime::spawn_blocking(move || {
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
            .map_err(|e| format!("保存截图线程异常: {e}"))
            .and_then(|r| r)
            {
                Ok(p) => p,
                Err(err) => {
                    windows::show_action_result_toast(&app, state, "保存截图失败", &err, "warning");
                    return Err(err);
                }
            };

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
            record_recent_capture_correlation(
                active_session.as_ref().map(|s| s.session_id.as_str()),
                &qa_fid,
                &saved_path,
                frame.width,
                frame.height,
            );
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
            if let Some(existing_pin_id) = source_pin_id {
                let meta = match crate::commands::pin::replace_existing_pin_frame(
                    &app,
                    state,
                    &existing_pin_id,
                    (*frame).clone(),
                ) {
                    Ok(m) => m,
                    Err(err) => {
                        windows::show_action_result_toast(&app, state, "更新贴图失败", &err, "warning");
                        return Err(err);
                    }
                };
                let updated_fid = meta.frame_id.clone();
                if settings.auto_copy_after_capture {
                    let frame_clip = Arc::clone(&frame);
                    let _ = tauri::async_runtime::spawn_blocking(move || {
                        let _ = copy_rgba_to_clipboard(&frame_clip);
                    })
                    .await;
                }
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
                    windows::show_action_result_toast(&app, state, "创建贴图失败", &err, "warning");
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
            let dock_state = match crate::commands::split::push_frame_into_split_dock(
                &app,
                state,
                (*frame).clone(),
                dock_title,
                None,
            ) {
                Ok(s) => s,
                Err(err) => {
                    windows::show_action_result_toast(&app, state, "加入分屏栏失败", &err, "warning");
                    return Err(err);
                }
            };
            let added_fid = dock_state
                .items
                .first()
                .map(|it| it.frame_id.clone())
                .unwrap_or_default();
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
            let (frame_id, entry) = state
                .frames
                .lock()
                .map_err(|_| "frame store lock poisoned".to_string())?
                .insert_and_get_entry((*frame).clone(), "ocr");
            tauri::async_runtime::spawn_blocking(move || {
                let _ = entry.encoded_png();
            });

            let ocr_done = Arc::new(AtomicBool::new(false));
            let ocr_done_hint = Arc::clone(&ocr_done);
            let app_hint = app.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_millis(320)).await;
                if !ocr_done_hint.load(Ordering::SeqCst) {
                    if let Some(st) = app_hint.try_state::<AppState>() {
                        windows::show_action_result_toast(
                            &app_hint,
                            &st,
                            "正在离线识字…",
                            "识别完成后将自动弹出文字结果窗口",
                            "info",
                        );
                    }
                }
            });

            let frame_ocr = Arc::clone(&frame);
            let fid_ocr = frame_id.clone();
            let app_ocr = app.clone();
            let ocr_res = tauri::async_runtime::spawn_blocking(move || {
                app_ocr
                    .state::<AppState>()
                    .recognize_frame_ocr(&frame_ocr, &fid_ocr, None)
            })
            .await
            .map_err(|e| format!("离线 OCR 线程异常: {e}"))
            .and_then(|r| r);
            ocr_done.store(true, Ordering::SeqCst);
            let ocr = match ocr_res {
                Ok(v) => v,
                Err(err) => {
                    windows::show_action_result_toast(&app, state, "离线识字失败", &err, "warning");
                    return Err(err);
                }
            };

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
            let ocr_done = Arc::new(AtomicBool::new(false));
            let ocr_done_hint = Arc::clone(&ocr_done);
            let app_hint = app.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_millis(320)).await;
                if !ocr_done_hint.load(Ordering::SeqCst) {
                    if let Some(st) = app_hint.try_state::<AppState>() {
                        windows::show_action_result_toast(
                            &app_hint,
                            &st,
                            "正在静默识字…",
                            "识别完成后将自动写入系统剪贴板",
                            "info",
                        );
                    }
                }
            });

            let frame_ocr = Arc::clone(&frame);
            let app_ocr = app.clone();
            let merge_lines = settings.ocr_silent_merge_lines;
            let ocr_res = tauri::async_runtime::spawn_blocking(move || {
                app_ocr
                    .state::<AppState>()
                    .recognize_frame_ocr(&frame_ocr, "ocr_silent", None)
            })
            .await
            .map_err(|e| format!("极速静默识字线程异常: {e}"))
            .and_then(|r| r);
            ocr_done.store(true, Ordering::SeqCst);
            let ocr = match ocr_res {
                Ok(v) => v,
                Err(err) => {
                    windows::show_action_result_toast(&app, state, "极速识字失败", &err, "warning");
                    return Err(err);
                }
            };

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
pub async fn dismiss_quick_access_item(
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
pub async fn close_quick_access_overlay(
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
    let _ = dismiss_quick_access_item(app, state, item_id).await;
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

/// Runs offline OCR on a base64-encoded PNG/image frame (e.g. captured from a Quick Access
/// `<video>` or `<img>` canvas frame), optionally opening the OCR result window.
#[tauri::command]
pub async fn recognize_base64_frame_offline(
    app: AppHandle,
    state: State<'_, AppState>,
    png_base64: String,
    source_label: Option<String>,
    open_window: Option<bool>,
) -> Result<OcrResultData, String> {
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

    let cleaned = png_base64
        .trim()
        .split_once(";base64,")
        .map_or_else(|| png_base64.trim(), |(_, payload)| payload.trim())
        .to_string();
    if cleaned.is_empty() {
        return Err("待识别画面数据为空".to_string());
    }

    let decoded_frame = tauri::async_runtime::spawn_blocking(move || {
        let bytes = BASE64_STANDARD
            .decode(cleaned.as_bytes())
            .map_err(|e| format!("解析画面 Base64 数据失败: {e}"))?;
        decode_image_bytes(&bytes).map_err(|e| format!("解码待识别画面失败: {e}"))
    })
    .await
    .map_err(|e| format!("解码画面线程异常: {e}"))??;

    let (fid, entry) = state
        .frames
        .lock()
        .map_err(|_| "frame store lock poisoned".to_string())?
        .insert_and_get_entry(decoded_frame, "qa_ocr");
    let frame_arc = Arc::clone(&entry.frame);
    tauri::async_runtime::spawn_blocking(move || {
        let _ = entry.encoded_png();
    });

    let app_ocr = app.clone();
    let fid_clone = fid.clone();
    let mut ocr = tauri::async_runtime::spawn_blocking(move || {
        app_ocr
            .state::<AppState>()
            .recognize_frame_ocr(&frame_arc, &fid_clone, None)
    })
    .await
    .map_err(|e| format!("OCR 识别线程异常: {e}"))??;

    if let Some(label) = source_label
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && ocr.engine_name.trim().is_empty())
    {
        ocr.engine_name = label.to_string();
    }
    if let Ok(mut active) = state.active_ocr.lock() {
        *active = Some(ocr.clone());
    }
    if open_window.unwrap_or(true) {
        windows::open_ocr_result_window(&app)?;
    }
    let _ = app.emit("ocr-result-updated", true);
    Ok(ocr)
}

/// Registers a Quick Access video/GIF file with the local media streaming protocol and returns
/// its `media_id` so Quick Access can play and frame-capture `<video>` without CORS tainting.
#[tauri::command]
pub async fn resolve_quick_access_media_id(
    state: State<'_, AppState>,
    item_id: String,
) -> Result<String, String> {
    let item = find_quick_access_item(&state, &item_id)?;
    let path_str = item.saved_path.trim();
    if path_str.is_empty() {
        return Err("当前媒体条目尚未生成本地文件".to_string());
    }
    let pb = PathBuf::from(path_str);
    if !pb.is_file() {
        return Err("媒体文件不存在或已被移除".to_string());
    }
    Ok(state.register_media_file(&pb))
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

    let saved_trimmed = item.saved_path.trim();
    let lower_saved = saved_trimmed.to_ascii_lowercase();
    let is_media_file = !saved_trimmed.is_empty()
        && Path::new(saved_trimmed).is_file()
        && (matches!(item.media_kind.as_str(), "video" | "gif")
            || lower_saved.ends_with(".mp4")
            || lower_saved.ends_with(".webm")
            || lower_saved.ends_with(".mov")
            || lower_saved.ends_with(".gif"));

    if is_media_file {
        let pb = PathBuf::from(saved_trimmed);
        let mime = if lower_saved.ends_with(".webm") {
            "video/webm"
        } else if lower_saved.ends_with(".mov") {
            "video/quicktime"
        } else if lower_saved.ends_with(".gif") {
            "image/gif"
        } else {
            "video/mp4"
        };
        let url = upload_media_file_for_share(&app, &pb, mime).await?;
        let byte_size = fs::metadata(&pb).map(|m| m.len()).unwrap_or(0);
        let file_name = pb
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "recording.mp4".to_string());
        let provider = state
            .settings
            .lock()
            .map(|s| s.image_upload.provider)
            .unwrap_or_default();
        if let Ok(mut list) = state.quick_access_items.lock() {
            if let Some(entry) = list.iter_mut().find(|it| it.id == item.id) {
                entry.action_label = "已上传云端并复制分享链接".to_string();
            }
            let _ = app.emit("quick-access-updated", &*list);
        }
        return Ok(ImageUploadResult {
            formatted_link: url.clone(),
            url,
            format: UploadLinkFormat::Url,
            copied_to_clipboard: true,
            provider,
            file_name,
            byte_size,
        });
    }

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
    dismiss_quick_access_item(app, state, item_id).await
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
    let _ = crate::commands::media::open_video_export_studio(app, path_str).await?;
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

// ============================================================================
// Item 6: Non-Destructive Re-Editable Vector Annotation Projects
// ============================================================================

const ANNOTATION_PROJECTS_DIR_NAME: &str = "annotation_projects";
const ANNOTATION_PROJECT_INDEX_FILE: &str = "_index.json";
const MAX_ANNOTATION_PROJECTS: usize = 400;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct AnnotationProjectIndex {
    aliases: HashMap<String, String>,
    order: VecDeque<String>,
}

#[derive(Debug, Clone)]
struct RecentCaptureCorrelation {
    session_id: String,
    qa_frame_id: String,
    saved_path: String,
    history_id: String,
    history_file_path: String,
    width: u32,
    height: u32,
    created_at: u64,
}

static ANNOTATION_INDEX_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
static RECENT_CAPTURE_CORRELATIONS: OnceLock<Mutex<VecDeque<RecentCaptureCorrelation>>> =
    OnceLock::new();
static PENDING_ANNOTATOR_LOOKUP_KEY: OnceLock<Mutex<Option<String>>> = OnceLock::new();

fn annotation_index_mutex() -> &'static Mutex<()> {
    ANNOTATION_INDEX_LOCK.get_or_init(|| Mutex::new(()))
}

fn recent_correlations_slot() -> &'static Mutex<VecDeque<RecentCaptureCorrelation>> {
    RECENT_CAPTURE_CORRELATIONS.get_or_init(|| Mutex::new(VecDeque::with_capacity(32)))
}

fn pending_annotator_key_slot() -> &'static Mutex<Option<String>> {
    PENDING_ANNOTATOR_LOOKUP_KEY.get_or_init(|| Mutex::new(None))
}

fn record_recent_capture_correlation(
    session_id: Option<&str>,
    qa_frame_id: &str,
    saved_path: &str,
    width: u32,
    height: u32,
) {
    let mut guard = recent_correlations_slot()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    while guard.len() >= 32 {
        let _ = guard.pop_front();
    }
    guard.push_back(RecentCaptureCorrelation {
        session_id: session_id.unwrap_or("").trim().to_string(),
        qa_frame_id: qa_frame_id.trim().to_string(),
        saved_path: saved_path.trim().to_string(),
        history_id: String::new(),
        history_file_path: String::new(),
        width,
        height,
        created_at: now_epoch_ms(),
    });
}

fn link_history_item_to_recent_annotation_project(
    app: &AppHandle,
    app_data_dir: &Path,
    history_id: &str,
    history_file_path: &str,
    width: u32,
    height: u32,
) {
    let now = now_epoch_ms();
    let mut candidate_keys: Vec<String> = Vec::new();
    {
        let mut guard = recent_correlations_slot()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(entry) = guard.iter_mut().rev().find(|c| {
            c.history_id.is_empty()
                && c.width == width
                && c.height == height
                && now.saturating_sub(c.created_at) <= 8_000
        }) {
            entry.history_id = history_id.to_string();
            entry.history_file_path = history_file_path.to_string();
            if !entry.session_id.is_empty() {
                candidate_keys.push(entry.session_id.clone());
            }
            if !entry.qa_frame_id.is_empty() {
                candidate_keys.push(entry.qa_frame_id.clone());
            }
            if !entry.saved_path.is_empty() {
                candidate_keys.push(entry.saved_path.clone());
            }
        }
    }

    if candidate_keys.is_empty() {
        return;
    }

    let _lock = annotation_index_mutex()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let dir = annotation_projects_dir(app_data_dir);
    let mut index = read_annotation_project_index(&dir);
    let mut matched_project_key: Option<String> = None;
    for raw_k in &candidate_keys {
        if let Some(norm) = normalize_annotation_lookup_token(raw_k) {
            if let Some(pk) = index.aliases.get(&norm) {
                if project_sidecar_exists(&dir, pk) {
                    matched_project_key = Some(pk.clone());
                    break;
                }
            }
        }
    }

    if let Some(pk) = matched_project_key {
        let mut changed = false;
        for alias in [history_id, history_file_path] {
            if let Some(norm) = normalize_annotation_lookup_token(alias) {
                if index.aliases.insert(norm, pk.clone()).is_none() {
                    changed = true;
                }
            }
        }
        if changed {
            write_annotation_project_index(&dir, &index);
            let _ = app.emit("annotation-projects-updated", &pk);
        }
    }
}

fn annotation_projects_dir(app_data_dir: &Path) -> PathBuf {
    let dir = app_data_dir.join(ANNOTATION_PROJECTS_DIR_NAME);
    let _ = fs::create_dir_all(&dir);
    dir
}

/// Strictly sanitizes or SHA-256 hashes a project identifier into a safe ASCII filename stem
/// (`[A-Za-z0-9_-]{4,64}`), rejecting any path traversal or OS separator characters.
pub fn sanitize_annotation_project_key(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        let digest = Sha256::digest(uuid::Uuid::new_v4().as_bytes());
        return format!("prj_{}", hex_encode_lower(&digest[..16]));
    }
    let is_clean_id = trimmed.len() >= 4
        && trimmed.len() <= 64
        && !trimmed.contains('/')
        && !trimmed.contains('\\')
        && !trimmed.contains(':')
        && !trimmed.contains('.')
        && trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if is_clean_id {
        return trimmed.to_string();
    }
    let normalized = normalize_path_for_hash(trimmed);
    let digest = Sha256::digest(normalized.as_bytes());
    format!("prj_{}", hex_encode_lower(&digest[..20]))
}

fn hex_encode_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn normalize_path_for_hash(raw: &str) -> String {
    let decoded = normalize_local_image_path(raw);
    let unified = decoded.trim().replace('\\', "/");
    if cfg!(target_os = "windows") {
        unified.to_lowercase()
    } else {
        unified
    }
}

fn normalize_annotation_lookup_token(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(sanitize_annotation_project_key(trimmed))
}

fn project_json_path(dir: &Path, safe_key: &str) -> PathBuf {
    dir.join(format!("{safe_key}.pinshot.json"))
}

fn project_base_png_path(dir: &Path, safe_key: &str) -> PathBuf {
    dir.join(format!("{safe_key}.base.png"))
}

fn project_sidecar_exists(dir: &Path, safe_key: &str) -> bool {
    project_json_path(dir, safe_key).is_file() && project_base_png_path(dir, safe_key).is_file()
}

fn read_annotation_project_index(dir: &Path) -> AnnotationProjectIndex {
    let p = dir.join(ANNOTATION_PROJECT_INDEX_FILE);
    fs::read_to_string(&p)
        .ok()
        .and_then(|s| serde_json::from_str::<AnnotationProjectIndex>(&s).ok())
        .unwrap_or_default()
}

fn write_annotation_project_index(dir: &Path, index: &AnnotationProjectIndex) {
    let p = dir.join(ANNOTATION_PROJECT_INDEX_FILE);
    if let Ok(bytes) = serde_json::to_vec_pretty(index) {
        let tmp = dir.join("_index.json.tmp");
        if fs::write(&tmp, &bytes).is_ok() {
            let _ = fs::rename(&tmp, &p).or_else(|_| {
                let _ = fs::remove_file(&p);
                fs::rename(&tmp, &p)
            });
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredAnnotationProjectFile {
    version: u32,
    project_key: String,
    base_png_file: String,
    canvas_width: u32,
    canvas_height: u32,
    annotations: serde_json::Value,
    annotation_count: usize,
    #[serde(default)]
    beautify: Option<serde_json::Value>,
    #[serde(default)]
    show_beautify_panel: bool,
    #[serde(default)]
    mockup: Option<serde_json::Value>,
    #[serde(default)]
    saved_path: String,
    #[serde(default)]
    history_id: String,
    updated_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveAnnotationProjectRequest {
    #[serde(default)]
    pub project_key: Option<String>,
    #[serde(default)]
    pub history_id: Option<String>,
    #[serde(default)]
    pub saved_path: Option<String>,
    #[serde(default)]
    pub quick_access_frame_id: Option<String>,
    #[serde(default)]
    pub source_session_id: Option<String>,
    #[serde(default)]
    pub base_frame_id: Option<String>,
    #[serde(default)]
    pub base_crop_rect: Option<RectArea>,
    #[serde(default)]
    pub base_png_base64: Option<String>,
    pub canvas_width: u32,
    pub canvas_height: u32,
    pub annotations: serde_json::Value,
    #[serde(default)]
    pub beautify: Option<serde_json::Value>,
    #[serde(default)]
    pub show_beautify_panel: Option<bool>,
    #[serde(default)]
    pub mockup: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnnotationProjectSummary {
    pub project_key: String,
    pub annotation_count: usize,
    pub canvas_width: u32,
    pub canvas_height: u32,
    pub updated_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadedAnnotationProjectSidecar {
    pub project_key: String,
    pub base_frame_id: String,
    pub canvas_width: u32,
    pub canvas_height: u32,
    pub annotations: serde_json::Value,
    pub annotation_count: usize,
    pub beautify: Option<serde_json::Value>,
    pub show_beautify_panel: bool,
    pub mockup: Option<serde_json::Value>,
    pub saved_path: String,
    pub history_id: String,
    pub updated_at: u64,
}

fn resolve_project_key_from_lookup(dir: &Path, lookup_key: &str) -> Option<String> {
    let norm = normalize_annotation_lookup_token(lookup_key)?;
    if project_sidecar_exists(dir, &norm) {
        return Some(norm);
    }
    let index = read_annotation_project_index(dir);
    let mapped = index.aliases.get(&norm)?.clone();
    let safe_mapped = sanitize_annotation_project_key(&mapped);
    project_sidecar_exists(dir, &safe_mapped).then_some(safe_mapped)
}

/// Persists a non-destructive vector annotation project sidecar (`<key>.pinshot.json` + clean `<key>.base.png`)
/// under `<app_data_dir>/annotation_projects/`, indexing by history ID, saved file path, and Quick Access frame ID.
#[tauri::command]
pub async fn save_annotation_project_sidecar(
    app: AppHandle,
    state: State<'_, AppState>,
    request: SaveAnnotationProjectRequest,
) -> Result<AnnotationProjectSummary, String> {
    let annotation_count = request.annotations.as_array().map_or(0, Vec::len);
    let primary_seed = request
        .project_key
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            request
                .history_id
                .as_deref()
                .filter(|s| !s.trim().is_empty())
        })
        .or_else(|| {
            request
                .saved_path
                .as_deref()
                .filter(|s| !s.trim().is_empty())
        })
        .or_else(|| {
            request
                .quick_access_frame_id
                .as_deref()
                .filter(|s| !s.trim().is_empty())
        })
        .or_else(|| {
            request
                .source_session_id
                .as_deref()
                .filter(|s| !s.trim().is_empty())
        })
        .unwrap_or("");
    let safe_key = sanitize_annotation_project_key(primary_seed);

    let preloaded_base: Option<Arc<RgbaFrame>> = request
        .base_frame_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|fid| state.load_frame_or_history(fid));

    let app_data_dir = state.app_data_dir.clone();
    let summary = tauri::async_runtime::spawn_blocking(
        move || -> Result<AnnotationProjectSummary, String> {
            let dir = annotation_projects_dir(&app_data_dir);
            let base_png_file = format!("{safe_key}.base.png");
            let base_png_target = dir.join(&base_png_file);

            let (eff_w, eff_h) = if let Some(raw_b64) = request
                .base_png_base64
                .as_ref()
                .filter(|s| !s.trim().is_empty())
            {
                let payload_str = raw_b64
                    .split_once(',')
                    .map(|(_, rhs)| rhs)
                    .unwrap_or(raw_b64.as_str());
                let decoded_bytes = BASE64_STANDARD
                    .decode(payload_str.trim())
                    .map_err(|e| format!("解析底图数据失败: {e}"))?;
                let frame = decode_image_bytes(&decoded_bytes)
                    .map_err(|e| format!("校验干净底图失败: {e}"))?;
                let png =
                    encode_rgba_png_fast(&frame).map_err(|e| format!("编码干净底图失败: {e}"))?;
                fs::write(&base_png_target, &png)
                    .map_err(|e| format!("写入非破坏底图失败: {e}"))?;
                (frame.width, frame.height)
            } else if let Some(src_frame) = preloaded_base {
                let final_frame = if let Some(crop_r) = request.base_crop_rect {
                    let clamped = clamp_rect_to_bounds(crop_r, src_frame.width, src_frame.height)
                        .ok_or_else(|| "底图裁剪区域超出边界".to_string())?;
                    crop_rgba(&src_frame, clamped).map_err(|e| format!("裁剪干净底图失败: {e}"))?
                } else {
                    (*src_frame).clone()
                };
                let png = encode_rgba_png_fast(&final_frame)
                    .map_err(|e| format!("编码干净底图失败: {e}"))?;
                fs::write(&base_png_target, &png)
                    .map_err(|e| format!("写入非破坏底图失败: {e}"))?;
                (final_frame.width, final_frame.height)
            } else if base_png_target.is_file() {
                (request.canvas_width.max(1), request.canvas_height.max(1))
            } else {
                return Err("缺少可保存的干净原始底图数据".to_string());
            };

            let mut resolved_hist_id = request.history_id.clone().unwrap_or_default();
            let mut resolved_hist_path = String::new();
            let qa_fid = request.quick_access_frame_id.clone().unwrap_or_default();
            let saved_path = request.saved_path.clone().unwrap_or_default();
            let sess_id = request.source_session_id.clone().unwrap_or_default();

            {
                let guard = recent_correlations_slot()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                if let Some(hit) = guard.iter().rev().find(|c| {
                    (!qa_fid.trim().is_empty() && c.qa_frame_id == qa_fid.trim())
                        || (!saved_path.trim().is_empty() && c.saved_path == saved_path.trim())
                        || (!sess_id.trim().is_empty() && c.session_id == sess_id.trim())
                }) {
                    if resolved_hist_id.trim().is_empty() && !hit.history_id.is_empty() {
                        resolved_hist_id = hit.history_id.clone();
                    }
                    if !hit.history_file_path.is_empty() {
                        resolved_hist_path = hit.history_file_path.clone();
                    }
                }
            }

            let updated_at = now_epoch_ms();
            let stored = StoredAnnotationProjectFile {
                version: 1,
                project_key: safe_key.clone(),
                base_png_file,
                canvas_width: eff_w,
                canvas_height: eff_h,
                annotations: request.annotations,
                annotation_count,
                beautify: request.beautify,
                show_beautify_panel: request.show_beautify_panel.unwrap_or(false),
                mockup: request.mockup,
                saved_path: saved_path.clone(),
                history_id: resolved_hist_id.clone(),
                updated_at,
            };
            let json_bytes = serde_json::to_vec_pretty(&stored)
                .map_err(|e| format!("序列化图层工程失败: {e}"))?;
            fs::write(project_json_path(&dir, &safe_key), &json_bytes)
                .map_err(|e| format!("保存图层工程文件失败: {e}"))?;

            let _lock = annotation_index_mutex()
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let mut index = read_annotation_project_index(&dir);
            index.aliases.insert(safe_key.clone(), safe_key.clone());
            for raw_a in [
                request.project_key.as_deref(),
                Some(resolved_hist_id.as_str()),
                Some(resolved_hist_path.as_str()),
                Some(saved_path.as_str()),
                Some(qa_fid.as_str()),
                Some(sess_id.as_str()),
            ]
            .into_iter()
            .flatten()
            {
                if let Some(norm_a) = normalize_annotation_lookup_token(raw_a) {
                    index.aliases.insert(norm_a, safe_key.clone());
                }
            }
            index.order.retain(|k| k != &safe_key);
            index.order.push_back(safe_key.clone());
            while index.order.len() > MAX_ANNOTATION_PROJECTS {
                if let Some(evicted) = index.order.pop_front() {
                    let _ = fs::remove_file(project_json_path(&dir, &evicted));
                    let _ = fs::remove_file(project_base_png_path(&dir, &evicted));
                    index.aliases.retain(|_, v| v != &evicted);
                }
            }
            write_annotation_project_index(&dir, &index);

            Ok(AnnotationProjectSummary {
                project_key: safe_key,
                annotation_count,
                canvas_width: eff_w,
                canvas_height: eff_h,
                updated_at,
            })
        },
    )
    .await
    .map_err(|e| format!("保存非破坏图层工程线程异常: {e}"))??;

    let _ = app.emit("annotation-projects-updated", &summary.project_key);
    Ok(summary)
}

fn load_project_sidecar_into_store_sync(
    app_data_dir: &Path,
    frames_store: &Arc<Mutex<crate::state::PixelFrameStore>>,
    lookup_key: &str,
) -> Result<Option<LoadedAnnotationProjectSidecar>, String> {
    let dir = annotation_projects_dir(app_data_dir);
    let Some(safe_key) = resolve_project_key_from_lookup(&dir, lookup_key) else {
        return Ok(None);
    };
    let json_raw = fs::read_to_string(project_json_path(&dir, &safe_key))
        .map_err(|e| format!("读取图层工程元数据失败: {e}"))?;
    let stored: StoredAnnotationProjectFile =
        serde_json::from_str(&json_raw).map_err(|e| format!("解析图层工程 JSON 失败: {e}"))?;
    let _ = &stored.base_png_file;

    let base_path = project_base_png_path(&dir, &safe_key);
    let base_frame =
        decode_image_file(&base_path).map_err(|e| format!("解码图层工程干净底图失败: {e}"))?;
    let (cw, ch) = (base_frame.width, base_frame.height);
    let (base_frame_id, entry) = frames_store
        .lock()
        .map_err(|_| "frame store lock poisoned".to_string())?
        .insert_and_get_entry(base_frame, "proj_base");
    let _ = entry.encoded_png();

    Ok(Some(LoadedAnnotationProjectSidecar {
        project_key: safe_key,
        base_frame_id,
        canvas_width: cw,
        canvas_height: ch,
        annotations: stored.annotations,
        annotation_count: stored.annotation_count,
        beautify: stored.beautify,
        show_beautify_panel: stored.show_beautify_panel,
        mockup: stored.mockup,
        saved_path: stored.saved_path,
        history_id: stored.history_id,
        updated_at: stored.updated_at,
    }))
}

#[tauri::command]
pub async fn load_annotation_project_sidecar(
    state: State<'_, AppState>,
    lookup_key: String,
) -> Result<Option<LoadedAnnotationProjectSidecar>, String> {
    let app_data_dir = state.app_data_dir.clone();
    let frames_store = Arc::clone(&state.frames);
    tauri::async_runtime::spawn_blocking(move || {
        load_project_sidecar_into_store_sync(&app_data_dir, &frames_store, &lookup_key)
    })
    .await
    .map_err(|e| format!("加载图层工程线程异常: {e}"))?
}

#[tauri::command]
pub async fn has_annotation_project_sidecar(
    state: State<'_, AppState>,
    lookup_key: String,
) -> Result<bool, String> {
    let app_data_dir = state.app_data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let dir = annotation_projects_dir(&app_data_dir);
        resolve_project_key_from_lookup(&dir, &lookup_key).is_some()
    })
    .await
    .map_err(|e| format!("检查图层工程状态线程异常: {e}"))
}

#[tauri::command]
pub async fn list_annotation_project_keys(
    state: State<'_, AppState>,
    lookup_keys: Vec<String>,
) -> Result<Vec<String>, String> {
    let app_data_dir = state.app_data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let dir = annotation_projects_dir(&app_data_dir);
        let index = read_annotation_project_index(&dir);
        let mut matched = Vec::new();
        for raw in lookup_keys.into_iter().take(500) {
            let Some(norm) = normalize_annotation_lookup_token(&raw) else {
                continue;
            };
            let hit = if project_sidecar_exists(&dir, &norm) {
                true
            } else if let Some(pk) = index.aliases.get(&norm) {
                let safe_pk = sanitize_annotation_project_key(pk);
                project_sidecar_exists(&dir, &safe_pk)
            } else {
                false
            };
            if hit {
                matched.push(raw);
            }
        }
        matched
    })
    .await
    .map_err(|e| format!("批量查询图层工程状态线程异常: {e}"))
}

#[tauri::command]
pub async fn open_annotation_project_in_annotator(
    app: AppHandle,
    state: State<'_, AppState>,
    lookup_key: String,
) -> Result<LoadedAnnotationProjectSidecar, String> {
    let mut candidate_keys = vec![lookup_key.clone()];
    if let Ok(qa_list) = state.quick_access_items.lock() {
        if let Some(qa) = qa_list
            .iter()
            .find(|it| it.id == lookup_key.trim() || it.frame_id == lookup_key.trim())
        {
            if !qa.frame_id.is_empty() {
                candidate_keys.push(qa.frame_id.clone());
            }
            if !qa.history_id.is_empty() {
                candidate_keys.push(qa.history_id.clone());
            }
            if !qa.saved_path.is_empty() {
                candidate_keys.push(qa.saved_path.clone());
            }
        }
    }
    if let Ok(hist_list) = state.history.lock() {
        if let Some(h) = hist_list
            .iter()
            .find(|it| it.id == lookup_key.trim() || it.frame_id == lookup_key.trim())
        {
            if !h.id.is_empty() {
                candidate_keys.push(h.id.clone());
            }
            if !h.file_path.is_empty() {
                candidate_keys.push(h.file_path.clone());
            }
        }
    }

    let app_data_dir = state.app_data_dir.clone();
    let frames_store = Arc::clone(&state.frames);
    let loaded = tauri::async_runtime::spawn_blocking(move || {
        for cand in &candidate_keys {
            if let Some(found) =
                load_project_sidecar_into_store_sync(&app_data_dir, &frames_store, cand)?
            {
                return Ok(found);
            }
        }
        Err("未找到该截图对应的可编辑矢量图层工程".to_string())
    })
    .await
    .map_err(|e| format!("打开图层工程线程异常: {e}"))??;

    if let Ok(mut pending) = pending_annotator_key_slot().lock() {
        *pending = Some(loaded.project_key.clone());
    }

    windows::hide_quick_access_window(&app);
    windows::hide_overlay_window(&app);
    windows::open_annotator_window(&app)?;
    let _ = app.emit_to(
        windows::WINDOW_ANNOTATOR,
        "annotation-project-opened",
        &loaded,
    );
    Ok(loaded)
}

#[tauri::command]
pub async fn take_pending_annotator_project(
    state: State<'_, AppState>,
) -> Result<Option<LoadedAnnotationProjectSidecar>, String> {
    let key_opt = pending_annotator_key_slot()
        .lock()
        .ok()
        .and_then(|mut g| g.take());
    let Some(key) = key_opt else {
        return Ok(None);
    };
    let app_data_dir = state.app_data_dir.clone();
    let frames_store = Arc::clone(&state.frames);
    tauri::async_runtime::spawn_blocking(move || {
        load_project_sidecar_into_store_sync(&app_data_dir, &frames_store, &key)
    })
    .await
    .map_err(|e| format!("读取待恢复图层工程线程异常: {e}"))?
}

// ============================================================================
// Item 7: All-in-One Floating Capture Dock, Timed Capture & Repeat Region
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimedCaptureRequest {
    pub delay_secs: u32,
    #[serde(default)]
    pub region: Option<RectArea>,
    #[serde(default)]
    pub display_id: Option<u32>,
    #[serde(default)]
    pub mode: Option<CaptureMode>,
    #[serde(default)]
    pub auto_copy: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimedCaptureResult {
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session: Option<CaptureSessionData>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action_response: Option<CaptureActionResponse>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub restored_region: Option<RectArea>,
}

#[tauri::command]
pub fn set_active_capture_mode(
    state: State<'_, AppState>,
    mode: CaptureMode,
) -> Result<Option<CaptureSessionData>, String> {
    let mut guard = state
        .active_capture
        .lock()
        .map_err(|_| "active_capture lock poisoned".to_string())?;
    if let Some(ref mut sess) = *guard {
        sess.mode = mode;
    }
    Ok(guard.clone())
}

#[tauri::command]
pub async fn start_timed_capture(
    app: AppHandle,
    state: State<'_, AppState>,
    request: TimedCaptureRequest,
) -> Result<TimedCaptureResult, String> {
    let my_gen = DELAYED_CAPTURE_GEN
        .fetch_add(1, Ordering::SeqCst)
        .wrapping_add(1);
    let secs = match request.delay_secs {
        3 | 5 | 10 => request.delay_secs,
        other => other.clamp(1, 30),
    };

    let fallback_display = state
        .active_capture
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|s| s.display_id));
    let target_display = request.display_id.or(fallback_display);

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
    let _ = app.emit("capture-session-cleared", true);
    windows::hide_main_window(&app);
    windows::hide_overlay_window(&app);
    windows::hide_clipboard_popup_window(&app);

    for remaining in (1..=secs).rev() {
        if DELAYED_CAPTURE_GEN.load(Ordering::SeqCst) != my_gen {
            return Err("延时捕捉已取消或被新任务替换".to_string());
        }
        let payload = CornerToastPayload {
            title: format!("延时捕捉倒计时 · {remaining} 秒"),
            subtitle: "现在可展开悬停菜单、下拉列表或右键弹窗".to_string(),
            kind: "info".to_string(),
        };
        let _ = windows::show_corner_toast(&app, Arc::clone(&state.toast_generation), &payload);
        tokio::time::sleep(Duration::from_secs(1)).await;
    }

    if DELAYED_CAPTURE_GEN.load(Ordering::SeqCst) != my_gen {
        return Err("延时捕捉已取消或被新任务替换".to_string());
    }

    if let Some(toast_win) = app.get_webview_window(windows::WINDOW_TOAST) {
        windows::disable_dwm_transitions(&toast_win);
        let toast_vis = toast_win.is_visible().unwrap_or(false);
        let _ = toast_win.hide();
        windows::wait_for_compositor_after_hide(toast_vis).await;
    }

    if let Some(reg) = request.region.filter(|r| r.width >= 8 && r.height >= 8) {
        if request.auto_copy.unwrap_or(false) {
            if let Ok(mut guard) = state.settings.lock() {
                guard.last_capture_region = Some(LastCaptureRegion {
                    display_id: target_display.unwrap_or(0),
                    region: reg,
                });
            }
            let resp = repeat_last_capture(app, state, Some(true)).await?;
            return Ok(TimedCaptureResult {
                kind: "direct_region".to_string(),
                session: None,
                action_response: Some(resp),
                restored_region: Some(reg),
            });
        }
    }

    let sess = start_capture(app.clone(), state, request.mode, target_display).await?;
    if let Some(reg) = request.region.filter(|r| r.width >= 8 && r.height >= 8) {
        let _ = app.emit_to(windows::WINDOW_OVERLAY, "capture-restore-selection", &reg);
    }
    Ok(TimedCaptureResult {
        kind: "overlay".to_string(),
        session: Some(sess),
        action_response: None,
        restored_region: request.region,
    })
}

#[tauri::command]
pub fn get_previous_capture_region(
    state: State<'_, AppState>,
) -> Result<Option<LastCaptureRegion>, String> {
    state
        .settings
        .lock()
        .map(|s| s.last_capture_region)
        .map_err(|_| "settings lock poisoned".to_string())
}

#[tauri::command]
pub async fn capture_previous_region(
    app: AppHandle,
    state: State<'_, AppState>,
    auto_copy: Option<bool>,
) -> Result<CaptureActionResponse, String> {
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
    let _ = app.emit("capture-session-cleared", true);
    windows::hide_overlay_window(&app);
    repeat_last_capture(app, state, auto_copy).await
}

// ============================================================================
// Item 8: Automatic Wheel-Driven Scrolling & Horizontal Wide-Table Stitching
// ============================================================================

/// Transposes an RGBA8888 frame 90° counter-clockwise: `(x, y) -> (y, width - 1 - x)`.
pub fn transpose_rgba_90_ccw(frame: &RgbaFrame) -> Result<RgbaFrame, String> {
    let w = frame.width as usize;
    let h = frame.height as usize;
    let expected = w.saturating_mul(h).saturating_mul(4);
    if w == 0 || h == 0 || frame.rgba.len() < expected {
        return Err("无效的 RGBA 帧尺寸，无法执行 90° 逆时针转置".to_string());
    }
    let out_w = h;
    let out_h = w;
    let mut out = vec![0u8; expected];
    for y in 0..h {
        let src_row = y * w * 4;
        for x in 0..w {
            let src_idx = src_row + x * 4;
            let dst_x = y;
            let dst_y = w - 1 - x;
            let dst_idx = (dst_y * out_w + dst_x) * 4;
            out[dst_idx..dst_idx + 4].copy_from_slice(&frame.rgba[src_idx..src_idx + 4]);
        }
    }
    RgbaFrame::new(out_w as u32, out_h as u32, out).map_err(|e| e.to_string())
}

/// Transposes an RGBA8888 frame 90° clockwise: `(x, y) -> (height - 1 - y, x)`.
pub fn transpose_rgba_90_cw(frame: &RgbaFrame) -> Result<RgbaFrame, String> {
    let w = frame.width as usize;
    let h = frame.height as usize;
    let expected = w.saturating_mul(h).saturating_mul(4);
    if w == 0 || h == 0 || frame.rgba.len() < expected {
        return Err("无效的 RGBA 帧尺寸，无法执行 90° 顺时针转置".to_string());
    }
    let out_w = h;
    let out_h = w;
    let mut out = vec![0u8; expected];
    for y in 0..h {
        let src_row = y * w * 4;
        let dst_x = h - 1 - y;
        for x in 0..w {
            let src_idx = src_row + x * 4;
            let dst_y = x;
            let dst_idx = (dst_y * out_w + dst_x) * 4;
            out[dst_idx..dst_idx + 4].copy_from_slice(&frame.rgba[src_idx..src_idx + 4]);
        }
    }
    RgbaFrame::new(out_w as u32, out_h as u32, out).map_err(|e| e.to_string())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScrollSpeedPreset {
    Slow,
    Normal,
    Fast,
}

impl ScrollSpeedPreset {
    pub fn from_label(raw: Option<&str>) -> Self {
        match raw.unwrap_or("normal").trim().to_ascii_lowercase().as_str() {
            "slow" | "慢" => Self::Slow,
            "fast" | "快" => Self::Fast,
            _ => Self::Normal,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Slow => "slow",
            Self::Normal => "normal",
            Self::Fast => "fast",
        }
    }

    pub fn wheel_notches_and_interval_ms(self) -> (i32, u64) {
        match self {
            Self::Slow => (2, 290),
            Self::Normal => (4, 210),
            Self::Fast => (7, 155),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScrollDriverStatus {
    pub active: bool,
    pub speed_preset: String,
    pub direction: String,
    pub auto_completed: bool,
    pub status_message: String,
}

struct ExternalAutoScrollWheelDriver {
    stop_flag: Arc<AtomicBool>,
    speed_preset: ScrollSpeedPreset,
    handle: Option<JoinHandle<()>>,
}

impl ExternalAutoScrollWheelDriver {
    fn stop_and_join(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HorizontalTransposePolarity {
    RightwardLtr,
    LeftwardRtl,
}

pub(crate) struct PanoramicHorizontalScrollSession {
    stop_flag: Arc<AtomicBool>,
    auto_scroll_flag: Arc<AtomicBool>,
    speed_code: Arc<std::sync::atomic::AtomicU8>,
    progress: Arc<Mutex<ScrollStitchProgress>>,
    captured_ccw_frames: Arc<Mutex<Vec<(RgbaFrame, u32)>>>,
    polarity: Arc<Mutex<HorizontalTransposePolarity>>,
    frames_store: Arc<Mutex<crate::state::PixelFrameStore>>,
    target_center: (i32, i32),
    scale_factor: f64,
    display_id: Option<u32>,
    display_origin_x: i32,
    display_origin_y: i32,
    max_span_px: u32,
    handle: Option<JoinHandle<()>>,
}

pub fn compose_horizontal_ccw_frames(
    ccw_frames: &[(RgbaFrame, u32)],
    polarity: HorizontalTransposePolarity,
    sticky_a_px: u32,
    sticky_b_px: u32,
    max_span_px: u32,
) -> Result<RgbaFrame, String> {
    if ccw_frames.is_empty() {
        return Err("没有可拼接的横向宽表帧".to_string());
    }
    let tw = ccw_frames[0].0.width;
    let th = ccw_frames[0].0.height;

    let ordered_refs: Vec<(&[u8], u32)> = match polarity {
        HorizontalTransposePolarity::LeftwardRtl => ccw_frames
            .iter()
            .enumerate()
            .map(|(idx, (f, step))| (f.rgba.as_slice(), if idx == 0 { 0 } else { *step }))
            .collect(),
        HorizontalTransposePolarity::RightwardLtr => {
            let mut refs = Vec::with_capacity(ccw_frames.len());
            let n = ccw_frames.len();
            for rev_i in 0..n {
                let src_idx = n - 1 - rev_i;
                let delta = if rev_i == 0 {
                    0
                } else {
                    ccw_frames[src_idx + 1].1
                };
                refs.push((ccw_frames[src_idx].0.rgba.as_slice(), delta));
            }
            refs
        }
    };

    let (stitched_ccw_rgba, out_tw, out_th) = compose_scroll_rgba(
        &ordered_refs,
        tw,
        th,
        sticky_a_px,
        sticky_b_px,
        max_span_px,
    )?;
    let stitched_ccw =
        RgbaFrame::new(out_tw, out_th, stitched_ccw_rgba).map_err(|e| e.to_string())?;
    transpose_rgba_90_cw(&stitched_ccw)
}

impl PanoramicHorizontalScrollSession {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn start(
        app: AppHandle,
        display_id: Option<u32>,
        display_origin_x: i32,
        display_origin_y: i32,
        scale_factor: f64,
        region: RectArea,
        max_span_px: u32,
        enable_auto_scroll: bool,
        speed: ScrollSpeedPreset,
        frames_store: Arc<Mutex<crate::state::PixelFrameStore>>,
    ) -> Result<Self, String> {
        if region.width < 48 || region.height < 32 {
            return Err("横向宽表选区过小（至少 48×32 像素）".to_string());
        }
        let target_bounds =
            compute_global_region_bounds(display_origin_x, display_origin_y, region);
        let target_center =
            compute_global_region_center(display_origin_x, display_origin_y, region);
        let first_raw = capture_display_region(display_id, region)
            .map_err(|e| format!("初始化横向宽表首帧失败: {e}"))?;
        let first_ccw = transpose_rgba_90_ccw(&first_raw)?;
        let cap_span = if max_span_px == 0 {
            DEFAULT_MAX_SCROLL_HEIGHT_PX
        } else {
            max_span_px
        };

        if enable_auto_scroll {
            let _ = move_cursor_physical(target_center.0, target_center.1, scale_factor);
        }

        let initial_preview_id = frames_store
            .lock()
            .map(|mut store| store.insert(first_raw.clone(), "scroll_prev"))
            .unwrap_or_default();

        let init_progress = ScrollStitchProgress {
            session_id: format!("hscroll_{}", uuid::Uuid::new_v4().simple()),
            status: ScrollStitchStatus::Capturing,
            region,
            frame_count: 1,
            merged_frames: 1,
            output_width: first_raw.width,
            output_height: first_raw.height,
            max_height_px: cap_span,
            preview_frame_id: initial_preview_id.clone(),
            result_frame_id: String::new(),
            status_message:
                "横向宽表拼接中：请横向滚动表格（支持 Shift+滚轮 / 触控板横向滑动 / 自动驱动）"
                    .to_string(),
            sticky_header_px: 0,
            sticky_footer_px: 0,
            auto_scroll_active: enable_auto_scroll,
        };
        reset_rolling_scroll_seam_session(
            &init_progress.session_id,
            "horizontal",
            first_raw.clone(),
        );

        let stop_flag = Arc::new(AtomicBool::new(false));
        let auto_scroll_flag = Arc::new(AtomicBool::new(enable_auto_scroll));
        let speed_u8 = match speed {
            ScrollSpeedPreset::Slow => 0,
            ScrollSpeedPreset::Normal => 1,
            ScrollSpeedPreset::Fast => 2,
        };
        let speed_code = Arc::new(std::sync::atomic::AtomicU8::new(speed_u8));
        let progress = Arc::new(Mutex::new(init_progress));
        let captured_ccw_frames = Arc::new(Mutex::new(vec![(first_ccw.clone(), 0u32)]));
        let polarity = Arc::new(Mutex::new(HorizontalTransposePolarity::RightwardLtr));

        let stop_c = Arc::clone(&stop_flag);
        let auto_c = Arc::clone(&auto_scroll_flag);
        let speed_c = Arc::clone(&speed_code);
        let prog_c = Arc::clone(&progress);
        let frames_c = Arc::clone(&captured_ccw_frames);
        let pol_c = Arc::clone(&polarity);
        let store_c = Arc::clone(&frames_store);

        let handle = thread::spawn(move || {
            let mut prev_ccw = first_ccw;
            let mut accumulated_w = first_raw.width;
            let mut max_sticky_a: u32 = 0;
            let mut max_sticky_b: u32 = 0;
            let mut consecutive_static: u32 = 0;
            let mut polarity_locked = false;
            let mut last_preview_id = initial_preview_id;
            let mut buffered_bytes: usize = prev_ccw.rgba.len();

            while !stop_c.load(Ordering::SeqCst) {
                let preset = match speed_c.load(Ordering::SeqCst) {
                    0 => ScrollSpeedPreset::Slow,
                    2 => ScrollSpeedPreset::Fast,
                    _ => ScrollSpeedPreset::Normal,
                };
                let (notches, sleep_ms) = preset.wheel_notches_and_interval_ms();

                if auto_c.load(Ordering::SeqCst) {
                    let cursor_outside = get_cursor_position_physical()
                        .is_some_and(|xy| !is_cursor_inside_global_rect(xy, target_bounds));
                    if cursor_outside {
                        auto_c.store(false, Ordering::SeqCst);
                        if let Ok(mut p) = prog_c.lock() {
                            p.auto_scroll_active = false;
                            p.status_message =
                                "鼠标已移出选区，自动匀速滚动已暂停（点击可恢复或完成保存）"
                                    .to_string();
                        }
                    } else if platform_scroll_wheel_horizontal(notches)
                        .or_else(|_| scroll_wheel_down(notches))
                        .is_err()
                    {
                        auto_c.store(false, Ordering::SeqCst);
                        if let Ok(mut p) = prog_c.lock() {
                            p.auto_scroll_active = false;
                            p.status_message =
                                "已切换为手动横向滚动引导模式（按住 Shift+滚轮或拖动横向滚动条）"
                                    .to_string();
                        }
                    }
                }

                thread::sleep(Duration::from_millis(sleep_ms));
                if stop_c.load(Ordering::SeqCst) {
                    break;
                }

                let Ok(curr_raw) = capture_display_region(display_id, region) else {
                    continue;
                };
                let Ok(curr_ccw) = transpose_rgba_90_ccw(&curr_raw) else {
                    continue;
                };
                if curr_ccw.width != prev_ccw.width || curr_ccw.height != prev_ccw.height {
                    continue;
                }

                if let Ok(mut p) = prog_c.lock() {
                    p.frame_count = p.frame_count.saturating_add(1);
                }

                let ltr_res = analyze_scroll_frame(
                    &curr_ccw.rgba,
                    &prev_ccw.rgba,
                    curr_ccw.width,
                    curr_ccw.height,
                    8,
                );
                let active_pol = *pol_c.lock().unwrap_or_else(|e| e.into_inner());
                let (matched_res, chosen_pol) = if !polarity_locked {
                    if ltr_res.status_code == SCROLL_STATUS_MATCHED && ltr_res.delta_y > 0 {
                        (ltr_res, HorizontalTransposePolarity::RightwardLtr)
                    } else {
                        let rtl_res = analyze_scroll_frame(
                            &prev_ccw.rgba,
                            &curr_ccw.rgba,
                            curr_ccw.width,
                            curr_ccw.height,
                            8,
                        );
                        if rtl_res.status_code == SCROLL_STATUS_MATCHED && rtl_res.delta_y > 0 {
                            (rtl_res, HorizontalTransposePolarity::LeftwardRtl)
                        } else {
                            (ltr_res, active_pol)
                        }
                    }
                } else if active_pol == HorizontalTransposePolarity::RightwardLtr {
                    (ltr_res, HorizontalTransposePolarity::RightwardLtr)
                } else {
                    let rtl_res = analyze_scroll_frame(
                        &prev_ccw.rgba,
                        &curr_ccw.rgba,
                        curr_ccw.width,
                        curr_ccw.height,
                        8,
                    );
                    (rtl_res, HorizontalTransposePolarity::LeftwardRtl)
                };

                match matched_res.status_code {
                    SCROLL_STATUS_MATCHED if matched_res.delta_y > 0 => {
                        if !polarity_locked {
                            polarity_locked = true;
                            if let Ok(mut pg) = pol_c.lock() {
                                *pg = chosen_pol;
                            }
                        }
                        consecutive_static = 0;
                        let dx = matched_res.delta_y as u32;
                        max_sticky_a = max_sticky_a.max(matched_res.sticky_header_px);
                        max_sticky_b = max_sticky_b.max(matched_res.sticky_footer_px);
                        accumulated_w = accumulated_w.saturating_add(dx).min(cap_span);
                        buffered_bytes = buffered_bytes.saturating_add(curr_ccw.rgba.len());
                        append_rolling_scroll_seam_frame(
                            "horizontal",
                            curr_raw.clone(),
                            dx as i32,
                            matched_res.confidence,
                            max_sticky_a,
                            max_sticky_b,
                        );

                        let preview_opt = if let Ok(mut list) = frames_c.lock() {
                            list.push((curr_ccw.clone(), dx));
                            let tail_start = list.len().saturating_sub(10);
                            compose_horizontal_ccw_frames(
                                &list[tail_start..],
                                chosen_pol,
                                max_sticky_a,
                                max_sticky_b,
                                2600,
                            )
                            .ok()
                        } else {
                            None
                        };

                        let next_preview_id = if let Some(prev_img) = preview_opt {
                            if let Ok(mut store) = store_c.lock() {
                                if !last_preview_id.is_empty() {
                                    store.remove(&last_preview_id);
                                }
                                let nid = store.insert(prev_img, "scroll_prev");
                                last_preview_id = nid.clone();
                                Some(nid)
                            } else {
                                None
                            }
                        } else {
                            None
                        };

                        if let Ok(mut p) = prog_c.lock() {
                            p.merged_frames = p.merged_frames.saturating_add(1);
                            p.output_width = accumulated_w;
                            p.sticky_header_px = max_sticky_a;
                            p.sticky_footer_px = max_sticky_b;
                            if let Some(nid) = next_preview_id {
                                p.preview_frame_id = nid;
                            }
                            p.status_message = format!(
                                "横向宽表已拼接 {} 帧 · 总宽度 {} px",
                                p.merged_frames, p.output_width
                            );
                        }
                        prev_ccw = curr_ccw;
                        if accumulated_w >= cap_span || buffered_bytes >= 1024 * 1024 * 1024 {
                            auto_c.store(false, Ordering::SeqCst);
                            let _ = app.emit("scroll-auto-reached-bottom", true);
                            break;
                        }
                    }
                    SCROLL_STATUS_ROLLED_BACK => {
                        if let Ok(mut p) = prog_c.lock() {
                            p.status_message = "检测到反向回滚，已自动忽略该帧".to_string();
                        }
                    }
                    SCROLL_STATUS_STATIC => {
                        consecutive_static = consecutive_static.saturating_add(1);
                        let merged_now = prog_c.lock().map(|p| p.merged_frames).unwrap_or(1);
                        if auto_c.load(Ordering::SeqCst)
                            && ((merged_now >= 2 && consecutive_static >= 4)
                                || consecutive_static >= 7)
                        {
                            auto_c.store(false, Ordering::SeqCst);
                            if let Ok(mut p) = prog_c.lock() {
                                p.auto_scroll_active = false;
                                p.status_message = if merged_now >= 2 {
                                    "已滚动至宽表尽头，正在自动收尾拼接…".to_string()
                                } else {
                                    "已到达边界或需按住 Shift 横向滚动宽表".to_string()
                                };
                            }
                            if merged_now >= 2 {
                                let _ = app.emit("scroll-auto-reached-bottom", true);
                            }
                        }
                    }
                    SCROLL_STATUS_BLANK => {
                        if let Ok(mut p) = prog_c.lock() {
                            p.status_message = "当前宽表区域内容单一，请继续横向滚动".to_string();
                        }
                    }
                    _ => {
                        if let Ok(mut p) = prog_c.lock() {
                            p.status_message =
                                "横向滚动跨度较大，请稍微放慢以便精准对齐列边界".to_string();
                        }
                    }
                }
            }
        });

        Ok(Self {
            stop_flag,
            auto_scroll_flag,
            speed_code,
            progress,
            captured_ccw_frames,
            polarity,
            frames_store,
            target_center,
            scale_factor,
            display_id,
            display_origin_x,
            display_origin_y,
            max_span_px: cap_span,
            handle: Some(handle),
        })
    }

    pub(crate) fn progress_snapshot(&self) -> ScrollStitchProgress {
        self.progress.lock().map(|p| p.clone()).unwrap_or_default()
    }

    pub(crate) fn set_auto_driver(
        &self,
        enabled: bool,
        speed: ScrollSpeedPreset,
    ) -> ScrollStitchProgress {
        let code = match speed {
            ScrollSpeedPreset::Slow => 0,
            ScrollSpeedPreset::Normal => 1,
            ScrollSpeedPreset::Fast => 2,
        };
        self.speed_code.store(code, Ordering::SeqCst);
        if enabled {
            let _ = move_cursor_physical(
                self.target_center.0,
                self.target_center.1,
                self.scale_factor,
            );
        }
        self.auto_scroll_flag.store(enabled, Ordering::SeqCst);
        if let Ok(mut p) = self.progress.lock() {
            p.auto_scroll_active = enabled;
            p.status_message = if enabled {
                "横向宽表自动匀速驱动已开启".to_string()
            } else {
                "已暂停自动驱动，可手动横向滚动或点击保存".to_string()
            };
            p.clone()
        } else {
            ScrollStitchProgress::default()
        }
    }

    pub(crate) fn geometry_meta(&self) -> (Option<u32>, i32, i32, f64, RectArea, u32) {
        let reg = self.progress_snapshot().region;
        (
            self.display_id,
            self.display_origin_x,
            self.display_origin_y,
            self.scale_factor,
            reg,
            self.max_span_px,
        )
    }

    pub(crate) fn finish_and_compose(
        mut self,
    ) -> Result<(RgbaFrame, ScrollStitchProgress), String> {
        self.stop_flag.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
        let mut prog = self.progress_snapshot();
        let pol = *self.polarity.lock().unwrap_or_else(|e| e.into_inner());
        let list = self
            .captured_ccw_frames
            .lock()
            .map_err(|_| "horizontal scroll frame lock poisoned".to_string())?;
        let composed = compose_horizontal_ccw_frames(
            &list,
            pol,
            prog.sticky_header_px,
            prog.sticky_footer_px,
            prog.max_height_px,
        )?;
        if !prog.preview_frame_id.is_empty() {
            if let Ok(mut store) = self.frames_store.lock() {
                store.remove(&prog.preview_frame_id);
            }
        }
        prog.status = ScrollStitchStatus::Completed;
        prog.output_width = composed.width;
        prog.output_height = composed.height;
        prog.status_message =
            format!("横向宽表拼接完成 ({}×{})", composed.width, composed.height);
        Ok((composed, prog))
    }

    pub(crate) fn cancel(mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
        let prev_id = self.progress_snapshot().preview_frame_id;
        if !prev_id.is_empty() {
            if let Ok(mut store) = self.frames_store.lock() {
                store.remove(&prev_id);
            }
        }
    }
}

#[derive(Default)]
pub(crate) struct ScrollSessionCoordinator {
    pub(crate) direction: String,
    pub(crate) last_display_id: Option<u32>,
    pub(crate) last_origin: (i32, i32),
    pub(crate) last_scale: f64,
    pub(crate) last_region: RectArea,
    pub(crate) last_max_span: u32,
    external_driver: Option<ExternalAutoScrollWheelDriver>,
    pub(crate) horizontal_session: Option<PanoramicHorizontalScrollSession>,
}

impl ScrollSessionCoordinator {
    pub(crate) fn session_driver_idle(&self) -> bool {
        self.external_driver.is_none()
    }
}

static SCROLL_COORDINATOR: OnceLock<Mutex<ScrollSessionCoordinator>> = OnceLock::new();

pub(crate) fn scroll_coordinator_slot() -> &'static Mutex<ScrollSessionCoordinator> {
    SCROLL_COORDINATOR.get_or_init(|| {
        Mutex::new(ScrollSessionCoordinator {
            direction: "vertical".to_string(),
            last_scale: 1.0,
            last_max_span: DEFAULT_MAX_SCROLL_HEIGHT_PX,
            ..Default::default()
        })
    })
}

pub(crate) fn stop_external_scroll_driver_internal() {
    if let Ok(mut coord) = scroll_coordinator_slot().lock() {
        if let Some(mut drv) = coord.external_driver.take() {
            drv.stop_and_join();
        }
    }
}

#[tauri::command]
pub fn start_auto_scroll_driver(
    app: AppHandle,
    state: State<'_, AppState>,
    speed_preset: Option<String>,
    direction: Option<String>,
) -> Result<ScrollDriverStatus, String> {
    let preset = ScrollSpeedPreset::from_label(speed_preset.as_deref());
    stop_external_scroll_driver_internal();

    {
        let mut coord = scroll_coordinator_slot()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(ref dir) = direction {
            if !dir.trim().is_empty() {
                coord.direction = dir.trim().to_ascii_lowercase();
            }
        }
        if let Some(ref h_sess) = coord.horizontal_session {
            let prog = h_sess.set_auto_driver(true, preset);
            return Ok(ScrollDriverStatus {
                active: prog.auto_scroll_active,
                speed_preset: preset.as_str().to_string(),
                direction: "horizontal".to_string(),
                auto_completed: false,
                status_message: prog.status_message,
            });
        }
    }

    let target_bounds = {
        let guard = state
            .scroll_session
            .lock()
            .map_err(|_| "scroll_session lock poisoned".to_string())?;
        let sess = guard
            .as_ref()
            .ok_or_else(|| "当前没有正在进行的长截图会话".to_string())?;
        let _ = sess.set_auto_scroll(false);
        sess.target_bounds()
    };

    let (origin_x, origin_y, scale, region) = {
        let coord = scroll_coordinator_slot()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        (
            coord.last_origin.0,
            coord.last_origin.1,
            coord.last_scale.max(0.5),
            coord.last_region,
        )
    };
    if region.width > 0 && region.height > 0 {
        let center = compute_global_region_center(origin_x, origin_y, region);
        let _ = move_cursor_physical(center.0, center.1, scale);
    }

    let stop_flag = Arc::new(AtomicBool::new(false));
    let stop_c = Arc::clone(&stop_flag);
    let app_c = app.clone();
    let (notches, interval_ms) = preset.wheel_notches_and_interval_ms();

    let handle = thread::spawn(move || {
        let mut last_merged = 0u32;
        let mut plateau_ticks = 0u32;

        while !stop_c.load(Ordering::SeqCst) {
            let cursor_outside = get_cursor_position_physical()
                .is_some_and(|xy| !is_cursor_inside_global_rect(xy, target_bounds));
            if cursor_outside {
                break;
            }
            if scroll_wheel_down(notches).is_err() {
                break;
            }
            thread::sleep(Duration::from_millis(interval_ms));
            if stop_c.load(Ordering::SeqCst) {
                break;
            }

            let Some(st) = app_c.try_state::<AppState>() else {
                break;
            };
            let snap_opt = st
                .scroll_session
                .lock()
                .ok()
                .and_then(|g| g.as_ref().map(|s| s.progress_snapshot()));
            let Some(snap) = snap_opt else {
                break;
            };
            if snap.merged_frames > last_merged {
                last_merged = snap.merged_frames;
                plateau_ticks = 0;
                if region.width >= 32 && region.height >= 32 {
                    let disp_for_seam = scroll_coordinator_slot()
                        .lock()
                        .ok()
                        .and_then(|c| c.last_display_id);
                    if let Ok(live_frame) = capture_display_region(disp_for_seam, region) {
                        record_vertical_seam_sample(&snap.session_id, live_frame);
                    }
                }
            } else {
                plateau_ticks = plateau_ticks.saturating_add(1);
                if last_merged >= 2 && plateau_ticks >= 5 {
                    let _ = app_c.emit("scroll-auto-reached-bottom", true);
                    break;
                }
            }
        }
    });

    if let Ok(mut coord) = scroll_coordinator_slot().lock() {
        coord.direction = "vertical".to_string();
        coord.external_driver = Some(ExternalAutoScrollWheelDriver {
            stop_flag,
            speed_preset: preset,
            handle: Some(handle),
        });
    }

    Ok(ScrollDriverStatus {
        active: true,
        speed_preset: preset.as_str().to_string(),
        direction: "vertical".to_string(),
        auto_completed: false,
        status_message: format!(
            "自动匀速滚动已开启（速度：{}）",
            match preset {
                ScrollSpeedPreset::Slow => "慢",
                ScrollSpeedPreset::Normal => "标准",
                ScrollSpeedPreset::Fast => "快",
            }
        ),
    })
}

#[tauri::command]
pub fn stop_auto_scroll_driver(state: State<'_, AppState>) -> Result<ScrollDriverStatus, String> {
    let (dir, speed) = {
        let coord = scroll_coordinator_slot()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let d = coord.direction.clone();
        let s = coord
            .external_driver
            .as_ref()
            .map(|drv| drv.speed_preset.as_str().to_string())
            .unwrap_or_else(|| "normal".to_string());
        (d, s)
    };
    stop_external_scroll_driver_internal();
    {
        let coord = scroll_coordinator_slot()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(ref h_sess) = coord.horizontal_session {
            let prog = h_sess.set_auto_driver(false, ScrollSpeedPreset::Normal);
            return Ok(ScrollDriverStatus {
                active: false,
                speed_preset: speed,
                direction: "horizontal".to_string(),
                auto_completed: false,
                status_message: prog.status_message,
            });
        }
    }
    if let Ok(guard) = state.scroll_session.lock() {
        if let Some(ref sess) = *guard {
            let _ = sess.set_auto_scroll(false);
        }
    }
    Ok(ScrollDriverStatus {
        active: false,
        speed_preset: speed,
        direction: dir,
        auto_completed: false,
        status_message: "自动匀速滚动已暂停".to_string(),
    })
}

#[tauri::command]
pub async fn set_scroll_capture_direction(
    app: AppHandle,
    state: State<'_, AppState>,
    direction: String,
    speed_preset: Option<String>,
) -> Result<ScrollStitchProgress, String> {
    let want_horizontal = direction.trim().eq_ignore_ascii_case("horizontal");
    let preset = ScrollSpeedPreset::from_label(speed_preset.as_deref());
    stop_external_scroll_driver_internal();

    let (disp_id, ox, oy, scale, region, max_span) = {
        let mut coord = scroll_coordinator_slot()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(h_prev) = coord.horizontal_session.take() {
            let meta = h_prev.geometry_meta();
            tauri::async_runtime::spawn_blocking(move || h_prev.cancel());
            meta
        } else {
            (
                coord.last_display_id,
                coord.last_origin.0,
                coord.last_origin.1,
                coord.last_scale.max(0.5),
                coord.last_region,
                coord.last_max_span.max(2400),
            )
        }
    };

    if let Some(v_prev) = state
        .scroll_session
        .lock()
        .ok()
        .and_then(|mut g| g.take())
    {
        let _ = tauri::async_runtime::spawn_blocking(move || v_prev.cancel()).await;
    }

    if region.width < 32 || region.height < 32 {
        return Err("当前没有活动的长截图选区，请重新发起滚动长截图".to_string());
    }

    let frames_store = Arc::clone(&state.frames);
    if want_horizontal {
        let app_h = app.clone();
        let h_sess = tauri::async_runtime::spawn_blocking(move || {
            PanoramicHorizontalScrollSession::start(
                app_h,
                disp_id,
                ox,
                oy,
                scale,
                region,
                max_span,
                false,
                preset,
                frames_store,
            )
        })
        .await
        .map_err(|e| format!("切换横向宽表模式线程异常: {e}"))??;
        let snap = h_sess.progress_snapshot();
        if let Ok(mut coord) = scroll_coordinator_slot().lock() {
            coord.direction = "horizontal".to_string();
            coord.horizontal_session = Some(h_sess);
        }
        let _ = app.emit("scroll-hud-updated", true);
        Ok(snap)
    } else {
        let v_sess = tauri::async_runtime::spawn_blocking(move || {
            crate::state::ActiveScrollSession::start(
                disp_id,
                ox,
                oy,
                scale,
                region,
                max_span,
                false,
                frames_store,
            )
        })
        .await
        .map_err(|e| format!("切换纵向长图模式线程异常: {e}"))??;
        let snap = v_sess.progress_snapshot();
        if let Ok(mut guard) = state.scroll_session.lock() {
            *guard = Some(v_sess);
        }
        if let Ok(mut coord) = scroll_coordinator_slot().lock() {
            coord.direction = "vertical".to_string();
        }
        let _ = app.emit("scroll-hud-updated", true);
        Ok(snap)
    }
}

// ============================================================================
// Item 9: Isolated Transparent Alpha Window Drop-Shadow & Native File Drag-Out
// ============================================================================

fn box_blur_alpha_1d_horizontal(src: &[f32], dst: &mut [f32], w: usize, h: usize, radius: usize) {
    if radius == 0 || w == 0 || h == 0 {
        dst.copy_from_slice(src);
        return;
    }
    let r = radius.min(w.saturating_sub(1));
    let inv = 1.0_f32 / ((2 * r + 1) as f32);
    for y in 0..h {
        let row_off = y * w;
        let row = &src[row_off..row_off + w];
        let out_row = &mut dst[row_off..row_off + w];
        let mut acc = row[0] * ((r + 1) as f32);
        for x in 1..=r {
            acc += row[x.min(w - 1)];
        }
        for (x, out_cell) in out_row.iter_mut().enumerate().take(w) {
            *out_cell = acc * inv;
            let leave_idx = x.saturating_sub(r);
            let enter_idx = (x + r + 1).min(w - 1);
            acc += row[enter_idx] - row[leave_idx];
        }
    }
}

fn box_blur_alpha_1d_vertical(src: &[f32], dst: &mut [f32], w: usize, h: usize, radius: usize) {
    if radius == 0 || w == 0 || h == 0 {
        dst.copy_from_slice(src);
        return;
    }
    let r = radius.min(h.saturating_sub(1));
    let inv = 1.0_f32 / ((2 * r + 1) as f32);
    for x in 0..w {
        let mut acc = src[x] * ((r + 1) as f32);
        for y in 1..=r {
            acc += src[y.min(h - 1) * w + x];
        }
        for y in 0..h {
            dst[y * w + x] = acc * inv;
            let leave_y = y.saturating_sub(r);
            let enter_y = (y + r + 1).min(h - 1);
            acc += src[enter_y * w + x] - src[leave_y * w + x];
        }
    }
}

fn gaussian_blur_alpha_3pass(buf: &mut [f32], scratch: &mut [f32], w: usize, h: usize, sigma: f32) {
    let box_w = ((12.0 * sigma * sigma / 3.0 + 1.0).sqrt().floor() as usize).max(1);
    let r = (box_w.saturating_sub(1) / 2).max(1);
    for _ in 0..3 {
        box_blur_alpha_1d_horizontal(buf, scratch, w, h, r);
        box_blur_alpha_1d_vertical(scratch, buf, w, h, r);
    }
}

fn rounded_rect_signed_distance(
    px: f32,
    py: f32,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    radius: f32,
) -> f32 {
    let cx = (x0 + x1) * 0.5;
    let cy = (y0 + y1) * 0.5;
    let hx = ((x1 - x0) * 0.5 - radius).max(0.0);
    let hy = ((y1 - y0) * 0.5 - radius).max(0.0);
    let qx = (px - cx).abs() - hx;
    let qy = (py - cy).abs() - hy;
    let out_d = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    let in_d = qx.max(qy).min(0.0);
    out_d + in_d - radius
}

/// Rounds captured window corners cleanly (stripping any wallpaper bleed in the 4 corners to
/// `rgba(0,0,0,0)`) and synthesizes a dual-layer multi-pass Gaussian alpha elevation drop-shadow.
pub fn render_isolated_window_alpha_shadow(
    src: &RgbaFrame,
    corner_radius_px: u32,
    padding_px: u32,
    shadow_sigma_px: f32,
) -> Result<RgbaFrame, String> {
    if src.width == 0 || src.height == 0 {
        return Err("无效的窗口截图尺寸".to_string());
    }
    let sw = src.width as usize;
    let sh = src.height as usize;
    let pad = (padding_px.clamp(16, 120)) as usize;
    let cw = sw.saturating_add(pad * 2);
    let ch = sh.saturating_add(pad * 2);
    if (cw as u64) * (ch as u64) > 36_000_000 {
        return Err("窗口图像尺寸超出透明阴影合成安全上限".to_string());
    }

    let max_radius = (sw.min(sh) as f32) * 0.25;
    let eff_radius = (corner_radius_px as f32).clamp(0.0, max_radius);
    let sigma = shadow_sigma_px.clamp(4.0, (pad as f32) * 0.55);
    let y_offset = ((sigma * 0.55).round() as usize).min(pad / 2);

    let mut shadow_alpha = vec![0.0_f32; cw * ch];
    let mut scratch = vec![0.0_f32; cw * ch];
    let wx0 = pad as f32;
    let wy0 = pad as f32;
    let wx1 = (pad + sw) as f32;
    let wy1 = (pad + sh) as f32;

    for ly in 0..sh {
        for lx in 0..sw {
            let px = wx0 + (lx as f32) + 0.5;
            let py = wy0 + (ly as f32) + 0.5;
            let sdf = rounded_rect_signed_distance(px, py, wx0, wy0, wx1, wy1, eff_radius);
            let cov = (0.5 - sdf).clamp(0.0, 1.0);
            if cov > 0.0 {
                let amb_idx = (pad + ly) * cw + (pad + lx);
                shadow_alpha[amb_idx] = shadow_alpha[amb_idx].max(cov * 0.20);
                let key_y = (pad + ly + y_offset).min(ch - 1);
                let key_idx = key_y * cw + (pad + lx);
                shadow_alpha[key_idx] = shadow_alpha[key_idx].max(cov * 0.44);
            }
        }
    }

    gaussian_blur_alpha_3pass(&mut shadow_alpha, &mut scratch, cw, ch, sigma);

    let mut out = vec![0u8; cw * ch * 4];
    let fade_band = 4.0_f32;
    for y in 0..ch {
        let edge_y = (y.min(ch - 1 - y)) as f32;
        let fy = ((edge_y - 1.0) / fade_band).clamp(0.0, 1.0);
        if fy <= 0.0 {
            continue;
        }
        for x in 0..cw {
            let edge_x = (x.min(cw - 1 - x)) as f32;
            let fx = ((edge_x - 1.0) / fade_band).clamp(0.0, 1.0);
            let a_f = (shadow_alpha[y * cw + x] * fx * fy).clamp(0.0, 0.75);
            let a_u8 = (a_f * 255.0).round() as u8;
            if a_u8 > 0 {
                let idx = (y * cw + x) * 4;
                out[idx] = 9;
                out[idx + 1] = 14;
                out[idx + 2] = 26;
                out[idx + 3] = a_u8;
            }
        }
    }

    for ly in 0..sh {
        let dst_y = pad + ly;
        for lx in 0..sw {
            let dst_x = pad + lx;
            let px = wx0 + (lx as f32) + 0.5;
            let py = wy0 + (ly as f32) + 0.5;
            let sdf = rounded_rect_signed_distance(px, py, wx0, wy0, wx1, wy1, eff_radius);
            if sdf >= 0.75 {
                continue;
            }
            let mask_cov = (0.5 - sdf).clamp(0.0, 1.0);
            let src_idx = (ly * sw + lx) * 4;
            let mut sr = f32::from(src.rgba[src_idx]);
            let mut sg = f32::from(src.rgba[src_idx + 1]);
            let mut sb = f32::from(src.rgba[src_idx + 2]);
            let sa = (f32::from(src.rgba[src_idx + 3]) / 255.0) * mask_cov;
            if sa <= 0.001 {
                continue;
            }

            if sdf > -1.25 {
                let rim_w = ((sdf + 1.25) / 1.25).clamp(0.0, 1.0) * 0.14;
                sr = sr * (1.0 - rim_w) + 15.0 * rim_w;
                sg = sg * (1.0 - rim_w) + 23.0 * rim_w;
                sb = sb * (1.0 - rim_w) + 42.0 * rim_w;
            }

            let dst_idx = (dst_y * cw + dst_x) * 4;
            let da = f32::from(out[dst_idx + 3]) / 255.0;
            let out_a = sa + da * (1.0 - sa);
            if out_a > 0.001 {
                let dr = f32::from(out[dst_idx]);
                let dg = f32::from(out[dst_idx + 1]);
                let db = f32::from(out[dst_idx + 2]);
                out[dst_idx] = ((sr * sa + dr * da * (1.0 - sa)) / out_a)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                out[dst_idx + 1] = ((sg * sa + dg * da * (1.0 - sa)) / out_a)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                out[dst_idx + 2] = ((sb * sa + db * da * (1.0 - sa)) / out_a)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                out[dst_idx + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    RgbaFrame::new(cw as u32, ch as u32, out).map_err(|e| e.to_string())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IsolatedWindowCaptureRequest {
    #[serde(default)]
    pub window_id: Option<u32>,
    #[serde(default)]
    pub frame_id: Option<String>,
    #[serde(default)]
    pub crop_rect: Option<RectArea>,
    pub action: String,
    #[serde(default)]
    pub isolated_shadow: Option<bool>,
    #[serde(default)]
    pub corner_radius_px: Option<u32>,
    #[serde(default)]
    pub target_path: Option<String>,
}

#[tauri::command]
pub async fn capture_isolated_window(
    app: AppHandle,
    state: State<'_, AppState>,
    request: IsolatedWindowCaptureRequest,
) -> Result<CaptureActionResponse, String> {
    let want_shadow = request.isolated_shadow.unwrap_or_else(|| {
        state
            .settings
            .lock()
            .map(|s| s.window_capture_shadow_padding)
            .unwrap_or(true)
    });
    let radius = request.corner_radius_px.unwrap_or(12).min(36);
    let fallback_source = request
        .frame_id
        .as_deref()
        .and_then(|fid| state.frames.lock().ok().and_then(|s| s.get(fid)));

    if request.window_id.is_some() && fallback_source.is_none() {
        let any_hidden = windows::hide_windows_for_screen_capture(&app);
        windows::wait_for_compositor_after_hide(any_hidden).await;
    } else if matches!(
        request.action.trim().to_ascii_lowercase().as_str(),
        "copy" | "save" | "dock"
    ) {
        // Hide overlay immediately (<16ms) before CPU alpha-shadow blur runs in spawn_blocking.
        windows::hide_overlay_window(&app);
    }

    let wid_opt = request.window_id.filter(|&id| id > 0);
    let crop_opt = request.crop_rect;
    let final_frame = tauri::async_runtime::spawn_blocking(move || -> Result<RgbaFrame, String> {
        let raw_win = if let Some(wid) = wid_opt {
            match capture_window_by_id(wid) {
                Ok(f) if f.width >= 16 && f.height >= 16 => Ok(f),
                Err(err) => {
                    if let (Some(src), Some(rect)) = (fallback_source.as_ref(), crop_opt) {
                        let safe = clamp_rect_to_bounds(rect, src.width, src.height)
                            .ok_or_else(|| "窗口选区超出屏幕范围".to_string())?;
                        crop_rgba(src, safe).map_err(|e| format!("裁剪窗口区域失败: {e}"))
                    } else {
                        Err(format!("捕获目标窗口失败: {err}"))
                    }
                }
                _ => {
                    if let (Some(src), Some(rect)) = (fallback_source.as_ref(), crop_opt) {
                        let safe = clamp_rect_to_bounds(rect, src.width, src.height)
                            .ok_or_else(|| "窗口选区超出屏幕范围".to_string())?;
                        crop_rgba(src, safe).map_err(|e| format!("裁剪窗口区域失败: {e}"))
                    } else {
                        Err("目标窗口尺寸无效".to_string())
                    }
                }
            }
        } else if let (Some(src), Some(rect)) = (fallback_source.as_ref(), crop_opt) {
            let safe = clamp_rect_to_bounds(rect, src.width, src.height)
                .ok_or_else(|| "窗口选区超出屏幕范围".to_string())?;
            crop_rgba(src, safe).map_err(|e| format!("裁剪窗口区域失败: {e}"))
        } else {
            Err("缺少目标窗口编号或窗口选区信息".to_string())
        }?;

        if want_shadow {
            render_isolated_window_alpha_shadow(&raw_win, radius, 44, 18.0)
        } else {
            Ok(raw_win)
        }
    })
    .await
    .map_err(|e| format!("单窗口透明阴影捕捉线程异常: {e}"))??;

    let act = request.action.trim().to_ascii_lowercase();
    if act == "annotate" {
        let sess =
            open_frame_in_reannotate_overlay_async(&app, &state, final_frame, "winshadow", None)
                .await?;
        return Ok(CaptureActionResponse {
            action: "annotate".to_string(),
            success: true,
            saved_path: String::new(),
            frame_id: sess.frame_id,
            message: "已在标注画布中打开透明阴影窗口截图".to_string(),
            pin_meta: None,
        });
    }

    let no_extra_beautify = Some(BeautifyConfig {
        enabled: false,
        ..Default::default()
    });
    if let Ok(mut active) = state.active_capture.lock() {
        if let Some(ref mut s) = *active {
            if s.mode == CaptureMode::WindowPick && want_shadow {
                s.mode = CaptureMode::Standard;
            }
        }
    }
    execute_capture_action(
        app,
        &state,
        final_frame,
        request.action,
        request.crop_rect,
        no_extra_beautify,
        request.target_path,
    )
    .await
}

fn is_drag_allowed_media_extension(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "png"
            | "jpg"
            | "jpeg"
            | "webp"
            | "gif"
            | "bmp"
            | "tif"
            | "tiff"
            | "svg"
            | "ico"
            | "heic"
            | "heif"
            | "avif"
            | "mp4"
            | "webm"
            | "mov"
            | "mkv"
            | "mp3"
            | "wav"
            | "pdf"
            | "html"
            | "md"
            | "docx"
            | "xlsx"
            | "pptx"
    )
}

#[tauri::command]
pub async fn drag_out_existing_file(
    state: State<'_, AppState>,
    file_path: String,
    history_id: Option<String>,
) -> Result<(), String> {
    let mut resolved_opt: Option<PathBuf> = None;

    if let Some(hid) = history_id.as_ref().filter(|s| !s.trim().is_empty()) {
        let hist_entry = state
            .history
            .lock()
            .ok()
            .and_then(|g| g.iter().find(|it| it.id == hid.trim()).cloned());
        if let Some(item) = hist_entry {
            if let Some(p) = state.resolve_existing_media_path(&item.file_path, item.kind) {
                resolved_opt = Some(p);
            }
        }
    }

    if resolved_opt.is_none() && !file_path.trim().is_empty() {
        let norm = normalize_local_image_path(&file_path);
        let direct = PathBuf::from(&norm);
        if direct.is_file()
            && (state.is_path_inside_managed_storage(&direct)
                || state.is_path_in_photo_viewer_session(&direct)
                || is_drag_allowed_media_extension(&direct))
        {
            resolved_opt = Some(direct);
        } else {
            for kind in [
                CaptureHistoryKind::Screenshot,
                CaptureHistoryKind::LongScreenshot,
                CaptureHistoryKind::Gif,
                CaptureHistoryKind::Recording,
            ] {
                if let Some(p) = state.resolve_existing_media_path(&norm, kind) {
                    resolved_opt = Some(p);
                    break;
                }
            }
        }
    }

    let target_file = if let Some(p) = resolved_opt {
        p
    } else if let Some(hid) = history_id.as_ref().filter(|s| !s.trim().is_empty()) {
        let frame = state
            .load_frame_or_history(hid.trim())
            .ok_or_else(|| "目标文件已被移动或清理，无法直拖发送".to_string())?;
        let drag_dir = state.app_data_dir.join("cache").join("drag_out");
        let _ = fs::create_dir_all(&drag_dir);
        let safe_id: String = hid
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .take(48)
            .collect();
        let out_file = drag_dir.join(format!("PinShot_{safe_id}.png"));
        let out_clone = out_file.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let png = encode_rgba_image(&frame, ImageExportFormat::Png, 95)
                .map_err(|e| format!("生成待拖出图片失败: {e}"))?;
            fs::write(&out_clone, png).map_err(|e| format!("写入待拖出文件失败: {e}"))
        })
        .await
        .map_err(|e| format!("准备拖出文件线程异常: {e}"))??;
        out_file
    } else {
        return Err("目标文件不存在或尚未保存，无法发起直拖发送".to_string());
    };

    tauri::async_runtime::spawn_blocking(move || {
        start_native_file_drag(&target_file).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("直拖发送文件线程异常: {e}"))?
}

#[tauri::command]
pub async fn drag_out_capture_file(
    state: State<'_, AppState>,
    item_id: Option<String>,
    frame_id: Option<String>,
    file_path: Option<String>,
) -> Result<(), String> {
    if let Some(qa_id) = item_id.as_ref().filter(|s| !s.trim().is_empty()) {
        return start_quick_access_file_drag(state, qa_id.trim().to_string()).await;
    }
    if let Some(fp) = file_path.as_deref().filter(|s| !s.trim().is_empty()) {
        if let Ok(()) = drag_out_existing_file(state.clone(), fp.to_string(), frame_id.clone()).await {
            return Ok(());
        }
    }
    let fid = frame_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "缺少待拖出截图标识".to_string())?
        .to_string();
    let frame = state
        .load_frame_or_history(&fid)
        .ok_or_else(|| "截图缓存已释放，无法拖出文件".to_string())?;
    let drag_dir = state.app_data_dir.join("cache").join("drag_out");
    let _ = fs::create_dir_all(&drag_dir);
    let safe_id: String = fid
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .take(48)
        .collect();
    let target_file = drag_dir.join(format!("PinShot_{safe_id}.png"));
    let out_copy = target_file.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let png = encode_rgba_image(&frame, ImageExportFormat::Png, 95)
            .map_err(|e| format!("生成待拖出图片失败: {e}"))?;
        fs::write(&out_copy, png).map_err(|e| format!("写入待拖出文件失败: {e}"))?;
        start_native_file_drag(&out_copy).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("拖出截图文件线程异常: {e}"))?
}

// ============================================================================
// Items 9 & 10 (v1.17): Cross-Monitor Spanning Capture, 2-Axis Scroll Injection,
// and Scrolling Capture Interactive Seam Alignment & Overlap Fine-Tuner
// ============================================================================

/// Computes the global union bounding box `(min_x, min_y, total_width, total_height)` spanning
/// all connected displays so cross-monitor captures work seamlessly across display seams.
pub fn compute_virtual_desktop_union_bounds(
    displays: &[DisplayTargetInfo],
) -> Option<(i32, i32, u32, u32)> {
    let mut min_x = i64::MAX;
    let mut min_y = i64::MAX;
    let mut max_x = i64::MIN;
    let mut max_y = i64::MIN;
    let mut found = false;

    for d in displays {
        if d.width_px == 0 || d.height_px == 0 {
            continue;
        }
        let x0 = i64::from(d.x);
        let y0 = i64::from(d.y);
        let x1 = x0.saturating_add(i64::from(d.width_px));
        let y1 = y0.saturating_add(i64::from(d.height_px));
        min_x = min_x.min(x0);
        min_y = min_y.min(y0);
        max_x = max_x.max(x1);
        max_y = max_y.max(y1);
        found = true;
    }

    if !found || max_x <= min_x || max_y <= min_y {
        return None;
    }
    let total_w = u32::try_from((max_x - min_x).min(16_384)).ok()?;
    let total_h = u32::try_from((max_y - min_y).min(16_384)).ok()?;
    Some((min_x as i32, min_y as i32, total_w, total_h))
}

/// Captures a unified virtual desktop image spanning all connected monitors so region capture
/// can cross seamlessly over monitor boundaries.
#[tauri::command]
pub async fn capture_virtual_desktop_all_monitors(
    app: AppHandle,
    state: State<'_, AppState>,
    mode: Option<CaptureMode>,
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
    let Some(_capture_guard) = CaptureInFlightGuard::try_acquire(&state.capture_in_flight) else {
        if let Ok(active) = state.active_capture.lock() {
            if let Some(existing) = active.clone() {
                return Ok(existing);
            }
        }
        return Err("正在准备跨屏联合截屏画面，请稍候".to_string());
    };

    let any_hidden = windows::hide_windows_for_screen_capture(&app);
    windows::wait_for_compositor_after_hide(any_hidden).await;
    let _desktop_icons_guard =
        AutoHideDesktopIconsGuard::engage_if_enabled(settings.auto_hide_desktop_icons_on_capture)
            .await;

    let enable_smart_snap = settings.enable_smart_snap
        && !matches!(
            target_mode,
            CaptureMode::Eyedropper | CaptureMode::RecordFullscreen
        );
    let hdr_tone_map = settings.hdr_tone_mapping_enabled;

    let (virtual_display, frame, window_rects, smart_snap_rects, available_displays) =
        tokio::time::timeout(
            Duration::from_secs(14),
            tauri::async_runtime::spawn_blocking(move || {
                let (virtual_display, mut frame) =
                    platform_capture_virtual_desktop_all_monitors()
                        .map_err(|e| format!("跨屏联合截屏失败: {e}"))?;
                if hdr_tone_map {
                    apply_hdr_soft_tone_map_rgba(&mut frame.rgba);
                }
                let available_displays = platform_list_displays().unwrap_or_default();
                let window_rects = list_visible_window_rects(
                    virtual_display.x,
                    virtual_display.y,
                    virtual_display.width_px,
                    virtual_display.height_px,
                    virtual_display.scale_factor,
                );
                let pixel_count = u64::from(frame.width).saturating_mul(u64::from(frame.height));
                let smart_snap_rects = if enable_smart_snap && pixel_count <= 16_777_216 {
                    detect_smart_snap_regions(&frame.rgba, frame.width, frame.height)
                } else {
                    Vec::new()
                };
                Ok::<_, String>((
                    virtual_display,
                    frame,
                    window_rects,
                    smart_snap_rects,
                    available_displays,
                ))
            }),
        )
        .await
        .map_err(|_| "跨屏联合截屏超时，请稍后重试".to_string())?
        .map_err(|e| format!("跨屏联合截屏线程异常: {e}"))??;

    let (frame_id, entry) = state
        .frames
        .lock()
        .map_err(|_| "frame store lock poisoned".to_string())?
        .insert_and_get_entry(frame, "vdesk");

    tauri::async_runtime::spawn_blocking(move || {
        let _ = entry.encoded_png();
    });

    let session = CaptureSessionData {
        session_id: format!("vdesk_{}", uuid::Uuid::new_v4().simple()),
        frame_id,
        display_id: virtual_display.display_id,
        display_origin_x: virtual_display.x,
        display_origin_y: virtual_display.y,
        screen_width_px: virtual_display.width_px,
        screen_height_px: virtual_display.height_px,
        scale_factor: virtual_display.scale_factor,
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

    windows::show_overlay_for_display(&app, &virtual_display, &session)?;
    Ok(session)
}

/// Injects native 2-axis mouse scroll wheel deltas (vertical + horizontal) on macOS & Windows.
#[tauri::command]
pub async fn inject_scroll_wheel_2axis(
    vertical_notches: i32,
    horizontal_notches: i32,
) -> Result<(), String> {
    let v = vertical_notches.clamp(-32, 32);
    let h = horizontal_notches.clamp(-32, 32);
    tauri::async_runtime::spawn_blocking(move || {
        platform_scroll_wheel_2axis(v, h).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("双轴滚轮注入线程异常: {e}"))?
}

// ============================================================================
// Item 10: Scrolling Capture Interactive Seam Alignment & Overlap Fine-Tuner
// ============================================================================

const MAX_ROLLING_SEAM_FRAMES: usize = 60;
const MAX_ROLLING_SEAM_BYTES: usize = 512 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScrollSeamOffset {
    pub seam_index: usize,
    pub from_frame_index: usize,
    pub to_frame_index: usize,
    pub dx: i32,
    pub dy: i32,
    pub overlap_px: i32,
    pub confidence: f32,
    pub trim_top_px: u32,
    pub trim_bottom_px: u32,
    pub frame_width: u32,
    pub frame_height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScrollSeamSessionSnapshot {
    pub session_id: String,
    pub direction: String,
    pub frame_count: usize,
    pub seams: Vec<ScrollSeamOffset>,
    pub estimated_output_width: u32,
    pub estimated_output_height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScrollSeamAdjustmentInput {
    pub seam_index: usize,
    #[serde(default)]
    pub dx: i32,
    #[serde(default)]
    pub dy: i32,
    pub overlap_px: i32,
    #[serde(default)]
    pub trim_top_px: u32,
    #[serde(default)]
    pub trim_bottom_px: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScrollSeamPreviewResult {
    pub seam_index: usize,
    pub preview_frame_id: String,
    pub preview_width: u32,
    pub preview_height: u32,
    pub seam_line_pos_px: u32,
    pub alignment_score: f32,
    pub direction: String,
    pub overlap_px: i32,
    pub dx: i32,
    pub dy: i32,
    pub trim_top_px: u32,
    pub trim_bottom_px: u32,
}

#[derive(Default)]
struct RollingScrollSeamState {
    session_id: String,
    direction: String,
    frames: Vec<RgbaFrame>,
    seams: Vec<ScrollSeamOffset>,
    total_bytes: usize,
    last_preview_frame_id: Option<String>,
}

static ROLLING_SCROLL_SEAM_SESSION: OnceLock<Mutex<RollingScrollSeamState>> = OnceLock::new();

fn rolling_seam_slot() -> &'static Mutex<RollingScrollSeamState> {
    ROLLING_SCROLL_SEAM_SESSION.get_or_init(|| {
        Mutex::new(RollingScrollSeamState {
            direction: "vertical".to_string(),
            ..Default::default()
        })
    })
}

fn reset_rolling_scroll_seam_session(session_id: &str, direction: &str, first_frame: RgbaFrame) {
    if let Ok(mut guard) = rolling_seam_slot().lock() {
        let bytes = first_frame.rgba.len();
        guard.session_id = session_id.to_string();
        guard.direction = if direction.eq_ignore_ascii_case("horizontal") {
            "horizontal".to_string()
        } else {
            "vertical".to_string()
        };
        guard.frames.clear();
        guard.seams.clear();
        guard.frames.push(first_frame);
        guard.total_bytes = bytes;
    }
}

fn append_rolling_scroll_seam_frame(
    direction: &str,
    next_frame: RgbaFrame,
    step_px: i32,
    confidence: f32,
    trim_top_px: u32,
    trim_bottom_px: u32,
) {
    let Ok(mut guard) = rolling_seam_slot().lock() else {
        return;
    };
    if guard.frames.is_empty() {
        let bytes = next_frame.rgba.len();
        guard.direction = direction.to_string();
        guard.frames.push(next_frame);
        guard.total_bytes = bytes;
        return;
    }
    if guard.frames.len() >= MAX_ROLLING_SEAM_FRAMES
        || guard.total_bytes.saturating_add(next_frame.rgba.len()) > MAX_ROLLING_SEAM_BYTES
    {
        return;
    }
    let prev = &guard.frames[guard.frames.len() - 1];
    if prev.width != next_frame.width || prev.height != next_frame.height {
        return;
    }
    let seam_index = guard.seams.len();
    let is_horiz = direction.eq_ignore_ascii_case("horizontal");
    let axis_span = if is_horiz {
        prev.width as i32
    } else {
        prev.height as i32
    };
    let safe_step = step_px.clamp(1, axis_span.max(1));
    let overlap_px = (axis_span - safe_step).clamp(0, axis_span.saturating_sub(1));
    guard.seams.push(ScrollSeamOffset {
        seam_index,
        from_frame_index: seam_index,
        to_frame_index: seam_index + 1,
        dx: if is_horiz { safe_step } else { 0 },
        dy: if is_horiz { 0 } else { safe_step },
        overlap_px,
        confidence: confidence.clamp(0.0, 1.0),
        trim_top_px,
        trim_bottom_px,
        frame_width: next_frame.width,
        frame_height: next_frame.height,
    });
    guard.total_bytes = guard.total_bytes.saturating_add(next_frame.rgba.len());
    guard.frames.push(next_frame);
}

fn record_vertical_seam_sample(session_id: &str, live_frame: RgbaFrame) {
    let Ok(mut guard) = rolling_seam_slot().lock() else {
        return;
    };
    if guard.session_id != session_id || guard.direction != "vertical" || guard.frames.is_empty() {
        let bytes = live_frame.rgba.len();
        guard.session_id = session_id.to_string();
        guard.direction = "vertical".to_string();
        guard.frames.clear();
        guard.seams.clear();
        guard.frames.push(live_frame);
        guard.total_bytes = bytes;
        return;
    }
    if guard.frames.len() >= MAX_ROLLING_SEAM_FRAMES
        || guard.total_bytes.saturating_add(live_frame.rgba.len()) > MAX_ROLLING_SEAM_BYTES
    {
        return;
    }
    let prev = &guard.frames[guard.frames.len() - 1];
    if prev.width != live_frame.width || prev.height != live_frame.height {
        return;
    }
    let matched = analyze_scroll_frame(
        &prev.rgba,
        &live_frame.rgba,
        live_frame.width,
        live_frame.height,
        8,
    );
    if matched.status_code != SCROLL_STATUS_MATCHED || matched.delta_y <= 0 {
        return;
    }
    let seam_index = guard.seams.len();
    let frame_h = live_frame.height as i32;
    let dy = matched.delta_y.clamp(1, frame_h.max(1));
    let overlap_px = (frame_h - dy).clamp(0, frame_h.saturating_sub(1));
    guard.seams.push(ScrollSeamOffset {
        seam_index,
        from_frame_index: seam_index,
        to_frame_index: seam_index + 1,
        dx: 0,
        dy,
        overlap_px,
        confidence: matched.confidence.clamp(0.0, 1.0),
        trim_top_px: matched.sticky_header_px,
        trim_bottom_px: matched.sticky_footer_px,
        frame_width: live_frame.width,
        frame_height: live_frame.height,
    });
    guard.total_bytes = guard.total_bytes.saturating_add(live_frame.rgba.len());
    guard.frames.push(live_frame);
}

fn estimate_seam_output_dims(state: &RollingScrollSeamState) -> (u32, u32) {
    let Some(first) = state.frames.first() else {
        return (0, 0);
    };
    let is_horiz = state.direction == "horizontal";
    if is_horiz {
        let mut total_w = first.width;
        for seam in &state.seams {
            let eff_overlap = seam
                .overlap_px
                .clamp(0, first.width.saturating_sub(1) as i32) as u32;
            let trim_a = seam.trim_bottom_px.min(first.width / 3);
            let trim_b = seam.trim_top_px.min(first.width / 3);
            let step = first
                .width
                .saturating_sub(eff_overlap)
                .saturating_sub(trim_a.min(first.width / 4))
                .saturating_sub(trim_b.min(first.width / 4))
                .max(1);
            total_w = total_w.saturating_add(step);
        }
        (total_w, first.height)
    } else {
        let mut total_h = first.height;
        for seam in &state.seams {
            let eff_overlap = seam
                .overlap_px
                .clamp(0, first.height.saturating_sub(1) as i32) as u32;
            let trim_a = seam.trim_bottom_px.min(first.height / 3);
            let trim_b = seam.trim_top_px.min(first.height / 3);
            let step = first
                .height
                .saturating_sub(eff_overlap)
                .saturating_sub(trim_a.min(first.height / 4))
                .saturating_sub(trim_b.min(first.height / 4))
                .max(1);
            total_h = total_h.saturating_add(step);
        }
        (first.width, total_h)
    }
}

fn snapshot_rolling_seam_state(state: &RollingScrollSeamState) -> ScrollSeamSessionSnapshot {
    let (est_w, est_h) = estimate_seam_output_dims(state);
    ScrollSeamSessionSnapshot {
        session_id: state.session_id.clone(),
        direction: if state.direction.is_empty() {
            "vertical".to_string()
        } else {
            state.direction.clone()
        },
        frame_count: state.frames.len(),
        seams: state.seams.clone(),
        estimated_output_width: est_w,
        estimated_output_height: est_h,
    }
}

/// Evaluates pixel alignment score (`0.0..=1.0`) along the seam junction between `frame_a` and `frame_b`.
#[allow(clippy::too_many_arguments)]
fn compute_seam_alignment_score(
    frame_a: &RgbaFrame,
    frame_b: &RgbaFrame,
    is_horiz: bool,
    overlap_px: u32,
    cross_shift: i32,
    trim_top_px: u32,
    trim_bottom_px: u32,
) -> f32 {
    let w = frame_a.width.min(frame_b.width) as usize;
    let h = frame_a.height.min(frame_b.height) as usize;
    if w < 4 || h < 4 {
        return 0.0;
    }

    let mut diff_acc = 0.0_f64;
    let mut samples = 0u64;

    if is_horiz {
        let trim_r = (trim_bottom_px as usize).min(w / 3);
        let trim_l = (trim_top_px as usize).min(w / 3);
        let col_a_end = w.saturating_sub(trim_r);
        let ov = (overlap_px as usize).min(col_a_end.saturating_sub(1));
        if ov < 2 {
            return 0.5;
        }
        let compare_cols = ov.min(24);
        let x_a_start = col_a_end.saturating_sub(compare_cols);
        let x_b_start = (trim_l + ov.saturating_sub(compare_cols)).min(w.saturating_sub(1));
        let y_step = (h / 48).max(1);
        for c in 0..compare_cols {
            let xa = x_a_start + c;
            let xb = x_b_start + c;
            if xa >= w || xb >= w {
                break;
            }
            let mut y = 0usize;
            while y < h {
                let yb = y as i32 + cross_shift;
                if yb >= 0 && (yb as usize) < h {
                    let oa = (y * frame_a.width as usize + xa) * 4;
                    let ob = (yb as usize * frame_b.width as usize + xb) * 4;
                    let dr = (i32::from(frame_a.rgba[oa]) - i32::from(frame_b.rgba[ob])).abs();
                    let dg =
                        (i32::from(frame_a.rgba[oa + 1]) - i32::from(frame_b.rgba[ob + 1])).abs();
                    let db =
                        (i32::from(frame_a.rgba[oa + 2]) - i32::from(frame_b.rgba[ob + 2])).abs();
                    diff_acc += f64::from(dr + dg + db) / 3.0;
                    samples += 1;
                }
                y += y_step;
            }
        }
    } else {
        let trim_bot = (trim_bottom_px as usize).min(h / 3);
        let trim_top = (trim_top_px as usize).min(h / 3);
        let row_a_end = h.saturating_sub(trim_bot);
        let ov = (overlap_px as usize).min(row_a_end.saturating_sub(1));
        if ov < 2 {
            return 0.5;
        }
        let compare_rows = ov.min(24);
        let y_a_start = row_a_end.saturating_sub(compare_rows);
        let y_b_start = (trim_top + ov.saturating_sub(compare_rows)).min(h.saturating_sub(1));
        let x_step = (w / 48).max(1);
        for r in 0..compare_rows {
            let ya = y_a_start + r;
            let yb = y_b_start + r;
            if ya >= h || yb >= h {
                break;
            }
            let mut x = 0usize;
            while x < w {
                let xb = x as i32 + cross_shift;
                if xb >= 0 && (xb as usize) < w {
                    let oa = (ya * frame_a.width as usize + x) * 4;
                    let ob = (yb * frame_b.width as usize + xb as usize) * 4;
                    let dr = (i32::from(frame_a.rgba[oa]) - i32::from(frame_b.rgba[ob])).abs();
                    let dg =
                        (i32::from(frame_a.rgba[oa + 1]) - i32::from(frame_b.rgba[ob + 1])).abs();
                    let db =
                        (i32::from(frame_a.rgba[oa + 2]) - i32::from(frame_b.rgba[ob + 2])).abs();
                    diff_acc += f64::from(dr + dg + db) / 3.0;
                    samples += 1;
                }
                x += x_step;
            }
        }
    }

    if samples == 0 {
        return 0.5;
    }
    let mad = diff_acc / (samples as f64);
    (1.0 - (mad / 64.0)).clamp(0.0, 1.0) as f32
}

/// Renders a live zoomed seam inspection preview combining up to 160px of `frame_a` right before
/// the cut line and up to 160px of `frame_b` right after the cut line, plus a subtle cyan dashed hairline.
pub fn build_seam_preview_rgba(
    frame_a: &RgbaFrame,
    frame_b: &RgbaFrame,
    direction: &str,
    adj: &ScrollSeamAdjustmentInput,
) -> Result<(RgbaFrame, u32, f32), String> {
    let is_horiz = direction.eq_ignore_ascii_case("horizontal");
    let w = frame_a.width.min(frame_b.width);
    let h = frame_a.height.min(frame_b.height);
    if w == 0 || h == 0 {
        return Err("拼接缝预览源帧无效".to_string());
    }

    if is_horiz {
        let trim_a = adj.trim_bottom_px.min(w / 3);
        let trim_b = adj.trim_top_px.min(w / 3);
        let a_end = w.saturating_sub(trim_a).max(1);
        let ov = adj.overlap_px.clamp(0, w.saturating_sub(1) as i32) as u32;
        let b_start = (trim_b.saturating_add(ov)).min(w.saturating_sub(1));
        let half_band = 160u32;
        let a_band_w = a_end.min(half_band).max(1);
        let a_src_x0 = a_end.saturating_sub(a_band_w);
        let b_band_w = w.saturating_sub(b_start).min(half_band).max(1);
        let out_w = a_band_w.saturating_add(b_band_w);
        let out_h = h;
        let mut out = vec![0u8; (out_w as usize) * (out_h as usize) * 4];

        for y in 0..out_h as usize {
            for lx in 0..a_band_w as usize {
                let src_x = a_src_x0 as usize + lx;
                let so = (y * frame_a.width as usize + src_x) * 4;
                let doff = (y * out_w as usize + lx) * 4;
                out[doff..doff + 4].copy_from_slice(&frame_a.rgba[so..so + 4]);
            }
            let src_y_b = (y as i32 + adj.dy).clamp(0, frame_b.height.saturating_sub(1) as i32) as usize;
            for lx in 0..b_band_w as usize {
                let src_x = (b_start as usize + lx).min(frame_b.width.saturating_sub(1) as usize);
                let so = (src_y_b * frame_b.width as usize + src_x) * 4;
                let doff = (y * out_w as usize + (a_band_w as usize + lx)) * 4;
                out[doff..doff + 4].copy_from_slice(&frame_b.rgba[so..so + 4]);
            }
            // Subtle dashed cyan seam hairline
            if (y / 4) % 2 == 0 {
                let line_x = a_band_w.min(out_w.saturating_sub(1)) as usize;
                let doff = (y * out_w as usize + line_x) * 4;
                out[doff] = 56;
                out[doff + 1] = 189;
                out[doff + 2] = 248;
                out[doff + 3] = 255;
            }
        }
        let score = compute_seam_alignment_score(
            frame_a,
            frame_b,
            true,
            ov,
            adj.dy,
            trim_b,
            trim_a,
        );
        let img = RgbaFrame::new(out_w, out_h, out).map_err(|e| e.to_string())?;
        Ok((img, a_band_w, score))
    } else {
        let trim_a = adj.trim_bottom_px.min(h / 3);
        let trim_b = adj.trim_top_px.min(h / 3);
        let a_end = h.saturating_sub(trim_a).max(1);
        let ov = adj.overlap_px.clamp(0, h.saturating_sub(1) as i32) as u32;
        let b_start = (trim_b.saturating_add(ov)).min(h.saturating_sub(1));
        let half_band = 160u32;
        let a_band_h = a_end.min(half_band).max(1);
        let a_src_y0 = a_end.saturating_sub(a_band_h);
        let b_band_h = h.saturating_sub(b_start).min(half_band).max(1);
        let out_w = w;
        let out_h = a_band_h.saturating_add(b_band_h);
        let mut out = vec![0u8; (out_w as usize) * (out_h as usize) * 4];

        for ly in 0..a_band_h as usize {
            let src_y = a_src_y0 as usize + ly;
            let src_off = src_y * (frame_a.width as usize) * 4;
            let dst_off = ly * (out_w as usize) * 4;
            out[dst_off..dst_off + (out_w as usize) * 4]
                .copy_from_slice(&frame_a.rgba[src_off..src_off + (out_w as usize) * 4]);
        }
        for ly in 0..b_band_h as usize {
            let src_y = (b_start as usize + ly).min(frame_b.height.saturating_sub(1) as usize);
            let dst_y = a_band_h as usize + ly;
            for x in 0..out_w as usize {
                let sx = (x as i32 + adj.dx).clamp(0, frame_b.width.saturating_sub(1) as i32) as usize;
                let so = (src_y * frame_b.width as usize + sx) * 4;
                let doff = (dst_y * out_w as usize + x) * 4;
                out[doff..doff + 4].copy_from_slice(&frame_b.rgba[so..so + 4]);
            }
        }
        // Subtle dashed cyan seam hairline
        let seam_y = a_band_h.min(out_h.saturating_sub(1)) as usize;
        for x in 0..out_w as usize {
            if (x / 4) % 2 == 0 {
                let doff = (seam_y * out_w as usize + x) * 4;
                out[doff] = 56;
                out[doff + 1] = 189;
                out[doff + 2] = 248;
                out[doff + 3] = 255;
            }
        }
        let score = compute_seam_alignment_score(
            frame_a,
            frame_b,
            false,
            ov,
            adj.dx,
            trim_b,
            trim_a,
        );
        let img = RgbaFrame::new(out_w, out_h, out).map_err(|e| e.to_string())?;
        Ok((img, a_band_h, score))
    }
}

/// Losslessly re-stitches retained raw scroll frames using user fine-tuned per-seam overlap,
/// cross-axis nudge `(dx, dy)`, and per-frame sticky header/footer trims.
pub fn compose_scroll_frames_with_seam_adjustments(
    frames: &[RgbaFrame],
    direction: &str,
    adjustments: &[ScrollSeamAdjustmentInput],
    max_span_px: u32,
) -> Result<RgbaFrame, String> {
    if frames.is_empty() {
        return Err("没有可重新拼接的原始帧".to_string());
    }
    if frames.len() == 1 {
        return Ok(frames[0].clone());
    }
    let is_horiz = direction.eq_ignore_ascii_case("horizontal");
    let cap_span = max_span_px.max(2_400);
    let base_w = frames[0].width;
    let base_h = frames[0].height;

    let mut adj_by_seam: HashMap<usize, &ScrollSeamAdjustmentInput> = HashMap::new();
    for a in adjustments {
        adj_by_seam.insert(a.seam_index, a);
    }

    if is_horiz {
        struct HorizSlice {
            frame_idx: usize,
            src_x0: u32,
            width: u32,
            dy: i32,
        }
        let mut slices: Vec<HorizSlice> = Vec::with_capacity(frames.len());
        let first_trim_right = adj_by_seam
            .get(&0)
            .map(|a| a.trim_bottom_px.min(base_w / 3))
            .unwrap_or(0);
        let first_w = base_w.saturating_sub(first_trim_right).max(1);
        slices.push(HorizSlice {
            frame_idx: 0,
            src_x0: 0,
            width: first_w,
            dy: 0,
        });
        let mut total_w = first_w;
        for (idx, f) in frames.iter().enumerate().skip(1) {
            let seam_idx = idx - 1;
            let adj_opt = adj_by_seam.get(&seam_idx).copied();
            let trim_left = adj_opt.map(|a| a.trim_top_px.min(f.width / 3)).unwrap_or(0);
            let trim_right = if idx + 1 < frames.len() {
                adj_by_seam
                    .get(&idx)
                    .map(|a| a.trim_bottom_px.min(f.width / 3))
                    .unwrap_or(0)
            } else {
                0
            };
            let ov = adj_opt
                .map(|a| a.overlap_px.clamp(0, f.width.saturating_sub(1) as i32) as u32)
                .unwrap_or(0);
            let src_x0 = trim_left.saturating_add(ov).min(f.width.saturating_sub(1));
            let avail_end = f.width.saturating_sub(trim_right).max(src_x0.saturating_add(1));
            let mut slice_w = avail_end.saturating_sub(src_x0);
            if total_w.saturating_add(slice_w) > cap_span {
                slice_w = cap_span.saturating_sub(total_w);
            }
            if slice_w == 0 {
                break;
            }
            slices.push(HorizSlice {
                frame_idx: idx,
                src_x0,
                width: slice_w,
                dy: adj_opt.map(|a| a.dy).unwrap_or(0),
            });
            total_w = total_w.saturating_add(slice_w);
        }

        let mut out = vec![0u8; (total_w as usize) * (base_h as usize) * 4];
        let mut dst_x = 0usize;
        for sl in slices {
            let f = &frames[sl.frame_idx];
            for y in 0..base_h as usize {
                let sy = (y as i32 + sl.dy).clamp(0, f.height.saturating_sub(1) as i32) as usize;
                for lx in 0..sl.width as usize {
                    let sx = (sl.src_x0 as usize + lx).min(f.width.saturating_sub(1) as usize);
                    let so = (sy * f.width as usize + sx) * 4;
                    let doff = (y * total_w as usize + (dst_x + lx)) * 4;
                    out[doff..doff + 4].copy_from_slice(&f.rgba[so..so + 4]);
                }
            }
            dst_x += sl.width as usize;
        }
        RgbaFrame::new(total_w, base_h, out).map_err(|e| e.to_string())
    } else {
        struct VertSlice {
            frame_idx: usize,
            src_y0: u32,
            height: u32,
            dx: i32,
        }
        let mut slices: Vec<VertSlice> = Vec::with_capacity(frames.len());
        let first_trim_bot = adj_by_seam
            .get(&0)
            .map(|a| a.trim_bottom_px.min(base_h / 3))
            .unwrap_or(0);
        let first_h = base_h.saturating_sub(first_trim_bot).max(1);
        slices.push(VertSlice {
            frame_idx: 0,
            src_y0: 0,
            height: first_h,
            dx: 0,
        });
        let mut total_h = first_h;
        for (idx, f) in frames.iter().enumerate().skip(1) {
            let seam_idx = idx - 1;
            let adj_opt = adj_by_seam.get(&seam_idx).copied();
            let trim_top = adj_opt.map(|a| a.trim_top_px.min(f.height / 3)).unwrap_or(0);
            let trim_bot = if idx + 1 < frames.len() {
                adj_by_seam
                    .get(&idx)
                    .map(|a| a.trim_bottom_px.min(f.height / 3))
                    .unwrap_or(0)
            } else {
                0
            };
            let ov = adj_opt
                .map(|a| a.overlap_px.clamp(0, f.height.saturating_sub(1) as i32) as u32)
                .unwrap_or(0);
            let src_y0 = trim_top.saturating_add(ov).min(f.height.saturating_sub(1));
            let avail_end = f.height.saturating_sub(trim_bot).max(src_y0.saturating_add(1));
            let mut slice_h = avail_end.saturating_sub(src_y0);
            if total_h.saturating_add(slice_h) > cap_span {
                slice_h = cap_span.saturating_sub(total_h);
            }
            if slice_h == 0 {
                break;
            }
            slices.push(VertSlice {
                frame_idx: idx,
                src_y0,
                height: slice_h,
                dx: adj_opt.map(|a| a.dx).unwrap_or(0),
            });
            total_h = total_h.saturating_add(slice_h);
        }

        let mut out = vec![0u8; (base_w as usize) * (total_h as usize) * 4];
        let mut dst_y = 0usize;
        for sl in slices {
            let f = &frames[sl.frame_idx];
            for ly in 0..sl.height as usize {
                let sy = (sl.src_y0 as usize + ly).min(f.height.saturating_sub(1) as usize);
                for x in 0..base_w as usize {
                    let sx = (x as i32 + sl.dx).clamp(0, f.width.saturating_sub(1) as i32) as usize;
                    let so = (sy * f.width as usize + sx) * 4;
                    let doff = ((dst_y + ly) * base_w as usize + x) * 4;
                    out[doff..doff + 4].copy_from_slice(&f.rgba[so..so + 4]);
                }
            }
            dst_y += sl.height as usize;
        }
        RgbaFrame::new(base_w, total_h, out).map_err(|e| e.to_string())
    }
}

/// Captures a live vertical scroll frame snapshot into the rolling seam session so manual or
/// auto scrolling sessions always have per-frame seam alignment data ready for fine-tuning.
#[tauri::command]
pub async fn capture_scroll_seam_snapshot(
    state: State<'_, AppState>,
) -> Result<ScrollSeamSessionSnapshot, String> {
    let (direction, disp_id, region) = {
        let coord = scroll_coordinator_slot()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        (coord.direction.clone(), coord.last_display_id, coord.last_region)
    };
    if direction == "horizontal" {
        return get_scroll_seam_frames(state).await;
    }
    let session_id = state
        .scroll_session
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|s| s.progress_snapshot().session_id))
        .unwrap_or_default();
    if !session_id.is_empty() && region.width >= 32 && region.height >= 32 {
        let sid = session_id.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || {
            if let Ok(live_frame) = capture_display_region(disp_id, region) {
                record_vertical_seam_sample(&sid, live_frame);
            }
        })
        .await;
    }
    let guard = rolling_seam_slot()
        .lock()
        .map_err(|_| "rolling seam lock poisoned".to_string())?;
    Ok(snapshot_rolling_seam_state(&guard))
}

/// Returns retained raw scroll frames metadata and detected seam offsets `(dx, dy, overlap_px, confidence)`.
#[tauri::command]
pub async fn get_scroll_seam_frames(
    state: State<'_, AppState>,
) -> Result<ScrollSeamSessionSnapshot, String> {
    let active_v_meta = state
        .scroll_session
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|s| s.progress_snapshot()));
    let (direction, disp_id, region) = {
        let coord = scroll_coordinator_slot()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        (coord.direction.clone(), coord.last_display_id, coord.last_region)
    };

    if direction != "horizontal" {
        if let Some(v_prog) = active_v_meta {
            let need_seed = rolling_seam_slot()
                .lock()
                .map(|g| g.session_id != v_prog.session_id || g.frames.is_empty())
                .unwrap_or(true);
            if need_seed && region.width >= 32 && region.height >= 32 {
                let sid = v_prog.session_id.clone();
                let _ = tauri::async_runtime::spawn_blocking(move || {
                    if let Ok(live_frame) = capture_display_region(disp_id, region) {
                        record_vertical_seam_sample(&sid, live_frame);
                    }
                })
                .await;
            }
        }
    }

    let guard = rolling_seam_slot()
        .lock()
        .map_err(|_| "rolling seam lock poisoned".to_string())?;
    Ok(snapshot_rolling_seam_state(&guard))
}

/// Renders a live seam alignment preview for seam `k -> k+1` after nudging overlap/cross-axis/sticky trims.
#[tauri::command]
pub async fn preview_scroll_seam_adjustment(
    state: State<'_, AppState>,
    adjustment: ScrollSeamAdjustmentInput,
) -> Result<ScrollSeamPreviewResult, String> {
    let (frame_a, frame_b, direction, prev_preview_id) = {
        let mut guard = rolling_seam_slot()
            .lock()
            .map_err(|_| "rolling seam lock poisoned".to_string())?;
        if adjustment.seam_index + 1 >= guard.frames.len() {
            return Err("指定的拼接缝索引超出当前已采集帧范围".to_string());
        }
        if let Some(seam) = guard.seams.get_mut(adjustment.seam_index) {
            seam.dx = adjustment.dx;
            seam.dy = adjustment.dy;
            seam.overlap_px = adjustment.overlap_px;
            seam.trim_top_px = adjustment.trim_top_px;
            seam.trim_bottom_px = adjustment.trim_bottom_px;
        }
        (
            guard.frames[adjustment.seam_index].clone(),
            guard.frames[adjustment.seam_index + 1].clone(),
            guard.direction.clone(),
            guard.last_preview_frame_id.clone(),
        )
    };

    let adj_bg = adjustment.clone();
    let dir_bg = direction.clone();
    let (preview_img, seam_line_pos_px, alignment_score) = tauri::async_runtime::spawn_blocking(
        move || build_seam_preview_rgba(&frame_a, &frame_b, &dir_bg, &adj_bg),
    )
    .await
    .map_err(|e| format!("渲染拼接缝预览线程异常: {e}"))??;

    let preview_width = preview_img.width;
    let preview_height = preview_img.height;
    let (preview_frame_id, entry) = {
        let mut store = state
            .frames
            .lock()
            .map_err(|_| "frames lock poisoned".to_string())?;
        if let Some(old_id) = prev_preview_id.as_deref() {
            store.remove(old_id);
        }
        store.insert_and_get_entry(preview_img, "seam_prev")
    };
    if let Ok(mut guard) = rolling_seam_slot().lock() {
        guard.last_preview_frame_id = Some(preview_frame_id.clone());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let _ = entry.encoded_png();
    });

    Ok(ScrollSeamPreviewResult {
        seam_index: adjustment.seam_index,
        preview_frame_id,
        preview_width,
        preview_height,
        seam_line_pos_px,
        alignment_score,
        direction,
        overlap_px: adjustment.overlap_px,
        dx: adjustment.dx,
        dy: adjustment.dy,
        trim_top_px: adjustment.trim_top_px,
        trim_bottom_px: adjustment.trim_bottom_px,
    })
}

/// Commits the user's fine-tuned seam adjustments, runs lossless full re-stitching, closes the
/// active scrolling session cleanly, and executes `"copy" | "save" | "pin" | "annotate"`.
#[tauri::command]
pub async fn commit_scroll_seam_stitch(
    app: AppHandle,
    state: State<'_, AppState>,
    adjustments: Vec<ScrollSeamAdjustmentInput>,
    action: String,
    target_path: Option<String>,
) -> Result<CaptureActionResponse, String> {
    stop_external_scroll_driver_internal();

    let (frames, direction, max_span, old_preview_id) = {
        let mut guard = rolling_seam_slot()
            .lock()
            .map_err(|_| "rolling seam lock poisoned".to_string())?;
        if guard.frames.is_empty() {
            return Err("当前没有可用于精调拼接的滚动帧，请先滚动采集内容".to_string());
        }
        let max_s = scroll_coordinator_slot()
            .lock()
            .map(|c| c.last_max_span.max(DEFAULT_MAX_SCROLL_HEIGHT_PX))
            .unwrap_or(DEFAULT_MAX_SCROLL_HEIGHT_PX);
        (
            guard.frames.clone(),
            guard.direction.clone(),
            max_s,
            guard.last_preview_frame_id.take(),
        )
    };

    if let Some(old_pid) = old_preview_id {
        if let Ok(mut store) = state.frames.lock() {
            store.remove(&old_pid);
        }
    }

    // Cancel any active background capture threads before presenting the stitched result.
    let taken_h = scroll_coordinator_slot()
        .lock()
        .ok()
        .and_then(|mut c| c.horizontal_session.take());
    if let Some(h_sess) = taken_h {
        let _ = tauri::async_runtime::spawn_blocking(move || h_sess.cancel()).await;
    }
    let taken_v = state
        .scroll_session
        .lock()
        .ok()
        .and_then(|mut g| g.take());
    if let Some(v_sess) = taken_v {
        let _ = tauri::async_runtime::spawn_blocking(move || v_sess.cancel()).await;
    }

    windows::hide_scroll_hud(&app);
    windows::hide_recording_border(&app);
    let _ = app.emit("scroll-hud-updated", true);

    let dir_bg = direction.clone();
    let stitched = tauri::async_runtime::spawn_blocking(move || {
        compose_scroll_frames_with_seam_adjustments(&frames, &dir_bg, &adjustments, max_span)
    })
    .await
    .map_err(|e| format!("无损重拼长截图线程异常: {e}"))??;

    windows::restore_pins_after_scroll(&app);

    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
    let frame_arc = Arc::new(stitched);
    let app_hist = app.clone();
    let frame_hist = Arc::clone(&frame_arc);
    let hist_label = if direction == "horizontal" {
        "精调横向宽表长图"
    } else {
        "精调滚动长截图"
    };
    tauri::async_runtime::spawn_blocking(move || {
        let st = app_hist.state::<AppState>();
        st.save_capture_to_history_if_enabled(
            &frame_hist,
            &format!("{hist_label} ({}×{})", frame_hist.width, frame_hist.height),
            CaptureHistoryKind::LongScreenshot,
            "",
        );
        st.increment_completed_capture_count();
        let _ = app_hist.emit("history-updated", true);
    });

    let act = action.trim().to_ascii_lowercase();
    match act.as_str() {
        "annotate" => {
            let cap_session = open_frame_in_reannotate_overlay_async(
                &app,
                &state,
                (*frame_arc).clone(),
                "scroll_seam",
                None,
            )
            .await?;
            Ok(CaptureActionResponse {
                action: "annotate".to_string(),
                success: true,
                saved_path: String::new(),
                frame_id: cap_session.frame_id,
                message: "已在标注画布中打开精调重拼长图".to_string(),
                pin_meta: None,
            })
        }
        "pin" => {
            let (w, h) = (frame_arc.width, frame_arc.height);
            let (frame_id, entry) = {
                let mut store = state
                    .frames
                    .lock()
                    .map_err(|_| "frames lock poisoned".to_string())?;
                let (fid, ent) = store.insert_and_get_entry((*frame_arc).clone(), "scroll_seam_pin");
                store.mark_pinned(&fid);
                (fid, ent)
            };
            tauri::async_runtime::spawn_blocking(move || {
                let _ = entry.encoded_png();
            });
            let meta = crate::commands::pin::create_and_open_pin(
                &app,
                &state,
                frame_id.clone(),
                w,
                h,
                None,
                false,
                None,
            )?;
            if settings.auto_copy_after_capture {
                let frame_copy = Arc::clone(&frame_arc);
                let _ = tauri::async_runtime::spawn_blocking(move || {
                    let _ = copy_rgba_to_clipboard(&frame_copy);
                })
                .await;
            }
            Ok(CaptureActionResponse {
                action: "pin".to_string(),
                success: true,
                saved_path: String::new(),
                frame_id,
                message: "精调重拼长图已置顶贴图".to_string(),
                pin_meta: Some(meta),
            })
        }
        "save" => {
            let frame_save = Arc::clone(&frame_arc);
            let auto_copy = settings.auto_copy_after_capture;
            let default_dir = state.effective_images_dir();
            let saved = tauri::async_runtime::spawn_blocking(move || {
                let path = save_frame_with_policy(
                    &frame_save,
                    "ScrollSeam",
                    &settings,
                    target_path.as_deref(),
                    &default_dir,
                )?;
                if auto_copy {
                    let _ = copy_rgba_to_clipboard(&frame_save);
                }
                Ok::<String, String>(path)
            })
            .await
            .map_err(|e| format!("保存精调长图线程异常: {e}"))??;
            Ok(CaptureActionResponse {
                action: "save".to_string(),
                success: true,
                saved_path: saved.clone(),
                frame_id: String::new(),
                message: format!("精调重拼长图已保存至 {saved}"),
                pin_meta: None,
            })
        }
        _ => {
            let frame_copy = Arc::clone(&frame_arc);
            tauri::async_runtime::spawn_blocking(move || {
                copy_rgba_to_clipboard(&frame_copy).map_err(|e| format!("复制精调长图失败: {e}"))
            })
            .await
            .map_err(|e| format!("复制精调长图线程异常: {e}"))??;
            windows::maybe_show_tray_toast(
                &app,
                &state,
                "精调重拼长图已完成",
                "无损重拼结果已复制到系统剪贴板",
                "success",
            );
            Ok(CaptureActionResponse {
                action: "copy".to_string(),
                success: true,
                saved_path: String::new(),
                frame_id: String::new(),
                message: "精调重拼长图已复制到剪贴板".to_string(),
                pin_meta: None,
            })
        }
    }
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

    #[test]
    fn transpose_90_ccw_and_cw_roundtrip_and_stitch_horizontal_wide_table() {
        let w = 120u32;
        let h = 48u32;
        let total_w = 200u32;
        let mut full_table = vec![0u8; (total_w * h * 4) as usize];
        for y in 0..h {
            for x in 0..total_w {
                let off = ((y * total_w + x) * 4) as usize;
                full_table[off] = ((x * 7 + y * 3) & 0xFF) as u8;
                full_table[off + 1] = ((x * 13 + y * 11) & 0xFF) as u8;
                full_table[off + 2] = ((x * 5 + y * 17) & 0xFF) as u8;
                full_table[off + 3] = 255;
            }
        }

        let slice_cols = |x0: u32| -> RgbaFrame {
            let mut buf = vec![0u8; (w * h * 4) as usize];
            for y in 0..h {
                for x in 0..w {
                    let src_off = ((y * total_w + (x0 + x)) * 4) as usize;
                    let dst_off = ((y * w + x) * 4) as usize;
                    buf[dst_off..dst_off + 4].copy_from_slice(&full_table[src_off..src_off + 4]);
                }
            }
            RgbaFrame::new(w, h, buf).expect("valid table slice")
        };

        let f0 = slice_cols(0);
        let ccw0 = transpose_rgba_90_ccw(&f0).expect("90 ccw");
        assert_eq!((ccw0.width, ccw0.height), (h, w));
        let back0 = transpose_rgba_90_cw(&ccw0).expect("90 cw");
        assert_eq!((back0.width, back0.height), (w, h));
        assert_eq!(back0.rgba, f0.rgba);

        let f1 = slice_cols(40);
        let f2 = slice_cols(80);
        let ccw1 = transpose_rgba_90_ccw(&f1).expect("ccw1");
        let ccw2 = transpose_rgba_90_ccw(&f2).expect("ccw2");

        let m1 = analyze_scroll_frame(&ccw1.rgba, &ccw0.rgba, ccw1.width, ccw1.height, 8);
        assert_eq!(m1.status_code, SCROLL_STATUS_MATCHED);
        assert_eq!(m1.delta_y, 40);

        let m2 = analyze_scroll_frame(&ccw2.rgba, &ccw1.rgba, ccw2.width, ccw2.height, 8);
        assert_eq!(m2.status_code, SCROLL_STATUS_MATCHED);
        assert_eq!(m2.delta_y, 40);

        let list = vec![
            (ccw0, 0),
            (ccw1, m1.delta_y as u32),
            (ccw2, m2.delta_y as u32),
        ];
        let stitched = compose_horizontal_ccw_frames(
            &list,
            HorizontalTransposePolarity::RightwardLtr,
            0,
            0,
            4000,
        )
        .expect("panoramic wide table");
        assert_eq!((stitched.width, stitched.height), (total_w, h));
        assert_eq!(stitched.rgba, full_table);
    }

    #[test]
    fn isolated_window_alpha_shadow_keeps_outer_corners_transparent_and_adds_gaussian_halo() {
        let mut src_rgba = vec![0u8; 64 * 48 * 4];
        for px in src_rgba.as_chunks_mut::<4>().0 {
            *px = [240, 245, 250, 255];
        }
        let src = RgbaFrame::new(64, 48, src_rgba).expect("window frame");
        let out = render_isolated_window_alpha_shadow(&src, 10, 32, 12.0).expect("shadowed window");
        assert_eq!((out.width, out.height), (128, 112));
        // Outer perimeter pixel is 100% transparent rgba(0, 0, 0, 0)
        assert_eq!(&out.rgba[0..4], &[0, 0, 0, 0]);
        // Pixel right below the bottom edge of the window carries smooth translucent shadow alpha
        let shadow_y = 32 + 48 + 6;
        let shadow_x = 32 + 32;
        let shadow_alpha = out.rgba[((shadow_y * 128 + shadow_x) * 4 + 3) as usize];
        assert!(
            shadow_alpha > 15 && shadow_alpha < 210,
            "expected smooth translucent Gaussian shadow alpha, got {shadow_alpha}"
        );
        // Center of window remains crisp opaque
        let center_idx = (((32 + 24) * 128 + (32 + 32)) * 4) as usize;
        assert_eq!(&out.rgba[center_idx..center_idx + 4], &[240, 245, 250, 255]);
    }

    #[test]
    fn sanitize_annotation_project_key_blocks_traversal_and_normalizes_paths() {
        let k1 = sanitize_annotation_project_key("../../etc/passwd");
        assert!(k1.starts_with("prj_"));
        assert!(!k1.contains('.'));
        assert!(!k1.contains('/'));
        assert_eq!(sanitize_annotation_project_key("hist_abc_123"), "hist_abc_123");
    }

    #[test]
    fn virtual_desktop_union_bounds_spans_negative_and_positive_monitors() {
        let displays = vec![
            DisplayTargetInfo {
                display_id: 1,
                name: "Left".to_string(),
                x: -1920,
                y: -120,
                width_px: 1920,
                height_px: 1080,
                scale_factor: 1.0,
                is_default: false,
            },
            DisplayTargetInfo {
                display_id: 2,
                name: "Primary".to_string(),
                x: 0,
                y: 0,
                width_px: 2560,
                height_px: 1440,
                scale_factor: 1.25,
                is_default: true,
            },
        ];
        assert_eq!(
            compute_virtual_desktop_union_bounds(&displays),
            Some((-1920, -120, 4480, 1560))
        );
        assert_eq!(compute_virtual_desktop_union_bounds(&[]), None);
    }

    #[test]
    fn seam_adjustment_re_stitches_vertical_and_horizontal_frames_losslessly() {
        let w = 40u32;
        let h = 60u32;
        let mut f0_buf = vec![0u8; (w * h * 4) as usize];
        let mut f1_buf = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let off = ((y * w + x) * 4) as usize;
                f0_buf[off] = (y as u8).saturating_mul(3);
                f0_buf[off + 1] = 80;
                f0_buf[off + 2] = 160;
                f0_buf[off + 3] = 255;

                // Shift f1 down by 30 rows (overlap = 30px)
                let world_y = y + 30;
                f1_buf[off] = (world_y as u8).saturating_mul(3);
                f1_buf[off + 1] = 80;
                f1_buf[off + 2] = 160;
                f1_buf[off + 3] = 255;
            }
        }
        let f0 = RgbaFrame::new(w, h, f0_buf).expect("f0");
        let f1 = RgbaFrame::new(w, h, f1_buf).expect("f1");
        let adj = ScrollSeamAdjustmentInput {
            seam_index: 0,
            dx: 0,
            dy: 30,
            overlap_px: 30,
            trim_top_px: 0,
            trim_bottom_px: 0,
        };
        let (preview, seam_y, score) =
            build_seam_preview_rgba(&f0, &f1, "vertical", &adj).expect("preview");
        assert_eq!(preview.width, w);
        assert_eq!(seam_y, 60);
        assert!(score > 0.95, "expected near-perfect alignment score, got {score}");

        let stitched = compose_scroll_frames_with_seam_adjustments(
            &[f0, f1],
            "vertical",
            &[adj],
            2400,
        )
        .expect("re-stitch");
        assert_eq!((stitched.width, stitched.height), (w, 90));
    }
}
