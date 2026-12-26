use crate::state::AppState;
use pinshot_core::{
    CameraBubbleConfig, CameraBubbleCorner, CameraBubbleShape, CameraBubbleSize,
    CaptureSessionData, CornerToastPayload, DisplayTargetInfo, PinWindowMeta, QuickAccessCorner,
    RectArea, ThemeMode,
};
use serde::Serialize;
use std::collections::HashSet;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::webview::Color;
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, PhysicalSize, Theme, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder,
};

pub const WINDOW_MAIN: &str = "main";
pub const WINDOW_OVERLAY: &str = "overlay";
pub const WINDOW_RECORDER_BAR: &str = "recorder-bar";
pub const WINDOW_GIF_BAR: &str = "gif-bar";
pub const WINDOW_SCROLL_HUD: &str = "scroll-hud";
pub const WINDOW_VIDEO_PREVIEW: &str = "video-preview";
pub const WINDOW_OCR_RESULT: &str = "ocr-result";
pub const WINDOW_PAYWALL: &str = "paywall";
pub const WINDOW_TOAST: &str = "toast";
pub const WINDOW_RECORDING_BORDER: &str = "recording-border";
pub const WINDOW_CLIPBOARD_POPUP: &str = "clipboard-popup";
pub const WINDOW_TELEPROMPTER: &str = "teleprompter";
pub const WINDOW_SOP_BAR: &str = "sop-bar";
pub const WINDOW_SPLIT_DOCK: &str = "split-dock";
pub const WINDOW_SPLIT_COMPARE: &str = "split-compare";
pub const WINDOW_CAMERA_BUBBLE: &str = "camera-bubble";
pub const WINDOW_PHOTO_EDITOR: &str = "photo-editor";
pub const WINDOW_MEDIA_PLAYER: &str = "media-player";
pub const WINDOW_QUICK_ACCESS: &str = "quick-access";
pub const WINDOW_LIVE_ASSIST: &str = "live-assist";
pub const WINDOW_ANNOTATOR: &str = "annotator";

/// Opaque dark slate background (#0F172A) for frameless HUD windows so Windows WebView2
/// never flashes or sticks on a solid white surface during initialization or show/hide cycles.
const HUD_DARK_BG: Color = Color(15, 23, 42, 255);
/// Exact FWPT Unified Studio light/dark canvas colors (`--bg-canvas` in `tokens.css`) so
/// native HWND/WebView2 surfaces match the first CSS frame with zero white-flash transition.
pub const STUDIO_LIGHT_BG: Color = Color(250, 248, 255, 255);
pub const STUDIO_DARK_BG: Color = Color(17, 19, 28, 255);

static MAIN_WINDOW_START_MINIMIZED: AtomicBool = AtomicBool::new(false);
static MAIN_WINDOW_REVEALED: AtomicBool = AtomicBool::new(false);
static STANDALONE_PHOTO_VIEWER_MODE: AtomicBool = AtomicBool::new(false);
#[cfg(target_os = "windows")]
static MAIN_WINDOW_CLOAKED: AtomicBool = AtomicBool::new(false);

pub fn set_standalone_photo_viewer_mode(enabled: bool) {
    STANDALONE_PHOTO_VIEWER_MODE.store(enabled, Ordering::SeqCst);
}

pub fn is_standalone_photo_viewer_mode() -> bool {
    STANDALONE_PHOTO_VIEWER_MODE.load(Ordering::SeqCst)
}
static PENDING_REVEAL_WINDOWS: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
#[cfg(target_os = "windows")]
static CLOAKED_TOOL_WINDOWS: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

fn pending_reveal_set() -> &'static Mutex<HashSet<String>> {
    PENDING_REVEAL_WINDOWS.get_or_init(|| Mutex::new(HashSet::new()))
}

#[cfg(target_os = "windows")]
fn cloaked_tool_windows_set() -> &'static Mutex<HashSet<String>> {
    CLOAKED_TOOL_WINDOWS.get_or_init(|| Mutex::new(HashSet::new()))
}

pub fn resolve_surface_bg_and_theme(
    app: &AppHandle,
    win: Option<&WebviewWindow>,
) -> (Color, Option<Theme>) {
    let mode = app
        .try_state::<AppState>()
        .and_then(|st| st.settings.lock().ok().map(|s| s.theme_mode))
        .unwrap_or(ThemeMode::System);
    match mode {
        ThemeMode::Dark => (STUDIO_DARK_BG, Some(Theme::Dark)),
        ThemeMode::Light => (STUDIO_LIGHT_BG, Some(Theme::Light)),
        ThemeMode::System => {
            let os_theme = win
                .and_then(|w| w.theme().ok())
                .or_else(|| app.get_webview_window(WINDOW_MAIN).and_then(|w| w.theme().ok()));
            let bg = match os_theme {
                Some(Theme::Dark) => STUDIO_DARK_BG,
                _ => STUDIO_LIGHT_BG,
            };
            (bg, None)
        }
    }
}

pub fn apply_surface_theme_to_window(app: &AppHandle, win: &WebviewWindow) {
    let (bg, native_theme) = resolve_surface_bg_and_theme(app, Some(win));
    let _ = win.set_theme(native_theme);
    let _ = win.set_background_color(Some(bg));
}

pub fn sync_main_window_theme(app: &AppHandle) {
    for label in [
        WINDOW_MAIN,
        WINDOW_PHOTO_EDITOR,
        WINDOW_MEDIA_PLAYER,
        WINDOW_OCR_RESULT,
        WINDOW_PAYWALL,
        WINDOW_CLIPBOARD_POPUP,
        WINDOW_SPLIT_DOCK,
        WINDOW_SPLIT_COMPARE,
    ] {
        if let Some(win) = app.get_webview_window(label) {
            apply_surface_theme_to_window(app, &win);
        }
    }
}

pub fn is_dark_studio_window(label: &str) -> bool {
    matches!(label, WINDOW_VIDEO_PREVIEW)
}

/// Configures `main` during `.setup()` while still hidden (`visible: false` in `tauri.conf.json`):
/// disables DWM ghosting, aligns native HWND background & titlebar theme with `settings.theme_mode`,
/// cloaks and activates WebView2 offscreen compositing on Windows (`DWMWA_CLOAK`),
/// and arms a safety fallback reveal unless launched with `--minimized`.
pub fn configure_main_window_startup(app: &AppHandle, start_minimized: bool) {
    configure_main_window_dwm(app);
    sync_main_window_theme(app);
    MAIN_WINDOW_START_MINIMIZED.store(start_minimized, Ordering::SeqCst);
    MAIN_WINDOW_REVEALED.store(false, Ordering::SeqCst);
    #[cfg(target_os = "windows")]
    MAIN_WINDOW_CLOAKED.store(false, Ordering::SeqCst);
    if start_minimized {
        if let Ok(mut pending) = pending_reveal_set().lock() {
            pending.remove(WINDOW_MAIN);
        }
        return;
    }
    if let Ok(mut pending) = pending_reveal_set().lock() {
        pending.insert(WINDOW_MAIN.to_string());
    }

    // On Windows 10/11, a `visible: false` HWND leaves WebView2's ICoreWebView2Controller with
    // IsVisible=FALSE & document.hidden=true, which pauses requestAnimationFrame and prevents
    // Chromium from compositing its first GPU frame until `win.show()` — causing a solid white
    // screen right before the tabs appear. Cloaking via DWMWA_CLOAK keeps the window 100% invisible
    // while allowing WebView2 to rasterize & commit the real sidebar/tabs frame BEFORE reveal.
    #[cfg(target_os = "windows")]
    if let Some(win) = app.get_webview_window(WINDOW_MAIN) {
        if let Ok(hwnd) = win.hwnd() {
            let hwnd_raw = hwnd.0 as isize;
            if pinshot_platform::set_window_cloaked(hwnd_raw, true) {
                MAIN_WINDOW_CLOAKED.store(true, Ordering::SeqCst);
                let _ = pinshot_platform::show_window_no_activate(hwnd_raw);
                wake_webview_compositor(&win, false);
            }
        }
    }

    // Safety net: reveal main after 2600ms even if a degraded WebView delays its ready handshake.
    let app_fallback = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(2600)).await;
        if !MAIN_WINDOW_START_MINIMIZED.load(Ordering::SeqCst)
            && !MAIN_WINDOW_REVEALED.load(Ordering::SeqCst)
        {
            notify_window_ready(&app_fallback, WINDOW_MAIN);
        }
    });
}

/// Called by the frontend right after its first Svelte paint (`notify_window_ready` IPC) or by
/// the safety fallback timer to reveal hidden-at-boot windows with zero white flash.
pub fn notify_window_ready(app: &AppHandle, label: &str) {
    if label == WINDOW_MAIN {
        if MAIN_WINDOW_START_MINIMIZED.load(Ordering::SeqCst) {
            if let Ok(mut pending) = pending_reveal_set().lock() {
                pending.remove(WINDOW_MAIN);
            }
            return;
        }
        if let Ok(mut pending) = pending_reveal_set().lock() {
            pending.remove(WINDOW_MAIN);
        }
        if !MAIN_WINDOW_REVEALED.swap(true, Ordering::SeqCst) {
            show_main_window_impl(app, false);
        }
        return;
    }

    let was_pending = pending_reveal_set()
        .lock()
        .map(|mut set| set.remove(label))
        .unwrap_or(false);
    if !was_pending {
        return;
    }
    if let Some(win) = app.get_webview_window(label) {
        let should_focus = win.is_decorated().unwrap_or(true);
        let _ = win.unminimize();
        let _ = win.show();
        #[cfg(target_os = "windows")]
        {
            let was_cloaked = cloaked_tool_windows_set()
                .lock()
                .map(|mut set| set.remove(label))
                .unwrap_or(false);
            if was_cloaked {
                if let Ok(hwnd) = win.hwnd() {
                    wake_webview_compositor(&win, false);
                    let _ = pinshot_platform::set_window_cloaked(hwnd.0 as isize, false);
                }
            }
        }
        if should_focus {
            focus_window_foreground(&win);
        }
        wake_webview_compositor(&win, false);
    }
}
pub const SCROLL_HUD_LOGICAL_WIDTH: f64 = 360.0;
pub const SCROLL_HUD_LOGICAL_HEIGHT: f64 = 340.0;
pub const RECORDER_BAR_LOGICAL_WIDTH: f64 = 780.0;
pub const RECORDER_BAR_LOGICAL_HEIGHT: f64 = 56.0;
pub const GIF_BAR_LOGICAL_WIDTH: f64 = 430.0;
pub const GIF_BAR_LOGICAL_HEIGHT: f64 = 56.0;
pub const CLIPBOARD_POPUP_LOGICAL_WIDTH: f64 = 440.0;
pub const CLIPBOARD_POPUP_LOGICAL_HEIGHT: f64 = 540.0;
pub const TELEPROMPTER_LOGICAL_WIDTH: f64 = 520.0;
pub const TELEPROMPTER_LOGICAL_HEIGHT: f64 = 240.0;
pub const SOP_BAR_LOGICAL_WIDTH: f64 = 690.0;
pub const SOP_BAR_LOGICAL_HEIGHT: f64 = 56.0;

/// Returns `true` for floating recording/capture chrome windows that should always stay
/// invisible in captured MP4/GIF frames while remaining interactive on screen.
pub fn is_capture_chrome_window(label: &str) -> bool {
    matches!(
        label,
        WINDOW_RECORDER_BAR
            | WINDOW_GIF_BAR
            | WINDOW_SCROLL_HUD
            | WINDOW_RECORDING_BORDER
            | WINDOW_TOAST
            | WINDOW_TELEPROMPTER
            | WINDOW_SOP_BAR
    )
}

/// Returns `true` for `.transparent(true)` WebView2 windows where Win32
/// `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)` breaks DWM DirectComposition alpha
/// blending and turns transparent pixels solid opaque black (`#000000`).
pub fn is_transparent_webview_window(label: &str) -> bool {
    matches!(
        label,
        WINDOW_RECORDING_BORDER | WINDOW_OVERLAY | WINDOW_TOAST
    ) || label.starts_with("pin-")
}

/// Returns `true` when `region` covers essentially the entire target monitor (`display`),
/// in which case spawning an exterior `recording-border` window is unnecessary.
pub fn is_fullscreen_capture_region(region: RectArea, display: &DisplayTargetInfo) -> bool {
    if display.width_px == 0 || display.height_px == 0 {
        return false;
    }
    (region.x <= 4
        && region.y <= 4
        && region.width.saturating_add(8) >= display.width_px
        && region.height.saturating_add(8) >= display.height_px)
        || (region.width >= display.width_px && region.height >= display.height_px)
}

/// Tracks live Win32 HWNDs that already have a WebView2 `ProcessFailed` recovery guard attached,
/// keeping installation idempotent across repeated show/focus calls and fresh across recreated windows.
#[cfg(target_os = "windows")]
static GUARDED_WEBVIEW_HWNDS: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<isize>>> =
    std::sync::OnceLock::new();

#[cfg(target_os = "windows")]
fn guarded_hwnds() -> &'static std::sync::Mutex<std::collections::HashSet<isize>> {
    GUARDED_WEBVIEW_HWNDS.get_or_init(|| std::sync::Mutex::new(std::collections::HashSet::new()))
}

