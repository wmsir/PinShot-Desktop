use crate::commands::capture::{
    open_frame_in_reannotate_overlay_async, save_frame_with_policy, CaptureActionResponse,
};
use crate::commands::pin::create_and_open_pin;
use crate::state::{ActiveScrollSession, AppState};
use crate::windows;
use pinshot_core::{
    build_default_studio_project, export_srt_captions as core_export_srt_captions,
    format_export_file_name, generate_auto_zoom_segments,
    parse_srt_captions as core_parse_srt_captions, AudioInputDeviceInfo, AudioLevelPayload,
    CameraBubbleConfig, CaptureHistoryItem, CaptureHistoryKind, DisplayTargetInfo,
    FfmpegDetectedCandidate, FfmpegDownloadGuide, FfmpegDownloadProgress, FfmpegPluginStatus,
    GifRecordingConfig, GifRecordingState, GifRecordingStatus, ImageUploadProvider, ProFeatureKey,
    RecordableWindowInfo, RecordingConfig, RecordingMarker, RecordingState, RecordingStatus,
    RecordingTargetKind, RecordingTelemetrySidecar, RecordingWorkflowMode, RectArea,
    ScrollStitchProgress, StudioCaptionCue, StudioExportFormat, StudioExportRequest,
    StudioExportResult, StudioZoomSegment, VideoExportSession, VideoSegmentRequest,
    VideoStudioProject, VideoTranscodeProfile, VideoTrimSpeedRequest, APP_VERSION,
};
use pinshot_media::{
    current_official_ffmpeg_download_plan, parse_sha256_text, studio_project_path,
    telemetry_sidecar_path,
};
use pinshot_platform::desktop_env::{RecordingDndGuard, TempCleanWallpaperGuard};
use pinshot_platform::{
    copy_file_to_dir, copy_rgba_to_clipboard, copy_text_to_clipboard, decode_image_file,
    encode_rgba_png_fast, get_cursor_position_physical, list_displays,
    list_recordable_windows as platform_list_windows, now_epoch_ms, select_display_for_cursor,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

struct ActiveRecordingEnvGuards {
    _dnd: RecordingDndGuard,
    _wallpaper: TempCleanWallpaperGuard,
}

static RECORDING_ENV_GUARDS: OnceLock<Mutex<Option<ActiveRecordingEnvGuards>>> = OnceLock::new();

fn recording_env_slot() -> &'static Mutex<Option<ActiveRecordingEnvGuards>> {
    RECORDING_ENV_GUARDS.get_or_init(|| Mutex::new(None))
}

fn engage_recording_env_guards(state: &AppState) {
    let (dnd_enabled, wp_enabled, wp_color) = state
        .settings
        .lock()
        .map(|s| {
            (
                s.auto_enable_dnd_on_record,
                s.auto_clean_wallpaper_on_capture,
                s.clean_wallpaper_color.clone(),
            )
        })
        .unwrap_or((false, false, "#0F172A".to_string()));
    if !dnd_enabled && !wp_enabled {
        return;
    }
    let cache_dir = state.app_data_dir.join("cache");
    let guards = ActiveRecordingEnvGuards {
        _dnd: RecordingDndGuard::engage(dnd_enabled),
        _wallpaper: TempCleanWallpaperGuard::engage(wp_enabled, &wp_color, &cache_dir),
    };
    if let Ok(mut slot) = recording_env_slot().lock() {
        *slot = Some(guards);
    }
}

fn release_recording_env_guards() {
    if let Ok(mut slot) = recording_env_slot().lock() {
        let _ = slot.take();
    }
}

pub(crate) async fn ensure_pro_or_paywall_async(
    app: &AppHandle,
    state: &AppState,
    feature: ProFeatureKey,
    label: &str,
) -> Result<(), String> {
    let app_check = app.clone();
    let unlocked = tauri::async_runtime::spawn_blocking(move || {
        app_check
            .state::<AppState>()
            .is_pro_feature_unlocked(feature)
    })
    .await
    .map_err(|e| format!("校验授权状态失败: {e}"))?;
    if unlocked {
        return Ok(());
    }
    let app_pw = app.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        app_pw.state::<AppState>().track_paywall_view(Some(feature));
    })
    .await;
    if let Ok(mut trig) = state.active_paywall_trigger.lock() {
        *trig = Some(feature);
    }
    let _ = windows::open_paywall_window(app);
    Err(format!("{label}为 Pro 专业版功能，请开启免费试用或升级"))
}

async fn ensure_pin_cap_or_paywall_async(app: &AppHandle, state: &AppState) -> Result<(), String> {
    let app_check = app.clone();
    let unlocked = tauri::async_runtime::spawn_blocking(move || {
        app_check
            .state::<AppState>()
            .is_pro_feature_unlocked(ProFeatureKey::UnlimitedPin)
    })
    .await
    .map_err(|e| format!("校验贴图授权失败: {e}"))?;
    if unlocked {
        return Ok(());
    }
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
    let _ = windows::open_paywall_window(app);
    Err("免费版同时支持 5 张置顶贴图，升级专业版可解锁不限张数贴图".to_string())
}

fn resolve_display_and_all(display_id: Option<u32>) -> (DisplayTargetInfo, Vec<DisplayTargetInfo>) {
    let displays = list_displays().unwrap_or_default();
    let matched = display_id
        .and_then(|id| displays.iter().find(|d| d.display_id == id))
        .or_else(|| {
            let cursor = get_cursor_position_physical();
            select_display_for_cursor(&displays, cursor)
                .and_then(|cid| displays.iter().find(|d| d.display_id == cid))
        })
        .or_else(|| displays.iter().find(|d| d.is_default))
        .or_else(|| displays.first())
        .cloned()
        .unwrap_or(DisplayTargetInfo {
            display_id: display_id.unwrap_or(0),
            name: "Primary".to_string(),
            x: 0,
            y: 0,
            width_px: 1920,
            height_px: 1080,
            scale_factor: 1.0,
            is_default: true,
        });
    (matched, displays)
}

fn spawn_recording_vu_emitter(app: &AppHandle, state: &AppState) {
    state.stop_recording_vu_emitter();
    let stop_flag = Arc::new(AtomicBool::new(false));
    if let Ok(mut guard) = state.recording_vu_stop.lock() {
        *guard = Some(Arc::clone(&stop_flag));
    }
    let app_clone = app.clone();
    thread::spawn(move || {
        while !stop_flag.load(Ordering::SeqCst) {
            thread::sleep(Duration::from_millis(83));
            if stop_flag.load(Ordering::SeqCst) {
                break;
            }
            // Skip VU meter IPC emissions while the recorder bar is hidden (silent background mode).
            let bar_visible = app_clone
                .get_webview_window(windows::WINDOW_RECORDER_BAR)
                .and_then(|w| w.is_visible().ok())
                .unwrap_or(false);
            if !bar_visible {
                let still_active = app_clone
                    .try_state::<AppState>()
                    .and_then(|st| st.video_recorder.lock().ok().map(|g| g.is_some()))
                    .unwrap_or(false);
                if !still_active {
                    break;
                }
                continue;
            }
            let sample = app_clone.try_state::<AppState>().and_then(|st| {
                let guard = st.video_recorder.lock().ok()?;
                let rec = guard.as_ref()?;
                let (mic_level, system_level) = rec.get_audio_levels();
                let muted = rec.is_mic_muted();
                Some(AudioLevelPayload {
                    mic_level,
                    system_level,
                    muted,
                })
            });
            match sample {
                Some(payload) => {
                    // ~12 Hz: send only to the recorder bar (the sole listener) instead of
                    // waking every open webview with an IPC message.
                    let _ = app_clone.emit_to(
                        windows::WINDOW_RECORDER_BAR,
                        "recording-audio-level",
                        &payload,
                    );
                }
                None => break,
            }
        }
    });
}

// --- Audio Input Enumeration & Live Mic Mute ---

#[tauri::command]
pub async fn list_audio_input_devices(app: AppHandle) -> Result<Vec<AudioInputDeviceInfo>, String> {
    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        app_bg
            .state::<AppState>()
            .media_manager
            .list_audio_input_devices()
    })
    .await
    .map_err(|e| format!("枚举音频设备线程异常: {e}"))
}

#[tauri::command]
pub fn set_recording_mic_muted(
    app: AppHandle,
    state: State<'_, AppState>,
    muted: bool,
) -> Result<bool, String> {
    let guard = state
        .video_recorder
        .lock()
        .map_err(|_| "video_recorder lock poisoned".to_string())?;
    let rec = guard
        .as_ref()
        .ok_or_else(|| "当前没有正在进行的录屏会话".to_string())?;
    rec.set_mic_muted(muted);
    let (mic_level, system_level) = rec.get_audio_levels();
    drop(guard);
    let _ = app.emit(
        "recording-audio-level",
        &AudioLevelPayload {
            mic_level,
            system_level,
            muted,
        },
    );
    windows::sync_recording_border_menu_state(&app, Some("mp4"));
    Ok(muted)
}

// --- Scroll Stitch (Auto-Scroll + Guided Fallback) ---

#[tauri::command]
pub async fn start_scroll_capture(
    app: AppHandle,
    state: State<'_, AppState>,
    region: RectArea,
    display_id: Option<u32>,
    auto_scroll: Option<bool>,
) -> Result<ScrollStitchProgress, String> {
    ensure_pro_or_paywall_async(&app, &state, ProFeatureKey::LongScreenshot, "滚动长截图").await?;

    let _ = windows::hide_windows_for_screen_capture(&app);
    let _ = app.emit("capture-session-cleared", true);
    windows::hide_pins_for_scroll(&app);
    windows::wait_for_compositor_after_hide(true).await;
    let max_h = state
        .settings
        .lock()
        .map(|s| s.max_scroll_height_px)
        .unwrap_or(16000);
    let frames_store = Arc::clone(&state.frames);

    let start_res = tauri::async_runtime::spawn_blocking(move || {
        let (target_display, all_displays) = resolve_display_and_all(display_id);
        let locked_display_id = if all_displays.is_empty() {
            display_id
        } else {
            Some(target_display.display_id)
        };
        let session = ActiveScrollSession::start(
            locked_display_id,
            target_display.x,
            target_display.y,
            target_display.scale_factor,
            region,
            max_h,
            auto_scroll.unwrap_or(true),
            frames_store,
        )?;
        let progress = session.progress_snapshot();
        Ok::<_, String>((session, progress, target_display, all_displays))
    })
    .await;

    let (session, progress, target_display, all_displays) = match start_res {
        Ok(Ok(data)) => data,
        Ok(Err(err)) => {
            windows::restore_pins_after_scroll(&app);
            return Err(err);
        }
        Err(err) => {
            windows::restore_pins_after_scroll(&app);
            return Err(format!("启动长截图线程异常: {err}"));
        }
    };

    let prev_session = state
        .scroll_session
        .lock()
        .ok()
        .and_then(|mut guard| guard.replace(session));
    if let Some(prev) = prev_session {
        tauri::async_runtime::spawn_blocking(move || prev.cancel());
    }
    if windows::is_fullscreen_capture_region(region, &target_display) {
        windows::hide_recording_border(&app);
    } else {
        let _ = windows::show_recording_border(
            &app,
            target_display.x,
            target_display.y,
            region,
            target_display.scale_factor,
            "scroll",
        );
    }
    if let Err(err) =
        windows::open_scroll_hud_for_region(&app, region, &target_display, &all_displays)
    {
        let taken = state
            .scroll_session
            .lock()
            .ok()
            .and_then(|mut guard| guard.take());
        if let Some(sess) = taken {
            let _ = tauri::async_runtime::spawn_blocking(move || sess.cancel()).await;
        }
        windows::hide_recording_border(&app);
        windows::restore_pins_after_scroll(&app);
        return Err(err);
    }
    Ok(progress)
}

/// Polled by its HUD a few times a second; async so the poll never queues on the UI thread.
#[tauri::command]
pub async fn get_scroll_progress(
    state: State<'_, AppState>,
) -> Result<ScrollStitchProgress, String> {
    let guard = state
        .scroll_session
        .lock()
        .map_err(|_| "scroll_session lock poisoned".to_string())?;
    Ok(guard
        .as_ref()
        .map(ActiveScrollSession::progress_snapshot)
        .unwrap_or_default())
}

