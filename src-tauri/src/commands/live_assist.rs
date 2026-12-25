//! Live Recording Assist HUD commands & session lifecycle:
//! click ripple / shortcut keystroke observer plus live on-screen drawing toggle.

use crate::state::AppState;
use pinshot_platform::input_hud::start_live_input_observer;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use tauri::{AppHandle, Emitter, Manager, State};

/// Window label for the fullscreen transparent Live Recording Assist overlay.
pub const WINDOW_LIVE_ASSIST: &str = "live-assist";

static OBSERVER_STOP: OnceLock<Mutex<Option<Arc<AtomicBool>>>> = OnceLock::new();
static SHOW_KEYSTROKES: AtomicBool = AtomicBool::new(false);
static HIGHLIGHT_CLICKS: AtomicBool = AtomicBool::new(false);
static DRAWING_MODE: AtomicBool = AtomicBool::new(false);

fn observer_slot() -> &'static Mutex<Option<Arc<AtomicBool>>> {
    OBSERVER_STOP.get_or_init(|| Mutex::new(None))
}

fn stop_observer_thread() {
    if let Ok(mut guard) = observer_slot().lock() {
        if let Some(prev) = guard.take() {
            prev.store(true, Ordering::SeqCst);
        }
    }
}

/// Starts the live assist input observer session for an active screen recording.
pub fn start_live_assist_overlay_session(
    app: &AppHandle,
    show_keys: bool,
    highlight_clicks: bool,
) {
    stop_observer_thread();

    SHOW_KEYSTROKES.store(show_keys, Ordering::SeqCst);
    HIGHLIGHT_CLICKS.store(highlight_clicks, Ordering::SeqCst);
    DRAWING_MODE.store(false, Ordering::SeqCst);

    if show_keys || highlight_clicks {
        let _ = crate::windows::open_live_assist_window(app);
    }
    if let Some(win) = app.get_webview_window(WINDOW_LIVE_ASSIST) {
        let _ = win.set_ignore_cursor_events(true);
    }
    let _ = app.emit("live-assist-draw-mode", false);
    let _ = app.emit("live-assist-clear", true);

    if !show_keys && !highlight_clicks {
        return;
    }

    let stop = Arc::new(AtomicBool::new(false));
    if let Ok(mut guard) = observer_slot().lock() {
        *guard = Some(Arc::clone(&stop));
    }

    let app_handle = app.clone();
    start_live_input_observer(
        stop,
        show_keys,
        highlight_clicks,
        Arc::new(move |event| {
            let _ = app_handle.emit_to(WINDOW_LIVE_ASSIST, "live-input-event", &event);
        }),
    );
}

/// Stops the live assist input observer, resets click-through state, and hides the overlay window.
pub fn stop_live_assist_overlay_session(app: &AppHandle) {
    stop_observer_thread();
    SHOW_KEYSTROKES.store(false, Ordering::SeqCst);
    HIGHLIGHT_CLICKS.store(false, Ordering::SeqCst);
    DRAWING_MODE.store(false, Ordering::SeqCst);

    let _ = app.emit("live-assist-draw-mode", false);
    let _ = app.emit("live-assist-clear", true);

    if let Some(win) = app.get_webview_window(WINDOW_LIVE_ASSIST) {
        let _ = win.set_ignore_cursor_events(true);
        let _ = win.hide();
    }
}

/// Toggles live on-screen drawing mode on the `"live-assist"` overlay window.
/// When `drawing` is `true`, cursor events are captured by the overlay canvas;
/// when `false`, the overlay returns to full click-through mode.
#[tauri::command]
pub fn set_live_assist_draw_mode(app: AppHandle, drawing: bool) -> Result<bool, String> {
    DRAWING_MODE.store(drawing, Ordering::SeqCst);
    if drawing && app.get_webview_window(WINDOW_LIVE_ASSIST).is_none() {
        let _ = crate::windows::open_live_assist_window(&app);
    }
    if let Some(win) = app.get_webview_window(WINDOW_LIVE_ASSIST) {
        let _ = win.set_ignore_cursor_events(!drawing);
        if drawing {
            let _ = win.set_always_on_top(true);
            let _ = win.show();
            let _ = win.set_focus();
        }
    }
    let _ = app.emit("live-assist-draw-mode", drawing);
    Ok(drawing)
}

/// Clears all temporary freehand strokes and arrows on the live assist overlay.
#[tauri::command]
pub fn clear_live_assist_drawings(app: AppHandle) -> Result<(), String> {
    let _ = app.emit("live-assist-clear", true);
    Ok(())
}

/// Returns the current Live Recording Assist HUD flags (`showKeystrokes`, `highlightClicks`, `drawingMode`).
#[tauri::command]
pub fn get_live_assist_state(state: State<'_, AppState>) -> Result<serde_json::Value, String> {
    let recording_active = state
        .video_recorder
        .lock()
        .is_ok_and(|guard| guard.is_some());
    Ok(serde_json::json!({
        "showKeystrokes": SHOW_KEYSTROKES.load(Ordering::SeqCst),
        "highlightClicks": HIGHLIGHT_CLICKS.load(Ordering::SeqCst),
        "drawingMode": DRAWING_MODE.load(Ordering::SeqCst),
        "recordingActive": recording_active,
    }))
}