/// Removes a destroyed window's HWND from the WebView2 guard registry so recycled OS HWNDs
/// always receive a fresh `ProcessFailed` handler.
pub fn unregister_guarded_webview_hwnd(hwnd_raw: isize) {
    #[cfg(target_os = "windows")]
    {
        if hwnd_raw == 0 {
            return;
        }
        if let Ok(mut set) = guarded_hwnds().lock() {
            set.remove(&hwnd_raw);
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = hwnd_raw;
    }
}

/// Attaches a Windows WebView2 `ICoreWebView2::add_ProcessFailed` self-healing listener (once per
/// live HWND) so a renderer or Chromium GPU process crash during heavy hardware screen recording
/// automatically cycles compositor visibility and reloads instead of leaving a dead white window.
pub fn install_webview_white_screen_guard(win: &WebviewWindow) {
    #[cfg(target_os = "windows")]
    {
        use webview2_com::Microsoft::Web::WebView2::Win32::{
            COREWEBVIEW2_PROCESS_FAILED_KIND,
            COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED,
            COREWEBVIEW2_PROCESS_FAILED_KIND_FRAME_RENDER_PROCESS_EXITED,
            COREWEBVIEW2_PROCESS_FAILED_KIND_GPU_PROCESS_EXITED,
            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE,
            COREWEBVIEW2_PROCESS_FAILED_KIND_UNKNOWN_PROCESS_EXITED,
        };
        use webview2_com::ProcessFailedEventHandler;

        let hwnd_raw = win.hwnd().map(|h| h.0 as isize).unwrap_or(0);
        if hwnd_raw == 0 {
            return;
        }
        let inserted = guarded_hwnds()
            .lock()
            .map(|mut set| set.insert(hwnd_raw))
            .unwrap_or(false);
        if !inserted {
            return;
        }

        let _ = win.with_webview(move |wv| {
            let controller = wv.controller();
            let Ok(core) = (unsafe { controller.CoreWebView2() }) else {
                unregister_guarded_webview_hwnd(hwnd_raw);
                return;
            };
            let controller_for_cb = controller.clone();
            let recent_reloads = Arc::new(std::sync::Mutex::new(Vec::<Instant>::new()));
            let mut token: i64 = 0;
            let handler = ProcessFailedEventHandler::create(Box::new(move |sender, args| {
                let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                if let Some(a) = args {
                    let _ = unsafe { a.ProcessFailedKind(&mut kind) };
                }
                let is_gpu_crash = kind == COREWEBVIEW2_PROCESS_FAILED_KIND_GPU_PROCESS_EXITED;
                let needs_recovery = is_gpu_crash
                    || kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED
                    || kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE
                    || kind == COREWEBVIEW2_PROCESS_FAILED_KIND_FRAME_RENDER_PROCESS_EXITED
                    || kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED
                    || kind == COREWEBVIEW2_PROCESS_FAILED_KIND_UNKNOWN_PROCESS_EXITED;
                if !needs_recovery {
                    return Ok(());
                }

                if is_gpu_crash {
                    let _ = unsafe { controller_for_cb.SetIsVisible(false) };
                    let _ = unsafe { controller_for_cb.SetIsVisible(true) };
                    let _ = unsafe { controller_for_cb.NotifyParentWindowPositionChanged() };
                }

                // Rate-limit auto-reloads (max 3 within 15s) to guarantee zero reload loops.
                let allow_reload = recent_reloads
                    .lock()
                    .map(|mut times| {
                        let now = Instant::now();
                        times.retain(|t| now.duration_since(*t) < Duration::from_secs(15));
                        if times.len() < 3 {
                            times.push(now);
                            true
                        } else {
                            false
                        }
                    })
                    .unwrap_or(false);
                if allow_reload {
                    let Some(wv_core) = sender else {
                        pinshot_platform::force_window_repaint(hwnd_raw);
                        return Ok(());
                    };
                    let _ = unsafe { wv_core.Reload() };
                }
                pinshot_platform::force_window_repaint(hwnd_raw);
                Ok(())
            }));
            if unsafe { core.add_ProcessFailed(&handler, &mut token) }.is_err() {
                unregister_guarded_webview_hwnd(hwnd_raw);
            }
        });
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = win;
    }
}

/// Wakes a Windows WebView2 `ICoreWebView2Controller` DirectComposition compositor after show,
/// unminimize, focus restore, or display-affinity change. Tauri v2's `win.show()` only calls
/// `ShowWindow` on the outer HWND and does not re-assert `ICoreWebView2Controller::SetIsVisible`
/// or `SetBounds`, which can leave a window blank white after hiding during screen recording.
pub fn wake_webview_compositor(win: &WebviewWindow, force_cycle: bool) {
    install_webview_white_screen_guard(win);
    #[cfg(target_os = "windows")]
    {
        use windows::core::BOOL;
        use windows::Win32::Foundation::RECT;

        let hwnd_raw = win.hwnd().map(|h| h.0 as isize).unwrap_or(0);
        let _ = win.with_webview(move |wv| {
            let controller = wv.controller();
            let mut bounds = RECT::default();
            let has_bounds = unsafe { controller.Bounds(&mut bounds) }.is_ok()
                && bounds.right > bounds.left
                && bounds.bottom > bounds.top;

            if force_cycle {
                let _ = unsafe { controller.SetIsVisible(false) };
                let _ = unsafe { controller.SetIsVisible(true) };
                if has_bounds {
                    let _ = unsafe { controller.SetBounds(bounds) };
                }
                let _ = unsafe { controller.NotifyParentWindowPositionChanged() };
            } else {
                let mut vis = BOOL(0);
                let is_vis =
                    unsafe { controller.IsVisible(&mut vis) }.is_ok() && vis.as_bool();
                if !is_vis {
                    let _ = unsafe { controller.SetIsVisible(true) };
                    if has_bounds {
                        let _ = unsafe { controller.SetBounds(bounds) };
                    }
                    let _ = unsafe { controller.NotifyParentWindowPositionChanged() };
                    if hwnd_raw != 0 {
                        pinshot_platform::force_window_repaint(hwnd_raw);
                    }
                }
            }
        });
        if force_cycle {
            if hwnd_raw != 0 {
                pinshot_platform::force_window_repaint(hwnd_raw);
            }
            let _ = win.eval("window.__pinshotWakePaint && window.__pinshotWakePaint()");
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = force_cycle;
    }
}

/// Lightweight focus-restore hook called from `WindowEvent::Focused(true)` so even windows
/// restored directly by Windows taskbar / Alt+Tab wake WebView2 without flickering.
pub fn ensure_webview_awake_on_focus(app: &AppHandle, label: &str) {
    if is_transparent_webview_window(label) {
        return;
    }
    let Some(win) = app.get_webview_window(label) else {
        return;
    };
    if win.is_visible().unwrap_or(false) {
        wake_webview_compositor(&win, false);
    }
}

/// Reveals a floating HUD window without stealing keyboard/mouse focus from the user's active
/// desktop application, while ALWAYS invoking `win.show()` + `wake_webview_compositor` so
/// Windows WebView2 sets `ICoreWebView2Controller::IsVisible = TRUE` and never paints solid white.
pub fn show_window_without_focus(win: &WebviewWindow) {
    #[cfg(target_os = "windows")]
    {
        let prev_fg = pinshot_platform::get_foreground_window_raw();
        let hwnd_raw = win.hwnd().map(|h| h.0 as isize).unwrap_or(0);
        let _ = win.show();
        if hwnd_raw != 0 {
            pinshot_platform::restore_foreground_window_if_stolen(prev_fg, hwnd_raw);
        }
        wake_webview_compositor(win, true);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = win.show();
    }
}

/// Synchronizes live recording / GIF / scroll state onto the exterior red recording border's
/// right-click context menu so menu labels always reflect current pause/bar/mic/camera state.
pub fn sync_recording_border_menu_state(app: &AppHandle, mode_override: Option<&str>) {
    let Some(st) = app.try_state::<AppState>() else {
        return;
    };
    let has_video = st.video_recorder.lock().is_ok_and(|g| g.is_some());
    let has_gif = st.gif_recorder.lock().is_ok_and(|g| g.is_some());
    let has_scroll = st.scroll_session.lock().is_ok_and(|g| g.is_some());
    let mode = if let Some(m) = mode_override {
        m.to_string()
    } else if has_video {
        "mp4".to_string()
    } else if has_gif {
        "gif".to_string()
    } else if has_scroll {
        "scroll".to_string()
    } else {
        "mp4".to_string()
    };

    let (paused, mic_enabled, mic_muted) = if mode == "gif" {
        let g_paused = st
            .gif_recorder
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|r| r.is_paused()))
            .unwrap_or(false);
        (g_paused, false, false)
    } else if mode == "scroll" {
        (false, false, false)
    } else {
        let v_paused = st
            .video_recorder
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|r| r.is_paused()))
            .or_else(|| {
                st.recording_state
                    .lock()
                    .ok()
                    .map(|rs| rs.status == pinshot_core::RecordingStatus::Paused)
            })
            .unwrap_or(false);
        let mic_on = st
            .recording_state
            .lock()
            .map(|rs| rs.config.record_microphone)
            .unwrap_or(false);
        let mic_m = st
            .video_recorder
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|r| r.is_mic_muted()))
            .unwrap_or(false);
        (v_paused, mic_on, mic_m)
    };

    let bar_visible = if mode == "gif" {
        app.get_webview_window(WINDOW_GIF_BAR)
            .and_then(|w| w.is_visible().ok())
            .unwrap_or(false)
    } else {
        app.get_webview_window(WINDOW_RECORDER_BAR)
            .and_then(|w| w.is_visible().ok())
            .unwrap_or(false)
    };
    let camera_visible = app
        .get_webview_window(WINDOW_CAMERA_BUBBLE)
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false);
    let teleprompter_visible = app
        .get_webview_window(WINDOW_TELEPROMPTER)
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false);

    let format_hotkey = |raw: &str| -> String {
        #[cfg(target_os = "macos")]
        {
            raw.replace("CommandOrControl", "Cmd")
        }
        #[cfg(not(target_os = "macos"))]
        {
            raw.replace("CommandOrControl", "Ctrl")
        }
    };
    let (stop_shortcut, marker_shortcut) = st
        .settings
        .lock()
        .map(|s| {
            let stop = s
                .hotkeys
                .iter()
                .find(|h| h.action == pinshot_core::HotkeyAction::RecordScreen)
                .filter(|h| h.enabled && !h.shortcut.trim().is_empty())
                .map(|h| format_hotkey(&h.shortcut))
                .unwrap_or_default();
            let marker = s
                .hotkeys
                .iter()
                .find(|h| h.action == pinshot_core::HotkeyAction::RecordingMarker)
                .filter(|h| h.enabled && !h.shortcut.trim().is_empty())
                .map(|h| format_hotkey(&h.shortcut))
                .unwrap_or_default();
            (stop, marker)
        })
        .unwrap_or_else(|_| ("Ctrl+Shift+R".to_string(), "Ctrl+Shift+M".to_string()));

    pinshot_platform::sync_native_recording_border_menu_state(
        pinshot_platform::NativeRecordingBorderMenuState {
            mode,
            paused,
            bar_visible,
            mic_enabled,
            mic_muted,
            camera_visible,
            teleprompter_visible,
            locale: crate::native_l10n::active_locale().code().to_string(),
            stop_shortcut,
            marker_shortcut,
        },
    );
}

/// Updates the system tray tooltip so users recording silently in the background can always see
/// recording state at a glance and click the tray to restore controls or stop.
pub fn update_tray_recording_tooltip(app: &AppHandle, recording: bool) {
    if let Some(tray) = app.tray_by_id("pinshot_tray") {
        let _ = tray.set_tooltip(Some(crate::native_l10n::tray_tooltip(recording)));
    }
}

/// Disables OS DWM show/hide fade-out animations on `win` so hiding before screen capture
/// completes instantaneously with zero translucent ghost shadow on Windows 10/11.
pub fn disable_dwm_transitions(win: &WebviewWindow) {
    install_webview_white_screen_guard(win);
    #[cfg(target_os = "windows")]
    if let Ok(hwnd) = win.hwnd() {
        let _ = pinshot_platform::disable_window_dwm_transitions(hwnd.0 as isize);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = win;
    }
}

/// Configures the `main` window at startup with DWM transitions disabled so it never leaves
/// semi-transparent fade shadows during screenshots, color picking, or screen recording.
pub fn configure_main_window_dwm(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(WINDOW_MAIN) {
        disable_dwm_transitions(&win);
    }
}

/// Applies OS-native screen-capture exclusion to a window (`WDA_EXCLUDEFROMCAPTURE` on Windows,
/// `NSWindowSharingNone` via `set_content_protected` on macOS) so the user can see and click it
/// while screen recordings and GIF captures omit it completely without drawing a black box.
///
/// On Windows, `.transparent(true)` WebView2 windows are intentionally skipped because Win32
/// `WDA_EXCLUDEFROMCAPTURE` corrupts DirectComposition alpha channels into solid black.
pub fn apply_window_capture_exclusion(win: &WebviewWindow, excluded: bool) {
    #[cfg(target_os = "windows")]
    {
        if is_transparent_webview_window(win.label()) {
            return;
        }
        if let Ok(hwnd) = win.hwnd() {
            let _ = pinshot_platform::set_window_excluded_from_capture(hwnd.0 as isize, excluded);
        }
    }
    #[cfg(target_os = "macos")]
    {
        let _ = win.set_content_protected(excluded);
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = (win, excluded);
    }
}

fn resolve_split_dock_capture_excluded(app: &AppHandle) -> bool {
    app.try_state::<AppState>()
        .and_then(|s| s.split_dock.lock().ok().map(|d| d.exclude_from_capture))
        .unwrap_or(true)
}

fn resolve_camera_bubble_capture_excluded(app: &AppHandle) -> bool {
    app.try_state::<AppState>()
        .and_then(|s| {
            s.camera_bubble_config
                .lock()
                .ok()
                .map(|c| c.exclude_from_capture)
        })
        .unwrap_or(false)
}

/// Updates capture exclusion across all live PinShot windows:
/// - Opaque windows (`recorder-bar`, `gif-bar`, `scroll-hud`, `main`, tool windows) receive OS
///   capture exclusion directly.
/// - `split-dock` always honors its own `exclude_from_capture` setting so stopping a recording
///   never wipes out its invisible-to-capture protection, and explicit "录屏可见" is respected.
/// - Transparent windows (`recording-border`, `overlay`, `toast`, `pin-*`) use `set_content_protected`
///   on macOS, and on Windows avoid `WDA_EXCLUDEFROMCAPTURE` (instead temporarily hiding visible
///   `pin-*` and `toast` windows during recording and restoring hidden pins afterward).
pub fn set_self_windows_excluded_for_recording(app: &AppHandle, excluded: bool) -> bool {
    #[cfg_attr(not(target_os = "windows"), allow(unused_mut))]
    let mut any_transparent_hidden = false;
    for (label, win) in app.webview_windows() {
        if !is_transparent_webview_window(&label) {
            let should_exclude = if label == WINDOW_SPLIT_DOCK {
                resolve_split_dock_capture_excluded(app)
            } else if label == WINDOW_CAMERA_BUBBLE {
                resolve_camera_bubble_capture_excluded(app)
            } else {
                is_capture_chrome_window(&label) || excluded
            };
            #[cfg(target_os = "windows")]
            {
                let is_vis = win.is_visible().unwrap_or(false);
                // Never toggle WDA_EXCLUDEFROMCAPTURE on a hidden non-chrome window (like `main`
                // while hidden during recording): hidden HWNDs are never captured, and affinity
                // thrashing across hide/show detaches WebView2's DirectComposition surface.
                if should_exclude && !is_vis && !is_capture_chrome_window(&label) {
                    continue;
                }
                let hwnd_raw = win.hwnd().map(|h| h.0 as isize).unwrap_or(0);
                let was_excluded = pinshot_platform::is_window_excluded_from_capture(hwnd_raw);
                apply_window_capture_exclusion(&win, should_exclude);
                if was_excluded != should_exclude && is_vis {
                    wake_webview_compositor(&win, true);
                }
            }
            #[cfg(not(target_os = "windows"))]
            {
                apply_window_capture_exclusion(&win, should_exclude);
            }
            continue;
        }

        #[cfg(target_os = "macos")]
        {
            let should_exclude = is_capture_chrome_window(&label) || excluded;
            apply_window_capture_exclusion(&win, should_exclude);
        }

        #[cfg(target_os = "windows")]
        {
            if excluded {
                if label == WINDOW_TOAST {
                    if win.is_visible().unwrap_or(false) {
                        any_transparent_hidden = true;
                    }
                    let _ = win.hide();
                } else if label.starts_with("pin-") && win.is_visible().unwrap_or(false) {
                    any_transparent_hidden = true;
                    let _ = win.hide();
                    if let Some(st) = app.try_state::<AppState>() {
                        if let Ok(mut hidden) = st.hidden_pins_for_recording.lock() {
                            if !hidden.contains(&label) {
                                hidden.push(label);
                            }
                        }
                    }
                }
            }
        }
    }

    #[cfg(target_os = "windows")]
    if !excluded {
        let to_restore: Vec<String> = app
            .try_state::<AppState>()
            .and_then(|st| {
                st.hidden_pins_for_recording
                    .lock()
                    .ok()
                    .map(|mut hidden| std::mem::take(&mut *hidden))
            })
            .unwrap_or_default();
        if let Some(st) = app.try_state::<AppState>() {
            let all_hidden = st.all_pins_hidden.lock().is_ok_and(|g| *g);
            if !all_hidden {
                for label in to_restore {
                    if !st.is_pin_window_group_visible(&label) {
                        continue;
                    }
                    if let Some(win) = app.get_webview_window(&label) {
                        show_pin_window_if_allowed(app, &win, &label);
                    }
                }
            }
        }
    }

    any_transparent_hidden
}