#[tauri::command]
pub fn toggle_scroll_auto(
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<ScrollStitchProgress, String> {
    let guard = state
        .scroll_session
        .lock()
        .map_err(|_| "scroll_session lock poisoned".to_string())?;
    let session = guard
        .as_ref()
        .ok_or_else(|| "当前没有正在进行的长截图会话".to_string())?;
    Ok(session.set_auto_scroll(enabled))
}

#[tauri::command]
pub async fn finish_scroll_capture(
    app: AppHandle,
    state: State<'_, AppState>,
    action: String,
    target_path: Option<String>,
) -> Result<CaptureActionResponse, String> {
    let had_session = state.is_scroll_capture_active();
    let result = finish_scroll_capture_inner(app.clone(), state, action, target_path).await;
    if let Err(err) = &result {
        // The scroll HUD is hidden before stitching starts, so without this the user would see
        // the long screenshot silently vanish when stitching, saving or copying fails.
        if had_session {
            let st = app.state::<AppState>();
            windows::show_action_result_toast(&app, &st, "长截图未完成", err, "warning");
        }
    }
    result
}

async fn finish_scroll_capture_inner(
    app: AppHandle,
    state: State<'_, AppState>,
    action: String,
    target_path: Option<String>,
) -> Result<CaptureActionResponse, String> {
    let session = state
        .scroll_session
        .lock()
        .map_err(|_| "scroll_session lock poisoned".to_string())?
        .take()
        .ok_or_else(|| "当前没有可完成的长截图会话".to_string())?;

    windows::hide_scroll_hud(&app);
    windows::hide_recording_border(&app);
    let _ = app.emit("scroll-hud-updated", true);
    let compose_res =
        tauri::async_runtime::spawn_blocking(move || session.finish_and_compose()).await;
    windows::restore_pins_after_scroll(&app);
    let (frame, _prog) = compose_res.map_err(|e| format!("拼接长截图线程异常: {e}"))??;

    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
    let frame_arc = Arc::new(frame);
    let app_hist = app.clone();
    let frame_hist = Arc::clone(&frame_arc);
    tauri::async_runtime::spawn_blocking(move || {
        let st = app_hist.state::<AppState>();
        st.save_capture_to_history_if_enabled(
            &frame_hist,
            &format!("滚动长截图 ({}×{})", frame_hist.width, frame_hist.height),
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
                "scroll_edit",
                None,
            )
            .await?;
            Ok(CaptureActionResponse {
                action: "annotate".to_string(),
                success: true,
                saved_path: String::new(),
                frame_id: cap_session.frame_id,
                message: "已在标注画布中打开长截图".to_string(),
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
                let (fid, ent) = store.insert_and_get_entry((*frame_arc).clone(), "scroll_pin");
                store.mark_pinned(&fid);
                (fid, ent)
            };
            tauri::async_runtime::spawn_blocking(move || {
                let _ = entry.encoded_png();
            });
            let meta =
                create_and_open_pin(&app, &state, frame_id.clone(), w, h, None, false, None)?;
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
                message: "长截图已置顶贴图".to_string(),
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
                    "Scroll",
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
            .map_err(|e| format!("保存长截图线程异常: {e}"))??;
            Ok(CaptureActionResponse {
                action: "save".to_string(),
                success: true,
                saved_path: saved.clone(),
                frame_id: String::new(),
                message: format!("长截图已保存至 {saved}"),
                pin_meta: None,
            })
        }
        _ => {
            let frame_copy = Arc::clone(&frame_arc);
            tauri::async_runtime::spawn_blocking(move || {
                copy_rgba_to_clipboard(&frame_copy).map_err(|e| format!("复制长截图失败: {e}"))
            })
            .await
            .map_err(|e| format!("复制长截图线程异常: {e}"))??;
            windows::maybe_show_tray_toast(
                &app,
                &state,
                "滚动长截图已完成",
                "已复制到系统剪贴板",
                "success",
            );
            Ok(CaptureActionResponse {
                action: "copy".to_string(),
                success: true,
                saved_path: String::new(),
                frame_id: String::new(),
                message: "长截图已复制到系统剪贴板".to_string(),
                pin_meta: None,
            })
        }
    }
}

#[tauri::command]
pub async fn cancel_scroll_capture(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let taken = state
        .scroll_session
        .lock()
        .ok()
        .and_then(|mut guard| guard.take());
    if let Some(session) = taken {
        let _ = tauri::async_runtime::spawn_blocking(move || session.cancel()).await;
    }
    windows::hide_scroll_hud(&app);
    windows::hide_recording_border(&app);
    windows::restore_pins_after_scroll(&app);
    let _ = app.emit("scroll-hud-updated", true);
    Ok(())
}

// --- Cross-Platform Zero-FFmpeg Region GIF Recorder ---

fn restore_self_window_exclusion_if_idle(app: &AppHandle, state: &AppState) {
    let video_active = state
        .video_recorder
        .lock()
        .ok()
        .is_some_and(|g| g.is_some());
    let gif_active = state.gif_recorder.lock().ok().is_some_and(|g| g.is_some());
    if !video_active && !gif_active {
        state.exclude_self_active.store(false, Ordering::SeqCst);
        let _ = windows::set_self_windows_excluded_for_recording(app, false);
    }
}

#[tauri::command]
pub async fn start_gif_recording(
    app: AppHandle,
    state: State<'_, AppState>,
    region: RectArea,
    display_id: Option<u32>,
    config: Option<GifRecordingConfig>,
) -> Result<GifRecordingState, String> {
    ensure_pro_or_paywall_async(&app, &state, ProFeatureKey::ScreenRecord, "区域 GIF 录制").await?;
    let _ = windows::hide_windows_for_screen_capture(&app);
    let _ = app.emit("capture-session-cleared", true);

    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
    let cfg = config.unwrap_or(GifRecordingConfig {
        fps: settings.gif_fps,
        max_duration_sec: settings.gif_max_duration_sec,
        ..GifRecordingConfig::default()
    });
    let file_name = format!("gif_{}.gif", uuid::Uuid::new_v4().simple());
    let output_path = state.effective_images_gifs_dir().join(file_name);
    let output_path_str = output_path.to_string_lossy().into_owned();
    let show_border = settings.show_recording_border;

    if settings.exclude_self_from_recording {
        state.exclude_self_active.store(true, Ordering::SeqCst);
        let _ = windows::set_self_windows_excluded_for_recording(&app, true);
    }
    // Always flush compositor after region overlay hide (`cancelCapture()` ran 1ms earlier).
    windows::wait_for_compositor_after_hide(true).await;

    let (matched_display, displays) =
        tauri::async_runtime::spawn_blocking(move || resolve_display_and_all(display_id))
            .await
            .map_err(|e| format!("查询 GIF 目标显示器失败: {e}"))?;
    let target_display_opt = if displays.is_empty() {
        None
    } else {
        Some(matched_display.clone())
    };
    let locked_display_id = target_display_opt
        .as_ref()
        .map(|d| d.display_id)
        .or(display_id);
    let border_geom =
        if show_border && !windows::is_fullscreen_capture_region(region, &matched_display) {
            Some((
                matched_display.x,
                matched_display.y,
                matched_display.scale_factor,
            ))
        } else {
            None
        };

    let initial_state = GifRecordingState {
        status: GifRecordingStatus::Recording,
        region,
        frame_count: 0,
        elapsed_ms: 0,
        estimated_bytes: 0,
        output_path: output_path_str,
        status_message: "正在录制区域 GIF 动图...".to_string(),
    };
    if let Ok(mut st) = state.gif_state.lock() {
        *st = initial_state.clone();
    }
    if let Some((dx, dy, scale)) = border_geom {
        let _ = windows::show_recording_border(&app, dx, dy, region, scale, "gif");
    } else {
        windows::hide_recording_border(&app);
    }
    if let Err(err) =
        windows::open_gif_bar_on_display(&app, target_display_opt.as_ref(), Some(region))
    {
        if let Ok(mut st) = state.gif_state.lock() {
            *st = GifRecordingState::default();
        }
        windows::hide_recording_border(&app);
        restore_self_window_exclusion_if_idle(&app, &state);
        return Err(err);
    }

    let app_bg = app.clone();
    let recorder = match tauri::async_runtime::spawn_blocking(move || {
        app_bg
            .state::<AppState>()
            .media_manager
            .start_gif_recording(locked_display_id, region, cfg, output_path)
            .map_err(|e| e.to_string())
    })
    .await
    {
        Ok(Ok(rec)) => rec,
        Ok(Err(err)) => {
            windows::hide_gif_bar_window(&app);
            windows::hide_recording_border(&app);
            if let Ok(mut st) = state.gif_state.lock() {
                *st = GifRecordingState::default();
            }
            restore_self_window_exclusion_if_idle(&app, &state);
            return Err(err);
        }
        Err(err) => {
            windows::hide_gif_bar_window(&app);
            windows::hide_recording_border(&app);
            if let Ok(mut st) = state.gif_state.lock() {
                *st = GifRecordingState::default();
            }
            restore_self_window_exclusion_if_idle(&app, &state);
            return Err(format!("启动 GIF 录制线程异常: {err}"));
        }
    };

    // If the user closed/canceled the GIF bar while initialization was still running, tear down
    // the freshly created recorder immediately so it never runs headless in the background.
    let canceled_during_init = state
        .gif_state
        .lock()
        .is_ok_and(|s| matches!(s.status, GifRecordingStatus::Idle));
    if canceled_during_init {
        tauri::async_runtime::spawn_blocking(move || recorder.cancel());
        windows::hide_gif_bar_window(&app);
        windows::hide_recording_border(&app);
        restore_self_window_exclusion_if_idle(&app, &state);
        return Err("GIF 录制已取消".to_string());
    }

    let prev_rec = state
        .gif_recorder
        .lock()
        .ok()
        .and_then(|mut guard| guard.replace(recorder));
    if let Some(prev) = prev_rec {
        tauri::async_runtime::spawn_blocking(move || prev.cancel());
    }
    let _ = app.emit(&format!("{}-updated", windows::WINDOW_GIF_BAR), true);
    Ok(initial_state)
}

#[tauri::command]
pub fn set_gif_recording_paused(
    app: AppHandle,
    state: State<'_, AppState>,
    paused: bool,
) -> Result<bool, String> {
    let guard = state
        .gif_recorder
        .lock()
        .map_err(|_| "gif_recorder lock poisoned".to_string())?;
    let Some(rec) = guard.as_ref() else {
        return Ok(false);
    };
    rec.set_paused(paused);
    drop(guard);
    windows::set_recording_border_paused(&app, paused, "gif");
    Ok(paused)
}

#[tauri::command]
pub fn get_gif_recording_state(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<GifRecordingState, String> {
    let mut st = state
        .gif_state
        .lock()
        .map_err(|_| "gif_state lock poisoned".to_string())?
        .clone();
    let mut reached_auto_cap = false;
    if let Ok(rec_guard) = state.gif_recorder.lock() {
        if let Some(rec) = rec_guard.as_ref() {
            st.frame_count = rec.frame_count();
            st.elapsed_ms = rec.elapsed_ms();
            if rec.is_finished() && st.status == GifRecordingStatus::Recording {
                st.status = GifRecordingStatus::Encoding;
                st.status_message = "已达最大时长，正在准备保存 GIF…".to_string();
                reached_auto_cap = true;
            }
            if st.frame_count > 0 {
                let est_w = u64::from(st.region.width.clamp(64, 720));
                let est_h = u64::from(st.region.height.clamp(64, 720));
                st.estimated_bytes = ((est_w * est_h) / 8).max(4096) * u64::from(st.frame_count);
            }
        }
    }
    if reached_auto_cap {
        windows::hide_recording_border(&app);
    }
    Ok(st)
}

#[tauri::command]
pub async fn stop_gif_recording(
    app: AppHandle,
    state: State<'_, AppState>,
    target_path: Option<String>,
) -> Result<String, String> {
    let recorder = state
        .gif_recorder
        .lock()
        .map_err(|_| "gif_recorder lock poisoned".to_string())?
        .take()
        .ok_or_else(|| "当前没有正在进行的 GIF 录制".to_string())?;

    windows::hide_gif_bar_window(&app);
    windows::hide_recording_border(&app);
    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();

    let app_bg = app.clone();
    let stop_res = tauri::async_runtime::spawn_blocking(move || {
        let (gif_path, w, h, frame_count) = recorder.stop().map_err(|e| e.to_string())?;
        let size = fs::metadata(&gif_path).map(|m| m.len()).unwrap_or(0);
        let gif_path_str = gif_path.to_string_lossy().into_owned();

        let st = app_bg.state::<AppState>();
        if settings.auto_save_to_history {
            let hist_id = format!("gif_{}", uuid::Uuid::new_v4().simple());
            let item = CaptureHistoryItem {
                id: hist_id.clone(),
                frame_id: hist_id,
                file_path: gif_path_str.clone(),
                title: format!("区域 GIF 动图 ({frame_count} 帧)"),
                kind: CaptureHistoryKind::Gif,
                width: w,
                height: h,
                created_at: now_epoch_ms(),
                file_size_bytes: size,
                ocr_preview: String::new(),
                ocr_full_text: String::new(),
                ocr_indexed: false,
                thumbnail_path: None,
                starred: false,
            };
            st.record_history_item(item);
        }
        st.increment_completed_capture_count();

        if let Ok(mut gs) = st.gif_state.lock() {
            gs.status = GifRecordingStatus::Completed;
            gs.frame_count = frame_count;
            gs.estimated_bytes = size;
            gs.output_path = gif_path_str;
        }

        let mut gif_cleanup = TempFileGuard::new(if settings.auto_save_to_history {
            None
        } else {
            Some(gif_path.clone())
        });
        let exported = export_media_file_with_policy(
            &gif_path,
            "Gif",
            "gif",
            &settings,
            target_path.as_deref(),
            &st.effective_images_dir(),
        )?;
        gif_cleanup.cleanup_now();
        Ok::<String, String>(exported)
    })
    .await;
    restore_self_window_exclusion_if_idle(&app, &state);
    let exported = stop_res.map_err(|e| format!("编码 GIF 线程异常: {e}"))??;

    let _ = app.emit("history-updated", true);
    let _ = app.emit(&format!("{}-updated", windows::WINDOW_GIF_BAR), true);
    let show_qa = state
        .settings
        .lock()
        .map(|s| s.show_quick_access_overlay)
        .unwrap_or(true);
    if show_qa {
        let gif_p = PathBuf::from(&exported);
        if let Ok(Ok(thumb_frame)) =
            tauri::async_runtime::spawn_blocking(move || decode_image_file(&gif_p)).await
        {
            crate::commands::capture::push_media_to_quick_access(
                &app,
                &state,
                Arc::new(thumb_frame),
                "区域 GIF 动图",
                "GIF 动图已导出",
                &exported,
                "gif",
                None,
            );
        } else {
            windows::maybe_show_tray_toast(&app, &state, "GIF 动图已导出", &exported, "success");
        }
    } else {
        windows::maybe_show_tray_toast(&app, &state, "GIF 动图已导出", &exported, "success");
    }
    Ok(exported)
}

#[tauri::command]
pub async fn cancel_gif_recording(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let taken = state
        .gif_recorder
        .lock()
        .ok()
        .and_then(|mut guard| guard.take());
    if let Some(rec) = taken {
        let _ = tauri::async_runtime::spawn_blocking(move || rec.cancel()).await;
    }
    if let Ok(mut st) = state.gif_state.lock() {
        *st = GifRecordingState::default();
    }
    windows::hide_gif_bar_window(&app);
    windows::hide_recording_border(&app);
    restore_self_window_exclusion_if_idle(&app, &state);
    let _ = app.emit(&format!("{}-updated", windows::WINDOW_GIF_BAR), true);
    Ok(())
}

// --- Zero-FFmpeg Native OS Hardware Screen Recording & Post-Recording Video Studio ---

#[tauri::command]
pub async fn start_screen_recording(
    app: AppHandle,
    state: State<'_, AppState>,
    config: Option<RecordingConfig>,
) -> Result<RecordingState, String> {
    ensure_pro_or_paywall_async(&app, &state, ProFeatureKey::ScreenRecord, "高清录屏").await?;
    let was_ui_visible = windows::hide_windows_for_screen_capture(&app);
    let _ = app.emit("capture-session-cleared", true);

    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
    let (mut cfg, requested_display_opt) = match config {
        Some(mut custom) => {
            if custom.microphone_device_id.is_none() {
                custom.microphone_device_id = settings.preferred_mic_device_id.clone();
            }
            let req_disp = if custom.display_id > 0 {
                Some(custom.display_id)
            } else {
                None
            };
            (custom, req_disp)
        }
        None => {
            let req_disp = if settings.selected_display_id >= 0 {
                Some(settings.selected_display_id as u32)
            } else {
                None
            };
            (
                RecordingConfig {
                    is_region: false,
                    region: RectArea::default(),
                    video_width: settings.recording_width,
                    video_height: settings.recording_height,
                    frame_rate: settings.recording_fps,
                    video_bitrate: 8_000_000,
                    record_system_audio: settings.recording_system_audio,
                    record_microphone: settings.recording_microphone,
                    microphone_device_id: settings.preferred_mic_device_id.clone(),
                    show_recording_border: settings.show_recording_border,
                    exclude_self_from_recording: settings.exclude_self_from_recording,
                    display_id: req_disp.unwrap_or(0),
                    codec_preset: settings.video_codec_preset,
                    quality_preset: settings.video_quality_preset,
                    countdown_seconds: settings.record_countdown_seconds,
                    workflow_mode: settings.recording_workflow_mode,
                    target_kind: RecordingTargetKind::Display,
                    target_window_id: None,
                    target_window_title: String::new(),
                    auto_zoom_enabled: settings.recording_auto_zoom,
                    hide_os_cursor_for_studio: false,
                },
                req_disp,
            )
        }
    };
    // Normalize target_kind <-> is_region consistency for both legacy and Studio Launcher callers
    if cfg.target_kind == RecordingTargetKind::Window && cfg.target_window_id.is_some() {
        cfg.is_region = false;
    } else if cfg.is_region {
        cfg.target_kind = RecordingTargetKind::Region;
    } else if cfg.target_kind == RecordingTargetKind::Region {
        cfg.is_region = true;
    }

    if let Ok(mut last_cfg) = state.last_recording_config.lock() {
        *last_cfg = Some(cfg.clone());
    }

    let file_name = format!("rec_{}.mp4", uuid::Uuid::new_v4().simple());
    let output_path = state.effective_videos_recordings_dir().join(file_name);
    let output_path_str = output_path.to_string_lossy().into_owned();
    let mut cfg_bg = cfg.clone();

    if cfg.exclude_self_from_recording {
        state.exclude_self_active.store(true, Ordering::SeqCst);
        let hid_transparent = windows::set_self_windows_excluded_for_recording(&app, true);
        // When starting region recording right after `cancelCapture()`, the overlay was just hidden
        // a millisecond ago; force a DWM flush so frame 0 never catches the fading capture overlay.
        windows::wait_for_compositor_after_hide(was_ui_visible || hid_transparent || cfg.is_region)
            .await;
    } else {
        windows::wait_for_compositor_after_hide(was_ui_visible || cfg.is_region).await;
    }

    // Resolve target monitor & border geometry (<1ms, zero BitBlt) and reveal pre-warmed HUD immediately
    let cfg_disp = cfg.clone();
    let (border_geom, target_display) = tauri::async_runtime::spawn_blocking(move || {
        let (matched_display, displays) = resolve_display_and_all(requested_display_opt);
        let target_display = if displays.is_empty() {
            None
        } else {
            Some(matched_display.clone())
        };
        let border_geom = if cfg_disp.is_region
            && cfg_disp.show_recording_border
            && cfg_disp.region.width >= 32
            && cfg_disp.region.height >= 32
            && !windows::is_fullscreen_capture_region(cfg_disp.region, &matched_display)
        {
            Some((
                matched_display.x,
                matched_display.y,
                matched_display.scale_factor,
            ))
        } else {
            None
        };
        (border_geom, target_display)
    })
    .await
    .map_err(|err| format!("查询目标显示器信息失败: {err}"))?;
    let locked_display_id = target_display.as_ref().map(|d| d.display_id);
    if let Some(did) = locked_display_id {
        cfg_bg.display_id = did;
    }

    let initial_countdown = cfg.countdown_seconds.min(10);
    let initial_status = if initial_countdown > 0 {
        RecordingStatus::Countdown
    } else {
        RecordingStatus::Preparing
    };
    let mut st = RecordingState {
        status: initial_status,
        elapsed_sec: 0,
        countdown_sec: initial_countdown,
        config: cfg.clone(),
        output_file_path: output_path_str,
        error_message: String::new(),
        started_at: now_epoch_ms(),
        marker_count: 0,
    };
    if let Ok(mut rs) = state.recording_state.lock() {
        *rs = st.clone();
    }
    if let Some((dx, dy, scale)) = border_geom {
        let _ = windows::show_recording_border(&app, dx, dy, cfg.region, scale, "mp4");
    } else {
        windows::hide_recording_border(&app);
    }
    let avoid_region = if cfg.is_region && cfg.region.width >= 32 && cfg.region.height >= 32 {
        Some(cfg.region)
    } else {
        None
    };
    if let Err(err) =
        windows::open_recorder_bar_on_display(&app, target_display.as_ref(), avoid_region)
    {
        if let Ok(mut rs) = state.recording_state.lock() {
            *rs = RecordingState::default();
        }
        windows::hide_recording_border(&app);
        restore_self_window_exclusion_if_idle(&app, &state);
        return Err(err);
    }

    let app_bg = app.clone();
    let recorder = match tauri::async_runtime::spawn_blocking(move || {
        app_bg
            .state::<AppState>()
            .media_manager
            .start_video_recording_on_display(cfg_bg, locked_display_id, output_path)
            .map_err(|e| e.to_string())
    })
    .await
    {
        Ok(Ok(rec)) => rec,
        Ok(Err(err)) => {
            windows::hide_recorder_bar_window(&app);
            windows::hide_recording_border(&app);
            if let Ok(mut rs) = state.recording_state.lock() {
                *rs = RecordingState::default();
            }
            restore_self_window_exclusion_if_idle(&app, &state);
            return Err(err);
        }
        Err(err) => {
            windows::hide_recorder_bar_window(&app);
            windows::hide_recording_border(&app);
            if let Ok(mut rs) = state.recording_state.lock() {
                *rs = RecordingState::default();
            }
            restore_self_window_exclusion_if_idle(&app, &state);
            return Err(format!("启动高清录屏线程异常: {err}"));
        }
    };

    // If the user canceled during encoder warmup, abort cleanly instead of starting an orphan session.
    let canceled_during_init = state
        .recording_state
        .lock()
        .is_ok_and(|rs| rs.status == RecordingStatus::Idle);
    if canceled_during_init {
        tauri::async_runtime::spawn_blocking(move || recorder.cancel());
        windows::hide_recorder_bar_window(&app);
        windows::hide_recording_border(&app);
        restore_self_window_exclusion_if_idle(&app, &state);
        return Ok(RecordingState::default());
    }

    let cd_rem = recorder.countdown_remaining();
    st.countdown_sec = cd_rem;
    st.status = if recorder.is_recording_active() {
        RecordingStatus::Recording
    } else if cd_rem > 0 {
        RecordingStatus::Countdown
    } else {
        RecordingStatus::Preparing
    };
    st.started_at = now_epoch_ms();

    let prev_rec = state
        .video_recorder
        .lock()
        .ok()
        .and_then(|mut guard| guard.replace(recorder));
    if let Some(prev) = prev_rec {
        tauri::async_runtime::spawn_blocking(move || prev.cancel());
    }
    if let Ok(mut rs) = state.recording_state.lock() {
        *rs = st.clone();
    }
    windows::update_tray_recording_tooltip(&app, true);
    engage_recording_env_guards(&state);
    let (show_keys, highlight_clicks) = state
        .settings
        .lock()
        .map(|s| (s.recording_show_keystrokes, s.recording_highlight_clicks))
        .unwrap_or((false, true));
    crate::commands::live_assist::start_live_assist_overlay_session(
        &app,
        show_keys,
        highlight_clicks,
    );
    spawn_recording_vu_emitter(&app, &state);
    let _ = app.emit(&format!("{}-updated", windows::WINDOW_RECORDER_BAR), true);
    Ok(st)
}

#[tauri::command]
pub fn hide_recorder_bar(app: AppHandle) -> Result<(), String> {
    windows::hide_recorder_bar_window(&app);
    let _ = app.emit("recorder-bar-hidden", true);
    Ok(())
}

#[tauri::command]
pub fn show_recorder_bar(app: AppHandle, state: State<'_, AppState>) -> Result<bool, String> {
    let active = state.video_recorder.lock().is_ok_and(|g| g.is_some());
    if !active {
        return Ok(false);
    }
    let (disp_id, avoid_region) = state
        .recording_state
        .lock()
        .map(|rs| {
            let reg = if rs.config.is_region
                && rs.config.region.width >= 32
                && rs.config.region.height >= 32
            {
                Some(rs.config.region)
            } else {
                None
            };
            (Some(rs.config.display_id), reg)
        })
        .unwrap_or((None, None));
    let (matched, displays) = resolve_display_and_all(disp_id);
    let target = if displays.is_empty() {
        None
    } else {
        Some(matched)
    };
    windows::open_recorder_bar_on_display(&app, target.as_ref(), avoid_region)?;
    Ok(true)
}

#[tauri::command]
pub fn pause_or_resume_recording(
    app: AppHandle,
    state: State<'_, AppState>,
    paused: bool,
) -> Result<RecordingState, String> {
    if let Ok(guard) = state.video_recorder.lock() {
        if let Some(rec) = guard.as_ref() {
            rec.set_paused(paused);
        } else {
            return Err("当前没有正在进行的录屏会话".to_string());
        }
    }
    windows::set_recording_border_paused(&app, paused, "mp4");
    let mut rs = state
        .recording_state
        .lock()
        .map_err(|_| "recording_state lock poisoned".to_string())?;
    rs.status = if paused {
        RecordingStatus::Paused
    } else {
        RecordingStatus::Recording
    };
    Ok(rs.clone())
}

/// Polled by its HUD a few times a second; async so the poll never queues on the UI thread.
#[tauri::command]
pub async fn get_recording_state(state: State<'_, AppState>) -> Result<RecordingState, String> {
    let mut rs = state
        .recording_state
        .lock()
        .map_err(|_| "recording_state lock poisoned".to_string())?
        .clone();
    if let Ok(guard) = state.video_recorder.lock() {
        if let Some(rec) = guard.as_ref() {
            rs.elapsed_sec = rec.elapsed_ms() / 1000;
            let cd_rem = rec.countdown_remaining();
            rs.countdown_sec = cd_rem;
            rs.marker_count = rec.marker_count();
            rs.status = if rec.is_paused() {
                RecordingStatus::Paused
            } else if rec.is_recording_active() {
                RecordingStatus::Recording
            } else if cd_rem > 0 {
                RecordingStatus::Countdown
            } else {
                RecordingStatus::Preparing
            };
        }
    }
    Ok(rs)
}

#[tauri::command]
pub async fn stop_screen_recording(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<VideoExportSession, String> {
    let recorder = state
        .video_recorder
        .lock()
        .map_err(|_| "video_recorder lock poisoned".to_string())?
        .take()
        .ok_or_else(|| "当前没有正在进行的录屏会话".to_string())?;

    let (codec_preset, workflow_mode, rec_target_title) = state
        .recording_state
        .lock()
        .map(|rs| {
            (
                rs.config.codec_preset,
                rs.config.workflow_mode,
                rs.config.target_window_title.clone(),
            )
        })
        .unwrap_or((
            pinshot_core::VideoCodecPreset::H264Mp4,
            RecordingWorkflowMode::Studio,
            String::new(),
        ));

    state.stop_recording_vu_emitter();
    crate::commands::live_assist::stop_live_assist_overlay_session(&app);
    release_recording_env_guards();
    windows::hide_recorder_bar_window(&app);
    windows::hide_recording_border(&app);
    windows::update_tray_recording_tooltip(&app, false);
    let _ = app.emit(
        "recording-audio-level",
        &AudioLevelPayload {
            mic_level: 0.0,
            system_level: 0.0,
            muted: false,
        },
    );

    let app_bg = app.clone();
    let stop_res = tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        // The recorder session has already been taken out of the state, so reset the status
        // whether or not finalizing succeeded; otherwise the UI stays stuck in "Recording".
        let stop_result = recorder.stop();
        if let Ok(mut rs) = st.recording_state.lock() {
            rs.status = RecordingStatus::Idle;
        }
        let probe = stop_result.map_err(|e| e.to_string())?;

        let mut cover_path_str = String::new();
        let mut cover_frame_id = String::new();
        if let Ok(cover_frame) = st.media_manager.extract_cover_rgba(&probe.path, 500, 960) {
            let cov_path = st
                .effective_videos_covers_dir()
                .join(format!("cov_{}.png", uuid::Uuid::new_v4().simple()));
            if let Ok(png) = encode_rgba_png_fast(&cover_frame) {
                if fs::write(&cov_path, &png).is_ok() {
                    cover_path_str = cov_path.to_string_lossy().into_owned();
                }
            }
            if let Ok(mut frames) = st.frames.lock() {
                let (fid, entry) = frames.insert_and_get_entry(cover_frame, "cover");
                cover_frame_id = fid;
                tauri::async_runtime::spawn_blocking(move || {
                    let _ = entry.encoded_png();
                });
            }
        }

        let video_path_str = probe.path.to_string_lossy().into_owned();
        let (save_hist, auto_sync_video) = st
            .settings
            .lock()
            .map(|s| {
                let sync_vid = s.image_upload.enabled
                    && s.image_upload.auto_sync_videos
                    && matches!(
                        s.image_upload.provider,
                        ImageUploadProvider::Webdav | ImageUploadProvider::S3Compatible
                    );
                (s.auto_save_to_history, sync_vid)
            })
            .unwrap_or((true, false));
        let title_prefix = if !rec_target_title.trim().is_empty() {
            format!("窗口录屏 · {}", rec_target_title.trim())
        } else if workflow_mode == RecordingWorkflowMode::Instant {
            "极速录屏".to_string()
        } else {
            "演播室录屏".to_string()
        };
        let mut created_rec_id: Option<String> = None;
        if save_hist {
            let rec_id = format!("rec_{}", uuid::Uuid::new_v4().simple());
            created_rec_id = Some(rec_id.clone());
            let hist = CaptureHistoryItem {
                id: rec_id.clone(),
                frame_id: if cover_path_str.is_empty() {
                    String::new()
                } else {
                    rec_id
                },
                file_path: video_path_str.clone(),
                title: format!("{title_prefix} ({}×{})", probe.width, probe.height),
                kind: CaptureHistoryKind::Recording,
                width: probe.width,
                height: probe.height,
                created_at: now_epoch_ms(),
                file_size_bytes: probe.file_size_bytes,
                ocr_preview: String::new(),
                ocr_full_text: String::new(),
                ocr_indexed: false,
                thumbnail_path: if cover_path_str.is_empty() {
                    None
                } else {
                    Some(cover_path_str.clone())
                },
                starred: false,
            };
            st.record_history_item(hist);
        }
        st.increment_completed_capture_count();

        let sidecar_p = telemetry_sidecar_path(&probe.path);
        let (has_telemetry, marker_count) = if sidecar_p.is_file() {
            let parsed = fs::read_to_string(&sidecar_p)
                .ok()
                .and_then(|raw| serde_json::from_str::<RecordingTelemetrySidecar>(&raw).ok());
            match parsed {
                Some(sc) => (
                    !sc.cursor_samples.is_empty() || !sc.clicks.is_empty(),
                    sc.markers.len(),
                ),
                None => (false, 0),
            }
        } else {
            (false, 0)
        };
        let proj_p = studio_project_path(&probe.path);
        let studio_proj_str = if proj_p.is_file() {
            proj_p.to_string_lossy().into_owned()
        } else {
            String::new()
        };

        let media_id = st.register_media_file(&probe.path);
        let session = VideoExportSession {
            video_path: video_path_str,
            cover_path: cover_path_str,
            cover_frame_id,
            media_id,
            has_audio: probe.has_audio,
            codec_preset,
            width: probe.width,
            height: probe.height,
            duration_ms: probe.duration_ms,
            file_size_bytes: probe.file_size_bytes,
            created_at: now_epoch_ms(),
            transcoding: false,
            transcode_progress: 0.0,
            transcode_label: String::new(),
            has_telemetry,
            marker_count,
            studio_project_path: studio_proj_str,
        };
        if let Ok(mut active) = st.active_video_export.lock() {
            *active = Some(session.clone());
        }
        let sync_id = if auto_sync_video {
            created_rec_id
        } else {
            None
        };
        Ok::<(VideoExportSession, Option<String>), String>((session, sync_id))
    })
    .await;
    restore_self_window_exclusion_if_idle(&app, &state);
    let stop_outcome = stop_res
        .map_err(|e| format!("结束录屏线程异常: {e}"))
        .and_then(|inner| inner);
    let (session, sync_rec_id) = match stop_outcome {
        Ok(v) => v,
        Err(err) => {
            // Stopping is often triggered from a hotkey or the tray where nothing shows the
            // returned error, so tell the user directly instead of failing silently.
            if let Ok(mut rs) = state.recording_state.lock() {
                rs.status = RecordingStatus::Idle;
            }
            let payload = pinshot_core::CornerToastPayload {
                title: "录屏保存失败".to_string(),
                subtitle: err.chars().take(80).collect(),
                kind: "warning".to_string(),
            };
            let _ = windows::show_corner_toast(&app, Arc::clone(&state.toast_generation), &payload);
            let _ = app.emit(&format!("{}-updated", windows::WINDOW_RECORDER_BAR), true);
            return Err(err);
        }
    };

    if !session.cover_frame_id.is_empty() {
        if let Some(cover_arc) = state.load_frame_or_history(&session.cover_frame_id) {
            crate::commands::capture::push_media_to_quick_access(
                &app,
                &state,
                cover_arc,
                "高清录屏 MP4",
                "录屏已保存 · 可拖出或剪辑",
                &session.video_path,
                "video",
                Some((session.duration_ms as f64) / 1000.0),
            );
        }
    }

    if workflow_mode == RecordingWorkflowMode::Instant {
        let _ = app.emit(&format!("{}-updated", windows::WINDOW_RECORDER_BAR), true);
        let _ = app.emit("history-updated", true);
        let video_p = Path::new(&session.video_path).to_path_buf();
        let app_share = app.clone();
        tauri::async_runtime::spawn(async move {
            let upload_enabled = app_share
                .state::<AppState>()
                .settings
                .lock()
                .map(|s| s.image_upload.enabled && s.image_upload.provider != ImageUploadProvider::None)
                .unwrap_or(false);
            if upload_enabled {
                match crate::commands::upload::upload_media_file_for_share(
                    &app_share,
                    &video_p,
                    "video/mp4",
                )
                .await
                {
                    Ok(url) => {
                        let st = app_share.state::<AppState>();
                        windows::show_action_result_toast(
                            &app_share,
                            &st,
                            "极速录屏已上传并复制链接",
                            &url,
                            "success",
                        );
                        return;
                    }
                    Err(err) => {
                        let path_s = video_p.to_string_lossy().into_owned();
                        let path_copy = path_s.clone();
                        let _ = tauri::async_runtime::spawn_blocking(move || {
                            let _ = copy_text_to_clipboard(&path_copy);
                        })
                        .await;
                        let st = app_share.state::<AppState>();
                        windows::show_action_result_toast(
                            &app_share,
                            &st,
                            "极速录屏已存本地（上传未完成，路径已复制）",
                            &err,
                            "warning",
                        );
                        return;
                    }
                }
            }
            let path_s = video_p.to_string_lossy().into_owned();
            let path_copy = path_s.clone();
            let _ = tauri::async_runtime::spawn_blocking(move || {
                let _ = copy_text_to_clipboard(&path_copy);
            })
            .await;
            let st = app_share.state::<AppState>();
            windows::show_action_result_toast(
                &app_share,
                &st,
                "极速录屏已保存并复制路径",
                &path_s,
                "success",
            );
        });
        return Ok(session);
    }

    windows::open_video_preview_window(&app)?;
    let _ = app.emit(&format!("{}-updated", windows::WINDOW_RECORDER_BAR), true);
    let _ = app.emit("history-updated", true);
    if let Some(rec_id) = sync_rec_id {
        let app_sync = app.clone();
        tauri::async_runtime::spawn(async move {
            crate::commands::upload::sync_video_to_cloud_nas_silently(app_sync, rec_id).await;
        });
    }
    Ok(session)
}

#[tauri::command]
pub async fn cancel_screen_recording(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.stop_recording_vu_emitter();
    crate::commands::live_assist::stop_live_assist_overlay_session(&app);
    release_recording_env_guards();
    let taken = state
        .video_recorder
        .lock()
        .ok()
        .and_then(|mut guard| guard.take());
    if let Some(rec) = taken {
        let _ = tauri::async_runtime::spawn_blocking(move || rec.cancel()).await;
    }
    if let Ok(mut rs) = state.recording_state.lock() {
        *rs = RecordingState::default();
    }
    windows::hide_recorder_bar_window(&app);
    windows::hide_recording_border(&app);
    windows::update_tray_recording_tooltip(&app, false);
    restore_self_window_exclusion_if_idle(&app, &state);
    let _ = app.emit(&format!("{}-updated", windows::WINDOW_RECORDER_BAR), true);
    let _ = app.emit(
        "recording-audio-level",
        &AudioLevelPayload {
            mic_level: 0.0,
            system_level: 0.0,
            muted: false,
        },
    );
    Ok(())
}

#[tauri::command]
pub fn get_active_video_export(
    state: State<'_, AppState>,
) -> Result<Option<VideoExportSession>, String> {
    let guard = state
        .active_video_export
        .lock()
        .map_err(|_| "active_video_export lock poisoned".to_string())?;
    Ok(guard.clone())
}

#[tauri::command]
pub async fn open_video_export_studio(
    app: AppHandle,
    video_path: String,
) -> Result<VideoExportSession, String> {
    let app_bg = app.clone();
    let session = tauri::async_runtime::spawn_blocking(move || {
        let trimmed = video_path.trim().to_string();
        let st = app_bg.state::<AppState>();
        let resolved_path = st
            .resolve_existing_media_path(&trimmed, CaptureHistoryKind::Recording)
            .unwrap_or_else(|| std::path::PathBuf::from(&trimmed));
        if !resolved_path.is_file() {
            return Err("目标录屏文件不存在".to_string());
        }
        let path = resolved_path.as_path();
        let probe = st
            .media_manager
            .probe_video(path)
            .map_err(|e| e.to_string())?;

        let mut cover_frame_id = String::new();
        if let Ok(cover_frame) = st.media_manager.extract_cover_rgba(path, 500, 960) {
            if let Ok(mut frames) = st.frames.lock() {
                let (fid, entry) = frames.insert_and_get_entry(cover_frame, "cover");
                cover_frame_id = fid;
                tauri::async_runtime::spawn_blocking(move || {
                    let _ = entry.encoded_png();
                });
            }
        }

        let sidecar_p = telemetry_sidecar_path(path);
        let (has_telemetry, marker_count) = if sidecar_p.is_file() {
            let parsed = fs::read_to_string(&sidecar_p)
                .ok()
                .and_then(|raw| serde_json::from_str::<RecordingTelemetrySidecar>(&raw).ok());
            match parsed {
                Some(sc) => (
                    !sc.cursor_samples.is_empty() || !sc.clicks.is_empty(),
                    sc.markers.len(),
                ),
                None => (false, 0),
            }
        } else {
            (false, 0)
        };
        let proj_p = studio_project_path(path);
        let studio_proj_str = if proj_p.is_file() {
            proj_p.to_string_lossy().into_owned()
        } else {
            String::new()
        };

        let media_id = st.register_media_file(path);
        let session = VideoExportSession {
            video_path: resolved_path.to_string_lossy().into_owned(),
            cover_path: String::new(),
            cover_frame_id,
            media_id,
            has_audio: probe.has_audio,
            codec_preset: pinshot_core::VideoCodecPreset::H264Mp4,
            width: probe.width,
            height: probe.height,
            duration_ms: probe.duration_ms,
            file_size_bytes: probe.file_size_bytes,
            created_at: now_epoch_ms(),
            transcoding: false,
            transcode_progress: 0.0,
            transcode_label: String::new(),
            has_telemetry,
            marker_count,
            studio_project_path: studio_proj_str,
        };
        if let Ok(mut active) = st.active_video_export.lock() {
            *active = Some(session.clone());
        }
        Ok::<VideoExportSession, String>(session)
    })
    .await
    .map_err(|e| format!("打开视频工作台线程异常: {e}"))??;

    windows::open_video_preview_window(&app)?;
    Ok(session)
}

#[tauri::command]
pub async fn close_video_export_studio(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let prev_cover = state
        .active_video_export
        .lock()
        .ok()
        .and_then(|mut active| active.take().map(|s| s.cover_frame_id));
    if let Some(fid) = prev_cover {
        let _ = state.release_frame_if_unreferenced(&fid);
    }
    windows::close_window_if_open(&app, windows::WINDOW_VIDEO_PREVIEW);
    Ok(())
}

/// Raw MP4 export is ALWAYS FREE (parity with HarmonyOS v1.0.8).
#[tauri::command]
pub async fn export_active_video_raw(
    state: State<'_, AppState>,
    target_path: Option<String>,
) -> Result<String, String> {
    let session = state
        .active_video_export
        .lock()
        .map_err(|_| "active_video_export lock poisoned".to_string())?
        .clone()
        .ok_or_else(|| "当前没有打开的视频导出会话".to_string())?;
    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
    let default_dir = state.effective_videos_dir();
    tauri::async_runtime::spawn_blocking(move || {
        export_media_file_with_policy(
            Path::new(&session.video_path),
            "Record",
            "mp4",
            &settings,
            target_path.as_deref(),
            &default_dir,
        )
    })
    .await
    .map_err(|e| format!("导出视频线程异常: {e}"))?
}

/// Cover PNG extraction is ALWAYS FREE (parity with HarmonyOS v1.0.8).
/// Pinning the extracted cover (`pin_after = true`) still honors the Free 5-pin cap.
#[tauri::command]
pub async fn extract_active_video_cover(
    app: AppHandle,
    state: State<'_, AppState>,
    pin_after: Option<bool>,
    target_path: Option<String>,
) -> Result<String, String> {
    let want_pin = pin_after.unwrap_or(false);
    if want_pin {
        ensure_pin_cap_or_paywall_async(&app, &state).await?;
    }
    let session = state
        .active_video_export
        .lock()
        .map_err(|_| "active_video_export lock poisoned".to_string())?
        .clone()
        .ok_or_else(|| "当前没有打开的视频导出会话".to_string())?;
    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();

    let app_bg = app.clone();
    let frame = tauri::async_runtime::spawn_blocking(move || {
        app_bg
            .state::<AppState>()
            .media_manager
            .extract_cover_rgba(Path::new(&session.video_path), 500, 1920)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("提取封面线程异常: {e}"))??;

    if want_pin {
        let (w, h) = (frame.width, frame.height);
        let (fid, entry) = {
            let mut store = state
                .frames
                .lock()
                .map_err(|_| "frames lock poisoned".to_string())?;
            let (fid, ent) = store.insert_and_get_entry(frame.clone(), "cover_pin");
            store.mark_pinned(&fid);
            (fid, ent)
        };
        tauri::async_runtime::spawn_blocking(move || {
            let _ = entry.encoded_png();
        });
        let _ = create_and_open_pin(&app, &state, fid, w, h, None, false, None)?;
    }

    let default_dir = state.effective_images_dir();
    tauri::async_runtime::spawn_blocking(move || {
        save_frame_with_policy(
            &frame,
            "Cover",
            &settings,
            target_path.as_deref(),
            &default_dir,
        )
    })
    .await
    .map_err(|e| format!("保存封面线程异常: {e}"))?
}

/// Extracts a cover PNG at any arbitrary scrubbed timestamp `time_ms` (ALWAYS FREE).
/// Pinning the extracted frame (`pin_after = true`) still honors the Free 5-pin cap.
#[tauri::command]
pub async fn extract_video_cover_at(
    app: AppHandle,
    state: State<'_, AppState>,
    video_path: Option<String>,
    time_ms: u64,
    pin_after: Option<bool>,
    target_path: Option<String>,
) -> Result<String, String> {
    let want_pin = pin_after.unwrap_or(false);
    if want_pin {
        ensure_pin_cap_or_paywall_async(&app, &state).await?;
    }
    let resolved_path = resolve_target_video_path(&state, video_path.as_deref())?;
    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();

    let app_bg = app.clone();
    let frame = tauri::async_runtime::spawn_blocking(move || {
        app_bg
            .state::<AppState>()
            .media_manager
            .extract_cover_rgba(Path::new(&resolved_path), time_ms, 1920)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("截取视频帧线程异常: {e}"))??;

    if want_pin {
        let (w, h) = (frame.width, frame.height);
        let (fid, entry) = {
            let mut store = state
                .frames
                .lock()
                .map_err(|_| "frames lock poisoned".to_string())?;
            let (fid, ent) = store.insert_and_get_entry(frame.clone(), "cover_pin");
            store.mark_pinned(&fid);
            (fid, ent)
        };
        tauri::async_runtime::spawn_blocking(move || {
            let _ = entry.encoded_png();
        });
        let _ = create_and_open_pin(&app, &state, fid, w, h, None, false, None)?;
    }

    let default_dir = state.effective_images_dir();
    tauri::async_runtime::spawn_blocking(move || {
        save_frame_with_policy(
            &frame,
            "Cover",
            &settings,
            target_path.as_deref(),
            &default_dir,
        )
    })
    .await
    .map_err(|e| format!("保存视频帧线程异常: {e}"))?
}

/// Extracts multiple key frames from a recorded video into local capture history so users can
/// convert any screen recording into an illustrated step-by-step SOP guide (HTML / Markdown / PDF).
#[tauri::command]
pub async fn extract_video_sop_frames(
    app: AppHandle,
    state: State<'_, AppState>,
    video_path: Option<String>,
    timestamps_ms: Vec<u64>,
) -> Result<Vec<CaptureHistoryItem>, String> {
    let resolved_path = resolve_target_video_path(&state, video_path.as_deref())?;
    let mut safe_times: Vec<u64> = timestamps_ms.into_iter().take(24).collect();
    if safe_times.is_empty() {
        let dur_ms = state
            .active_video_export
            .lock()
            .ok()
            .and_then(|s| s.as_ref().map(|v| v.duration_ms))
            .unwrap_or(6000)
            .max(1000);
        let steps = 5u64;
        for i in 0..steps {
            safe_times.push((dur_ms.saturating_mul(i)) / steps.max(1));
        }
    }

    let app_bg = app.clone();
    let created =
        tauri::async_runtime::spawn_blocking(move || -> Result<Vec<CaptureHistoryItem>, String> {
            let st = app_bg.state::<AppState>();
            let mut items = Vec::with_capacity(safe_times.len());
            for (idx, ts_ms) in safe_times.into_iter().enumerate() {
                let frame = st
                    .media_manager
                    .extract_cover_rgba(Path::new(&resolved_path), ts_ms, 1600)
                    .map_err(|e| format!("提取第 {} 步关键帧失败: {e}", idx + 1))?;
                let sec_label = format!("{:.1}s", (ts_ms as f64) / 1000.0);
                let title = format!("录屏步骤 {} ({sec_label})", idx + 1);
                let id = format!("hist_{}", uuid::Uuid::new_v4().simple());
                let path = st.effective_images_captures_dir().join(format!("{id}.png"));
                let png =
                    encode_rgba_png_fast(&frame).map_err(|e| format!("编码关键帧失败: {e}"))?;
                fs::write(&path, &png).map_err(|e| format!("保存关键帧失败: {e}"))?;
                let item = CaptureHistoryItem {
                    id: id.clone(),
                    frame_id: id,
                    file_path: path.to_string_lossy().into_owned(),
                    title,
                    kind: CaptureHistoryKind::Screenshot,
                    width: frame.width,
                    height: frame.height,
                    created_at: now_epoch_ms(),
                    file_size_bytes: png.len() as u64,
                    ocr_preview: String::new(),
                    ocr_full_text: String::new(),
                    ocr_indexed: false,
                    thumbnail_path: None,
                    starred: false,
                };
                st.record_history_item(item.clone());
                items.push(item);
            }
            Ok(items)
        })
        .await
        .map_err(|e| format!("录屏生成 SOP 关键帧线程异常: {e}"))??;

    let _ = app.emit("history-updated", true);
    Ok(created)
}

/// Hardware compression & optional FFmpeg WebM/MP3 transcoding are Pro-gated on `ScreenRecord`.
#[tauri::command]
pub async fn transcode_active_video(
    app: AppHandle,
    state: State<'_, AppState>,
    profile: VideoTranscodeProfile,
    target_path: Option<String>,
) -> Result<String, String> {
    ensure_pro_or_paywall_async(
        &app,
        &state,
        ProFeatureKey::ScreenRecord,
        "视频压缩与格式转换",
    )
    .await?;
    let session = state
        .active_video_export
        .lock()
        .map_err(|_| "active_video_export lock poisoned".to_string())?
        .clone()
        .ok_or_else(|| "当前没有打开的视频导出会话".to_string())?;
    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();

    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let ext = match profile {
            VideoTranscodeProfile::FfmpegWebmVp9 => "webm",
            VideoTranscodeProfile::FfmpegAudioMp3 => "mp3",
            _ => "mp4",
        };
        let tmp_out = st
            .app_data_dir
            .join("transcode_tmp")
            .join(format!("tx_{}.{ext}", uuid::Uuid::new_v4().simple()));
        let _tmp_guard = TempFileGuard::new(Some(tmp_out.clone()));

        let produced = st
            .media_manager
            .transcode_video(Path::new(&session.video_path), &tmp_out, profile)
            .map_err(|e| e.to_string())?;
        let _produced_guard = TempFileGuard::new(Some(produced.clone()));

        let final_path = export_media_file_with_policy(
            &produced,
            "Video",
            ext,
            &settings,
            target_path.as_deref(),
            &st.effective_videos_dir(),
        )?;
        Ok::<String, String>(final_path)
    })
    .await
    .map_err(|e| format!("视频转码线程异常: {e}"))?
}

/// MP4 -> GIF conversion is Pro-gated on `ScreenRecord`.
#[tauri::command]
pub async fn convert_active_video_to_gif(
    app: AppHandle,
    state: State<'_, AppState>,
    max_seconds: Option<u32>,
    target_path: Option<String>,
) -> Result<String, String> {
    ensure_pro_or_paywall_async(&app, &state, ProFeatureKey::ScreenRecord, "视频转 GIF").await?;
    let session = state
        .active_video_export
        .lock()
        .map_err(|_| "active_video_export lock poisoned".to_string())?
        .clone()
        .ok_or_else(|| "当前没有打开的视频导出会话".to_string())?;
    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();

    let app_bg = app.clone();
    let saved = tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let secs = max_seconds.unwrap_or(8).clamp(2, 20);
        let tmp_gif = st
            .effective_images_gifs_dir()
            .join(format!("vgif_{}.gif", uuid::Uuid::new_v4().simple()));
        let mut tmp_gif_guard = TempFileGuard::new(Some(tmp_gif.clone()));

        let (gif_path, w, h, frames) = st
            .media_manager
            .convert_video_to_gif(Path::new(&session.video_path), &tmp_gif, secs, 8, 720)
            .map_err(|e| e.to_string())?;
        let size = fs::metadata(&gif_path).map(|m| m.len()).unwrap_or(0);

        if settings.auto_save_to_history {
            tmp_gif_guard.disarm();
            let vgif_id = format!("vgif_{}", uuid::Uuid::new_v4().simple());
            st.record_history_item(CaptureHistoryItem {
                id: vgif_id.clone(),
                frame_id: vgif_id,
                file_path: gif_path.to_string_lossy().into_owned(),
                title: format!("录屏转 GIF ({frames} 帧)"),
                kind: CaptureHistoryKind::Gif,
                width: w,
                height: h,
                created_at: now_epoch_ms(),
                file_size_bytes: size,
                ocr_preview: String::new(),
                ocr_full_text: String::new(),
                ocr_indexed: false,
                thumbnail_path: None,
                starred: false,
            });
        }

        let exported = export_media_file_with_policy(
            &gif_path,
            "VideoGif",
            "gif",
            &settings,
            target_path.as_deref(),
            &st.effective_images_dir(),
        )?;
        Ok::<String, String>(exported)
    })
    .await
    .map_err(|e| format!("视频转 GIF 线程异常: {e}"))??;

    let _ = app.emit("history-updated", true);
    Ok(saved)
}

