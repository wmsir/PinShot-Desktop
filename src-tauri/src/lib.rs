pub mod commands;
pub mod fwpt_telemetry;
pub mod media_stream_server;
pub mod native_l10n;
pub mod state;
pub mod windows;

use pinshot_core::{
    parse_byte_range_capped, tray_menu_label, CaptureMode, HotkeyAction, HotkeyBinding,
    HotkeyRegistrationReport, RangeParseError, RecordingMode, TrayLeftClickAction,
};
use state::{install_crash_guard_hook, AppState};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use tauri::{
    menu::{MenuBuilder, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, WindowEvent,
};
use tauri_plugin_autostart::MacosLauncher;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

/// Serializes every change to the OS-level shortcut registrations (rebind, suspend, resume).
static HOTKEY_REGISTRATION_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
/// Bumped on every suspend/resume so a stale auto-resume timer never re-arms shortcuts early.
static HOTKEY_SUSPEND_GENERATION: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
/// While the settings page records a new shortcut, PinShot's own global shortcuts are released
/// so pressing an existing combination is captured as text instead of starting a screenshot.
/// They come back on resume, or by themselves after this long if the page never resumes them.
const HOTKEY_SUSPEND_MAX: std::time::Duration = std::time::Duration::from_secs(60);

pub fn set_global_hotkeys_suspended(app: &AppHandle, suspend: bool) {
    use std::sync::atomic::Ordering;
    let generation = HOTKEY_SUSPEND_GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    if !suspend {
        let state = app.state::<AppState>();
        rebind_global_shortcuts(app, &state);
        return;
    }
    {
        let _serial = HOTKEY_REGISTRATION_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let _ = app.global_shortcut().unregister_all();
    }
    let app_timer = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(HOTKEY_SUSPEND_MAX).await;
        if HOTKEY_SUSPEND_GENERATION
            .compare_exchange(
                generation,
                generation + 1,
                Ordering::SeqCst,
                Ordering::SeqCst,
            )
            .is_ok()
        {
            let state = app_timer.state::<AppState>();
            rebind_global_shortcuts(&app_timer, &state);
        }
    });
}

/// Dynamically unregisters old shortcuts and registers each enabled hotkey independently,
/// recording per-key conflict status into both `AppSettings` and `AppState::hotkey_reports`.
pub fn rebind_global_shortcuts(app: &AppHandle, state: &AppState) -> Vec<HotkeyRegistrationReport> {
    let _serial = HOTKEY_REGISTRATION_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();

    let mut bindings = state
        .settings
        .lock()
        .map(|s| s.hotkeys.clone())
        .unwrap_or_default();

    let mut reports = Vec::with_capacity(bindings.len());
    for binding in &mut bindings {
        binding.conflict_message.clear();
        let trimmed = binding.shortcut.trim().to_string();
        if !binding.enabled || trimmed.is_empty() {
            reports.push(HotkeyRegistrationReport {
                action: binding.action,
                shortcut: trimmed,
                registered: false,
                conflict_message: None,
            });
            continue;
        }
        match trimmed.parse::<Shortcut>() {
            Ok(sc) => {
                let action = binding.action;
                let res = gs.on_shortcut(sc, move |handle, _shortcut, event| {
                    if event.state == ShortcutState::Pressed {
                        dispatch_hotkey_action(handle, action);
                    }
                });
                match res {
                    Ok(()) => {
                        reports.push(HotkeyRegistrationReport {
                            action: binding.action,
                            shortcut: trimmed,
                            registered: true,
                            conflict_message: None,
                        });
                    }
                    Err(err) => {
                        let msg = format!("快捷键已被占用或系统保留 ({err})");
                        binding.conflict_message = msg.clone();
                        reports.push(HotkeyRegistrationReport {
                            action: binding.action,
                            shortcut: trimmed,
                            registered: false,
                            conflict_message: Some(msg),
                        });
                    }
                }
            }
            Err(err) => {
                let msg = format!("快捷键格式无效 ({err})");
                binding.conflict_message = msg.clone();
                reports.push(HotkeyRegistrationReport {
                    action: binding.action,
                    shortcut: trimmed,
                    registered: false,
                    conflict_message: Some(msg),
                });
            }
        }
    }

    refresh_tray_hotkey_labels(&bindings);
    if let Ok(mut guard) = state.settings.lock() {
        if guard.hotkeys != bindings {
            guard.hotkeys = bindings;
            state.persist_settings(&guard);
        }
    }
    if let Ok(mut rep_guard) = state.hotkey_reports.lock() {
        *rep_guard = reports.clone();
    }
    reports
}

/// Applies all enabled global hotkeys and returns updated `HotkeyBinding` list.
pub fn apply_registered_hotkeys(app: &AppHandle, state: &AppState) -> Vec<HotkeyBinding> {
    let _ = rebind_global_shortcuts(app, state);
    state
        .settings
        .lock()
        .map(|s| s.hotkeys.clone())
        .unwrap_or_default()
}

/// Hotkey and tray actions have no window to show an error in, so a failure that would otherwise
/// vanish (capture backend error, timeout, empty clipboard...) is reported as a corner toast.
/// Busy repeats and Pro-gated actions (which already open the upgrade window) stay quiet.
fn report_hotkey_failure<T>(app: &AppHandle, title: &str, result: Result<T, String>) {
    let Err(err) = result else {
        return;
    };
    if err.contains("正在准备截屏画面") || err.contains("Pro 专业版功能") {
        return;
    }
    let state = app.state::<AppState>();
    windows::show_action_result_toast(app, &state, title, &err, "warning");
}

/// Dispatches global hotkey & tray callbacks asynchronously onto `tauri::async_runtime`
/// so the OS UI message pump never blocks or deadlocks on Windows WebView2.
fn dispatch_hotkey_action(app: &AppHandle, action: HotkeyAction) {
    let app_owned = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = app_owned.state::<AppState>();
        let consented = state
            .privacy_consent
            .lock()
            .map(|c| c.accepted)
            .unwrap_or(false);
        if !consented {
            windows::show_main_window(&app_owned);
            return;
        }

        match action {
            HotkeyAction::Capture => {
                report_hotkey_failure(
                    &app_owned,
                    "截屏未能启动",
                    commands::capture::start_capture(
                        app_owned.clone(),
                        state,
                        Some(CaptureMode::Standard),
                        None,
                    )
                    .await,
                );
            }
            HotkeyAction::CaptureWindow => {
                report_hotkey_failure(
                    &app_owned,
                    "单窗口截屏未能启动",
                    commands::capture::start_capture(
                        app_owned.clone(),
                        state,
                        Some(CaptureMode::WindowPick),
                        None,
                    )
                    .await,
                );
            }
            HotkeyAction::PinClipboard => {
                report_hotkey_failure(
                    &app_owned,
                    "没能贴出剪贴板内容",
                    commands::pin::pin_from_clipboard(app_owned.clone(), state).await,
                );
            }
            HotkeyAction::ScrollCapture => {
                let is_scrolling = state.scroll_session.lock().is_ok_and(|g| g.is_some());
                if is_scrolling {
                    let _ = commands::media::finish_scroll_capture(
                        app_owned.clone(),
                        state,
                        "copy".to_string(),
                        None,
                    )
                    .await;
                } else {
                    report_hotkey_failure(
                        &app_owned,
                        "截屏未能启动",
                        commands::capture::start_capture(
                            app_owned.clone(),
                            state,
                            Some(CaptureMode::Scroll),
                            None,
                        )
                        .await,
                    );
                }
            }
            HotkeyAction::OcrCapture => {
                report_hotkey_failure(
                    &app_owned,
                    "截屏未能启动",
                    commands::capture::start_capture(
                        app_owned.clone(),
                        state,
                        Some(CaptureMode::Ocr),
                        None,
                    )
                    .await,
                );
            }
            HotkeyAction::CaptureTextSilent => {
                report_hotkey_failure(
                    &app_owned,
                    "极速静默识字未能启动",
                    commands::capture::start_capture(
                        app_owned.clone(),
                        state,
                        Some(CaptureMode::OcrSilent),
                        None,
                    )
                    .await,
                );
            }
            HotkeyAction::RecordScreen => {
                let is_recording = state
                    .video_recorder
                    .lock()
                    .map(|g| g.is_some())
                    .unwrap_or(false);
                if is_recording {
                    let _ = commands::media::stop_screen_recording(app_owned.clone(), state).await;
                } else {
                    let rec_mode = state
                        .settings
                        .lock()
                        .map(|s| s.recording_mode)
                        .unwrap_or_default();
                    match rec_mode {
                        RecordingMode::Fullscreen => {
                            open_recording_confirmation_dialog(&app_owned, "display").await;
                        }
                        RecordingMode::Region => {
                            report_hotkey_failure(
                                &app_owned,
                                "截屏未能启动",
                                commands::capture::start_capture(
                                    app_owned.clone(),
                                    state,
                                    Some(CaptureMode::RecordRegion),
                                    None,
                                )
                                .await,
                            );
                        }
                    }
                }
            }
            HotkeyAction::RecordRegion => {
                let is_recording = state
                    .video_recorder
                    .lock()
                    .map(|g| g.is_some())
                    .unwrap_or(false);
                if is_recording {
                    let _ = commands::media::stop_screen_recording(app_owned.clone(), state).await;
                } else {
                    report_hotkey_failure(
                        &app_owned,
                        "截屏未能启动",
                        commands::capture::start_capture(
                            app_owned.clone(),
                            state,
                            Some(CaptureMode::RecordRegion),
                            None,
                        )
                        .await,
                    );
                }
            }
            HotkeyAction::RecordingMarker => {
                let is_recording = state
                    .video_recorder
                    .lock()
                    .map(|g| g.is_some())
                    .unwrap_or(false);
                if is_recording {
                    let _ =
                        commands::media::add_recording_marker(app_owned.clone(), state, None).await;
                } else {
                    windows::maybe_show_tray_toast(
                        &app_owned,
                        &state,
                        "录屏打点标记",
                        "请先开始录屏，录屏过程中按此快捷键可随时标记重点时间点",
                        "info",
                    );
                }
            }
            HotkeyAction::GifCapture => {
                let is_gif_recording = state.gif_recorder.lock().is_ok_and(|g| g.is_some());
                if is_gif_recording {
                    let auto_save = state
                        .settings
                        .lock()
                        .map(|s| s.auto_save_to_download_dir)
                        .unwrap_or(false);
                    if auto_save {
                        let _ = commands::media::stop_gif_recording(app_owned.clone(), state, None)
                            .await;
                    } else {
                        let _ = app_owned.emit("gif-bar-request-stop", true);
                    }
                } else {
                    report_hotkey_failure(
                        &app_owned,
                        "截屏未能启动",
                        commands::capture::start_capture(
                            app_owned.clone(),
                            state,
                            Some(CaptureMode::GifRegion),
                            None,
                        )
                        .await,
                    );
                }
            }
            HotkeyAction::ToggleClickThrough => {
                let _ = commands::pin::clear_all_pin_click_through(app_owned.clone(), state).await;
            }
            HotkeyAction::ColorPicker => {
                report_hotkey_failure(
                    &app_owned,
                    "截屏未能启动",
                    commands::capture::start_capture(
                        app_owned.clone(),
                        state,
                        Some(CaptureMode::Eyedropper),
                        None,
                    )
                    .await,
                );
            }
            HotkeyAction::QrScan => {
                report_hotkey_failure(
                    &app_owned,
                    "截屏未能启动",
                    commands::capture::start_capture(
                        app_owned.clone(),
                        state,
                        Some(CaptureMode::QrScan),
                        None,
                    )
                    .await,
                );
            }
            HotkeyAction::RepeatLastCapture => {
                report_hotkey_failure(
                    &app_owned,
                    "重复上次截屏失败",
                    commands::capture::repeat_last_capture(app_owned.clone(), state, Some(true))
                        .await,
                );
            }
            HotkeyAction::DelayCapture => {
                report_hotkey_failure(
                    &app_owned,
                    "延时截屏未能启动",
                    commands::capture::start_delayed_capture(
                        app_owned.clone(),
                        state,
                        None,
                        Some(CaptureMode::Standard),
                        None,
                    )
                    .await,
                );
            }
            HotkeyAction::ToggleAllPins => {
                let _ = commands::pin::toggle_all_pins_visibility(app_owned.clone(), state).await;
            }
            HotkeyAction::ToggleSplitDock => {
                report_hotkey_failure(
                    &app_owned,
                    "侧边分屏停靠栏启动失败",
                    commands::split::open_or_toggle_split_dock(
                        app_owned.clone(),
                        state,
                        None,
                        None,
                    )
                    .await,
                );
            }
            HotkeyAction::ClipboardHistory => {
                let _ = windows::toggle_clipboard_popup_window(&app_owned);
            }
            HotkeyAction::PasteStackNext => {
                report_hotkey_failure(
                    &app_owned,
                    "队列粘贴失败",
                    commands::clipboard::pop_paste_stack_next(app_owned.clone(), state).await,
                );
            }
            HotkeyAction::ToggleTeleprompter => {
                let _ = windows::toggle_teleprompter_window(&app_owned);
            }
        }
    });
}

