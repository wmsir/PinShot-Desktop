use crate::commands::capture::open_frame_in_reannotate_overlay_async;
use crate::commands::pin::create_and_open_pin;
use crate::state::AppState;
use crate::windows;
use pinshot_core::{
    classify_clipboard_text, compute_clipboard_rgba_hash, compute_clipboard_text_hash,
    filter_clipboard_entries, make_clipboard_preview, CaptureSessionData, ClipboardEntry,
    ClipboardItemKind, ClipboardMonitorStatus, PinWindowMeta, ProFeatureKey,
    CLIPBOARD_PREVIEW_CHARS, MAX_CLIPBOARD_TEXT_CHARS,
};
use pinshot_platform::{
    clipboard_change_token, copy_rgba_to_clipboard, copy_text_to_clipboard, now_epoch_ms,
    read_clipboard_payload, render_text_card_rgba, ClipboardPayload,
};
use std::fs;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

fn build_status(state: &AppState) -> ClipboardMonitorStatus {
    let settings = state
        .settings
        .lock()
        .map(|s| (s.clipboard_history_enabled, s.clipboard_max_items))
        .unwrap_or((true, 200));
    let (total_items, pinned_items) = state
        .clipboard_entries
        .lock()
        .map(|list| {
            let pinned = list.iter().filter(|e| e.pinned).count();
            (list.len(), pinned)
        })
        .unwrap_or((0, 0));
    ClipboardMonitorStatus {
        enabled: settings.0,
        paused: state.clipboard_paused.load(Ordering::SeqCst),
        total_items,
        pinned_items,
        max_items: settings.1,
    }
}

/// Spawns a lightweight lock-free background clipboard watcher thread.
/// On Windows (`GetClipboardSequenceNumber`) and macOS (`NSPasteboard.changeCount`) it NEVER opens
/// or locks the OS clipboard until a real change occurs, guaranteeing zero contention with other apps.
pub fn spawn_clipboard_watcher(app: AppHandle) {
    let _ = thread::Builder::new()
        .name("pinshot-clipboard-watcher".to_string())
        .spawn(move || {
            let mut last_token: Option<u64> = clipboard_change_token();
            loop {
                let token_supported = last_token.is_some() || clipboard_change_token().is_some();
                thread::sleep(Duration::from_millis(if token_supported { 650 } else { 1200 }));

                let Some(state) = app.try_state::<AppState>() else {
                    continue;
                };
                let consented = state
                    .privacy_consent
                    .lock()
                    .map(|c| c.accepted)
                    .unwrap_or(false);
                if !consented {
                    last_token = clipboard_change_token();
                    continue;
                }

                let (enabled, capture_images) = state
                    .settings
                    .lock()
                    .map(|s| (s.clipboard_history_enabled, s.clipboard_capture_images))
                    .unwrap_or((true, true));
                let paused = state.clipboard_paused.load(Ordering::SeqCst);
                let current_token = clipboard_change_token();

                if !enabled || paused {
                    last_token = current_token;
                    continue;
                }

                if let Some(tok) = current_token {
                    if last_token == Some(tok) {
                        continue;
                    }
                    last_token = Some(tok);
                }

                let Ok(payload) = read_clipboard_payload() else {
                    continue;
                };

                let last_hash = state
                    .clipboard_last_hash
                    .lock()
                    .ok()
                    .and_then(|g| g.clone());

                match payload {
                    ClipboardPayload::Text(text) => {
                        if text.trim().is_empty() {
                            continue;
                        }
                        let clipped: String = text.chars().take(MAX_CLIPBOARD_TEXT_CHARS).collect();
                        let hash = compute_clipboard_text_hash(&clipped);
                        if last_hash.as_deref() == Some(hash.as_str()) {
                            continue;
                        }
                        if state
                            .ingest_clipboard_text(clipped, String::new(), false)
                            .is_some()
                        {
                            let _ = app.emit("clipboard-updated", true);
                        }
                    }
                    ClipboardPayload::Image(frame) => {
                        if !capture_images || frame.width == 0 || frame.height == 0 {
                            continue;
                        }
                        let hash =
                            compute_clipboard_rgba_hash(frame.width, frame.height, &frame.rgba);
                        if last_hash.as_deref() == Some(hash.as_str()) {
                            continue;
                        }
                        if state.ingest_clipboard_image(&frame).is_some() {
                            let _ = app.emit("clipboard-updated", true);
                        }
                    }
                    ClipboardPayload::Empty => {}
                }
            }
        });
}

