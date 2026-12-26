//! Live Recording Assist HUD commands & session lifecycle:
//! click ripple / shortcut keystroke observer, live on-screen drawing toggle,
//! and 30Hz dynamic window-tracking privacy masks that follow moving target windows in real time.

use crate::state::AppState;
use pinshot_platform::input_hud::start_live_input_observer;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State};

/// Window label for the fullscreen transparent Live Recording Assist overlay.
pub const WINDOW_LIVE_ASSIST: &str = "live-assist";

/// Live tracked rectangle for a sensitive running window masked during screen recording.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveMaskedWindowRect {
    pub window_id: u32,
    pub title: String,
    pub app_name: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub physical_x: i32,
    pub physical_y: i32,
    pub physical_width: u32,
    pub physical_height: u32,
    pub visible: bool,
    pub mask_style: String,
}

static OBSERVER_STOP: OnceLock<Mutex<Option<Arc<AtomicBool>>>> = OnceLock::new();
static MASK_TRACKER_STOP: OnceLock<Mutex<Option<Arc<AtomicBool>>>> = OnceLock::new();
static MASKED_WINDOW_IDS: OnceLock<Mutex<Vec<u32>>> = OnceLock::new();
static MASK_STYLE: OnceLock<Mutex<String>> = OnceLock::new();
static LATEST_MASKED_RECTS: OnceLock<Mutex<Vec<LiveMaskedWindowRect>>> = OnceLock::new();
static ACTIVE_TOOL: OnceLock<Mutex<String>> = OnceLock::new();
static SPOTLIGHT_ZOOM: OnceLock<Mutex<f64>> = OnceLock::new();

static SHOW_KEYSTROKES: AtomicBool = AtomicBool::new(false);
static HIGHLIGHT_CLICKS: AtomicBool = AtomicBool::new(false);
static DRAWING_MODE: AtomicBool = AtomicBool::new(false);

fn active_tool_slot() -> &'static Mutex<String> {
    ACTIVE_TOOL.get_or_init(|| Mutex::new("pen".to_string()))
}

fn spotlight_zoom_slot() -> &'static Mutex<f64> {
    SPOTLIGHT_ZOOM.get_or_init(|| Mutex::new(2.0))
}

fn normalize_live_assist_tool(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "arrow" => "arrow".to_string(),
        "laser" | "laser-pointer" => "laser".to_string(),
        "zoom-spotlight" | "spotlight" | "magnifier" => "zoom-spotlight".to_string(),
        _ => "pen".to_string(),
    }
}

fn observer_slot() -> &'static Mutex<Option<Arc<AtomicBool>>> {
    OBSERVER_STOP.get_or_init(|| Mutex::new(None))
}

fn mask_tracker_slot() -> &'static Mutex<Option<Arc<AtomicBool>>> {
    MASK_TRACKER_STOP.get_or_init(|| Mutex::new(None))
}

fn masked_ids_slot() -> &'static Mutex<Vec<u32>> {
    MASKED_WINDOW_IDS.get_or_init(|| Mutex::new(Vec::new()))
}

fn mask_style_slot() -> &'static Mutex<String> {
    MASK_STYLE.get_or_init(|| Mutex::new("pixelate".to_string()))
}

fn latest_masked_rects_slot() -> &'static Mutex<Vec<LiveMaskedWindowRect>> {
    LATEST_MASKED_RECTS.get_or_init(|| Mutex::new(Vec::new()))
}

fn normalize_mask_style(raw: Option<&str>) -> String {
    match raw.map(str::trim).unwrap_or("pixelate").to_ascii_lowercase().as_str() {
        "solid" | "opaque" | "black" => "solid".to_string(),
        _ => "pixelate".to_string(),
    }
}

fn stop_observer_thread() {
    if let Ok(mut guard) = observer_slot().lock() {
        if let Some(prev) = guard.take() {
            prev.store(true, Ordering::SeqCst);
        }
    }
}

fn stop_mask_tracker_thread() {
    if let Ok(mut guard) = mask_tracker_slot().lock() {
        if let Some(prev) = guard.take() {
            prev.store(true, Ordering::SeqCst);
        }
    }
}

/// Ensures `live-assist` is explicitly INCLUDED in OS screen capture so presenter strokes
/// and dynamic window-tracking privacy shields are recorded into the video stream while
/// completely masking the underlying sensitive application windows.
fn ensure_live_assist_included_in_capture(win: &tauri::WebviewWindow) {
    #[cfg(target_os = "windows")]
    if let Ok(hwnd) = win.hwnd() {
        let hwnd_raw = hwnd.0 as isize;
        if pinshot_platform::is_window_excluded_from_capture(hwnd_raw) {
            let _ = pinshot_platform::set_window_excluded_from_capture(hwnd_raw, false);
        }
    }
    #[cfg(target_os = "macos")]
    {
        let _ = win.set_content_protected(false);
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = win;
    }
}