/// Opens the main Studio Recorder confirmation modal for fullscreen/window recording so EVERY
/// video recording requires explicit user confirmation instead of starting silently without a prompt.
async fn open_recording_confirmation_dialog(app: &AppHandle, target_kind: &str) {
    let state = app.state::<AppState>();
    let consented = state
        .privacy_consent
        .lock()
        .map(|c| c.accepted)
        .unwrap_or(false);
    if !consented {
        windows::show_main_window(app);
        return;
    }
    if commands::media::ensure_pro_or_paywall_async(
        app,
        &state,
        pinshot_core::ProFeatureKey::ScreenRecord,
        "高清录屏",
    )
    .await
    .is_err()
    {
        return;
    }
    windows::show_main_window(app);
    if let Some(win) = app.get_webview_window(windows::WINDOW_MAIN) {
        windows::focus_window_foreground(&win);
    }
    let _ = app.emit_to(
        windows::WINDOW_MAIN,
        "open-studio-recorder",
        serde_json::json!({ "targetKind": target_kind }),
    );
}

fn dispatch_record_direct(app: &AppHandle, region: bool) {
    let app_owned = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = app_owned.state::<AppState>();
        let consented = state
            .privacy_consent
            .lock()
            .map(|c| c.accepted)
            .unwrap_or(false);
        if !consented {
            windows::show_main_window(&app_owned);
            return;
        }
        let is_recording = state
            .video_recorder
            .lock()
            .map(|g| g.is_some())
            .unwrap_or(false);
        if is_recording {
            let _ = commands::media::stop_screen_recording(app_owned.clone(), state).await;
            return;
        }
        if region {
            report_hotkey_failure(
                &app_owned,
                "区域录屏未能启动",
                commands::capture::start_capture(
                    app_owned.clone(),
                    state,
                    Some(CaptureMode::RecordRegion),
                    None,
                )
                .await,
            );
        } else {
            open_recording_confirmation_dialog(&app_owned, "display").await;
        }
    });
}

fn dispatch_native_recording_border_action(
    app: AppHandle,
    action: pinshot_platform::NativeRecordingBorderAction,
) {
    use pinshot_platform::NativeRecordingBorderAction as Act;
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let has_video = state.video_recorder.lock().is_ok_and(|g| g.is_some());
        let has_gif = state.gif_recorder.lock().is_ok_and(|g| g.is_some());
        let has_scroll = state.scroll_session.lock().is_ok_and(|g| g.is_some());

        if has_video {
            match action {
                Act::Stop => {
                    let _ = commands::media::stop_screen_recording(app.clone(), state).await;
                }
                Act::TogglePause => {
                    let paused = state
                        .video_recorder
                        .lock()
                        .ok()
                        .and_then(|g| g.as_ref().map(|r| r.is_paused()))
                        .unwrap_or(false);
                    let _ = commands::media::pause_or_resume_recording(app.clone(), state, !paused);
                    let _ = app.emit(&format!("{}-updated", windows::WINDOW_RECORDER_BAR), true);
                }
                Act::Restart => {
                    let _ = commands::media::restart_screen_recording(app.clone(), state).await;
                }
                Act::AddMarker => {
                    let _ = commands::media::add_recording_marker(app.clone(), state, None).await;
                }
                Act::ToggleMicMute => {
                    let muted = state
                        .video_recorder
                        .lock()
                        .ok()
                        .and_then(|g| g.as_ref().map(|r| r.is_mic_muted()))
                        .unwrap_or(false);
                    let _ = commands::media::set_recording_mic_muted(app.clone(), state, !muted);
                }
                Act::ToggleControlBar => {
                    let bar_vis = app
                        .get_webview_window(windows::WINDOW_RECORDER_BAR)
                        .and_then(|w| w.is_visible().ok())
                        .unwrap_or(false);
                    if bar_vis {
                        let _ = commands::media::hide_recorder_bar(app.clone()).await;
                    } else {
                        let _ = commands::media::show_recorder_bar(app.clone(), state).await;
                    }
                }
                Act::ToggleCameraBubble => {
                    let is_open = state
                        .camera_bubble_config
                        .lock()
                        .map(|c| c.enabled)
                        .unwrap_or(false);
                    if is_open {
                        let _ = commands::media::close_camera_bubble(app.clone(), state).await;
                    } else {
                        let _ = commands::media::open_camera_bubble(app.clone(), state, None).await;
                    }
                }
                Act::ToggleTeleprompter => {
                    let _ = windows::toggle_teleprompter_window(&app);
                }
                Act::Cancel => {
                    let _ = commands::media::cancel_screen_recording(app.clone(), state).await;
                }
            }
            return;
        }

        if has_gif {
            match action {
                Act::Stop => {
                    let auto_save = state
                        .settings
                        .lock()
                        .map(|s| s.auto_save_to_download_dir)
                        .unwrap_or(false);
                    if auto_save {
                        let _ = commands::media::stop_gif_recording(app.clone(), state, None).await;
                    } else {
                        let _ = windows::open_gif_bar(&app);
                        let _ = app.emit("gif-bar-request-stop", true);
                    }
                }
                Act::TogglePause => {
                    let paused = state
                        .gif_recorder
                        .lock()
                        .ok()
                        .and_then(|g| g.as_ref().map(|r| r.is_paused()))
                        .unwrap_or(false);
                    let _ = commands::media::set_gif_recording_paused(app.clone(), state, !paused).await;
                    let _ = app.emit(&format!("{}-updated", windows::WINDOW_GIF_BAR), true);
                }
                Act::ToggleControlBar => {
                    let bar_vis = app
                        .get_webview_window(windows::WINDOW_GIF_BAR)
                        .and_then(|w| w.is_visible().ok())
                        .unwrap_or(false);
                    if bar_vis {
                        windows::hide_gif_bar_window(&app);
                    } else {
                        let _ = windows::open_gif_bar(&app);
                    }
                }
                Act::Cancel => {
                    let _ = commands::media::cancel_gif_recording(app.clone(), state).await;
                }
                _ => {}
            }
            return;
        }

        if has_scroll {
            match action {
                Act::Stop => {
                    let _ = commands::media::finish_scroll_capture(
                        app.clone(),
                        state,
                        "copy".to_string(),
                        None,
                    )
                    .await;
                }
                Act::Cancel => {
                    let _ = commands::media::cancel_scroll_capture(app.clone(), state).await;
                }
                _ => {}
            }
        }
    });
}