/// Converts a custom `[startSec, endSec]` video slice into a looping GIF89a without FFmpeg (Pro-gated on `ScreenRecord`).
#[tauri::command]
pub async fn convert_video_segment_to_gif(
    app: AppHandle,
    state: State<'_, AppState>,
    request: VideoSegmentRequest,
    target_path: Option<String>,
) -> Result<String, String> {
    ensure_pro_or_paywall_async(&app, &state, ProFeatureKey::ScreenRecord, "视频片段转 GIF")
        .await?;
    let resolved_path = resolve_target_video_path(&state, Some(&request.video_path))?;
    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();

    let app_bg = app.clone();
    let saved = tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let tmp_gif = st
            .effective_images_gifs_dir()
            .join(format!("seggif_{}.gif", uuid::Uuid::new_v4().simple()));
        let mut tmp_gif_guard = TempFileGuard::new(Some(tmp_gif.clone()));

        let fps = request.fps.clamp(4, 15);
        let max_w = request.max_width_px.clamp(240, 1280);
        let (gif_path, w, h, frames) = st
            .media_manager
            .convert_video_segment_to_gif(
                Path::new(&resolved_path),
                &tmp_gif,
                request.start_sec,
                request.end_sec,
                fps,
                max_w,
            )
            .map_err(|e| e.to_string())?;
        let size = fs::metadata(&gif_path).map(|m| m.len()).unwrap_or(0);

        if settings.auto_save_to_history {
            tmp_gif_guard.disarm();
            let seg_id = format!("seggif_{}", uuid::Uuid::new_v4().simple());
            st.record_history_item(CaptureHistoryItem {
                id: seg_id.clone(),
                frame_id: seg_id,
                file_path: gif_path.to_string_lossy().into_owned(),
                title: format!("视频片段 GIF ({frames} 帧)"),
                kind: CaptureHistoryKind::Gif,
                width: w,
                height: h,
                created_at: now_epoch_ms(),
                file_size_bytes: size,
                ocr_preview: String::new(),
                ocr_full_text: String::new(),
                ocr_indexed: false,
                thumbnail_path: None,
                starred: false,
            });
        }

        let exported = export_media_file_with_policy(
            &gif_path,
            "SegmentGif",
            "gif",
            &settings,
            target_path.as_deref(),
            &st.effective_images_dir(),
        )?;
        Ok::<String, String>(exported)
    })
    .await
    .map_err(|e| format!("片段转 GIF 线程异常: {e}"))??;

    let _ = app.emit("history-updated", true);
    Ok(saved)
}