#[tauri::command]
pub fn list_clipboard_entries(
    state: State<'_, AppState>,
    query: Option<String>,
    kind: Option<ClipboardItemKind>,
    pinned_only: Option<bool>,
) -> Result<Vec<ClipboardEntry>, String> {
    let guard = state
        .clipboard_entries
        .lock()
        .map_err(|_| "clipboard_entries lock poisoned".to_string())?;
    Ok(filter_clipboard_entries(
        &guard,
        query.as_deref().unwrap_or(""),
        kind,
        pinned_only.unwrap_or(false),
    ))
}

#[tauri::command]
pub fn get_clipboard_status(state: State<'_, AppState>) -> Result<ClipboardMonitorStatus, String> {
    Ok(build_status(&state))
}

#[tauri::command]
pub fn set_clipboard_paused(
    app: AppHandle,
    state: State<'_, AppState>,
    paused: bool,
) -> Result<ClipboardMonitorStatus, String> {
    state.clipboard_paused.store(paused, Ordering::SeqCst);
    let status = build_status(&state);
    let _ = app.emit("clipboard-updated", true);
    Ok(status)
}

#[tauri::command]
pub async fn copy_clipboard_entry(
    app: AppHandle,
    state: State<'_, AppState>,
    entry_id: String,
    plain_text: Option<bool>,
) -> Result<ClipboardEntry, String> {
    let entry = state
        .clipboard_entries
        .lock()
        .map_err(|_| "clipboard_entries lock poisoned".to_string())?
        .iter()
        .find(|e| e.id == entry_id)
        .cloned()
        .ok_or_else(|| "剪贴板记录不存在或已被清理".to_string())?;

    if let Ok(mut last) = state.clipboard_last_hash.lock() {
        *last = Some(entry.content_hash.clone());
    }

    let app_bg = app.clone();
    let entry_clone = entry.clone();
    let strip_format = plain_text.unwrap_or(false);
    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        if entry_clone.kind == ClipboardItemKind::Image {
            let st = app_bg.state::<AppState>();
            let frame = st
                .load_clipboard_frame(&entry_clone.id)
                .ok_or_else(|| "剪贴板图片文件已不存在".to_string())?;
            copy_rgba_to_clipboard(&frame).map_err(|e| format!("复制图片到剪贴板失败: {e}"))?;
        } else {
            let text = if strip_format {
                entry_clone
                    .text_content
                    .replace("\r\n", "\n")
                    .trim()
                    .to_string()
            } else {
                entry_clone.text_content.clone()
            };
            copy_text_to_clipboard(&text).map_err(|e| format!("复制文本到剪贴板失败: {e}"))?;
        }
        Ok(())
    })
    .await
    .map_err(|e| format!("复制剪贴板条目线程异常: {e}"))??;

    let updated = {
        let mut guard = state
            .clipboard_entries
            .lock()
            .map_err(|_| "clipboard_entries lock poisoned".to_string())?;
        if let Some(pos) = guard.iter().position(|e| e.id == entry_id) {
            let mut item = guard.remove(pos);
            item.updated_at = now_epoch_ms();
            item.copy_count = item.copy_count.saturating_add(1);
            let cloned = item.clone();
            guard.insert(0, item);
            state.persist_clipboard_entries(&guard);
            cloned
        } else {
            entry
        }
    };

    let _ = app.emit("clipboard-updated", true);
    windows::maybe_show_tray_toast(
        &app,
        &state,
        "已写入系统剪贴板",
        &updated.preview_text,
        "success",
    );
    Ok(updated)
}