/// Shows a pin window unless scroll capture or Windows recording self-exclusion is currently
/// hiding pins; when deferred, queues `window_label` so it is cleanly revealed once the
/// capture/recording session ends.
pub fn show_pin_window_if_allowed(app: &AppHandle, win: &WebviewWindow, window_label: &str) {
    if let Some(st) = app.try_state::<AppState>() {
        if st.is_scroll_capture_active() {
            let _ = win.hide();
            if let Ok(mut hidden) = st.hidden_pins_for_scroll.lock() {
                if !hidden.iter().any(|item| item == window_label) {
                    hidden.push(window_label.to_string());
                }
            }
            return;
        }
        #[cfg(target_os = "windows")]
        if st.should_exclude_self_during_recording() {
            let _ = win.hide();
            if let Ok(mut hidden) = st.hidden_pins_for_recording.lock() {
                if !hidden.iter().any(|item| item == window_label) {
                    hidden.push(window_label.to_string());
                }
            }
            return;
        }
    }
    let _ = win.show();
    let _ = win.set_always_on_top(true);
    wake_webview_compositor(win, false);
}

/// Temporarily hides all currently visible `pin-*` windows before scroll capture starts so
/// floating desktop pins never contaminate stitched scroll-capture frames on any OS.
pub fn hide_pins_for_scroll(app: &AppHandle) {
    let Some(st) = app.try_state::<AppState>() else {
        return;
    };
    for (label, win) in app.webview_windows() {
        if label.starts_with("pin-") && win.is_visible().unwrap_or(false) {
            let _ = win.hide();
            if let Ok(mut hidden) = st.hidden_pins_for_scroll.lock() {
                if !hidden.contains(&label) {
                    hidden.push(label);
                }
            }
        }
    }
}

/// Restores `pin-*` windows temporarily hidden for scroll capture, honoring `all_pins_hidden`,
/// per-group visibility, and any still-active Windows recording exclusion.
pub fn restore_pins_after_scroll(app: &AppHandle) {
    let to_restore: Vec<String> = app
        .try_state::<AppState>()
        .and_then(|st| {
            st.hidden_pins_for_scroll
                .lock()
                .ok()
                .map(|mut hidden| std::mem::take(&mut *hidden))
        })
        .unwrap_or_default();
    if to_restore.is_empty() {
        return;
    }
    let Some(st) = app.try_state::<AppState>() else {
        return;
    };
    if st.all_pins_hidden.lock().is_ok_and(|g| *g) {
        return;
    }
    for label in to_restore {
        if !st.is_pin_window_group_visible(&label) {
            continue;
        }
        if let Some(win) = app.get_webview_window(&label) {
            show_pin_window_if_allowed(app, &win, &label);
        }
    }
}

/// Default logical exterior border outset in CSS px so a 4px exterior red border stays strictly
/// outside the recorded interior pixels (>=1px safety buffer) across 100%/125%/150%/200% DPI
/// displays while remaining comfortable to right-click for recording controls.
pub const RECORDING_BORDER_LOGICAL_OUTSET_PX: u32 = 5;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingBorderPayload {
    pub active: bool,
    pub paused: bool,
    pub mode: String,
    pub width: u32,
    pub height: u32,
    pub border_px: u32,
}

/// Converts a logical exterior border width into physical pixels (rounded up) so HiDPI
/// displays never let the red border bleed into the captured region.
pub fn compute_exterior_border_outset_px(logical_border_px: u32, scale_factor: f64) -> u32 {
    let scale = if scale_factor.is_finite() {
        scale_factor.clamp(0.5, 4.0)
    } else {
        1.0
    };
    (f64::from(logical_border_px.max(1)) * scale)
        .ceil()
        .max(1.0) as u32
}

/// Computes the physical window `(x, y, width, height)` wrapping `[display_origin + region]`
/// strictly on the outside by `border_px` physical pixels on all 4 edges.
pub fn compute_exterior_border_window_rect(
    region: RectArea,
    display_origin_x: i32,
    display_origin_y: i32,
    border_px: u32,
) -> (i32, i32, u32, u32) {
    let outset_i32 = i32::try_from(border_px).unwrap_or(i32::MAX / 4);
    let x = display_origin_x
        .saturating_add(region.x)
        .saturating_sub(outset_i32);
    let y = display_origin_y
        .saturating_add(region.y)
        .saturating_sub(outset_i32);
    let width = region
        .width
        .max(16)
        .saturating_add(border_px.saturating_mul(2));
    let height = region
        .height
        .max(16)
        .saturating_add(border_px.saturating_mul(2));
    (x, y, width, height)
}

/// Computes a physical screen `(x, y)` position for the scroll HUD strictly OUTSIDE `region`.
/// Priority: (1) right of region on target display, (2) left of region, (3) below or above region,
/// (4) top-right of another monitor in multi-monitor setups (zero capture overlap), (5) fallback
/// bottom-right of target display.
pub fn compute_scroll_hud_position(
    region: RectArea,
    target_display: &DisplayTargetInfo,
    all_displays: &[DisplayTargetInfo],
    hud_w_px: u32,
    hud_h_px: u32,
) -> (i32, i32) {
    let margin = 16i32;
    let hw = i32::try_from(hud_w_px.max(120)).unwrap_or(360);
    let hh = i32::try_from(hud_h_px.max(120)).unwrap_or(340);

    let disp_left = target_display.x;
    let disp_top = target_display.y;
    let disp_right = disp_left.saturating_add(target_display.width_px as i32);
    let disp_bottom = disp_top.saturating_add(target_display.height_px as i32);

    let reg_left = disp_left.saturating_add(region.x);
    let reg_top = disp_top.saturating_add(region.y);
    let reg_right = reg_left.saturating_add(region.width as i32);
    let reg_bottom = reg_top.saturating_add(region.height as i32);

    let max_x = disp_right
        .saturating_sub(hw.saturating_add(margin))
        .max(disp_left.saturating_add(margin));
    let max_y = disp_bottom
        .saturating_sub(hh.saturating_add(margin))
        .max(disp_top.saturating_add(margin));
    let clamp_x = |x: i32| x.clamp(disp_left.saturating_add(margin), max_x);
    let clamp_y = |y: i32| y.clamp(disp_top.saturating_add(margin), max_y);

    // (1) Right of region (+16px margin) on target_display
    let right_x = reg_right.saturating_add(margin);
    if right_x.saturating_add(hw).saturating_add(margin) <= disp_right
        && hh.saturating_add(margin * 2) <= (target_display.height_px as i32)
    {
        return (right_x, clamp_y(reg_top));
    }

    // (2) Left of region (-16px margin) on target_display
    let left_x = reg_left.saturating_sub(margin).saturating_sub(hw);
    if left_x >= disp_left.saturating_add(margin)
        && hh.saturating_add(margin * 2) <= (target_display.height_px as i32)
    {
        return (left_x, clamp_y(reg_top));
    }

    // (3a) Below region (+16px margin) on target_display
    let below_y = reg_bottom.saturating_add(margin);
    if below_y.saturating_add(hh).saturating_add(margin) <= disp_bottom
        && hw.saturating_add(margin * 2) <= (target_display.width_px as i32)
    {
        return (clamp_x(reg_left), below_y);
    }

    // (3b) Above region (-16px margin) on target_display
    let above_y = reg_top.saturating_sub(margin).saturating_sub(hh);
    if above_y >= disp_top.saturating_add(margin)
        && hw.saturating_add(margin * 2) <= (target_display.width_px as i32)
    {
        return (clamp_x(reg_left), above_y);
    }

    // (4) Dual/multi-monitor: place cleanly at top-right of another display (ZERO overlap!)
    if let Some(other) = all_displays
        .iter()
        .find(|d| d.display_id != target_display.display_id)
    {
        let other_right = other.x.saturating_add(other.width_px as i32);
        let ox = other_right
            .saturating_sub(hw)
            .saturating_sub(margin * 2)
            .max(other.x.saturating_add(margin));
        let oy = other.y.saturating_add(margin * 2);
        return (ox, oy);
    }

    // (5) Fallback bottom-right corner of target_display
    (max_x, max_y)
}

/// Computes the top-center physical `(x, y)` position for the recording control bar on `display`
/// so it never sits dead-center blocking the recorded video subject.
pub fn compute_recorder_bar_top_center(display: &DisplayTargetInfo, bar_w_px: u32) -> (i32, i32) {
    let scale = if display.scale_factor.is_finite() {
        display.scale_factor.clamp(0.5, 4.0)
    } else {
        1.0
    };
    let bw = i32::try_from(bar_w_px.max(200)).unwrap_or(540);
    let disp_w = i32::try_from(display.width_px).unwrap_or(1920);
    let x = display.x.saturating_add((disp_w.saturating_sub(bw)) / 2);
    let top_margin = (20.0 * scale).round() as i32;
    let y = display.y.saturating_add(top_margin);
    (x, y)
}

/// Pre-warms a hidden opaque dark scroll HUD window at startup so Windows WebView2 never
/// cold-boots as a solid white rectangle when scroll capture starts.
pub fn prewarm_scroll_hud_window(app: &AppHandle) -> Result<(), String> {
    if app.get_webview_window(WINDOW_SCROLL_HUD).is_some() {
        return Ok(());
    }
    let win = WebviewWindowBuilder::new(
        app,
        WINDOW_SCROLL_HUD,
        WebviewUrl::App("index.html?view=scroll".into()),
    )
    .title("瞬贴 PinShot 滚动长截图")
    .inner_size(SCROLL_HUD_LOGICAL_WIDTH, SCROLL_HUD_LOGICAL_HEIGHT)
    .decorations(false)
    .transparent(false)
    .background_color(HUD_DARK_BG)
    .always_on_top(true)
    .skip_taskbar(true)
    .resizable(false)
    .shadow(false)
    .focused(false)
    .visible(false)
    .build()
    .map_err(|e| format!("failed to pre-warm scroll HUD window: {e}"))?;
    apply_window_capture_exclusion(&win, true);
    Ok(())
}

/// Positions and reveals the pre-warmed dark scroll HUD strictly outside `region`.
pub fn open_scroll_hud_for_region(
    app: &AppHandle,
    region: RectArea,
    target_display: &DisplayTargetInfo,
    all_displays: &[DisplayTargetInfo],
) -> Result<(), String> {
    if app.get_webview_window(WINDOW_SCROLL_HUD).is_none() {
        prewarm_scroll_hud_window(app)?;
    }
    let win = app
        .get_webview_window(WINDOW_SCROLL_HUD)
        .ok_or_else(|| "scroll HUD window unavailable".to_string())?;
    let scale = if target_display.scale_factor.is_finite() {
        target_display.scale_factor.clamp(0.5, 4.0)
    } else {
        1.0
    };
    let hud_w_px = (SCROLL_HUD_LOGICAL_WIDTH * scale).round().max(120.0) as u32;
    let hud_h_px = (SCROLL_HUD_LOGICAL_HEIGHT * scale).round().max(120.0) as u32;
    let (hx, hy) =
        compute_scroll_hud_position(region, target_display, all_displays, hud_w_px, hud_h_px);
    let target_pos = PhysicalPosition::new(hx, hy);
    let _ = win.set_position(target_pos);
    let _ = win.set_size(LogicalSize::new(
        SCROLL_HUD_LOGICAL_WIDTH,
        SCROLL_HUD_LOGICAL_HEIGHT,
    ));
    // Double-apply position to neutralize Windows mixed-DPI WM_DPICHANGED drift.
    let _ = win.set_position(target_pos);
    let _ = win.set_always_on_top(true);
    apply_window_capture_exclusion(&win, true);
    show_window_without_focus(&win);
    let _ = app.emit("scroll-hud-updated", true);
    Ok(())
}

/// Hides the scroll HUD without destroying it so it stays pre-warmed and never flashes white.
pub fn hide_scroll_hud(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(WINDOW_SCROLL_HUD) {
        let _ = win.hide();
    }
}

/// Pre-warms a hidden transparent always-on-top fullscreen capture overlay window at startup
/// so pressing the screenshot hotkey activates in <40ms without WebView cold-boot lag.
pub fn prewarm_overlay_window(app: &AppHandle) -> Result<(), String> {
    if app.get_webview_window(WINDOW_OVERLAY).is_some() {
        return Ok(());
    }
    let win = WebviewWindowBuilder::new(
        app,
        WINDOW_OVERLAY,
        WebviewUrl::App("index.html?view=overlay".into()),
    )
    .title("瞬贴 PinShot Capture Overlay")
    .decorations(false)
    .transparent(true)
    .always_on_top(true)
    .skip_taskbar(true)
    .resizable(false)
    .shadow(false)
    .visible(false)
    .build()
    .map_err(|e| format!("failed to pre-warm overlay window: {e}"))?;
    disable_dwm_transitions(&win);
    Ok(())
}

/// Positions and reveals the pre-warmed capture overlay across the exact target display bounds.
pub fn show_overlay_for_display(
    app: &AppHandle,
    display: &DisplayTargetInfo,
    session: &CaptureSessionData,
) -> Result<(), String> {
    if app.get_webview_window(WINDOW_OVERLAY).is_none() {
        prewarm_overlay_window(app)?;
    }
    let win = app
        .get_webview_window(WINDOW_OVERLAY)
        .ok_or_else(|| "overlay window unavailable".to_string())?;
    let target_pos = PhysicalPosition::new(display.x, display.y);
    let target_size = PhysicalSize::new(display.width_px.max(320), display.height_px.max(240));
    let _ = win.set_position(target_pos);
    let _ = win.set_size(target_size);
    // Double-apply position & size to neutralize Windows mixed-DPI WM_DPICHANGED drift/shrinkage
    // when moving across monitors with different DPI scales or negative coordinates.
    let _ = win.set_position(target_pos);
    let _ = win.set_size(target_size);
    let _ = win.set_always_on_top(true);
    let _ = win.show();
    focus_window_foreground(&win);
    wake_webview_compositor(&win, false);
    let _ = app.emit("capture-session-updated", session);
    Ok(())
}

/// Seamlessly relocates an already-active capture overlay onto another pre-frozen display
/// without hiding or re-capturing the live desktop, keeping hover menus and popups frozen.
pub fn relocate_overlay_for_frozen_display(
    app: &AppHandle,
    display: &DisplayTargetInfo,
    session: &CaptureSessionData,
) -> Result<(), String> {
    if app.get_webview_window(WINDOW_OVERLAY).is_none() {
        return show_overlay_for_display(app, display, session);
    }
    let win = app
        .get_webview_window(WINDOW_OVERLAY)
        .ok_or_else(|| "overlay window unavailable".to_string())?;
    let target_pos = PhysicalPosition::new(display.x, display.y);
    let target_size = PhysicalSize::new(display.width_px.max(320), display.height_px.max(240));
    let _ = win.set_position(target_pos);
    let _ = win.set_size(target_size);
    // Double-apply across mixed-DPI monitors to avoid WM_DPICHANGED drift
    let _ = win.set_position(target_pos);
    let _ = win.set_size(target_size);
    let _ = win.set_always_on_top(true);
    if !win.is_visible().unwrap_or(false) {
        let _ = win.show();
    }
    focus_window_foreground(&win);
    wake_webview_compositor(&win, false);
    let _ = app.emit("capture-session-updated", session);
    Ok(())
}