/// Tray menu items whose label shows the user's current global hotkey, refreshed on rebinding
/// or when the active UI locale changes.
type TrayHotkeyItem = (HotkeyAction, &'static str, MenuItem<tauri::Wry>);
type TrayStaticItem = (&'static str, MenuItem<tauri::Wry>);
static TRAY_HOTKEY_ITEMS: std::sync::Mutex<Vec<TrayHotkeyItem>> = std::sync::Mutex::new(Vec::new());
static TRAY_STATIC_ITEMS: std::sync::Mutex<Vec<TrayStaticItem>> = std::sync::Mutex::new(Vec::new());
static SYSTEM_TRAY_READY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn tray_hotkey_item(
    app: &AppHandle,
    id: &str,
    base: &'static str,
    action: HotkeyAction,
    hotkeys: &[HotkeyBinding],
) -> Result<MenuItem<tauri::Wry>, String> {
    let localized_base = native_l10n::tr(base);
    let label = tray_menu_label(localized_base, action, hotkeys, cfg!(target_os = "macos"));
    let item = MenuItem::with_id(app, id, label, true, None::<&str>).map_err(|e| e.to_string())?;
    if let Ok(mut registry) = TRAY_HOTKEY_ITEMS.lock() {
        registry.push((action, base, item.clone()));
    }
    Ok(item)
}

fn tray_static_item(
    app: &AppHandle,
    id: &str,
    base: &'static str,
) -> Result<MenuItem<tauri::Wry>, String> {
    let item = MenuItem::with_id(app, id, native_l10n::tr(base), true, None::<&str>)
        .map_err(|e| e.to_string())?;
    if let Ok(mut registry) = TRAY_STATIC_ITEMS.lock() {
        registry.push((base, item.clone()));
    }
    Ok(item)
}

/// Re-labels tray menu entries so they always show the hotkeys that are actually bound
/// (labels used to be hard-coded to the defaults and went stale after rebinding).
fn refresh_tray_hotkey_labels(hotkeys: &[HotkeyBinding]) {
    let Ok(registry) = TRAY_HOTKEY_ITEMS.lock() else {
        return;
    };
    for (action, base, item) in registry.iter() {
        let localized_base = native_l10n::tr(base);
        let label = tray_menu_label(localized_base, *action, hotkeys, cfg!(target_os = "macos"));
        let _ = item.set_text(label);
    }
}

/// Updates all native tray menu labels and the tray tooltip to match the active UI locale.
pub fn refresh_tray_locale(app: &AppHandle) {
    let hotkeys = app
        .try_state::<AppState>()
        .and_then(|st| st.settings.lock().ok().map(|s| s.hotkeys.clone()))
        .unwrap_or_default();
    refresh_tray_hotkey_labels(&hotkeys);
    if let Ok(registry) = TRAY_STATIC_ITEMS.lock() {
        for (base, item) in registry.iter() {
            let _ = item.set_text(native_l10n::tr(base));
        }
    }
    let is_recording = app
        .try_state::<AppState>()
        .is_some_and(|st| st.video_recorder.lock().is_ok_and(|g| g.is_some()));
    windows::update_tray_recording_tooltip(app, is_recording);
}

fn setup_system_tray(app: &AppHandle) -> Result<(), String> {
    let hotkeys = app
        .try_state::<AppState>()
        .and_then(|st| st.settings.lock().ok().map(|s| s.hotkeys.clone()))
        .unwrap_or_default();
    if let Ok(mut registry) = TRAY_HOTKEY_ITEMS.lock() {
        registry.clear();
    }
    if let Ok(mut registry) = TRAY_STATIC_ITEMS.lock() {
        registry.clear();
    }
    let item_capture = tray_hotkey_item(
        app,
        "tray_capture",
        "区域截图",
        HotkeyAction::Capture,
        &hotkeys,
    )?;
    let item_capture_window = tray_hotkey_item(
        app,
        "tray_capture_window",
        "单窗口截图",
        HotkeyAction::CaptureWindow,
        &hotkeys,
    )?;
    let item_delay = tray_hotkey_item(
        app,
        "tray_delay",
        "延时截图",
        HotkeyAction::DelayCapture,
        &hotkeys,
    )?;
    let item_repeat = tray_hotkey_item(
        app,
        "tray_repeat",
        "重复上次选区",
        HotkeyAction::RepeatLastCapture,
        &hotkeys,
    )?;
    let item_pin = tray_hotkey_item(
        app,
        "tray_pin",
        "剪贴板置顶贴图",
        HotkeyAction::PinClipboard,
        &hotkeys,
    )?;
    let item_toggle_pins = tray_hotkey_item(
        app,
        "tray_toggle_pins",
        "隐藏/显示全部贴图",
        HotkeyAction::ToggleAllPins,
        &hotkeys,
    )?;
    let item_split_dock = tray_hotkey_item(
        app,
        "tray_split_dock",
        "侧边分屏停靠栏",
        HotkeyAction::ToggleSplitDock,
        &hotkeys,
    )?;
    let item_split_compare = tray_static_item(app, "tray_split_compare", "双图分屏 / 卷帘对比")?;
    let item_photo_viewer = tray_static_item(app, "tray_photo_viewer", "极速看图")?;
    let item_toggle_desktop_icons =
        tray_static_item(app, "tray_toggle_desktop_icons", "隐藏 / 显示桌面图标")?;
    let item_delayed_3s = tray_static_item(app, "tray_delayed_3s", "延时 3 秒截图")?;
    let item_clipboard = tray_hotkey_item(
        app,
        "tray_clipboard",
        "剪贴板历史",
        HotkeyAction::ClipboardHistory,
        &hotkeys,
    )?;
    let item_paste_stack = tray_hotkey_item(
        app,
        "tray_paste_stack",
        "队列粘贴下一条",
        HotkeyAction::PasteStackNext,
        &hotkeys,
    )?;
    let item_teleprompter = tray_hotkey_item(
        app,
        "tray_teleprompter",
        "录屏隐形提词器",
        HotkeyAction::ToggleTeleprompter,
        &hotkeys,
    )?;
    let item_camera_bubble = tray_static_item(app, "tray_camera_bubble", "摄像头画中画悬浮窗")?;
    let item_scroll = tray_hotkey_item(
        app,
        "tray_scroll",
        "滚动长截图",
        HotkeyAction::ScrollCapture,
        &hotkeys,
    )?;
    let item_ocr = tray_hotkey_item(
        app,
        "tray_ocr",
        "离线 OCR 识字",
        HotkeyAction::OcrCapture,
        &hotkeys,
    )?;
    let item_ocr_silent = tray_hotkey_item(
        app,
        "tray_ocr_silent",
        "极速静默识字",
        HotkeyAction::CaptureTextSilent,
        &hotkeys,
    )?;
    let item_sop = tray_static_item(app, "tray_sop", "自动录制 SOP 手册")?;
    let item_record_full = tray_hotkey_item(
        app,
        "tray_record_full",
        "全屏录屏",
        HotkeyAction::RecordScreen,
        &hotkeys,
    )?;
    let item_record_region = tray_hotkey_item(
        app,
        "tray_record_region",
        "区域录屏",
        HotkeyAction::RecordRegion,
        &hotkeys,
    )?;
    let item_toggle_rec_bar =
        tray_static_item(app, "tray_toggle_recorder_bar", "显示/隐藏后台录屏控制栏")?;
    let item_gif = tray_hotkey_item(
        app,
        "tray_gif",
        "区域 GIF 动图",
        HotkeyAction::GifCapture,
        &hotkeys,
    )?;
    let item_color = tray_hotkey_item(
        app,
        "tray_color",
        "屏幕像素取色",
        HotkeyAction::ColorPicker,
        &hotkeys,
    )?;
    let item_qr = tray_hotkey_item(
        app,
        "tray_qr",
        "离线屏幕扫码",
        HotkeyAction::QrScan,
        &hotkeys,
    )?;
    let item_rescue = tray_static_item(app, "tray_clear_ct", "解除全部鼠标穿透")?;
    let item_show = tray_static_item(app, "tray_show", "打开主界面")?;
    let item_quit = tray_static_item(app, "tray_quit", "退出 瞬贴 PinShot")?;

    let menu = MenuBuilder::new(app)
        .item(&item_capture)
        .item(&item_capture_window)
        .item(&item_delay)
        .item(&item_delayed_3s)
        .item(&item_repeat)
        .item(&item_toggle_desktop_icons)
        .item(&item_pin)
        .item(&item_toggle_pins)
        .item(&item_split_dock)
        .item(&item_split_compare)
        .item(&item_photo_viewer)
        .item(&item_clipboard)
        .item(&item_paste_stack)
        .item(&item_teleprompter)
        .item(&item_camera_bubble)
        .item(&item_scroll)
        .item(&item_ocr)
        .item(&item_ocr_silent)
        .item(&item_sop)
        .separator()
        .item(&item_record_full)
        .item(&item_record_region)
        .item(&item_toggle_rec_bar)
        .item(&item_gif)
        .item(&item_color)
        .item(&item_qr)
        .separator()
        .item(&item_rescue)
        .item(&item_show)
        .separator()
        .item(&item_quit)
        .build()
        .map_err(|e| e.to_string())?;

    #[cfg(target_os = "macos")]
    let icon_bytes: &[u8] = include_bytes!("../icons/tray_icon_template.png");
    #[cfg(not(target_os = "macos"))]
    let icon_bytes: &[u8] = include_bytes!("../icons/tray_icon.png");

    let tray_icon = tauri::image::Image::from_bytes(icon_bytes).map_err(|e| e.to_string())?;

    let builder = TrayIconBuilder::with_id("pinshot_tray");
    #[cfg(target_os = "macos")]
    let builder = builder.icon_templated(tray_icon);
    #[cfg(not(target_os = "macos"))]
    let builder = builder.icon(tray_icon);

    builder
        .tooltip(native_l10n::tray_tooltip(false))
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|handle, event| match event.id().as_ref() {
            "tray_capture" => dispatch_hotkey_action(handle, HotkeyAction::Capture),
            "tray_capture_window" => dispatch_hotkey_action(handle, HotkeyAction::CaptureWindow),
            "tray_delay" => dispatch_hotkey_action(handle, HotkeyAction::DelayCapture),
            "tray_delayed_3s" => {
                let app_owned = handle.clone();
                tauri::async_runtime::spawn(async move {
                    let st = app_owned.state::<AppState>();
                    let _ = commands::capture::start_delayed_capture(
                        app_owned.clone(),
                        st,
                        Some(3),
                        Some(CaptureMode::Standard),
                        None,
                    )
                    .await;
                });
            }
            "tray_toggle_desktop_icons" => {
                let app_owned = handle.clone();
                tauri::async_runtime::spawn(async move {
                    let next = !pinshot_platform::are_desktop_icons_hidden();
                    let _ = commands::settings::set_desktop_icons_hidden(app_owned, next).await;
                });
            }
            "tray_repeat" => dispatch_hotkey_action(handle, HotkeyAction::RepeatLastCapture),
            "tray_pin" => dispatch_hotkey_action(handle, HotkeyAction::PinClipboard),
            "tray_toggle_pins" => dispatch_hotkey_action(handle, HotkeyAction::ToggleAllPins),
            "tray_split_dock" => dispatch_hotkey_action(handle, HotkeyAction::ToggleSplitDock),
            "tray_split_compare" => {
                let app_owned = handle.clone();
                tauri::async_runtime::spawn(async move {
                    let st = app_owned.state::<AppState>();
                    let consented = st
                        .privacy_consent
                        .lock()
                        .map(|c| c.accepted)
                        .unwrap_or(false);
                    if !consented {
                        windows::show_main_window(&app_owned);
                        return;
                    }
                    let _ = commands::split::open_split_compare(
                        app_owned.clone(),
                        st,
                        None,
                        None,
                        None,
                        None,
                        None,
                    )
                    .await;
                });
            }
            "tray_photo_viewer" => {
                let app_owned = handle.clone();
                tauri::async_runtime::spawn(async move {
                    let consented = app_owned
                        .try_state::<AppState>()
                        .is_some_and(|st| st.is_privacy_consent_accepted());
                    if !consented {
                        windows::show_main_window(&app_owned);
                        return;
                    }
                    let _ = windows::open_photo_editor_window(&app_owned);
                });
            }
            "tray_sop" => {
                let app_owned = handle.clone();
                tauri::async_runtime::spawn(async move {
                    let st = app_owned.state::<AppState>();
                    let consented = st
                        .privacy_consent
                        .lock()
                        .map(|c| c.accepted)
                        .unwrap_or(false);
                    if !consented {
                        windows::show_main_window(&app_owned);
                        return;
                    }
                    let _ =
                        commands::sop::start_sop_recording(app_owned.clone(), st, None, Some(true))
                            .await;
                });
            }
            "tray_clipboard" => dispatch_hotkey_action(handle, HotkeyAction::ClipboardHistory),
            "tray_paste_stack" => dispatch_hotkey_action(handle, HotkeyAction::PasteStackNext),
            "tray_teleprompter" => dispatch_hotkey_action(handle, HotkeyAction::ToggleTeleprompter),
            "tray_camera_bubble" => {
                let app_owned = handle.clone();
                tauri::async_runtime::spawn(async move {
                    let st = app_owned.state::<AppState>();
                    let is_open = st
                        .camera_bubble_config
                        .lock()
                        .map(|c| c.enabled)
                        .unwrap_or(false);
                    if is_open {
                        let _ =
                            commands::media::close_camera_bubble(app_owned.clone(), st).await;
                    } else {
                        let _ = commands::media::open_camera_bubble(app_owned.clone(), st, None)
                            .await;
                    }
                });
            }
            "tray_scroll" => dispatch_hotkey_action(handle, HotkeyAction::ScrollCapture),
            "tray_ocr" => dispatch_hotkey_action(handle, HotkeyAction::OcrCapture),
            "tray_ocr_silent" => dispatch_hotkey_action(handle, HotkeyAction::CaptureTextSilent),
            "tray_record_full" => dispatch_record_direct(handle, false),
            "tray_record_region" => dispatch_record_direct(handle, true),
            "tray_toggle_recorder_bar" => {
                let app_owned = handle.clone();
                tauri::async_runtime::spawn(async move {
                    let is_recording = app_owned
                        .try_state::<AppState>()
                        .is_some_and(|st| st.video_recorder.lock().is_ok_and(|g| g.is_some()));
                    if is_recording {
                        let bar_visible = app_owned
                            .get_webview_window(windows::WINDOW_RECORDER_BAR)
                            .and_then(|w| w.is_visible().ok())
                            .unwrap_or(false);
                        if bar_visible {
                            let _ = commands::media::hide_recorder_bar(app_owned.clone()).await;
                        } else {
                            let st = app_owned.state::<AppState>();
                            let _ =
                                commands::media::show_recorder_bar(app_owned.clone(), st).await;
                        }
                    }
                });
            }
            "tray_gif" => dispatch_hotkey_action(handle, HotkeyAction::GifCapture),
            "tray_color" => dispatch_hotkey_action(handle, HotkeyAction::ColorPicker),
            "tray_qr" => dispatch_hotkey_action(handle, HotkeyAction::QrScan),
            "tray_clear_ct" => dispatch_hotkey_action(handle, HotkeyAction::ToggleClickThrough),
            "tray_show" => windows::show_main_window(handle),
            "tray_quit" => {
                commands::settings::request_graceful_app_exit(handle);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| match event {
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } => {
                let handle = tray.app_handle();
                let state = handle.state::<AppState>();
                // If recording silently in background with the control bar hidden, clicking the tray
                // restores the control bar instead of interrupting the recording.
                if state.video_recorder.lock().is_ok_and(|g| g.is_some()) {
                    let app_owned = handle.clone();
                    tauri::async_runtime::spawn(async move {
                        let st = app_owned.state::<AppState>();
                        let _ = commands::media::show_recorder_bar(app_owned.clone(), st).await;
                    });
                    return;
                }
                if state.gif_recorder.lock().is_ok_and(|g| g.is_some()) {
                    let _ = windows::open_gif_bar(handle);
                    return;
                }
                let action = state
                    .settings
                    .lock()
                    .map(|s| s.tray_left_click_action)
                    .unwrap_or_default();
                match action {
                    TrayLeftClickAction::ShowMain => {
                        windows::show_main_window(handle);
                    }
                    TrayLeftClickAction::Capture => {
                        dispatch_hotkey_action(handle, HotkeyAction::Capture);
                    }
                }
            }
            TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            } => {
                let handle = tray.app_handle();
                let state = handle.state::<AppState>();
                if state.video_recorder.lock().is_ok_and(|g| g.is_some()) {
                    let app_owned = handle.clone();
                    tauri::async_runtime::spawn(async move {
                        let st = app_owned.state::<AppState>();
                        let _ = commands::media::show_recorder_bar(app_owned.clone(), st).await;
                    });
                } else if state.gif_recorder.lock().is_ok_and(|g| g.is_some()) {
                    let _ = windows::open_gif_bar(handle);
                } else {
                    windows::show_main_window(handle);
                }
            }
            _ => {}
        })
        .build(app)
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Extracts `<frame_id>` cleanly from both `pinshot://localhost/frame/<id>` (macOS/Linux)
/// and `http://pinshot.localhost/frame/<id>` (Windows WebView2).
fn extract_frame_id_from_uri(uri: &str) -> Option<String> {
    extract_segment_after(uri, "/frame/")
}

/// Extracts `<thumb_id>` cleanly from both `pinshot://localhost/thumb/<id>` (macOS/Linux)
/// and `http://pinshot.localhost/thumb/<id>` (Windows WebView2).
fn extract_thumb_id_from_uri(uri: &str) -> Option<String> {
    extract_segment_after(uri, "/thumb/")
}

/// Extracts `<media_id>` cleanly from both `pinshot://localhost/media/<id>` (macOS/Linux)
/// and `http://pinshot.localhost/media/<id>` (Windows WebView2).
fn extract_media_id_from_uri(uri: &str) -> Option<String> {
    extract_segment_after(uri, "/media/")
}

/// Extracts `<token>` for sibling photo thumbnails (`/photo-thumb/<token>`).
fn extract_photo_thumb_token_from_uri(uri: &str) -> Option<String> {
    extract_segment_after(uri, "/photo-thumb/")
}

/// Extracts `<token>` for active animated/raw photo streaming (`/photo-raw/<token>`).
fn extract_photo_raw_token_from_uri(uri: &str) -> Option<String> {
    extract_segment_after(uri, "/photo-raw/")
}

fn extract_segment_after(uri: &str, marker: &str) -> Option<String> {
    let without_query = uri.split('?').next().unwrap_or(uri);
    let idx = without_query.find(marker)?;
    let raw = &without_query[idx + marker.len()..];
    let trimmed = raw.trim_matches('/');
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn infer_media_mime(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    match ext.as_str() {
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "mp3" => "audio/mpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "apng" | "png" => "image/png",
        _ => "video/mp4",
    }
}

/// Serves an on-disk media file with full RFC 9110 HTTP `206 Partial Content` & `HEAD` support.
fn serve_media_range_response(
    path: &Path,
    range_header: Option<&str>,
    head_only: bool,
) -> tauri::http::Response<Vec<u8>> {
    const MAX_STREAM_CHUNK_BYTES: u64 = 4 * 1024 * 1024;
    let Ok(mut file) = File::open(path) else {
        return tauri::http::Response::builder()
            .status(404)
            .header("Content-Type", "text/plain")
            .header("Access-Control-Allow-Origin", "*")
            .body(if head_only {
                Vec::new()
            } else {
                b"media not found".to_vec()
            })
            .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()));
    };
    let Ok(meta) = file.metadata() else {
        return tauri::http::Response::builder()
            .status(500)
            .header("Access-Control-Allow-Origin", "*")
            .body(if head_only {
                Vec::new()
            } else {
                b"media stat failed".to_vec()
            })
            .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()));
    };
    let total = meta.len();
    let mime = infer_media_mime(path);

    if let Some(raw_range) = range_header {
        match parse_byte_range_capped(raw_range, total, MAX_STREAM_CHUNK_BYTES) {
            Ok(range) => {
                if head_only {
                    return tauri::http::Response::builder()
                        .status(206)
                        .header("Content-Type", mime)
                        .header("Accept-Ranges", "bytes")
                        .header("Content-Range", range.content_range_header())
                        .header("Content-Length", range.len().to_string())
                        .header("Cache-Control", "no-store")
                        .header("Access-Control-Allow-Origin", "*")
                        .header(
                            "Access-Control-Expose-Headers",
                            "Content-Range, Accept-Ranges, Content-Length",
                        )
                        .body(Vec::new())
                        .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()));
                }
                let chunk_len = range.len() as usize;
                let mut buf = Vec::with_capacity(chunk_len);
                if file.seek(SeekFrom::Start(range.start)).is_ok()
                    && file.take(range.len()).read_to_end(&mut buf).is_ok()
                {
                    let actual_end = if buf.is_empty() {
                        range.start
                    } else {
                        range.start + (buf.len() as u64) - 1
                    };
                    let content_range = format!("bytes {}-{}/{}", range.start, actual_end, total);
                    return tauri::http::Response::builder()
                        .status(206)
                        .header("Content-Type", mime)
                        .header("Accept-Ranges", "bytes")
                        .header("Content-Range", content_range)
                        .header("Content-Length", buf.len().to_string())
                        .header("Cache-Control", "no-store")
                        .header("Access-Control-Allow-Origin", "*")
                        .header(
                            "Access-Control-Expose-Headers",
                            "Content-Range, Accept-Ranges, Content-Length",
                        )
                        .body(buf)
                        .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()));
                }
                return tauri::http::Response::builder()
                    .status(500)
                    .header("Access-Control-Allow-Origin", "*")
                    .body(b"media read failed".to_vec())
                    .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()));
            }
            Err(RangeParseError::Unsatisfiable) => {
                return tauri::http::Response::builder()
                    .status(416)
                    .header("Accept-Ranges", "bytes")
                    .header("Content-Range", format!("bytes */{total}"))
                    .header("Access-Control-Allow-Origin", "*")
                    .body(Vec::new())
                    .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()));
            }
            Err(RangeParseError::Malformed) => {
                return tauri::http::Response::builder()
                    .status(400)
                    .header("Access-Control-Allow-Origin", "*")
                    .body(if head_only {
                        Vec::new()
                    } else {
                        b"malformed range header".to_vec()
                    })
                    .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()));
            }
        }
    }

    if head_only {
        return tauri::http::Response::builder()
            .status(200)
            .header("Content-Type", mime)
            .header("Accept-Ranges", "bytes")
            .header("Content-Length", total.to_string())
            .header("Cache-Control", "no-store")
            .header("Access-Control-Allow-Origin", "*")
            .header(
                "Access-Control-Expose-Headers",
                "Content-Range, Accept-Ranges, Content-Length",
            )
            .body(Vec::new())
            .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()));
    }

    // No Range header: cap full-file RAM buffering at 32 MiB to prevent OOM DoS;
    // larger files must be fetched with RFC 9110 Range requests or via MediaStreamServer.
    const MAX_UNRANGED_MEDIA_BYTES: u64 = 32 * 1024 * 1024;
    if total > MAX_UNRANGED_MEDIA_BYTES {
        return tauri::http::Response::builder()
            .status(416)
            .header("Accept-Ranges", "bytes")
            .header("Content-Range", format!("bytes */{total}"))
            .header("Access-Control-Allow-Origin", "*")
            .body(b"range header required for large media".to_vec())
            .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()));
    }
    let mut all_bytes = Vec::with_capacity(usize::try_from(total).unwrap_or(0));
    if file.read_to_end(&mut all_bytes).is_err() {
        return tauri::http::Response::builder()
            .status(500)
            .header("Access-Control-Allow-Origin", "*")
            .body(b"media read failed".to_vec())
            .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()));
    }
    tauri::http::Response::builder()
        .status(200)
        .header("Content-Type", mime)
        .header("Accept-Ranges", "bytes")
        .header("Content-Length", all_bytes.len().to_string())
        .header("Cache-Control", "no-store")
        .header("Access-Control-Allow-Origin", "*")
        .header(
            "Access-Control-Expose-Headers",
            "Content-Range, Accept-Ranges, Content-Length",
        )
        .body(all_bytes)
        .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()))
}