/// Aligns the fullscreen `live-assist` overlay onto the active recording target monitor
/// so multi-monitor recordings receive accurate pixel-aligned privacy shields.
fn sync_live_assist_to_recording_display(app: &AppHandle) {
    let Some(win) = app.get_webview_window(WINDOW_LIVE_ASSIST) else {
        return;
    };
    let target_display_id = app
        .try_state::<AppState>()
        .and_then(|st| st.recording_state.lock().ok().map(|rs| rs.config.display_id))
        .unwrap_or(0);
    if let Ok(displays) = pinshot_platform::list_displays() {
        if let Some(disp) = displays
            .iter()
            .find(|d| target_display_id > 0 && d.display_id == target_display_id)
            .or_else(|| displays.iter().find(|d| d.is_default))
            .or_else(|| displays.first())
        {
            let target_pos = PhysicalPosition::new(disp.x, disp.y);
            let target_size = PhysicalSize::new(disp.width_px.max(320), disp.height_px.max(240));
            let _ = win.set_position(target_pos);
            let _ = win.set_size(target_size);
        }
    }
    ensure_live_assist_included_in_capture(&win);
}

fn sample_masked_window_rects(
    app: &AppHandle,
    window_ids: &[u32],
    style: &str,
    meta_cache: &mut HashMap<u32, (String, String)>,
    refresh_meta: bool,
) -> Vec<LiveMaskedWindowRect> {
    if window_ids.is_empty() {
        return Vec::new();
    }
    if refresh_meta || meta_cache.is_empty() {
        let list = pinshot_platform::list_recordable_windows();
        if !list.is_empty() {
            meta_cache.clear();
            for item in list {
                meta_cache.insert(item.window_id, (item.title, item.app_name));
            }
        }
    }

    let (overlay_x, overlay_y, overlay_w, overlay_h, scale) = app
        .get_webview_window(WINDOW_LIVE_ASSIST)
        .map(|win| {
            ensure_live_assist_included_in_capture(&win);
            let pos = win.outer_position().unwrap_or(PhysicalPosition::new(0, 0));
            let sz = win.outer_size().unwrap_or(PhysicalSize::new(1920, 1080));
            let sf = win
                .scale_factor()
                .ok()
                .filter(|v| v.is_finite() && *v > 0.25)
                .unwrap_or(1.0);
            (pos.x, pos.y, sz.width, sz.height, sf)
        })
        .unwrap_or((0, 0, 1920, 1080, 1.0));

    let ov_right = overlay_x.saturating_add(overlay_w as i32);
    let ov_bottom = overlay_y.saturating_add(overlay_h as i32);

    let mut rects = Vec::with_capacity(window_ids.len());
    for &wid in window_ids {
        let (title, app_name) = meta_cache
            .get(&wid)
            .cloned()
            .unwrap_or_else(|| (format!("窗口 #{wid}"), String::new()));

        if let Some((px, py, pw, ph)) = pinshot_platform::get_window_bounds_by_id(wid) {
            let w_right = px.saturating_add(pw as i32);
            let w_bottom = py.saturating_add(ph as i32);
            let clip_left = px.max(overlay_x);
            let clip_top = py.max(overlay_y);
            let clip_right = w_right.min(ov_right);
            let clip_bottom = w_bottom.min(ov_bottom);
            let intersects = clip_right > clip_left.saturating_add(8)
                && clip_bottom > clip_top.saturating_add(8);

            let css_x = f64::from(clip_left - overlay_x) / scale;
            let css_y = f64::from(clip_top - overlay_y) / scale;
            let css_w = f64::from((clip_right - clip_left).max(0)) / scale;
            let css_h = f64::from((clip_bottom - clip_top).max(0)) / scale;

            rects.push(LiveMaskedWindowRect {
                window_id: wid,
                title,
                app_name,
                x: (css_x * 10.0).round() / 10.0,
                y: (css_y * 10.0).round() / 10.0,
                width: (css_w * 10.0).round() / 10.0,
                height: (css_h * 10.0).round() / 10.0,
                physical_x: px,
                physical_y: py,
                physical_width: pw,
                physical_height: ph,
                visible: intersects,
                mask_style: style.to_string(),
            });
        } else {
            rects.push(LiveMaskedWindowRect {
                window_id: wid,
                title,
                app_name,
                x: 0.0,
                y: 0.0,
                width: 0.0,
                height: 0.0,
                physical_x: 0,
                physical_y: 0,
                physical_width: 0,
                physical_height: 0,
                visible: false,
                mask_style: style.to_string(),
            });
        }
    }
    rects
}