/// Forces OS-level keyboard and CJK IME foreground activation for borderless always-on-top windows
/// (such as the capture overlay or quick clipboard popup) even after global hotkey activation.
pub fn focus_window_foreground(win: &WebviewWindow) {
    let _ = win.set_focus();
    #[cfg(target_os = "windows")]
    if let Ok(hwnd) = win.hwnd() {
        let _ = pinshot_platform::force_window_foreground(hwnd.0 as isize);
        let _ = win.set_focus();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = pinshot_platform::force_window_foreground(0);
        let _ = win.set_focus();
    }
}

/// Hides the capture overlay window without emitting `capture-session-cleared`,
/// preventing mid-switch/re-capture UI races while the next monitor frame is captured.
pub fn hide_overlay_window_silent(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(WINDOW_OVERLAY) {
        let _ = win.hide();
    }
}

pub fn hide_overlay_window(app: &AppHandle) {
    hide_overlay_window_silent(app);
    let _ = app.emit("capture-session-cleared", true);
}

pub fn show_main_window(app: &AppHandle) {
    show_main_window_impl(app, true);
}

fn show_main_window_impl(app: &AppHandle, force_compositor_cycle: bool) {
    MAIN_WINDOW_START_MINIMIZED.store(false, Ordering::SeqCst);
    MAIN_WINDOW_REVEALED.store(true, Ordering::SeqCst);
    STANDALONE_PHOTO_VIEWER_MODE.store(false, Ordering::SeqCst);
    if let Ok(mut pending) = pending_reveal_set().lock() {
        pending.remove(WINDOW_MAIN);
    }
    if let Some(win) = app.get_webview_window(WINDOW_MAIN) {
        disable_dwm_transitions(&win);
        apply_surface_theme_to_window(app, &win);
        let should_exclude = app
            .try_state::<AppState>()
            .is_some_and(|s| s.should_exclude_self_during_recording());
        #[cfg(target_os = "windows")]
        let was_cloaked = MAIN_WINDOW_CLOAKED.swap(false, Ordering::SeqCst);
        #[cfg(not(target_os = "windows"))]
        let was_cloaked = false;

        let _ = win.unminimize();
        // Always synchronize Tauri/Tao's internal `WindowFlags::VISIBLE` to `true` before
        // uncloaking. Startup cloaking uses `show_window_no_activate` directly on the HWND, which
        // bypasses Tao's visibility cache; skipping `win.show()` here would leave Tao believing
        // the window is still hidden and turn subsequent `win.hide()` calls (such as clicking the
        // Windows close `×` button) into silent no-ops. Calling `win.show()` while still cloaked
        // keeps cold-start presentation completely flash-free.
        let _ = win.show();
        apply_window_capture_exclusion(&win, should_exclude);

        #[cfg(target_os = "windows")]
        if was_cloaked {
            if let Ok(hwnd) = win.hwnd() {
                // Ensure the offscreen-painted frame is already latched before uncloaking.
                wake_webview_compositor(&win, false);
                let _ = pinshot_platform::set_window_cloaked(hwnd.0 as isize, false);
            }
        }

        let _ = win.set_focus();
        // Initial cold-start reveal (`force_compositor_cycle == false` or uncloak) MUST NOT call
        // `SetIsVisible(false) -> SetIsVisible(true)`, which detaches the freshly painted frame
        // and flashes the blank HWND background right after reveal.
        wake_webview_compositor(&win, force_compositor_cycle && !was_cloaked);
        // Second-pass settle check after Windows finishes unminimize/DWM transition frames.
        #[cfg(target_os = "windows")]
        {
            let app_later = app.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_millis(120)).await;
                ensure_webview_awake_on_focus(&app_later, WINDOW_MAIN);
            });
        }
    }
}

/// Returns `true` if Tauri reports `win` visible OR (on Windows) the underlying HWND still has
/// `WS_VISIBLE` (`IsWindowVisible != 0`).
pub fn is_window_actually_visible(win: &WebviewWindow) -> bool {
    let tauri_visible = win.is_visible().unwrap_or(false);
    #[cfg(target_os = "windows")]
    {
        if tauri_visible {
            return true;
        }
        win.hwnd()
            .map(|hwnd| pinshot_platform::is_window_visible_raw(hwnd.0 as isize))
            .unwrap_or(false)
    }
    #[cfg(not(target_os = "windows"))]
    {
        tauri_visible
    }
}

/// Hides `win` reliably across both Tauri/Tao and raw Win32 state: disables DWM fade transitions,
/// clears any active startup cloak on `main`, invokes `win.hide()`, and on Windows enforces
/// `ShowWindow(SW_HIDE)` if the OS HWND still reports visible.
pub fn hide_window_reliably(win: &WebviewWindow) {
    disable_dwm_transitions(win);
    #[cfg(target_os = "windows")]
    if win.label() == WINDOW_MAIN && MAIN_WINDOW_CLOAKED.swap(false, Ordering::SeqCst) {
        if let Ok(hwnd) = win.hwnd() {
            let _ = pinshot_platform::set_window_cloaked(hwnd.0 as isize, false);
        }
    }
    let _ = win.hide();
    #[cfg(target_os = "windows")]
    if let Ok(hwnd) = win.hwnd() {
        let hwnd_raw = hwnd.0 as isize;
        if pinshot_platform::is_window_visible_raw(hwnd_raw) {
            let _ = pinshot_platform::hide_window_raw(hwnd_raw);
            let _ = win.hide();
        }
    }
}

pub fn hide_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(WINDOW_MAIN) {
        hide_window_reliably(&win);
    }
}

/// Immediately hides every visible PinShot window when quitting so clicking "退出软件" gives
/// 0ms visual feedback while background cleanup and process teardown proceed cleanly.
pub fn hide_all_windows_for_exit(app: &AppHandle) {
    for (_label, win) in app.webview_windows() {
        hide_window_reliably(&win);
    }
}

/// Hides all interactive PinShot UI chrome that could contaminate a desktop screenshot or
/// recording (`main`, `overlay`, `clipboard-popup`, `toast`) with Windows DWM fade-out transitions
/// disabled so zero ghost shadow ever leaks into captured frames. Hidden windows are intentionally
/// NOT toggled with `WDA_EXCLUDEFROMCAPTURE` because affinity thrashing across hide/show detaches
/// Chromium WebView2's DirectComposition swapchain and can blank the main window solid white.
pub fn hide_windows_for_screen_capture(app: &AppHandle) -> bool {
    let mut any_visible = false;
    for label in [
        WINDOW_MAIN,
        WINDOW_OVERLAY,
        WINDOW_CLIPBOARD_POPUP,
        WINDOW_TOAST,
        WINDOW_QUICK_ACCESS,
    ] {
        if let Some(win) = app.get_webview_window(label) {
            disable_dwm_transitions(&win);
            #[cfg(target_os = "windows")]
            if label == WINDOW_MAIN && MAIN_WINDOW_CLOAKED.load(Ordering::SeqCst) {
                hide_window_reliably(&win);
                continue;
            }
            let was_vis = is_window_actually_visible(&win);
            if was_vis {
                any_visible = true;
                hide_window_reliably(&win);
            }
        }
    }
    any_visible
}

/// Waits for the OS desktop compositor to completely evict recently hidden PinShot windows
/// before reading screen pixels. On Windows this executes 2× `DwmFlush()` off the async worker
/// plus a short minimum settle floor so GPU/RDP drivers never capture mid-hide ghost frames.
pub async fn wait_for_compositor_after_hide(any_hidden: bool) {
    if !any_hidden {
        return;
    }
    let started = Instant::now();
    #[cfg(target_os = "windows")]
    {
        let _ = tauri::async_runtime::spawn_blocking(pinshot_platform::flush_dwm_composition).await;
        const MIN_SETTLE_MS: u64 = 75;
        let elapsed = started.elapsed();
        if elapsed < Duration::from_millis(MIN_SETTLE_MS) {
            tokio::time::sleep(Duration::from_millis(MIN_SETTLE_MS) - elapsed).await;
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = started;
        tokio::time::sleep(Duration::from_millis(80)).await;
    }
}

/// Creates an independent frameless always-on-top desktop pin window (`pin-*`).
pub fn open_pin_window(app: &AppHandle, meta: &PinWindowMeta) -> Result<WebviewWindow, String> {
    let exclude_self = app
        .try_state::<AppState>()
        .is_some_and(|s| s.should_exclude_self_during_recording());
    if let Some(existing) = app.get_webview_window(&meta.window_label) {
        if exclude_self {
            apply_window_capture_exclusion(&existing, true);
        }
        show_pin_window_if_allowed(app, &existing, &meta.window_label);
        return Ok(existing);
    }

    let url = format!("index.html?view=pin&pinId={}", meta.pin_id);
    let win = WebviewWindowBuilder::new(app, &meta.window_label, WebviewUrl::App(url.into()))
        .title(format!("瞬贴 PinShot · {}", meta.pin_id))
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(true)
        .shadow(true)
        .visible(false)
        .build()
        .map_err(|e| format!("failed to create pin window '{}': {e}", meta.window_label))?;

    disable_dwm_transitions(&win);
    apply_window_capture_exclusion(&win, exclude_self);
    let _ = win.set_size(PhysicalSize::new(meta.width.max(44), meta.height.max(32)));
    let _ = win.set_position(PhysicalPosition::new(meta.x, meta.y));
    if meta.click_through {
        let _ = win.set_ignore_cursor_events(true);
    }
    show_pin_window_if_allowed(app, &win, &meta.window_label);
    Ok(win)
}

/// Computes the top-left physical position that preserves a window's center when resizing
/// (e.g., 90°/270° rotation swapping width and height, or zooming) and optionally clamps it
/// within the target monitor's physical bounds so rotated pins never jump off-screen.
pub fn compute_centered_resized_position(
    old_x: i32,
    old_y: i32,
    old_w: u32,
    old_h: u32,
    new_w: u32,
    new_h: u32,
    monitor_bounds: Option<(i32, i32, u32, u32)>,
) -> (i32, i32) {
    let dw = (i64::from(new_w) - i64::from(old_w)) / 2;
    let dh = (i64::from(new_h) - i64::from(old_h)) / 2;
    let mut nx = (i64::from(old_x) - dw).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
    let mut ny = (i64::from(old_y) - dh).clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;

    if let Some((mx, my, mw, mh)) = monitor_bounds {
        let margin = 8i32;
        let max_x = mx
            .saturating_add(mw as i32)
            .saturating_sub(new_w as i32)
            .saturating_sub(margin)
            .max(mx.saturating_add(margin));
        let max_y = my
            .saturating_add(mh as i32)
            .saturating_sub(new_h as i32)
            .saturating_sub(margin)
            .max(my.saturating_add(margin));
        nx = nx.clamp(mx.saturating_add(margin), max_x);
        ny = ny.clamp(my.saturating_add(margin), max_y);
    }
    (nx, ny)
}

/// Clamps a saved `(anchor_x, anchor_y)` top-left pin anchor within `monitor_bounds` when
/// expanding back from collapsed (`220×44`) or thumbnail (`96×96`) mode so repeated collapse/expand
/// toggles have zero diagonal drift.
pub fn compute_pin_restore_position(
    anchor_x: i32,
    anchor_y: i32,
    target_w: u32,
    target_h: u32,
    monitor_bounds: Option<(i32, i32, u32, u32)>,
) -> (i32, i32) {
    let mut nx = anchor_x;
    let mut ny = anchor_y;
    if let Some((mx, my, mw, mh)) = monitor_bounds {
        let margin = 8i32;
        let max_x = mx
            .saturating_add(mw as i32)
            .saturating_sub(target_w as i32)
            .saturating_sub(margin)
            .max(mx.saturating_add(margin));
        let max_y = my
            .saturating_add(mh as i32)
            .saturating_sub(target_h as i32)
            .saturating_sub(margin)
            .max(my.saturating_add(margin));
        nx = nx.clamp(mx.saturating_add(margin), max_x);
        ny = ny.clamp(my.saturating_add(margin), max_y);
    }
    (nx, ny)
}

pub fn update_pin_window_geometry(
    app: &AppHandle,
    meta: &PinWindowMeta,
    was_compact: bool,
) -> Option<(i32, i32)> {
    let win = app.get_webview_window(&meta.window_label)?;
    let mut final_pos: Option<(i32, i32)> = win.outer_position().ok().map(|p| (p.x, p.y));
    if meta.collapsed {
        let _ = win.set_size(LogicalSize::new(220.0, 44.0));
    } else if meta.thumbnail_mode {
        let _ = win.set_size(LogicalSize::new(96.0, 96.0));
    } else {
        let target_w = meta.width.max(44);
        let target_h = meta.height.max(32);
        let old_pos = win.outer_position().ok();
        let old_size = win.outer_size().ok();
        let mon_bounds = win.current_monitor().ok().flatten().map(|m| {
            let p = m.position();
            let s = m.size();
            (p.x, p.y, s.width, s.height)
        });
        let _ = win.set_size(PhysicalSize::new(target_w, target_h));
        if was_compact {
            // Returning from collapsed/thumbnail bar: restore saved top-left anchor without recentering on 220x44!
            let (anchor_x, anchor_y) = old_pos.map_or((meta.x, meta.y), |p| (p.x, p.y));
            let (nx, ny) =
                compute_pin_restore_position(anchor_x, anchor_y, target_w, target_h, mon_bounds);
            let _ = win.set_position(PhysicalPosition::new(nx, ny));
            final_pos = Some((nx, ny));
        } else if let (Some(pos), Some(sz)) = (old_pos, old_size) {
            if sz.width != target_w || sz.height != target_h {
                let (nx, ny) = compute_centered_resized_position(
                    pos.x, pos.y, sz.width, sz.height, target_w, target_h, mon_bounds,
                );
                let _ = win.set_position(PhysicalPosition::new(nx, ny));
                final_pos = Some((nx, ny));
            }
        }
    }
    let _ = win.set_ignore_cursor_events(meta.click_through);
    let _ = app.emit("pin-updated", meta);
    final_pos
}

/// Moves a pin window by `(dx, dy)` physical pixels for pixel-accurate semi-transparent alignment.
pub fn nudge_pin_window_position(
    app: &AppHandle,
    window_label: &str,
    dx: i32,
    dy: i32,
) -> Option<(i32, i32)> {
    let win = app.get_webview_window(window_label)?;
    let pos = win.outer_position().ok()?;
    let nx = pos.x.saturating_add(dx);
    let ny = pos.y.saturating_add(dy);
    let _ = win.set_position(PhysicalPosition::new(nx, ny));
    Some((nx, ny))
}

/// Opens (or focuses) the frameless always-on-top quick clipboard palette (`Ctrl+Shift+V`).
pub fn open_clipboard_popup_window(app: &AppHandle) -> Result<(), String> {
    let exclude_self = app
        .try_state::<AppState>()
        .is_some_and(|s| s.should_exclude_self_during_recording());
    let (surface_bg, surface_theme) = resolve_surface_bg_and_theme(app, None);
    let win = if let Some(existing) = app.get_webview_window(WINDOW_CLIPBOARD_POPUP) {
        existing
    } else {
        WebviewWindowBuilder::new(
            app,
            WINDOW_CLIPBOARD_POPUP,
            WebviewUrl::App("index.html?view=clipboard".into()),
        )
        .title("瞬贴 PinShot 剪贴板")
        .inner_size(
            CLIPBOARD_POPUP_LOGICAL_WIDTH,
            CLIPBOARD_POPUP_LOGICAL_HEIGHT,
        )
        .decorations(false)
        .transparent(false)
        .background_color(surface_bg)
        .theme(surface_theme)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .shadow(true)
        .visible(false)
        .center()
        .build()
        .map_err(|e| format!("failed to create clipboard popup window: {e}"))?
    };

    disable_dwm_transitions(&win);
    apply_window_capture_exclusion(&win, exclude_self);

    let mut positioned = false;
    if let Some((cx, cy)) = pinshot_platform::get_cursor_position_physical() {
        if let Ok(monitors) = win.available_monitors() {
            if let Some(mon) = monitors.into_iter().find(|m| {
                let mp = m.position();
                let ms = m.size();
                cx >= mp.x
                    && cx < mp.x.saturating_add(ms.width as i32)
                    && cy >= mp.y
                    && cy < mp.y.saturating_add(ms.height as i32)
            }) {
                let scale = mon.scale_factor().max(0.5);
                let mp = mon.position();
                let ms = mon.size();
                let pw = (CLIPBOARD_POPUP_LOGICAL_WIDTH * scale).round() as i32;
                let ph = (CLIPBOARD_POPUP_LOGICAL_HEIGHT * scale).round() as i32;
                let margin = (24.0 * scale).round() as i32;
                let max_x =
                    mp.x.saturating_add(ms.width as i32)
                        .saturating_sub(pw.saturating_add(margin))
                        .max(mp.x.saturating_add(margin));
                let max_y =
                    mp.y.saturating_add(ms.height as i32)
                        .saturating_sub(ph.saturating_add(margin))
                        .max(mp.y.saturating_add(margin));
                let px = cx
                    .saturating_sub(pw / 2)
                    .clamp(mp.x.saturating_add(margin), max_x);
                let py = cy
                    .saturating_sub(ph / 4)
                    .clamp(mp.y.saturating_add(margin), max_y);
                let pos = PhysicalPosition::new(px, py);
                let _ = win.set_position(pos);
                let _ = win.set_size(LogicalSize::new(
                    CLIPBOARD_POPUP_LOGICAL_WIDTH,
                    CLIPBOARD_POPUP_LOGICAL_HEIGHT,
                ));
                let _ = win.set_position(pos);
                positioned = true;
            }
        }
    }
    if !positioned {
        let _ = win.center();
    }
    let _ = win.set_always_on_top(true);
    let _ = win.show();
    focus_window_foreground(&win);
    wake_webview_compositor(&win, true);
    let _ = app.emit("clipboard-popup-opened", true);
    Ok(())
}

pub fn hide_clipboard_popup_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(WINDOW_CLIPBOARD_POPUP) {
        let _ = win.hide();
    }
}

