use crate::commands::capture::{
    open_frame_in_reannotate_overlay_async, save_frame_with_policy, scroll_coordinator_slot,
    stop_external_scroll_driver_internal, CaptureActionResponse,
};
use crate::commands::pin::create_and_open_pin;
use crate::state::{ActiveScrollSession, AppState};
use crate::windows;
use base64::{engine::general_purpose::STANDARD as BASE64_STANDARD, Engine as _};
use pinshot_core::stitch::{detect_active_scroll_subviewport, ScrollSubViewport};
use pinshot_core::{
    apply_keep_ranges_to_clip_segments, build_default_studio_project,
    detect_audio_silence_keep_segments, export_srt_captions as core_export_srt_captions,
    format_export_file_name, generate_auto_zoom_segments, generate_cursor_bezier_auto_zooms,
    parse_srt_captions as core_parse_srt_captions, AudioInputDeviceInfo, AudioLevelPayload,
    CameraBubbleConfig, CaptureHistoryItem, CaptureHistoryKind, ClickEvent, CursorSample,
    CursorTrackPoint, DisplayTargetInfo, FfmpegDetectedCandidate, FfmpegDownloadGuide,
    FfmpegDownloadProgress, FfmpegPluginStatus, GifRecordingConfig, GifRecordingState,
    GifRecordingStatus, ImageUploadProvider, ProFeatureKey, RecordableWindowInfo, RecordingConfig,
    RecordingMarker, RecordingState, RecordingStatus, RecordingTargetKind,
    RecordingTelemetrySidecar, RecordingWorkflowMode, RectArea, ScrollStitchProgress,
    SilenceAutoCutResult, StudioCaptionCue, StudioExportFormat, StudioExportRequest,
    StudioExportResult, StudioZoomSegment, VideoExportSession, VideoSegmentRequest,
    VideoStudioProject, VideoTranscodeProfile, VideoTrimSpeedRequest, APP_VERSION,
};
use pinshot_media::{
    current_official_ffmpeg_download_plan, parse_sha256_text, studio_project_path,
    telemetry_sidecar_path,
};
use pinshot_platform::desktop_env::{RecordingDndGuard, TempCleanWallpaperGuard};
use pinshot_platform::input_hud::{
    read_cursor_track_sidecar, write_cursor_track_sidecar, ActiveCursorTrajectoryRecorder,
    AudioLevelSamplerFn, CursorTrackSidecar,
};
use pinshot_platform::{
    copy_file_to_dir, copy_rgba_to_clipboard, copy_text_to_clipboard, decode_image_file,
    encode_rgba_png_fast, get_cursor_position_physical, get_window_bounds_by_id, list_displays,
    list_recordable_windows as platform_list_windows, now_epoch_ms, select_display_for_cursor,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

static CURSOR_TRACK_RECORDER: OnceLock<Mutex<Option<ActiveCursorTrajectoryRecorder>>> =
    OnceLock::new();

fn cursor_track_recorder_slot() -> &'static Mutex<Option<ActiveCursorTrajectoryRecorder>> {
    CURSOR_TRACK_RECORDER.get_or_init(|| Mutex::new(None))
}

fn start_cursor_trajectory_session(
    app: &AppHandle,
    cfg: &RecordingConfig,
    target_display: Option<&DisplayTargetInfo>,
) {
    let disp_rect = target_display
        .map(|d| (d.x, d.y, d.width_px.max(16), d.height_px.max(16)))
        .unwrap_or((0, 0, cfg.video_width.max(320), cfg.video_height.max(240)));

    let origin_rect = if cfg.target_kind == RecordingTargetKind::Window {
        cfg.target_window_id
            .and_then(get_window_bounds_by_id)
            .unwrap_or(disp_rect)
    } else if cfg.is_region && cfg.region.width >= 32 && cfg.region.height >= 32 {
        (
            disp_rect.0.saturating_add(cfg.region.x),
            disp_rect.1.saturating_add(cfg.region.y),
            cfg.region.width,
            cfg.region.height,
        )
    } else {
        disp_rect
    };

    let target_wid = if cfg.target_kind == RecordingTargetKind::Window {
        cfg.target_window_id
    } else {
        None
    };

    let app_audio = app.clone();
    let sampler: AudioLevelSamplerFn = Arc::new(move || {
        let st = app_audio.try_state::<AppState>()?;
        let guard = st.video_recorder.lock().ok()?;
        let rec = guard.as_ref()?;
        if !rec.is_recording_active() || rec.is_paused() {
            return None;
        }
        let (mic, sys) = rec.get_audio_levels();
        let eff_mic = if rec.is_mic_muted() { 0.0 } else { mic };
        Some(eff_mic.max(sys).clamp(0.0, 1.0))
    });

    let next_rec = ActiveCursorTrajectoryRecorder::start(origin_rect, target_wid, Some(sampler));
    if let Ok(mut guard) = cursor_track_recorder_slot().lock() {
        if let Some(prev) = guard.replace(next_rec) {
            let _ = prev.stop_and_build(0);
        }
    }
}

fn set_cursor_trajectory_paused(paused: bool) {
    if let Ok(guard) = cursor_track_recorder_slot().lock() {
        if let Some(rec) = guard.as_ref() {
            rec.set_paused(paused);
        }
    }
}

fn take_and_stop_cursor_trajectory(duration_ms: u64) -> Option<CursorTrackSidecar> {
    let taken = cursor_track_recorder_slot()
        .lock()
        .ok()
        .and_then(|mut guard| guard.take());
    taken.map(|rec| rec.stop_and_build(duration_ms))
}

fn hydrate_telemetry_from_cursor_track(
    telemetry: &mut RecordingTelemetrySidecar,
    track: &CursorTrackSidecar,
) {
    if telemetry.duration_ms == 0 && track.duration_ms > 0 {
        telemetry.duration_ms = track.duration_ms;
    }
    if telemetry.cursor_samples.is_empty() && !track.samples.is_empty() {
        telemetry.cursor_samples = track
            .samples
            .iter()
            .map(|s| CursorSample {
                t_ms: s.t_ms,
                x: s.norm_x,
                y: s.norm_y,
                pressed: s.clicked,
            })
            .collect();
    }
    if telemetry.clicks.is_empty() && !track.samples.is_empty() {
        let mut prev_clicked = false;
        for s in &track.samples {
            if s.clicked && !prev_clicked {
                telemetry.clicks.push(ClickEvent {
                    t_ms: s.t_ms,
                    x: s.norm_x,
                    y: s.norm_y,
                    button: "left".to_string(),
                });
            }
            prev_clicked = s.clicked;
        }
    }
}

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

    stop_external_scroll_driver_internal();
    if let Ok(mut coord) = scroll_coordinator_slot().lock() {
        if let Some(prev_h) = coord.horizontal_session.take() {
            tauri::async_runtime::spawn_blocking(move || prev_h.cancel());
        }
        coord.direction = "vertical".to_string();
        coord.last_display_id = if all_displays.is_empty() {
            display_id
        } else {
            Some(target_display.display_id)
        };
        coord.last_origin = (target_display.x, target_display.y);
        coord.last_scale = target_display.scale_factor;
        coord.last_region = region;
        coord.last_max_span = max_h;
    }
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
    let mut external_active = false;
    if let Ok(coord) = scroll_coordinator_slot().lock() {
        if let Some(ref h_sess) = coord.horizontal_session {
            return Ok(h_sess.progress_snapshot());
        }
        external_active = coord.direction == "vertical" && !coord.session_driver_idle();
    }
    let guard = state
        .scroll_session
        .lock()
        .map_err(|_| "scroll_session lock poisoned".to_string())?;
    let mut snap = guard
        .as_ref()
        .map(ActiveScrollSession::progress_snapshot)
        .unwrap_or_default();
    if external_active {
        snap.auto_scroll_active = true;
    }
    Ok(snap)
}