fn spawn_masked_window_tracker(app: AppHandle) {
    stop_mask_tracker_thread();

    let has_targets = masked_ids_slot()
        .lock()
        .map(|ids| !ids.is_empty())
        .unwrap_or(false);
    if !has_targets {
        if let Ok(mut latest) = latest_masked_rects_slot().lock() {
            latest.clear();
        }
        let empty: Vec<LiveMaskedWindowRect> = Vec::new();
        let _ = app.emit_to(WINDOW_LIVE_ASSIST, "live-assist-masked-windows", &empty);
        return;
    }

    let stop = Arc::new(AtomicBool::new(false));
    if let Ok(mut slot) = mask_tracker_slot().lock() {
        *slot = Some(Arc::clone(&stop));
    }

    let _ = thread::Builder::new()
        .name("pinshot-live-privacy-mask-30hz".to_string())
        .spawn(move || {
            let mut meta_cache: HashMap<u32, (String, String)> = HashMap::new();
            let mut last_emitted: Vec<LiveMaskedWindowRect> = Vec::new();
            let mut tick: u64 = 0;

            while !stop.load(Ordering::Relaxed) {
                let ids = masked_ids_slot()
                    .lock()
                    .map(|g| g.clone())
                    .unwrap_or_default();
                if ids.is_empty() {
                    if !last_emitted.is_empty() {
                        last_emitted.clear();
                        if let Ok(mut latest) = latest_masked_rects_slot().lock() {
                            latest.clear();
                        }
                        let _ = app.emit_to(
                            WINDOW_LIVE_ASSIST,
                            "live-assist-masked-windows",
                            &last_emitted,
                        );
                    }
                    break;
                }
                let style = mask_style_slot()
                    .lock()
                    .map(|g| g.clone())
                    .unwrap_or_else(|_| "pixelate".to_string());
                let refresh_meta = tick.is_multiple_of(12);
                tick = tick.saturating_add(1);

                let rects =
                    sample_masked_window_rects(&app, &ids, &style, &mut meta_cache, refresh_meta);
                if rects != last_emitted || tick.is_multiple_of(15) {
                    if let Ok(mut latest) = latest_masked_rects_slot().lock() {
                        *latest = rects.clone();
                    }
                    let _ = app.emit_to(WINDOW_LIVE_ASSIST, "live-assist-masked-windows", &rects);
                    last_emitted = rects;
                }

                // 30 Hz real-time window position tracking
                thread::sleep(Duration::from_millis(33));
            }
        });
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

    let has_masks = masked_ids_slot()
        .lock()
        .map(|ids| !ids.is_empty())
        .unwrap_or(false);

    if show_keys || highlight_clicks || has_masks {
        let _ = crate::windows::open_live_assist_window(app);
        sync_live_assist_to_recording_display(app);
    }
    if let Some(win) = app.get_webview_window(WINDOW_LIVE_ASSIST) {
        let _ = win.set_ignore_cursor_events(true);
        ensure_live_assist_included_in_capture(&win);
    }
    let _ = app.emit("live-assist-draw-mode", false);
    let _ = app.emit("live-assist-clear", true);

    if has_masks {
        spawn_masked_window_tracker(app.clone());
    }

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

/// Stops the live assist input observer & privacy-mask tracker, resets click-through state, and hides the overlay window.
pub fn stop_live_assist_overlay_session(app: &AppHandle) {
    stop_observer_thread();
    stop_mask_tracker_thread();
    SHOW_KEYSTROKES.store(false, Ordering::SeqCst);
    HIGHLIGHT_CLICKS.store(false, Ordering::SeqCst);
    DRAWING_MODE.store(false, Ordering::SeqCst);

    if let Ok(mut ids) = masked_ids_slot().lock() {
        ids.clear();
    }
    if let Ok(mut latest) = latest_masked_rects_slot().lock() {
        latest.clear();
    }
    if let Ok(mut tool) = active_tool_slot().lock() {
        *tool = "pen".to_string();
    }
    if let Ok(mut zoom) = spotlight_zoom_slot().lock() {
        *zoom = 2.0;
    }

    let empty: Vec<LiveMaskedWindowRect> = Vec::new();
    let _ = app.emit_to(WINDOW_LIVE_ASSIST, "live-assist-masked-windows", &empty);
    let _ = app.emit("live-assist-mask-updated", &empty);
    let _ = app.emit(
        "live-assist-tool-changed",
        serde_json::json!({ "tool": "pen", "zoomFactor": 2.0 }),
    );
    let _ = app.emit("live-assist-draw-mode", false);
    let _ = app.emit("live-assist-clear", true);

    if let Some(win) = app.get_webview_window(WINDOW_LIVE_ASSIST) {
        let _ = win.set_ignore_cursor_events(true);
        let _ = win.hide();
    }
}

/// Selects `0..=N` running windows for 30Hz dynamic privacy masking during live screen recording.
/// Automatically opens `live-assist`, aligns it to the active recording monitor, and forces
/// window capture inclusion ON so the opaque/mosaic shield is recorded into the video stream.
#[tauri::command]
pub async fn set_live_assist_masked_windows(
    app: AppHandle,
    window_ids: Vec<u32>,
    mask_style: Option<String>,
) -> Result<Vec<LiveMaskedWindowRect>, String> {
    let mut deduped: Vec<u32> = Vec::with_capacity(window_ids.len());
    for wid in window_ids {
        if wid > 0 && !deduped.contains(&wid) && deduped.len() < 16 {
            deduped.push(wid);
        }
    }
    let resolved_style = normalize_mask_style(mask_style.as_deref());

    if let Ok(mut ids_guard) = masked_ids_slot().lock() {
        *ids_guard = deduped.clone();
    }
    if let Ok(mut style_guard) = mask_style_slot().lock() {
        *style_guard = resolved_style.clone();
    }

    if !deduped.is_empty() {
        if app.get_webview_window(WINDOW_LIVE_ASSIST).is_none() {
            let _ = crate::windows::open_live_assist_window(&app);
        }
        sync_live_assist_to_recording_display(&app);
        if let Some(win) = app.get_webview_window(WINDOW_LIVE_ASSIST) {
            ensure_live_assist_included_in_capture(&win);
            let drawing = DRAWING_MODE.load(Ordering::SeqCst);
            let _ = win.set_ignore_cursor_events(!drawing);
            let _ = win.set_always_on_top(true);
            let _ = win.show();
        }
    } else if !SHOW_KEYSTROKES.load(Ordering::SeqCst)
        && !HIGHLIGHT_CLICKS.load(Ordering::SeqCst)
        && !DRAWING_MODE.load(Ordering::SeqCst)
    {
        if let Some(win) = app.get_webview_window(WINDOW_LIVE_ASSIST) {
            let _ = win.set_ignore_cursor_events(true);
            let _ = win.hide();
        }
    }

    let mut meta_cache = HashMap::new();
    let initial_rects =
        sample_masked_window_rects(&app, &deduped, &resolved_style, &mut meta_cache, true);
    if let Ok(mut latest) = latest_masked_rects_slot().lock() {
        *latest = initial_rects.clone();
    }
    let _ = app.emit_to(
        WINDOW_LIVE_ASSIST,
        "live-assist-masked-windows",
        &initial_rects,
    );
    let _ = app.emit("live-assist-mask-updated", &initial_rects);

    spawn_masked_window_tracker(app);
    Ok(initial_rects)
}

/// Toggles live on-screen drawing mode on the `"live-assist"` overlay window.
/// When `drawing` is `true`, cursor events are captured by the overlay canvas;
/// when `false`, the overlay returns to full click-through mode.
#[tauri::command]
pub async fn set_live_assist_draw_mode(app: AppHandle, drawing: bool) -> Result<bool, String> {
    DRAWING_MODE.store(drawing, Ordering::SeqCst);
    if drawing && app.get_webview_window(WINDOW_LIVE_ASSIST).is_none() {
        let _ = crate::windows::open_live_assist_window(&app);
        sync_live_assist_to_recording_display(&app);
    }
    if let Some(win) = app.get_webview_window(WINDOW_LIVE_ASSIST) {
        ensure_live_assist_included_in_capture(&win);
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

/// Switches the active presenter tool (`pen`, `arrow`, `laser`, `zoom-spotlight`) and optional
/// spotlight magnification (`1.5..=4.0`), activating the live assist overlay if needed.
#[tauri::command]
pub async fn set_live_assist_tool(
    app: AppHandle,
    tool: String,
    zoom_factor: Option<f64>,
) -> Result<serde_json::Value, String> {
    let normalized = normalize_live_assist_tool(&tool);
    if let Ok(mut guard) = active_tool_slot().lock() {
        *guard = normalized.clone();
    }
    let resolved_zoom = {
        let mut guard = spotlight_zoom_slot()
            .lock()
            .map_err(|_| "spotlight_zoom lock poisoned".to_string())?;
        if let Some(z) = zoom_factor.filter(|v| v.is_finite()) {
            *guard = z.clamp(1.5, 4.0);
        }
        *guard
    };

    if matches!(normalized.as_str(), "laser" | "zoom-spotlight") {
        DRAWING_MODE.store(true, Ordering::SeqCst);
        if app.get_webview_window(WINDOW_LIVE_ASSIST).is_none() {
            let _ = crate::windows::open_live_assist_window(&app);
            sync_live_assist_to_recording_display(&app);
        }
        if let Some(win) = app.get_webview_window(WINDOW_LIVE_ASSIST) {
            ensure_live_assist_included_in_capture(&win);
            let _ = win.set_ignore_cursor_events(false);
            let _ = win.set_always_on_top(true);
            let _ = win.show();
            let _ = win.set_focus();
        }
        let _ = app.emit("live-assist-draw-mode", true);
    }

    let payload = serde_json::json!({
        "tool": normalized,
        "zoomFactor": resolved_zoom,
        "drawingMode": DRAWING_MODE.load(Ordering::SeqCst),
    });
    let _ = app.emit("live-assist-tool-changed", &payload);
    Ok(payload)
}

/// Captures a clean backdrop frame of the active display for the Live Zoom Magnifier Spotlight
/// (`2x`/`3x` circular loupe) without including the dimmed spotlight overlay itself.
#[tauri::command]
pub async fn capture_live_assist_backdrop_frame(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let target_display_id = state
        .recording_state
        .lock()
        .ok()
        .map(|rs| rs.config.display_id)
        .filter(|&id| id > 0);

    let was_visible = app
        .get_webview_window(WINDOW_LIVE_ASSIST)
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false);
    if was_visible {
        if let Some(win) = app.get_webview_window(WINDOW_LIVE_ASSIST) {
            let _ = win.hide();
        }
        tokio::time::sleep(Duration::from_millis(28)).await;
    }

    let capture_res = tauri::async_runtime::spawn_blocking(move || {
        pinshot_platform::capture_display(target_display_id)
            .map(|(_, frame)| frame)
            .map_err(|e| format!("捕获实时聚光放大底图失败: {e}"))
    })
    .await
    .map_err(|e| format!("捕获实时聚光底图线程异常: {e}"));

    if let Some(win) = was_visible
        .then(|| app.get_webview_window(WINDOW_LIVE_ASSIST))
        .flatten()
    {
        let _ = win.show();
        let _ = win.set_always_on_top(true);
        if DRAWING_MODE.load(Ordering::SeqCst) {
            let _ = win.set_focus();
        }
    }

    let frame = capture_res??;
    let (frame_id, entry) = state
        .frames
        .lock()
        .map_err(|_| "frame store lock poisoned".to_string())?
        .insert_and_get_entry(frame, "live_zoom");
    tauri::async_runtime::spawn_blocking(move || {
        let _ = entry.encoded_png();
    });
    Ok(frame_id)
}

/// Returns the current Live Recording Assist HUD flags (`showKeystrokes`, `highlightClicks`, `drawingMode`, `activeTool`, `spotlightZoom`, `maskedWindowIds`, `maskStyle`, `maskedWindows`).
#[tauri::command]
pub fn get_live_assist_state(state: State<'_, AppState>) -> Result<serde_json::Value, String> {
    let recording_active = state
        .video_recorder
        .lock()
        .is_ok_and(|guard| guard.is_some());
    let masked_ids = masked_ids_slot()
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    let mask_style = mask_style_slot()
        .lock()
        .map(|g| g.clone())
        .unwrap_or_else(|_| "pixelate".to_string());
    let masked_windows = latest_masked_rects_slot()
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    let active_tool = active_tool_slot()
        .lock()
        .map(|g| g.clone())
        .unwrap_or_else(|_| "pen".to_string());
    let spotlight_zoom = spotlight_zoom_slot().lock().map(|g| *g).unwrap_or(2.0);
    Ok(serde_json::json!({
        "showKeystrokes": SHOW_KEYSTROKES.load(Ordering::SeqCst),
        "highlightClicks": HIGHLIGHT_CLICKS.load(Ordering::SeqCst),
        "drawingMode": DRAWING_MODE.load(Ordering::SeqCst),
        "activeTool": active_tool,
        "spotlightZoom": spotlight_zoom,
        "recordingActive": recording_active,
        "maskedWindowIds": masked_ids,
        "maskStyle": mask_style,
        "maskedWindows": masked_windows,
    }))
}
