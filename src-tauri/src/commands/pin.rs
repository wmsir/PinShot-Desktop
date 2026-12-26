use crate::commands::capture::{
    normalize_local_image_path, open_frame_in_reannotate_overlay_async, save_frame_with_policy,
};
use crate::commands::tools::{ensure_ocr_pro_or_paywall, finish_ocr_on_frame};
use crate::state::AppState;
use crate::windows;
use base64::{engine::general_purpose::STANDARD as BASE64_STANDARD, Engine as _};
use image::AnimationDecoder as _;
use pinshot_core::{
    decode_qr_from_rgba, normalize_quarter_rotation, render_beautified_rgba, transform_rgba_pixels,
    BeautifyConfig, CaptureSessionData, OcrResultData, PinGroupInfo, PinWindowMeta, ProFeatureKey,
    QrScanResultData, RectArea, DEFAULT_PIN_GROUP_ID,
};
use pinshot_platform::{
    copy_rgba_to_clipboard, decode_image_file, get_cursor_position_physical, list_displays,
    now_epoch_ms, read_clipboard_payload, render_text_card_rgba, select_display_for_cursor,
    ClipboardPayload, RgbaFrame,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use tauri::menu::{CheckMenuItemBuilder, MenuBuilder, MenuItem, SubmenuBuilder};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State};

const PIN_MENU_PREFIX: &str = "pinctx|";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PinContextActionEvent {
    pub pin_id: String,
    pub action: String,
}

/// Encodes `(pin_id, action)` into a deterministic native menu item identifier.
pub fn encode_pin_menu_id(pin_id: &str, action: &str) -> String {
    format!("{PIN_MENU_PREFIX}{pin_id}|{action}")
}

/// Decodes a native pin context menu item identifier back into `(pin_id, action)`.
pub fn decode_pin_menu_id(raw_id: &str) -> Option<(String, String)> {
    let rest = raw_id.strip_prefix(PIN_MENU_PREFIX)?;
    let (pin_id, action) = rest.split_once('|')?;
    if pin_id.is_empty() || action.is_empty() {
        return None;
    }
    Some((pin_id.to_string(), action.to_string()))
}

/// Dispatches native OS pin context menu clicks to the matching pin window via event bus.
pub fn handle_pin_context_menu_event(app: &AppHandle, raw_id: &str) {
    if let Some((pin_id, action)) = decode_pin_menu_id(raw_id) {
        let _ = app.emit(
            "pin-context-action",
            PinContextActionEvent { pin_id, action },
        );
    }
}

pub(crate) fn pin_has_visual_transform(meta: &PinWindowMeta) -> bool {
    normalize_quarter_rotation(meta.rotation_deg) != 0
        || meta.flip_horizontal
        || meta.flip_vertical
        || meta.grayscale
}

pub(crate) fn apply_pin_frame_transform(
    frame: &RgbaFrame,
    meta: &PinWindowMeta,
) -> Result<RgbaFrame, String> {
    let (rgba, w, h) = transform_rgba_pixels(
        &frame.rgba,
        frame.width,
        frame.height,
        meta.rotation_deg,
        meta.flip_horizontal,
        meta.flip_vertical,
        meta.grayscale,
    )?;
    RgbaFrame::new(w, h, rgba).map_err(|e| e.to_string())
}

/// Scales `(w, h)` proportionally to fit inside `(max_w, max_h)` while preserving aspect ratio
/// so long screenshots (`800x4000`) and 4K local images never distort or overflow the monitor.
pub fn clamp_pin_dimensions_preserving_aspect(
    w: u32,
    h: u32,
    max_w: u32,
    max_h: u32,
) -> (u32, u32) {
    let sw = w.max(1);
    let sh = h.max(1);
    let mw = max_w.max(64);
    let mh = max_h.max(64);
    let scale = (f64::from(mw) / f64::from(sw))
        .min(f64::from(mh) / f64::from(sh))
        .min(1.0);
    let tw = ((f64::from(sw) * scale).round() as u32).max(48);
    let th = ((f64::from(sh) * scale).round() as u32).max(36);
    (tw, th)
}

#[allow(clippy::too_many_arguments)]
pub fn create_and_open_pin(
    app: &AppHandle,
    state: &AppState,
    frame_id: String,
    width: u32,
    height: u32,
    rect: Option<RectArea>,
    is_text_card: bool,
    card_text: Option<String>,
) -> Result<PinWindowMeta, String> {
    let pin_id = format!("pin_{}", uuid::Uuid::new_v4().simple());
    let window_label = format!("pin-{}", &pin_id[4..14]);
    let default_opacity = state
        .settings
        .lock()
        .map(|s| s.default_pin_opacity.clamp(0.25, 1.0))
        .unwrap_or(1.0);

    let displays = list_displays().unwrap_or_default();
    let cursor = get_cursor_position_physical();
    let active_disp = select_display_for_cursor(&displays, cursor)
        .and_then(|cid| displays.iter().find(|d| d.display_id == cid))
        .or_else(|| displays.iter().find(|d| d.is_default))
        .or_else(|| displays.first());
    let mon_max_w = active_disp.map_or(1600, |d| (d.width_px * 85 / 100).max(400));
    let mon_max_h = active_disp.map_or(920, |d| (d.height_px * 85 / 100).max(320));

    let (x, y, target_w, target_h, initial_scale) = if let Some(r) = rect {
        let raw_w = r.width.max(44);
        let raw_h = r.height.max(32);
        if raw_w > mon_max_w || raw_h > mon_max_h {
            let (tw, th) =
                clamp_pin_dimensions_preserving_aspect(raw_w, raw_h, mon_max_w, mon_max_h);
            let sc = (f64::from(tw) / f64::from(width.max(1))).clamp(0.2, 1.0);
            let (mx, my) = active_disp.map_or((0, 0), |d| (d.x, d.y));
            (r.x.max(mx + 16), r.y.max(my + 16), tw, th, sc)
        } else {
            (r.x, r.y, raw_w, raw_h, 1.0)
        }
    } else {
        let count = state.pins.lock().map(|p| p.len() as i32).unwrap_or(0);
        let offset = (count % 6) * 28;
        let (tw, th) = clamp_pin_dimensions_preserving_aspect(
            width,
            height,
            mon_max_w.min(960),
            mon_max_h.min(720),
        );
        let sc = (f64::from(tw) / f64::from(width.max(1))).clamp(0.2, 1.0);
        let (base_x, base_y) = active_disp.map_or((120, 120), |d| (d.x + 120, d.y + 120));
        (base_x + offset, base_y + offset, tw, th, sc)
    };

    let meta = PinWindowMeta {
        pin_id: pin_id.clone(),
        window_label,
        frame_id,
        x,
        y,
        width: target_w,
        height: target_h,
        original_width: width.max(1),
        original_height: height.max(1),
        scale: initial_scale,
        opacity: default_opacity,
        collapsed: false,
        topmost: true,
        created_at: now_epoch_ms(),
        group_id: DEFAULT_PIN_GROUP_ID.to_string(),
        click_through: false,
        rotation_deg: 0,
        flip_horizontal: false,
        flip_vertical: false,
        grayscale: false,
        thumbnail_mode: false,
        locked: false,
        is_text_card,
        card_text,
    };

    // Guarantee the backing frame stays pinned against ephemeral eviction for every pin creator
    // (including photo editor, OCR, and history pins).
    if !meta.frame_id.is_empty() {
        if let Ok(mut store) = state.frames.lock() {
            store.mark_pinned(&meta.frame_id);
        }
    }
    // Register metadata BEFORE opening the WebView so the newly mounted pin window never races
    // `get_pin_meta`, and roll back both metadata and pinned frame if window creation fails.
    if let Ok(mut pins) = state.pins.lock() {
        pins.push(meta.clone());
    }
    if let Err(err) = windows::open_pin_window(app, &meta) {
        if let Ok(mut pins) = state.pins.lock() {
            pins.retain(|p| p.pin_id != meta.pin_id);
        }
        let _ = state.release_frame_if_unreferenced(&meta.frame_id);
        return Err(err);
    }
    let _ = app.emit("pins-updated", true);
    Ok(meta)
}

/// Computes physical pin window dimensions honoring both `scale` and 90°/270° rotation swaps.
pub fn compute_pin_dimensions(
    original_width: u32,
    original_height: u32,
    scale: f64,
    rotation_deg: i32,
) -> (u32, u32) {
    let clamped = scale.clamp(0.2, 4.0);
    let quarter = normalize_quarter_rotation(rotation_deg);
    let (bw, bh) = if quarter == 90 || quarter == 270 {
        (original_height, original_width)
    } else {
        (original_width, original_height)
    };
    let w = ((f64::from(bw) * clamped).round() as u32).max(44);
    let h = ((f64::from(bh) * clamped).round() as u32).max(32);
    (w, h)
}