#[tauri::command]
pub fn toggle_scroll_auto(
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<ScrollStitchProgress, String> {
    if !enabled {
        stop_external_scroll_driver_internal();
    }
    if let Ok(coord) = scroll_coordinator_slot().lock() {
        if let Some(ref h_sess) = coord.horizontal_session {
            return Ok(h_sess.set_auto_driver(
                enabled,
                crate::commands::capture::ScrollSpeedPreset::Normal,
            ));
        }
    }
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
    let had_horizontal = scroll_coordinator_slot()
        .lock()
        .is_ok_and(|c| c.horizontal_session.is_some());
    let had_session = had_horizontal || state.is_scroll_capture_active();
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
    stop_external_scroll_driver_internal();
    let taken_horizontal = scroll_coordinator_slot()
        .lock()
        .ok()
        .and_then(|mut c| c.horizontal_session.take());

    let (is_horizontal, v_session_opt) = if taken_horizontal.is_some() {
        (true, None)
    } else {
        let s = state
            .scroll_session
            .lock()
            .map_err(|_| "scroll_session lock poisoned".to_string())?
            .take()
            .ok_or_else(|| "当前没有可完成的长截图会话".to_string())?;
        (false, Some(s))
    };

    windows::hide_scroll_hud(&app);
    windows::hide_recording_border(&app);
    let _ = app.emit("scroll-hud-updated", true);
    let compose_res = if let Some(h_sess) = taken_horizontal {
        tauri::async_runtime::spawn_blocking(move || h_sess.finish_and_compose()).await
    } else if let Some(session) = v_session_opt {
        tauri::async_runtime::spawn_blocking(move || session.finish_and_compose()).await
    } else {
        return Err("当前没有可完成的长截图会话".to_string());
    };
    windows::restore_pins_after_scroll(&app);
    let (frame, _prog) = compose_res.map_err(|e| format!("拼接长截图线程异常: {e}"))??;

    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
    let frame_arc = Arc::new(frame);
    let app_hist = app.clone();
    let frame_hist = Arc::clone(&frame_arc);
    let hist_prefix = if is_horizontal {
        "横向宽表长图"
    } else {
        "滚动长截图"
    };
    tauri::async_runtime::spawn_blocking(move || {
        let st = app_hist.state::<AppState>();
        st.save_capture_to_history_if_enabled(
            &frame_hist,
            &format!("{hist_prefix} ({}×{})", frame_hist.width, frame_hist.height),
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
    stop_external_scroll_driver_internal();
    let taken_h = scroll_coordinator_slot()
        .lock()
        .ok()
        .and_then(|mut c| c.horizontal_session.take());
    if let Some(h_sess) = taken_h {
        let _ = tauri::async_runtime::spawn_blocking(move || h_sess.cancel()).await;
    }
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
pub async fn set_gif_recording_paused(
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
pub async fn get_gif_recording_state(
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
    start_cursor_trajectory_session(&app, &cfg, target_display.as_ref());
    spawn_recording_vu_emitter(&app, &state);
    record_active_pip_target_video_path(&st.output_file_path);
    let _ = app.emit(
        "camera-pip-recording-sync",
        &CameraPipRecordingSyncPayload {
            active: true,
            paused: false,
            canceled: false,
            video_path: st.output_file_path.clone(),
            started_at: st.started_at,
        },
    );
    let _ = app.emit(&format!("{}-updated", windows::WINDOW_RECORDER_BAR), true);
    Ok(st)
}

#[tauri::command]
pub async fn hide_recorder_bar(app: AppHandle) -> Result<(), String> {
    windows::hide_recorder_bar_window(&app);
    let _ = app.emit("recorder-bar-hidden", true);
    Ok(())
}

#[tauri::command]
pub async fn show_recorder_bar(app: AppHandle, state: State<'_, AppState>) -> Result<bool, String> {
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
    set_cursor_trajectory_paused(paused);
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

    let active_pip_video_path = state
        .recording_state
        .lock()
        .ok()
        .map(|rs| rs.output_file_path.clone())
        .unwrap_or_default();
    if !active_pip_video_path.is_empty() {
        record_active_pip_target_video_path(&active_pip_video_path);
    }
    let _ = app.emit(
        "camera-pip-recording-sync",
        &CameraPipRecordingSyncPayload {
            active: false,
            paused: false,
            canceled: false,
            video_path: active_pip_video_path,
            started_at: 0,
        },
    );

    state.stop_recording_vu_emitter();
    let _ = take_and_stop_cursor_trajectory(0);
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
        let track_sidecar_opt = take_and_stop_cursor_trajectory(probe.duration_ms);
        if let Some(ref track_sc) = track_sidecar_opt {
            if !track_sc.samples.is_empty() || !track_sc.audio_rms_db.is_empty() {
                let _ = write_cursor_track_sidecar(&probe.path, track_sc);
            }
        }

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
        let (mut has_telemetry, marker_count) = if sidecar_p.is_file() {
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
        if !has_telemetry
            && track_sidecar_opt
                .as_ref()
                .is_some_and(|t| !t.samples.is_empty())
        {
            has_telemetry = true;
        }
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
    let canceled_pip_path = state
        .recording_state
        .lock()
        .ok()
        .map(|rs| rs.output_file_path.clone())
        .unwrap_or_default();
    let _ = app.emit(
        "camera-pip-recording-sync",
        &CameraPipRecordingSyncPayload {
            active: false,
            paused: false,
            canceled: true,
            video_path: canceled_pip_path,
            started_at: 0,
        },
    );
    state.stop_recording_vu_emitter();
    let _ = take_and_stop_cursor_trajectory(0);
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
        let (mut has_telemetry, marker_count) = if sidecar_p.is_file() {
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
        if !has_telemetry
            && read_cursor_track_sidecar(path).is_some_and(|t| !t.samples.is_empty())
        {
            has_telemetry = true;
        }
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

fn resolve_effective_ffmpeg_download_plan() -> pinshot_media::OfficialFfmpegDownloadPlan {
    #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
    let mut plan = current_official_ffmpeg_download_plan();
    #[cfg(target_os = "linux")]
    {
        if !plan.guide.auto_download_supported || plan.primary_zip_url.is_empty() {
            let (arch_slug, tar_url) = if cfg!(target_arch = "aarch64") {
                (
                    "arm64",
                    "https://johnvansickle.com/ffmpeg/releases/ffmpeg-release-arm64-static.tar.xz",
                )
            } else {
                (
                    "amd64",
                    "https://johnvansickle.com/ffmpeg/releases/ffmpeg-release-amd64-static.tar.xz",
                )
            };
            plan.guide.auto_download_supported = true;
            plan.guide.platform_label = format!("Linux ({arch_slug} · 官方正式版静态包 · 含 ffmpeg 与 ffprobe)");
            plan.guide.estimated_size_label = "约 40–65 MB".to_string();
            plan.primary_zip_url = tar_url.to_string();
        }
    }
    plan
}

fn linux_ffmpeg_static_tar_xz_fallback_url() -> Option<&'static str> {
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        Some("https://johnvansickle.com/ffmpeg/releases/ffmpeg-release-amd64-static.tar.xz")
    }
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    {
        Some("https://johnvansickle.com/ffmpeg/releases/ffmpeg-release-arm64-static.tar.xz")
    }
    #[cfg(not(all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64")
    )))]
    {
        None
    }
}

fn find_extracted_file_recursive(root: &Path, target_name: &str, depth: usize) -> Option<PathBuf> {
    if depth > 6 {
        return None;
    }
    let entries = fs::read_dir(root).ok()?;
    for ent in entries.flatten() {
        let p = ent.path();
        let Ok(sm) = fs::symlink_metadata(&p) else {
            continue;
        };
        if sm.file_type().is_symlink() {
            continue;
        }
        if sm.is_file() {
            if p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n == target_name)
            {
                return Some(p);
            }
        } else if sm.is_dir() {
            if let Some(found) = find_extracted_file_recursive(&p, target_name, depth + 1) {
                return Some(found);
            }
        }
    }
    None
}

fn install_ffmpeg_from_tar_xz_archive(
    st: &AppState,
    archive_path: &Path,
) -> Result<FfmpegPluginStatus, String> {
    if !archive_path.is_file() {
        return Err("已下载的 Linux FFmpeg tar.xz 静态包不存在".to_string());
    }
    let list_out = Command::new("tar")
        .args(["-tJf"])
        .arg(archive_path)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("校验 tar.xz 压缩包清单失败: {e}"))?;
    if !list_out.status.success() {
        return Err("tar.xz 静态包格式无效或系统缺少 xz 解压支持".to_string());
    }
    let listing = String::from_utf8_lossy(&list_out.stdout);
    for line in listing.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with('/')
            || trimmed.starts_with('\\')
            || trimmed.split('/').any(|seg| seg == "..")
        {
            return Err("压缩包包含不安全路径，已拒绝解压".to_string());
        }
    }

    let staging_dir = st
        .app_data_dir
        .join("transcode_tmp")
        .join(format!("ffmpeg_tar_stage_{}", uuid::Uuid::new_v4().simple()));
    fs::create_dir_all(&staging_dir).map_err(|e| format!("创建临时解压目录失败: {e}"))?;

    struct DirCleanupGuard(PathBuf);
    impl Drop for DirCleanupGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _dir_guard = DirCleanupGuard(staging_dir.clone());

    let extract_status = Command::new("tar")
        .args(["-xJf"])
        .arg(archive_path)
        .arg("-C")
        .arg(&staging_dir)
        .args(["--no-same-owner", "--no-same-permissions"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| format!("解压 Linux FFmpeg tar.xz 静态包失败: {e}"))?;
    if !extract_status.success() {
        return Err("解压 Linux FFmpeg tar.xz 静态包失败".to_string());
    }

    let extracted_ffmpeg = find_extracted_file_recursive(&staging_dir, "ffmpeg", 0)
        .ok_or_else(|| "静态包中未找到可执行的 ffmpeg 文件".to_string())?;
    let extracted_ffprobe = find_extracted_file_recursive(&staging_dir, "ffprobe", 0);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let _ = fs::set_permissions(&extracted_ffmpeg, fs::Permissions::from_mode(0o755));
        if let Some(ref probe) = extracted_ffprobe {
            let _ = fs::set_permissions(probe, fs::Permissions::from_mode(0o755));
        }
    }

    let sha256 = pinshot_media::compute_file_sha256(&extracted_ffmpeg).map_err(|e| e.to_string())?;
    let status = st
        .media_manager
        .install_ffmpeg_plugin(&extracted_ffmpeg, &sha256)
        .map_err(|e| e.to_string())?;

    if let Some(probe_src) = extracted_ffprobe {
        if let Some(parent) = Path::new(&status.binary_path).parent() {
            let probe_dst = parent.join("ffprobe");
            if fs::copy(&probe_src, &probe_dst).is_ok() {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt as _;
                    let _ = fs::set_permissions(&probe_dst, fs::Permissions::from_mode(0o755));
                }
            }
        }
    }

    st.media_stream_server
        .update_ffmpeg_binary(st.media_manager.verified_ffmpeg_binary());
    Ok(status)
}