#[tauri::command]
pub async fn pin_clipboard_entry(
    app: AppHandle,
    state: State<'_, AppState>,
    entry_id: String,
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

    let entry = state
        .clipboard_entries
        .lock()
        .map_err(|_| "clipboard_entries lock poisoned".to_string())?
        .iter()
        .find(|e| e.id == entry_id)
        .cloned()
        .ok_or_else(|| "剪贴板记录不存在或已被清理".to_string())?;

    let app_bg = app.clone();
    let entry_clone = entry.clone();
    let (frame, is_text_card, card_text) = tauri::async_runtime::spawn_blocking(move || {
        if entry_clone.kind == ClipboardItemKind::Image {
            let st = app_bg.state::<AppState>();
            let img = st
                .load_clipboard_frame(&entry_clone.id)
                .ok_or_else(|| "剪贴板图片文件已不存在".to_string())?;
            Ok::<_, String>((img, false, None))
        } else {
            let text = entry_clone.text_content.clone();
            let card = render_text_card_rgba(&text);
            Ok::<_, String>((card, true, Some(text)))
        }
    })
    .await
    .map_err(|e| format!("生成剪贴板贴图线程异常: {e}"))??;

    let (w, h) = (frame.width, frame.height);
    let prefix = if is_text_card { "pin_text" } else { "pin_cb" };
    let (frame_id, stored) = {
        let mut store = state
            .frames
            .lock()
            .map_err(|_| "frame store lock poisoned".to_string())?;
        let (fid, ent) = store.insert_and_get_entry(frame, prefix);
        store.mark_pinned(&fid);
        (fid, ent)
    };
    tauri::async_runtime::spawn_blocking(move || {
        let _ = stored.encoded_png();
    });

    windows::hide_clipboard_popup_window(&app);
    create_and_open_pin(&app, &state, frame_id, w, h, None, is_text_card, card_text)
}

#[tauri::command]
pub async fn re_annotate_clipboard_entry(
    app: AppHandle,
    state: State<'_, AppState>,
    entry_id: String,
) -> Result<CaptureSessionData, String> {
    let entry = state
        .clipboard_entries
        .lock()
        .map_err(|_| "clipboard_entries lock poisoned".to_string())?
        .iter()
        .find(|e| e.id == entry_id)
        .cloned()
        .ok_or_else(|| "剪贴板记录不存在或已被清理".to_string())?;

    let app_bg = app.clone();
    let entry_clone = entry.clone();
    let frame = tauri::async_runtime::spawn_blocking(move || {
        if entry_clone.kind == ClipboardItemKind::Image {
            app_bg
                .state::<AppState>()
                .load_clipboard_frame(&entry_clone.id)
                .ok_or_else(|| "剪贴板图片文件已不存在".to_string())
        } else {
            Ok(render_text_card_rgba(&entry_clone.text_content))
        }
    })
    .await
    .map_err(|e| format!("读取剪贴板图片线程异常: {e}"))??;

    windows::hide_clipboard_popup_window(&app);
    open_frame_in_reannotate_overlay_async(&app, &state, frame, "cb_edit", None).await
}

#[tauri::command]
pub fn toggle_clipboard_entry_pinned(
    app: AppHandle,
    state: State<'_, AppState>,
    entry_id: String,
) -> Result<ClipboardEntry, String> {
    let updated = {
        let mut guard = state
            .clipboard_entries
            .lock()
            .map_err(|_| "clipboard_entries lock poisoned".to_string())?;
        let item = guard
            .iter_mut()
            .find(|e| e.id == entry_id)
            .ok_or_else(|| "剪贴板记录不存在".to_string())?;
        item.pinned = !item.pinned;
        let cloned = item.clone();
        state.persist_clipboard_entries(&guard);
        cloned
    };
    let _ = app.emit("clipboard-updated", true);
    Ok(updated)
}