/// Updates an existing pin's backing image frame in place after re-annotation (no duplicate window or free-limit hit).
pub fn replace_existing_pin_frame(
    app: &AppHandle,
    state: &AppState,
    pin_id: &str,
    new_frame: RgbaFrame,
) -> Result<PinWindowMeta, String> {
    // Check before storing the new frame: if the pin was closed while it was being re-annotated,
    // a stored frame would stay marked as pinned (and in memory) for the rest of the session.
    let pin_found = state
        .pins
        .lock()
        .map(|pins| pins.iter().any(|p| p.pin_id == pin_id))
        .unwrap_or(false);
    if !pin_found {
        return Err("原置顶贴图已关闭，请重新贴图".to_string());
    }
    let (new_w, new_h) = (new_frame.width.max(1), new_frame.height.max(1));
    let (new_frame_id, entry) = {
        let mut store = state
            .frames
            .lock()
            .map_err(|_| "frame store lock poisoned".to_string())?;
        let (fid, ent) = store.insert_and_get_entry(new_frame, "pin");
        store.mark_pinned(&fid);
        (fid, ent)
    };
    tauri::async_runtime::spawn_blocking(move || {
        let _ = entry.encoded_png();
    });

    let (old_frame_id, updated) = {
        let mut pins = state
            .pins
            .lock()
            .map_err(|_| "pins lock poisoned".to_string())?;
        let Some(meta) = pins.iter_mut().find(|p| p.pin_id == pin_id) else {
            drop(pins);
            let _ = state.release_frame_if_unreferenced(&new_frame_id);
            return Err("原置顶贴图已关闭，请重新贴图".to_string());
        };
        let old_id = std::mem::replace(&mut meta.frame_id, new_frame_id);
        meta.original_width = new_w;
        meta.original_height = new_h;
        // Re-annotation operates on the transformed pixels, so reset visual transforms cleanly.
        meta.rotation_deg = 0;
        meta.flip_horizontal = false;
        meta.flip_vertical = false;
        meta.grayscale = false;
        let (tw, th) = compute_pin_dimensions(new_w, new_h, meta.scale, meta.rotation_deg);
        meta.width = tw;
        meta.height = th;
        meta.is_text_card = false;
        meta.card_text = None;
        (old_id, meta.clone())
    };

    if old_frame_id != updated.frame_id {
        let _ = state.release_frame_if_unreferenced(&old_frame_id);
    }
    let was_compact = updated.collapsed || updated.thumbnail_mode;
    if let Some((nx, ny)) = windows::update_pin_window_geometry(app, &updated, was_compact) {
        if let Ok(mut pins) = state.pins.lock() {
            if let Some(p) = pins.iter_mut().find(|p| p.pin_id == updated.pin_id) {
                p.x = nx;
                p.y = ny;
            }
        }
    }
    let _ = app.emit("pins-updated", true);
    Ok(updated)
}

#[tauri::command]
pub fn list_pins(state: State<'_, AppState>) -> Result<Vec<PinWindowMeta>, String> {
    let guard = state
        .pins
        .lock()
        .map_err(|_| "pins lock poisoned".to_string())?;
    Ok(guard.clone())
}

#[tauri::command]
pub fn get_pin_meta(
    state: State<'_, AppState>,
    pin_id: String,
) -> Result<Option<PinWindowMeta>, String> {
    let guard = state
        .pins
        .lock()
        .map_err(|_| "pins lock poisoned".to_string())?;
    Ok(guard.iter().find(|p| p.pin_id == pin_id).cloned())
}