#[tauri::command]
pub fn get_ffmpeg_download_guide() -> FfmpegDownloadGuide {
    resolve_effective_ffmpeg_download_plan().guide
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
    let plan = resolve_effective_ffmpeg_download_plan();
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
    let primary_is_tar_xz = plan.primary_zip_url.to_ascii_lowercase().ends_with(".tar.xz");
    let primary_ext = if primary_is_tar_xz { "tar.xz" } else { "zip" };
    let primary_zip_path = tmp_dir.join(format!("ffmpeg_official_{dl_id}.{primary_ext}"));
    let _primary_guard = TempFileGuard::new(Some(primary_zip_path.clone()));

    let has_separate_ffprobe = !primary_is_tar_xz && plan.ffprobe_zip_url.is_some();
    let primary_span = if has_separate_ffprobe { 50.0 } else { 82.0 };
    emit_ffmpeg_progress(
        &app,
        "downloading",
        0,
        0,
        4.0,
        "正在连接下载全格式影音扩展包…",
    );
    let primary_dl_res = download_url_to_temp_file(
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
    .await;

    let (primary_bytes, use_tar_xz_archive, active_archive_path, ffprobe_zip_path_opt, _fallback_guard, _ffprobe_guard) =
        match primary_dl_res {
            Ok(bytes) => {
                let mut probe_opt: Option<PathBuf> = None;
                let mut probe_guard = TempFileGuard::new(None);
                if has_separate_ffprobe {
                    if let Some(ref probe_url) = plan.ffprobe_zip_url {
                        let p = tmp_dir.join(format!("ffprobe_official_{dl_id}.zip"));
                        probe_guard = TempFileGuard::new(Some(p.clone()));
                        if download_url_to_temp_file(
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
                        .await
                        .is_ok()
                        {
                            probe_opt = Some(p);
                        }
                    }
                }
                (
                    bytes,
                    primary_is_tar_xz,
                    primary_zip_path.clone(),
                    probe_opt,
                    TempFileGuard::new(None),
                    probe_guard,
                )
            }
            Err(primary_err) => {
                if let Some(fallback_url) = linux_ffmpeg_static_tar_xz_fallback_url() {
                    if !cancel_flag.load(Ordering::SeqCst) && fallback_url != plan.primary_zip_url {
                        let fb_path = tmp_dir.join(format!("ffmpeg_linux_static_{dl_id}.tar.xz"));
                        let fb_guard = TempFileGuard::new(Some(fb_path.clone()));
                        emit_ffmpeg_progress(
                            &app,
                            "downloading",
                            0,
                            0,
                            8.0,
                            "主线路不可用，正在切换 Linux 官方静态包源下载…",
                        );
                        let fb_bytes = download_url_to_temp_file(
                            &client,
                            &cancel_flag,
                            &app,
                            FfmpegDownloadTarget {
                                url: fallback_url,
                                dst_path: &fb_path,
                                max_bytes: plan.max_archive_bytes,
                                label: "Linux 全格式影音静态包",
                                pct_start: 8.0,
                                pct_span: 78.0,
                            },
                        )
                        .await?;
                        (fb_bytes, true, fb_path, None, fb_guard, TempFileGuard::new(None))
                    } else {
                        return Err(primary_err);
                    }
                } else {
                    return Err(primary_err);
                }
            }
        };

    emit_ffmpeg_progress(
        &app,
        "verifying",
        primary_bytes,
        primary_bytes,
        90.0,
        "正在进行安全校验并完成自动安装…",
    );

    let app_bg = app.clone();
    let p_archive = active_archive_path;
    let f_zip = ffprobe_zip_path_opt;
    let sha_opt = expected_zip_sha256.clone();
    let status = tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let out = if use_tar_xz_archive {
            install_ffmpeg_from_tar_xz_archive(&st, &p_archive)?
        } else {
            let installed = st
                .media_manager
                .install_ffmpeg_from_archives(&p_archive, sha_opt.as_deref(), f_zip.as_deref())
                .map_err(|e| e.to_string())?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt as _;
                if !installed.binary_path.is_empty() {
                    let _ = fs::set_permissions(&installed.binary_path, fs::Permissions::from_mode(0o755));
                }
            }
            installed
        };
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
pub async fn add_recording_marker(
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
pub async fn close_camera_bubble(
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
        return close_camera_bubble(app, state).await;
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
        let mut telemetry: RecordingTelemetrySidecar = if sidecar_p.is_file() {
            fs::read_to_string(&sidecar_p)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default()
        } else {
            RecordingTelemetrySidecar::default()
        };
        if let Some(track_sc) = read_cursor_track_sidecar(path) {
            hydrate_telemetry_from_cursor_track(&mut telemetry, &track_sc);
        }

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

// --- Item 10: Synchronized Camera PiP Sidecar & Post-Production Studio Track ---

static LAST_PIP_TARGET_VIDEO_PATH: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();

fn last_pip_video_path_slot() -> &'static Mutex<Option<PathBuf>> {
    LAST_PIP_TARGET_VIDEO_PATH.get_or_init(|| Mutex::new(None))
}

fn record_active_pip_target_video_path(raw: &str) {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return;
    }
    if let Ok(mut guard) = last_pip_video_path_slot().lock() {
        *guard = Some(PathBuf::from(trimmed));
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CameraPipRecordingSyncPayload {
    pub active: bool,
    pub paused: bool,
    pub canceled: bool,
    pub video_path: String,
    pub started_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CameraPipHiddenRange {
    pub id: String,
    pub start_ms: u64,
    pub end_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CameraPipTrackInfo {
    pub version: u32,
    pub video_path: String,
    pub pip_video_path: String,
    pub pip_media_id: String,
    pub enabled: bool,
    pub corner: String,
    pub scale: f32,
    pub shape: String,
    pub mirrored: bool,
    #[serde(default)]
    pub bokeh_mode: String,
    #[serde(default)]
    pub beauty_enabled: bool,
    #[serde(default)]
    pub hidden_segment_ids: Vec<String>,
    #[serde(default)]
    pub hidden_ranges: Vec<CameraPipHiddenRange>,
    pub duration_ms: u64,
    pub updated_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveCameraPipSidecarRequest {
    #[serde(default)]
    pub video_path: Option<String>,
    #[serde(default)]
    pub webm_base64: Option<String>,
    #[serde(default)]
    pub local_pip_video_path: Option<String>,
    #[serde(default)]
    pub corner: Option<String>,
    #[serde(default)]
    pub scale: Option<f32>,
    #[serde(default)]
    pub shape: Option<String>,
    #[serde(default)]
    pub mirrored: Option<bool>,
    #[serde(default)]
    pub bokeh_mode: Option<String>,
    #[serde(default)]
    pub beauty_enabled: Option<bool>,
    #[serde(default)]
    pub duration_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCameraPipTrackRequest {
    #[serde(default)]
    pub video_path: Option<String>,
    #[serde(default)]
    pub enabled: Option<bool>,
    #[serde(default)]
    pub corner: Option<String>,
    #[serde(default)]
    pub scale: Option<f32>,
    #[serde(default)]
    pub shape: Option<String>,
    #[serde(default)]
    pub mirrored: Option<bool>,
    #[serde(default)]
    pub hidden_segment_ids: Option<Vec<String>>,
    #[serde(default)]
    pub hidden_ranges: Option<Vec<CameraPipHiddenRange>>,
}

pub(crate) fn camera_pip_meta_sidecar_path(video_path: &Path) -> PathBuf {
    let mut os = video_path.as_os_str().to_os_string();
    os.push(".cam.json");
    PathBuf::from(os)
}

pub(crate) fn camera_pip_webm_sidecar_path(video_path: &Path) -> PathBuf {
    let mut os = video_path.as_os_str().to_os_string();
    os.push(".cam.webm");
    PathBuf::from(os)
}

fn normalize_pip_corner(raw: Option<&str>) -> String {
    match raw.unwrap_or("bottom_right").trim().to_ascii_lowercase().as_str() {
        "bottom_left" | "左下" => "bottom_left".to_string(),
        "top_left" | "左上" => "top_left".to_string(),
        "top_right" | "右上" => "top_right".to_string(),
        _ => "bottom_right".to_string(),
    }
}

fn normalize_pip_shape(raw: Option<&str>) -> String {
    match raw.unwrap_or("circle").trim().to_ascii_lowercase().as_str() {
        "superellipse" | "rounded" | "超椭圆圆角" => "superellipse".to_string(),
        "portrait" | "wide" | "竖屏半身" => "portrait".to_string(),
        _ => "circle".to_string(),
    }
}

fn resolve_pip_host_video_path(state: &AppState, explicit: Option<&str>) -> Result<PathBuf, String> {
    if let Some(raw) = explicit.map(str::trim).filter(|s| !s.is_empty()) {
        let pb = PathBuf::from(raw);
        if pb.is_file() || pb.parent().is_some_and(Path::is_dir) {
            return Ok(pb);
        }
        if let Some(found) = state.resolve_existing_media_path(raw, CaptureHistoryKind::Recording) {
            return Ok(found);
        }
    }
    if let Ok(rs) = state.recording_state.lock() {
        let active = rs.output_file_path.trim();
        if !active.is_empty() {
            return Ok(PathBuf::from(active));
        }
    }
    if let Ok(guard) = last_pip_video_path_slot().lock() {
        if let Some(ref p) = *guard {
            return Ok(p.clone());
        }
    }
    let fallback = resolve_target_video_path(state, None)?;
    Ok(PathBuf::from(fallback))
}

#[tauri::command]
pub async fn save_camera_pip_sidecar(
    app: AppHandle,
    state: State<'_, AppState>,
    request: SaveCameraPipSidecarRequest,
) -> Result<CameraPipTrackInfo, String> {
    let host_video_pb = resolve_pip_host_video_path(&state, request.video_path.as_deref())?;
    let app_data_dir = state.app_data_dir.clone();
    let app_bg = app.clone();

    let info = tauri::async_runtime::spawn_blocking(move || -> Result<CameraPipTrackInfo, String> {
        let st = app_bg.state::<AppState>();
        let webm_dst = camera_pip_webm_sidecar_path(&host_video_pb);
        let safe_webm = crate::state::validate_export_target_path(
            &webm_dst.to_string_lossy(),
            &["webm", "mp4"],
            &app_data_dir,
        )?;
        if let Some(parent) = safe_webm.parent() {
            let _ = fs::create_dir_all(parent);
        }

        if let Some(raw_b64) = request
            .webm_base64
            .as_ref()
            .filter(|s| !s.trim().is_empty())
        {
            let payload_str = raw_b64
                .split_once(',')
                .map(|(_, rhs)| rhs)
                .unwrap_or(raw_b64.as_str());
            const MAX_PIP_WEBM_BYTES: usize = 256 * 1024 * 1024;
            if payload_str.len() > (MAX_PIP_WEBM_BYTES * 4) / 3 + 64 {
                return Err("摄像头画中画轨文件超出安全上限".to_string());
            }
            let bytes = BASE64_STANDARD
                .decode(payload_str.trim())
                .map_err(|e| format!("解析摄像头画中画视频流失败: {e}"))?;
            if bytes.is_empty() {
                return Err("摄像头画中画录制数据为空".to_string());
            }
            fs::write(&safe_webm, &bytes)
                .map_err(|e| format!("保存摄像头画中画视频文件失败: {e}"))?;
        } else if let Some(src_local) = request
            .local_pip_video_path
            .as_ref()
            .filter(|s| !s.trim().is_empty())
        {
            let norm_src = crate::commands::capture::normalize_local_image_path(src_local);
            let src_pb = PathBuf::from(&norm_src);
            let ext_ok = src_pb
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| {
                    matches!(
                        e.to_ascii_lowercase().as_str(),
                        "webm" | "mp4" | "mov" | "mkv"
                    )
                });
            if !src_pb.is_file() || !ext_ok {
                return Err("所选摄像头画中画视频文件无效（支持 WebM / MP4 / MOV）".to_string());
            }
            fs::copy(&src_pb, &safe_webm)
                .map_err(|e| format!("导入摄像头画中画视频失败: {e}"))?;
        } else if !safe_webm.is_file() {
            return Err("未提供摄像头画中画视频流或导入文件".to_string());
        }

        let pip_media_id = st.register_media_file(&safe_webm);
        let meta_dst = camera_pip_meta_sidecar_path(&host_video_pb);
        let safe_meta = crate::state::validate_export_target_path(
            &meta_dst.to_string_lossy(),
            &["json"],
            &app_data_dir,
        )?;

        let existing_opt = fs::read_to_string(&safe_meta)
            .ok()
            .and_then(|s| serde_json::from_str::<CameraPipTrackInfo>(&s).ok());

        let track = CameraPipTrackInfo {
            version: 1,
            video_path: host_video_pb.to_string_lossy().into_owned(),
            pip_video_path: safe_webm.to_string_lossy().into_owned(),
            pip_media_id,
            enabled: true,
            corner: normalize_pip_corner(
                request
                    .corner
                    .as_deref()
                    .or_else(|| existing_opt.as_ref().map(|e| e.corner.as_str())),
            ),
            scale: request
                .scale
                .or_else(|| existing_opt.as_ref().map(|e| e.scale))
                .unwrap_or(1.0)
                .clamp(0.7, 1.6),
            shape: normalize_pip_shape(
                request
                    .shape
                    .as_deref()
                    .or_else(|| existing_opt.as_ref().map(|e| e.shape.as_str())),
            ),
            mirrored: request
                .mirrored
                .or_else(|| existing_opt.as_ref().map(|e| e.mirrored))
                .unwrap_or(true),
            bokeh_mode: request
                .bokeh_mode
                .or_else(|| existing_opt.as_ref().map(|e| e.bokeh_mode.clone()))
                .unwrap_or_else(|| "bokeh".to_string()),
            beauty_enabled: request
                .beauty_enabled
                .or_else(|| existing_opt.as_ref().map(|e| e.beauty_enabled))
                .unwrap_or(false),
            hidden_segment_ids: existing_opt
                .as_ref()
                .map(|e| e.hidden_segment_ids.clone())
                .unwrap_or_default(),
            hidden_ranges: existing_opt
                .as_ref()
                .map(|e| e.hidden_ranges.clone())
                .unwrap_or_default(),
            duration_ms: request
                .duration_ms
                .or_else(|| existing_opt.as_ref().map(|e| e.duration_ms))
                .unwrap_or(0),
            updated_at: now_epoch_ms(),
        };

        let json = serde_json::to_string_pretty(&track)
            .map_err(|e| format!("序列化摄像头画中画轨道元数据失败: {e}"))?;
        fs::write(&safe_meta, json)
            .map_err(|e| format!("写入摄像头画中画轨道元数据失败: {e}"))?;
        Ok(track)
    })
    .await
    .map_err(|e| format!("保存摄像头画中画轨道线程异常: {e}"))??;

    let _ = app.emit("camera-pip-sidecar-updated", &info);
    Ok(info)
}

#[tauri::command]
pub async fn load_camera_pip_sidecar(
    app: AppHandle,
    state: State<'_, AppState>,
    video_path: Option<String>,
) -> Result<Option<CameraPipTrackInfo>, String> {
    let Ok(host_video_pb) = resolve_pip_host_video_path(&state, video_path.as_deref()) else {
        return Ok(None);
    };
    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<Option<CameraPipTrackInfo>, String> {
        let st = app_bg.state::<AppState>();
        let webm_p = camera_pip_webm_sidecar_path(&host_video_pb);
        let meta_p = camera_pip_meta_sidecar_path(&host_video_pb);
        if !webm_p.is_file() {
            return Ok(None);
        }
        let pip_media_id = st.register_media_file(&webm_p);
        if meta_p.is_file() {
            if let Ok(raw) = fs::read_to_string(&meta_p) {
                if let Ok(mut parsed) = serde_json::from_str::<CameraPipTrackInfo>(&raw) {
                    parsed.video_path = host_video_pb.to_string_lossy().into_owned();
                    parsed.pip_video_path = webm_p.to_string_lossy().into_owned();
                    parsed.pip_media_id = pip_media_id;
                    parsed.scale = parsed.scale.clamp(0.7, 1.6);
                    parsed.corner = normalize_pip_corner(Some(&parsed.corner));
                    parsed.shape = normalize_pip_shape(Some(&parsed.shape));
                    return Ok(Some(parsed));
                }
            }
        }
        Ok(Some(CameraPipTrackInfo {
            version: 1,
            video_path: host_video_pb.to_string_lossy().into_owned(),
            pip_video_path: webm_p.to_string_lossy().into_owned(),
            pip_media_id,
            enabled: true,
            corner: "bottom_right".to_string(),
            scale: 1.0,
            shape: "circle".to_string(),
            mirrored: true,
            bokeh_mode: "off".to_string(),
            beauty_enabled: false,
            hidden_segment_ids: Vec::new(),
            hidden_ranges: Vec::new(),
            duration_ms: 0,
            updated_at: now_epoch_ms(),
        }))
    })
    .await
    .map_err(|e| format!("加载摄像头画中画轨道线程异常: {e}"))?
}

#[tauri::command]
pub async fn update_camera_pip_track(
    app: AppHandle,
    state: State<'_, AppState>,
    request: UpdateCameraPipTrackRequest,
) -> Result<CameraPipTrackInfo, String> {
    let host_video_pb = resolve_pip_host_video_path(&state, request.video_path.as_deref())?;
    let app_data_dir = state.app_data_dir.clone();
    let app_bg = app.clone();

    let updated = tauri::async_runtime::spawn_blocking(move || -> Result<CameraPipTrackInfo, String> {
        let st = app_bg.state::<AppState>();
        let webm_p = camera_pip_webm_sidecar_path(&host_video_pb);
        if !webm_p.is_file() {
            return Err("当前录屏没有关联的摄像头画中画轨文件".to_string());
        }
        let meta_p = camera_pip_meta_sidecar_path(&host_video_pb);
        let safe_meta = crate::state::validate_export_target_path(
            &meta_p.to_string_lossy(),
            &["json"],
            &app_data_dir,
        )?;
        let pip_media_id = st.register_media_file(&webm_p);

        let mut track = fs::read_to_string(&safe_meta)
            .ok()
            .and_then(|s| serde_json::from_str::<CameraPipTrackInfo>(&s).ok())
            .unwrap_or(CameraPipTrackInfo {
                version: 1,
                video_path: host_video_pb.to_string_lossy().into_owned(),
                pip_video_path: webm_p.to_string_lossy().into_owned(),
                pip_media_id: pip_media_id.clone(),
                enabled: true,
                corner: "bottom_right".to_string(),
                scale: 1.0,
                shape: "circle".to_string(),
                mirrored: true,
                bokeh_mode: "off".to_string(),
                beauty_enabled: false,
                hidden_segment_ids: Vec::new(),
                hidden_ranges: Vec::new(),
                duration_ms: 0,
                updated_at: 0,
            });

        track.video_path = host_video_pb.to_string_lossy().into_owned();
        track.pip_video_path = webm_p.to_string_lossy().into_owned();
        track.pip_media_id = pip_media_id;
        if let Some(en) = request.enabled {
            track.enabled = en;
        }
        if let Some(ref c) = request.corner {
            track.corner = normalize_pip_corner(Some(c));
        }
        if let Some(sc) = request.scale {
            track.scale = sc.clamp(0.7, 1.6);
        }
        if let Some(ref sh) = request.shape {
            track.shape = normalize_pip_shape(Some(sh));
        }
        if let Some(m) = request.mirrored {
            track.mirrored = m;
        }
        if let Some(ids) = request.hidden_segment_ids {
            track.hidden_segment_ids = ids;
        }
        if let Some(ranges) = request.hidden_ranges {
            track.hidden_ranges = ranges;
        }
        track.updated_at = now_epoch_ms();

        let json = serde_json::to_string_pretty(&track)
            .map_err(|e| format!("序列化摄像头画中画轨道配置失败: {e}"))?;
        fs::write(&safe_meta, json)
            .map_err(|e| format!("保存摄像头画中画轨道配置失败: {e}"))?;
        Ok(track)
    })
    .await
    .map_err(|e| format!("更新摄像头画中画轨道线程异常: {e}"))??;

    let _ = app.emit("camera-pip-sidecar-updated", &updated);
    Ok(updated)
}

// --- Cursor-Trajectory Smooth Bezier Auto-Zoom + PCM Audio Silence Auto-Cut + Scroll Sub-Viewport ---

/// Generates C²-smooth cubic-Bezier / critically-damped pan-and-zoom segments + velocity-adaptive
/// cursor motion blur from `<video>.track.json` (or embedded Studio telemetry).
#[tauri::command]
pub async fn generate_cursor_auto_zooms(
    state: State<'_, AppState>,
    video_path: Option<String>,
    project: Option<VideoStudioProject>,
    max_zoom: Option<f32>,
    sensitivity: Option<f32>,
) -> Result<Vec<StudioZoomSegment>, String> {
    let explicit = video_path
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            project
                .as_ref()
                .map(|p| p.video_path.as_str())
                .filter(|s| !s.trim().is_empty())
        });
    let resolved_path = resolve_target_video_path(&state, explicit).unwrap_or_default();
    let target_max_zoom = max_zoom.unwrap_or(1.95).clamp(1.2, 3.5);
    let target_sensitivity = sensitivity.unwrap_or(0.55).clamp(0.0, 1.0);

    tauri::async_runtime::spawn_blocking(move || {
        let mut points: Vec<CursorTrackPoint> = Vec::new();
        let mut duration_ms = project
            .as_ref()
            .map(|p| p.duration_ms.max(p.telemetry.duration_ms))
            .unwrap_or(0);

        if !resolved_path.is_empty() {
            let vpath = Path::new(&resolved_path);
            if let Some(track) = read_cursor_track_sidecar(vpath) {
                duration_ms = duration_ms.max(track.duration_ms);
                points = track
                    .samples
                    .into_iter()
                    .map(|s| CursorTrackPoint {
                        t_ms: s.t_ms,
                        norm_x: s.norm_x,
                        norm_y: s.norm_y,
                        clicked: s.clicked,
                    })
                    .collect();
            }
            if points.is_empty() {
                let telem_p = telemetry_sidecar_path(vpath);
                if telem_p.is_file() {
                    if let Some(sc) = fs::read_to_string(&telem_p)
                        .ok()
                        .and_then(|raw| serde_json::from_str::<RecordingTelemetrySidecar>(&raw).ok())
                    {
                        duration_ms = duration_ms.max(sc.duration_ms);
                        points = cursor_track_points_from_telemetry(&sc);
                    }
                }
            }
        }

        if points.is_empty() {
            if let Some(ref proj) = project {
                points = cursor_track_points_from_telemetry(&proj.telemetry);
            }
        }

        let eff_dur = duration_ms
            .max(points.last().map(|p| p.t_ms.saturating_add(400)).unwrap_or(0))
            .max(500);
        Ok(generate_cursor_bezier_auto_zooms(
            &points,
            eff_dur,
            target_max_zoom,
            target_sensitivity,
        ))
    })
    .await
    .map_err(|e| format!("生成智能平滑缩放轨道异常: {e}"))?
}

fn cursor_track_points_from_telemetry(sc: &RecordingTelemetrySidecar) -> Vec<CursorTrackPoint> {
    let mut pts: Vec<CursorTrackPoint> = sc
        .cursor_samples
        .iter()
        .copied()
        .map(CursorTrackPoint::from)
        .collect();
    for click in &sc.clicks {
        pts.push(CursorTrackPoint {
            t_ms: click.t_ms,
            norm_x: click.x,
            norm_y: click.y,
            clicked: true,
        });
    }
    pts.sort_by_key(|p| p.t_ms);
    pts
}

fn amplitude_rms_to_dbfs(sum_sq: f64, count: usize) -> f32 {
    if count == 0 || sum_sq <= 0.0 {
        return -90.0;
    }
    let rms = (sum_sq / (count as f64)).sqrt();
    if rms <= 1e-5 {
        -90.0
    } else {
        (20.0 * rms.log10()).clamp(-90.0, 0.0) as f32
    }
}

/// Pure-Rust RIFF `.wav` PCM envelope analyzer supporting 8-bit unsigned, 16/24/32-bit signed PCM,
/// and 32-bit IEEE float WAV streams (mono or multi-channel).
pub(crate) fn analyze_wav_pcm_rms_db_bytes(
    wav_bytes: &[u8],
    frame_ms: u64,
) -> Result<(Vec<f32>, u64, u64), String> {
    if wav_bytes.len() < 44 || &wav_bytes[0..4] != b"RIFF" || &wav_bytes[8..12] != b"WAVE" {
        return Err("不是有效的 RIFF WAVE 音频格式".to_string());
    }
    let step_ms = frame_ms.clamp(10, 200);
    let mut audio_format: u16 = 0;
    let mut channels: u16 = 0;
    let mut sample_rate: u32 = 0;
    let mut bits_per_sample: u16 = 0;
    let mut data_slice: Option<&[u8]> = None;

    let mut pos = 12_usize;
    while pos + 8 <= wav_bytes.len() {
        let chunk_id = &wav_bytes[pos..pos + 4];
        let chunk_len = u32::from_le_bytes([
            wav_bytes[pos + 4],
            wav_bytes[pos + 5],
            wav_bytes[pos + 6],
            wav_bytes[pos + 7],
        ]) as usize;
        let body_start = pos + 8;
        let body_end = body_start.saturating_add(chunk_len).min(wav_bytes.len());
        if chunk_id == b"fmt " && body_end >= body_start + 16 {
            let fmt = &wav_bytes[body_start..body_end];
            audio_format = u16::from_le_bytes([fmt[0], fmt[1]]);
            channels = u16::from_le_bytes([fmt[2], fmt[3]]);
            sample_rate = u32::from_le_bytes([fmt[4], fmt[5], fmt[6], fmt[7]]);
            bits_per_sample = u16::from_le_bytes([fmt[14], fmt[15]]);
            if audio_format == 0xFFFE && fmt.len() >= 26 {
                audio_format = u16::from_le_bytes([fmt[24], fmt[25]]);
            }
        } else if chunk_id == b"data" {
            data_slice = Some(&wav_bytes[body_start..body_end]);
            break;
        }
        let padded = chunk_len.saturating_add(chunk_len & 1);
        pos = body_start.saturating_add(padded);
    }

    let pcm = data_slice.ok_or_else(|| "WAV 文件缺少音频数据块".to_string())?;
    if channels == 0 || sample_rate == 0 || !matches!(audio_format, 1 | 3) {
        return Err("暂不支持该 WAV 编码子格式".to_string());
    }
    let bytes_per_sample = (bits_per_sample / 8) as usize;
    if !matches!(bytes_per_sample, 1..=4) {
        return Err("不支持的 WAV 采样位深".to_string());
    }
    let block_align = (channels as usize).saturating_mul(bytes_per_sample).max(1);
    let total_frames = pcm.len() / block_align;
    if total_frames == 0 {
        return Err("WAV 音频采样为空".to_string());
    }

    let frames_per_window =
        (((sample_rate as u64).saturating_mul(step_ms)) / 1000).max(1) as usize;
    let mut rms_db = Vec::with_capacity(total_frames / frames_per_window + 1);

    let mut frame_idx = 0_usize;
    while frame_idx < total_frames {
        let end_frame = (frame_idx + frames_per_window).min(total_frames);
        let mut sum_sq = 0.0_f64;
        let mut sample_cnt = 0_usize;

        for f in frame_idx..end_frame {
            let base = f * block_align;
            for ch in 0..(channels as usize) {
                let off = base + ch * bytes_per_sample;
                let norm = match (audio_format, bytes_per_sample) {
                    (1, 1) => ((f64::from(pcm[off]) - 128.0) / 128.0).clamp(-1.0, 1.0),
                    (1, 2) => {
                        let v = i16::from_le_bytes([pcm[off], pcm[off + 1]]);
                        (f64::from(v) / 32768.0).clamp(-1.0, 1.0)
                    }
                    (1, 3) => {
                        let raw = i32::from(pcm[off])
                            | (i32::from(pcm[off + 1]) << 8)
                            | (i32::from(pcm[off + 2] as i8) << 16);
                        (f64::from(raw) / 8_388_608.0).clamp(-1.0, 1.0)
                    }
                    (1, 4) => {
                        let v = i32::from_le_bytes([
                            pcm[off],
                            pcm[off + 1],
                            pcm[off + 2],
                            pcm[off + 3],
                        ]);
                        (f64::from(v) / 2_147_483_648.0).clamp(-1.0, 1.0)
                    }
                    (3, 4) => {
                        let v = f32::from_le_bytes([
                            pcm[off],
                            pcm[off + 1],
                            pcm[off + 2],
                            pcm[off + 3],
                        ]);
                        if v.is_finite() {
                            f64::from(v).clamp(-1.0, 1.0)
                        } else {
                            0.0
                        }
                    }
                    _ => 0.0,
                };
                sum_sq += norm * norm;
                sample_cnt += 1;
            }
        }
        rms_db.push(amplitude_rms_to_dbfs(sum_sq, sample_cnt));
        frame_idx = end_frame;
    }

    let duration_ms = ((total_frames as u64).saturating_mul(1000)) / u64::from(sample_rate);
    Ok((rms_db, step_ms, duration_ms.max(step_ms)))
}

fn stream_pcm_s16le_from_decoder(
    decoder_bin: &Path,
    media_path: &Path,
    frame_ms: u64,
) -> Result<(Vec<f32>, u64, u64), String> {
    let step_ms = frame_ms.clamp(10, 200);
    let sample_rate: u64 = 16_000;
    let samples_per_window = ((sample_rate * step_ms) / 1000).max(1) as usize;

    let mut cmd = Command::new(decoder_bin);
    cmd.arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-nostdin")
        .arg("-i")
        .arg(media_path)
        .arg("-vn")
        .arg("-ac")
        .arg("1")
        .arg("-ar")
        .arg("16000")
        .arg("-f")
        .arg("s16le")
        .arg("-")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt as _;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("启动音频波形分析失败: {e}"))?;
    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| "无法读取音频分析管道".to_string())?;

    let mut out_db: Vec<f32> = Vec::with_capacity(2048);
    let mut read_buf = [0u8; 16 * 1024];
    let mut carry_byte: Option<u8> = None;
    let mut win_sum_sq = 0.0_f64;
    let mut win_count = 0_usize;
    let mut total_samples: u64 = 0;

    loop {
        let n = stdout
            .read(&mut read_buf)
            .map_err(|e| format!("读取音频采样流失败: {e}"))?;
        if n == 0 {
            break;
        }
        let mut idx = 0_usize;
        if let Some(lo) = carry_byte.take() {
            let sample = i16::from_le_bytes([lo, read_buf[0]]);
            let norm = (f64::from(sample) / 32768.0).clamp(-1.0, 1.0);
            win_sum_sq += norm * norm;
            win_count += 1;
            total_samples += 1;
            if win_count >= samples_per_window {
                out_db.push(amplitude_rms_to_dbfs(win_sum_sq, win_count));
                win_sum_sq = 0.0;
                win_count = 0;
            }
            idx = 1;
        }
        let slice = &read_buf[idx..n];
        let (pairs, rem) = slice.as_chunks::<2>();
        for &[lo, hi] in pairs {
            let sample = i16::from_le_bytes([lo, hi]);
            let norm = (f64::from(sample) / 32768.0).clamp(-1.0, 1.0);
            win_sum_sq += norm * norm;
            win_count += 1;
            total_samples += 1;
            if win_count >= samples_per_window {
                out_db.push(amplitude_rms_to_dbfs(win_sum_sq, win_count));
                win_sum_sq = 0.0;
                win_count = 0;
            }
        }
        if let Some(&b) = rem.first() {
            carry_byte = Some(b);
        }
        if out_db.len() >= 360_000 {
            break;
        }
    }
    if win_count > 0 {
        out_db.push(amplitude_rms_to_dbfs(win_sum_sq, win_count));
    }
    let _ = child.wait();

    if out_db.is_empty() {
        return Err("视频中未检测到有效音轨采样".to_string());
    }
    let duration_ms = ((total_samples.saturating_mul(1000)) / sample_rate).max(step_ms);
    Ok((out_db, step_ms, duration_ms))
}

/// Pure-Rust ISO-BMFF (`.mp4` / `.mov`) audio `stsz` + `stts` packet-energy envelope fallback
/// when an imported MP4 has no `.track.json` sidecar and no external audio decoder binary is installed.
/// Variable-bitrate AAC encoders allocate significantly fewer bytes to silent frames than voiced speech!
fn estimate_mp4_audio_packet_envelope_db(
    mp4_path: &Path,
    frame_ms: u64,
) -> Option<(Vec<f32>, u64, u64)> {
    let meta = fs::metadata(mp4_path).ok()?;
    if meta.len() == 0 || meta.len() > 256 * 1024 * 1024 {
        return None;
    }
    let bytes = fs::read(mp4_path).ok()?;

    fn find_box<'a>(buf: &'a [u8], target: &[u8; 4]) -> Option<&'a [u8]> {
        let mut pos = 0_usize;
        while pos + 8 <= buf.len() {
            let sz32 = u32::from_be_bytes([buf[pos], buf[pos + 1], buf[pos + 2], buf[pos + 3]]);
            let kind = &buf[pos + 4..pos + 8];
            let (hdr, box_len) = if sz32 == 1 {
                if pos + 16 > buf.len() {
                    break;
                }
                let sz64 = u64::from_be_bytes([
                    buf[pos + 8],
                    buf[pos + 9],
                    buf[pos + 10],
                    buf[pos + 11],
                    buf[pos + 12],
                    buf[pos + 13],
                    buf[pos + 14],
                    buf[pos + 15],
                ]) as usize;
                (16_usize, sz64)
            } else if sz32 == 0 {
                (8_usize, buf.len() - pos)
            } else {
                (8_usize, sz32 as usize)
            };
            if box_len < hdr || pos + box_len > buf.len() {
                break;
            }
            if kind == target {
                return Some(&buf[pos + hdr..pos + box_len]);
            }
            pos += box_len;
        }
        None
    }

    let moov = find_box(&bytes, b"moov")?;
    let mut pos = 0_usize;
    while pos + 8 <= moov.len() {
        let sz = u32::from_be_bytes([moov[pos], moov[pos + 1], moov[pos + 2], moov[pos + 3]]) as usize;
        if sz < 8 || pos + sz > moov.len() {
            break;
        }
        if &moov[pos + 4..pos + 8] == b"trak" {
            let trak = &moov[pos + 8..pos + sz];
            if let Some(mdia) = find_box(trak, b"mdia") {
                let is_soun = find_box(mdia, b"hdlr")
                    .is_some_and(|h| h.len() >= 12 && &h[8..12] == b"soun");
                if is_soun {
                    let mdhd = find_box(mdia, b"mdhd")?;
                    let timescale = if mdhd.first().copied() == Some(1) && mdhd.len() >= 24 {
                        u32::from_be_bytes([mdhd[20], mdhd[21], mdhd[22], mdhd[23]])
                    } else if mdhd.len() >= 16 {
                        u32::from_be_bytes([mdhd[12], mdhd[13], mdhd[14], mdhd[15]])
                    } else {
                        0
                    };
                    if timescale == 0 {
                        return None;
                    }
                    let stbl = find_box(find_box(mdia, b"minf")?, b"stbl")?;
                    let stsz = find_box(stbl, b"stsz")?;
                    if stsz.len() < 12 {
                        return None;
                    }
                    let fixed_sz = u32::from_be_bytes([stsz[4], stsz[5], stsz[6], stsz[7]]);
                    let count =
                        u32::from_be_bytes([stsz[8], stsz[9], stsz[10], stsz[11]]) as usize;
                    if !(8..=500_000).contains(&count) {
                        return None;
                    }
                    let mut sizes = Vec::with_capacity(count);
                    if fixed_sz > 0 {
                        sizes.resize(count, fixed_sz);
                    } else {
                        if stsz.len() < 12 + count * 4 {
                            return None;
                        }
                        let (chunks, _) = stsz[12..12 + count * 4].as_chunks::<4>();
                        for &b in chunks {
                            sizes.push(u32::from_be_bytes(b));
                        }
                    }

                    let stts = find_box(stbl, b"stts")?;
                    let total_ticks: u64 = if stts.len() >= 8 {
                        let entries =
                            u32::from_be_bytes([stts[4], stts[5], stts[6], stts[7]]) as usize;
                        let avail = stts.len().saturating_sub(8) / 8;
                        let (pairs, _) = stts[8..8 + entries.min(avail) * 8].as_chunks::<8>();
                        pairs
                            .iter()
                            .map(|b| {
                                let sc = u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as u64;
                                let sd = u32::from_be_bytes([b[4], b[5], b[6], b[7]]) as u64;
                                sc.saturating_mul(sd)
                            })
                            .sum()
                    } else {
                        (count as u64) * 1024
                    };

                    let duration_ms = ((total_ticks.saturating_mul(1000)) / u64::from(timescale)).max(100);
                    let mut sorted = sizes.clone();
                    sorted.sort_unstable();
                    let p92 = f64::from(sorted[(sorted.len() * 92 / 100).min(sorted.len() - 1)].max(1));
                    let p08 = f64::from(sorted[sorted.len() * 8 / 100]);
                    if (p92 - p08) < 12.0 {
                        return None;
                    }

                    let step_ms = frame_ms.clamp(20, 100);
                    let num_bins = ((duration_ms / step_ms).max(1)) as usize;
                    let mut out_db = Vec::with_capacity(num_bins);
                    for bin in 0..num_bins {
                        let s_idx = (bin * sizes.len()) / num_bins;
                        let e_idx = (((bin + 1) * sizes.len()) / num_bins).max(s_idx + 1).min(sizes.len());
                        let avg_sz: f64 = sizes[s_idx..e_idx].iter().map(|&v| f64::from(v)).sum::<f64>()
                            / ((e_idx - s_idx) as f64);
                        let ratio = ((avg_sz - p08 * 0.85) / (p92 - p08 * 0.85).max(1.0)).clamp(0.0, 1.0);
                        let db = if ratio <= 0.03 {
                            -72.0_f32
                        } else {
                            (-58.0 + (ratio.sqrt() as f32) * 52.0).clamp(-72.0, -4.0)
                        };
                        out_db.push(db);
                    }
                    return Some((out_db, step_ms, duration_ms));
                }
            }
        }
        pos += sz;
    }
    None
}