/// Trims `[startSec, endSec]` and adjusts playback speed (`1.0x`/`1.5x`/`2.0x`) using the optional FFmpeg plugin.
#[tauri::command]
pub async fn trim_speed_video_with_ffmpeg(
    app: AppHandle,
    state: State<'_, AppState>,
    request: VideoTrimSpeedRequest,
) -> Result<String, String> {
    ensure_pro_or_paywall_async(&app, &state, ProFeatureKey::ScreenRecord, "视频裁剪与变速")
        .await?;
    let resolved_path = resolve_target_video_path(&state, Some(&request.video_path))?;
    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();

    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let has_audio = st
            .media_manager
            .probe_video(Path::new(&resolved_path))
            .map(|p| p.has_audio)
            .unwrap_or(false);

        let tmp_out = st
            .app_data_dir
            .join("transcode_tmp")
            .join(format!("trim_{}.mp4", uuid::Uuid::new_v4().simple()));
        let _tmp_guard = TempFileGuard::new(Some(tmp_out.clone()));
        let end_opt = if request.end_sec > request.start_sec + 0.05 {
            Some(request.end_sec)
        } else {
            None
        };

        let produced = st
            .media_manager
            .trim_and_speed_video(
                Path::new(&resolved_path),
                &tmp_out,
                request.start_sec,
                end_opt,
                f64::from(request.speed_multiplier),
                has_audio,
            )
            .map_err(|e| e.to_string())?;
        let _produced_guard = TempFileGuard::new(Some(produced.clone()));

        let final_path = export_media_file_with_policy(
            &produced,
            "Trimmed",
            "mp4",
            &settings,
            request.target_path.as_deref(),
            &st.effective_videos_dir(),
        )?;
        Ok::<String, String>(final_path)
    })
    .await
    .map_err(|e| format!("视频裁剪变速线程异常: {e}"))?
}

