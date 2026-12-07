pub mod commands;
pub mod state;
pub mod windows;

use pinshot_core::{CaptureMode, HotkeyAction, HotkeyBinding, TrayLeftClickAction};
use state::{install_crash_guard_hook, AppState};
use tauri::{
    menu::{MenuBuilder, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, WindowEvent,
};
use tauri_plugin_autostart::MacosLauncher;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

/// Applies all enabled global hotkeys and records any OS/app conflict message back into settings.
pub fn apply_registered_hotkeys(app: &AppHandle, state: &AppState) -> Vec<HotkeyBinding> {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();

    let mut bindings = state
        .settings
        .lock()
        .map(|s| s.hotkeys.clone())
        .unwrap_or_default();

    for binding in &mut bindings {
        binding.conflict_message.clear();
        if !binding.enabled || binding.shortcut.trim().is_empty() {
            continue;
        }
        match binding.shortcut.parse::<Shortcut>() {
            Ok(sc) => {
                let action = binding.action;
                let res = gs.on_shortcut(sc, move |handle, _shortcut, event| {
                    if event.state == ShortcutState::Pressed {
                        dispatch_hotkey_action(handle, action);
                    }
                });
                if let Err(err) = res {
                    binding.conflict_message = format!("快捷键已被占用或系统保留 ({err})");
                }
            }
            Err(err) => {
                binding.conflict_message = format!("快捷键格式无效 ({err})");
            }
        }
    }

    if let Ok(mut guard) = state.settings.lock() {
        guard.hotkeys = bindings.clone();
        state.persist_settings(&guard);
    }
    bindings
}

fn dispatch_hotkey_action(app: &AppHandle, action: HotkeyAction) {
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

    match action {
        HotkeyAction::Capture => {
            let _ = commands::capture::start_capture(app.clone(), state, Some(CaptureMode::Standard), None);
        }
        HotkeyAction::PinClipboard => {
            let _ = commands::pin::pin_from_clipboard(app.clone(), state);
        }
        HotkeyAction::ScrollCapture => {
            let _ = commands::capture::start_capture(app.clone(), state, Some(CaptureMode::Scroll), None);
        }
        HotkeyAction::OcrCapture => {
            let _ = commands::capture::start_capture(app.clone(), state, Some(CaptureMode::Ocr), None);
        }
        HotkeyAction::RecordScreen => {
            let _ = commands::media::start_screen_recording(app.clone(), state, None);
        }
        HotkeyAction::GifCapture => {
            let _ = commands::capture::start_capture(app.clone(), state, Some(CaptureMode::GifRegion), None);
        }
        HotkeyAction::ToggleClickThrough => {
            let _ = commands::pin::clear_all_pin_click_through(app.clone(), state);
        }
        HotkeyAction::ColorPicker => {
            let _ = commands::capture::start_capture(app.clone(), state, Some(CaptureMode::Eyedropper), None);
        }
        HotkeyAction::QrScan => {
            let _ = commands::capture::start_capture(app.clone(), state, Some(CaptureMode::QrScan), None);
        }
    }
}

fn setup_system_tray(app: &AppHandle) -> Result<(), String> {
    let item_capture = MenuItem::with_id(app, "tray_capture", "区域截图 (F1)", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let item_pin = MenuItem::with_id(app, "tray_pin", "剪贴板置顶贴图 (F3)", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let item_scroll = MenuItem::with_id(app, "tray_scroll", "滚动长截图", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let item_ocr = MenuItem::with_id(app, "tray_ocr", "离线 OCR 识字", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let item_record = MenuItem::with_id(app, "tray_record", "高清录屏", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let item_gif = MenuItem::with_id(app, "tray_gif", "区域 GIF 动图", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let item_color = MenuItem::with_id(app, "tray_color", "屏幕取色器", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let item_qr = MenuItem::with_id(app, "tray_qr", "离线屏幕扫码", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let item_rescue =
        MenuItem::with_id(app, "tray_clear_ct", "解除全部鼠标穿透", true, None::<&str>)
            .map_err(|e| e.to_string())?;
    let item_show = MenuItem::with_id(app, "tray_show", "打开主界面", true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let item_quit = MenuItem::with_id(app, "tray_quit", "退出 瞬贴 PinShot", true, None::<&str>)
        .map_err(|e| e.to_string())?;

    let menu = MenuBuilder::new(app)
        .item(&item_capture)
        .item(&item_pin)
        .item(&item_scroll)
        .item(&item_ocr)
        .separator()
        .item(&item_record)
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
        .tooltip("瞬贴 PinShot")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|handle, event| match event.id().as_ref() {
            "tray_capture" => dispatch_hotkey_action(handle, HotkeyAction::Capture),
            "tray_pin" => dispatch_hotkey_action(handle, HotkeyAction::PinClipboard),
            "tray_scroll" => dispatch_hotkey_action(handle, HotkeyAction::ScrollCapture),
            "tray_ocr" => dispatch_hotkey_action(handle, HotkeyAction::OcrCapture),
            "tray_record" => dispatch_hotkey_action(handle, HotkeyAction::RecordScreen),
            "tray_gif" => dispatch_hotkey_action(handle, HotkeyAction::GifCapture),
            "tray_color" => dispatch_hotkey_action(handle, HotkeyAction::ColorPicker),
            "tray_qr" => dispatch_hotkey_action(handle, HotkeyAction::QrScan),
            "tray_clear_ct" => dispatch_hotkey_action(handle, HotkeyAction::ToggleClickThrough),
            "tray_show" => windows::show_main_window(handle),
            "tray_quit" => handle.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let handle = tray.app_handle();
                let state = handle.state::<AppState>();
                let action = state
                    .settings
                    .lock()
                    .map(|s| s.tray_left_click_action)
                    .unwrap_or_default();
                match action {
                    TrayLeftClickAction::Capture => {
                        dispatch_hotkey_action(handle, HotkeyAction::Capture);
                    }
                    TrayLeftClickAction::ShowMain => {
                        windows::show_main_window(handle);
                    }
                }
            }
        })
        .build(app)
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Extracts `<frame_id>` cleanly from both `pinshot://frame/<id>` (macOS/Linux)
/// and `http://pinshot.localhost/frame/<id>` (Windows WebView2).
fn extract_frame_id_from_uri(uri: &str) -> Option<String> {
    let without_query = uri.split('?').next().unwrap_or(uri);
    let idx = without_query.find("/frame/")?;
    let raw = &without_query[idx + "/frame/".len()..];
    let trimmed = raw.trim_matches('/');
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Single-instance plugin MUST be registered FIRST in Tauri v2.
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            windows::show_main_window(app);
            let _ = app.emit("single-instance-focus", true);
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        // Zero-Base64 binary frame protocol: pinshot://localhost/frame/<id> & http://pinshot.localhost/frame/<id>
        .register_uri_scheme_protocol("pinshot", |ctx, request| {
            if request.method() == tauri::http::Method::OPTIONS {
                return tauri::http::Response::builder()
                    .status(204)
                    .header("Access-Control-Allow-Origin", "*")
                    .header("Access-Control-Allow-Methods", "GET, OPTIONS")
                    .header("Access-Control-Allow-Headers", "*")
                    .body(Vec::new())
                    .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()));
            }

            let uri = request.uri().to_string();
            let app = ctx.app_handle();
            if let Some(frame_id) = extract_frame_id_from_uri(&uri) {
                if let Some(st) = app.try_state::<AppState>() {
                    if let Some(png_bytes) =
                        st.frames.lock().ok().and_then(|fs| fs.encode_png(&frame_id))
                    {
                        return tauri::http::Response::builder()
                            .status(200)
                            .header("Content-Type", "image/png")
                            .header("Cache-Control", "no-store")
                            .header("Access-Control-Allow-Origin", "*")
                            .body(png_bytes)
                            .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()));
                    }
                    if let Some((disk_bytes, mime)) = st.resolve_history_media_bytes(&frame_id) {
                        return tauri::http::Response::builder()
                            .status(200)
                            .header("Content-Type", mime)
                            .header("Cache-Control", "no-store")
                            .header("Access-Control-Allow-Origin", "*")
                            .body(disk_bytes)
                            .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()));
                    }
                }
            }
            tauri::http::Response::builder()
                .status(404)
                .header("Content-Type", "text/plain")
                .header("Access-Control-Allow-Origin", "*")
                .body(b"frame not found".to_vec())
                .unwrap_or_else(|_| tauri::http::Response::new(Vec::new()))
        })
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| std::env::temp_dir().join("pinshot-desktop"));
            let state = AppState::initialize(data_dir);
            install_crash_guard_hook(state.crash_log_path.clone());

            let consented = state
                .privacy_consent
                .lock()
                .map(|c| c.accepted)
                .unwrap_or(false);
            app.manage(state);

            let _ = setup_system_tray(app.handle());
            let _ = windows::prewarm_overlay_window(app.handle());

            if consented {
                let managed = app.state::<AppState>();
                let _ = apply_registered_hotkeys(app.handle(), &managed);
                if std::env::args().any(|arg| arg == "--minimized") {
                    windows::hide_main_window(app.handle());
                }
            }
            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                if window.label() == windows::WINDOW_MAIN {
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
                            consented && min_to_tray
                        })
                        .unwrap_or(false);
                    if should_hide {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                }
            }
            WindowEvent::Destroyed => {
                let label = window.label();
                if label.starts_with("pin-") {
                    let app = window.app_handle();
                    if let Some(state) = app.try_state::<AppState>() {
                        let removed = state.pins.lock().ok().and_then(|mut pins| {
                            pins.iter()
                                .position(|p| p.window_label == label)
                                .map(|pos| pins.remove(pos))
                        });
                        if let Some(meta) = removed {
                            if let Ok(mut frames) = state.frames.lock() {
                                frames.remove(&meta.frame_id);
                            }
                            let _ = app.emit("pins-updated", true);
                        }
                    }
                }
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            // Capture
            commands::capture::list_displays,
            commands::capture::start_capture,
            commands::capture::start_window_pick_capture,
            commands::capture::open_local_image_for_annotation,
            commands::capture::get_active_capture_session,
            commands::capture::cancel_capture,
            commands::capture::sample_frame_color,
            commands::capture::complete_color_pick,
            commands::capture::complete_capture_action,
            commands::capture::get_color_swatches,
            commands::capture::clear_color_swatches,
            // Pins & Groups
            commands::pin::list_pins,
            commands::pin::get_pin_meta,
            commands::pin::pin_from_clipboard,
            commands::pin::pin_frame,
            commands::pin::update_pin_transform,
            commands::pin::set_pin_click_through,
            commands::pin::clear_all_pin_click_through,
            commands::pin::toggle_all_pins_visibility,
            commands::pin::close_pin_window,
            commands::pin::close_all_pins,
            commands::pin::re_annotate_pin,
            commands::pin::save_pin_image,
            commands::pin::copy_pin_image,
            commands::pin::list_pin_groups,
            commands::pin::create_pin_group,
            commands::pin::assign_pin_to_group,
            commands::pin::toggle_pin_group_visibility,
            // Media (Scroll, GIF, Native Hardware Recording, Video Studio, Optional FFmpeg Plugin)
            commands::media::start_scroll_capture,
            commands::media::get_scroll_progress,
            commands::media::toggle_scroll_auto,
            commands::media::finish_scroll_capture,
            commands::media::cancel_scroll_capture,
            commands::media::start_gif_recording,
            commands::media::get_gif_recording_state,
            commands::media::stop_gif_recording,
            commands::media::cancel_gif_recording,
            commands::media::start_screen_recording,
            commands::media::pause_or_resume_recording,
            commands::media::get_recording_state,
            commands::media::stop_screen_recording,
            commands::media::cancel_screen_recording,
            commands::media::get_active_video_export,
            commands::media::open_video_export_studio,
            commands::media::close_video_export_studio,
            commands::media::export_active_video_raw,
            commands::media::extract_active_video_cover,
            commands::media::transcode_active_video,
            commands::media::convert_active_video_to_gif,
            commands::media::get_ffmpeg_plugin_status,
            commands::media::install_ffmpeg_plugin,
            commands::media::uninstall_ffmpeg_plugin,
            // Tools (0-MB OCR, Smart Redact, Offline QR, Beautify, History & Multi-Stitch)
            commands::tools::run_ocr_on_frame,
            commands::tools::run_ocr_on_png,
            commands::tools::get_active_ocr_result,
            commands::tools::close_ocr_result_window,
            commands::tools::run_smart_auto_redact,
            commands::tools::scan_qr_on_frame,
            commands::tools::scan_qr_on_png,
            commands::tools::get_active_qr_result,
            commands::tools::copy_text_to_clipboard,
            commands::tools::save_text_file,
            commands::tools::beautify_png_preview,
            commands::tools::list_history,
            commands::tools::delete_history_item,
            commands::tools::clear_all_history,
            commands::tools::re_edit_history_item,
            commands::tools::pin_history_item,
            commands::tools::copy_history_item,
            commands::tools::stitch_history_items,
            // License, Trial, Paywall & Local Funnel
            commands::license::get_entitlement_status,
            commands::license::get_feature_tier_matrix,
            commands::license::start_free_trial,
            commands::license::activate_license_key,
            commands::license::deactivate_license_key,
            commands::license::open_paywall,
            commands::license::close_paywall,
            commands::license::get_paywall_trigger,
            commands::license::get_local_funnel_metrics,
            // Settings, Hotkeys, Autostart, Privacy, Permissions & Diagnostics
            commands::settings::get_app_settings,
            commands::settings::save_app_settings,
            commands::settings::update_hotkey_binding,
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
            commands::settings::exit_application,
        ])
        .run(tauri::generate_context!())
        .expect("error while running 瞬贴 PinShot Desktop");
}

#[cfg(test)]
mod tests {
    use super::*;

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
    }
}