pub fn toggle_clipboard_popup_window(app: &AppHandle) -> Result<bool, String> {
    if let Some(win) = app.get_webview_window(WINDOW_CLIPBOARD_POPUP) {
        if win.is_visible().unwrap_or(false) {
            let _ = win.hide();
            return Ok(false);
        }
    }
    open_clipboard_popup_window(app)?;
    Ok(true)
}

/// Opens (or focuses) the opaque always-on-top Recording-Invisible Teleprompter window.
/// Always applies OS capture exclusion (`WDA_EXCLUDEFROMCAPTURE` / `NSWindowSharingNone`) so the
/// speaker can read scrolling talking points right next to the camera while the exported video stays 100% clean.
pub fn open_teleprompter_window(app: &AppHandle) -> Result<(), String> {
    let mut newly_created = false;
    let win = if let Some(existing) = app.get_webview_window(WINDOW_TELEPROMPTER) {
        existing
    } else {
        newly_created = true;
        WebviewWindowBuilder::new(
            app,
            WINDOW_TELEPROMPTER,
            WebviewUrl::App("index.html?view=teleprompter".into()),
        )
        .title("瞬贴 PinShot 录屏隐形提词器")
        .inner_size(TELEPROMPTER_LOGICAL_WIDTH, TELEPROMPTER_LOGICAL_HEIGHT)
        .decorations(false)
        .transparent(false)
        .background_color(HUD_DARK_BG)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(true)
        .shadow(true)
        .visible(false)
        .build()
        .map_err(|e| format!("failed to create teleprompter window: {e}"))?
    };

    // Place near top-center on initial creation (or if dragged completely off-monitor), preserving user placement across toggles.
    let needs_reposition = if newly_created {
        true
    } else if let (Ok(pos), Ok(monitors)) = (win.outer_position(), win.available_monitors()) {
        !monitors.iter().any(|m| {
            let mp = m.position();
            let ms = m.size();
            pos.x >= mp.x.saturating_sub(200)
                && pos.x <= mp.x.saturating_add(ms.width as i32)
                && pos.y >= mp.y.saturating_sub(80)
                && pos.y <= mp.y.saturating_add(ms.height as i32)
        })
    } else {
        false
    };
    if needs_reposition {
        if let Ok(Some(mon)) = win.current_monitor() {
            let mp = mon.position();
            let ms = mon.size();
            let scale = mon.scale_factor().max(0.5);
            let pw = (TELEPROMPTER_LOGICAL_WIDTH * scale).round() as i32;
            let px = mp.x + ((ms.width as i32 - pw) / 2).max(16);
            let py = mp.y + (36.0 * scale).round() as i32;
            let _ = win.set_position(PhysicalPosition::new(px, py));
        }
    }

    // Always exclude teleprompter from screen recordings & screenshots!
    apply_window_capture_exclusion(&win, true);
    let _ = win.set_always_on_top(true);
    let _ = win.show();
    focus_window_foreground(&win);
    wake_webview_compositor(&win, true);
    let _ = app.emit("teleprompter-updated", true);
    let _ = app.emit("teleprompter-visibility-changed", true);
    sync_recording_border_menu_state(app, None);
    Ok(())
}

pub fn hide_teleprompter_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(WINDOW_TELEPROMPTER) {
        let _ = win.hide();
    }
    let _ = app.emit("teleprompter-visibility-changed", false);
    sync_recording_border_menu_state(app, None);
}

pub fn toggle_teleprompter_window(app: &AppHandle) -> Result<bool, String> {
    if let Some(win) = app.get_webview_window(WINDOW_TELEPROMPTER) {
        if win.is_visible().unwrap_or(false) {
            let _ = win.hide();
            let _ = app.emit("teleprompter-visibility-changed", false);
            sync_recording_border_menu_state(app, None);
            return Ok(false);
        }
    }
    open_teleprompter_window(app)?;
    Ok(true)
}

pub fn set_pin_window_click_through(
    app: &AppHandle,
    window_label: &str,
    enabled: bool,
) -> Result<(), String> {
    if let Some(win) = app.get_webview_window(window_label) {
        win.set_ignore_cursor_events(enabled)
            .map_err(|e| format!("set_ignore_cursor_events({enabled}) failed: {e}"))?;
    }
    Ok(())
}

pub fn close_window_if_open(app: &AppHandle, label: &str) {
    if let Some(win) = app.get_webview_window(label) {
        let _ = win.close();
    }
}

#[allow(clippy::too_many_arguments)]
pub fn open_or_focus_tool_window(
    app: &AppHandle,
    label: &str,
    view_param: &str,
    title: &str,
    width: f64,
    height: f64,
    decorations: bool,
    always_on_top: bool,
    transparent: bool,
) -> Result<(), String> {
    let should_exclude = if label == WINDOW_SPLIT_DOCK {
        resolve_split_dock_capture_excluded(app)
    } else {
        is_capture_chrome_window(label)
            || app
                .try_state::<AppState>()
                .is_some_and(|s| s.should_exclude_self_during_recording())
    };
    if let Some(win) = app.get_webview_window(label) {
        if !is_dark_studio_window(label) && decorations && !transparent {
            apply_surface_theme_to_window(app, &win);
        }
        let _ = win.unminimize();
        let _ = win.show();
        #[cfg(target_os = "windows")]
        {
            let was_cloaked = cloaked_tool_windows_set()
                .lock()
                .map(|mut set| set.remove(label))
                .unwrap_or(false);
            if was_cloaked {
                if let Ok(hwnd) = win.hwnd() {
                    let _ = pinshot_platform::set_window_cloaked(hwnd.0 as isize, false);
                }
            }
        }
        if should_exclude {
            apply_window_capture_exclusion(&win, true);
        }
        let _ = win.set_always_on_top(always_on_top);
        focus_window_foreground(&win);
        wake_webview_compositor(&win, true);
        let _ = app.emit(&format!("{label}-updated"), true);
        return Ok(());
    }

    let (surface_bg, surface_theme) = resolve_surface_bg_and_theme(app, None);
    let url = format!("index.html?view={view_param}");
    let mut builder = WebviewWindowBuilder::new(app, label, WebviewUrl::App(url.into()))
        .title(title)
        .inner_size(width, height)
        .decorations(decorations)
        .transparent(transparent)
        .always_on_top(always_on_top)
        .skip_taskbar(!decorations)
        .resizable(decorations)
        .visible(false)
        .center();
    if label == WINDOW_VIDEO_PREVIEW {
        builder = builder
            .min_inner_size(760.0, 560.0)
            .background_color(HUD_DARK_BG)
            .theme(Some(Theme::Dark));
    } else if is_dark_studio_window(label) {
        builder = builder
            .background_color(STUDIO_DARK_BG)
            .theme(Some(Theme::Dark));
    } else if decorations && !transparent {
        builder = builder.background_color(surface_bg).theme(surface_theme);
        if matches!(label, WINDOW_MEDIA_PLAYER | WINDOW_PHOTO_EDITOR) {
            builder = builder.min_inner_size(860.0, 560.0);
        }
    }
    if !decorations {
        builder = builder
            .shadow(false)
            .background_color(HUD_DARK_BG)
            .focused(false);
    }
    let win = builder
        .build()
        .map_err(|e| format!("failed to open tool window '{label}': {e}"))?;
    disable_dwm_transitions(&win);
    if should_exclude {
        apply_window_capture_exclusion(&win, true);
    }
    // Keep newly built decorated tool windows hidden until the frontend completes its first
    // painted frame (`notify_window_ready`), backed by a 1200ms safety fallback so windows never
    // flash solid white or stall behind `main` on cold WebView2 boot.
    if decorations {
        if let Ok(mut pending) = pending_reveal_set().lock() {
            pending.insert(label.to_string());
        }
        #[cfg(target_os = "windows")]
        if let Ok(hwnd) = win.hwnd() {
            let hwnd_raw = hwnd.0 as isize;
            if pinshot_platform::set_window_cloaked(hwnd_raw, true) {
                if let Ok(mut set) = cloaked_tool_windows_set().lock() {
                    set.insert(label.to_string());
                }
                let _ = pinshot_platform::show_window_no_activate(hwnd_raw);
                wake_webview_compositor(&win, false);
            }
        }
        let app_fb = app.clone();
        let label_fb = label.to_string();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(1200)).await;
            notify_window_ready(&app_fb, &label_fb);
        });
    } else {
        let _ = win.show();
        wake_webview_compositor(&win, true);
    }

    let _ = app.emit(&format!("{label}-updated"), true);
    Ok(())
}

/// Pre-warms a hidden opaque dark recording control bar at startup so starting screen recording
/// never suffers a 600–1200ms Windows WebView2 cold-boot lag.
pub fn prewarm_recorder_bar_window(app: &AppHandle) -> Result<(), String> {
    if app.get_webview_window(WINDOW_RECORDER_BAR).is_some() {
        return Ok(());
    }
    let win = WebviewWindowBuilder::new(
        app,
        WINDOW_RECORDER_BAR,
        WebviewUrl::App("index.html?view=recorder".into()),
    )
    .title("瞬贴 PinShot 录屏控制栏")
    .inner_size(RECORDER_BAR_LOGICAL_WIDTH, RECORDER_BAR_LOGICAL_HEIGHT)
    .decorations(false)
    .transparent(false)
    .background_color(HUD_DARK_BG)
    .always_on_top(true)
    .skip_taskbar(true)
    .resizable(false)
    .shadow(false)
    .focused(false)
    .visible(false)
    .build()
    .map_err(|e| format!("failed to pre-warm recorder bar window: {e}"))?;
    apply_window_capture_exclusion(&win, true);
    Ok(())
}

/// Hides the recording control bar without destroying its pre-warmed WebView2 instance.
pub fn hide_recorder_bar_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(WINDOW_RECORDER_BAR) {
        let _ = win.hide();
    }
    sync_recording_border_menu_state(app, Some("mp4"));
}

/// Computes a physical `(x, y)` position for a horizontal recording HUD bar (`recorder-bar` or
/// `gif-bar`) on `display` that stays strictly OUTSIDE `avoid_region` whenever possible so it
/// never covers tabs, toolbars, or controls inside the user's selected recording area.
pub fn compute_recording_bar_position(
    display: &DisplayTargetInfo,
    bar_w_px: u32,
    bar_h_px: u32,
    avoid_region: Option<RectArea>,
) -> (i32, i32) {
    let scale = if display.scale_factor.is_finite() {
        display.scale_factor.clamp(0.5, 4.0)
    } else {
        1.0
    };
    let bw = i32::try_from(bar_w_px.max(200)).unwrap_or(540);
    let bh = i32::try_from(bar_h_px.max(40)).unwrap_or(56);
    let (mut rx, mut ry) = compute_recorder_bar_top_center(display, bar_w_px);
    let Some(reg) = avoid_region else {
        return (rx, ry);
    };

    let disp_left = display.x;
    let disp_top = display.y;
    let disp_right = disp_left.saturating_add(display.width_px as i32);
    let disp_bottom = disp_top.saturating_add(display.height_px as i32);
    let edge_pad = (12.0 * scale).round() as i32;
    let gap = (16.0 * scale).round() as i32;

    let reg_x0 = disp_left.saturating_add(reg.x);
    let reg_y0 = disp_top.saturating_add(reg.y);
    let reg_x1 = reg_x0.saturating_add(reg.width as i32);
    let reg_y1 = reg_y0.saturating_add(reg.height as i32);

    let overlaps = |cx: i32, cy: i32| -> bool {
        cx < reg_x1
            && cx.saturating_add(bw) > reg_x0
            && cy < reg_y1
            && cy.saturating_add(bh) > reg_y0
    };

    if !overlaps(rx, ry) {
        return (rx, ry);
    }

    let max_x = disp_right
        .saturating_sub(bw.saturating_add(edge_pad))
        .max(disp_left.saturating_add(edge_pad));
    let centered_on_region_x = reg_x0
        .saturating_add(((reg.width as i32) - bw) / 2)
        .clamp(disp_left.saturating_add(edge_pad), max_x);

    // (1) Strictly below the selected region
    let below_y = reg_y1.saturating_add(gap);
    if below_y.saturating_add(bh) <= disp_bottom.saturating_sub(edge_pad) {
        return (centered_on_region_x, below_y);
    }

    // (2) Strictly above the selected region
    let above_y = reg_y0.saturating_sub(gap).saturating_sub(bh);
    if above_y >= disp_top.saturating_add(edge_pad) {
        return (centered_on_region_x, above_y);
    }

    // (3) Fallback: bottom-center of display (away from top tabs/titlebars)
    rx = disp_left
        .saturating_add(((display.width_px as i32).saturating_sub(bw)) / 2)
        .clamp(disp_left.saturating_add(edge_pad), max_x);
    ry = disp_bottom
        .saturating_sub(bh)
        .saturating_sub((24.0 * scale).round() as i32)
        .max(disp_top.saturating_add(edge_pad));
    (rx, ry)
}

