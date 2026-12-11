use crate::commands::capture::{open_frame_in_reannotate_overlay_async, save_frame_with_policy};
use crate::state::AppState;
use crate::windows;
use pinshot_core::{
    render_beautified_rgba, BeautifyConfig, CaptureSessionData, PinGroupInfo, PinWindowMeta,
    ProFeatureKey, RectArea, DEFAULT_PIN_GROUP_ID,
};
use pinshot_platform::{
    copy_rgba_to_clipboard, now_epoch_ms, read_clipboard_payload, render_text_card_rgba,
    ClipboardPayload, RgbaFrame,
};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};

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

    let (x, y, target_w, target_h) = if let Some(r) = rect {
        (r.x, r.y, r.width.max(80), r.height.max(60))
    } else {
        let count = state.pins.lock().map(|p| p.len() as i32).unwrap_or(0);
        let offset = (count % 6) * 28;
        (
            120 + offset,
            120 + offset,
            width.clamp(140, 960),
            height.clamp(80, 720),
        )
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
        scale: 1.0,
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

    windows::open_pin_window(app, &meta)?;
    if let Ok(mut pins) = state.pins.lock() {
        pins.push(meta.clone());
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
    let quarter = rotation_deg.rem_euclid(360);
    let (bw, bh) = if quarter == 90 || quarter == 270 {
        (original_height, original_width)
    } else {
        (original_width, original_height)
    };
    let w = ((f64::from(bw) * clamped).round() as u32).max(80);
    let h = ((f64::from(bh) * clamped).round() as u32).max(60);
    (w, h)
}

/// Updates an existing pin's backing image frame in place after re-annotation (no duplicate window or free-limit hit).
pub fn replace_existing_pin_frame(
    app: &AppHandle,
    state: &AppState,
    pin_id: &str,
    new_frame: RgbaFrame,
) -> Result<PinWindowMeta, String> {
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
        let meta = pins
            .iter_mut()
            .find(|p| p.pin_id == pin_id)
            .ok_or_else(|| "原置顶贴图已关闭，请重新贴图".to_string())?;
        let old_id = std::mem::replace(&mut meta.frame_id, new_frame_id);
        meta.original_width = new_w;
        meta.original_height = new_h;
        let (tw, th) = compute_pin_dimensions(new_w, new_h, meta.scale, meta.rotation_deg);
        meta.width = tw;
        meta.height = th;
        meta.is_text_card = false;
        meta.card_text = None;
        (old_id, meta.clone())
    };

    if old_frame_id != updated.frame_id {
        if let Ok(mut store) = state.frames.lock() {
            store.remove(&old_frame_id);
        }
    }
    windows::update_pin_window_geometry(app, &updated);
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
    let updated = {
        let mut pins = state
            .pins
            .lock()
            .map_err(|_| "pins lock poisoned".to_string())?;
        let meta = pins
            .iter_mut()
            .find(|p| p.pin_id == pin_id)
            .ok_or_else(|| "未找到目标贴图窗口".to_string())?;

        if let Some(lk) = locked {
            meta.locked = lk;
        }
        if !meta.locked {
            if let Some(rot) = rotation_deg {
                meta.rotation_deg = rot.rem_euclid(360);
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
        meta.clone()
    };

    windows::update_pin_window_geometry(&app, &updated);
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

    let pins = state
        .pins
        .lock()
        .map(|p| p.clone())
        .unwrap_or_default();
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
        windows::close_window_if_open(&app, &meta.window_label);
        if let Ok(mut frames) = state.frames.lock() {
            frames.remove(&meta.frame_id);
        }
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
    for meta in drained {
        windows::close_window_if_open(&app, &meta.window_label);
        if let Ok(mut frames) = state.frames.lock() {
            frames.remove(&meta.frame_id);
        }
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

    open_frame_in_reannotate_overlay_async(&app, &state, (*frame).clone(), "reannotate", Some(pin_id))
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
    let settings = state
        .settings
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default();

    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut frame = (*arc_frame).clone();
        if let Some(cfg) = beautify {
            if cfg.enabled
                && app_bg
                    .state::<AppState>()
                    .is_pro_feature_unlocked(ProFeatureKey::AdvancedAnnotation)
            {
                let (rgba, w, h) =
                    render_beautified_rgba(&frame.rgba, frame.width, frame.height, &cfg)?;
                frame = RgbaFrame::new(w, h, rgba).map_err(|e| e.to_string())?;
            }
        }
        save_frame_with_policy(&frame, "Pin", &settings, target_path.as_deref())
    })
    .await
    .map_err(|e| format!("保存贴图线程异常: {e}"))?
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
    tauri::async_runtime::spawn_blocking(move || {
        copy_rgba_to_clipboard(&frame).map_err(|e| format!("复制贴图失败: {e}"))
    })
    .await
    .map_err(|e| format!("复制贴图线程异常: {e}"))?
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
    let all_hidden = state
        .all_pins_hidden
        .lock()
        .map(|h| *h)
        .unwrap_or(false);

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

    if next_visible {
        if let Ok(mut h) = state.all_pins_hidden.lock() {
            *h = false;
        }
    }

    let pins = state.pins.lock().map(|p| p.clone()).unwrap_or_default();
    for meta in pins.iter().filter(|p| p.group_id == group_id) {
        if let Some(win) = app.get_webview_window(&meta.window_label) {
            if next_visible {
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
    }
}
