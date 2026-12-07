use pinshot_core::{CaptureSessionData, DisplayTargetInfo, PinWindowMeta};
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, PhysicalSize, WebviewUrl,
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

/// Pre-warms a hidden transparent always-on-top fullscreen capture overlay window at startup
/// so pressing the screenshot hotkey activates in <40ms without WebView cold-boot lag.
pub fn prewarm_overlay_window(app: &AppHandle) -> Result<(), String> {
    if app.get_webview_window(WINDOW_OVERLAY).is_some() {
        return Ok(());
    }
    WebviewWindowBuilder::new(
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
    // Re-apply position after size change to neutralize Windows mixed-DPI WM_DPICHANGED drift.
    let _ = win.set_position(target_pos);
    let _ = win.set_always_on_top(true);
    let _ = win.show();
    let _ = win.set_focus();
    let _ = app.emit("capture-session-updated", session);
    Ok(())
}

pub fn hide_overlay_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(WINDOW_OVERLAY) {
        let _ = win.hide();
    }
    let _ = app.emit("capture-session-cleared", true);
}

pub fn show_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(WINDOW_MAIN) {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
}

pub fn hide_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(WINDOW_MAIN) {
        let _ = win.hide();
    }
}

/// Creates an independent frameless always-on-top desktop pin window (`pin-*`).
pub fn open_pin_window(app: &AppHandle, meta: &PinWindowMeta) -> Result<WebviewWindow, String> {
    if let Some(existing) = app.get_webview_window(&meta.window_label) {
        let _ = existing.show();
        let _ = existing.set_always_on_top(true);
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

    let _ = win.set_size(PhysicalSize::new(meta.width.max(80), meta.height.max(60)));
    let _ = win.set_position(PhysicalPosition::new(meta.x, meta.y));
    if meta.click_through {
        let _ = win.set_ignore_cursor_events(true);
    }
    let _ = win.show();
    Ok(win)
}

pub fn update_pin_window_geometry(app: &AppHandle, meta: &PinWindowMeta) {
    if let Some(win) = app.get_webview_window(&meta.window_label) {
        if meta.collapsed {
            let _ = win.set_size(LogicalSize::new(220.0, 44.0));
        } else {
            let _ = win.set_size(PhysicalSize::new(meta.width.max(80), meta.height.max(60)));
        }
        let _ = win.set_ignore_cursor_events(meta.click_through);
        let _ = app.emit("pin-updated", meta);
    }
}

pub fn set_pin_window_click_through(app: &AppHandle, window_label: &str, enabled: bool) -> Result<(), String> {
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
    if let Some(win) = app.get_webview_window(label) {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_always_on_top(always_on_top);
        let _ = win.set_focus();
        let _ = app.emit(&format!("{label}-updated"), true);
        return Ok(());
    }

    let url = format!("index.html?view={view_param}");
    WebviewWindowBuilder::new(app, label, WebviewUrl::App(url.into()))
        .title(title)
        .inner_size(width, height)
        .decorations(decorations)
        .transparent(transparent)
        .always_on_top(always_on_top)
        .skip_taskbar(!decorations)
        .resizable(decorations)
        .center()
        .build()
        .map_err(|e| format!("failed to open tool window '{label}': {e}"))?;

    let _ = app.emit(&format!("{label}-updated"), true);
    Ok(())
}

pub fn open_recorder_bar(app: &AppHandle) -> Result<(), String> {
    open_or_focus_tool_window(
        app,
        WINDOW_RECORDER_BAR,
        "recorder",
        "瞬贴 PinShot 录屏控制栏",
        480.0,
        72.0,
        false,
        true,
        true,
    )
}

pub fn open_gif_bar(app: &AppHandle) -> Result<(), String> {
    open_or_focus_tool_window(
        app,
        WINDOW_GIF_BAR,
        "gif",
        "瞬贴 PinShot GIF 录制栏",
        430.0,
        72.0,
        false,
        true,
        true,
    )
}

pub fn open_scroll_hud(app: &AppHandle) -> Result<(), String> {
    open_or_focus_tool_window(
        app,
        WINDOW_SCROLL_HUD,
        "scroll",
        "瞬贴 PinShot 滚动长截图",
        460.0,
        380.0,
        false,
        true,
        true,
    )
}

pub fn open_video_preview_window(app: &AppHandle) -> Result<(), String> {
    open_or_focus_tool_window(
        app,
        WINDOW_VIDEO_PREVIEW,
        "video",
        "瞬贴 PinShot 视频导出工作台",
        880.0,
        640.0,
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
