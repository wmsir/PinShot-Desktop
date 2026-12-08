use crate::commands::capture::{
    open_frame_in_reannotate_overlay, save_frame_with_policy, CaptureActionResponse,
};
use crate::commands::pin::create_and_open_pin;
use crate::state::{ActiveScrollSession, AppState};
use crate::windows;
use pinshot_core::{
    format_export_file_name, AudioInputDeviceInfo, AudioLevelPayload, CaptureHistoryItem,
    CaptureHistoryKind, FfmpegDetectedCandidate, FfmpegPluginStatus, GifRecordingConfig,
    GifRecordingState, GifRecordingStatus, ProFeatureKey, RecordingConfig, RecordingState,
    RecordingStatus, RectArea, ScrollStitchProgress, VideoExportSession, VideoSegmentRequest,
    VideoTranscodeProfile, VideoTrimSpeedRequest,
};
use pinshot_platform::{
    copy_file_to_download_dir, copy_rgba_to_clipboard, encode_rgba_image, list_displays,
    now_epoch_ms,
};
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

fn ensure_pro_or_paywall(app: &AppHandle, state: &AppState, feature: ProFeatureKey, label: &str) -> Result<(), String> {
    if state.is_pro_feature_unlocked(feature) {
        return Ok(());
    }
    state.track_paywall_view(Some(feature));
    if let Ok(mut trig) = state.active_paywall_trigger.lock() {
        *trig = Some(feature);
    }
    let _ = windows::open_paywall_window(app);
    Err(format!("{label}为 Pro 专业版功能，请开启免费试用或升级"))
}

fn resolve_display_origin_and_scale(display_id: Option<u32>) -> (i32, i32, f64) {
    let normalized_id = display_id.filter(|&id| id != 0);
    let displays = list_displays().unwrap_or_default();
    let matched = normalized_id
        .and_then(|id| displays.iter().find(|d| d.display_id == id))
        .or_else(|| displays.iter().find(|d| d.is_default))
        .or_else(|| displays.first());
    match matched {
        Some(d) => (d.x, d.y, d.scale_factor),
        None => (0, 0, 1.0),
    }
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
                    let _ = app_clone.emit("recording-audio-level", &payload);
                }
                None => break,
            }
        }
    });
}

// --- Audio Input Enumeration & Live Mic Mute ---

#[tauri::command]
pub fn list_audio_input_devices(
    state: State<'_, AppState>,
) -> Result<Vec<AudioInputDeviceInfo>, String> {
    Ok(state.media_manager.list_audio_input_devices())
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
    let _ = app.emit(
        "recording-audio-level",
        &AudioLevelPayload {
            mic_level,
            system_level,
            muted,
        },
    );
    Ok(muted)
}

// --- Scroll Stitch (Auto-Scroll + Guided Fallback) ---

#[tauri::command]
pub fn start_scroll_capture(
    app: AppHandle,
    state: State<'_, AppState>,
    region: RectArea,
    display_id: Option<u32>,
    auto_scroll: Option<bool>,
) -> Result<ScrollStitchProgress, String> {
    ensure_pro_or_paywall(&app, &state, ProFeatureKey::LongScreenshot, "滚动长截图")?;

    windows::hide_overlay_window(&app);
    let max_h = state
        .settings
        .lock()
        .map(|s| s.max_scroll_height_px)
        .unwrap_or(16000);

    let session = ActiveScrollSession::start(
        display_id,
        region,
        max_h,
        auto_scroll.unwrap_or(true),
        Arc::clone(&state.frames),
    )?;
    let progress = session.progress_snapshot();
    if let Ok(mut guard) = state.scroll_session.lock() {
        if let Some(prev) = guard.take() {
            prev.cancel();
        }
        *guard = Some(session);
    }
    windows::open_scroll_hud(&app)?;
    Ok(progress)
}