/// Opens or repositions the opaque dark recording control bar cleanly outside `avoid_region`
/// without stealing keyboard/mouse focus from the user's active desktop apps.
pub fn open_recorder_bar_on_display(
    app: &AppHandle,
    display: Option<&DisplayTargetInfo>,
    avoid_region: Option<RectArea>,
) -> Result<(), String> {
    if app.get_webview_window(WINDOW_RECORDER_BAR).is_none() {
        prewarm_recorder_bar_window(app)?;
    }
    let win = app
        .get_webview_window(WINDOW_RECORDER_BAR)
        .ok_or_else(|| "recorder bar window unavailable".to_string())?;

    if let Some(disp) = display {
        let scale = if disp.scale_factor.is_finite() {
            disp.scale_factor.clamp(0.5, 4.0)
        } else {
            1.0
        };
        let bar_w_px = (RECORDER_BAR_LOGICAL_WIDTH * scale).round().max(200.0) as u32;
        let bar_h_px = (RECORDER_BAR_LOGICAL_HEIGHT * scale).round().max(40.0) as u32;
        let (rx, ry) = compute_recording_bar_position(disp, bar_w_px, bar_h_px, avoid_region);
        let pos = PhysicalPosition::new(rx, ry);
        let _ = win.set_position(pos);
        let _ = win.set_size(LogicalSize::new(
            RECORDER_BAR_LOGICAL_WIDTH,
            RECORDER_BAR_LOGICAL_HEIGHT,
        ));
        let _ = win.set_position(pos);
    } else {
        let _ = win.center();
    }
    let _ = win.set_always_on_top(true);
    apply_window_capture_exclusion(&win, true);
    show_window_without_focus(&win);
    let _ = app.emit(&format!("{WINDOW_RECORDER_BAR}-updated"), true);
    sync_recording_border_menu_state(app, Some("mp4"));
    Ok(())
}

pub fn open_recorder_bar(app: &AppHandle) -> Result<(), String> {
    open_recorder_bar_on_display(app, None, None)
}

/// Pre-warms a hidden opaque dark GIF control bar at startup so starting GIF recording never
/// suffers WebView2 cold-boot lag while frames are already being captured.
pub fn prewarm_gif_bar_window(app: &AppHandle) -> Result<(), String> {
    if app.get_webview_window(WINDOW_GIF_BAR).is_some() {
        return Ok(());
    }
    let win = WebviewWindowBuilder::new(
        app,
        WINDOW_GIF_BAR,
        WebviewUrl::App("index.html?view=gif".into()),
    )
    .title("瞬贴 PinShot GIF 录制栏")
    .inner_size(GIF_BAR_LOGICAL_WIDTH, GIF_BAR_LOGICAL_HEIGHT)
    .decorations(false)
    .transparent(false)
    .background_color(HUD_DARK_BG)
    .always_on_top(true)
    .skip_taskbar(true)
    .resizable(false)
    .shadow(false)
    .focused(false)
    .visible(false)
    .build()
    .map_err(|e| format!("failed to pre-warm gif bar window: {e}"))?;
    apply_window_capture_exclusion(&win, true);
    Ok(())
}

/// Hides the GIF control bar without destroying its pre-warmed WebView2 instance.
pub fn hide_gif_bar_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(WINDOW_GIF_BAR) {
        let _ = win.hide();
    }
    sync_recording_border_menu_state(app, Some("gif"));
}

/// Opens or repositions the capture-excluded dark GIF control bar on `display`, preferring
/// top-center and shifting below `avoid_region` (or near bottom-center) when top-center overlaps
/// the active GIF capture region.
pub fn open_gif_bar_on_display(
    app: &AppHandle,
    display: Option<&DisplayTargetInfo>,
    avoid_region: Option<RectArea>,
) -> Result<(), String> {
    if app.get_webview_window(WINDOW_GIF_BAR).is_none() {
        prewarm_gif_bar_window(app)?;
    }
    let win = app
        .get_webview_window(WINDOW_GIF_BAR)
        .ok_or_else(|| "gif bar window unavailable".to_string())?;

    if let Some(disp) = display {
        let scale = if disp.scale_factor.is_finite() {
            disp.scale_factor.clamp(0.5, 4.0)
        } else {
            1.0
        };
        let bar_w_px = (GIF_BAR_LOGICAL_WIDTH * scale).round().max(200.0) as u32;
        let bar_h_px = (GIF_BAR_LOGICAL_HEIGHT * scale).round().max(40.0) as u32;
        let (rx, ry) = compute_recording_bar_position(disp, bar_w_px, bar_h_px, avoid_region);
        let pos = PhysicalPosition::new(rx, ry);
        let _ = win.set_position(pos);
        let _ = win.set_size(LogicalSize::new(
            GIF_BAR_LOGICAL_WIDTH,
            GIF_BAR_LOGICAL_HEIGHT,
        ));
        let _ = win.set_position(pos);
    } else {
        let _ = win.center();
    }
    let _ = win.set_always_on_top(true);
    apply_window_capture_exclusion(&win, true);
    show_window_without_focus(&win);
    let _ = app.emit(&format!("{WINDOW_GIF_BAR}-updated"), true);
    sync_recording_border_menu_state(app, Some("gif"));
    Ok(())
}

pub fn open_gif_bar(app: &AppHandle) -> Result<(), String> {
    open_gif_bar_on_display(app, None, None)
}

/// Opens or repositions the capture-excluded dark SOP auto-recording control bar at top-center.
pub fn open_sop_bar_window(
    app: &AppHandle,
    display: Option<&DisplayTargetInfo>,
) -> Result<(), String> {
    let win = if let Some(existing) = app.get_webview_window(WINDOW_SOP_BAR) {
        existing
    } else {
        let created = WebviewWindowBuilder::new(
            app,
            WINDOW_SOP_BAR,
            WebviewUrl::App("index.html?view=sop".into()),
        )
        .title("瞬贴 PinShot SOP 录制栏")
        .inner_size(SOP_BAR_LOGICAL_WIDTH, SOP_BAR_LOGICAL_HEIGHT)
        .decorations(false)
        .transparent(false)
        .background_color(HUD_DARK_BG)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .shadow(false)
        .focused(false)
        .visible(false)
        .build()
        .map_err(|e| format!("failed to open SOP recorder bar window: {e}"))?;
        apply_window_capture_exclusion(&created, true);
        created
    };

    if let Some(disp) = display {
        let scale = if disp.scale_factor.is_finite() {
            disp.scale_factor.clamp(0.5, 4.0)
        } else {
            1.0
        };
        let bar_w_px = (SOP_BAR_LOGICAL_WIDTH * scale).round().max(240.0) as u32;
        let (rx, ry) = compute_recorder_bar_top_center(disp, bar_w_px);
        let pos = PhysicalPosition::new(rx, ry);
        let _ = win.set_position(pos);
        let _ = win.set_size(LogicalSize::new(
            SOP_BAR_LOGICAL_WIDTH,
            SOP_BAR_LOGICAL_HEIGHT,
        ));
        let _ = win.set_position(pos);
    } else {
        let _ = win.center();
    }
    let _ = win.set_always_on_top(true);
    apply_window_capture_exclusion(&win, true);
    show_window_without_focus(&win);
    let _ = app.emit(&format!("{WINDOW_SOP_BAR}-updated"), true);
    Ok(())
}

pub fn close_sop_bar_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(WINDOW_SOP_BAR) {
        let _ = win.hide();
    }
}

/// Opens or repositions the frameless opaque Split-Screen Reference Dock window at physical `rect`,
/// returning its native Win32 `HWND` as `isize` on Windows (or `0` on other platforms).
/// When `apply_geometry_now` is `false` (Windows AppBar reservation path), native `SetWindowPos`
/// inside `apply_split_dock_work_area` positions and reveals the window in one atomic step so
/// width slider drags and edge switches never flicker.
pub fn open_or_position_split_dock_window(
    app: &AppHandle,
    rect: RectArea,
    exclude_from_capture: bool,
    apply_geometry_now: bool,
) -> Result<isize, String> {
    let (surface_bg, surface_theme) = resolve_surface_bg_and_theme(app, None);
    let win = if let Some(existing) = app.get_webview_window(WINDOW_SPLIT_DOCK) {
        existing
    } else {
        let created = WebviewWindowBuilder::new(
            app,
            WINDOW_SPLIT_DOCK,
            WebviewUrl::App("index.html?view=split-dock".into()),
        )
        .title("瞬贴 PinShot 分屏参考停靠栏")
        .inner_size(380.0, 760.0)
        .decorations(false)
        .transparent(false)
        .background_color(surface_bg)
        .theme(surface_theme)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .shadow(true)
        .focused(false)
        .visible(false)
        .build()
        .map_err(|e| format!("failed to open split-dock window: {e}"))?;
        disable_dwm_transitions(&created);
        apply_window_capture_exclusion(&created, exclude_from_capture);
        created
    };

    let _ = win.set_always_on_top(true);
    apply_window_capture_exclusion(&win, exclude_from_capture);
    if apply_geometry_now {
        if rect.width > 0 && rect.height > 0 {
            let pos = PhysicalPosition::new(rect.x, rect.y);
            let size = PhysicalSize::new(rect.width, rect.height);
            let _ = win.set_position(pos);
            let _ = win.set_size(size);
            let _ = win.set_position(pos);
        }
        let _ = win.show();
        wake_webview_compositor(&win, true);
    }

    #[cfg(target_os = "windows")]
    let hwnd_raw = win.hwnd().map(|h| h.0 as isize).unwrap_or(0);
    #[cfg(not(target_os = "windows"))]
    let hwnd_raw = 0_isize;

    Ok(hwnd_raw)
}

pub fn close_split_dock_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(WINDOW_SPLIT_DOCK) {
        let _ = win.hide();
    }
}

/// Opens or focuses the resizable Dual-Image Split & Curtain Compare Studio window.
pub fn open_split_compare_window(app: &AppHandle) -> Result<(), String> {
    open_or_focus_tool_window(
        app,
        WINDOW_SPLIT_COMPARE,
        "split-compare",
        "瞬贴 PinShot 双图分屏对比",
        1100.0,
        740.0,
        true,
        false,
        false,
    )
}

/// Returns `true` if physical screen coordinate `xy` falls inside any visible interactive
/// PinShot window (such as SOP bar, Split Dock, Teleprompter, Clipboard popup, Main, or non-
/// click-through Pin windows) so the SOP auto-recorder never records clicks on PinShot chrome.
pub fn is_cursor_on_visible_pinshot_window(app: &AppHandle, xy: (i32, i32)) -> bool {
    let (cx, cy) = xy;
    for (label, win) in app.webview_windows() {
        if matches!(label.as_str(), WINDOW_RECORDING_BORDER | WINDOW_TOAST) {
            continue;
        }
        if !win.is_visible().unwrap_or(false) {
            continue;
        }
        if label.starts_with("pin-") {
            let is_ct = app
                .try_state::<AppState>()
                .and_then(|st| {
                    st.pins.lock().ok().and_then(|pins| {
                        pins.iter()
                            .find(|p| p.window_label == label)
                            .map(|p| p.click_through)
                    })
                })
                .unwrap_or(false);
            if is_ct {
                continue;
            }
        }
        if let (Ok(pos), Ok(size)) = (win.outer_position(), win.outer_size()) {
            let right = pos.x.saturating_add(size.width as i32);
            let bottom = pos.y.saturating_add(size.height as i32);
            if cx >= pos.x && cx < right && cy >= pos.y && cy < bottom {
                return true;
            }
        }
    }
    false
}

pub fn open_scroll_hud(app: &AppHandle) -> Result<(), String> {
    let fallback = DisplayTargetInfo {
        display_id: 0,
        name: "Primary".to_string(),
        x: 0,
        y: 0,
        width_px: 1920,
        height_px: 1080,
        scale_factor: 1.0,
        is_default: true,
    };
    open_scroll_hud_for_region(
        app,
        RectArea {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        },
        &fallback,
        std::slice::from_ref(&fallback),
    )
}

pub fn compute_camera_bubble_logical_size(
    shape: CameraBubbleShape,
    size: CameraBubbleSize,
) -> (f64, f64) {
    match (shape, size) {
        (CameraBubbleShape::Circle, CameraBubbleSize::Small) => (164.0, 164.0),
        (CameraBubbleShape::Circle, CameraBubbleSize::Medium) => (216.0, 216.0),
        (CameraBubbleShape::Circle, CameraBubbleSize::Large) => (272.0, 272.0),
        (CameraBubbleShape::Rounded, CameraBubbleSize::Small) => (184.0, 184.0),
        (CameraBubbleShape::Rounded, CameraBubbleSize::Medium) => (236.0, 236.0),
        (CameraBubbleShape::Rounded, CameraBubbleSize::Large) => (296.0, 296.0),
        (CameraBubbleShape::Wide, CameraBubbleSize::Small) => (240.0, 152.0),
        (CameraBubbleShape::Wide, CameraBubbleSize::Medium) => (304.0, 188.0),
        (CameraBubbleShape::Wide, CameraBubbleSize::Large) => (372.0, 228.0),
    }
}

/// Opens or updates the always-on-top Webcam PiP Camera Bubble window snapped to the chosen corner.
/// By default (`exclude_from_capture: false`), the bubble is visible inside screen recordings;
/// toggling `exclude_from_capture: true` makes it invisible to OS capture APIs.
pub fn open_camera_bubble_window(
    app: &AppHandle,
    config: &CameraBubbleConfig,
    display: Option<&DisplayTargetInfo>,
) -> Result<(), String> {
    let (lw, lh) = compute_camera_bubble_logical_size(config.shape, config.size);
    let win = if let Some(existing) = app.get_webview_window(WINDOW_CAMERA_BUBBLE) {
        existing
    } else {
        let created = WebviewWindowBuilder::new(
            app,
            WINDOW_CAMERA_BUBBLE,
            WebviewUrl::App("index.html?view=camera-bubble".into()),
        )
        .title("瞬贴 PinShot 摄像头画中画")
        .inner_size(lw, lh)
        .decorations(false)
        .transparent(false)
        .background_color(HUD_DARK_BG)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .shadow(true)
        .focused(false)
        .visible(false)
        .build()
        .map_err(|e| format!("failed to open camera bubble window: {e}"))?;
        disable_dwm_transitions(&created);
        created
    };

    let _ = win.set_size(LogicalSize::new(lw, lh));
    if let Some(disp) = display {
        let scale = if disp.scale_factor.is_finite() {
            disp.scale_factor.clamp(0.5, 4.0)
        } else {
            1.0
        };
        let work = pinshot_platform::query_display_work_area(disp);
        let bw_px = (lw * scale).round() as i32;
        let bh_px = (lh * scale).round() as i32;
        let margin = (24.0 * scale).round() as i32;
        let (px, py) = match config.corner {
            CameraBubbleCorner::BottomLeft => (
                work.x + margin,
                work.y + (work.height as i32) - bh_px - margin,
            ),
            CameraBubbleCorner::BottomRight => (
                work.x + (work.width as i32) - bw_px - margin,
                work.y + (work.height as i32) - bh_px - margin,
            ),
            CameraBubbleCorner::TopLeft => (work.x + margin, work.y + margin),
            CameraBubbleCorner::TopRight => (
                work.x + (work.width as i32) - bw_px - margin,
                work.y + margin,
            ),
        };
        let pos = PhysicalPosition::new(px, py);
        let _ = win.set_position(pos);
        let _ = win.set_size(LogicalSize::new(lw, lh));
        let _ = win.set_position(pos);
    }

    let _ = win.set_always_on_top(true);
    apply_window_capture_exclusion(&win, config.exclude_from_capture);
    show_window_without_focus(&win);
    let _ = app.emit("camera-bubble-updated", config);
    sync_recording_border_menu_state(app, None);
    Ok(())
}