fn downsample_envelope_for_ui(rms_db: &[f32], max_bars: usize) -> Vec<f32> {
    let cap = max_bars.max(24);
    if rms_db.len() <= cap {
        return rms_db.to_vec();
    }
    let mut bars = Vec::with_capacity(cap);
    for i in 0..cap {
        let start = (i * rms_db.len()) / cap;
        let end = (((i + 1) * rms_db.len()) / cap).max(start + 1).min(rms_db.len());
        let peak = rms_db[start..end]
            .iter()
            .copied()
            .fold(-90.0_f32, f32::max);
        bars.push((peak * 10.0).round() / 10.0);
    }
    bars
}

/// Analyzes the audio envelope of a recorded WAV/MP4 clip and computes non-destructive
/// active-speech keep segments + silent cut segments for 1-click Studio Silence Auto-Cut.
#[tauri::command]
pub async fn auto_cut_video_silences(
    app: AppHandle,
    state: State<'_, AppState>,
    video_path: Option<String>,
    threshold_db: Option<f32>,
    min_silence_ms: Option<u64>,
    pad_ms: Option<u64>,
) -> Result<SilenceAutoCutResult, String> {
    let resolved_path = resolve_target_video_path(&state, video_path.as_deref())?;
    let target_threshold_db = threshold_db.unwrap_or(-38.0).clamp(-75.0, -10.0);
    let target_min_silence_ms = min_silence_ms.unwrap_or(550).clamp(180, 10_000);
    let target_pad_ms = pad_ms.unwrap_or(140).clamp(0, 1_500);

    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let path = Path::new(&resolved_path);
        if !path.is_file() {
            return Err("未找到目标音视频文件".to_string());
        }

        let probe_opt = st.media_manager.probe_video(path).ok();
        if let Some(ref p) = probe_opt {
            if !p.has_audio && read_cursor_track_sidecar(path).is_none_or(|t| t.audio_rms_db.is_empty()) {
                return Err("当前录屏未包含麦克风或系统声音音轨，无需剪除静音".to_string());
            }
        }

        let target_frame_ms = 25_u64;
        let is_wav = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("wav"));

        let analyzed: Result<(Vec<f32>, u64, u64), String> = if is_wav {
            let wav_bytes = fs::read(path).map_err(|e| format!("读取 WAV 音频文件失败: {e}"))?;
            analyze_wav_pcm_rms_db_bytes(&wav_bytes, target_frame_ms)
        } else if let Some(bin) = st.media_manager.verified_ffmpeg_binary().or_else(|| {
            st.media_manager
                .detect_system_ffmpeg()
                .into_iter()
                .next()
                .map(|c| PathBuf::from(c.path))
        }) {
            stream_pcm_s16le_from_decoder(&bin, path, target_frame_ms)
        } else if let Some(track) = read_cursor_track_sidecar(path).filter(|t| !t.audio_rms_db.is_empty()) {
            let step = track.audio_frame_ms.max(10);
            let dur = track
                .duration_ms
                .max((track.audio_rms_db.len() as u64).saturating_mul(step));
            Ok((track.audio_rms_db, step, dur))
        } else {
            #[cfg(target_os = "macos")]
            let macos_res: Option<(Vec<f32>, u64, u64)> = {
                let tmp_wav = st
                    .app_data_dir
                    .join("transcode_tmp")
                    .join(format!("sil_{}.wav", uuid::Uuid::new_v4().simple()));
                let _ = fs::create_dir_all(tmp_wav.parent().unwrap_or_else(|| Path::new(".")));
                let _guard = TempFileGuard::new(Some(tmp_wav.clone()));
                let ok = Command::new("/usr/bin/afconvert")
                    .arg("-f")
                    .arg("WAVE")
                    .arg("-d")
                    .arg("LEI16@16000")
                    .arg("-c")
                    .arg("1")
                    .arg(path)
                    .arg(&tmp_wav)
                    .status()
                    .is_ok_and(|s| s.success());
                if ok {
                    fs::read(&tmp_wav)
                        .ok()
                        .and_then(|b| analyze_wav_pcm_rms_db_bytes(&b, target_frame_ms).ok())
                } else {
                    None
                }
            };
            #[cfg(not(target_os = "macos"))]
            let macos_res: Option<(Vec<f32>, u64, u64)> = None;

            if let Some(res) = macos_res.or_else(|| estimate_mp4_audio_packet_envelope_db(path, target_frame_ms)) {
                Ok(res)
            } else {
                Err("未能读取该外部视频的音频包络，请在演播室一键启用全格式影音扩展包后重试".to_string())
            }
        };

        let (rms_db, actual_frame_ms, analyzed_dur_ms) = analyzed?;
        let total_dur_ms = probe_opt
            .map(|p| p.duration_ms)
            .filter(|&d| d > 0)
            .unwrap_or(analyzed_dur_ms)
            .max(100);

        let keep_ranges = detect_audio_silence_keep_segments(
            &rms_db,
            actual_frame_ms,
            target_threshold_db,
            target_min_silence_ms,
            target_pad_ms,
        );
        let segments = apply_keep_ranges_to_clip_segments(&keep_ranges, total_dur_ms);
        let kept_duration_ms: u64 = segments
            .iter()
            .filter(|s| !s.deleted)
            .map(|s| s.end_ms.saturating_sub(s.start_ms))
            .sum();
        let removed_count = segments.iter().filter(|s| s.deleted).count() as u32;
        let removed_silence_ms = total_dur_ms.saturating_sub(kept_duration_ms);
        let envelope_db = downsample_envelope_for_ui(&rms_db, 200);

        Ok(SilenceAutoCutResult {
            keep_ranges,
            segments,
            envelope_db,
            frame_ms: actual_frame_ms,
            original_duration_ms: total_dur_ms,
            kept_duration_ms,
            removed_silence_ms,
            removed_count,
        })
    })
    .await
    .map_err(|e| format!("智能静音剪除线程异常: {e}"))?
}