#[tauri::command]
pub async fn pin_from_clipboard(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<PinWindowMeta, String> {
    let app_check = app.clone();
    let unlocked = tauri::async_runtime::spawn_blocking(move || {
        app_check
            .state::<AppState>()
            .is_pro_feature_unlocked(ProFeatureKey::UnlimitedPin)
    })
    .await
    .map_err(|e| format!("校验贴图授权失败: {e}"))?;

    if !unlocked {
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
        let _ = windows::open_paywall_window(&app);
        return Err("免费版同时支持 5 张置顶贴图，升级专业版可解锁不限张数贴图".to_string());
    }

    let payload = tauri::async_runtime::spawn_blocking(|| -> Result<_, String> {
        match read_clipboard_payload().map_err(|e| format!("读取系统剪贴板失败: {e}"))? {
            ClipboardPayload::Image(frame) => Ok(Some((frame, false, None))),
            ClipboardPayload::Text(text) => {
                let frame = render_text_card_rgba(&text);
                Ok(Some((frame, true, Some(text))))
            }
            ClipboardPayload::Empty => Ok(None),
        }
    })
    .await
    .map_err(|e| format!("读取剪贴板线程异常: {e}"))??;

    let Some((frame, is_text_card, card_text)) = payload else {
        return Err("系统剪贴板中没有可贴图的图片或文本".to_string());
    };

    let (w, h) = (frame.width, frame.height);
    let prefix = if is_text_card { "pin_text" } else { "pin" };
    let (frame_id, entry) = {
        let mut store = state
            .frames
            .lock()
            .map_err(|_| "frame store lock poisoned".to_string())?;
        let (fid, ent) = store.insert_and_get_entry(frame, prefix);
        store.mark_pinned(&fid);
        (fid, ent)
    };
    tauri::async_runtime::spawn_blocking(move || {
        let _ = entry.encoded_png();
    });

    let meta = create_and_open_pin(&app, &state, frame_id, w, h, None, is_text_card, card_text)?;
    if is_text_card {
        windows::maybe_show_tray_toast(
            &app,
            &state,
            "剪贴板文本已贴图",
            "便签卡片已置顶，支持一键复制原文",
            "success",
        );
    } else {
        windows::maybe_show_tray_toast(
            &app,
            &state,
            "剪贴板图片已贴图",
            "滚轮缩放 / Ctrl+滚轮调节透明度",
            "success",
        );
    }
    Ok(meta)
}

#[tauri::command]
pub async fn pin_frame(
    app: AppHandle,
    state: State<'_, AppState>,
    frame_id: String,
    rect: Option<RectArea>,
    is_text_card: Option<bool>,
) -> Result<PinWindowMeta, String> {
    let app_check = app.clone();
    let unlocked = tauri::async_runtime::spawn_blocking(move || {
        app_check
            .state::<AppState>()
            .is_pro_feature_unlocked(ProFeatureKey::UnlimitedPin)
    })
    .await
    .map_err(|e| format!("校验贴图授权失败: {e}"))?;

    if !unlocked {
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
        let _ = windows::open_paywall_window(&app);
        return Err("免费版同时支持 5 张置顶贴图，升级专业版可解锁不限张数贴图".to_string());
    }

    let (w, h) = {
        let mut store = state
            .frames
            .lock()
            .map_err(|_| "frame store lock poisoned".to_string())?;
        store.mark_pinned(&frame_id);
        let frame = store
            .get(&frame_id)
            .ok_or_else(|| "目标贴图帧不存在或已释放".to_string())?;
        (frame.width, frame.height)
    };
    create_and_open_pin(
        &app,
        &state,
        frame_id,
        w,
        h,
        rect,
        is_text_card.unwrap_or(false),
        None,
    )
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn update_pin_transform(
    app: AppHandle,
    state: State<'_, AppState>,
    pin_id: String,
    scale: Option<f64>,
    opacity: Option<f64>,
    rotation_deg: Option<i32>,
    flip_horizontal: Option<bool>,
    flip_vertical: Option<bool>,
    grayscale: Option<bool>,
    collapsed: Option<bool>,
    thumbnail_mode: Option<bool>,
    locked: Option<bool>,
) -> Result<PinWindowMeta, String> {
    // Query the OS window position OUTSIDE `state.pins` mutex to avoid cross-thread UI-pump
    // AB-BA deadlocks with `WindowEvent::Destroyed` on the main thread.
    let (window_label, pre_was_compact) = {
        let pins = state
            .pins
            .lock()
            .map_err(|_| "pins lock poisoned".to_string())?;
        let meta = pins
            .iter()
            .find(|p| p.pin_id == pin_id)
            .ok_or_else(|| "未找到目标贴图窗口".to_string())?;
        (meta.window_label.clone(), meta.collapsed || meta.thumbnail_mode)
    };
    let live_outer_pos = if !pre_was_compact {
        app.get_webview_window(&window_label)
            .and_then(|win| win.outer_position().ok())
    } else {
        None
    };

    let (was_compact, mut updated) = {
        let mut pins = state
            .pins
            .lock()
            .map_err(|_| "pins lock poisoned".to_string())?;
        let meta = pins
            .iter_mut()
            .find(|p| p.pin_id == pin_id)
            .ok_or_else(|| "未找到目标贴图窗口".to_string())?;
        let was_compact = meta.collapsed || meta.thumbnail_mode;
        if !was_compact {
            if let Some(pos) = live_outer_pos {
                meta.x = pos.x;
                meta.y = pos.y;
            }
        }

        if let Some(lk) = locked {
            meta.locked = lk;
        }
        if !meta.locked {
            if let Some(rot) = rotation_deg {
                meta.rotation_deg = normalize_quarter_rotation(rot);
            }
            if let Some(s) = scale {
                meta.scale = s.clamp(0.2, 4.0);
            }
            if scale.is_some() || rotation_deg.is_some() {
                let (tw, th) = compute_pin_dimensions(
                    meta.original_width,
                    meta.original_height,
                    meta.scale,
                    meta.rotation_deg,
                );
                meta.width = tw;
                meta.height = th;
            }
            if let Some(flip) = flip_horizontal {
                meta.flip_horizontal = flip;
            }
            if let Some(flip_v) = flip_vertical {
                meta.flip_vertical = flip_v;
            }
        }
        if let Some(op) = opacity {
            meta.opacity = op.clamp(0.2, 1.0);
        }
        if let Some(gray) = grayscale {
            meta.grayscale = gray;
        }
        if let Some(thumb) = thumbnail_mode {
            meta.thumbnail_mode = thumb;
            if thumb {
                meta.collapsed = false;
            }
        }
        if let Some(col) = collapsed {
            meta.collapsed = col;
            if col {
                meta.thumbnail_mode = false;
            }
        }
        (was_compact, meta.clone())
    };

    if let Some((nx, ny)) = windows::update_pin_window_geometry(&app, &updated, was_compact) {
        updated.x = nx;
        updated.y = ny;
        if let Ok(mut pins) = state.pins.lock() {
            if let Some(p) = pins.iter_mut().find(|p| p.pin_id == updated.pin_id) {
                p.x = nx;
                p.y = ny;
            }
        }
    }
    let _ = app.emit("pins-updated", true);
    Ok(updated)
}

#[tauri::command]
pub async fn nudge_pin_position(
    app: AppHandle,
    state: State<'_, AppState>,
    pin_id: String,
    dx: i32,
    dy: i32,
) -> Result<PinWindowMeta, String> {
    let clamped_dx = dx.clamp(-200, 200);
    let clamped_dy = dy.clamp(-200, 200);
    let meta = state
        .pins
        .lock()
        .map_err(|_| "pins lock poisoned".to_string())?
        .iter()
        .find(|p| p.pin_id == pin_id)
        .cloned()
        .ok_or_else(|| "未找到目标贴图窗口".to_string())?;

    if meta.locked {
        return Ok(meta);
    }

    let next_pos =
        windows::nudge_pin_window_position(&app, &meta.window_label, clamped_dx, clamped_dy);
    let updated = {
        let mut pins = state
            .pins
            .lock()
            .map_err(|_| "pins lock poisoned".to_string())?;
        let item = pins
            .iter_mut()
            .find(|p| p.pin_id == pin_id)
            .ok_or_else(|| "未找到目标贴图窗口".to_string())?;
        if let Some((nx, ny)) = next_pos {
            item.x = nx;
            item.y = ny;
        }
        item.clone()
    };
    let _ = app.emit("pin-updated", &updated);
    Ok(updated)
}

#[tauri::command]
pub async fn set_pin_click_through(
    app: AppHandle,
    state: State<'_, AppState>,
    pin_id: String,
    enabled: bool,
) -> Result<PinWindowMeta, String> {
    let updated = {
        let mut pins = state
            .pins
            .lock()
            .map_err(|_| "pins lock poisoned".to_string())?;
        let meta = pins
            .iter_mut()
            .find(|p| p.pin_id == pin_id)
            .ok_or_else(|| "未找到目标贴图窗口".to_string())?;
        meta.click_through = enabled;
        meta.clone()
    };
    windows::set_pin_window_click_through(&app, &updated.window_label, enabled)?;
    let _ = app.emit("pin-updated", &updated);
    let _ = app.emit("pins-updated", true);
    Ok(updated)
}

#[tauri::command]
pub async fn clear_all_pin_click_through(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<u32, String> {
    let mut cleared = 0u32;
    let labels: Vec<PinWindowMeta> = {
        let mut pins = state
            .pins
            .lock()
            .map_err(|_| "pins lock poisoned".to_string())?;
        let mut list = Vec::new();
        for p in pins.iter_mut() {
            if p.click_through {
                p.click_through = false;
                cleared = cleared.saturating_add(1);
                list.push(p.clone());
            }
        }
        list
    };
    for meta in labels {
        let _ = windows::set_pin_window_click_through(&app, &meta.window_label, false);
        let _ = app.emit("pin-updated", &meta);
    }
    let _ = app.emit("pins-updated", true);
    Ok(cleared)
}

#[tauri::command]
pub async fn toggle_all_pins_visibility(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<bool, String> {
    let next_hidden = {
        let mut hidden = state
            .all_pins_hidden
            .lock()
            .map_err(|_| "all_pins_hidden lock poisoned".to_string())?;
        *hidden = !*hidden;
        *hidden
    };

    let pins = state.pins.lock().map(|p| p.clone()).unwrap_or_default();
    for meta in &pins {
        if let Some(win) = app.get_webview_window(&meta.window_label) {
            if next_hidden || !state.is_pin_group_visible(&meta.group_id) {
                let _ = win.hide();
            } else {
                windows::show_pin_window_if_allowed(&app, &win, &meta.window_label);
            }
        }
    }
    let _ = app.emit("pins-updated", true);
    Ok(!next_hidden)
}

#[tauri::command]
pub async fn close_pin_window(
    app: AppHandle,
    state: State<'_, AppState>,
    pin_id: String,
) -> Result<(), String> {
    let removed = {
        let mut pins = state
            .pins
            .lock()
            .map_err(|_| "pins lock poisoned".to_string())?;
        pins.iter()
            .position(|p| p.pin_id == pin_id)
            .map(|pos| pins.remove(pos))
    };
    if let Some(meta) = removed {
        cleanup_pin_v17_state(&meta.pin_id);
        windows::close_window_if_open(&app, &meta.window_label);
        let _ = state.release_frame_if_unreferenced(&meta.frame_id);
    }
    let _ = app.emit("pins-updated", true);
    Ok(())
}

#[tauri::command]
pub async fn close_all_pins(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let drained: Vec<PinWindowMeta> = {
        let mut pins = state
            .pins
            .lock()
            .map_err(|_| "pins lock poisoned".to_string())?;
        std::mem::take(&mut *pins)
    };
    clear_all_pin_v17_state();
    for meta in drained {
        windows::close_window_if_open(&app, &meta.window_label);
        let _ = state.release_frame_if_unreferenced(&meta.frame_id);
    }
    let _ = app.emit("pins-updated", true);
    Ok(())
}

#[tauri::command]
pub async fn re_annotate_pin(
    app: AppHandle,
    state: State<'_, AppState>,
    pin_id: String,
) -> Result<CaptureSessionData, String> {
    let meta = state
        .pins
        .lock()
        .map_err(|_| "pins lock poisoned".to_string())?
        .iter()
        .find(|p| p.pin_id == pin_id)
        .cloned()
        .ok_or_else(|| "未找到目标贴图".to_string())?;

    let frame = state
        .frames
        .lock()
        .map_err(|_| "frames lock poisoned".to_string())?
        .get(&meta.frame_id)
        .ok_or_else(|| "贴图源图像已释放".to_string())?;
    let transformed = tauri::async_runtime::spawn_blocking(move || {
        apply_pin_frame_transform(&frame, &meta)
    })
    .await
    .map_err(|e| format!("处理贴图变换线程异常: {e}"))??;

    open_frame_in_reannotate_overlay_async(&app, &state, transformed, "reannotate", Some(pin_id))
        .await
}

#[tauri::command]
pub async fn save_pin_image(
    app: AppHandle,
    state: State<'_, AppState>,
    pin_id: String,
    target_path: Option<String>,
    beautify: Option<BeautifyConfig>,
) -> Result<String, String> {
    let meta = state
        .pins
        .lock()
        .map_err(|_| "pins lock poisoned".to_string())?
        .iter()
        .find(|p| p.pin_id == pin_id)
        .cloned()
        .ok_or_else(|| "未找到目标贴图".to_string())?;

    let arc_frame = state
        .frames
        .lock()
        .map_err(|_| "frames lock poisoned".to_string())?
        .get(&meta.frame_id)
        .ok_or_else(|| "贴图源图像已释放".to_string())?;
    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();

    let want_beautify = beautify.as_ref().is_some_and(|c| c.enabled);
    if want_beautify {
        let app_chk = app.clone();
        let unlocked = tauri::async_runtime::spawn_blocking(move || {
            app_chk
                .state::<AppState>()
                .is_pro_feature_unlocked(ProFeatureKey::AdvancedAnnotation)
        })
        .await
        .map_err(|e| format!("校验美化权限失败: {e}"))?;
        if !unlocked {
            let app_pw = app.clone();
            let _ = tauri::async_runtime::spawn_blocking(move || {
                app_pw
                    .state::<AppState>()
                    .track_paywall_view(Some(ProFeatureKey::AdvancedAnnotation));
            })
            .await;
            if let Ok(mut trig) = state.active_paywall_trigger.lock() {
                *trig = Some(ProFeatureKey::AdvancedAnnotation);
            }
            let _ = windows::open_paywall_window(&app);
            return Err("一键美化保存为 Pro 专业版功能，请开启免费试用或升级".to_string());
        }
    }

    let meta_clone = meta.clone();
    let default_dir = state.effective_images_dir();
    tauri::async_runtime::spawn_blocking(move || {
        let mut frame = apply_pin_frame_transform(&arc_frame, &meta_clone)?;
        if let Some(cfg) = beautify {
            if cfg.enabled {
                let (rgba, w, h) =
                    render_beautified_rgba(&frame.rgba, frame.width, frame.height, &cfg)?;
                frame = RgbaFrame::new(w, h, rgba).map_err(|e| e.to_string())?;
            }
        }
        save_frame_with_policy(
            &frame,
            "Pin",
            &settings,
            target_path.as_deref(),
            &default_dir,
        )
    })
    .await
    .map_err(|e| format!("保存贴图线程异常: {e}"))?
}

/// Runs offline OCR on a Pin window's visible (rotated/flipped/grayscale-transformed) pixels.
#[tauri::command]
pub async fn ocr_pin_image(
    app: AppHandle,
    state: State<'_, AppState>,
    pin_id: String,
) -> Result<OcrResultData, String> {
    ensure_ocr_pro_or_paywall(&app, &state, false, "离线 OCR 识字为 Pro 专业版功能").await?;
    let meta = state
        .pins
        .lock()
        .map_err(|_| "pins lock poisoned".to_string())?
        .iter()
        .find(|p| p.pin_id == pin_id)
        .cloned()
        .ok_or_else(|| "未找到目标贴图".to_string())?;
    let arc_frame = state
        .frames
        .lock()
        .map_err(|_| "frames lock poisoned".to_string())?
        .get(&meta.frame_id)
        .ok_or_else(|| "贴图源图像已释放".to_string())?;
    let transformed =
        tauri::async_runtime::spawn_blocking(move || apply_pin_frame_transform(&arc_frame, &meta))
            .await
            .map_err(|e| format!("准备贴图识别画面失败: {e}"))??;
    finish_ocr_on_frame(app, &state, transformed).await
}

/// Runs offline QR decoding on a Pin window's visible (rotated/flipped-transformed) pixels.
#[tauri::command]
pub async fn scan_qr_on_pin(
    app: AppHandle,
    state: State<'_, AppState>,
    pin_id: String,
) -> Result<QrScanResultData, String> {
    let meta = state
        .pins
        .lock()
        .map_err(|_| "pins lock poisoned".to_string())?
        .iter()
        .find(|p| p.pin_id == pin_id)
        .cloned()
        .ok_or_else(|| "未找到目标贴图".to_string())?;
    let arc_frame = state
        .frames
        .lock()
        .map_err(|_| "frames lock poisoned".to_string())?
        .get(&meta.frame_id)
        .ok_or_else(|| "贴图源图像已释放".to_string())?;
    let res = tauri::async_runtime::spawn_blocking(move || {
        let transformed = apply_pin_frame_transform(&arc_frame, &meta)?;
        Ok::<QrScanResultData, String>(decode_qr_from_rgba(
            &transformed.rgba,
            transformed.width,
            transformed.height,
        ))
    })
    .await
    .map_err(|e| format!("贴图扫码线程异常: {e}"))??;

    if let Ok(mut active) = state.active_qr.lock() {
        *active = Some(res.clone());
    }
    let _ = app.emit("qr-result-updated", true);
    Ok(res)
}

#[tauri::command]
pub async fn copy_pin_image(state: State<'_, AppState>, pin_id: String) -> Result<(), String> {
    let meta = state
        .pins
        .lock()
        .map_err(|_| "pins lock poisoned".to_string())?
        .iter()
        .find(|p| p.pin_id == pin_id)
        .cloned()
        .ok_or_else(|| "未找到目标贴图".to_string())?;
    let frame: Arc<RgbaFrame> = state
        .frames
        .lock()
        .map_err(|_| "frames lock poisoned".to_string())?
        .get(&meta.frame_id)
        .ok_or_else(|| "贴图源图像已释放".to_string())?;
    let meta_clone = meta.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let transformed = apply_pin_frame_transform(&frame, &meta_clone)?;
        copy_rgba_to_clipboard(&transformed).map_err(|e| format!("复制贴图失败: {e}"))
    })
    .await
    .map_err(|e| format!("复制贴图线程异常: {e}"))?
}

/// Opens a true OS-native popup context menu outside the pin window bounds so small screenshots
/// never clip or obscure menu actions, including full 4-direction rotation (0° / 90° / 180° / 270°).
#[tauri::command]
pub fn show_pin_context_menu(
    app: AppHandle,
    state: State<'_, AppState>,
    pin_id: String,
) -> Result<(), String> {
    let meta = state
        .pins
        .lock()
        .map_err(|_| "pins lock poisoned".to_string())?
        .iter()
        .find(|p| p.pin_id == pin_id)
        .cloned()
        .ok_or_else(|| "未找到目标贴图".to_string())?;
    let win = app
        .get_webview_window(&meta.window_label)
        .ok_or_else(|| "贴图窗口已关闭".to_string())?;

    let id = |action: &str| encode_pin_menu_id(&meta.pin_id, action);
    let rot = normalize_quarter_rotation(meta.rotation_deg);
    let can_transform = !meta.locked;

    let tr = crate::native_l10n::tr;
    let item_copy_text = if meta.is_text_card && meta.card_text.is_some() {
        Some(
            MenuItem::with_id(&app, id("copy_text"), tr("复制文字内容"), true, None::<&str>)
                .map_err(|e| e.to_string())?,
        )
    } else {
        None
    };
    let item_copy = MenuItem::with_id(&app, id("copy"), tr("复制图片 (Ctrl+C)"), true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let item_save = MenuItem::with_id(&app, id("save"), tr("保存文件 (Ctrl+S)"), true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let item_beautify = MenuItem::with_id(
        &app,
        id("save_beautify"),
        tr("一键美化保存"),
        true,
        None::<&str>,
    )
    .map_err(|e| e.to_string())?;
    let item_reannotate = MenuItem::with_id(
        &app,
        id("re_annotate"),
        tr("重新进入标注画布 (E)"),
        true,
        None::<&str>,
    )
    .map_err(|e| e.to_string())?;
    let item_ocr = MenuItem::with_id(&app, id("ocr"), tr("离线 OCR 识字 (O)"), true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let item_qr = MenuItem::with_id(&app, id("qr"), tr("离线扫码 (Q)"), true, None::<&str>)
        .map_err(|e| e.to_string())?;
    let item_dock = MenuItem::with_id(
        &app,
        id("move_to_split_dock"),
        tr("移入侧边分屏停靠栏 (D)"),
        true,
        None::<&str>,
    )
    .map_err(|e| e.to_string())?;
    let item_compare = MenuItem::with_id(
        &app,
        id("compare_pin"),
        tr("双图分屏 / 卷帘对比 (C)"),
        true,
        None::<&str>,
    )
    .map_err(|e| e.to_string())?;

    // 4-direction rotation + flip items
    let item_rot_cw = MenuItem::with_id(
        &app,
        id("rotate_cw"),
        tr("顺时针旋转 90° (R)"),
        can_transform,
        None::<&str>,
    )
    .map_err(|e| e.to_string())?;
    let item_rot_ccw = MenuItem::with_id(
        &app,
        id("rotate_ccw"),
        tr("逆时针旋转 90° (Shift+R)"),
        can_transform,
        None::<&str>,
    )
    .map_err(|e| e.to_string())?;
    let item_rot_180 = MenuItem::with_id(
        &app,
        id("rotate_180"),
        tr("旋转 180°（上下倒置）"),
        can_transform,
        None::<&str>,
    )
    .map_err(|e| e.to_string())?;

    let item_dir_0 =
        CheckMenuItemBuilder::with_id(id("set_rot_0"), tr("↑ 朝上 · 0°（原始方向）"))
            .checked(rot == 0)
            .enabled(can_transform)
            .build(&app)
            .map_err(|e| e.to_string())?;
    let item_dir_90 =
        CheckMenuItemBuilder::with_id(id("set_rot_90"), tr("→ 朝右 · 90°（右转）"))
            .checked(rot == 90)
            .enabled(can_transform)
            .build(&app)
            .map_err(|e| e.to_string())?;
    let item_dir_180 =
        CheckMenuItemBuilder::with_id(id("set_rot_180"), tr("↓ 朝下 · 180°（倒置）"))
            .checked(rot == 180)
            .enabled(can_transform)
            .build(&app)
            .map_err(|e| e.to_string())?;
    let item_dir_270 =
        CheckMenuItemBuilder::with_id(id("set_rot_270"), tr("← 朝左 · 270°（左转）"))
            .checked(rot == 270)
            .enabled(can_transform)
            .build(&app)
            .map_err(|e| e.to_string())?;
    let item_flip_h = CheckMenuItemBuilder::with_id(id("flip_h"), tr("水平镜像 (H)"))
        .checked(meta.flip_horizontal)
        .enabled(can_transform)
        .build(&app)
        .map_err(|e| e.to_string())?;
    let item_flip_v = CheckMenuItemBuilder::with_id(id("flip_v"), tr("垂直翻转 (V)"))
        .checked(meta.flip_vertical)
        .enabled(can_transform)
        .build(&app)
        .map_err(|e| e.to_string())?;

    let rotate_submenu =
        SubmenuBuilder::new(&app, crate::native_l10n::pin_rotate_submenu_label(rot))
            .item(&item_dir_0)
            .item(&item_dir_90)
            .item(&item_dir_180)
            .item(&item_dir_270)
            .separator()
            .item(&item_rot_180)
            .item(&item_flip_h)
            .item(&item_flip_v)
            .build()
            .map_err(|e| e.to_string())?;

    let item_zoom_in = MenuItem::with_id(
        &app,
        id("zoom_in"),
        tr("放大 +10% (+)"),
        can_transform,
        None::<&str>,
    )
    .map_err(|e| e.to_string())?;
    let item_zoom_out = MenuItem::with_id(
        &app,
        id("zoom_out"),
        tr("缩小 -10% (-)"),
        can_transform,
        None::<&str>,
    )
    .map_err(|e| e.to_string())?;
    let item_op_100 = CheckMenuItemBuilder::with_id(id("opacity_100"), tr("不透明度 100%"))
        .checked((meta.opacity - 1.0).abs() < 0.05)
        .build(&app)
        .map_err(|e| e.to_string())?;
    let item_op_80 = CheckMenuItemBuilder::with_id(id("opacity_80"), tr("不透明度 80%"))
        .checked((meta.opacity - 0.8).abs() < 0.05)
        .build(&app)
        .map_err(|e| e.to_string())?;
    let item_op_60 = CheckMenuItemBuilder::with_id(id("opacity_60"), tr("不透明度 60%"))
        .checked((meta.opacity - 0.6).abs() < 0.05)
        .build(&app)
        .map_err(|e| e.to_string())?;
    let item_op_40 = CheckMenuItemBuilder::with_id(id("opacity_40"), tr("不透明度 40%"))
        .checked((meta.opacity - 0.4).abs() < 0.05)
        .build(&app)
        .map_err(|e| e.to_string())?;

    let view_submenu = SubmenuBuilder::new(
        &app,
        crate::native_l10n::pin_view_submenu_label(
            (meta.scale * 100.0).round() as u32,
            (meta.opacity * 100.0).round() as u32,
        ),
    )
    .item(&item_zoom_in)
    .item(&item_zoom_out)
    .separator()
    .item(&item_op_100)
    .item(&item_op_80)
    .item(&item_op_60)
    .item(&item_op_40)
    .build()
    .map_err(|e| e.to_string())?;

    let item_thumb = CheckMenuItemBuilder::with_id(id("toggle_thumbnail"), tr("缩略图模式 (M)"))
        .checked(meta.thumbnail_mode)
        .build(&app)
        .map_err(|e| e.to_string())?;
    let item_lock = CheckMenuItemBuilder::with_id(id("toggle_lock"), tr("锁定位置与缩放 (L)"))
        .checked(meta.locked)
        .build(&app)
        .map_err(|e| e.to_string())?;
    let item_gray = CheckMenuItemBuilder::with_id(id("toggle_grayscale"), tr("灰阶对比 (G)"))
        .checked(meta.grayscale)
        .build(&app)
        .map_err(|e| e.to_string())?;
    let item_collapse =
        CheckMenuItemBuilder::with_id(id("toggle_collapse"), tr("折叠为标题条 (Space)"))
            .checked(meta.collapsed)
            .build(&app)
            .map_err(|e| e.to_string())?;
    let item_ct = MenuItem::with_id(
        &app,
        id("enable_click_through"),
        tr("开启鼠标穿透 (Ctrl+Shift+T 恢复)"),
        !meta.click_through,
        None::<&str>,
    )
    .map_err(|e| e.to_string())?;
    let item_reset = MenuItem::with_id(
        &app,
        id("reset"),
        tr("恢复 100% 与原始方向 (0)"),
        true,
        None::<&str>,
    )
    .map_err(|e| e.to_string())?;
    let item_close =
        MenuItem::with_id(&app, id("close"), tr("关闭贴图 (Esc)"), true, None::<&str>)
            .map_err(|e| e.to_string())?;

    let mut builder = MenuBuilder::new(&app);
    if let Some(ref copy_txt) = item_copy_text {
        builder = builder.item(copy_txt);
    }
    let menu = builder
        .item(&item_copy)
        .item(&item_save)
        .item(&item_beautify)
        .item(&item_reannotate)
        .item(&item_ocr)
        .item(&item_qr)
        .separator()
        .item(&item_dock)
        .item(&item_compare)
        .separator()
        .item(&item_rot_cw)
        .item(&item_rot_ccw)
        .item(&rotate_submenu)
        .item(&view_submenu)
        .separator()
        .item(&item_thumb)
        .item(&item_lock)
        .item(&item_gray)
        .item(&item_collapse)
        .item(&item_ct)
        .separator()
        .item(&item_reset)
        .item(&item_close)
        .build()
        .map_err(|e| format!("构建系统右键菜单失败: {e}"))?;

    win.popup_menu(&menu)
        .map_err(|e| format!("弹出贴图右键菜单失败: {e}"))?;
    Ok(())
}

#[tauri::command]
pub fn list_pin_groups(state: State<'_, AppState>) -> Result<Vec<PinGroupInfo>, String> {
    let guard = state
        .pin_groups
        .lock()
        .map_err(|_| "pin_groups lock poisoned".to_string())?;
    Ok(guard.clone())
}

#[tauri::command]
pub async fn create_pin_group(app: AppHandle, name: String) -> Result<PinGroupInfo, String> {
    let trimmed = name.trim().to_string();
    if trimmed.is_empty() {
        return Err("分组名称不能为空".to_string());
    }
    let app_bg = app.clone();
    let info = tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let mut groups = st
            .pin_groups
            .lock()
            .map_err(|_| "pin_groups lock poisoned".to_string())?;
        let info = PinGroupInfo {
            id: format!("grp_{}", uuid::Uuid::new_v4().simple()),
            name: trimmed,
            visible: true,
            created_at: now_epoch_ms(),
        };
        groups.push(info.clone());
        st.persist_pin_groups(&groups);
        Ok::<PinGroupInfo, String>(info)
    })
    .await
    .map_err(|e| format!("创建分组线程异常: {e}"))??;
    let _ = app.emit("pin-groups-updated", true);
    Ok(info)
}

#[tauri::command]
pub async fn assign_pin_to_group(
    app: AppHandle,
    state: State<'_, AppState>,
    pin_id: String,
    group_id: String,
) -> Result<PinWindowMeta, String> {
    let valid_group = state.resolve_valid_pin_group_id(&group_id);
    let group_visible = state
        .pin_groups
        .lock()
        .map(|groups| {
            groups
                .iter()
                .find(|g| g.id == valid_group)
                .map(|g| g.visible)
                .unwrap_or(true)
        })
        .unwrap_or(true);
    let all_hidden = state.all_pins_hidden.lock().map(|h| *h).unwrap_or(false);

    let updated = {
        let mut pins = state
            .pins
            .lock()
            .map_err(|_| "pins lock poisoned".to_string())?;
        let meta = pins
            .iter_mut()
            .find(|p| p.pin_id == pin_id)
            .ok_or_else(|| "未找到目标贴图".to_string())?;
        meta.group_id = valid_group;
        meta.clone()
    };

    if let Some(win) = app.get_webview_window(&updated.window_label) {
        if group_visible && !all_hidden {
            windows::show_pin_window_if_allowed(&app, &win, &updated.window_label);
        } else {
            let _ = win.hide();
        }
    }
    let _ = app.emit("pins-updated", true);
    Ok(updated)
}

#[tauri::command]
pub async fn toggle_pin_group_visibility(
    app: AppHandle,
    state: State<'_, AppState>,
    group_id: String,
) -> Result<bool, String> {
    let app_bg = app.clone();
    let gid = group_id.clone();
    let next_visible = tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let mut groups = st
            .pin_groups
            .lock()
            .map_err(|_| "pin_groups lock poisoned".to_string())?;
        let grp = groups
            .iter_mut()
            .find(|g| g.id == gid)
            .ok_or_else(|| "未找到目标分组".to_string())?;
        grp.visible = !grp.visible;
        let vis = grp.visible;
        st.persist_pin_groups(&groups);
        Ok::<bool, String>(vis)
    })
    .await
    .map_err(|e| format!("切换分组可见性线程异常: {e}"))??;

    let cleared_global_hide = if next_visible {
        state
            .all_pins_hidden
            .lock()
            .map(|mut h| {
                let prev = *h;
                *h = false;
                prev
            })
            .unwrap_or(false)
    } else {
        false
    };

    let visible_group_ids: std::collections::HashSet<String> = state
        .pin_groups
        .lock()
        .map(|groups| {
            groups
                .iter()
                .filter(|g| g.visible)
                .map(|g| g.id.clone())
                .collect()
        })
        .unwrap_or_default();
    let pins = state.pins.lock().map(|p| p.clone()).unwrap_or_default();
    for meta in &pins {
        let should_update = meta.group_id == group_id
            || (cleared_global_hide && visible_group_ids.contains(&meta.group_id));
        if !should_update {
            continue;
        }
        let target_vis = if meta.group_id == group_id {
            next_visible
        } else {
            true
        };
        if let Some(win) = app.get_webview_window(&meta.window_label) {
            if target_vis {
                windows::show_pin_window_if_allowed(&app, &win, &meta.window_label);
            } else {
                let _ = win.hide();
            }
        }
    }

    let _ = app.emit("pin-groups-updated", true);
    let _ = app.emit("pins-updated", true);
    Ok(next_visible)
}

// ============================================================================
// Item 8 (v1.17): Dynamic Animated GIF/APNG/WebP & Looping Video Pin Windows
// + Screen-Edge Magnetic Auto-Hide / Peek Tab Docking
// ============================================================================

const MAX_INLINE_ANIM_BYTES: usize = 12 * 1024 * 1024;
const DEFAULT_EDGE_SNAP_THRESHOLD_LOGICAL: i32 = 12;
const DEFAULT_EDGE_PEEK_THICKNESS_LOGICAL: f64 = 8.0;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PinDynamicMediaState {
    pub pin_id: String,
    pub media_kind: String,
    pub is_video: bool,
    pub media_id: String,
    pub source_path: String,
    pub file_name: String,
    pub width: u32,
    pub height: u32,
    pub frame_count: u32,
    pub duration_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inline_data_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PinDynamicMediaPinResult {
    pub meta: PinWindowMeta,
    pub dynamic_media: PinDynamicMediaState,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PinDecodedAnimFrame {
    pub pin_id: String,
    pub frame_id: String,
    pub frame_index: u32,
    pub frame_count: u32,
    pub delay_ms: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PinEdgeDockState {
    pub pin_id: String,
    pub edge: String,
    pub peek_collapsed: bool,
    pub locked: bool,
    pub accent_color: String,
    pub label: String,
    pub restored_x: i32,
    pub restored_y: i32,
    pub restored_width: u32,
    pub restored_height: u32,
    pub monitor_x: i32,
    pub monitor_y: i32,
    pub monitor_width: u32,
    pub monitor_height: u32,
    pub scale_factor: f64,
}

impl PinEdgeDockState {
    fn undocked(pin_id: String) -> Self {
        Self {
            pin_id,
            edge: "none".to_string(),
            peek_collapsed: false,
            locked: false,
            accent_color: "#38bdf8".to_string(),
            label: "置顶贴图".to_string(),
            restored_x: 0,
            restored_y: 0,
            restored_width: 320,
            restored_height: 240,
            monitor_x: 0,
            monitor_y: 0,
            monitor_width: 1920,
            monitor_height: 1080,
            scale_factor: 1.0,
        }
    }
}

static PIN_DYNAMIC_MEDIA: OnceLock<Mutex<HashMap<String, PinDynamicMediaState>>> = OnceLock::new();
static PIN_EDGE_DOCK_STATE: OnceLock<Mutex<HashMap<String, PinEdgeDockState>>> = OnceLock::new();
static PIN_STEP_FRAME_IDS: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();

fn pin_dynamic_media_map() -> &'static Mutex<HashMap<String, PinDynamicMediaState>> {
    PIN_DYNAMIC_MEDIA.get_or_init(|| Mutex::new(HashMap::new()))
}

fn pin_edge_dock_map() -> &'static Mutex<HashMap<String, PinEdgeDockState>> {
    PIN_EDGE_DOCK_STATE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn pin_step_frame_map() -> &'static Mutex<HashMap<String, String>> {
    PIN_STEP_FRAME_IDS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn cleanup_pin_v17_state(pin_id: &str) {
    if let Ok(mut map) = pin_dynamic_media_map().lock() {
        map.remove(pin_id);
    }
    if let Ok(mut map) = pin_edge_dock_map().lock() {
        map.remove(pin_id);
    }
    if let Ok(mut map) = pin_step_frame_map().lock() {
        map.remove(pin_id);
    }
}

fn clear_all_pin_v17_state() {
    if let Ok(mut map) = pin_dynamic_media_map().lock() {
        map.clear();
    }
    if let Ok(mut map) = pin_edge_dock_map().lock() {
        map.clear();
    }
    if let Ok(mut map) = pin_step_frame_map().lock() {
        map.clear();
    }
}

/// Classifies supported animated image / looping clip extensions (`gif`, `apng`, `webp`, `mp4`, `webm`).
pub fn classify_dynamic_pin_media_kind(path: &Path) -> Option<(&'static str, bool)> {
    let ext = path.extension()?.to_str()?.trim().to_ascii_lowercase();
    match ext.as_str() {
        "gif" => Some(("gif", false)),
        "apng" | "png" => Some(("apng", false)),
        "webp" => Some(("webp", false)),
        "mp4" | "m4v" | "mov" => Some(("mp4", true)),
        "webm" => Some(("webm", true)),
        _ => None,
    }
}

fn decode_animated_image_frames(
    path: &Path,
    media_kind: &str,
    max_frames: usize,
) -> Result<Vec<(RgbaFrame, u32)>, String> {
    let bytes = fs::read(path).map_err(|e| format!("读取动图文件失败: {e}"))?;
    let mut out: Vec<(RgbaFrame, u32)> = Vec::new();

    match media_kind {
        "gif" => {
            let dec = image::codecs::gif::GifDecoder::new(Cursor::new(&bytes))
                .map_err(|e| format!("解码 GIF 动图失败: {e}"))?;
            let frames = dec
                .into_frames()
                .collect_frames()
                .map_err(|e| format!("读取 GIF 帧序列失败: {e}"))?;
            for fr in frames.into_iter().take(max_frames) {
                let (num, den) = fr.delay().numer_denom_ms();
                let delay_ms = (num / den.max(1)).clamp(20, 4000);
                let buf = fr.into_buffer();
                let (w, h) = buf.dimensions();
                if let Ok(rgba) = RgbaFrame::new(w, h, buf.into_raw()) {
                    out.push((rgba, delay_ms));
                }
            }
        }
        "webp" => {
            let dec = image::codecs::webp::WebPDecoder::new(Cursor::new(&bytes))
                .map_err(|e| format!("解码 WebP 动图失败: {e}"))?;
            if dec.has_animation() {
                let frames = dec
                    .into_frames()
                    .collect_frames()
                    .map_err(|e| format!("读取 WebP 帧序列失败: {e}"))?;
                for fr in frames.into_iter().take(max_frames) {
                    let (num, den) = fr.delay().numer_denom_ms();
                    let delay_ms = (num / den.max(1)).clamp(20, 4000);
                    let buf = fr.into_buffer();
                    let (w, h) = buf.dimensions();
                    if let Ok(rgba) = RgbaFrame::new(w, h, buf.into_raw()) {
                        out.push((rgba, delay_ms));
                    }
                }
            }
        }
        "apng" => {
            let dec = image::codecs::png::PngDecoder::new(Cursor::new(&bytes))
                .map_err(|e| format!("解码 APNG 动图失败: {e}"))?;
            if dec.is_apng().unwrap_or(false) {
                let apng = dec.apng().map_err(|e| format!("打开 APNG 帧流失败: {e}"))?;
                let frames = apng
                    .into_frames()
                    .collect_frames()
                    .map_err(|e| format!("读取 APNG 帧序列失败: {e}"))?;
                for fr in frames.into_iter().take(max_frames) {
                    let (num, den) = fr.delay().numer_denom_ms();
                    let delay_ms = (num / den.max(1)).clamp(20, 4000);
                    let buf = fr.into_buffer();
                    let (w, h) = buf.dimensions();
                    if let Ok(rgba) = RgbaFrame::new(w, h, buf.into_raw()) {
                        out.push((rgba, delay_ms));
                    }
                }
            }
        }
        _ => {}
    }

    if out.is_empty() {
        let single = decode_image_file(path).map_err(|e| format!("解码静态首帧失败: {e}"))?;
        out.push((single, 100));
    }
    Ok(out)
}

/// Detects whether a pin window's outer bounding box is within `threshold_px` of the monitor's
/// top, left, or right screen edges (`"top" | "left" | "right" | "none"`).
#[allow(clippy::too_many_arguments)]
pub fn detect_magnetic_screen_edge(
    win_x: i32,
    win_y: i32,
    win_w: u32,
    _win_h: u32,
    mon_x: i32,
    mon_y: i32,
    mon_w: u32,
    _mon_h: u32,
    threshold_px: i32,
) -> &'static str {
    let thresh = threshold_px.max(1);
    let dist_top = (win_y - mon_y).abs();
    let dist_left = (win_x - mon_x).abs();
    let mon_right = mon_x.saturating_add(i32::try_from(mon_w).unwrap_or(1920));
    let win_right = win_x.saturating_add(i32::try_from(win_w).unwrap_or(100));
    let dist_right = (mon_right - win_right).abs();

    let mut best_edge = "none";
    let mut best_dist = thresh + 1;

    if win_y <= mon_y + thresh && dist_top < best_dist {
        best_dist = dist_top;
        best_edge = "top";
    }
    if win_x <= mon_x + thresh && dist_left < best_dist {
        best_dist = dist_left;
        best_edge = "left";
    }
    if win_right >= mon_right - thresh && dist_right < best_dist {
        best_edge = "right";
    }
    best_edge
}

/// Computes the collapsed sleek glowing edge-peek strip rect `(x, y, width, height)` for a docked pin.
#[allow(clippy::too_many_arguments)]
pub fn compute_edge_peek_rect(
    edge: &str,
    restored_x: i32,
    restored_y: i32,
    restored_w: u32,
    restored_h: u32,
    mon_x: i32,
    mon_y: i32,
    mon_w: u32,
    mon_h: u32,
    peek_thickness_px: u32,
) -> (i32, i32, u32, u32) {
    let thick = peek_thickness_px.clamp(6, 28);
    let mon_w_i = i32::try_from(mon_w).unwrap_or(1920);
    let mon_h_i = i32::try_from(mon_h).unwrap_or(1080);

    match edge {
        "top" => {
            let strip_w = restored_w.clamp(84, (mon_w / 3).max(160));
            let center_x = restored_x.saturating_add((restored_w / 2) as i32);
            let x = center_x
                .saturating_sub((strip_w / 2) as i32)
                .clamp(mon_x + 8, (mon_x + mon_w_i - strip_w as i32 - 8).max(mon_x));
            (x, mon_y, strip_w, thick)
        }
        "left" => {
            let strip_h = restored_h.clamp(84, (mon_h / 3).max(160));
            let center_y = restored_y.saturating_add((restored_h / 2) as i32);
            let y = center_y
                .saturating_sub((strip_h / 2) as i32)
                .clamp(mon_y + 8, (mon_y + mon_h_i - strip_h as i32 - 8).max(mon_y));
            (mon_x, y, thick, strip_h)
        }
        "right" => {
            let strip_h = restored_h.clamp(84, (mon_h / 3).max(160));
            let center_y = restored_y.saturating_add((restored_h / 2) as i32);
            let y = center_y
                .saturating_sub((strip_h / 2) as i32)
                .clamp(mon_y + 8, (mon_y + mon_h_i - strip_h as i32 - 8).max(mon_y));
            let x = (mon_x + mon_w_i).saturating_sub(thick as i32);
            (x, y, thick, strip_h)
        }
        _ => (restored_x, restored_y, restored_w, restored_h),
    }
}

/// Computes the hover-expanded full pin rect flush against the docked screen edge.
#[allow(clippy::too_many_arguments)]
pub fn compute_edge_expanded_rect(
    edge: &str,
    restored_x: i32,
    restored_y: i32,
    restored_w: u32,
    restored_h: u32,
    mon_x: i32,
    mon_y: i32,
    mon_w: u32,
    mon_h: u32,
) -> (i32, i32, u32, u32) {
    let mon_w_i = i32::try_from(mon_w).unwrap_or(1920);
    let mon_h_i = i32::try_from(mon_h).unwrap_or(1080);
    let w = restored_w.min(mon_w.max(64));
    let h = restored_h.min(mon_h.max(48));

    match edge {
        "top" => {
            let x = restored_x.clamp(mon_x, (mon_x + mon_w_i - w as i32).max(mon_x));
            (x, mon_y, w, h)
        }
        "left" => {
            let y = restored_y.clamp(mon_y, (mon_y + mon_h_i - h as i32).max(mon_y));
            (mon_x, y, w, h)
        }
        "right" => {
            let y = restored_y.clamp(mon_y, (mon_y + mon_h_i - h as i32).max(mon_y));
            let x = (mon_x + mon_w_i - w as i32).max(mon_x);
            (x, y, w, h)
        }
        _ => (restored_x, restored_y, w, h),
    }
}

/// Pins an animated GIF / APNG / WebP image or short looping MP4 / WebM video clip as a topmost
/// floating pin window with interactive playback controls.
#[tauri::command]
pub async fn pin_animated_media_file(
    app: AppHandle,
    state: State<'_, AppState>,
    file_path: String,
    rect: Option<RectArea>,
) -> Result<PinDynamicMediaPinResult, String> {
    let app_check = app.clone();
    let unlocked = tauri::async_runtime::spawn_blocking(move || {
        app_check
            .state::<AppState>()
            .is_pro_feature_unlocked(ProFeatureKey::UnlimitedPin)
    })
    .await
    .map_err(|e| format!("校验贴图授权失败: {e}"))?;

    if !unlocked {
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
        let _ = windows::open_paywall_window(&app);
        return Err("免费版同时支持 5 张置顶贴图，升级专业版可解锁不限张数贴图".to_string());
    }

    let normalized = normalize_local_image_path(&file_path);
    let pb = PathBuf::from(&normalized);
    if !pb.is_file() {
        return Err("指定的动图或视频文件不存在".to_string());
    }
    let Some((media_kind, is_video)) = classify_dynamic_pin_media_kind(&pb) else {
        return Err("仅支持 GIF / APNG / WebP 动图或 MP4 / WebM 短视频置顶贴图".to_string());
    };

    let file_name = pb
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("动态贴图")
        .to_string();

    let app_bg = app.clone();
    let pb_bg = pb.clone();
    let kind_str = media_kind.to_string();
    let (poster_frame, frame_count, duration_ms, inline_data_url) =
        tauri::async_runtime::spawn_blocking(move || -> Result<_, String> {
            if is_video {
                let st = app_bg.state::<AppState>();
                let probe_opt = st.media_manager.probe_video(&pb_bg).ok();
                let cover = st
                    .media_manager
                    .extract_cover_rgba(&pb_bg, 0, 960)
                    .unwrap_or_else(|_| {
                        let w = probe_opt.as_ref().map(|p| p.width).unwrap_or(640).clamp(160, 960);
                        let h = probe_opt.as_ref().map(|p| p.height).unwrap_or(360).clamp(120, 640);
                        let mut buf = vec![0u8; (w as usize) * (h as usize) * 4];
                        for px in buf.chunks_mut(4) {
                            px[0] = 15;
                            px[1] = 23;
                            px[2] = 42;
                            px[3] = 255;
                        }
                        RgbaFrame::new(w, h, buf).expect("fallback video poster")
                    });
                let dur = probe_opt.map(|p| p.duration_ms).unwrap_or(0);
                Ok((cover, 0u32, dur, None))
            } else {
                let frames = decode_animated_image_frames(&pb_bg, &kind_str, 300)?;
                let count = frames.len() as u32;
                let total_ms: u64 = frames.iter().map(|(_, d)| u64::from(*d)).sum();
                let poster = frames[0].0.clone();
                let inline = if let Ok(meta) = fs::metadata(&pb_bg) {
                    if (meta.len() as usize) <= MAX_INLINE_ANIM_BYTES {
                        let mime = match kind_str.as_str() {
                            "gif" => "image/gif",
                            "webp" => "image/webp",
                            _ => "image/png",
                        };
                        fs::read(&pb_bg)
                            .ok()
                            .map(|b| format!("data:{mime};base64,{}", BASE64_STANDARD.encode(&b)))
                    } else {
                        None
                    }
                } else {
                    None
                };
                Ok((poster, count, total_ms, inline))
            }
        })
        .await
        .map_err(|e| format!("解析动态贴图文件线程异常: {e}"))??;

    let (w, h) = (poster_frame.width, poster_frame.height);
    let media_id = state.register_media_file(&pb);
    let (frame_id, entry) = {
        let mut store = state
            .frames
            .lock()
            .map_err(|_| "frame store lock poisoned".to_string())?;
        let (fid, ent) = store.insert_and_get_entry(poster_frame, "pin_dyn");
        store.mark_pinned(&fid);
        (fid, ent)
    };
    tauri::async_runtime::spawn_blocking(move || {
        let _ = entry.encoded_png();
    });

    let meta = create_and_open_pin(&app, &state, frame_id, w, h, rect, false, None)?;
    let dyn_state = PinDynamicMediaState {
        pin_id: meta.pin_id.clone(),
        media_kind: media_kind.to_string(),
        is_video,
        media_id,
        source_path: pb.to_string_lossy().into_owned(),
        file_name,
        width: w,
        height: h,
        frame_count,
        duration_ms,
        inline_data_url,
    };
    if let Ok(mut map) = pin_dynamic_media_map().lock() {
        map.insert(meta.pin_id.clone(), dyn_state.clone());
    }
    let _ = app.emit("pin-dynamic-media-updated", &dyn_state);
    Ok(PinDynamicMediaPinResult {
        meta,
        dynamic_media: dyn_state,
    })
}

/// Returns dynamic animated media metadata (GIF/APNG/WebP/MP4/WebM) for a pin window, if any.
#[tauri::command]
pub fn get_pin_dynamic_media(pin_id: String) -> Result<Option<PinDynamicMediaState>, String> {
    let guard = pin_dynamic_media_map()
        .lock()
        .map_err(|_| "pin dynamic media lock poisoned".to_string())?;
    Ok(guard.get(&pin_id).cloned())
}

/// Decodes a single animation frame (`frame_index`) for frame-stepping paused GIF/APNG/WebP pins.
#[tauri::command]
pub async fn decode_pin_animated_frame(
    state: State<'_, AppState>,
    pin_id: String,
    frame_index: u32,
) -> Result<PinDecodedAnimFrame, String> {
    let media = pin_dynamic_media_map()
        .lock()
        .map_err(|_| "pin dynamic media lock poisoned".to_string())?
        .get(&pin_id)
        .cloned()
        .ok_or_else(|| "当前贴图不是动图贴图".to_string())?;
    if media.is_video {
        return Err("视频贴图请使用播放器逐帧步进控制".to_string());
    }

    let path = PathBuf::from(&media.source_path);
    let kind = media.media_kind.clone();
    let (frame, actual_idx, total_count, delay_ms) =
        tauri::async_runtime::spawn_blocking(move || -> Result<_, String> {
            let frames = decode_animated_image_frames(&path, &kind, 300)?;
            let total = frames.len().max(1) as u32;
            let idx = frame_index % total;
            let (rgba, d_ms) = frames[idx as usize].clone();
            Ok((rgba, idx, total, d_ms))
        })
        .await
        .map_err(|e| format!("逐帧解码动图线程异常: {e}"))??;

    let width = frame.width;
    let height = frame.height;
    let prev_step_fid = pin_step_frame_map()
        .lock()
        .ok()
        .and_then(|g| g.get(&pin_id).cloned());
    let (frame_id, entry) = {
        let mut store = state
            .frames
            .lock()
            .map_err(|_| "frames lock poisoned".to_string())?;
        if let Some(old) = prev_step_fid.as_deref() {
            store.remove(old);
        }
        store.insert_and_get_entry(frame, "pin_step")
    };
    if let Ok(mut map) = pin_step_frame_map().lock() {
        map.insert(pin_id.clone(), frame_id.clone());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let _ = entry.encoded_png();
    });

    Ok(PinDecodedAnimFrame {
        pin_id,
        frame_id,
        frame_index: actual_idx,
        frame_count: total_count,
        delay_ms,
        width,
        height,
    })
}

/// Returns current screen-edge magnetic auto-hide / peek docking state for a pin window.
#[tauri::command]
pub fn get_pin_edge_dock_state(pin_id: String) -> Result<PinEdgeDockState, String> {
    let guard = pin_edge_dock_map()
        .lock()
        .map_err(|_| "pin edge dock lock poisoned".to_string())?;
    Ok(guard
        .get(&pin_id)
        .cloned()
        .unwrap_or_else(|| PinEdgeDockState::undocked(pin_id)))
}

/// Checks if a dragged pin window is within `snap_threshold_px` (default 12px) of the top, left,
/// or right monitor edges and snaps it into a sleek 8px glowing edge-peek strip.
#[tauri::command]
pub async fn check_and_dock_pin_to_edge(
    app: AppHandle,
    state: State<'_, AppState>,
    pin_id: String,
    snap_threshold_px: Option<i32>,
    accent_color: Option<String>,
    label: Option<String>,
) -> Result<PinEdgeDockState, String> {
    let meta = state
        .pins
        .lock()
        .map_err(|_| "pins lock poisoned".to_string())?
        .iter()
        .find(|p| p.pin_id == pin_id)
        .cloned()
        .ok_or_else(|| "未找到目标贴图窗口".to_string())?;

    if meta.locked || meta.collapsed || meta.thumbnail_mode {
        return get_pin_edge_dock_state(pin_id);
    }

    if let Ok(guard) = pin_edge_dock_map().lock() {
        if let Some(existing) = guard.get(&pin_id) {
            if existing.locked || existing.edge != "none" {
                return Ok(existing.clone());
            }
        }
    }

    let win = app
        .get_webview_window(&meta.window_label)
        .ok_or_else(|| "贴图窗口已关闭".to_string())?;
    let pos = win.outer_position().map_err(|e| e.to_string())?;
    let size = win.outer_size().map_err(|e| e.to_string())?;
    let mon = win
        .current_monitor()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "无法获取贴图所在显示器信息".to_string())?;

    let scale = mon.scale_factor().max(1.0);
    let mon_pos = mon.position();
    let mon_size = mon.size();
    let logical_thresh = snap_threshold_px
        .unwrap_or(DEFAULT_EDGE_SNAP_THRESHOLD_LOGICAL)
        .clamp(4, 48);
    let phys_thresh = (f64::from(logical_thresh) * scale).round() as i32;

    let edge = detect_magnetic_screen_edge(
        pos.x,
        pos.y,
        size.width,
        size.height,
        mon_pos.x,
        mon_pos.y,
        mon_size.width,
        mon_size.height,
        phys_thresh,
    );

    if edge == "none" {
        return Ok(PinEdgeDockState::undocked(pin_id));
    }

    let peek_thick = (DEFAULT_EDGE_PEEK_THICKNESS_LOGICAL * scale).round().max(8.0) as u32;
    let (px, py, pw, ph) = compute_edge_peek_rect(
        edge,
        pos.x,
        pos.y,
        size.width,
        size.height,
        mon_pos.x,
        mon_pos.y,
        mon_size.width,
        mon_size.height,
        peek_thick,
    );

    let _ = win.set_size(PhysicalSize::new(pw, ph));
    let _ = win.set_position(PhysicalPosition::new(px, py));

    let next_state = PinEdgeDockState {
        pin_id: pin_id.clone(),
        edge: edge.to_string(),
        peek_collapsed: true,
        locked: false,
        accent_color: accent_color
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "#38bdf8".to_string()),
        label: label
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "贴图".to_string()),
        restored_x: pos.x,
        restored_y: pos.y,
        restored_width: size.width,
        restored_height: size.height,
        monitor_x: mon_pos.x,
        monitor_y: mon_pos.y,
        monitor_width: mon_size.width,
        monitor_height: mon_size.height,
        scale_factor: scale,
    };

    if let Ok(mut guard) = pin_edge_dock_map().lock() {
        guard.insert(pin_id, next_state.clone());
    }
    let _ = app.emit("pin-edge-dock-updated", &next_state);
    Ok(next_state)
}

