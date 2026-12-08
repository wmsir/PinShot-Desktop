use crate::state::AppState;
use pinshot_core::{
    CaptureSessionData, CornerToastPayload, DisplayTargetInfo, PinWindowMeta, RectArea,
};
use serde::Serialize;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;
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
pub const WINDOW_TOAST: &str = "toast";
pub const WINDOW_RECORDING_BORDER: &str = "recording-border";

/// Default logical exterior border outset in CSS px so a 3px CSS border stays strictly
/// outside the recorded interior pixels across 100%/125%/150%/200% DPI displays.
pub const RECORDING_BORDER_LOGICAL_OUTSET_PX: u32 = 4;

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
    let width = region.width.max(32).saturating_add(border_px.saturating_mul(2));
    let height = region.height.max(32).saturating_add(border_px.saturating_mul(2));
    (x, y, width, height)
}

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
    // Double-apply position & size to neutralize Windows mixed-DPI WM_DPICHANGED drift/shrinkage
    // when moving across monitors with different DPI scales or negative coordinates.
    let _ = win.set_position(target_pos);
    let _ = win.set_size(target_size);
    let _ = win.set_always_on_top(true);
    let _ = win.show();
    let _ = win.set_focus();
    let _ = app.emit("capture-session-updated", session);
    Ok(())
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
        540.0,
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
    .transparent(true)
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
    Ok(())
}

/// Shows a non-focus-stealing bottom-right desktop toast notification that auto-hides after 2.2s.
pub fn show_corner_toast(
    app: &AppHandle,
    generation: Arc<AtomicU64>,
    payload: &CornerToastPayload,
) -> Result<(), String> {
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
        WebviewWindowBuilder::new(app, WINDOW_TOAST, WebviewUrl::App(url.into()))
            .title("瞬贴 PinShot Toast")
            .inner_size(toast_w_logical, toast_h_logical)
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
            .map_err(|e| format!("failed to create toast window: {e}"))?
    };

    let _ = win.set_ignore_cursor_events(true);
    let _ = win.set_always_on_top(true);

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

    let _ = win.show();
    let _ = app.emit("toast-show", payload);

    let seq = generation.fetch_add(1, Ordering::SeqCst).wrapping_add(1);
    let app_clone = app.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(2200));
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
    let enabled = state
        .settings
        .lock()
        .map(|s| s.show_corner_toast)
        .unwrap_or(true);
    if !enabled || is_main_window_visible(app) {
        return;
    }
    let payload = CornerToastPayload {
        title: title.to_string(),
        subtitle: subtitle.to_string(),
        kind: kind.to_string(),
    };
    let _ = show_corner_toast(app, Arc::clone(&state.toast_generation), &payload);
}

/// Shows a non-focusable, click-through exterior recording frame strictly outside the
/// captured region so recorded MP4/GIF pixels are never contaminated by the border stroke.
pub fn show_recording_border(
    app: &AppHandle,
    display_origin_x: i32,
    display_origin_y: i32,
    region: RectArea,
    scale_factor: f64,
    mode: &str,
) -> Result<(), String> {
    let outset_px = compute_exterior_border_outset_px(
        RECORDING_BORDER_LOGICAL_OUTSET_PX,
        scale_factor,
    );
    let (wx, wy, ww, wh) = compute_exterior_border_window_rect(
        region,
        display_origin_x,
        display_origin_y,
        outset_px,
    );

    let win = if let Some(existing) = app.get_webview_window(WINDOW_RECORDING_BORDER) {
        existing
    } else {
        let url = format!(
            "index.html?view=recording-border&mode={}&paused=false",
            encode_query_component(mode)
        );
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
            .map_err(|e| format!("failed to create recording border window: {e}"))?
    };

    let target_pos = PhysicalPosition::new(wx, wy);
    let target_size = PhysicalSize::new(ww, wh);
    let _ = win.set_ignore_cursor_events(true);
    let _ = win.set_position(target_pos);
    let _ = win.set_size(target_size);
    // Re-apply position after size change to neutralize Windows mixed-DPI drift.
    let _ = win.set_position(target_pos);
    let _ = win.set_always_on_top(true);
    let _ = win.show();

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
        assert_eq!(outset_1x, 4);
        let (wx, wy, ww, wh) = compute_exterior_border_window_rect(region, 0, 0, outset_1x);
        assert_eq!((wx, wy, ww, wh), (96, 196, 648, 368));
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
        assert_eq!(outset_2x, 8);
        let (nx, ny, nw, nh) =
            compute_exterior_border_window_rect(region, -1920, -1080, outset_2x);
        assert_eq!(nx, -1828);
        assert_eq!(ny, -888);
        assert_eq!(nw, 656);
        assert_eq!(nh, 376);
        assert_eq!(nx + (outset_2x as i32), -1920 + region.x);
        assert_eq!(ny + (outset_2x as i32), -1080 + region.y);
    }
}