// --- Optional On-Demand FFmpeg Plugin Management ---

#[tauri::command]
pub async fn get_ffmpeg_plugin_status(app: AppHandle) -> Result<FfmpegPluginStatus, String> {
    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        app_bg.state::<AppState>().media_manager.ffmpeg_status()
    })
    .await
    .map_err(|e| format!("读取 FFmpeg 状态线程异常: {e}"))
}

#[tauri::command]
pub async fn detect_system_ffmpeg(app: AppHandle) -> Result<Vec<FfmpegDetectedCandidate>, String> {
    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        app_bg
            .state::<AppState>()
            .media_manager
            .detect_system_ffmpeg()
    })
    .await
    .map_err(|e| format!("探测系统 FFmpeg 线程异常: {e}"))
}

#[tauri::command]
pub async fn enable_system_ffmpeg(
    app: AppHandle,
    binary_path: String,
) -> Result<FfmpegPluginStatus, String> {
    let app_bg = app.clone();
    let status = tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let out = st
            .media_manager
            .enable_system_ffmpeg(Path::new(binary_path.trim()))
            .map_err(|e| e.to_string())?;
        st.media_stream_server
            .update_ffmpeg_binary(st.media_manager.verified_ffmpeg_binary());
        Ok::<FfmpegPluginStatus, String>(out)
    })
    .await
    .map_err(|e| format!("启用系统 FFmpeg 线程异常: {e}"))??;
    let _ = app.emit("ffmpeg-status-updated", &status);
    Ok(status)
}