/// Smoothly expands a screen-edge docked pin on mouse hover or tucks it back to its 8px peek strip on leave.
#[tauri::command]
pub async fn set_pin_edge_peek_expanded(
    app: AppHandle,
    state: State<'_, AppState>,
    pin_id: String,
    expanded: bool,
) -> Result<PinEdgeDockState, String> {
    let window_label = state
        .pins
        .lock()
        .map_err(|_| "pins lock poisoned".to_string())?
        .iter()
        .find(|p| p.pin_id == pin_id)
        .map(|p| p.window_label.clone())
        .ok_or_else(|| "未找到目标贴图窗口".to_string())?;

    let current = get_pin_edge_dock_state(pin_id.clone())?;
    if current.edge == "none" {
        return Ok(current);
    }
    if !expanded && current.locked {
        return Ok(current);
    }

    let win = app
        .get_webview_window(&window_label)
        .ok_or_else(|| "贴图窗口已关闭".to_string())?;

    let (tx, ty, tw, th) = if expanded {
        compute_edge_expanded_rect(
            &current.edge,
            current.restored_x,
            current.restored_y,
            current.restored_width,
            current.restored_height,
            current.monitor_x,
            current.monitor_y,
            current.monitor_width,
            current.monitor_height,
        )
    } else {
        let peek_thick =
            (DEFAULT_EDGE_PEEK_THICKNESS_LOGICAL * current.scale_factor.max(1.0))
                .round()
                .max(8.0) as u32;
        compute_edge_peek_rect(
            &current.edge,
            current.restored_x,
            current.restored_y,
            current.restored_width,
            current.restored_height,
            current.monitor_x,
            current.monitor_y,
            current.monitor_width,
            current.monitor_height,
            peek_thick,
        )
    };

    let _ = win.set_size(PhysicalSize::new(tw, th));
    let _ = win.set_position(PhysicalPosition::new(tx, ty));

    let mut updated = current;
    updated.peek_collapsed = !expanded;
    if let Ok(mut guard) = pin_edge_dock_map().lock() {
        guard.insert(pin_id, updated.clone());
    }
    let _ = app.emit("pin-edge-dock-updated", &updated);
    Ok(updated)
}