/// Detects the active inner scrolling sub-viewport between two consecutive long-screenshot frames,
/// cropping out stationary top toolbars, bottom chat input boxes, left sidebars, and right scrollbar tracks.
#[tauri::command]
pub async fn detect_scroll_subviewport(
    first_image_path: String,
    second_image_path: String,
) -> Result<ScrollSubViewport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let prev = decode_image_file(Path::new(first_image_path.trim()))
            .map_err(|e| format!("读取首帧图像失败: {e}"))?;
        let next = decode_image_file(Path::new(second_image_path.trim()))
            .map_err(|e| format!("读取次帧图像失败: {e}"))?;
        if prev.width != next.width || prev.height != next.height {
            return Err("两帧截图尺寸不一致，无法分析子滚动视口".to_string());
        }
        Ok(detect_active_scroll_subviewport(
            &prev.rgba,
            &next.rgba,
            prev.width,
            prev.height,
        ))
    })
    .await
    .map_err(|e| format!("分析子滚动区域线程异常: {e}"))?
}

// ============================================================================
// v1.17.0 Items 20-22: Vocal Isolation Pre-Filter, Audio Tags & Embedded/Companion
// Lyrics, and Blu-ray PGS (.sup) / DVD VobSub (.idx/.sub) Bitmap Subtitles + OCR
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct BitmapSubtitleDocument {
    pub format: String,
    pub file_path: String,
    pub canvas_width: u32,
    pub canvas_height: u32,
    pub total_cues: usize,
    pub cues: Vec<pinshot_media::BitmapSubtitleCuePayload>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct BitmapOcrSubtitleResult {
    pub format: String,
    pub cue_count: usize,
    pub cues: Vec<pinshot_core::BilingualSubtitleCue>,
    pub srt_text: String,
    pub saved_path: String,
}

struct V17TempFileGuard(Option<PathBuf>);

impl Drop for V17TempFileGuard {
    fn drop(&mut self) {
        if let Some(p) = self.0.take() {
            let _ = fs::remove_file(p);
        }
    }
}

fn load_decoded_bitmap_subtitle_cues(
    file_path: &Path,
    sub_path: Option<&Path>,
) -> Result<(String, Vec<pinshot_media::DecodedBitmapSubtitleCue>), String> {
    const MAX_BITMAP_FILE_BYTES: u64 = 128 * 1024 * 1024;
    let stat = fs::metadata(file_path).map_err(|e| format!("无法访问图形字幕文件: {e}"))?;
    if !stat.is_file() {
        return Err("图形字幕路径不是有效文件".to_string());
    }
    if stat.len() > MAX_BITMAP_FILE_BYTES {
        return Err("图形字幕文件体积超出 128 MB 安全上限".to_string());
    }
    let ext = file_path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();

    if ext == "sup" {
        let bytes = fs::read(file_path).map_err(|e| format!("读取 PGS (.sup) 字幕失败: {e}"))?;
        let cues = pinshot_media::parse_pgs_sup_subtitles(&bytes)?;
        return Ok(("pgs".to_string(), cues));
    }

    if ext == "idx" || ext == "sub" {
        let (idx_path, resolved_sub_path) = if ext == "idx" {
            let sibling_sub = sub_path
                .map(Path::to_path_buf)
                .unwrap_or_else(|| file_path.with_extension("sub"));
            (file_path.to_path_buf(), sibling_sub)
        } else {
            let sibling_idx = sub_path
                .map(Path::to_path_buf)
                .unwrap_or_else(|| file_path.with_extension("idx"));
            (sibling_idx, file_path.to_path_buf())
        };
        if !idx_path.is_file() || !resolved_sub_path.is_file() {
            return Err("VobSub 图形字幕需要同目录下成对的 .idx 与 .sub 文件".to_string());
        }
        let sub_stat = fs::metadata(&resolved_sub_path)
            .map_err(|e| format!("无法访问 VobSub .sub 文件: {e}"))?;
        if sub_stat.len() > MAX_BITMAP_FILE_BYTES {
            return Err("VobSub .sub 文件体积超出 128 MB 安全上限".to_string());
        }
        let idx_text =
            fs::read_to_string(&idx_path).map_err(|e| format!("读取 VobSub .idx 失败: {e}"))?;
        let sub_bytes =
            fs::read(&resolved_sub_path).map_err(|e| format!("读取 VobSub .sub 失败: {e}"))?;
        let cues = pinshot_media::parse_vobsub_subtitles(&idx_text, &sub_bytes)?;
        return Ok(("vobsub".to_string(), cues));
    }

    Err("仅支持 Blu-ray PGS (.sup) 或 DVD VobSub (.idx/.sub) 图形字幕格式".to_string())
}

/// Runs the universal Mid/Side vocal & accompaniment isolation DSP engine on any WAV (8/16/24/32-bit
/// PCM or 32-bit IEEE Float) or compressed audio/video file (`.mp3`, `.flac`, `.m4a`, `.aac`, `.ogg`,
/// `.opus`, `.ape`, `.wv`, `.mp4`, `.mkv`, `.webm`, `.mov`) by automatically transcoding compressed
/// inputs to a temporary 16-bit stereo WAV via the FFmpeg plugin (auto-cleaned via guard).
#[tauri::command]
pub async fn isolate_audio_vocals_wav(
    app: AppHandle,
    input_path: String,
    output_path: Option<String>,
    accompaniment_output_path: Option<String>,
    mode: Option<String>,
) -> Result<pinshot_media::VocalIsolationReport, String> {
    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let in_p = PathBuf::from(input_path.trim());
        if !in_p.is_file() {
            return Err("未找到待提纯的音频文件".to_string());
        }
        let tmp_dir = st.app_data_dir.join("transcode_tmp");
        let _ = fs::create_dir_all(&tmp_dir);

        let out_p = match output_path.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(explicit) => crate::state::validate_export_target_path(
                explicit,
                &["wav"],
                &st.app_data_dir,
            )?,
            None => tmp_dir.join(format!("vocal_iso_{}.wav", uuid::Uuid::new_v4().simple())),
        };

        let mode_lower = mode
            .as_deref()
            .map(str::trim)
            .unwrap_or("")
            .to_ascii_lowercase();
        let acc_out_p: Option<PathBuf> = match accompaniment_output_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(explicit) => Some(crate::state::validate_export_target_path(
                explicit,
                &["wav"],
                &st.app_data_dir,
            )?),
            None if matches!(mode_lower.as_str(), "both" | "accompaniment") => Some(
                tmp_dir.join(format!("accompaniment_iso_{}.wav", uuid::Uuid::new_v4().simple())),
            ),
            None => None,
        };

        let ext_lower = in_p
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();

        if ext_lower == "wav" || ext_lower == "wave" {
            return pinshot_media::karaoke_pgs_tags::isolate_vocals_and_accompaniment_files(
                &in_p,
                &out_p,
                acc_out_p.as_deref(),
            );
        }

        let ff = st.media_manager.verified_ffmpeg_binary().ok_or_else(|| {
            "处理 MP3/FLAC/M4A/AAC/OGG/OPUS/MP4/MKV/WebM 等压缩音视频需要先启用全格式影音扩展包"
                .to_string()
        })?;
        let raw_stereo = tmp_dir.join(format!(
            "vocal_src_{}.wav",
            uuid::Uuid::new_v4().simple()
        ));
        let _guard = V17TempFileGuard(Some(raw_stereo.clone()));

        let mut cmd = Command::new(&ff);
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt as _;
            cmd.creation_flags(0x0800_0000);
        }
        let status = cmd
            .args([
                "-y",
                "-loglevel",
                "error",
                "-protocol_whitelist",
                "file,pipe",
                "-i",
            ])
            .arg(&in_p)
            .args(["-vn", "-ac", "2", "-ar", "44100", "-c:a", "pcm_s16le"])
            .arg(&raw_stereo)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| format!("解码立体声 WAV 失败: {e}"))?;
        if !status.success() || !raw_stereo.is_file() {
            return Err("无法解码该音视频文件进行人声与伴奏分离".to_string());
        }
        let mut rep = pinshot_media::karaoke_pgs_tags::isolate_vocals_and_accompaniment_files(
            &raw_stereo,
            &out_p,
            acc_out_p.as_deref(),
        )?;
        rep.input_path = in_p.to_string_lossy().into_owned();
        Ok(rep)
    })
    .await
    .map_err(|e| format!("人声提纯处理线程异常: {e}"))?
}