/// Sweeps orphaned capture / recording / clipboard / thumbnail cache files on a low-priority
/// background thread a few seconds after launch, so app startup never waits on directory scans.
/// Files touched in the last 10 minutes are left alone to avoid racing with fresh captures.
fn spawn_deferred_orphan_prune(app: AppHandle) {
    let _ = std::thread::Builder::new()
        .name("pinshot-orphan-prune".to_string())
        .spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(15));
            if let Some(st) = app.try_state::<AppState>() {
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    st.prune_orphaned_history_files_older_than(std::time::Duration::from_secs(
                        10 * 60,
                    ))
                }));
            }
            // History auto-cleanup ("delete screenshots older than N days"): once shortly after
            // startup, then every few hours for long-running sessions.
            loop {
                apply_history_retention(&app);
                std::thread::sleep(std::time::Duration::from_secs(6 * 60 * 60));
            }
        });
}

/// Deletes screenshot history older than the configured retention (if enabled) and refreshes
/// any open history list.
pub fn apply_history_retention(app: &AppHandle) {
    let Some(st) = app.try_state::<AppState>() else {
        return;
    };
    let days = st
        .settings
        .lock()
        .map(|s| s.history_retention_days)
        .unwrap_or(0);
    if days == 0 {
        return;
    }
    let removed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        st.prune_history_older_than_days(days)
    }))
    .unwrap_or(0);
    if removed > 0 {
        let _ = app.emit("history-updated", true);
    }
}

/// Origins of PinShot's own webviews: Tauri v2 serves the UI from `tauri://localhost`
/// (macOS / Linux) or `http(s)://tauri.localhost` (Windows), plus the Vite dev server in debug builds.
fn is_app_webview_origin(origin: &str) -> bool {
    let origin = origin.trim_end_matches('/');
    if matches!(
        origin,
        "tauri://localhost" | "http://tauri.localhost" | "https://tauri.localhost"
    ) {
        return true;
    }
    cfg!(debug_assertions)
        && (origin.starts_with("http://localhost:") || origin.starts_with("http://127.0.0.1:"))
}

/// `Access-Control-Allow-Origin` for `pinshot://` responses (screenshots, clipboard images,
/// recordings). Browsers attach `Origin` to every cross-origin script read, so:
/// - no `Origin` header: a same-origin or no-cors load such as a plain `<img>`, whose bytes other
///   origins cannot read anyway, so the permissive `*` stays;
/// - one of PinShot's own webview origins: echoed back;
/// - any other origin (for example a remote page opened in a webview): no header, so the browser
///   refuses to hand it the user's screenshots.
fn pinshot_cors_allow_origin(request_origin: Option<&str>) -> Option<String> {
    match request_origin {
        None => Some("*".to_string()),
        Some(origin) if is_app_webview_origin(origin) => Some(origin.to_string()),
        Some(_) => None,
    }
}

fn apply_pinshot_cors(resp: &mut tauri::http::Response<Vec<u8>>, allow_origin: Option<&str>) {
    use tauri::http::header::{ACCESS_CONTROL_ALLOW_ORIGIN, VARY};
    use tauri::http::HeaderValue;
    let headers = resp.headers_mut();
    let _ = headers.remove(ACCESS_CONTROL_ALLOW_ORIGIN);
    if let Some(value) = allow_origin.and_then(|o| HeaderValue::from_str(o).ok()) {
        let _ = headers.insert(ACCESS_CONTROL_ALLOW_ORIGIN, value);
    }
    let _ = headers.insert(VARY, HeaderValue::from_static("Origin"));
}

/// Resolves `/media/<id>` and `/frame/<id>` requests off the main UI thread (inside `spawn_blocking`).
fn build_pinshot_protocol_response(
    app: &AppHandle,
    uri: &str,
    range_header: Option<&str>,
    head_only: bool,
) -> tauri::http::Response<Vec<u8>> {
    if let Some(photo_thumb_token) = extract_photo_thumb_token_from_uri(uri) {
        if let Some(st) = app.try_state::<AppState>() {
            if let Some((thumb_bytes, mime)) =
                st.resolve_photo_viewer_thumbnail_bytes(&photo_thumb_token)
            {
                return tauri::http::Response::builder()
                    .status(200)
                    .header("Content-Type", mime)
                    .header("Content-Length", thumb_bytes.len().to_string())
                    .header("Cache-Control", "max-age=3600")
                    .header("Access-Control-Allow-Origin", "*")
                    .body(if head_only { Vec::new() } else { thumb_bytes })
                    .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()));
            }
        }
        return tauri::http::Response::builder()
            .status(404)
            .header("Content-Type", "text/plain")
            .header("Access-Control-Allow-Origin", "*")
            .body(if head_only {
                Vec::new()
            } else {
                b"photo thumb not found".to_vec()
            })
            .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()));
    }

    if let Some(photo_raw_token) = extract_photo_raw_token_from_uri(uri) {
        if let Some(st) = app.try_state::<AppState>() {
            if let Some((raw_bytes, mime)) = st.resolve_photo_viewer_raw_bytes(&photo_raw_token) {
                return tauri::http::Response::builder()
                    .status(200)
                    .header("Content-Type", mime)
                    .header("Content-Length", raw_bytes.len().to_string())
                    .header("Cache-Control", "no-store")
                    .header("Access-Control-Allow-Origin", "*")
                    .body(if head_only { Vec::new() } else { raw_bytes })
                    .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()));
            }
        }
        return tauri::http::Response::builder()
            .status(404)
            .header("Content-Type", "text/plain")
            .header("Access-Control-Allow-Origin", "*")
            .body(if head_only {
                Vec::new()
            } else {
                b"photo raw not found".to_vec()
            })
            .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()));
    }

    if let Some(media_id) = extract_media_id_from_uri(uri) {
        if let Some(st) = app.try_state::<AppState>() {
            if let Some(media_path) = st.resolve_media_file_path(&media_id) {
                return serve_media_range_response(&media_path, range_header, head_only);
            }
        }
        return tauri::http::Response::builder()
            .status(404)
            .header("Content-Type", "text/plain")
            .header("Access-Control-Allow-Origin", "*")
            .body(if head_only {
                Vec::new()
            } else {
                b"media not found".to_vec()
            })
            .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()));
    }

    let fallback_frame_id = if let Some(thumb_id) = extract_thumb_id_from_uri(uri) {
        if let Some(st) = app.try_state::<AppState>() {
            if let Some((thumb_bytes, mime)) = st.resolve_thumbnail_bytes(&thumb_id) {
                return tauri::http::Response::builder()
                    .status(200)
                    .header("Content-Type", mime)
                    .header("Content-Length", thumb_bytes.len().to_string())
                    .header("Cache-Control", "max-age=86400")
                    .header("Access-Control-Allow-Origin", "*")
                    .body(if head_only { Vec::new() } else { thumb_bytes })
                    .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()));
            }
        }
        Some(thumb_id)
    } else {
        extract_frame_id_from_uri(uri)
    };

    if let Some(frame_id) = fallback_frame_id {
        if let Some(st) = app.try_state::<AppState>() {
            // Grab Arc<StoredFrame> and drop the MutexGuard immediately BEFORE fast-PNG encoding!
            let entry = st.frames.lock().ok().and_then(|fs| fs.get_entry(&frame_id));
            if let Some(stored) = entry {
                if let Some(png_slice) = stored.encoded_png() {
                    return tauri::http::Response::builder()
                        .status(200)
                        .header("Content-Type", "image/png")
                        .header("Content-Length", png_slice.len().to_string())
                        .header("Cache-Control", "no-store")
                        .header("Access-Control-Allow-Origin", "*")
                        .body(if head_only {
                            Vec::new()
                        } else {
                            png_slice.to_vec()
                        })
                        .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()));
                }
            }
            if let Some((disk_bytes, mime)) = st.resolve_history_media_bytes(&frame_id) {
                return tauri::http::Response::builder()
                    .status(200)
                    .header("Content-Type", mime)
                    .header("Content-Length", disk_bytes.len().to_string())
                    .header("Cache-Control", "no-store")
                    .header("Access-Control-Allow-Origin", "*")
                    .body(if head_only { Vec::new() } else { disk_bytes })
                    .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()));
            }
            if let Some((disk_bytes, mime)) = st.resolve_clipboard_media_bytes(&frame_id) {
                return tauri::http::Response::builder()
                    .status(200)
                    .header("Content-Type", mime)
                    .header("Content-Length", disk_bytes.len().to_string())
                    .header("Cache-Control", "no-store")
                    .header("Access-Control-Allow-Origin", "*")
                    .body(if head_only { Vec::new() } else { disk_bytes })
                    .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()));
            }
        }
    }

    tauri::http::Response::builder()
        .status(404)
        .header("Content-Type", "text/plain")
        .header("Access-Control-Allow-Origin", "*")
        .body(if head_only {
            Vec::new()
        } else {
            b"frame not found".to_vec()
        })
        .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()))
}

fn is_viewer_openable_path(path: &Path) -> bool {
    pinshot_platform::is_supported_photo_path(path)
        || pinshot_platform::is_supported_viewer_document_path(path)
        || path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| {
                matches!(
                    ext.to_ascii_lowercase().as_str(),
                    "cbz" | "cbr" | "cdr" | "exr" | "tga" | "dds" | "hdr" | "jxl" | "qoi" | "pnm"
                )
            })
}

fn has_standalone_viewer_flag(args: &[String]) -> bool {
    args.iter().any(|arg| {
        matches!(
            arg.trim().to_ascii_lowercase().as_str(),
            "--viewer" | "--photo-viewer" | "-viewer"
        )
    })
}

/// Extracts the first supported local photo or PDF/OFD file path from CLI arguments or OS "Open With" argv.
fn extract_first_photo_arg(args: &[String], cwd: Option<&str>) -> Option<String> {
    for raw in args {
        let trimmed = raw.trim().trim_matches('"');
        if trimmed.is_empty() || trimmed.starts_with('-') {
            continue;
        }
        let normalized = commands::capture::normalize_local_image_path(trimmed);
        let direct = std::path::PathBuf::from(&normalized);
        if direct.is_file() && is_viewer_openable_path(&direct) {
            return Some(direct.to_string_lossy().into_owned());
        }
        if let Some(base) = cwd.filter(|s| !s.trim().is_empty()) {
            let joined = std::path::Path::new(base).join(&normalized);
            if joined.is_file() && is_viewer_openable_path(&joined) {
                return Some(joined.to_string_lossy().into_owned());
            }
        }
    }
    None
}