#[tauri::command]
pub fn update_clipboard_entry_note(
    app: AppHandle,
    state: State<'_, AppState>,
    entry_id: String,
    note: String,
    text_content: Option<String>,
) -> Result<ClipboardEntry, String> {
    let updated = {
        let mut guard = state
            .clipboard_entries
            .lock()
            .map_err(|_| "clipboard_entries lock poisoned".to_string())?;
        let item = guard
            .iter_mut()
            .find(|e| e.id == entry_id)
            .ok_or_else(|| "剪贴板记录不存在".to_string())?;
        item.note = note.trim().chars().take(120).collect();
        if item.kind != ClipboardItemKind::Image {
            if let Some(next_text) = text_content {
                if !next_text.trim().is_empty() {
                    let clipped: String =
                        next_text.chars().take(MAX_CLIPBOARD_TEXT_CHARS).collect();
                    let (next_kind, next_color) = classify_clipboard_text(&clipped);
                    item.kind = next_kind;
                    item.color_hex = next_color;
                    item.content_hash = compute_clipboard_text_hash(&clipped);
                    item.preview_text = make_clipboard_preview(&clipped, CLIPBOARD_PREVIEW_CHARS);
                    item.byte_size = clipped.len() as u64;
                    item.char_count = clipped.chars().count();
                    item.line_count = clipped.lines().count().max(1);
                    item.text_content = clipped;
                }
            }
        }
        item.updated_at = now_epoch_ms();
        let cloned = item.clone();
        state.persist_clipboard_entries(&guard);
        cloned
    };
    let _ = app.emit("clipboard-updated", true);
    Ok(updated)
}

#[tauri::command]
pub fn add_manual_clipboard_snippet(
    app: AppHandle,
    state: State<'_, AppState>,
    text: String,
    note: Option<String>,
    pinned: Option<bool>,
) -> Result<ClipboardEntry, String> {
    if text.trim().is_empty() {
        return Err("片段内容不能为空".to_string());
    }
    let entry = state
        .ingest_clipboard_text(text, note.unwrap_or_default(), pinned.unwrap_or(true))
        .ok_or_else(|| "保存常用片段失败".to_string())?;
    let _ = app.emit("clipboard-updated", true);
    Ok(entry)
}

#[tauri::command]
pub fn delete_clipboard_entry(
    app: AppHandle,
    state: State<'_, AppState>,
    entry_id: String,
) -> Result<(), String> {
    let removed_path = {
        let mut guard = state
            .clipboard_entries
            .lock()
            .map_err(|_| "clipboard_entries lock poisoned".to_string())?;
        let removed = guard
            .iter()
            .position(|e| e.id == entry_id)
            .map(|pos| guard.remove(pos));
        state.persist_clipboard_entries(&guard);
        removed.and_then(|e| e.image_path)
    };
    if let Some(path) = removed_path {
        if !path.is_empty() {
            let _ = fs::remove_file(path);
        }
    }
    let _ = app.emit("clipboard-updated", true);
    Ok(())
}

#[tauri::command]
pub fn clear_clipboard_entries(
    app: AppHandle,
    state: State<'_, AppState>,
    keep_pinned: Option<bool>,
) -> Result<u32, String> {
    let preserve_pinned = keep_pinned.unwrap_or(true);
    let (removed_count, removed_paths) = {
        let mut guard = state
            .clipboard_entries
            .lock()
            .map_err(|_| "clipboard_entries lock poisoned".to_string())?;
        let mut paths = Vec::new();
        let mut kept = Vec::with_capacity(guard.len());
        let mut count = 0u32;
        for item in guard.drain(..) {
            if preserve_pinned && item.pinned {
                kept.push(item);
            } else {
                count = count.saturating_add(1);
                if let Some(p) = item.image_path {
                    if !p.is_empty() {
                        paths.push(p);
                    }
                }
            }
        }
        *guard = kept;
        state.persist_clipboard_entries(&guard);
        (count, paths)
    };
    for p in removed_paths {
        let _ = fs::remove_file(p);
    }
    let _ = app.emit("clipboard-updated", true);
    Ok(removed_count)
}

#[tauri::command]
pub fn open_clipboard_popup(app: AppHandle) -> Result<(), String> {
    windows::open_clipboard_popup_window(&app)
}

#[tauri::command]
pub fn close_clipboard_popup(app: AppHandle) -> Result<(), String> {
    windows::hide_clipboard_popup_window(&app);
    Ok(())
}