/// Runs streaming offline speech-to-lyrics recognition with optional Mid/Side PCM16 vocal isolation
/// pre-filtering so heavy-BGM songs yield significantly cleaner lyrics and live translations.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn start_whisper_vocal_isolated_transcribe(
    app: AppHandle,
    state: State<'_, AppState>,
    ticket_id: String,
    session_id: String,
    language: Option<String>,
    start_sec: Option<f64>,
    duration_total_sec: Option<f64>,
    chunk_sec: Option<f64>,
    auto_translate: Option<bool>,
    target_lang: Option<String>,
    chinese_script: Option<String>,
    enable_vocal_isolation: Option<bool>,
) -> Result<(), String> {
    ensure_pro_or_paywall_async(
        &app,
        &state,
        ProFeatureKey::AiSubtitleStudy,
        "人声提纯离线识词",
    )
    .await?;

    let target = state
        .media_stream_server
        .get_ticket(&ticket_id)
        .ok_or_else(|| "当前媒体会话不存在".to_string())?;

    if let Ok(mut cancel_guard) = state.whisper_cancel.lock() {
        if let Some(prev) = cancel_guard.take() {
            prev.store(true, Ordering::SeqCst);
        }
    }
    let cancel_flag = Arc::new(AtomicBool::new(false));
    if let Ok(mut cancel_guard) = state.whisper_cancel.lock() {
        *cancel_guard = Some(Arc::clone(&cancel_flag));
    }

    let (source_input, extra_headers) = match target {
        crate::media_stream_server::StreamTicketTarget::LocalFile { path, .. } => {
            (path.to_string_lossy().into_owned(), None)
        }
        crate::media_stream_server::StreamTicketTarget::RemoteHttp {
            url, auth_header, ..
        } => {
            if let Some(proxy_url) = state
                .media_stream_server
                .internal_remote_proxy_url(&ticket_id)
            {
                (proxy_url, None)
            } else {
                (url, auth_header.map(|(k, v)| format!("{k}: {v}\r\n")))
            }
        }
    };

    let lang = language.unwrap_or_else(|| "auto".to_string());
    let start_s = start_sec.unwrap_or(0.0).max(0.0);
    let first_win_s = chunk_sec.unwrap_or(16.0).clamp(8.0, 30.0);
    let total_s = duration_total_sec
        .filter(|v| v.is_finite() && *v > 1.0)
        .unwrap_or(600.0);
    let do_translate = auto_translate.unwrap_or(true);
    let vocal_iso = enable_vocal_isolation.unwrap_or(true);
    let tgt_lang = target_lang
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "zh-CN".to_string());
    let script_mode = chinese_script
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "zh-CN".to_string());
    let app_bg = app.clone();

    tauri::async_runtime::spawn(async move {
        let emit_chunk = |pct: u8,
                          finished: bool,
                          cues: Vec<pinshot_core::BilingualSubtitleCue>,
                          msg: String,
                          idx: u32| {
            let _ = app_bg.emit(
                "media-whisper-chunk",
                crate::commands::media_player::WhisperChunkEventPayload {
                    session_id: session_id.clone(),
                    chunk_index: idx,
                    chunk_offset_ms: 0,
                    progress_pct: pct,
                    finished,
                    cues,
                    message: msg,
                },
            );
        };

        let app_probe = app_bg.clone();
        let probe_res = tauri::async_runtime::spawn_blocking(move || {
            let st = app_probe.state::<AppState>();
            let ff = st.media_manager.verified_ffmpeg_binary();
            let wh_mgr = st.media_manager.whisper_manager();
            let wh = wh_mgr
                .auto_bind_detected_if_missing()
                .unwrap_or_else(|| wh_mgr.get_status());
            (ff, wh)
        })
        .await;

        let (ff, mut wh_status) = match probe_res {
            Ok(pair) => pair,
            Err(e) => {
                emit_chunk(100, true, Vec::new(), format!("检测离线语音组件异常: {e}"), 0);
                return;
            }
        };

        if wh_status.active_model_path.is_empty() {
            emit_chunk(
                100,
                true,
                Vec::new(),
                "请先在「扩展插件」任选一个离线语音包下载后再启用人声提纯识词".to_string(),
                0,
            );
            return;
        }
        if !wh_status.binary_installed {
            let st_ref = app_bg.state::<AppState>();
            match crate::commands::media_player::ensure_whisper_engine_ready_internal(
                &app_bg, &st_ref, true,
            )
            .await
            {
                Ok(ready) => wh_status = ready,
                Err(e) => {
                    emit_chunk(100, true, Vec::new(), e, 0);
                    return;
                }
            }
        }
        let Some(ff_bin) = ff else {
            emit_chunk(
                100,
                true,
                Vec::new(),
                "人声提纯识词需要先在「扩展插件」一键安装全格式影音扩展包".to_string(),
                0,
            );
            return;
        };
        if !wh_status.binary_installed {
            emit_chunk(
                100,
                true,
                Vec::new(),
                "离线语音组件尚未就绪，请前往「扩展插件」重试".to_string(),
                0,
            );
            return;
        }

        let tmp_dir = app_bg
            .state::<AppState>()
            .app_data_dir
            .join("transcode_tmp");
        let _ = fs::create_dir_all(&tmp_dir);

        let mut plan: Vec<(f64, f64)> = Vec::new();
        let rem = (total_s - start_s).max(0.0);
        if rem > 0.5 {
            if rem <= first_win_s + 4.0 {
                plan.push((start_s, rem));
            } else {
                plan.push((start_s, first_win_s));
                let mut cur = start_s + first_win_s;
                while cur < total_s - 0.5 {
                    let d = (total_s - cur).min(120.0);
                    plan.push((cur, d));
                    cur += d;
                }
            }
        }
        if start_s > 3.0 {
            let mut cur = 0.0;
            while cur < start_s - 0.5 {
                let d = (start_s - cur).min(120.0);
                plan.push((cur, d));
                cur += d;
            }
        }
        if plan.is_empty() {
            plan.push((0.0, total_s.min(120.0)));
        }

        let threads = pinshot_media::optimal_whisper_threads();
        let total_planned_s: f64 = plan.iter().map(|(_, d)| *d).sum::<f64>().max(1.0);
        let mut completed_s = 0.0_f64;
        let mut total_cues = 0_usize;

        for (seg_idx, (seg_start, seg_dur)) in plan.iter().copied().enumerate() {
            if cancel_flag.load(Ordering::SeqCst) {
                break;
            }
            let pct_start = ((completed_s / total_planned_s) * 95.0)
                .clamp(4.0, 95.0)
                .round() as u8;
            emit_chunk(
                pct_start,
                false,
                Vec::new(),
                if vocal_iso {
                    format!("正在分离人声与伴奏并提纯识词（分片 {}/{}）…", seg_idx + 1, plan.len())
                } else {
                    format!("正在识别音频分片（{}/{}）…", seg_idx + 1, plan.len())
                },
                seg_idx as u32,
            );

            let wav_path = tmp_dir.join(format!(
                "wh_viso_{}_{}.wav",
                session_id.replace(|c: char| !c.is_ascii_alphanumeric(), ""),
                seg_idx
            ));
            let ff_c = ff_bin.clone();
            let src_c = source_input.clone();
            let hdr_c = extra_headers.clone();
            let lang_c = lang.clone();
            let script_c = script_mode.clone();
            let wh_mgr = app_bg
                .state::<AppState>()
                .media_manager
                .whisper_manager()
                .clone();
            let cancel_c = Arc::clone(&cancel_flag);
            let seg_offset_ms = (seg_start * 1000.0).round() as u64;
            let opts = pinshot_media::WhisperTranscribeOptions {
                is_music: true,
                audio_ctx_override: pinshot_media::compute_whisper_audio_ctx(seg_dur),
                threads,
                max_line_chars: 72,
                initial_prompt: None,
            };

            let seg_res = tauri::async_runtime::spawn_blocking(move || {
                let _guard = V17TempFileGuard(Some(wav_path.clone()));
                let has_audio = pinshot_media::WhisperPluginManager::extract_pcm16k_wav_chunk_vocal_isolated(
                    &ff_c,
                    &src_c,
                    seg_start,
                    seg_dur,
                    &wav_path,
                    hdr_c.as_deref(),
                    vocal_iso,
                    Some(cancel_c.as_ref()),
                )
                .map_err(|e| e.to_string())?;
                if !has_audio {
                    return Ok::<Vec<pinshot_core::BilingualSubtitleCue>, String>(Vec::new());
                }
                let mut collected = Vec::new();
                wh_mgr
                    .transcribe_wav_streaming_cancelable(
                        &wav_path,
                        &lang_c,
                        None,
                        &opts,
                        Some(cancel_c.as_ref()),
                        |mut cue| {
                            cue.start_ms = cue.start_ms.saturating_add(seg_offset_ms);
                            cue.end_ms = cue.end_ms.saturating_add(seg_offset_ms);
                            cue.id = format!("whv_{}", cue.start_ms);
                            cue.primary_text = pinshot_core::normalize_chinese_script_for_target(
                                &cue.primary_text,
                                &script_c,
                            );
                            collected.push(cue);
                        },
                    )
                    .map_err(|e| e.to_string())?;
                Ok(collected)
            })
            .await;

            match seg_res {
                Ok(Ok(mut seg_cues)) => {
                    if do_translate && !seg_cues.is_empty() && !cancel_flag.load(Ordering::SeqCst) {
                        let (t_cfg, t_sec) = {
                            let st = app_bg.state::<AppState>();
                            let cfg = st
                                .settings
                                .lock()
                                .map(|s| s.translation_config.clone())
                                .unwrap_or_default();
                            let sec = st.load_translation_secret().unwrap_or_default();
                            (cfg, sec)
                        };
                        let inputs: Vec<(String, String)> = seg_cues
                            .iter()
                            .map(|c| (c.id.clone(), c.primary_text.clone()))
                            .collect();
                        if let Ok((trs, _)) =
                            crate::commands::translate::translate_cues_with_zero_config_fallback(
                                &t_cfg, &t_sec, &inputs, &tgt_lang,
                            )
                            .await
                        {
                            for tr in trs {
                                if let Some(c) = seg_cues.iter_mut().find(|x| x.id == tr.id) {
                                    c.secondary_text = tr.translated_text;
                                }
                            }
                        }
                    }
                    total_cues += seg_cues.len();
                    completed_s += seg_dur;
                    let pct_done = ((completed_s / total_planned_s) * 98.0)
                        .clamp(8.0, 98.0)
                        .round() as u8;
                    if !seg_cues.is_empty() {
                        emit_chunk(
                            pct_done,
                            false,
                            seg_cues,
                            format!("人声提纯识词进行中（已提取 {total_cues} 句）…"),
                            seg_idx as u32,
                        );
                    }
                }
                Ok(Err(e)) => {
                    emit_chunk(100, true, Vec::new(), e, seg_idx as u32);
                    return;
                }
                Err(e) => {
                    emit_chunk(
                        100,
                        true,
                        Vec::new(),
                        format!("人声提纯识词线程异常: {e}"),
                        seg_idx as u32,
                    );
                    return;
                }
            }
        }

        if !cancel_flag.load(Ordering::SeqCst) {
            emit_chunk(
                100,
                true,
                Vec::new(),
                format!("人声提纯识词已完成（共提取 {total_cues} 句同步歌词）"),
                plan.len() as u32,
            );
        }
    });

    Ok(())
}