fn resolve_target_video_path(
    state: &AppState,
    explicit_path: Option<&str>,
) -> Result<String, String> {
    if let Some(p) = explicit_path {
        let trimmed = p.trim();
        if !trimmed.is_empty() && Path::new(trimmed).is_file() {
            return Ok(trimmed.to_string());
        }
    }
    let session = state
        .active_video_export
        .lock()
        .map_err(|_| "active_video_export lock poisoned".to_string())?
        .clone()
        .ok_or_else(|| "当前没有打开的视频导出会话".to_string())?;
    Ok(session.video_path)
}

#[tauri::command]
pub fn get_ffmpeg_download_guide() -> FfmpegDownloadGuide {
    current_official_ffmpeg_download_plan().guide
}

#[tauri::command]
pub async fn cancel_ffmpeg_download(state: State<'_, AppState>) -> Result<(), String> {
    state.ffmpeg_download_cancel.store(true, Ordering::SeqCst);
    Ok(())
}

struct AtomicDownloadFlagGuard<'a>(&'a AtomicBool);
impl Drop for AtomicDownloadFlagGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

fn emit_ffmpeg_progress(
    app: &AppHandle,
    stage: &str,
    downloaded_bytes: u64,
    total_bytes: u64,
    percent: f64,
    message: impl Into<String>,
) {
    let _ = app.emit(
        "ffmpeg-download-progress",
        FfmpegDownloadProgress {
            stage: stage.to_string(),
            downloaded_bytes,
            total_bytes,
            percent: percent.clamp(0.0, 100.0),
            message: message.into(),
        },
    );
}

fn is_allowed_ffmpeg_download_url(url: &reqwest::Url) -> bool {
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    let lower = host.to_ascii_lowercase();
    let unbracketed = lower.trim_matches(['[', ']']);
    if unbracketed.is_empty()
        || unbracketed == "localhost"
        || unbracketed.ends_with(".localhost")
        || unbracketed.ends_with(".local")
        || unbracketed.ends_with(".internal")
        || unbracketed.parse::<std::net::IpAddr>().is_ok()
    {
        return false;
    }
    // Restrict downloads & redirects strictly to official FFmpeg distribution hosts and CDNs
    matches!(
        unbracketed,
        "gyan.dev"
            | "www.gyan.dev"
            | "martin-riedl.de"
            | "ffmpeg.martin-riedl.de"
            | "github.com"
            | "objects.githubusercontent.com"
            | "release-assets.githubusercontent.com"
            | "evermeet.cx"
            | "johnvansickle.com"
            | "fwpt.cn"
            | "www.fwpt.cn"
    ) || unbracketed.ends_with(".gyan.dev")
        || unbracketed.ends_with(".martin-riedl.de")
        || unbracketed.ends_with(".github.com")
        || unbracketed.ends_with(".githubusercontent.com")
        || unbracketed.ends_with(".fwpt.cn")
}