/// Undocks a screen-edge docked pin window back into floating desktop coordinates (nudging inward
/// away from the magnetic edge) and optionally locks auto-docking off.
#[tauri::command]
pub async fn undock_pin_from_edge(
    app: AppHandle,
    state: State<'_, AppState>,
    pin_id: String,
    lock_undocked: Option<bool>,
) -> Result<PinEdgeDockState, String> {
    let window_label = state
        .pins
        .lock()
        .map_err(|_| "pins lock poisoned".to_string())?
        .iter()
        .find(|p| p.pin_id == pin_id)
        .map(|p| p.window_label.clone())
        .ok_or_else(|| "未找到目标贴图窗口".to_string())?;

    let current = get_pin_edge_dock_state(pin_id.clone())?;
    let scale = current.scale_factor.max(1.0);
    let nudge = (28.0 * scale).round() as i32;

    let mut rx = current.restored_x;
    let mut ry = current.restored_y;
    match current.edge.as_str() {
        "top" => ry = current.monitor_y.saturating_add(nudge),
        "left" => rx = current.monitor_x.saturating_add(nudge),
        "right" => {
            let mon_r = current
                .monitor_x
                .saturating_add(i32::try_from(current.monitor_width).unwrap_or(1920));
            rx = mon_r
                .saturating_sub(current.restored_width as i32)
                .saturating_sub(nudge)
                .max(current.monitor_x);
        }
        _ => {}
    }

    if current.edge != "none" {
        if let Some(win) = app.get_webview_window(&window_label) {
            let _ = win.set_size(PhysicalSize::new(
                current.restored_width.max(48),
                current.restored_height.max(36),
            ));
            let _ = win.set_position(PhysicalPosition::new(rx, ry));
        }
        if let Ok(mut pins) = state.pins.lock() {
            if let Some(p) = pins.iter_mut().find(|p| p.pin_id == pin_id) {
                p.x = rx;
                p.y = ry;
            }
        }
    }

    let next_state = PinEdgeDockState {
        edge: "none".to_string(),
        peek_collapsed: false,
        locked: lock_undocked.unwrap_or(false),
        restored_x: rx,
        restored_y: ry,
        ..current
    };
    if let Ok(mut guard) = pin_edge_dock_map().lock() {
        guard.insert(pin_id, next_state.clone());
    }
    let _ = app.emit("pin-edge-dock-updated", &next_state);
    Ok(next_state)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pin_dimensions_swap_width_and_height_at_90_and_270_degrees() {
        assert_eq!(compute_pin_dimensions(600, 300, 1.0, 0), (600, 300));
        assert_eq!(compute_pin_dimensions(600, 300, 1.0, 90), (300, 600));
        assert_eq!(compute_pin_dimensions(600, 300, 1.0, 180), (600, 300));
        assert_eq!(compute_pin_dimensions(600, 300, 0.5, 270), (150, 300));
        assert_eq!(compute_pin_dimensions(600, 300, 1.0, -90), (300, 600));
        // Small screenshots keep compact natural dimensions down to 44x32
        assert_eq!(compute_pin_dimensions(60, 40, 1.0, 0), (60, 40));
        assert_eq!(compute_pin_dimensions(60, 40, 1.0, 90), (44, 60));
    }

    #[test]
    fn pin_context_menu_ids_round_trip_cleanly() {
        let encoded = encode_pin_menu_id("pin_abc123", "set_rot_270");
        assert_eq!(
            decode_pin_menu_id(&encoded),
            Some(("pin_abc123".to_string(), "set_rot_270".to_string()))
        );
        assert_eq!(decode_pin_menu_id("tray_capture"), None);
        assert_eq!(decode_pin_menu_id("pinctx|only_one"), None);
    }

    #[test]
    fn clamp_pin_dimensions_preserves_aspect_ratio_for_long_and_4k_images() {
        // 800x4000 long screenshot clamped to 960x720 -> 144x720 (exact 1:5 aspect ratio, never 800x720!)
        assert_eq!(
            clamp_pin_dimensions_preserving_aspect(800, 4000, 960, 720),
            (144, 720)
        );
        // 3840x2160 4K image clamped to 960x720 -> 960x540 (exact 16:9 aspect ratio)
        assert_eq!(
            clamp_pin_dimensions_preserving_aspect(3840, 2160, 960, 720),
            (960, 540)
        );
        // Small image stays untouched
        assert_eq!(
            clamp_pin_dimensions_preserving_aspect(320, 240, 960, 720),
            (320, 240)
        );
    }

    #[test]
    fn magnetic_screen_edge_detection_and_peek_strip_geometry_work_on_top_left_right() {
        assert_eq!(
            detect_magnetic_screen_edge(600, 8, 320, 200, 0, 0, 1920, 1080, 12),
            "top"
        );
        assert_eq!(
            detect_magnetic_screen_edge(6, 400, 320, 200, 0, 0, 1920, 1080, 12),
            "left"
        );
        assert_eq!(
            detect_magnetic_screen_edge(1592, 400, 320, 200, 0, 0, 1920, 1080, 12),
            "right"
        );
        assert_eq!(
            detect_magnetic_screen_edge(500, 400, 320, 200, 0, 0, 1920, 1080, 12),
            "none"
        );

        let (px, py, pw, ph) =
            compute_edge_peek_rect("right", 1592, 400, 320, 200, 0, 0, 1920, 1080, 8);
        assert_eq!((px, pw), (1912, 8));
        assert!(ph >= 84 && py >= 8);

        let (tx, ty, tw, th) =
            compute_edge_peek_rect("top", 600, 4, 320, 200, 0, 0, 1920, 1080, 8);
        assert_eq!((ty, th), (0, 8));
        assert!(tw >= 84 && tx >= 8);
    }

    #[test]
    fn classify_dynamic_pin_media_recognizes_animated_and_video_clips() {
        assert_eq!(
            classify_dynamic_pin_media_kind(Path::new("demo.gif")),
            Some(("gif", false))
        );
        assert_eq!(
            classify_dynamic_pin_media_kind(Path::new("clip.webp")),
            Some(("webp", false))
        );
        assert_eq!(
            classify_dynamic_pin_media_kind(Path::new("loop.mp4")),
            Some(("mp4", true))
        );
        assert_eq!(
            classify_dynamic_pin_media_kind(Path::new("preview.webm")),
            Some(("webm", true))
        );
        assert_eq!(classify_dynamic_pin_media_kind(Path::new("notes.txt")), None);
    }
}