/// Reads embedded audio metadata (`title`, `artist`, `album`), cover art, and embedded lyrics
/// directly from local MP3 (ID3v2), FLAC, or M4A/MP4 files.
#[tauri::command]
pub async fn read_audio_metadata_and_lyrics(
    file_path: String,
) -> Result<pinshot_media::AudioMetadataAndLyrics, String> {
    tauri::async_runtime::spawn_blocking(move || {
        pinshot_media::read_audio_metadata_and_lyrics(Path::new(file_path.trim()))
    })
    .await
    .map_err(|e| format!("读取音频标签线程异常: {e}"))?
}

/// Writes updated song title, artist, album, embedded cover image, and embedded lyrics offline
/// into local MP3 / FLAC / M4A files and refreshes the active media session metadata.
#[tauri::command]
pub async fn write_audio_metadata_and_lyrics(
    app: AppHandle,
    state: State<'_, AppState>,
    file_path: String,
    update: pinshot_media::AudioMetadataUpdate,
) -> Result<pinshot_media::AudioMetadataAndLyrics, String> {
    let trimmed_path = file_path.trim().to_string();
    let p_clone = trimmed_path.clone();
    let saved = tauri::async_runtime::spawn_blocking(move || {
        pinshot_media::write_audio_metadata_and_lyrics(Path::new(&p_clone), &update)
    })
    .await
    .map_err(|e| format!("写入音频标签线程异常: {e}"))??;

    if let Ok(mut guard) = state.active_media_player.lock() {
        if let Some(sess) = guard.as_mut() {
            if sess.file_path_or_uri == trimmed_path {
                if !saved.title.is_empty() {
                    sess.title = saved.title.clone();
                    sess.title_tag = saved.title.clone();
                }
                sess.artist_tag = saved.artist.clone();
                sess.album_tag = saved.album.clone();
            }
        }
    }
    let _ = app.emit("media-metadata-updated", &saved);
    Ok(saved)
}