pub fn close_camera_bubble_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(WINDOW_CAMERA_BUBBLE) {
        let _ = win.hide();
    }
    sync_recording_border_menu_state(app, None);
}

pub fn open_video_preview_window(app: &AppHandle) -> Result<(), String> {
    open_or_focus_tool_window(
        app,
        WINDOW_VIDEO_PREVIEW,
        "video",
        "瞬贴 PinShot 演播室视频工作台",
        1220.0,
        780.0,
        true,
        false,
        false,
    )
}

pub fn open_photo_editor_window(app: &AppHandle) -> Result<(), String> {
    open_or_focus_tool_window(
        app,
        WINDOW_PHOTO_EDITOR,
        "photo-editor",
        "瞬贴 PinShot 极速看图 · 照片工作台",
        1280.0,
        840.0,
        true,
        false,
        false,
    )
}

pub fn open_media_player_window(app: &AppHandle) -> Result<(), String> {
    open_or_focus_tool_window(
        app,
        WINDOW_MEDIA_PLAYER,
        "media-player",
        "瞬贴 PinShot 全能影音",
        1320.0,
        840.0,
        true,
        false,
        false,
    )
}

pub fn open_ocr_result_window(app: &AppHandle) -> Result<(), String> {
    open_or_focus_tool_window(
        app,
        WINDOW_OCR_RESULT,
        "ocr",
        "瞬贴 PinShot 离线 OCR 识字",
        920.0,
        620.0,
        true,
        false,
        false,
    )
}

pub fn open_paywall_window(app: &AppHandle) -> Result<(), String> {
    open_or_focus_tool_window(
        app,
        WINDOW_PAYWALL,
        "paywall",
        "升级 瞬贴 PinShot Pro",
        800.0,
        620.0,
        true,
        true,
        false,
    )
}

pub fn is_main_window_visible(app: &AppHandle) -> bool {
    app.get_webview_window(WINDOW_MAIN)
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false)
}

pub fn is_overlay_window_visible(app: &AppHandle) -> bool {
    app.get_webview_window(WINDOW_OVERLAY)
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false)
}

fn encode_query_component(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for byte in raw.bytes() {
        let is_unreserved =
            byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~');
        if is_unreserved {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// Pre-warms a hidden transparent non-focusable corner toast window at startup so background
/// notifications appear immediately without cold-boot WebView listener races.
pub fn prewarm_toast_window(app: &AppHandle) -> Result<(), String> {
    if app.get_webview_window(WINDOW_TOAST).is_some() {
        return Ok(());
    }
    let win = WebviewWindowBuilder::new(
        app,
        WINDOW_TOAST,
        WebviewUrl::App("index.html?view=toast".into()),
    )
    .title("瞬贴 PinShot Toast")
    .inner_size(320.0, 76.0)
    .decorations(false)
    .transparent(!cfg!(target_os = "windows"))
    .background_color(HUD_DARK_BG)
    .always_on_top(true)
    .skip_taskbar(true)
    .resizable(false)
    .shadow(false)
    .focused(false)
    .focusable(false)
    .visible(false)
    .build()
    .map_err(|e| format!("failed to pre-warm toast window: {e}"))?;
    let _ = win.set_ignore_cursor_events(true);
    disable_dwm_transitions(&win);
    apply_window_capture_exclusion(&win, true);
    Ok(())
}

/// Shows a non-focus-stealing bottom-right desktop toast notification that auto-hides after 2.2s.
pub fn show_corner_toast(
    app: &AppHandle,
    generation: Arc<AtomicU64>,
    payload: &CornerToastPayload,
) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    if app
        .try_state::<AppState>()
        .is_some_and(|s| s.should_exclude_self_during_recording())
    {
        return Ok(());
    }

    let toast_w_logical = 320.0_f64;
    let toast_h_logical = 76.0_f64;

    let win = if let Some(existing) = app.get_webview_window(WINDOW_TOAST) {
        existing
    } else {
        // Encode initial payload into URL query params so cold-booted ToastView renders immediately
        // without missing the first 'toast-show' event before mount.
        let url = format!(
            "index.html?view=toast&title={}&subtitle={}&kind={}",
            encode_query_component(&payload.title),
            encode_query_component(&payload.subtitle),
            encode_query_component(&payload.kind),
        );
        let created = WebviewWindowBuilder::new(app, WINDOW_TOAST, WebviewUrl::App(url.into()))
            .title("瞬贴 PinShot Toast")
            .inner_size(toast_w_logical, toast_h_logical)
            .decorations(false)
            .transparent(!cfg!(target_os = "windows"))
            .background_color(HUD_DARK_BG)
            .always_on_top(true)
            .skip_taskbar(true)
            .resizable(false)
            .shadow(false)
            .focused(false)
            .focusable(false)
            .visible(false)
            .build()
            .map_err(|e| format!("failed to create toast window: {e}"))?;
        disable_dwm_transitions(&created);
        apply_window_capture_exclusion(&created, true);
        created
    };

    let _ = win.set_ignore_cursor_events(true);
    let _ = win.set_always_on_top(true);
    apply_window_capture_exclusion(&win, true);

    if let Ok(Some(monitor)) = win.primary_monitor() {
        let scale = monitor.scale_factor().max(0.5);
        let mon_pos = monitor.position();
        let mon_size = monitor.size();
        let toast_w_px = (toast_w_logical * scale).round() as i32;
        let toast_h_px = (toast_h_logical * scale).round() as i32;
        let margin_x = (20.0 * scale).round() as i32;
        let margin_y = (64.0 * scale).round() as i32;
        let x = mon_pos.x + (mon_size.width as i32) - toast_w_px - margin_x;
        let y = mon_pos.y + (mon_size.height as i32) - toast_h_px - margin_y;
        let _ = win.set_position(PhysicalPosition::new(x, y));
    }

    show_window_without_focus(&win);
    let _ = app.emit("toast-show", payload);

    let seq = generation.fetch_add(1, Ordering::SeqCst).wrapping_add(1);
    let app_clone = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(2200)).await;
        if generation.load(Ordering::SeqCst) == seq {
            if let Some(w) = app_clone.get_webview_window(WINDOW_TOAST) {
                let _ = w.hide();
            }
        }
    });
    Ok(())
}

/// Displays a subtle corner toast when background tray actions complete while `main` is hidden.
pub fn maybe_show_tray_toast(
    app: &AppHandle,
    state: &AppState,
    title: &str,
    subtitle: &str,
    kind: &str,
) {
    #[cfg(target_os = "windows")]
    if state.should_exclude_self_during_recording() {
        return;
    }

    let enabled = state
        .settings
        .lock()
        .map(|s| s.show_corner_toast)
        .unwrap_or(true);
    // Warnings (a failed upload, sync or export) are shown even while the main window is open:
    // the action usually ran from a hotkey, the tray or the capture overlay, where nothing else
    // would tell the user it did not work.
    if !enabled || (kind != "warning" && is_main_window_visible(app)) {
        return;
    }
    let payload = CornerToastPayload {
        title: title.to_string(),
        subtitle: subtitle.to_string(),
        kind: kind.to_string(),
    };
    let _ = show_corner_toast(app, Arc::clone(&state.toast_generation), &payload);
}

/// Always shows a corner toast for the result of an action the user just started from a window
/// that has already closed (e.g. "upload" in the capture overlay), regardless of whether the
/// main window is visible or the passive-toast preference is off.
pub fn show_action_result_toast(
    app: &AppHandle,
    state: &AppState,
    title: &str,
    subtitle: &str,
    kind: &str,
) {
    #[cfg(target_os = "windows")]
    if state.should_exclude_self_during_recording() {
        return;
    }
    let payload = CornerToastPayload {
        title: title.to_string(),
        subtitle: subtitle.chars().take(120).collect(),
        kind: kind.to_string(),
    };
    let _ = show_corner_toast(app, Arc::clone(&state.toast_generation), &payload);
}

/// Opens or updates the interactive corner Quick Access preview card without stealing focus
/// from the user's active editor, browser, or chat window.
pub fn open_quick_access_window(
    app: &AppHandle,
    corner: QuickAccessCorner,
) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    if let Some(state) = app.try_state::<AppState>() {
        if state.should_exclude_self_during_recording() {
            return Ok(());
        }
    }

    let card_w_logical = 336.0_f64;
    let card_h_logical = 286.0_f64;

    let win = if let Some(existing) = app.get_webview_window(WINDOW_QUICK_ACCESS) {
        existing
    } else {
        let created = WebviewWindowBuilder::new(
            app,
            WINDOW_QUICK_ACCESS,
            WebviewUrl::App("index.html?view=quick-access".into()),
        )
        .title("瞬贴 PinShot 快速访问")
        .inner_size(card_w_logical, card_h_logical)
        .decorations(false)
        .transparent(!cfg!(target_os = "windows"))
        .background_color(HUD_DARK_BG)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .shadow(true)
        .focused(false)
        .visible(false)
        .build()
        .map_err(|e| format!("failed to create quick-access window: {e}"))?;
        disable_dwm_transitions(&created);
        apply_window_capture_exclusion(&created, true);
        created
    };

    let _ = win.set_always_on_top(true);
    let _ = win.set_size(LogicalSize::new(card_w_logical, card_h_logical));
    apply_window_capture_exclusion(&win, true);

    if let Ok(Some(monitor)) = win.primary_monitor() {
        let scale = monitor.scale_factor().max(0.5);
        let mon_pos = monitor.position();
        let mon_size = monitor.size();
        let w_px = (card_w_logical * scale).round() as i32;
        let h_px = (card_h_logical * scale).round() as i32;
        let margin_x = (20.0 * scale).round() as i32;
        let margin_bottom = (58.0 * scale).round() as i32;
        let margin_top = (28.0 * scale).round() as i32;
        let (x, y) = match corner {
            QuickAccessCorner::BottomLeft => (
                mon_pos.x + margin_x,
                mon_pos.y + (mon_size.height as i32) - h_px - margin_bottom,
            ),
            QuickAccessCorner::BottomRight => (
                mon_pos.x + (mon_size.width as i32) - w_px - margin_x,
                mon_pos.y + (mon_size.height as i32) - h_px - margin_bottom,
            ),
            QuickAccessCorner::TopLeft => (mon_pos.x + margin_x, mon_pos.y + margin_top),
            QuickAccessCorner::TopRight => (
                mon_pos.x + (mon_size.width as i32) - w_px - margin_x,
                mon_pos.y + margin_top,
            ),
        };
        let _ = win.set_position(PhysicalPosition::new(x, y));
    }

    show_window_without_focus(&win);
    Ok(())
}

pub fn hide_quick_access_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(WINDOW_QUICK_ACCESS) {
        let _ = win.hide();
    }
}

/// Opens or reveals the fullscreen transparent click-through Live Recording Assist overlay
/// (`live-assist`) used to show keystrokes, mouse click ripples, and live screen drawings.
/// Deliberately NOT capture-excluded so presenter annotations appear inside recorded videos.
pub fn open_live_assist_window(app: &AppHandle) -> Result<(), String> {
    let win = if let Some(existing) = app.get_webview_window(WINDOW_LIVE_ASSIST) {
        existing
    } else {
        let created = WebviewWindowBuilder::new(
            app,
            WINDOW_LIVE_ASSIST,
            WebviewUrl::App("index.html?view=live-assist".into()),
        )
        .title("瞬贴 PinShot 录屏实时辅助层")
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .shadow(false)
        .focused(false)
        .visible(false)
        .build()
        .map_err(|e| format!("failed to create live-assist window: {e}"))?;
        disable_dwm_transitions(&created);
        let _ = created.set_ignore_cursor_events(true);
        created
    };

    if let Ok(Some(monitor)) = win.primary_monitor() {
        let pos = monitor.position();
        let size = monitor.size();
        let _ = win.set_position(PhysicalPosition::new(pos.x, pos.y));
        let _ = win.set_size(PhysicalSize::new(size.width, size.height));
    }
    let _ = win.set_always_on_top(true);
    show_window_without_focus(&win);
    Ok(())
}

/// Opens or focuses the standalone resizable desktop Annotation & Beautify Studio window.
pub fn open_annotator_window(app: &AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window(WINDOW_ANNOTATOR) {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        return Ok(());
    }
    let created = WebviewWindowBuilder::new(
        app,
        WINDOW_ANNOTATOR,
        WebviewUrl::App("index.html?view=annotator".into()),
    )
    .title("瞬贴 PinShot 独立标注与美化工作台")
    .inner_size(1180.0, 780.0)
    .min_inner_size(760.0, 520.0)
    .resizable(true)
    .decorations(true)
    .center()
    .build()
    .map_err(|e| format!("failed to create annotator window: {e}"))?;
    let _ = created.show();
    let _ = created.set_focus();
    Ok(())
}

/// Maps `(mode, paused)` to a crisp exterior border RGB hex color for the native Win32 hollow border.
pub fn recording_border_color_rgb(mode: &str, paused: bool) -> u32 {
    if paused {
        return 0xF59E0B;
    }
    match mode {
        "gif" => 0x0EA5E9,
        "scroll" => 0x38BDF8,
        _ => 0xEF4444,
    }
}

/// Pre-warms a hidden click-through transparent exterior recording border window at startup
/// on platforms that use the WebView fallback; on Windows the native hollow `SetWindowRgn` border
/// requires zero WebView2 processes and creates lazily in <1ms.
pub fn prewarm_recording_border_window(app: &AppHandle) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let _ = app;
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        if app.get_webview_window(WINDOW_RECORDING_BORDER).is_some() {
            return Ok(());
        }
        let win = WebviewWindowBuilder::new(
            app,
            WINDOW_RECORDING_BORDER,
            WebviewUrl::App("index.html?view=recording-border&mode=mp4&paused=false".into()),
        )
        .title("瞬贴 PinShot 录制区域边框")
        .inner_size(320.0, 200.0)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .shadow(false)
        .focused(false)
        .focusable(false)
        .visible(false)
        .build()
        .map_err(|e| format!("failed to pre-warm recording border window: {e}"))?;
        let _ = win.set_ignore_cursor_events(true);
        apply_window_capture_exclusion(&win, true);
        Ok(())
    }
}