/// Extracts the first supported local media (video/audio) file path from CLI arguments.
fn extract_first_media_arg(args: &[String], cwd: Option<&str>) -> Option<String> {
    for raw in args {
        let trimmed = raw.trim().trim_matches('"');
        if trimmed.is_empty() || trimmed.starts_with('-') {
            continue;
        }
        let normalized = commands::capture::normalize_local_image_path(trimmed);
        let direct = std::path::PathBuf::from(&normalized);
        if direct.is_file() && pinshot_core::is_playable_media_path(&normalized) {
            return Some(direct.to_string_lossy().into_owned());
        }
        if let Some(base) = cwd.filter(|s| !s.trim().is_empty()) {
            let joined = std::path::Path::new(base).join(&normalized);
            if joined.is_file()
                && pinshot_core::is_playable_media_path(&joined.to_string_lossy())
            {
                return Some(joined.to_string_lossy().into_owned());
            }
        }
    }
    None
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Headless fast-path for Windows Explorer cascading menu (`--quick-convert <op> <file>`)
    let raw_args: Vec<String> = std::env::args().collect();
    if let Some(pos) = raw_args.iter().position(|a| a == "--quick-convert") {
        if let (Some(op), Some(input)) = (raw_args.get(pos + 1), raw_args.get(pos + 2)) {
            let _ = pinshot_platform::photo_pro::run_cli_quick_convert_file(
                op,
                std::path::Path::new(input),
            );
            return;
        }
    }

    tauri::Builder::default()
        // Single-instance plugin MUST be registered FIRST in Tauri v2.
        .plugin(tauri_plugin_single_instance::init(|app, argv, cwd| {
            let raw_cli: Vec<String> = argv.iter().skip(1).cloned().collect();
            if let Some(pos) = raw_cli.iter().position(|a| a == "--quick-convert") {
                if let (Some(op), Some(input)) = (
                    raw_cli.get(pos + 1).cloned(),
                    raw_cli.get(pos + 2).cloned(),
                ) {
                    tauri::async_runtime::spawn_blocking(move || {
                        let _ = pinshot_platform::photo_pro::run_cli_quick_convert_file(
                            &op,
                            std::path::Path::new(&input),
                        );
                    });
                    return;
                }
            }
            let consented = app
                .try_state::<AppState>()
                .is_some_and(|st| st.is_privacy_consent_accepted());
            if !consented {
                windows::show_main_window(app);
                let _ = app.emit("single-instance-focus", true);
                return;
            }
            let cli_args: Vec<String> = argv.into_iter().skip(1).collect();
            if let Some(photo_path) = extract_first_photo_arg(&cli_args, Some(&cwd)) {
                let app_open = app.clone();
                tauri::async_runtime::spawn(async move {
                    let _ =
                        commands::photo::open_photo_file_in_editor_internal(&app_open, photo_path)
                            .await;
                });
                return;
            }
            if has_standalone_viewer_flag(&cli_args) {
                let _ = windows::open_photo_editor_window(app);
                return;
            }
            if let Some(media_path) = extract_first_media_arg(&cli_args, Some(&cwd)) {
                let app_open = app.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = commands::media_player::open_local_media_in_player_internal(
                        &app_open,
                        media_path,
                        true,
                    )
                    .await;
                });
                return;
            }
            windows::show_main_window(app);
            let _ = app.emit("single-instance-focus", true);
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        // Asynchronous zero-Base64 binary frame + HTTP 206 media streaming protocol:
        //   pinshot://localhost/frame/<id> | http://pinshot.localhost/frame/<id>
        //   pinshot://localhost/media/<id> | http://pinshot.localhost/media/<id>
        .register_asynchronous_uri_scheme_protocol("pinshot", |ctx, request, responder| {
            let allow_origin = pinshot_cors_allow_origin(
                request
                    .headers()
                    .get(tauri::http::header::ORIGIN)
                    .and_then(|v| v.to_str().ok()),
            );
            if request.method() == tauri::http::Method::OPTIONS {
                let mut resp = tauri::http::Response::builder()
                    .status(204)
                    .header("Access-Control-Allow-Origin", "*")
                    .header("Access-Control-Allow-Methods", "GET, HEAD, OPTIONS")
                    .header("Access-Control-Allow-Headers", "Range, Content-Type")
                    .header(
                        "Access-Control-Expose-Headers",
                        "Content-Range, Accept-Ranges, Content-Length",
                    )
                    .body(Vec::new())
                    .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()));
                apply_pinshot_cors(&mut resp, allow_origin.as_deref());
                responder.respond(resp);
                return;
            }

            let head_only = request.method() == tauri::http::Method::HEAD;
            let uri = request.uri().to_string();
            let range_hdr = request
                .headers()
                .get("range")
                .and_then(|v| v.to_str().ok())
                .map(ToString::to_string);
            let app = ctx.app_handle().clone();

            tauri::async_runtime::spawn_blocking(move || {
                let mut resp =
                    build_pinshot_protocol_response(&app, &uri, range_hdr.as_deref(), head_only);
                apply_pinshot_cors(&mut resp, allow_origin.as_deref());
                responder.respond(resp);
            });
        })
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| std::env::temp_dir().join("pinshot-desktop"));
            let current_exe = std::env::current_exe().ok();
            let (default_storage_root, is_exe_sibling_writable) =
                pinshot_platform::resolve_default_exe_storage_root(
                    current_exe.as_deref(),
                    &data_dir,
                );
            let state = AppState::initialize_with_storage_root(
                data_dir,
                default_storage_root,
                is_exe_sibling_writable,
            );
            install_crash_guard_hook(state.crash_log_path.clone());

            let consented = state
                .privacy_consent
                .lock()
                .map(|c| c.accepted)
                .unwrap_or(false);
            app.manage(state);

            let tray_ready = setup_system_tray(app.handle()).is_ok();
            SYSTEM_TRAY_READY.store(tray_ready, std::sync::atomic::Ordering::SeqCst);
            let border_action_app = app.handle().clone();
            pinshot_platform::set_native_recording_border_menu_handler(std::sync::Arc::new(
                move |action| {
                    dispatch_native_recording_border_action(border_action_app.clone(), action);
                },
            ));
            app.on_menu_event(|handle, event| {
                commands::pin::handle_pin_context_menu_event(handle, event.id().as_ref());
            });
            let startup_args: Vec<String> = std::env::args().skip(1).collect();
            let startup_photo_arg = extract_first_photo_arg(&startup_args, None);
            let launch_viewer_only =
                consented && (has_standalone_viewer_flag(&startup_args) || startup_photo_arg.is_some());
            windows::set_standalone_photo_viewer_mode(launch_viewer_only);
            let start_minimized = launch_viewer_only
                || (consented
                    && tray_ready
                    && std::env::args().any(|arg| arg == "--minimized"));
            windows::configure_main_window_dwm(app.handle());
            windows::configure_main_window_startup(app.handle(), start_minimized);
            // Defer FFmpeg SHA-256 verification off the synchronous setup thread so cold start
            // never hashes a ~100 MB binary before first paint.
            let ffmpeg_init_app = app.handle().clone();
            tauri::async_runtime::spawn_blocking(move || {
                if let Some(st) = ffmpeg_init_app.try_state::<AppState>() {
                    let bin = st.media_manager.verified_ffmpeg_binary();
                    st.media_stream_server.update_ffmpeg_binary(bin);
                }
            });
            // Pre-warm ONLY the latency-critical capture overlay + recorder bar asynchronously
            // after main finishes its first paint, avoiding two WebView2 processes competing for
            // CPU/disk on frame 0 (if capture is triggered earlier, `show_overlay_for_display`
            // builds the overlay immediately on demand).
            let prewarm_overlay_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(900)).await;
                let _ = windows::prewarm_overlay_window(&prewarm_overlay_handle);
            });
            let prewarm_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(2200)).await;
                let _ = windows::prewarm_recorder_bar_window(&prewarm_handle);
            });
            commands::tools::spawn_background_ocr_worker(app.handle().clone());
            let _ = std::thread::Builder::new()
                .name("pinshot-ocr-reaper".to_string())
                .spawn(|| loop {
                    std::thread::sleep(std::time::Duration::from_secs(60));
                    let _ = pinshot_platform::unload_ppocr_sessions_if_idle(10 * 60 * 1000);
                });
            commands::clipboard::spawn_clipboard_watcher(app.handle().clone());
            spawn_deferred_orphan_prune(app.handle().clone());

            if consented {
                let trial_app = app.handle().clone();
                tauri::async_runtime::spawn_blocking(move || {
                    if let Some(st) = trial_app.try_state::<AppState>() {
                        let _ = st.ensure_auto_trial_if_eligible();
                    }
                });
                let managed = app.state::<AppState>();
                let _ = apply_registered_hotkeys(app.handle(), &managed);
                if let Some(photo_path) = startup_photo_arg {
                    let app_open = app.handle().clone();
                    tauri::async_runtime::spawn(async move {
                        tokio::time::sleep(std::time::Duration::from_millis(160)).await;
                        let _ = commands::photo::open_photo_file_in_editor_internal(
                            &app_open,
                            photo_path,
                        )
                        .await;
                    });
                } else if launch_viewer_only {
                    let app_open = app.handle().clone();
                    tauri::async_runtime::spawn(async move {
                        tokio::time::sleep(std::time::Duration::from_millis(160)).await;
                        let _ = windows::open_photo_editor_window(&app_open);
                    });
                } else if let Some(media_path) = extract_first_media_arg(&startup_args, None) {
                    let app_open = app.handle().clone();
                    tauri::async_runtime::spawn(async move {
                        tokio::time::sleep(std::time::Duration::from_millis(260)).await;
                        let _ = commands::media_player::open_local_media_in_player_internal(
                            &app_open,
                            media_path,
                            true,
                        )
                        .await;
                    });
                } else if start_minimized {
                    windows::hide_main_window(app.handle());
                }
            }

            // Silent rolling 30-day lease heartbeat once after startup (strictly post-consent)
            let heartbeat_app = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(6)).await;
                let app_chk = heartbeat_app.clone();
                let should_run = tauri::async_runtime::spawn_blocking(move || {
                    let st = app_chk.state::<AppState>();
                    let consented = st
                        .privacy_consent
                        .lock()
                        .map(|c| c.accepted)
                        .unwrap_or(false);
                    consented && st.load_stored_license_token().is_some()
                })
                .await
                .unwrap_or(false);
                if should_run {
                    let _ = commands::license::heartbeat_refresh_lease(heartbeat_app).await;
                }
            });

            // Unified FWPT platform fleet telemetry (strictly post-consent, non-blocking)
            let telemetry_app = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                fwpt_telemetry::run_background_reporter(telemetry_app).await;
            });
            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                let label = window.label();
                if label == windows::WINDOW_MAIN {
                    let app = window.app_handle();
                    let should_hide = app
                        .try_state::<AppState>()
                        .map(|s| {
                            let consented = s
                                .privacy_consent
                                .lock()
                                .map(|c| c.accepted)
                                .unwrap_or(false);
                            let min_to_tray = s
                                .settings
                                .lock()
                                .map(|cfg| cfg.minimize_to_tray_on_close)
                                .unwrap_or(true);
                            let tray_ok = SYSTEM_TRAY_READY.load(std::sync::atomic::Ordering::SeqCst);
                            tray_ok && consented && min_to_tray
                        })
                        .unwrap_or(false);
                    if should_hide {
                        api.prevent_close();
                        windows::hide_main_window(app);
                    } else {
                        // Hidden prewarmed tool windows (`overlay`, `recorder-bar`) would keep the
                        // process alive as an unrecoverable headless zombie if `main` were simply
                        // closed; perform graceful shutdown and terminate the app cleanly instead.
                        api.prevent_close();
                        commands::settings::request_graceful_app_exit(app);
                    }
                } else if label == windows::WINDOW_SPLIT_DOCK {
                    // Intercept Alt+F4 / OS close on the Split-Screen Reference Dock so the Win32
                    // AppBar reservation and fitted external window are ALWAYS cleanly restored.
                    api.prevent_close();
                    let _ = pinshot_platform::release_split_dock_work_area();
                    let _ = pinshot_platform::restore_fitted_external_window();
                    let _ = window.hide();
                    let app = window.app_handle();
                    let updated = app.try_state::<AppState>().and_then(|state| {
                        let mut dock = state.split_dock.lock().ok()?;
                        dock.open = false;
                        dock.collapsed = false;
                        dock.work_area_reserved_active = false;
                        Some(dock.clone())
                    });
                    if let Some(dock_state) = updated {
                        let _ = app.emit("split-dock-updated", &dock_state);
                    }
                } else if label == windows::WINDOW_CLIPBOARD_POPUP {
                    api.prevent_close();
                    let _ = window.hide();
                } else if label == windows::WINDOW_TELEPROMPTER {
                    api.prevent_close();
                    let _ = window.hide();
                    let _ = window.app_handle().emit("teleprompter-visibility-changed", false);
                    windows::sync_recording_border_menu_state(window.app_handle(), None);
                } else if label == windows::WINDOW_CAMERA_BUBBLE {
                    api.prevent_close();
                    let _ = window.hide();
                    let app = window.app_handle();
                    if let Some(st) = app.try_state::<AppState>() {
                        if let Ok(mut cfg) = st.camera_bubble_config.lock() {
                            cfg.enabled = false;
                            let _ = app.emit("camera-bubble-updated", &*cfg);
                        }
                        if let Ok(mut s) = st.settings.lock() {
                            if s.camera_bubble.enabled {
                                s.camera_bubble.enabled = false;
                                st.persist_settings(&s);
                            }
                        }
                    }
                    windows::sync_recording_border_menu_state(app, None);
                } else if label == windows::WINDOW_PHOTO_EDITOR {
                    if let Some(state) = window.app_handle().try_state::<AppState>() {
                        let prev = state
                            .active_photo_editor
                            .lock()
                            .ok()
                            .and_then(|mut active| active.take().map(|p| p.frame_id));
                        if let Some(fid) = prev {
                            let _ = state.release_frame_if_unreferenced(&fid);
                        }
                        state.clear_photo_viewer_caches();
                    }
                } else if label == windows::WINDOW_SOP_BAR {
                    api.prevent_close();
                    let _ = window.hide();
                    if let Some(state) = window.app_handle().try_state::<AppState>() {
                        commands::sop::abort_sop_recorder_nonblocking(window.app_handle(), &state);
                    }
                } else if label == windows::WINDOW_RECORDER_BAR {
                    api.prevent_close();
                    let _ = window.hide();
                    let app_owned = window.app_handle().clone();
                    tauri::async_runtime::spawn(async move {
                        let st = app_owned.state::<AppState>();
                        let active = st.video_recorder.lock().is_ok_and(|g| g.is_some())
                            || st.recording_state.lock().is_ok_and(|r| {
                                !matches!(r.status, pinshot_core::RecordingStatus::Idle)
                            });
                        if active {
                            let _ = commands::media::cancel_screen_recording(app_owned.clone(), st)
                                .await;
                        }
                    });
                } else if label == windows::WINDOW_GIF_BAR {
                    api.prevent_close();
                    let _ = window.hide();
                    let app_owned = window.app_handle().clone();
                    tauri::async_runtime::spawn(async move {
                        let st = app_owned.state::<AppState>();
                        let active = st.gif_recorder.lock().is_ok_and(|g| g.is_some())
                            || st.gif_state.lock().is_ok_and(|g| {
                                !matches!(g.status, pinshot_core::GifRecordingStatus::Idle)
                            });
                        if active {
                            let _ =
                                commands::media::cancel_gif_recording(app_owned.clone(), st).await;
                        }
                    });
                } else if label == windows::WINDOW_SCROLL_HUD {
                    api.prevent_close();
                    let _ = window.hide();
                    let app_owned = window.app_handle().clone();
                    tauri::async_runtime::spawn(async move {
                        let st = app_owned.state::<AppState>();
                        let _ =
                            commands::media::cancel_scroll_capture(app_owned.clone(), st).await;
                    });
                }
            }
            WindowEvent::Focused(true) => {
                windows::ensure_webview_awake_on_focus(window.app_handle(), window.label());
            }
            WindowEvent::Destroyed => {
                #[cfg(target_os = "windows")]
                if let Ok(hwnd) = window.hwnd() {
                    windows::unregister_guarded_webview_hwnd(hwnd.0 as isize);
                }
                let label = window.label();
                let app = window.app_handle();
                if label.starts_with("pin-") {
                    if let Some(state) = app.try_state::<AppState>() {
                        let removed = state.pins.lock().ok().and_then(|mut pins| {
                            pins.iter()
                                .position(|p| p.window_label == label)
                                .map(|pos| pins.remove(pos))
                        });
                        if let Some(meta) = removed {
                            let _ = state.release_frame_if_unreferenced(&meta.frame_id);
                            let _ = app.emit("pins-updated", true);
                        }
                    }
                } else if label == windows::WINDOW_SPLIT_DOCK {
                    let _ = pinshot_platform::release_split_dock_work_area();
                    let _ = pinshot_platform::restore_fitted_external_window();
                    let updated = app.try_state::<AppState>().and_then(|state| {
                        let mut dock = state.split_dock.lock().ok()?;
                        dock.open = false;
                        dock.collapsed = false;
                        dock.work_area_reserved_active = false;
                        Some(dock.clone())
                    });
                    if let Some(dock_state) = updated {
                        let _ = app.emit("split-dock-updated", &dock_state);
                    }
                } else if label == windows::WINDOW_SPLIT_COMPARE {
                    if let Some(state) = app.try_state::<AppState>() {
                        let released = state.split_compare.lock().ok().map(|mut cmp| {
                            let left = cmp.left.take().map(|s| s.frame_id);
                            let right = cmp.right.take().map(|s| s.frame_id);
                            (left, right)
                        });
                        if let Some((left_fid, right_fid)) = released {
                            if let Some(fid) = left_fid {
                                let _ = state.release_frame_if_unreferenced(&fid);
                            }
                            if let Some(fid) = right_fid {
                                let _ = state.release_frame_if_unreferenced(&fid);
                            }
                        }
                    }
                } else if label == windows::WINDOW_OCR_RESULT {
                    if let Some(state) = app.try_state::<AppState>() {
                        let prev = state
                            .active_ocr
                            .lock()
                            .ok()
                            .and_then(|mut active| active.take().map(|o| o.source_frame_id));
                        if let Some(fid) = prev {
                            let _ = state.release_frame_if_unreferenced(&fid);
                        }
                    }
                } else if label == windows::WINDOW_PHOTO_EDITOR {
                    if let Some(state) = window.app_handle().try_state::<AppState>() {
                        let prev = state
                            .active_photo_editor
                            .lock()
                            .ok()
                            .and_then(|mut active| active.take().map(|p| p.frame_id));
                        if let Some(fid) = prev {
                            let _ = state.release_frame_if_unreferenced(&fid);
                        }
                        state.clear_photo_viewer_caches();
                        if windows::is_standalone_photo_viewer_mode()
                            && !windows::is_main_window_visible(app)
                        {
                            let keep_in_tray = SYSTEM_TRAY_READY
                                .load(std::sync::atomic::Ordering::SeqCst)
                                && state
                                    .settings
                                    .lock()
                                    .map(|cfg| cfg.minimize_to_tray_on_close)
                                    .unwrap_or(true);
                            let has_pins = state
                                .pins
                                .lock()
                                .map(|p| !p.is_empty())
                                .unwrap_or(false);
                            if !keep_in_tray && !has_pins {
                                commands::settings::request_graceful_app_exit(app);
                            }
                        }
                    }
                } else if label == windows::WINDOW_VIDEO_PREVIEW {
                    if let Some(state) = app.try_state::<AppState>() {
                        let prev = state
                            .active_video_export
                            .lock()
                            .ok()
                            .and_then(|mut active| active.take().map(|s| s.cover_frame_id));
                        if let Some(fid) = prev {
                            let _ = state.release_frame_if_unreferenced(&fid);
                        }
                    }
                } else if label == windows::WINDOW_SOP_BAR {
                    if let Some(state) = app.try_state::<AppState>() {
                        commands::sop::abort_sop_recorder_nonblocking(app, &state);
                    }
                } else if label == windows::WINDOW_MAIN {
                    commands::settings::request_graceful_app_exit(app);
                }
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            // Capture
            commands::capture::list_displays,
            commands::capture::start_capture,
            commands::capture::start_delayed_capture,
            commands::capture::switch_capture_display,
            commands::capture::start_window_pick_capture,
            commands::capture::open_local_image_for_annotation,
            commands::capture::load_history_frame_into_overlay,
            commands::capture::get_active_capture_session,
            commands::capture::cancel_capture,
            commands::capture::focus_overlay_window,
            commands::capture::sample_frame_color,
            commands::capture::complete_color_pick,
            commands::capture::complete_capture_action,
            commands::capture::complete_capture_region_action,
            commands::capture::complete_capture_action_binary,
            commands::capture::repeat_last_capture,
            commands::capture::get_quick_access_items,
            commands::capture::dismiss_quick_access_item,
            commands::capture::close_quick_access_overlay,
            commands::capture::quick_access_copy_item,
            commands::capture::quick_access_save_item,
            commands::capture::quick_access_pin_item,
            commands::capture::quick_access_annotate_item,
            commands::capture::quick_access_ocr_item,
            commands::capture::quick_access_upload_item,
            commands::capture::quick_access_reveal_item,
            commands::capture::quick_access_delete_item,
            commands::capture::start_quick_access_file_drag,
            commands::capture::quick_access_open_video_editor,
            commands::capture::open_standalone_annotator,
            commands::live_assist::set_live_assist_draw_mode,
            commands::live_assist::clear_live_assist_drawings,
            commands::live_assist::get_live_assist_state,
            commands::live_assist::set_live_assist_masked_windows,
            commands::upload::upload_share_page_binary,
            commands::upload::upload_official_cloud_share_binary,
            commands::upload::get_official_cloud_share_stats,
            commands::upload::delete_official_cloud_share,
            commands::media::generate_cursor_auto_zooms,
            commands::media::auto_cut_video_silences,
            commands::media::detect_scroll_subviewport,
            commands::photo_pro::get_photo_file_association_status,
            commands::photo_pro::register_photo_file_associations,
            commands::photo_pro::unregister_photo_file_associations,
            commands::photo_pro::open_os_default_apps_settings,
            commands::photo_pro::photo_inspect_pro_metadata,
            commands::photo_pro::photo_extract_tiff_page,
            commands::photo_pro::photo_lossless_rotate_jpeg,
            commands::photo_pro::photo_strip_exif_privacy,
            commands::photo_pro::photo_strip_exif_privacy_batch,
            commands::photo_pro::photo_update_exif_datetime,
            commands::photo_pro::photo_render_pdf_page,
            commands::photo_pro::photo_parse_cad_scene,
            commands::photo_pro::photo_develop_raw_preview,
            commands::photo_pro::photo_compose_print_sheet,
            commands::photo_pro::photo_scan_gallery_folder,
            commands::photo_pro::photo_set_item_rating_tag,
            commands::photo_ai::get_vision_ai_packs,
            commands::photo_ai::download_vision_ai_pack,
            commands::photo_ai::import_vision_ai_pack_file,
            commands::photo_ai::uninstall_vision_ai_pack,
            commands::photo_ai::photo_ai_super_res,
            commands::photo_ai::photo_ai_smart_cutout,
            commands::photo_ai::photo_ai_smart_inpaint,
            commands::photo_ai::photo_ai_restore_old_photo,
            commands::doc_studio::doc_auto_detect_quad,
            commands::doc_studio::doc_scan_enhance_file,
            commands::doc_studio::doc_compose_id_card_a4,
            commands::doc_studio::doc_export_pptx,
            commands::doc_studio::doc_export_docx,
            commands::doc_studio::doc_export_encrypted_pdf,
            commands::doc_studio::doc_save_frame_to_file,
            commands::doc_studio::doc_copy_frame_to_clipboard,
            commands::doc_studio::doc_ocr_table_extract,
            commands::doc_studio::doc_export_xlsx,
            commands::doc_studio::doc_export_pptx_rich,
            commands::doc_studio::doc_export_docx_rich,
            commands::doc_studio::doc_pdf_inspect,
            commands::doc_studio::doc_pdf_split,
            commands::doc_studio::doc_pdf_merge,
            commands::doc_studio::doc_pdf_compress_watermark,
            commands::doc_studio::doc_pdf_encrypt,
            commands::doc_studio::doc_pdf_unlock,
            commands::doc_studio::doc_pdf_convert,
            commands::doc_studio::doc_cloud_list_dir,
            commands::doc_studio::doc_cloud_download_file,
            commands::doc_studio::doc_cloud_upload_file,
            commands::doc_studio::doc_recognize_formulas,
            commands::doc_studio::doc_book_scan_process,
            commands::doc_studio::doc_office_to_pdf,
            commands::doc_studio::doc_pdf_render_pages_preview,
            commands::doc_studio::doc_load_image_preview_frame,
            commands::doc_studio::doc_pdf_apply_visual_edits,
            commands::doc_studio::doc_cloud_oauth_authorize,
            commands::doc_studio::doc_cloud_sync_vault,
            commands::doc_studio::doc_batch_invoices_to_xlsx,
            commands::doc_studio::doc_compare_contracts,
            commands::doc_studio::doc_auto_count_objects,
            commands::doc_studio::doc_save_counted_proof_image,
            commands::doc_studio::doc_business_card_to_vcf,
            commands::capture::get_color_swatches,
            commands::capture::delete_color_swatch,
            commands::capture::clear_color_swatches,
            // Pins & Groups
            commands::pin::list_pins,
            commands::pin::get_pin_meta,
            commands::pin::pin_from_clipboard,
            commands::pin::pin_frame,
            commands::pin::update_pin_transform,
            commands::pin::nudge_pin_position,
            commands::pin::show_pin_context_menu,
            commands::pin::set_pin_click_through,
            commands::pin::clear_all_pin_click_through,
            commands::pin::toggle_all_pins_visibility,
            commands::pin::close_pin_window,
            commands::pin::close_all_pins,
            commands::pin::re_annotate_pin,
            commands::pin::save_pin_image,
            commands::pin::copy_pin_image,
            commands::pin::ocr_pin_image,
            commands::pin::scan_qr_on_pin,
            commands::pin::list_pin_groups,
            commands::pin::create_pin_group,
            commands::pin::assign_pin_to_group,
            commands::pin::toggle_pin_group_visibility,
            // Clipboard Manager, Paste Stack, Teleprompter & Staging Shelf
            commands::clipboard::list_clipboard_entries,
            commands::clipboard::get_clipboard_status,
            commands::clipboard::set_clipboard_paused,
            commands::clipboard::set_clipboard_queue_mode,
            commands::clipboard::get_clipboard_queue,
            commands::clipboard::enqueue_clipboard_entries,
            commands::clipboard::remove_clipboard_queue_item,
            commands::clipboard::clear_clipboard_queue,
            commands::clipboard::pop_paste_stack_next,
            commands::clipboard::copy_clipboard_entry,
            commands::clipboard::transform_and_copy_clipboard_entry,
            commands::clipboard::merge_copy_clipboard_entries,
            commands::clipboard::pin_clipboard_entry,
            commands::clipboard::re_annotate_clipboard_entry,
            commands::clipboard::toggle_clipboard_entry_pinned,
            commands::clipboard::update_clipboard_entry_note,
            commands::clipboard::add_manual_clipboard_snippet,
            commands::clipboard::delete_clipboard_entry,
            commands::clipboard::clear_clipboard_entries,
            commands::clipboard::open_clipboard_popup,
            commands::clipboard::close_clipboard_popup,
            commands::clipboard::open_teleprompter_with_text,
            commands::clipboard::get_teleprompter_text,
            commands::clipboard::set_teleprompter_text,
            commands::clipboard::close_teleprompter_window,
            commands::clipboard::list_staging_shelf,
            commands::clipboard::add_to_staging_shelf,
            commands::clipboard::remove_from_staging_shelf,
            commands::clipboard::clear_staging_shelf,
            commands::clipboard::get_privacy_vault_status,
            commands::clipboard::set_privacy_vault_custom_terms,
            commands::clipboard::clear_privacy_vault,
            commands::clipboard::anonymize_text_with_vault,
            commands::clipboard::restore_text_with_vault,
            // Photo Viewer & Studio (Universal Viewer, EXIF, Animated GIF, File Ops, Batch & Edit)
            commands::photo::open_photo_in_editor,
            commands::photo::open_photo_folder_in_viewer,
            commands::photo::open_photo_viewer_empty,
            commands::photo::is_photo_viewer_standalone,
            commands::photo::open_main_dashboard_from_viewer,
            commands::photo::create_photo_viewer_shortcut,
            commands::photo::open_frame_in_photo_editor,
            commands::photo::open_history_item_in_photo_editor,
            commands::photo::get_active_photo_editor_session,
            commands::photo::close_photo_editor,
            commands::photo::photo_set_wallpaper,
            commands::photo::photo_rename_file,
            commands::photo::photo_trash_file,
            commands::photo::photo_reveal_in_folder,
            commands::photo::photo_extract_animation_frame,
            commands::photo::photo_export_animation_frames,
            commands::photo::photo_extract_ico_entry,
            commands::photo::photo_extract_pdf_images,
            commands::photo::photo_find_duplicates_in_folder,
            commands::photo::photo_batch_process,
            commands::photo::photo_prefetch_sibling,
            commands::photo::save_edited_photo_binary,
            commands::photo::copy_edited_photo_binary,
            commands::photo::pin_edited_photo_binary,
            commands::photo::upload_edited_photo_binary,
            // Media (Scroll, GIF, Native Hardware Recording, Video Studio, Optional FFmpeg Plugin)
            commands::media::start_scroll_capture,
            commands::media::get_scroll_progress,
            commands::media::toggle_scroll_auto,
            commands::media::finish_scroll_capture,
            commands::media::cancel_scroll_capture,
            commands::media::start_gif_recording,
            commands::media::set_gif_recording_paused,
            commands::media::get_gif_recording_state,
            commands::media::stop_gif_recording,
            commands::media::cancel_gif_recording,
            commands::media::start_screen_recording,
            commands::media::list_recordable_windows,
            commands::media::restart_screen_recording,
            commands::media::add_recording_marker,
            commands::media::get_camera_bubble_config,
            commands::media::open_camera_bubble,
            commands::media::close_camera_bubble,
            commands::media::update_camera_bubble,
            commands::media::hide_recorder_bar,
            commands::media::show_recorder_bar,
            commands::media::list_audio_input_devices,
            commands::media::set_recording_mic_muted,
            commands::media::pause_or_resume_recording,
            commands::media::get_recording_state,
            commands::media::stop_screen_recording,
            commands::media::cancel_screen_recording,
            commands::media::get_active_video_export,
            commands::media::open_video_export_studio,
            commands::media::close_video_export_studio,
            commands::media::load_video_studio_project,
            commands::media::save_video_studio_project,
            commands::media::generate_studio_auto_zooms,
            commands::media::export_studio_video,
            commands::media::import_srt_captions,
            commands::media::export_srt_captions,
            commands::media::export_active_video_raw,
            commands::media::extract_active_video_cover,
            commands::media::extract_video_cover_at,
            commands::media::extract_video_sop_frames,
            commands::media::transcode_active_video,
            commands::media::convert_active_video_to_gif,
            commands::media::convert_video_segment_to_gif,
            commands::media::trim_speed_video_with_ffmpeg,
            commands::media::get_ffmpeg_plugin_status,
            commands::media::get_ffmpeg_download_guide,
            commands::media::download_official_ffmpeg,
            commands::media::cancel_ffmpeg_download,
            commands::media::detect_system_ffmpeg,
            commands::media::enable_system_ffmpeg,
            commands::media::install_ffmpeg_plugin,
            commands::media::uninstall_ffmpeg_plugin,
            // Universal Media Player, Offline Whisper AI Bilingual Subtitles & Cloud/NAS Poster Wall
            commands::media_player::open_media_file_in_player,
            commands::media_player::open_poster_item_in_player,
            commands::media_player::get_active_media_player_session,
            commands::media_player::open_media_player_popout,
            commands::media_player::close_media_player_window,
            commands::media_player::load_subtitle_file,
            commands::media_player::extract_embedded_media_subtitle,
            commands::media_player::register_external_font_file,
            commands::media_player::get_media_custom_background,
            commands::media_player::set_media_custom_background,
            commands::media_player::clear_media_custom_background,
            commands::media_player::save_media_playback_progress,
            commands::media_player::get_whisper_engine_status,
            commands::media_player::ensure_whisper_engine_ready,
            commands::media_player::enable_whisper_binary,
            commands::media_player::set_active_whisper_model,
            commands::media_player::delete_whisper_model,
            commands::media_player::download_whisper_model,
            commands::media_player::start_whisper_realtime_transcribe,
            commands::media_player::cancel_whisper_transcribe,
            commands::media_player::translate_subtitle_cues,
            commands::media_player::lookup_study_word,
            commands::media_player::list_vocab_cards,
            commands::media_player::save_vocab_card,
            commands::media_player::delete_vocab_card,
            commands::media_player::toggle_vocab_mastered,
            commands::media_player::export_vocab_cards,
            commands::media_player::export_bilingual_subtitle_file,
            commands::media_player::get_media_source_presets,
            commands::media_player::list_media_sources,
            commands::media_player::save_media_source,
            commands::media_player::delete_media_source,
            commands::media_player::test_media_source_connection,
            commands::media_player::browse_media_source_dir,
            commands::media_player::list_poster_wall_items,
            commands::media_player::scrape_media_source_library,
            commands::media_player::scan_local_media_folder,
            commands::media_player::broadcast_media_queue_updated,
            commands::media_player::check_media_pro_feature,
            // Tools (Dual-Engine Offline OCR, Smart Redact, Offline QR, Beautify, History & Multi-Stitch)
            commands::tools::run_ocr_on_frame,
            commands::tools::run_ocr_on_png,
            commands::tools::run_ocr_on_binary,
            commands::tools::rerun_ocr_on_active_frame,
            commands::tools::get_ocr_engine_status,
            commands::tools::download_ppocr_engine,
            commands::tools::install_ppocr_engine_from_zip,
            commands::tools::uninstall_ppocr_engine,
            commands::tools::get_active_ocr_result,
            commands::tools::close_ocr_result_window,
            commands::tools::run_smart_auto_redact,
            commands::tools::run_smart_auto_redact_region,
            commands::tools::run_smart_auto_redact_binary,
            commands::tools::scan_qr_on_frame,
            commands::tools::scan_qr_on_png,
            commands::tools::scan_qr_on_region,
            commands::tools::scan_qr_on_binary,
            commands::tools::get_active_qr_result,
            commands::tools::copy_text_to_clipboard,
            commands::tools::save_text_file,
            commands::tools::beautify_png_preview,
            commands::tools::beautify_binary_preview,
            commands::tools::list_history,
            commands::tools::delete_history_item,
            commands::tools::delete_history_items_batch,
            commands::tools::clear_all_history,
            commands::tools::toggle_history_item_starred,
            commands::tools::rename_history_item,
            commands::tools::reveal_history_item_in_folder,
            commands::tools::export_history_items_to_folder,
            commands::tools::re_edit_history_item,
            commands::tools::pin_history_item,
            commands::tools::copy_history_item,
            commands::tools::stitch_history_items,
            commands::tools::export_history_to_pdf,
            commands::tools::search_history,
            commands::tools::index_history_ocr_batch,
            commands::tools::export_operation_guide,
            // BYO In-Place Screen Translation & Rendered PNG Helpers
            commands::translate::save_translation_config,
            commands::translate::test_translation_config,
            commands::translate::translate_ocr_blocks,
            commands::translate::store_rendered_png_frame,
            commands::translate::copy_rendered_png,
            commands::translate::save_rendered_png,
            // Click-Driven Auto SOP Recorder
            commands::sop::start_sop_recording,
            commands::sop::get_sop_recording_state,
            commands::sop::pause_or_resume_sop_recording,
            commands::sop::capture_sop_manual_step,
            commands::sop::undo_last_sop_step,
            commands::sop::set_sop_capture_active_window,
            commands::sop::finish_sop_recording,
            commands::sop::cancel_sop_recording,
            // Single-Monitor Split-Screen Reference Dock & Dual-Image Split/Curtain Compare
            commands::split::get_split_dock_state,
            commands::split::open_or_toggle_split_dock,
            commands::split::close_split_dock,
            commands::split::set_split_dock_collapsed,
            commands::split::update_split_dock_layout,
            commands::split::fit_active_window_beside_dock,
            commands::split::add_item_to_split_dock,
            commands::split::pop_dock_item_to_pin,
            commands::split::remove_split_dock_item,
            commands::split::reorder_split_dock_item,
            commands::split::clear_split_dock_items,
            commands::split::copy_split_dock_item,
            commands::split::save_split_dock_item,
            commands::split::get_split_compare_session,
            commands::split::open_split_compare,
            commands::split::set_split_compare_slot,
            commands::split::swap_split_compare_slots,
            // Local / Cloud-Sync / NAS Storage Locations
            commands::storage::get_storage_overview,
            commands::storage::update_storage_locations,
            commands::storage::open_storage_directory,
            // Cloud Drive, NAS & Image Upload (BYO WebDAV / S3-Compatible / Custom HTTP)
            commands::upload::save_image_upload_config,
            commands::upload::test_image_upload_config,
            commands::upload::upload_history_item,
            commands::upload::upload_capture_region,
            commands::upload::upload_capture_binary,
            commands::upload::sync_storage_to_cloud_nas,
            commands::upload::pull_clipboard_from_cloud_nas,
            // License, Trial, FWPT Account, Lease Heartbeat, Paywall & Local Funnel
            commands::license::get_entitlement_status,
            commands::license::get_feature_tier_matrix,
            commands::license::start_free_trial,
            commands::license::activate_license_key,
            commands::license::deactivate_license_key,
            commands::license::activate_license_online,
            commands::license::deactivate_device_license,
            commands::license::login_fwpt_account,
            commands::license::login_fwpt_account_direct,
            commands::license::register_fwpt_account_direct,
            commands::license::cancel_fwpt_account_login,
            commands::license::logout_fwpt_account,
            commands::license::get_fwpt_account_profile,
            commands::license::sync_fwpt_account_license,
            commands::license::claim_license_code_to_account,
            commands::license::unbind_account_device,
            commands::license::heartbeat_refresh_lease,
            commands::license::create_in_app_order,
            commands::license::poll_in_app_order_status,
            commands::license::get_device_request_code,
            commands::license::open_paywall,
            commands::license::close_paywall,
            commands::license::get_paywall_trigger,
            commands::license::get_local_funnel_metrics,
            commands::license::submit_fwpt_feedback,
            commands::license::list_fwpt_feedbacks,
            commands::license::mark_fwpt_feedback_read,
            commands::license::delete_fwpt_account_direct,
            // Settings, Hotkeys, Autostart, Privacy, Permissions & Diagnostics
            commands::settings::get_initial_locale,
            commands::settings::sync_app_locale,
            commands::settings::get_app_settings,
            commands::settings::save_app_settings,
            commands::settings::get_desktop_icons_hidden,
            commands::settings::set_desktop_icons_hidden,
            commands::settings::update_hotkey_binding,
            commands::settings::rebind_hotkeys,
            commands::settings::suspend_global_hotkeys,
            commands::settings::reset_default_hotkeys,
            commands::settings::get_hotkey_statuses,
            commands::settings::show_corner_toast,
            commands::settings::set_autostart_enabled,
            commands::settings::get_privacy_consent,
            commands::settings::accept_privacy_consent,
            commands::settings::withdraw_privacy_consent,
            commands::settings::complete_onboarding,
            commands::settings::dismiss_rating_prompt,
            commands::settings::get_platform_permissions,
            commands::settings::request_screen_capture_permission,
            commands::settings::build_support_diagnostics,
            commands::settings::copy_support_diagnostics,
            commands::settings::show_main_window,
            commands::settings::notify_window_ready,
            commands::settings::exit_application,
            commands::settings::check_for_updates,
            commands::settings::install_app_update,
            // v1.16.0 Ultimate Commercial Parity Suite (46 commands)
            // 1. Photo Viewer Deep Parity (Archive Viewer, GIF/Grid/Collage, PSD Layers, Pro Formats)
            commands::photo_pro::photo_inspect_archive,
            commands::photo_pro::photo_decode_archive_entry,
            commands::photo_pro::photo_compose_animated_gif,
            commands::photo_pro::photo_slice_social_grid,
            commands::photo_pro::photo_compose_magazine_collage,
            commands::photo_pro::photo_read_audio_data_url,
            commands::photo_pro::photo_render_psd_layers,
            commands::photo_pro::photo_export_psd_layer_png,
            commands::photo_pro::photo_decode_pro_format_preview,
            // 2. Capture, Annotation & Recording Deep Parity (Editable Layer Projects, All-in-One Timer/Repeat, Auto-Scroll, Alpha Window Shadow, File Drag, Camera PiP Track)
            commands::capture::save_annotation_project_sidecar,
            commands::capture::load_annotation_project_sidecar,
            commands::capture::has_annotation_project_sidecar,
            commands::capture::list_annotation_project_keys,
            commands::capture::open_annotation_project_in_annotator,
            commands::capture::take_pending_annotator_project,
            commands::capture::set_active_capture_mode,
            commands::capture::start_timed_capture,
            commands::capture::get_previous_capture_region,
            commands::capture::capture_previous_region,
            commands::capture::start_auto_scroll_driver,
            commands::capture::stop_auto_scroll_driver,
            commands::capture::set_scroll_capture_direction,
            commands::capture::capture_isolated_window,
            commands::capture::drag_out_existing_file,
            commands::capture::drag_out_capture_file,
            commands::media::save_camera_pip_sidecar,
            commands::media::load_camera_pip_sidecar,
            commands::media::update_camera_pip_track,
            // 3. Scanner / Baimiao / Quark Deep Parity & Official OneID Personal Cloud Vault
            commands::doc_studio::doc_vault_get_quota,
            commands::doc_studio::doc_vault_list,
            commands::doc_studio::doc_vault_mkdir,
            commands::doc_studio::doc_vault_upload_file,
            commands::doc_studio::doc_vault_download_file,
            commands::doc_studio::doc_vault_trash_action,
            commands::doc_studio::doc_vault_sync_local_folder,
            commands::doc_studio::doc_extract_exam_questions,
            commands::doc_studio::doc_list_mistake_bank,
            commands::doc_studio::doc_save_mistake_item,
            commands::doc_studio::doc_delete_mistake_item,
            commands::doc_studio::doc_compose_mistake_exam_pdf,
            commands::doc_studio::doc_merge_anti_glare_shots,
            commands::doc_studio::doc_translate_pdf_document,
            commands::doc_studio::doc_pdf_stamp_straddle_seal,
            commands::doc_studio::doc_pdf_inspect_forms,
            commands::doc_studio::doc_pdf_fill_forms,
            commands::doc_studio::doc_evaluate_page_turn_shutter,
            // v1.17.0 Full 24-Item Deep Parity Suite (45 commands)
            // 1. Photo Viewer Deep Formats & Animation (Items 1-5)
            commands::photo_pro::photo_parse_cad_scene_v17,
            commands::photo_pro::photo_probe_archive_encryption,
            commands::photo_pro::photo_inspect_archive_with_password,
            commands::photo_pro::photo_decode_archive_entry_with_password,
            commands::photo_pro::photo_render_psd_layers_v17,
            commands::photo_pro::photo_inspect_camera_raw_v17,
            commands::photo_pro::photo_decode_animation_timeline,
            commands::photo_pro::photo_extract_animation_frames_v17,
            commands::photo_pro::photo_compose_animated_apng_webp,
            // 2. Capture, Pin & Studio Deep Interactions (Items 6-10)
            commands::studio_export::record_live_keystroke_event,
            commands::studio_export::set_recording_keystroke_hud_config,
            commands::studio_export::get_recording_keystroke_events,
            commands::studio_export::save_studio_keystroke_track,
            commands::studio_export::load_studio_keystroke_track,
            commands::studio_export::export_studio_dual_stream_video,
            commands::pin::pin_animated_media_file,
            commands::pin::get_pin_dynamic_media,
            commands::pin::decode_pin_animated_frame,
            commands::pin::get_pin_edge_dock_state,
            commands::pin::check_and_dock_pin_to_edge,
            commands::pin::set_pin_edge_peek_expanded,
            commands::pin::undock_pin_from_edge,
            commands::capture::capture_virtual_desktop_all_monitors,
            commands::capture::inject_scroll_wheel_2axis,
            commands::capture::capture_scroll_seam_snapshot,
            commands::capture::get_scroll_seam_frames,
            commands::capture::preview_scroll_seam_adjustment,
            commands::capture::commit_scroll_seam_stitch,
            // 3. Document Scanning, Lossless AcroForm, PKCS#7 & Projector PPTX (Items 11-15)
            commands::doc_v17::doc_pdf_fill_forms_lossless,
            commands::doc_v17::doc_pdf_generate_signing_cert,
            commands::doc_v17::doc_pdf_sign_digital,
            commands::doc_v17::doc_pdf_verify_signatures,
            commands::doc_v17::doc_extract_tables_pro_v17,
            commands::doc_v17::doc_recognize_handwritten_v17,
            commands::doc_v17::doc_export_pdf_clean_office_v17,
            commands::doc_v17::doc_purify_board_to_pptx,
            commands::doc_v17::doc_auto_reorder_book_pages,
            // 4. Official OneID Cloud Vault v1.17 Client Session Helper (Items 16-18)
            commands::doc_studio::doc_vault_get_client_session,
            // 5. Media Vocal Isolation, Karaoke, Tags, PGS & HDR (Items 20-22)
            commands::media::isolate_audio_vocals_wav,
            commands::media::start_whisper_vocal_isolated_transcribe,
            commands::media::read_audio_metadata_and_lyrics,
            commands::media::write_audio_metadata_and_lyrics,
            commands::media::auto_match_companion_lyrics,
            commands::media::parse_bitmap_subtitles_file,
            commands::media::ocr_bitmap_subtitles_to_srt,
            // v1.18.0 Full 22-Item Deep Parity Suite (13 new async commands)
            commands::capture::list_frozen_capture_displays,
            commands::capture::switch_frozen_capture_display,
            commands::capture::recognize_base64_frame_offline,
            commands::capture::resolve_quick_access_media_id,
            commands::live_assist::set_live_assist_tool,
            commands::live_assist::capture_live_assist_backdrop_frame,
            commands::photo_pro::export_photo_multi_size_ico,
            commands::photo_pro::photo_slice_long_image_smart_pages,
            commands::photo_pro::export_photo_cad_vector,
            commands::doc_studio::convert_pdf_to_rich_doc_v18,
            commands::doc_studio::doc_book_dewarp_v18,
            commands::doc_studio::doc_export_merged_tables_xlsx_v18,
            commands::doc_v17::doc_pdf_generate_signing_cert_v18,
        ])
        .build(tauri::generate_context!())
        .expect("error while building 瞬贴 PinShot Desktop")
        .run(|app, event| match event {
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Opened { urls } => {
                let consented = app
                    .try_state::<AppState>()
                    .is_some_and(|st| st.is_privacy_consent_accepted());
                if !consented {
                    windows::show_main_window(app);
                    return;
                }
                for url in urls {
                    if let Ok(path) = url.to_file_path() {
                        if path.is_file() && is_viewer_openable_path(&path) {
                            let app_open = app.clone();
                            let path_str = path.to_string_lossy().into_owned();
                            tauri::async_runtime::spawn(async move {
                                let _ = commands::photo::open_photo_file_in_editor_internal(
                                    &app_open,
                                    path_str,
                                )
                                .await;
                            });
                            break;
                        }
                        if path.is_file()
                            && pinshot_core::is_playable_media_path(&path.to_string_lossy())
                        {
                            let app_open = app.clone();
                            let path_str = path.to_string_lossy().into_owned();
                            tauri::async_runtime::spawn(async move {
                                let _ = commands::media_player::open_local_media_in_player_internal(
                                    &app_open,
                                    path_str,
                                    true,
                                )
                                .await;
                            });
                            break;
                        }
                    }
                }
            }
            tauri::RunEvent::Exit => {
                commands::settings::prepare_for_process_exit(app);
            }
            _ => {}
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinshot_protocol_cors_only_trusts_app_webviews() {
        assert_eq!(pinshot_cors_allow_origin(None), Some("*".to_string()));
        for origin in [
            "tauri://localhost",
            "http://tauri.localhost",
            "https://tauri.localhost",
            "http://tauri.localhost/",
        ] {
            assert_eq!(
                pinshot_cors_allow_origin(Some(origin)),
                Some(origin.to_string()),
                "{origin}"
            );
        }
        for origin in [
            "https://fwpt.cn",
            "https://evil.example",
            "null",
            "http://tauri.localhost.evil.example",
        ] {
            assert_eq!(pinshot_cors_allow_origin(Some(origin)), None, "{origin}");
        }

        let mut resp = tauri::http::Response::builder()
            .header("Access-Control-Allow-Origin", "*")
            .body(Vec::new())
            .expect("response");
        apply_pinshot_cors(&mut resp, None);
        assert!(resp.headers().get("access-control-allow-origin").is_none());
        assert_eq!(
            resp.headers().get("vary").map(|v| v.as_bytes()),
            Some(&b"Origin"[..])
        );
        apply_pinshot_cors(&mut resp, Some("tauri://localhost"));
        assert_eq!(
            resp.headers()
                .get("access-control-allow-origin")
                .map(|v| v.as_bytes()),
            Some(&b"tauri://localhost"[..])
        );
    }

    #[test]
    fn extract_frame_id_supports_both_macos_scheme_and_windows_localhost() {
        assert_eq!(
            extract_frame_id_from_uri("pinshot://localhost/frame/cap_12345?t=1"),
            Some("cap_12345".to_string())
        );
        assert_eq!(
            extract_frame_id_from_uri("pinshot://frame/cap_12345"),
            Some("cap_12345".to_string())
        );
        assert_eq!(
            extract_frame_id_from_uri("http://pinshot.localhost/frame/pin_abc99?t=170000"),
            Some("pin_abc99".to_string())
        );
        assert_eq!(extract_frame_id_from_uri("pinshot://other/foo"), None);

        assert_eq!(
            extract_thumb_id_from_uri("pinshot://localhost/thumb/hist_12345?t=1"),
            Some("hist_12345".to_string())
        );
        assert_eq!(
            extract_thumb_id_from_uri("http://pinshot.localhost/thumb/cb_abc99"),
            Some("cb_abc99".to_string())
        );
        assert_eq!(
            extract_thumb_id_from_uri("pinshot://localhost/frame/cap_1"),
            None
        );
    }

    #[test]
    fn extract_media_id_and_http_206_range_streaming_work_end_to_end() {
        assert_eq!(
            extract_media_id_from_uri("pinshot://localhost/media/media_xyz?t=1"),
            Some("media_xyz".to_string())
        );
        assert_eq!(
            extract_media_id_from_uri("http://pinshot.localhost/media/rec_42"),
            Some("rec_42".to_string())
        );
        assert_eq!(
            extract_media_id_from_uri("pinshot://localhost/frame/cap_1"),
            None
        );

        let tmp = std::env::temp_dir().join(format!(
            "pinshot_http206_{}.mp4",
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::write(&tmp, b"0123456789ABCDEF").expect("write mock mp4");

        // Full 200 response (strictly RFC-compliant: 200 OK, no unsolicited Content-Range)
        let full = serve_media_range_response(&tmp, None, false);
        assert_eq!(full.status(), 200);
        assert_eq!(full.body().as_slice(), b"0123456789ABCDEF");
        assert_eq!(
            full.headers()
                .get("accept-ranges")
                .and_then(|v| v.to_str().ok()),
            Some("bytes")
        );
        assert_eq!(
            full.headers()
                .get("content-length")
                .and_then(|v| v.to_str().ok()),
            Some("16")
        );
        assert!(full.headers().get("content-range").is_none());

        // HEAD 200 response (empty body, exact Content-Length)
        let head = serve_media_range_response(&tmp, None, true);
        assert_eq!(head.status(), 200);
        assert!(head.body().is_empty());
        assert_eq!(
            head.headers()
                .get("content-length")
                .and_then(|v| v.to_str().ok()),
            Some("16")
        );

        // Partial 206 response (WKWebView/WebView2 probe bytes=0-3)
        let part = serve_media_range_response(&tmp, Some("bytes=0-3"), false);
        assert_eq!(part.status(), 206);
        assert_eq!(part.body().as_slice(), b"0123");
        assert_eq!(
            part.headers()
                .get("content-range")
                .and_then(|v| v.to_str().ok()),
            Some("bytes 0-3/16")
        );

        // Unsatisfiable 416 response
        let bad = serve_media_range_response(&tmp, Some("bytes=999-1000"), false);
        assert_eq!(bad.status(), 416);
        assert_eq!(
            bad.headers()
                .get("content-range")
                .and_then(|v| v.to_str().ok()),
            Some("bytes */16")
        );

        let _ = std::fs::remove_file(&tmp);
    }
}