struct FfmpegDownloadTarget<'a> {
    url: &'a str,
    dst_path: &'a Path,
    max_bytes: u64,
    label: &'a str,
    pct_start: f64,
    pct_span: f64,
}

async fn download_url_to_temp_file(
    client: &reqwest::Client,
    cancel_flag: &AtomicBool,
    app: &AppHandle,
    target: FfmpegDownloadTarget<'_>,
) -> Result<u64, String> {
    use tokio::io::AsyncWriteExt;

    let FfmpegDownloadTarget {
        url,
        dst_path,
        max_bytes,
        label,
        pct_start,
        pct_span,
    } = target;

    let parsed = reqwest::Url::parse(url).map_err(|e| format!("官方下载地址格式无效: {e}"))?;
    if !is_allowed_ffmpeg_download_url(&parsed) {
        return Err("下载地址不符合 HTTPS 安全校验要求，已拒绝".to_string());
    }

    let mut resp = client
        .get(parsed)
        .send()
        .await
        .map_err(|e| format!("连接官方服务器下载 {label} 失败，请检查网络或代理设置 ({e})"))?;
    if !resp.status().is_success() {
        return Err(format!(
            "官方服务器返回 HTTP {}，暂时无法下载 {label}，请稍后重试或前往官网手动下载",
            resp.status()
        ));
    }

    let total_bytes = resp.content_length().unwrap_or(0);
    if total_bytes > max_bytes {
        return Err(format!(
            "{label} 文件体积（{} MB）超出安全上限，已中止下载",
            total_bytes / (1024 * 1024)
        ));
    }

    let mut file = tokio::fs::File::create(dst_path)
        .await
        .map_err(|e| format!("创建临时下载文件失败: {e}"))?;
    let mut downloaded: u64 = 0;
    let mut last_emit = std::time::Instant::now();
    let mut last_emitted_bytes: u64 = 0;

    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("下载 {label} 网络中断，请重试 ({e})"))?
    {
        if cancel_flag.load(Ordering::SeqCst) {
            return Err("已取消 FFmpeg 下载".to_string());
        }
        downloaded = downloaded.saturating_add(chunk.len() as u64);
        if downloaded > max_bytes {
            return Err(format!("{label} 下载体积超过安全上限，已安全中止"));
        }
        file.write_all(&chunk)
            .await
            .map_err(|e| format!("写入下载缓存失败: {e}"))?;

        if downloaded.saturating_sub(last_emitted_bytes) >= 128 * 1024
            || last_emit.elapsed() >= Duration::from_millis(160)
        {
            let ratio = if total_bytes > 0 {
                (downloaded as f64 / total_bytes as f64).clamp(0.0, 1.0)
            } else {
                0.5
            };
            let pct = pct_start + ratio * pct_span;
            let dl_mb = downloaded as f64 / (1024.0 * 1024.0);
            let msg = if total_bytes > 0 {
                let tot_mb = total_bytes as f64 / (1024.0 * 1024.0);
                format!("正在下载{label}：{dl_mb:.1} / {tot_mb:.1} MB…")
            } else {
                format!("正在下载{label}：已下载 {dl_mb:.1} MB…")
            };
            emit_ffmpeg_progress(app, "downloading", downloaded, total_bytes, pct, msg);
            last_emitted_bytes = downloaded;
            last_emit = std::time::Instant::now();
        }
    }

    file.flush()
        .await
        .map_err(|e| format!("刷新临时下载文件失败: {e}"))?;
    if cancel_flag.load(Ordering::SeqCst) {
        return Err("已取消扩展包下载".to_string());
    }
    Ok(downloaded)
}

#[tauri::command]
pub async fn download_official_ffmpeg(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<FfmpegPluginStatus, String> {
    let plan = current_official_ffmpeg_download_plan();
    if !plan.guide.auto_download_supported || plan.primary_zip_url.is_empty() {
        return Err("当前系统暂不支持一键下载，请展开高级选项手动导入本地扩展组件".to_string());
    }

    if state
        .ffmpeg_downloading
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err("全格式影音扩展包正在下载中，请稍候…".to_string());
    }
    let _busy_guard = AtomicDownloadFlagGuard(&state.ffmpeg_downloading);
    state.ffmpeg_download_cancel.store(false, Ordering::SeqCst);
    let cancel_flag = Arc::clone(&state.ffmpeg_download_cancel);

    let redirect_policy = reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 5 {
            attempt.error("重定向次数过多")
        } else if !is_allowed_ffmpeg_download_url(attempt.url()) {
            attempt.error("重定向目标不是安全的 HTTPS 地址")
        } else {
            attempt.follow()
        }
    });
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(600))
        .redirect(redirect_policy)
        .user_agent(format!("PinShot-Desktop/{APP_VERSION}"))
        .build()
        .map_err(|e| format!("初始化下载客户端失败: {e}"))?;

    let expected_zip_sha256 = if let Some(ref sha_url) = plan.primary_sha256_url {
        emit_ffmpeg_progress(
            &app,
            "checksum",
            0,
            0,
            2.0,
            "正在准备安装包安全校验…",
        );
        let parsed = reqwest::Url::parse(sha_url)
            .map_err(|e| format!("校验地址无效: {e}"))?;
        if !is_allowed_ffmpeg_download_url(&parsed) {
            return Err("校验地址不安全，已拒绝".to_string());
        }
        let mut resp = client
            .get(parsed)
            .send()
            .await
            .map_err(|e| format!("获取安装包校验信息失败，请检查网络连接 ({e})"))?;
        if !resp.status().is_success() {
            return Err(format!(
                "获取安装包校验信息失败 (HTTP {})，请稍后重试",
                resp.status()
            ));
        }
        const MAX_CHECKSUM_BYTES: usize = 8 * 1024;
        if resp.content_length().is_some_and(|cl| cl > MAX_CHECKSUM_BYTES as u64) {
            return Err("安装包校验信息体积异常，已中止自动安装".to_string());
        }
        let mut raw_bytes = Vec::new();
        while let Some(chunk) = resp
            .chunk()
            .await
            .map_err(|e| format!("读取安装包校验信息失败: {e}"))?
        {
            if raw_bytes.len().saturating_add(chunk.len()) > MAX_CHECKSUM_BYTES {
                return Err("安装包校验信息体积异常，已中止自动安装".to_string());
            }
            raw_bytes.extend_from_slice(&chunk);
        }
        let text = String::from_utf8_lossy(&raw_bytes);
        let digest = parse_sha256_text(&text).ok_or_else(|| {
            "安装包校验信息异常，为保障安全已中止自动安装".to_string()
        })?;
        Some(digest)
    } else {
        None
    };

    if cancel_flag.load(Ordering::SeqCst) {
        return Err("已取消扩展包下载".to_string());
    }

    let tmp_dir = state.app_data_dir.join("transcode_tmp");
    let _ = fs::create_dir_all(&tmp_dir);
    let dl_id = uuid::Uuid::new_v4().simple().to_string();
    let primary_zip_path = tmp_dir.join(format!("ffmpeg_official_{dl_id}.zip"));
    let _primary_guard = TempFileGuard::new(Some(primary_zip_path.clone()));

    let has_separate_ffprobe = plan.ffprobe_zip_url.is_some();
    let primary_span = if has_separate_ffprobe { 50.0 } else { 82.0 };
    emit_ffmpeg_progress(
        &app,
        "downloading",
        0,
        0,
        4.0,
        "正在连接下载全格式影音扩展包…",
    );
    let primary_bytes = download_url_to_temp_file(
        &client,
        &cancel_flag,
        &app,
        FfmpegDownloadTarget {
            url: &plan.primary_zip_url,
            dst_path: &primary_zip_path,
            max_bytes: plan.max_archive_bytes,
            label: "全格式影音扩展包",
            pct_start: 4.0,
            pct_span: primary_span,
        },
    )
    .await?;

    let mut ffprobe_zip_path_opt: Option<PathBuf> = None;
    let mut _ffprobe_guard = TempFileGuard::new(None);
    if let Some(ref probe_url) = plan.ffprobe_zip_url {
        let p = tmp_dir.join(format!("ffprobe_official_{dl_id}.zip"));
        _ffprobe_guard = TempFileGuard::new(Some(p.clone()));
        let _ = download_url_to_temp_file(
            &client,
            &cancel_flag,
            &app,
            FfmpegDownloadTarget {
                url: probe_url,
                dst_path: &p,
                max_bytes: plan.max_archive_bytes,
                label: "影音信息解析组件",
                pct_start: 54.0,
                pct_span: 32.0,
            },
        )
        .await?;
        ffprobe_zip_path_opt = Some(p);
    }

    emit_ffmpeg_progress(
        &app,
        "verifying",
        primary_bytes,
        primary_bytes,
        90.0,
        "正在进行安全校验并完成自动安装…",
    );

    let app_bg = app.clone();
    let p_zip = primary_zip_path.clone();
    let f_zip = ffprobe_zip_path_opt.clone();
    let sha_opt = expected_zip_sha256.clone();
    let status = tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let out = st
            .media_manager
            .install_ffmpeg_from_archives(&p_zip, sha_opt.as_deref(), f_zip.as_deref())
            .map_err(|e| e.to_string())?;
        st.media_stream_server
            .update_ffmpeg_binary(st.media_manager.verified_ffmpeg_binary());
        Ok::<FfmpegPluginStatus, String>(out)
    })
    .await
    .map_err(|e| format!("安装全格式影音扩展包异常: {e}"))??;

    emit_ffmpeg_progress(
        &app,
        "done",
        primary_bytes,
        primary_bytes,
        100.0,
        "全格式影音扩展包已安装就绪",
    );
    let _ = app.emit("ffmpeg-status-updated", &status);
    Ok(status)
}

#[tauri::command]
pub async fn install_ffmpeg_plugin(
    app: AppHandle,
    source_path: String,
    expected_sha256: String,
) -> Result<FfmpegPluginStatus, String> {
    let app_bg = app.clone();
    let status = tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let out = st
            .media_manager
            .install_ffmpeg_plugin(Path::new(source_path.trim()), &expected_sha256)
            .map_err(|e| e.to_string())?;
        st.media_stream_server
            .update_ffmpeg_binary(st.media_manager.verified_ffmpeg_binary());
        Ok::<FfmpegPluginStatus, String>(out)
    })
    .await
    .map_err(|e| format!("安装 FFmpeg 插件线程异常: {e}"))??;
    let _ = app.emit("ffmpeg-status-updated", &status);
    Ok(status)
}

#[tauri::command]
pub async fn uninstall_ffmpeg_plugin(app: AppHandle) -> Result<FfmpegPluginStatus, String> {
    let app_bg = app.clone();
    let status = tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        st.media_manager
            .uninstall_ffmpeg_plugin()
            .map_err(|e| e.to_string())?;
        st.media_stream_server.update_ffmpeg_binary(None);
        Ok::<FfmpegPluginStatus, String>(st.media_manager.ffmpeg_status())
    })
    .await
    .map_err(|e| format!("卸载 FFmpeg 插件线程异常: {e}"))??;
    let _ = app.emit("ffmpeg-status-updated", &status);
    Ok(status)
}

struct TempFileGuard(Option<PathBuf>);

impl TempFileGuard {
    fn new(path: Option<PathBuf>) -> Self {
        Self(path)
    }
    fn disarm(&mut self) {
        self.0 = None;
    }
    fn cleanup_now(&mut self) {
        if let Some(p) = self.0.take() {
            let _ = fs::remove_file(p);
        }
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        self.cleanup_now();
    }
}

fn export_media_file_with_policy(
    src_path: &Path,
    type_tag: &str,
    ext: &str,
    settings: &pinshot_core::AppSettings,
    explicit_target: Option<&str>,
    default_dir: &Path,
) -> Result<String, String> {
    if let Some(path_str) = explicit_target {
        let trimmed = path_str.trim();
        if !trimmed.is_empty() {
            let app_data_dir = crate::state::registered_app_data_dir()
                .unwrap_or_else(|| default_dir.to_path_buf());
            let allowed_exts: &[&str] = match ext.to_ascii_lowercase().as_str() {
                "gif" => &["gif"],
                "mp3" => &["mp3"],
                "webm" => &["webm", "mp4"],
                _ => &["mp4", "mov", "mkv", "webm"],
            };
            let safe_target =
                crate::state::validate_export_target_path(trimmed, allowed_exts, &app_data_dir)?;
            fs::copy(src_path, &safe_target).map_err(|e| format!("导出文件失败: {e}"))?;
            return Ok(safe_target.to_string_lossy().into_owned());
        }
    }
    let base = format_export_file_name(&settings.filename_template, type_tag, None, None);
    let file_name = format!("{base}.{ext}");
    let dst = copy_file_to_dir(default_dir, src_path, &file_name)
        .map_err(|e| format!("保存到存储目录失败: {e}"))?;
    Ok(dst.to_string_lossy().into_owned())
}