#[tauri::command]
pub fn get_scroll_progress(state: State<'_, AppState>) -> Result<ScrollStitchProgress, String> {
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
pub fn finish_scroll_capture(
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

    windows::close_window_if_open(&app, windows::WINDOW_SCROLL_HUD);
    let (frame, _prog) = session.finish_and_compose()?;
    state.save_capture_to_history_if_enabled(
        &frame,
        &format!("滚动长截图 ({}×{})", frame.width, frame.height),
        CaptureHistoryKind::LongScreenshot,
        "",
    );
    state.increment_completed_capture_count();

    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
    let act = action.trim().to_ascii_lowercase();
    let _ = app.emit("history-updated", true);

    match act.as_str() {
        "annotate" => {
            let cap_session =
                open_frame_in_reannotate_overlay(&app, &state, frame, "scroll_edit", None)?;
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
            let (w, h) = (frame.width, frame.height);
            let frame_id = state
                .frames
                .lock()
                .map_err(|_| "frames lock poisoned".to_string())?
                .insert_pinned(frame, "scroll_pin");
            let meta =
                create_and_open_pin(&app, &state, frame_id.clone(), w, h, None, false, None)?;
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
            let saved = save_frame_with_policy(&frame, "Scroll", &settings, target_path.as_deref())?;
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
            copy_rgba_to_clipboard(&frame).map_err(|e| format!("复制长截图失败: {e}"))?;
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
pub fn cancel_scroll_capture(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    if let Ok(mut guard) = state.scroll_session.lock() {
        if let Some(session) = guard.take() {
            session.cancel();
        }
    }
    windows::close_window_if_open(&app, windows::WINDOW_SCROLL_HUD);
    Ok(())
}

// --- Cross-Platform Zero-FFmpeg Region GIF Recorder ---

#[tauri::command]
pub fn start_gif_recording(
    app: AppHandle,
    state: State<'_, AppState>,
    region: RectArea,
    display_id: Option<u32>,
    config: Option<GifRecordingConfig>,
) -> Result<GifRecordingState, String> {
    ensure_pro_or_paywall(&app, &state, ProFeatureKey::ScreenRecord, "区域 GIF 录制")?;
    windows::hide_overlay_window(&app);

    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
    let cfg = config.unwrap_or(GifRecordingConfig {
        fps: settings.gif_fps,
        max_duration_sec: settings.gif_max_duration_sec,
        ..GifRecordingConfig::default()
    });
    let file_name = format!("gif_{}.gif", uuid::Uuid::new_v4().simple());
    let output_path = state.app_data_dir.join("gifs").join(file_name);

    let recorder = state
        .media_manager
        .start_gif_recording(display_id, region, cfg, output_path.clone())
        .map_err(|e| e.to_string())?;

    let initial_state = GifRecordingState {
        status: GifRecordingStatus::Recording,
        region,
        frame_count: 0,
        elapsed_ms: 0,
        estimated_bytes: 0,
        output_path: output_path.to_string_lossy().into_owned(),
        status_message: "正在录制区域 GIF 动图...".to_string(),
    };

    if let Ok(mut guard) = state.gif_recorder.lock() {
        if let Some(prev) = guard.take() {
            prev.cancel();
        }
        *guard = Some(recorder);
    }
    if let Ok(mut st) = state.gif_state.lock() {
        *st = initial_state.clone();
    }
    if settings.show_recording_border {
        let (dx, dy, scale) = resolve_display_origin_and_scale(display_id);
        let _ = windows::show_recording_border(&app, dx, dy, region, scale, "gif");
    }
    if let Err(err) = windows::open_gif_bar(&app) {
        if let Ok(mut guard) = state.gif_recorder.lock() {
            if let Some(rec) = guard.take() {
                rec.cancel();
            }
        }
        if let Ok(mut st) = state.gif_state.lock() {
            *st = GifRecordingState::default();
        }
        windows::hide_recording_border(&app);
        return Err(err);
    }
    Ok(initial_state)
}

#[tauri::command]
pub fn get_gif_recording_state(state: State<'_, AppState>) -> Result<GifRecordingState, String> {
    let mut st = state
        .gif_state
        .lock()
        .map_err(|_| "gif_state lock poisoned".to_string())?
        .clone();
    if let Ok(rec_guard) = state.gif_recorder.lock() {
        if let Some(rec) = rec_guard.as_ref() {
            st.frame_count = rec.frame_count();
            st.elapsed_ms = rec.elapsed_ms();
            if st.status == GifRecordingStatus::Recording && st.frame_count > 0 {
                let est_w = u64::from(st.region.width.clamp(64, 720));
                let est_h = u64::from(st.region.height.clamp(64, 720));
                st.estimated_bytes = ((est_w * est_h) / 8).max(4096) * u64::from(st.frame_count);
            }
        }
    }
    Ok(st)
}

#[tauri::command]
pub fn stop_gif_recording(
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

    windows::close_window_if_open(&app, windows::WINDOW_GIF_BAR);
    windows::hide_recording_border(&app);
    let (gif_path, w, h, frame_count) = recorder.stop().map_err(|e| e.to_string())?;
    let size = fs::metadata(&gif_path).map(|m| m.len()).unwrap_or(0);

    let hist_id = format!("gif_{}", uuid::Uuid::new_v4().simple());
    let item = CaptureHistoryItem {
        id: hist_id.clone(),
        frame_id: hist_id,
        file_path: gif_path.to_string_lossy().into_owned(),
        title: format!("区域 GIF 动图 ({frame_count} 帧)"),
        kind: CaptureHistoryKind::Gif,
        width: w,
        height: h,
        created_at: now_epoch_ms(),
        file_size_bytes: size,
        ocr_preview: String::new(),
        thumbnail_path: None,
    };
    state.record_history_item(item);
    state.increment_completed_capture_count();

    if let Ok(mut st) = state.gif_state.lock() {
        st.status = GifRecordingStatus::Completed;
        st.frame_count = frame_count;
        st.estimated_bytes = size;
        st.output_path = gif_path.to_string_lossy().into_owned();
    }

    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
    let exported = export_media_file_with_policy(&gif_path, "Gif", "gif", &settings, target_path.as_deref())?;
    let _ = app.emit("history-updated", true);
    Ok(exported)
}

#[tauri::command]
pub fn cancel_gif_recording(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    if let Ok(mut guard) = state.gif_recorder.lock() {
        if let Some(rec) = guard.take() {
            rec.cancel();
        }
    }
    if let Ok(mut st) = state.gif_state.lock() {
        *st = GifRecordingState::default();
    }
    windows::close_window_if_open(&app, windows::WINDOW_GIF_BAR);
    windows::hide_recording_border(&app);
    Ok(())
}

// --- Zero-FFmpeg Native OS Hardware Screen Recording & Post-Recording Video Studio ---

#[tauri::command]
pub fn start_screen_recording(
    app: AppHandle,
    state: State<'_, AppState>,
    config: Option<RecordingConfig>,
) -> Result<RecordingState, String> {
    ensure_pro_or_paywall(&app, &state, ProFeatureKey::ScreenRecord, "高清录屏")?;
    windows::hide_main_window(&app);
    windows::hide_overlay_window(&app);

    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
    let cfg = match config {
        Some(mut custom) => {
            if custom.microphone_device_id.is_none() {
                custom.microphone_device_id = settings.preferred_mic_device_id.clone();
            }
            custom
        }
        None => RecordingConfig {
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
            display_id: settings.selected_display_id.max(0) as u32,
            codec_preset: settings.video_codec_preset,
            quality_preset: settings.video_quality_preset,
            countdown_seconds: settings.record_countdown_seconds,
        },
    };

    let file_name = format!("rec_{}.mp4", uuid::Uuid::new_v4().simple());
    let output_path = state.app_data_dir.join("recordings").join(file_name);

    let recorder = state
        .media_manager
        .start_video_recording(cfg.clone(), output_path.clone())
        .map_err(|e| e.to_string())?;

    let st = RecordingState {
        status: RecordingStatus::Recording,
        elapsed_sec: 0,
        countdown_sec: 0,
        config: cfg.clone(),
        output_file_path: output_path.to_string_lossy().into_owned(),
        error_message: String::new(),
        started_at: now_epoch_ms(),
    };

    if let Ok(mut guard) = state.video_recorder.lock() {
        if let Some(prev) = guard.take() {
            prev.cancel();
        }
        *guard = Some(recorder);
    }
    if let Ok(mut rs) = state.recording_state.lock() {
        *rs = st.clone();
    }
    if cfg.is_region && cfg.show_recording_border && cfg.region.width >= 32 && cfg.region.height >= 32 {
        let display_opt = if cfg.display_id == 0 {
            None
        } else {
            Some(cfg.display_id)
        };
        let (dx, dy, scale) = resolve_display_origin_and_scale(display_opt);
        let _ = windows::show_recording_border(&app, dx, dy, cfg.region, scale, "mp4");
    }
    spawn_recording_vu_emitter(&app, &state);
    if let Err(err) = windows::open_recorder_bar(&app) {
        state.stop_recording_vu_emitter();
        if let Ok(mut guard) = state.video_recorder.lock() {
            if let Some(rec) = guard.take() {
                rec.cancel();
            }
        }
        if let Ok(mut rs) = state.recording_state.lock() {
            *rs = RecordingState::default();
        }
        windows::hide_recording_border(&app);
        return Err(err);
    }
    Ok(st)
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

#[tauri::command]
pub fn get_recording_state(state: State<'_, AppState>) -> Result<RecordingState, String> {
    let mut rs = state
        .recording_state
        .lock()
        .map_err(|_| "recording_state lock poisoned".to_string())?
        .clone();
    if let Ok(guard) = state.video_recorder.lock() {
        if let Some(rec) = guard.as_ref() {
            rs.elapsed_sec = rec.elapsed_ms() / 1000;
            rs.status = if rec.is_paused() {
                RecordingStatus::Paused
            } else {
                RecordingStatus::Recording
            };
        }
    }
    Ok(rs)
}

#[tauri::command]
pub fn stop_screen_recording(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<VideoExportSession, String> {
    let recorder = state
        .video_recorder
        .lock()
        .map_err(|_| "video_recorder lock poisoned".to_string())?
        .take()
        .ok_or_else(|| "当前没有正在进行的录屏会话".to_string())?;

    let codec_preset = state
        .recording_state
        .lock()
        .map(|rs| rs.config.codec_preset)
        .unwrap_or_default();

    state.stop_recording_vu_emitter();
    windows::close_window_if_open(&app, windows::WINDOW_RECORDER_BAR);
    windows::hide_recording_border(&app);
    let _ = app.emit(
        "recording-audio-level",
        &AudioLevelPayload {
            mic_level: 0.0,
            system_level: 0.0,
            muted: false,
        },
    );
    let probe = recorder.stop().map_err(|e| e.to_string())?;

    if let Ok(mut rs) = state.recording_state.lock() {
        rs.status = RecordingStatus::Idle;
    }

    let mut cover_path_str = String::new();
    let mut cover_frame_id = String::new();
    if let Ok(cover_frame) = state.media_manager.extract_cover_rgba(&probe.path, 500, 960) {
        let cov_path = state
            .app_data_dir
            .join("covers")
            .join(format!("cov_{}.png", uuid::Uuid::new_v4().simple()));
        if let Ok(png) = encode_rgba_image(&cover_frame, pinshot_core::ImageExportFormat::Png, 100) {
            if fs::write(&cov_path, &png).is_ok() {
                cover_path_str = cov_path.to_string_lossy().into_owned();
            }
        }
        if let Ok(mut frames) = state.frames.lock() {
            cover_frame_id = frames.insert(cover_frame, "cover");
        }
    }

    let video_path_str = probe.path.to_string_lossy().into_owned();
    let rec_id = format!("rec_{}", uuid::Uuid::new_v4().simple());
    let hist = CaptureHistoryItem {
        id: rec_id.clone(),
        frame_id: if cover_path_str.is_empty() {
            String::new()
        } else {
            rec_id
        },
        file_path: video_path_str.clone(),
        title: format!("高清录屏 ({}×{})", probe.width, probe.height),
        kind: CaptureHistoryKind::Recording,
        width: probe.width,
        height: probe.height,
        created_at: now_epoch_ms(),
        file_size_bytes: probe.file_size_bytes,
        ocr_preview: String::new(),
        thumbnail_path: if cover_path_str.is_empty() {
            None
        } else {
            Some(cover_path_str.clone())
        },
    };
    state.record_history_item(hist);
    state.increment_completed_capture_count();

    let media_id = state.register_media_file(&probe.path);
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
    };
    if let Ok(mut active) = state.active_video_export.lock() {
        *active = Some(session.clone());
    }

    windows::open_video_preview_window(&app)?;
    let _ = app.emit("history-updated", true);
    Ok(session)
}

#[tauri::command]
pub fn cancel_screen_recording(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    state.stop_recording_vu_emitter();
    if let Ok(mut guard) = state.video_recorder.lock() {
        if let Some(rec) = guard.take() {
            rec.cancel();
        }
    }
    if let Ok(mut rs) = state.recording_state.lock() {
        *rs = RecordingState::default();
    }
    windows::close_window_if_open(&app, windows::WINDOW_RECORDER_BAR);
    windows::hide_recording_border(&app);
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
pub fn open_video_export_studio(
    app: AppHandle,
    state: State<'_, AppState>,
    video_path: String,
) -> Result<VideoExportSession, String> {
    let path = Path::new(video_path.trim());
    if !path.is_file() {
        return Err("目标录屏文件不存在".to_string());
    }
    let probe = state
        .media_manager
        .probe_video(path)
        .map_err(|e| e.to_string())?;

    let mut cover_frame_id = String::new();
    if let Ok(cover_frame) = state.media_manager.extract_cover_rgba(path, 500, 960) {
        if let Ok(mut frames) = state.frames.lock() {
            cover_frame_id = frames.insert(cover_frame, "cover");
        }
    }

    let media_id = state.register_media_file(path);
    let session = VideoExportSession {
        video_path: video_path.trim().to_string(),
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
    };
    if let Ok(mut active) = state.active_video_export.lock() {
        *active = Some(session.clone());
    }
    windows::open_video_preview_window(&app)?;
    Ok(session)
}

#[tauri::command]
pub fn close_video_export_studio(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    if let Ok(mut active) = state.active_video_export.lock() {
        *active = None;
    }
    windows::close_window_if_open(&app, windows::WINDOW_VIDEO_PREVIEW);
    Ok(())
}

/// Raw MP4 export is ALWAYS FREE (parity with HarmonyOS v1.0.8).
#[tauri::command]
pub fn export_active_video_raw(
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
    export_media_file_with_policy(
        Path::new(&session.video_path),
        "Record",
        "mp4",
        &settings,
        target_path.as_deref(),
    )
}

/// Cover PNG extraction is ALWAYS FREE (parity with HarmonyOS v1.0.8).
#[tauri::command]
pub fn extract_active_video_cover(
    app: AppHandle,
    state: State<'_, AppState>,
    pin_after: Option<bool>,
    target_path: Option<String>,
) -> Result<String, String> {
    let session = state
        .active_video_export
        .lock()
        .map_err(|_| "active_video_export lock poisoned".to_string())?
        .clone()
        .ok_or_else(|| "当前没有打开的视频导出会话".to_string())?;

    let frame = state
        .media_manager
        .extract_cover_rgba(Path::new(&session.video_path), 500, 1920)
        .map_err(|e| e.to_string())?;

    if pin_after.unwrap_or(false) {
        let (w, h) = (frame.width, frame.height);
        let fid = state
            .frames
            .lock()
            .map_err(|_| "frames lock poisoned".to_string())?
            .insert_pinned(frame.clone(), "cover_pin");
        let _ = create_and_open_pin(&app, &state, fid, w, h, None, false, None)?;
    }

    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
    save_frame_with_policy(&frame, "Cover", &settings, target_path.as_deref())
}

/// Extracts a cover PNG at any arbitrary scrubbed timestamp `time_ms` (ALWAYS FREE).
#[tauri::command]
pub fn extract_video_cover_at(
    app: AppHandle,
    state: State<'_, AppState>,
    video_path: Option<String>,
    time_ms: u64,
    pin_after: Option<bool>,
    target_path: Option<String>,
) -> Result<String, String> {
    let resolved_path = resolve_target_video_path(&state, video_path.as_deref())?;
    let frame = state
        .media_manager
        .extract_cover_rgba(Path::new(&resolved_path), time_ms, 1920)
        .map_err(|e| e.to_string())?;

    if pin_after.unwrap_or(false) {
        let (w, h) = (frame.width, frame.height);
        let fid = state
            .frames
            .lock()
            .map_err(|_| "frames lock poisoned".to_string())?
            .insert_pinned(frame.clone(), "cover_pin");
        let _ = create_and_open_pin(&app, &state, fid, w, h, None, false, None)?;
    }

    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
    save_frame_with_policy(&frame, "Cover", &settings, target_path.as_deref())
}

/// Hardware compression & optional FFmpeg WebM/MP3 transcoding are Pro-gated on `ScreenRecord`.
#[tauri::command]
pub fn transcode_active_video(
    app: AppHandle,
    state: State<'_, AppState>,
    profile: VideoTranscodeProfile,
    target_path: Option<String>,
) -> Result<String, String> {
    ensure_pro_or_paywall(&app, &state, ProFeatureKey::ScreenRecord, "视频压缩与格式转换")?;
    let session = state
        .active_video_export
        .lock()
        .map_err(|_| "active_video_export lock poisoned".to_string())?
        .clone()
        .ok_or_else(|| "当前没有打开的视频导出会话".to_string())?;

    let ext = match profile {
        VideoTranscodeProfile::FfmpegWebmVp9 => "webm",
        VideoTranscodeProfile::FfmpegAudioMp3 => "mp3",
        _ => "mp4",
    };
    let tmp_out = state
        .app_data_dir
        .join("transcode_tmp")
        .join(format!("tx_{}.{ext}", uuid::Uuid::new_v4().simple()));

    let produced = state
        .media_manager
        .transcode_video(Path::new(&session.video_path), &tmp_out, profile)
        .map_err(|e| e.to_string())?;

    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
    let final_path =
        export_media_file_with_policy(&produced, "Video", ext, &settings, target_path.as_deref())?;
    let _ = fs::remove_file(&produced);
    Ok(final_path)
}

/// MP4 -> GIF conversion is Pro-gated on `ScreenRecord`.
#[tauri::command]
pub fn convert_active_video_to_gif(
    app: AppHandle,
    state: State<'_, AppState>,
    max_seconds: Option<u32>,
    target_path: Option<String>,
) -> Result<String, String> {
    ensure_pro_or_paywall(&app, &state, ProFeatureKey::ScreenRecord, "视频转 GIF")?;
    let session = state
        .active_video_export
        .lock()
        .map_err(|_| "active_video_export lock poisoned".to_string())?
        .clone()
        .ok_or_else(|| "当前没有打开的视频导出会话".to_string())?;

    let secs = max_seconds.unwrap_or(8).clamp(2, 20);
    let tmp_gif = state
        .app_data_dir
        .join("gifs")
        .join(format!("vgif_{}.gif", uuid::Uuid::new_v4().simple()));

    let (gif_path, w, h, frames) = state
        .media_manager
        .convert_video_to_gif(Path::new(&session.video_path), &tmp_gif, secs, 8, 720)
        .map_err(|e| e.to_string())?;
    let size = fs::metadata(&gif_path).map(|m| m.len()).unwrap_or(0);

    let vgif_id = format!("vgif_{}", uuid::Uuid::new_v4().simple());
    state.record_history_item(CaptureHistoryItem {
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
        thumbnail_path: None,
    });

    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
    let saved = export_media_file_with_policy(&gif_path, "VideoGif", "gif", &settings, target_path.as_deref())?;
    let _ = app.emit("history-updated", true);
    Ok(saved)
}

/// Converts a custom `[startSec, endSec]` video slice into a looping GIF89a without FFmpeg (Pro-gated on `ScreenRecord`).
#[tauri::command]
pub fn convert_video_segment_to_gif(
    app: AppHandle,
    state: State<'_, AppState>,
    request: VideoSegmentRequest,
    target_path: Option<String>,
) -> Result<String, String> {
    ensure_pro_or_paywall(&app, &state, ProFeatureKey::ScreenRecord, "视频片段转 GIF")?;
    let resolved_path = resolve_target_video_path(&state, Some(&request.video_path))?;
    let tmp_gif = state
        .app_data_dir
        .join("gifs")
        .join(format!("seggif_{}.gif", uuid::Uuid::new_v4().simple()));

    let fps = request.fps.clamp(4, 15);
    let max_w = request.max_width_px.clamp(240, 1280);
    let (gif_path, w, h, frames) = state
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

    let seg_id = format!("seggif_{}", uuid::Uuid::new_v4().simple());
    state.record_history_item(CaptureHistoryItem {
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
        thumbnail_path: None,
    });

    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
    let saved = export_media_file_with_policy(&gif_path, "SegmentGif", "gif", &settings, target_path.as_deref())?;
    let _ = app.emit("history-updated", true);
    Ok(saved)
}

/// Trims `[startSec, endSec]` and adjusts playback speed (`1.0x`/`1.5x`/`2.0x`) using the optional FFmpeg plugin.
#[tauri::command]
pub fn trim_speed_video_with_ffmpeg(
    app: AppHandle,
    state: State<'_, AppState>,
    request: VideoTrimSpeedRequest,
) -> Result<String, String> {
    ensure_pro_or_paywall(&app, &state, ProFeatureKey::ScreenRecord, "视频裁剪与变速")?;
    let resolved_path = resolve_target_video_path(&state, Some(&request.video_path))?;
    let has_audio = state
        .media_manager
        .probe_video(Path::new(&resolved_path))
        .map(|p| p.has_audio)
        .unwrap_or(false);

    let tmp_out = state
        .app_data_dir
        .join("transcode_tmp")
        .join(format!("trim_{}.mp4", uuid::Uuid::new_v4().simple()));
    let end_opt = if request.end_sec > request.start_sec + 0.05 {
        Some(request.end_sec)
    } else {
        None
    };

    let produced = state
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

    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
    let final_path = export_media_file_with_policy(
        &produced,
        "Trimmed",
        "mp4",
        &settings,
        request.target_path.as_deref(),
    )?;
    let _ = fs::remove_file(&produced);
    Ok(final_path)
}

// --- Optional On-Demand FFmpeg Plugin Management ---

#[tauri::command]
pub fn get_ffmpeg_plugin_status(state: State<'_, AppState>) -> Result<FfmpegPluginStatus, String> {
    Ok(state.media_manager.ffmpeg_status())
}

#[tauri::command]
pub fn detect_system_ffmpeg(
    state: State<'_, AppState>,
) -> Result<Vec<FfmpegDetectedCandidate>, String> {
    Ok(state.media_manager.detect_system_ffmpeg())
}

#[tauri::command]
pub fn enable_system_ffmpeg(
    app: AppHandle,
    state: State<'_, AppState>,
    binary_path: String,
) -> Result<FfmpegPluginStatus, String> {
    let status = state
        .media_manager
        .enable_system_ffmpeg(Path::new(binary_path.trim()))
        .map_err(|e| e.to_string())?;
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
pub fn install_ffmpeg_plugin(
    app: AppHandle,
    state: State<'_, AppState>,
    source_path: String,
    expected_sha256: String,
) -> Result<FfmpegPluginStatus, String> {
    let status = state
        .media_manager
        .install_ffmpeg_plugin(Path::new(source_path.trim()), &expected_sha256)
        .map_err(|e| e.to_string())?;
    let _ = app.emit("ffmpeg-status-updated", &status);
    Ok(status)
}

#[tauri::command]
pub fn uninstall_ffmpeg_plugin(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<FfmpegPluginStatus, String> {
    state
        .media_manager
        .uninstall_ffmpeg_plugin()
        .map_err(|e| e.to_string())?;
    let status = state.media_manager.ffmpeg_status();
    let _ = app.emit("ffmpeg-status-updated", &status);
    Ok(status)
}

fn export_media_file_with_policy(
    src_path: &Path,
    type_tag: &str,
    ext: &str,
    settings: &pinshot_core::AppSettings,
    explicit_target: Option<&str>,
) -> Result<String, String> {
    if let Some(path_str) = explicit_target {
        let trimmed = path_str.trim();
        if !trimmed.is_empty() {
            fs::copy(src_path, trimmed).map_err(|e| format!("导出文件失败: {e}"))?;
            return Ok(trimmed.to_string());
        }
    }
    let base = format_export_file_name(&settings.filename_template, type_tag, None, None);
    let file_name = format!("{base}.{ext}");
    let dst = copy_file_to_download_dir(src_path, &file_name)
        .map_err(|e| format!("保存到下载目录失败: {e}"))?;
    Ok(dst.to_string_lossy().into_owned())
}