/// Shows a non-focusable, click-through exterior recording frame strictly outside the
/// captured region so recorded MP4/GIF pixels are never contaminated by the border stroke.
///
/// On Windows, uses a pure native Win32 hollow-region (`SetWindowRgn(RGN_DIFF)`) window with
/// ZERO WebView2 interior pixels and native `WDA_EXCLUDEFROMCAPTURE` — permanently eliminating
/// the WebView2 `WS_EX_LAYERED` black-box bug and guaranteeing 100% unobstructed desktop operation.
pub fn show_recording_border(
    app: &AppHandle,
    display_origin_x: i32,
    display_origin_y: i32,
    region: RectArea,
    scale_factor: f64,
    mode: &str,
) -> Result<(), String> {
    let outset_px =
        compute_exterior_border_outset_px(RECORDING_BORDER_LOGICAL_OUTSET_PX, scale_factor);
    let (wx, wy, ww, wh) =
        compute_exterior_border_window_rect(region, display_origin_x, display_origin_y, outset_px);

    // Strictly exterior stroke thickness (leaves >=1px buffer outside recorded interior pixels).
    let stroke_px = outset_px.saturating_sub(1).max(3);
    let color_rgb = recording_border_color_rgb(mode, false);
    sync_recording_border_menu_state(app, Some(mode));
    if pinshot_platform::show_native_recording_border(wx, wy, ww, wh, stroke_px, color_rgb) {
        if let Some(legacy_win) = app.get_webview_window(WINDOW_RECORDING_BORDER) {
            let _ = legacy_win.hide();
        }
        return Ok(());
    }

    let win = if let Some(existing) = app.get_webview_window(WINDOW_RECORDING_BORDER) {
        existing
    } else {
        let url = format!(
            "index.html?view=recording-border&mode={}&paused=false",
            encode_query_component(mode)
        );
        let created =
            WebviewWindowBuilder::new(app, WINDOW_RECORDING_BORDER, WebviewUrl::App(url.into()))
                .title("瞬贴 PinShot 录制区域边框")
                .decorations(false)
                .transparent(true)
                .always_on_top(true)
                .skip_taskbar(true)
                .resizable(false)
                .shadow(false)
                .focused(false)
                .focusable(false)
                .visible(false)
                .build()
                .map_err(|e| format!("failed to create recording border window: {e}"))?;
        apply_window_capture_exclusion(&created, true);
        created
    };

    let target_pos = PhysicalPosition::new(wx, wy);
    let target_size = PhysicalSize::new(ww, wh);
    let _ = win.set_ignore_cursor_events(true);
    let _ = win.set_position(target_pos);
    let _ = win.set_size(target_size);
    // Double-apply position & size to neutralize mixed-DPI drift/shrinkage.
    let _ = win.set_position(target_pos);
    let _ = win.set_size(target_size);
    let _ = win.set_always_on_top(true);
    apply_window_capture_exclusion(&win, true);
    show_window_without_focus(&win);

    let payload = RecordingBorderPayload {
        active: true,
        paused: false,
        mode: mode.to_string(),
        width: region.width.max(32),
        height: region.height.max(32),
        border_px: RECORDING_BORDER_LOGICAL_OUTSET_PX.saturating_sub(1).max(2),
    };
    let _ = app.emit("recording-border-updated", &payload);
    Ok(())
}

pub fn set_recording_border_paused(app: &AppHandle, paused: bool, mode: &str) {
    let color_rgb = recording_border_color_rgb(mode, paused);
    sync_recording_border_menu_state(app, Some(mode));
    if pinshot_platform::update_native_recording_border_color(color_rgb) {
        return;
    }
    if app.get_webview_window(WINDOW_RECORDING_BORDER).is_none() {
        return;
    }
    let payload = RecordingBorderPayload {
        active: true,
        paused,
        mode: mode.to_string(),
        width: 0,
        height: 0,
        border_px: RECORDING_BORDER_LOGICAL_OUTSET_PX.saturating_sub(1).max(2),
    };
    let _ = app.emit("recording-border-updated", &payload);
}

pub fn hide_recording_border(app: &AppHandle) {
    let _ = pinshot_platform::hide_native_recording_border();
    if let Some(win) = app.get_webview_window(WINDOW_RECORDING_BORDER) {
        let _ = win.hide();
    }
    let payload = RecordingBorderPayload {
        active: false,
        paused: false,
        mode: String::new(),
        width: 0,
        height: 0,
        border_px: RECORDING_BORDER_LOGICAL_OUTSET_PX.saturating_sub(1).max(2),
    };
    let _ = app.emit("recording-border-updated", &payload);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exterior_border_window_rect_never_overlaps_recorded_interior_pixels() {
        // Primary display @ 1.0x
        let region = RectArea {
            x: 100,
            y: 200,
            width: 640,
            height: 360,
        };
        let outset_1x = compute_exterior_border_outset_px(RECORDING_BORDER_LOGICAL_OUTSET_PX, 1.0);
        assert_eq!(outset_1x, 5);
        let (wx, wy, ww, wh) = compute_exterior_border_window_rect(region, 0, 0, outset_1x);
        assert_eq!((wx, wy, ww, wh), (95, 195, 650, 370));
        // Interior starts strictly inside exterior by outset_1x on all 4 sides
        assert_eq!(wx + (outset_1x as i32), region.x);
        assert_eq!(wy + (outset_1x as i32), region.y);
        assert_eq!(
            wx + (ww as i32) - (outset_1x as i32),
            region.x + (region.width as i32)
        );
        assert_eq!(
            wy + (wh as i32) - (outset_1x as i32),
            region.y + (region.height as i32)
        );

        // Negative secondary Retina display (-1920, -1080) @ 2.0x
        let outset_2x = compute_exterior_border_outset_px(RECORDING_BORDER_LOGICAL_OUTSET_PX, 2.0);
        assert_eq!(outset_2x, 10);
        let (nx, ny, nw, nh) = compute_exterior_border_window_rect(region, -1920, -1080, outset_2x);
        assert_eq!(nx, -1830);
        assert_eq!(ny, -890);
        assert_eq!(nw, 660);
        assert_eq!(nh, 380);
        assert_eq!(nx + (outset_2x as i32), -1920 + region.x);
        assert_eq!(ny + (outset_2x as i32), -1080 + region.y);
    }

    #[test]
    fn scroll_hud_position_stays_strictly_outside_region_and_uses_other_monitor_when_full() {
        let primary = DisplayTargetInfo {
            display_id: 1,
            name: "Primary".to_string(),
            x: 0,
            y: 0,
            width_px: 1920,
            height_px: 1080,
            scale_factor: 1.0,
            is_default: true,
        };
        let secondary = DisplayTargetInfo {
            display_id: 2,
            name: "Secondary".to_string(),
            x: 1920,
            y: 0,
            width_px: 2560,
            height_px: 1440,
            scale_factor: 1.25,
            is_default: false,
        };
        let displays = vec![primary.clone(), secondary.clone()];

        // (1) Left-half region -> HUD placed strictly to the right (+16px)
        let left_reg = RectArea {
            x: 100,
            y: 120,
            width: 800,
            height: 700,
        };
        let (rx, ry) = compute_scroll_hud_position(left_reg, &primary, &displays, 360, 340);
        assert_eq!(rx, 100 + 800 + 16);
        assert_eq!(ry, 120);

        // (2) Right-half region -> HUD placed strictly to the left (-16px)
        let right_reg = RectArea {
            x: 900,
            y: 150,
            width: 980,
            height: 700,
        };
        let (lx, ly) = compute_scroll_hud_position(right_reg, &primary, &displays, 360, 340);
        assert_eq!(lx, 900 - 16 - 360);
        assert_eq!(ly, 150);

        // (3) Wide strip at top -> HUD placed strictly below (+16px)
        let top_strip = RectArea {
            x: 40,
            y: 40,
            width: 1840,
            height: 400,
        };
        let (bx, by) = compute_scroll_hud_position(top_strip, &primary, &displays, 360, 340);
        assert_eq!(bx, 40);
        assert_eq!(by, 40 + 400 + 16);

        // (4) Fullscreen region on Primary in 2-monitor setup -> placed on Secondary (ZERO overlap!)
        let full_reg = RectArea {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        let (ox, oy) = compute_scroll_hud_position(full_reg, &primary, &displays, 360, 340);
        assert!(ox >= secondary.x && ox < secondary.x + secondary.width_px as i32);
        assert_eq!(oy, secondary.y + 32);

        // (5) Single-monitor fullscreen fallback -> bottom-right inside primary
        let (fx, fy) = compute_scroll_hud_position(
            full_reg,
            &primary,
            std::slice::from_ref(&primary),
            360,
            340,
        );
        assert_eq!(fx, 1920 - 360 - 16);
        assert_eq!(fy, 1080 - 340 - 16);

        // Recorder bar top-center placement on secondary monitor
        let (rcx, rcy) = compute_recorder_bar_top_center(&secondary, 675);
        assert_eq!(rcx, 1920 + (2560 - 675) / 2);
        assert_eq!(rcy, 25);
    }

    #[test]
    fn capture_chrome_window_classifier_identifies_recording_hud_windows() {
        for chrome in [
            WINDOW_RECORDER_BAR,
            WINDOW_GIF_BAR,
            WINDOW_SCROLL_HUD,
            WINDOW_RECORDING_BORDER,
            WINDOW_TOAST,
            WINDOW_TELEPROMPTER,
        ] {
            assert!(
                is_capture_chrome_window(chrome),
                "expected '{chrome}' to be classified as capture chrome"
            );
        }
        for normal in [
            WINDOW_MAIN,
            WINDOW_OVERLAY,
            WINDOW_VIDEO_PREVIEW,
            WINDOW_OCR_RESULT,
            WINDOW_PAYWALL,
            "pin-abc123",
            "",
        ] {
            assert!(
                !is_capture_chrome_window(normal),
                "expected '{normal}' NOT to be classified as capture chrome"
            );
        }
        assert!((RECORDER_BAR_LOGICAL_HEIGHT - 56.0).abs() < f64::EPSILON);
    }

    #[test]
    fn transparent_webview_window_classifier_protects_windows_dwm_alpha() {
        for transparent in [
            WINDOW_RECORDING_BORDER,
            WINDOW_OVERLAY,
            WINDOW_TOAST,
            "pin-abc",
            "pin-0123456789",
        ] {
            assert!(
                is_transparent_webview_window(transparent),
                "expected '{transparent}' to be classified as transparent WebView2 window"
            );
        }
        for opaque in [
            WINDOW_RECORDER_BAR,
            WINDOW_GIF_BAR,
            WINDOW_SCROLL_HUD,
            WINDOW_MAIN,
            WINDOW_VIDEO_PREVIEW,
            WINDOW_OCR_RESULT,
            WINDOW_PAYWALL,
            WINDOW_CLIPBOARD_POPUP,
            WINDOW_TELEPROMPTER,
            WINDOW_SOP_BAR,
            WINDOW_SPLIT_DOCK,
            WINDOW_SPLIT_COMPARE,
            WINDOW_PHOTO_EDITOR,
            "",
        ] {
            assert!(
                !is_transparent_webview_window(opaque),
                "expected '{opaque}' to be classified as opaque window safe for WDA_EXCLUDEFROMCAPTURE"
            );
        }
    }

    #[test]
    fn fullscreen_capture_region_detector_skips_exterior_border_on_full_monitor() {
        let fhd = DisplayTargetInfo {
            display_id: 1,
            name: "1080p".to_string(),
            x: 0,
            y: 0,
            width_px: 1920,
            height_px: 1080,
            scale_factor: 1.0,
            is_default: true,
        };
        let qhd = DisplayTargetInfo {
            display_id: 2,
            name: "1440p".to_string(),
            x: 1920,
            y: 0,
            width_px: 2560,
            height_px: 1440,
            scale_factor: 1.25,
            is_default: false,
        };

        assert!(is_fullscreen_capture_region(
            RectArea {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            &fhd,
        ));
        assert!(is_fullscreen_capture_region(
            RectArea {
                x: 0,
                y: 0,
                width: 2560,
                height: 1440,
            },
            &qhd,
        ));
        assert!(is_fullscreen_capture_region(
            RectArea {
                x: 2,
                y: 2,
                width: 1916,
                height: 1076,
            },
            &fhd,
        ));
        assert!(!is_fullscreen_capture_region(
            RectArea {
                x: 100,
                y: 100,
                width: 800,
                height: 600,
            },
            &fhd,
        ));
        assert!(!is_fullscreen_capture_region(
            RectArea {
                x: 0,
                y: 0,
                width: 1280,
                height: 720,
            },
            &qhd,
        ));
    }

    #[test]
    fn centered_resized_position_keeps_center_and_clamps_to_monitor() {
        assert_eq!(
            compute_centered_resized_position(
                400,
                400,
                600,
                200,
                200,
                600,
                Some((0, 0, 1920, 1080))
            ),
            (600, 200)
        );
        assert_eq!(
            compute_centered_resized_position(
                400,
                20,
                600,
                200,
                200,
                600,
                Some((0, 0, 1920, 1080))
            ),
            (600, 8)
        );
    }

    #[test]
    fn pin_collapse_expand_restore_position_has_zero_drift_across_cycles() {
        let mon = Some((0, 0, 1920, 1080));
        let mut x = 420;
        let mut y = 260;
        for _ in 0..10 {
            let (rx, ry) = compute_pin_restore_position(x, y, 600, 400, mon);
            x = rx;
            y = ry;
        }
        assert_eq!((x, y), (420, 260));
    }

    #[test]
    fn recording_bar_avoids_selected_region_and_border_colors_match_modes() {
        let mon = DisplayTargetInfo {
            display_id: 1,
            name: "Primary".to_string(),
            x: 0,
            y: 0,
            width_px: 1920,
            height_px: 1080,
            scale_factor: 1.0,
            is_default: true,
        };
        // Region at top overlaps top-center -> bar moves strictly below region
        let top_reg = RectArea {
            x: 400,
            y: 10,
            width: 1000,
            height: 400,
        };
        let (_, by) = compute_recording_bar_position(&mon, 652, 56, Some(top_reg));
        assert!(by >= top_reg.y + top_reg.height as i32);

        // Region at bottom does not overlap top-center -> bar stays at top-center
        let bot_reg = RectArea {
            x: 400,
            y: 500,
            width: 1000,
            height: 500,
        };
        let (_, ty) = compute_recording_bar_position(&mon, 652, 56, Some(bot_reg));
        assert!(ty + 56 <= bot_reg.y);

        assert_eq!(recording_border_color_rgb("mp4", false), 0xEF4444);
        assert_eq!(recording_border_color_rgb("gif", false), 0x0EA5E9);
        assert_eq!(recording_border_color_rgb("scroll", false), 0x38BDF8);
        assert_eq!(recording_border_color_rgb("mp4", true), 0xF59E0B);
    }

    #[test]
    fn windows_main_reveal_always_syncs_tao_visibility_before_uncloak() {
        let src = include_str!("windows.rs");
        let start = src
            .find("fn show_main_window_impl(")
            .expect("show_main_window_impl must exist");
        let tail = &src[start..];
        let end = tail
            .find("pub fn is_window_actually_visible(")
            .expect("is_window_actually_visible must follow show_main_window_impl");
        let body = &tail[..end];
        assert!(
            !body.contains("if !was_cloaked"),
            "show_main_window_impl must NEVER skip win.show() when was_cloaked is true (causes Windows close button no-op)"
        );
        let show_pos = body
            .find("let _ = win.show();")
            .expect("show_main_window_impl must unconditionally call win.show()");
        let uncloak_pos = body
            .find("set_window_cloaked(hwnd.0 as isize, false)")
            .expect("show_main_window_impl must uncloak main window");
        assert!(
            show_pos < uncloak_pos,
            "win.show() must execute before DWMWA_CLOAK uncloak so Tao visibility stays synced with zero flash"
        );
    }
}