// --- Studio Recording Extensions: Window Picker, Restart, Live Markers, Camera Bubble & Video Studio ---

#[tauri::command]
pub async fn list_recordable_windows() -> Result<Vec<RecordableWindowInfo>, String> {
    tauri::async_runtime::spawn_blocking(platform_list_windows)
        .await
        .map_err(|e| format!("枚举可录制窗口线程异常: {e}"))
}

#[tauri::command]
pub async fn restart_screen_recording(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<RecordingState, String> {
    let saved_cfg = state
        .last_recording_config
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .or_else(|| {
            state
                .recording_state
                .lock()
                .ok()
                .map(|rs| rs.config.clone())
        });
    let _ = cancel_screen_recording(app.clone(), state.clone()).await;
    tokio::time::sleep(Duration::from_millis(140)).await;
    start_screen_recording(app, state, saved_cfg).await
}

#[tauri::command]
pub fn add_recording_marker(
    app: AppHandle,
    state: State<'_, AppState>,
    label: Option<String>,
) -> Result<RecordingMarker, String> {
    let marker = {
        let guard = state
            .video_recorder
            .lock()
            .map_err(|_| "video_recorder lock poisoned".to_string())?;
        let rec = guard
            .as_ref()
            .ok_or_else(|| "当前没有正在进行的录屏会话，无法打点标记".to_string())?;
        rec.add_marker(label.unwrap_or_default())
    };
    if let Ok(mut rs) = state.recording_state.lock() {
        rs.marker_count = rs.marker_count.saturating_add(1);
    }
    let _ = app.emit("recording-marker-added", &marker);
    let sec = (marker.t_ms as f64) / 1000.0;
    windows::maybe_show_tray_toast(
        &app,
        &state,
        &format!("已标记 · {}", marker.label),
        &format!("时间点 {:.1}s（停止录屏后可在演播室一键跳转）", sec),
        "info",
    );
    Ok(marker)
}

#[tauri::command]
pub fn get_camera_bubble_config(state: State<'_, AppState>) -> Result<CameraBubbleConfig, String> {
    state
        .camera_bubble_config
        .lock()
        .map(|g| g.clone())
        .map_err(|_| "camera_bubble_config lock poisoned".to_string())
}

#[tauri::command]
pub async fn open_camera_bubble(
    app: AppHandle,
    state: State<'_, AppState>,
    config: Option<CameraBubbleConfig>,
) -> Result<CameraBubbleConfig, String> {
    let next_cfg = {
        let mut guard = state
            .camera_bubble_config
            .lock()
            .map_err(|_| "camera_bubble_config lock poisoned".to_string())?;
        if let Some(mut incoming) = config {
            incoming.enabled = true;
            *guard = incoming;
        } else {
            guard.enabled = true;
        }
        guard.clone()
    };
    let settings_snap = state.settings.lock().ok().map(|mut settings| {
        settings.camera_bubble = next_cfg.clone();
        settings.clone()
    });
    if let Some(snap) = settings_snap {
        let app_bg = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            app_bg.state::<AppState>().persist_settings(&snap);
        });
    }
    let disp_opt = state
        .settings
        .lock()
        .ok()
        .and_then(|s| (s.selected_display_id >= 0).then_some(s.selected_display_id as u32));
    let (matched, displays) =
        tauri::async_runtime::spawn_blocking(move || resolve_display_and_all(disp_opt))
            .await
            .map_err(|e| format!("查询显示器失败: {e}"))?;
    let target_disp = (!displays.is_empty()).then_some(matched);
    windows::open_camera_bubble_window(&app, &next_cfg, target_disp.as_ref())?;
    Ok(next_cfg)
}

#[tauri::command]
pub fn close_camera_bubble(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<CameraBubbleConfig, String> {
    let next_cfg = {
        let mut guard = state
            .camera_bubble_config
            .lock()
            .map_err(|_| "camera_bubble_config lock poisoned".to_string())?;
        guard.enabled = false;
        guard.clone()
    };
    let settings_snap = state.settings.lock().ok().map(|mut settings| {
        settings.camera_bubble = next_cfg.clone();
        settings.clone()
    });
    if let Some(snap) = settings_snap {
        let app_bg = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            app_bg.state::<AppState>().persist_settings(&snap);
        });
    }
    windows::close_camera_bubble_window(&app);
    let _ = app.emit("camera-bubble-updated", &next_cfg);
    Ok(next_cfg)
}

#[tauri::command]
pub async fn update_camera_bubble(
    app: AppHandle,
    state: State<'_, AppState>,
    config: CameraBubbleConfig,
) -> Result<CameraBubbleConfig, String> {
    if !config.enabled {
        return close_camera_bubble(app, state);
    }
    open_camera_bubble(app, state, Some(config)).await
}

#[tauri::command]
pub async fn load_video_studio_project(
    app: AppHandle,
    state: State<'_, AppState>,
    video_path: Option<String>,
) -> Result<VideoStudioProject, String> {
    let resolved_path = resolve_target_video_path(&state, video_path.as_deref())?;
    let auto_zoom_default = state
        .settings
        .lock()
        .map(|s| s.recording_auto_zoom)
        .unwrap_or(true);
    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let path = Path::new(&resolved_path);
        let proj_p = studio_project_path(path);
        let sidecar_p = telemetry_sidecar_path(path);
        let telemetry: RecordingTelemetrySidecar = if sidecar_p.is_file() {
            fs::read_to_string(&sidecar_p)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default()
        } else {
            RecordingTelemetrySidecar::default()
        };

        if proj_p.is_file() {
            if let Ok(raw) = fs::read_to_string(&proj_p) {
                if let Ok(mut existing) = serde_json::from_str::<VideoStudioProject>(&raw) {
                    existing.video_path = resolved_path.clone();
                    if existing.telemetry.cursor_samples.is_empty()
                        && !telemetry.cursor_samples.is_empty()
                    {
                        existing.telemetry = telemetry;
                    }
                    return Ok(existing);
                }
            }
        }

        let st = app_bg.state::<AppState>();
        let probe = st
            .media_manager
            .probe_video(path)
            .map_err(|e| e.to_string())?;
        Ok(build_default_studio_project(
            resolved_path,
            probe.width,
            probe.height,
            probe.duration_ms,
            telemetry,
            auto_zoom_default,
        ))
    })
    .await
    .map_err(|e| format!("加载演播室工程线程异常: {e}"))?
}

#[tauri::command]
pub async fn save_video_studio_project(
    state: State<'_, AppState>,
    project: VideoStudioProject,
) -> Result<String, String> {
    if project.video_path.trim().is_empty() {
        return Err("演播室工程缺少源视频路径".to_string());
    }
    let app_data_dir = state.app_data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let video_p = Path::new(project.video_path.trim());
        if !video_p.is_file() {
            return Err("源视频文件不存在，无法保存演播室工程".to_string());
        }
        let proj_p = studio_project_path(video_p);
        let safe_proj = crate::state::validate_export_target_path(
            &proj_p.to_string_lossy(),
            &["json"],
            &app_data_dir,
        )?;
        let json = serde_json::to_string_pretty(&project)
            .map_err(|e| format!("序列化演播室工程失败: {e}"))?;
        fs::write(&safe_proj, json).map_err(|e| format!("写入演播室工程失败: {e}"))?;
        Ok::<String, String>(safe_proj.to_string_lossy().into_owned())
    })
    .await
    .map_err(|e| format!("保存演播室工程线程异常: {e}"))?
}

#[tauri::command]
pub fn generate_studio_auto_zooms(
    project: VideoStudioProject,
    default_scale: Option<f32>,
) -> Result<Vec<StudioZoomSegment>, String> {
    let dur = project
        .duration_ms
        .max(project.telemetry.duration_ms)
        .max(500);
    Ok(generate_auto_zoom_segments(
        &project.telemetry,
        dur,
        default_scale.unwrap_or(1.85),
    ))
}

#[tauri::command]
pub async fn export_studio_video(
    app: AppHandle,
    state: State<'_, AppState>,
    request: StudioExportRequest,
) -> Result<StudioExportResult, String> {
    ensure_pro_or_paywall_async(&app, &state, ProFeatureKey::ScreenRecord, "演播室成片导出")
        .await?;
    if request.project.video_path.trim().is_empty() {
        return Err("缺少源录屏文件路径，无法导出".to_string());
    }
    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
    let ext = match request.format {
        StudioExportFormat::Gif => "gif",
        StudioExportFormat::Mp4H264 | StudioExportFormat::Mp4H265 => "mp4",
    };
    let mime = if ext == "gif" { "image/gif" } else { "video/mp4" };
    let tmp_out = state
        .app_data_dir
        .join("transcode_tmp")
        .join(format!("studio_{}.{ext}", uuid::Uuid::new_v4().simple()));

    let app_bg = app.clone();
    let req_bg = request.clone();
    let tmp_bg = tmp_out.clone();
    let (final_path, probe) = tauri::async_runtime::spawn_blocking(move || {
        let _tmp_guard = TempFileGuard::new(Some(tmp_bg.clone()));
        let st = app_bg.state::<AppState>();
        // Persist latest project state alongside source recording automatically (only when
        // the source recording exists and the sidecar path passes export safety validation).
        let src_video_path = Path::new(req_bg.project.video_path.trim());
        if src_video_path.is_file() {
            let sidecar_target = studio_project_path(src_video_path);
            if let Ok(safe_sidecar) = crate::state::validate_export_target_path(
                &sidecar_target.to_string_lossy(),
                &["json"],
                &st.app_data_dir,
            ) {
                if let Ok(json) = serde_json::to_string_pretty(&req_bg.project) {
                    let _ = fs::write(safe_sidecar, json);
                }
            }
        }
        let app_emit = app_bg.clone();
        let probe = st
            .media_manager
            .export_studio_video(&req_bg, &tmp_bg, move |prog| {
                let _ = app_emit.emit_to(
                    windows::WINDOW_VIDEO_PREVIEW,
                    "studio-export-progress",
                    &prog,
                );
            })
            .map_err(|e| e.to_string())?;

        let default_dir = if ext == "gif" {
            st.effective_images_dir()
        } else {
            st.effective_videos_dir()
        };
        let final_path = export_media_file_with_policy(
            &tmp_bg,
            "Studio",
            ext,
            &settings,
            req_bg.target_path.as_deref(),
            &default_dir,
        )?;
        let _ = fs::remove_file(&tmp_bg);
        Ok::<_, String>((final_path, probe))
    })
    .await
    .map_err(|e| format!("演播室导出线程异常: {e}"))??;

    let mut uploaded_url = String::new();
    if request.upload_after {
        uploaded_url = crate::commands::upload::upload_media_file_for_share(
            &app,
            Path::new(&final_path),
            mime,
        )
        .await?;
    }

    let toast_title = if !uploaded_url.is_empty() {
        "演播室成片已导出并复制分享链接"
    } else {
        "演播室成片导出成功"
    };
    let toast_sub = if !uploaded_url.is_empty() {
        uploaded_url.as_str()
    } else {
        final_path.as_str()
    };
    windows::show_action_result_toast(&app, &state, toast_title, toast_sub, "success");

    Ok(StudioExportResult {
        output_path: final_path,
        width: probe.width,
        height: probe.height,
        duration_ms: probe.duration_ms,
        file_size_bytes: probe.file_size_bytes,
        uploaded_url,
    })
}

#[tauri::command]
pub fn import_srt_captions(srt_text: String) -> Result<Vec<StudioCaptionCue>, String> {
    Ok(core_parse_srt_captions(&srt_text))
}

#[tauri::command]
pub fn export_srt_captions(cues: Vec<StudioCaptionCue>) -> Result<String, String> {
    Ok(core_export_srt_captions(&cues))
}