/// Automatically matches embedded lyrics or companion `.lrc`/`.srt` files in the same directory
/// and PinShot's local lyrics cache by filename, title/artist tags, and track duration.
#[tauri::command]
pub async fn auto_match_companion_lyrics(
    app: AppHandle,
    file_path: String,
    title_hint: Option<String>,
    artist_hint: Option<String>,
    duration_ms: Option<u64>,
) -> Result<Option<pinshot_media::CompanionLyricsMatch>, String> {
    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let cache_dir = app_bg.state::<AppState>().app_data_dir.join("lyrics_cache");
        let cache_opt = cache_dir.is_dir().then_some(cache_dir.as_path());
        Ok(pinshot_media::find_companion_lyrics(
            Path::new(file_path.trim()),
            cache_opt,
            title_hint.as_deref().unwrap_or(""),
            artist_hint.as_deref().unwrap_or(""),
            duration_ms.unwrap_or(0),
        ))
    })
    .await
    .map_err(|e| format!("匹配本地伴生歌词线程异常: {e}"))?
}

/// Parses Blu-ray PGS (`.sup`) or DVD VobSub (`.idx`/`.sub`) bitmap subtitles into timed RGBA
/// PNG payloads ready for direct video overlay rendering.
#[tauri::command]
pub async fn parse_bitmap_subtitles_file(
    file_path: String,
    sub_path: Option<String>,
) -> Result<BitmapSubtitleDocument, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let trimmed = file_path.trim();
        let sub_pb = sub_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        let (fmt, decoded) =
            load_decoded_bitmap_subtitle_cues(Path::new(trimmed), sub_pb.as_deref())?;
        let (cw, ch) = decoded
            .first()
            .map_or((1920, 1080), |c| (c.canvas_width, c.canvas_height));
        let cues = pinshot_media::encode_bitmap_cues_to_payload(&decoded)?;
        let total_cues = cues.len();
        Ok(BitmapSubtitleDocument {
            format: fmt,
            file_path: trimmed.to_string(),
            canvas_width: cw,
            canvas_height: ch,
            total_cues,
            cues,
        })
    })
    .await
    .map_err(|e| format!("解析图形字幕线程异常: {e}"))?
}

/// Feeds decoded Blu-ray PGS (`.sup`) or DVD VobSub (`.idx`/`.sub`) bitmap subtitle cues through
/// PinShot's built-in offline OCR engine (with optional bilingual translation) to produce editable
/// `.srt` or `.ass` text subtitles.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn ocr_bitmap_subtitles_to_srt(
    app: AppHandle,
    state: State<'_, AppState>,
    file_path: String,
    sub_path: Option<String>,
    auto_translate: Option<bool>,
    target_lang: Option<String>,
    output_path: Option<String>,
    output_format: Option<String>,
) -> Result<BitmapOcrSubtitleResult, String> {
    ensure_pro_or_paywall_async(
        &app,
        &state,
        ProFeatureKey::AiSubtitleStudy,
        "图形字幕转双语文字字幕",
    )
    .await?;

    let app_bg = app.clone();
    let trimmed_path = file_path.trim().to_string();
    let sub_pb = sub_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);

    let (src_fmt, mut ocr_cues) = tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let (fmt, decoded) =
            load_decoded_bitmap_subtitle_cues(Path::new(&trimmed_path), sub_pb.as_deref())?;
        let mut out_cues: Vec<pinshot_core::BilingualSubtitleCue> = Vec::new();
        for (idx, cue) in decoded.iter().enumerate() {
            let Ok(ocr_frame) = pinshot_media::composite_bitmap_cue_for_ocr(cue) else {
                continue;
            };
            let fid = format!("bsub_{idx}");
            let Ok(ocr_res) = st.recognize_frame_ocr(&ocr_frame, &fid, None) else {
                continue;
            };
            let text = ocr_res
                .full_text
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .collect::<Vec<_>>()
                .join("\n");
            if text.is_empty() {
                continue;
            }
            // Merge identical consecutive bitmap frames (e.g. fade-in/out duplicates)
            if let Some(prev) = out_cues.last_mut() {
                if prev.primary_text == text && cue.start_ms <= prev.end_ms.saturating_add(400) {
                    prev.end_ms = prev.end_ms.max(cue.end_ms);
                    continue;
                }
            }
            out_cues.push(pinshot_core::BilingualSubtitleCue {
                id: format!("bocr_{}", out_cues.len() + 1),
                start_ms: cue.start_ms,
                end_ms: cue.end_ms.max(cue.start_ms.saturating_add(250)),
                primary_text: text,
                secondary_text: String::new(),
                style_name: "Default".to_string(),
                alignment: 2,
                speaker: String::new(),
            });
        }
        Ok::<(String, Vec<pinshot_core::BilingualSubtitleCue>), String>((fmt, out_cues))
    })
    .await
    .map_err(|e| format!("图形字幕离线 OCR 线程异常: {e}"))??;

    if auto_translate.unwrap_or(false) && !ocr_cues.is_empty() {
        let t_cfg = state
            .settings
            .lock()
            .map(|s| s.translation_config.clone())
            .unwrap_or_default();
        let t_sec = state.load_translation_secret().unwrap_or_default();
        let tgt = target_lang
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("zh-CN");
        for batch in ocr_cues.chunks_mut(24) {
            let inputs: Vec<(String, String)> = batch
                .iter()
                .map(|c| (c.id.clone(), c.primary_text.clone()))
                .collect();
            if let Ok((trs, _)) =
                crate::commands::translate::translate_cues_with_zero_config_fallback(
                    &t_cfg, &t_sec, &inputs, tgt,
                )
                .await
            {
                for tr in trs {
                    if let Some(c) = batch.iter_mut().find(|x| x.id == tr.id) {
                        c.secondary_text = tr.translated_text;
                    }
                }
            }
        }
    }

    let use_ass = output_format
        .as_deref()
        .is_some_and(|f| f.eq_ignore_ascii_case("ass"));
    let exported_text = if use_ass {
        pinshot_core::export_bilingual_ass(&ocr_cues, "Noto Sans SC")
    } else {
        pinshot_core::export_bilingual_srt(&ocr_cues)
    };

    let saved_path = if let Some(out_raw) = output_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let validated = crate::state::validate_export_target_path(
            out_raw,
            &["srt", "ass", "vtt"],
            &state.app_data_dir,
        )?;
        tokio::fs::write(&validated, exported_text.as_bytes())
            .await
            .map_err(|e| format!("写入识别字幕文件失败: {e}"))?;
        validated.to_string_lossy().into_owned()
    } else {
        String::new()
    };

    Ok(BitmapOcrSubtitleResult {
        format: if use_ass {
            "ass".to_string()
        } else {
            format!("{src_fmt}_srt")
        },
        cue_count: ocr_cues.len(),
        cues: ocr_cues,
        srt_text: exported_text,
        saved_path,
    })
}

#[cfg(test)]
mod silence_wav_tests {
    use super::*;

    fn build_synthetic_wav_s16le(sample_rate: u32, samples: &[i16]) -> Vec<u8> {
        let data_bytes = (samples.len() * 2) as u32;
        let riff_size = 36 + data_bytes;
        let mut out = Vec::with_capacity(44 + samples.len() * 2);
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&riff_size.to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&16_u32.to_le_bytes());
        out.extend_from_slice(&1_u16.to_le_bytes()); // PCM
        out.extend_from_slice(&1_u16.to_le_bytes()); // mono
        out.extend_from_slice(&sample_rate.to_le_bytes());
        out.extend_from_slice(&(sample_rate * 2).to_le_bytes());
        out.extend_from_slice(&2_u16.to_le_bytes());
        out.extend_from_slice(&16_u16.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&data_bytes.to_le_bytes());
        for &s in samples {
            out.extend_from_slice(&s.to_le_bytes());
        }
        out
    }

    #[test]
    fn parses_wav_pcm_envelope_and_cuts_long_silence() {
        let sr = 8_000_u32;
        // 0.0..0.5s speech (-12 dB), 0.5..1.5s silence, 1.5..2.0s speech (-12 dB)
        let mut samples = Vec::with_capacity((sr * 2) as usize);
        for i in 0..(sr / 2) {
            let v = if i % 20 < 10 { 8200_i16 } else { -8200_i16 };
            samples.push(v);
        }
        samples.resize((sr * 3 / 2) as usize, 0_i16);
        for i in 0..(sr / 2) {
            let v = if i % 20 < 10 { 8200_i16 } else { -8200_i16 };
            samples.push(v);
        }
        let wav = build_synthetic_wav_s16le(sr, &samples);
        let (rms_db, step_ms, dur_ms) =
            analyze_wav_pcm_rms_db_bytes(&wav, 25).expect("valid wav envelope");
        assert_eq!(step_ms, 25);
        assert_eq!(dur_ms, 2000);
        assert_eq!(rms_db.len(), 80);

        let keep = detect_audio_silence_keep_segments(&rms_db, step_ms, -35.0, 500, 100);
        assert_eq!(keep.len(), 2);
        assert_eq!(keep[0].start_ms, 0);
        assert_eq!(keep[0].end_ms, 600);
        assert_eq!(keep[1].start_ms, 1400);
        assert_eq!(keep[1].end_ms, 2000);
    }
}
