use crate::commands::capture::open_frame_in_reannotate_overlay_async;
use crate::commands::pin::create_and_open_pin;
use crate::state::AppState;
use crate::windows;
use pinshot_core::{
    classify_clipboard_text, compute_clipboard_rgba_hash, compute_clipboard_text_hash,
    detect_sensitive_clipboard_text, expand_snippet_variables, filter_clipboard_entries,
    is_ignored_clipboard_source, make_clipboard_preview, mask_sensitive_clipboard_preview,
    sensitive_burn_deadline, transform_clipboard_text, CaptureSessionData, ClipboardEntry,
    ClipboardItemKind, ClipboardMonitorStatus, ClipboardTextTransform, ImageUploadProvider,
    PinWindowMeta, PrivacyVaultStatus, ProFeatureKey, StagingShelfItem, VaultAnonymizeResult,
    VaultRestoreResult, CLIPBOARD_PREVIEW_CHARS, MAX_CLIPBOARD_TEXT_CHARS,
};
use pinshot_platform::{
    active_foreground_app_info, clipboard_change_token, clipboard_content_is_concealed,
    copy_rgba_to_clipboard, copy_text_to_clipboard, now_epoch_ms, read_clipboard_payload,
    render_text_card_rgba, ClipboardPayload,
};
use std::fs;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

fn build_status(state: &AppState) -> ClipboardMonitorStatus {
    let settings = state
        .settings
        .lock()
        .map(|s| {
            (
                s.clipboard_history_enabled,
                s.clipboard_max_items,
                s.clipboard_sensitive_auto_burn_secs,
            )
        })
        .unwrap_or((true, 200, 300));
    let (total_items, pinned_items) = state
        .clipboard_entries
        .lock()
        .map(|list| {
            let pinned = list.iter().filter(|e| e.pinned).count();
            (list.len(), pinned)
        })
        .unwrap_or((0, 0));
    let queue_length = state.clipboard_queue.lock().map(|q| q.len()).unwrap_or(0);
    ClipboardMonitorStatus {
        enabled: settings.0,
        paused: state.clipboard_paused.load(Ordering::SeqCst),
        total_items,
        pinned_items,
        max_items: settings.1,
        queue_mode: state.clipboard_queue_mode.load(Ordering::SeqCst),
        queue_length,
        auto_burn_seconds: settings.2,
    }
}

/// Records the content hash of what PinShot itself is about to write to the OS clipboard so the
/// watcher does not ingest it again as a new entry. For text this must be the hash of the exact
/// text written (after snippet variables are expanded / formatting stripped), clipped the same way
/// the watcher clips what it reads back.
fn remember_written_clipboard_hash(state: &AppState, entry: &ClipboardEntry, text: Option<&str>) {
    let hash = match text {
        Some(t) => {
            let clipped: String = t.chars().take(MAX_CLIPBOARD_TEXT_CHARS).collect();
            compute_clipboard_text_hash(&clipped)
        }
        None => entry.content_hash.clone(),
    };
    if let Ok(mut last) = state.clipboard_last_hash.lock() {
        *last = Some(hash);
    }
}

/// Spawns a lightweight lock-free background clipboard watcher thread.
/// On Windows (`GetClipboardSequenceNumber`) and macOS (`NSPasteboard.changeCount`) it NEVER opens
/// or locks the OS clipboard until a real change occurs, guaranteeing zero contention with other apps.
/// Also handles password-manager auto-exemption, sensitive auto-burn expiration, and background offline OCR indexing for images.
pub fn spawn_clipboard_watcher(app: AppHandle) {
    let _ = thread::Builder::new()
        .name("pinshot-clipboard-watcher".to_string())
        .spawn(move || {
            let mut last_token: Option<u64> = clipboard_change_token();
            let mut token_supported = last_token.is_some();
            let mut burn_tick: u32 = 0;
            loop {
                let is_idle_paused = app
                    .try_state::<AppState>()
                    .is_some_and(|st| {
                        st.clipboard_paused.load(Ordering::Relaxed)
                            || st
                                .settings
                                .lock()
                                .map(|s| !s.clipboard_history_enabled)
                                .unwrap_or(false)
                    });
                let sleep_ms = if is_idle_paused {
                    2500
                } else if token_supported {
                    650
                } else {
                    1200
                };
                thread::sleep(Duration::from_millis(sleep_ms));

                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    burn_tick = burn_tick.wrapping_add(1);
                    let run_burn_check = burn_tick.is_multiple_of(8);
                    let current_token = clipboard_change_token();
                    if current_token.is_some() {
                        token_supported = true;
                    }

                    // Fast zero-lock, zero-allocation idle path:
                    // When the OS clipboard sequence number has not changed and it is not
                    // time for the ~5s sensitive-entry TTL sweep, skip all mutex locks and clones.
                    if let Some(tok) = current_token {
                        if last_token == Some(tok) && !run_burn_check {
                            return;
                        }
                    }

                    let Some(state) = app.try_state::<AppState>() else {
                        return;
                    };
                    let consented = state
                        .privacy_consent
                        .lock()
                        .map(|c| c.accepted)
                        .unwrap_or(false);
                    if !consented {
                        last_token = current_token;
                        return;
                    }

                    // Periodically enforce sensitive auto-burn TTL (~every 5s)
                    if run_burn_check && state.purge_expired_sensitive_clipboard_entries() > 0 {
                        let _ = app.emit("clipboard-updated", true);
                    }

                    if let Some(tok) = current_token {
                        if last_token == Some(tok) {
                            return;
                        }
                    }

                    let paused = state.clipboard_paused.load(Ordering::SeqCst);
                    if paused {
                        last_token = current_token;
                        return;
                    }

                    let (enabled, capture_images, auto_ocr_images, ignored_apps, auto_sync_cb) =
                        state
                            .settings
                            .lock()
                            .map(|s| {
                                let sync_cb = s.image_upload.enabled
                                    && s.image_upload.auto_sync_clipboard
                                    && matches!(
                                        s.image_upload.provider,
                                        ImageUploadProvider::Webdav
                                            | ImageUploadProvider::S3Compatible
                                    );
                                (
                                    s.clipboard_history_enabled,
                                    s.clipboard_capture_images,
                                    s.clipboard_auto_ocr_images,
                                    s.clipboard_ignored_apps.clone(),
                                    sync_cb,
                                )
                            })
                            .unwrap_or((true, true, true, Vec::new(), false));

                    if !enabled {
                        last_token = current_token;
                        return;
                    }

                    if let Some(tok) = current_token {
                        last_token = Some(tok);
                    }

                    let (source_app, source_title) =
                        active_foreground_app_info().unwrap_or_default();
                    if is_ignored_clipboard_source(&source_app, &source_title, &ignored_apps) {
                        return;
                    }
                    // Password managers mark copied secrets as concealed even when another app is
                    // in front (auto-type, quick-access popups), so the app-name rule alone misses them.
                    if clipboard_content_is_concealed() {
                        return;
                    }

                    let Ok(payload) = read_clipboard_payload() else {
                        return;
                    };

                    let last_hash = state
                        .clipboard_last_hash
                        .lock()
                        .ok()
                        .and_then(|g| g.clone());

                    match payload {
                        ClipboardPayload::Text(text) => {
                            if text.trim().is_empty() {
                                return;
                            }
                            let clipped: String =
                                text.chars().take(MAX_CLIPBOARD_TEXT_CHARS).collect();
                            let hash = compute_clipboard_text_hash(&clipped);
                            if last_hash.as_deref() == Some(hash.as_str()) {
                                return;
                            }
                            if let Some(entry) = state.ingest_clipboard_text_with_source(
                                clipped,
                                String::new(),
                                false,
                                source_app,
                                source_title,
                            ) {
                                let _ = app.emit("clipboard-updated", true);
                                if auto_sync_cb && !entry.is_sensitive {
                                    let app_sync = app.clone();
                                    tauri::async_runtime::spawn(async move {
                                        crate::commands::upload::sync_clipboard_to_cloud_nas_silently(
                                            app_sync,
                                        )
                                        .await;
                                    });
                                }
                            }
                        }
                        ClipboardPayload::Image(frame) => {
                            if !capture_images || frame.width == 0 || frame.height == 0 {
                                return;
                            }
                            let hash =
                                compute_clipboard_rgba_hash(frame.width, frame.height, &frame.rgba);
                            if last_hash.as_deref() == Some(hash.as_str()) {
                                return;
                            }
                            if let Some(entry) = state
                                .ingest_clipboard_image_with_source_and_hash(
                                    &frame,
                                    source_app,
                                    source_title,
                                    Some(hash),
                                )
                            {
                                let _ = app.emit("clipboard-updated", true);
                                if auto_ocr_images && entry.ocr_text.trim().is_empty() {
                                    let _ = state.enqueue_background_ocr(
                                        crate::state::BgOcrJob::Clipboard {
                                            entry_id: entry.id.clone(),
                                            frame,
                                        },
                                    );
                                }
                                if auto_sync_cb {
                                    let app_sync = app.clone();
                                    tauri::async_runtime::spawn(async move {
                                        crate::commands::upload::sync_clipboard_to_cloud_nas_silently(
                                            app_sync,
                                        )
                                        .await;
                                    });
                                }
                            }
                        }
                        ClipboardPayload::Empty => {}
                    }
                }));
            }
        });
}

/// Lists / searches clipboard history. Runs on a blocking worker instead of the main UI thread:
/// with up to 1,000 entries of up to 64K chars each, search (including Pinyin initials) and JSON
/// serialization can take long enough to stall every PinShot window if done synchronously.
#[tauri::command]
pub async fn list_clipboard_entries(
    app: AppHandle,
    query: Option<String>,
    kind: Option<ClipboardItemKind>,
    pinned_only: Option<bool>,
    source_app: Option<String>,
) -> Result<Vec<ClipboardEntry>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let _ = state.purge_expired_sensitive_clipboard_entries();
        let guard = state
            .clipboard_entries
            .lock()
            .map_err(|_| "clipboard_entries lock poisoned".to_string())?;
        Ok(filter_clipboard_entries(
            &guard,
            query.as_deref().unwrap_or(""),
            kind,
            pinned_only.unwrap_or(false),
            source_app.as_deref(),
        ))
    })
    .await
    .map_err(|e| format!("读取剪贴板历史线程异常: {e}"))?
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
pub async fn set_clipboard_queue_mode(
    app: AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<ClipboardMonitorStatus, String> {
    state.clipboard_queue_mode.store(enabled, Ordering::SeqCst);
    let status = build_status(&state);
    let _ = app.emit("clipboard-updated", true);
    windows::maybe_show_tray_toast(
        &app,
        &state,
        if enabled {
            "队列顺序粘贴已开启"
        } else {
            "已关闭队列录制模式"
        },
        if enabled {
            "后续复制内容自动入队，按 Ctrl+Alt+V 依次出队粘贴"
        } else {
            "已恢复普通剪贴板记录模式"
        },
        "info",
    );
    Ok(status)
}

#[tauri::command]
pub fn get_clipboard_queue(state: State<'_, AppState>) -> Result<Vec<ClipboardEntry>, String> {
    let queue_ids = state
        .clipboard_queue
        .lock()
        .map_err(|_| "clipboard_queue lock poisoned".to_string())?
        .clone();
    let entries = state
        .clipboard_entries
        .lock()
        .map_err(|_| "clipboard_entries lock poisoned".to_string())?;
    let mut out = Vec::with_capacity(queue_ids.len());
    for id in queue_ids {
        if let Some(found) = entries.iter().find(|e| e.id == id) {
            out.push(found.clone());
        }
    }
    Ok(out)
}

#[tauri::command]
pub fn enqueue_clipboard_entries(
    app: AppHandle,
    state: State<'_, AppState>,
    entry_ids: Vec<String>,
) -> Result<ClipboardMonitorStatus, String> {
    {
        let mut q = state
            .clipboard_queue
            .lock()
            .map_err(|_| "clipboard_queue lock poisoned".to_string())?;
        for id in entry_ids {
            if !id.is_empty() && q.len() < 50 && !q.contains(&id) {
                q.push(id);
            }
        }
    }
    let status = build_status(&state);
    let _ = app.emit("clipboard-updated", true);
    Ok(status)
}

#[tauri::command]
pub fn remove_clipboard_queue_item(
    app: AppHandle,
    state: State<'_, AppState>,
    entry_id: String,
) -> Result<ClipboardMonitorStatus, String> {
    if let Ok(mut q) = state.clipboard_queue.lock() {
        q.retain(|id| id != &entry_id);
    }
    let status = build_status(&state);
    let _ = app.emit("clipboard-updated", true);
    Ok(status)
}

#[tauri::command]
pub fn clear_clipboard_queue(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ClipboardMonitorStatus, String> {
    if let Ok(mut q) = state.clipboard_queue.lock() {
        q.clear();
    }
    let status = build_status(&state);
    let _ = app.emit("clipboard-updated", true);
    Ok(status)
}

#[tauri::command]
pub async fn pop_paste_stack_next(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<ClipboardEntry>, String> {
    let (next_entry, remaining) = {
        let mut q = state
            .clipboard_queue
            .lock()
            .map_err(|_| "clipboard_queue lock poisoned".to_string())?;
        let entries = state
            .clipboard_entries
            .lock()
            .map_err(|_| "clipboard_entries lock poisoned".to_string())?;
        let mut popped: Option<ClipboardEntry> = None;
        while !q.is_empty() {
            let head_id = q.remove(0);
            if let Some(found) = entries.iter().find(|e| e.id == head_id) {
                popped = Some(found.clone());
                break;
            }
        }
        (popped, q.len())
    };

    let Some(entry) = next_entry else {
        windows::maybe_show_tray_toast(
            &app,
            &state,
            "粘贴队列已空",
            "开启队列模式或将条目加入队列后按 Ctrl+Alt+V 依次出队",
            "info",
        );
        let _ = app.emit("clipboard-updated", true);
        return Ok(None);
    };

    // Remember the hash of the exact text we write (snippet variables expanded), otherwise the
    // watcher sees "new" text and adds a duplicate entry (and re-queues it in queue mode).
    let text_to_write = (entry.kind != ClipboardItemKind::Image)
        .then(|| expand_snippet_variables(&entry.text_content));
    remember_written_clipboard_hash(&state, &entry, text_to_write.as_deref());

    let app_bg = app.clone();
    let entry_clone = entry.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        if let Some(text) = text_to_write {
            copy_text_to_clipboard(&text).map_err(|e| format!("队列写入文本失败: {e}"))?;
        } else {
            let st = app_bg.state::<AppState>();
            let frame = st
                .load_clipboard_frame(&entry_clone.id)
                .ok_or_else(|| "队列图片文件已不存在".to_string())?;
            copy_rgba_to_clipboard(&frame).map_err(|e| format!("队列写入图片失败: {e}"))?;
        }
        Ok(())
    })
    .await
    .map_err(|e| format!("队列出队线程异常: {e}"))??;

    let _ = app.emit("clipboard-updated", true);
    windows::maybe_show_tray_toast(
        &app,
        &state,
        &format!("队列已出队（剩余 {remaining} 条）· 请按 Ctrl+V 粘贴"),
        &entry.preview_text,
        "success",
    );
    Ok(Some(entry))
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

    let strip_format = plain_text.unwrap_or(false);
    let text_to_write = (entry.kind != ClipboardItemKind::Image).then(|| {
        let expanded = expand_snippet_variables(&entry.text_content);
        if strip_format {
            expanded.replace("\r\n", "\n").trim().to_string()
        } else {
            expanded
        }
    });
    remember_written_clipboard_hash(&state, &entry, text_to_write.as_deref());

    let app_bg = app.clone();
    let entry_clone = entry.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        if let Some(text) = text_to_write {
            copy_text_to_clipboard(&text).map_err(|e| format!("复制文本到剪贴板失败: {e}"))?;
        } else {
            let st = app_bg.state::<AppState>();
            let frame = st
                .load_clipboard_frame(&entry_clone.id)
                .ok_or_else(|| "剪贴板图片文件已不存在".to_string())?;
            copy_rgba_to_clipboard(&frame).map_err(|e| format!("复制图片到剪贴板失败: {e}"))?;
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
            state.persist_clipboard_entries();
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
pub async fn transform_and_copy_clipboard_entry(
    app: AppHandle,
    state: State<'_, AppState>,
    entry_id: String,
    transform: ClipboardTextTransform,
) -> Result<String, String> {
    let entry = state
        .clipboard_entries
        .lock()
        .map_err(|_| "clipboard_entries lock poisoned".to_string())?
        .iter()
        .find(|e| e.id == entry_id)
        .cloned()
        .ok_or_else(|| "剪贴板记录不存在".to_string())?;
    if entry.kind == ClipboardItemKind::Image {
        return Err("图片记录不支持文本转换".to_string());
    }
    let transformed = transform_clipboard_text(&entry.text_content, transform)?;
    let clipped: String = transformed.chars().take(MAX_CLIPBOARD_TEXT_CHARS).collect();
    let hash = compute_clipboard_text_hash(&clipped);
    if let Ok(mut last) = state.clipboard_last_hash.lock() {
        *last = Some(hash);
    }
    let text_bg = transformed.clone();
    tauri::async_runtime::spawn_blocking(move || {
        copy_text_to_clipboard(&text_bg).map_err(|e| format!("写入转换文本失败: {e}"))
    })
    .await
    .map_err(|e| format!("写入转换文本线程异常: {e}"))??;

    windows::maybe_show_tray_toast(
        &app,
        &state,
        "已清洗转换并复制",
        &make_clipboard_preview(&transformed, 120),
        "success",
    );
    Ok(transformed)
}

#[tauri::command]
pub async fn merge_copy_clipboard_entries(
    app: AppHandle,
    state: State<'_, AppState>,
    entry_ids: Vec<String>,
    separator: Option<String>,
) -> Result<String, String> {
    if entry_ids.is_empty() {
        return Err("请至少选择一条文本记录".to_string());
    }
    let sep = separator.unwrap_or_else(|| "\n".to_string());
    let parts: Vec<String> = {
        let guard = state
            .clipboard_entries
            .lock()
            .map_err(|_| "clipboard_entries lock poisoned".to_string())?;
        let mut out = Vec::new();
        for id in &entry_ids {
            if let Some(e) = guard.iter().find(|item| item.id == *id) {
                if e.kind != ClipboardItemKind::Image && !e.text_content.trim().is_empty() {
                    out.push(expand_snippet_variables(&e.text_content));
                }
            }
        }
        out
    };
    if parts.is_empty() {
        return Err("所选条目中没有可合并的文本内容".to_string());
    }
    let merged = parts.join(&sep);
    let clipped: String = merged.chars().take(MAX_CLIPBOARD_TEXT_CHARS).collect();
    let hash = compute_clipboard_text_hash(&clipped);
    if let Ok(mut last) = state.clipboard_last_hash.lock() {
        *last = Some(hash);
    }
    let merged_bg = merged.clone();
    tauri::async_runtime::spawn_blocking(move || {
        copy_text_to_clipboard(&merged_bg).map_err(|e| format!("合并复制失败: {e}"))
    })
    .await
    .map_err(|e| format!("合并复制线程异常: {e}"))??;

    windows::maybe_show_tray_toast(
        &app,
        &state,
        &format!("已合并复制 {} 条记录", parts.len()),
        &make_clipboard_preview(&merged, 120),
        "success",
    );
    Ok(merged)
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
            let text = expand_snippet_variables(&entry_clone.text_content);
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
pub async fn toggle_clipboard_entry_pinned(
    app: AppHandle,
    state: State<'_, AppState>,
    entry_id: String,
) -> Result<ClipboardEntry, String> {
    let burn_secs = state.clipboard_sensitive_burn_secs();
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
        // Pinning stops the auto-burn countdown; unpinning a secret starts a fresh one.
        item.expires_at =
            sensitive_burn_deadline(item.is_sensitive, item.pinned, burn_secs, now_epoch_ms());
        let cloned = item.clone();
        state.persist_clipboard_entries();
        cloned
    };
    let _ = app.emit("clipboard-updated", true);
    Ok(updated)
}

#[tauri::command]
pub async fn update_clipboard_entry_note(
    app: AppHandle,
    state: State<'_, AppState>,
    entry_id: String,
    note: String,
    text_content: Option<String>,
) -> Result<ClipboardEntry, String> {
    let burn_secs = state.clipboard_sensitive_burn_secs();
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
                    let sensitive = detect_sensitive_clipboard_text(&clipped);
                    let was_sensitive = item.is_sensitive;
                    item.kind = next_kind;
                    item.color_hex = next_color;
                    item.is_sensitive = sensitive.is_some();
                    if item.is_sensitive != was_sensitive {
                        // Edited into / out of a secret: arm or clear the auto-burn countdown.
                        item.expires_at = sensitive_burn_deadline(
                            item.is_sensitive,
                            item.pinned,
                            burn_secs,
                            now_epoch_ms(),
                        );
                    }
                    item.sensitive_label = sensitive.unwrap_or("").to_string();
                    item.content_hash = compute_clipboard_text_hash(&clipped);
                    item.preview_text = if item.is_sensitive {
                        mask_sensitive_clipboard_preview(&clipped)
                    } else {
                        make_clipboard_preview(&clipped, CLIPBOARD_PREVIEW_CHARS)
                    };
                    item.byte_size = clipped.len() as u64;
                    item.char_count = clipped.chars().count();
                    item.line_count = clipped.lines().count().max(1);
                    item.text_content = clipped;
                }
            }
        }
        item.updated_at = now_epoch_ms();
        let cloned = item.clone();
        state.persist_clipboard_entries();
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
pub async fn delete_clipboard_entry(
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
        state.persist_clipboard_entries();
        removed.and_then(|e| e.image_path)
    };
    if let Ok(mut q) = state.clipboard_queue.lock() {
        q.retain(|id| id != &entry_id);
    }
    let app_bg = app.clone();
    let eid_bg = entry_id;
    let _ = thread::Builder::new()
        .name("pinshot-clipboard-del".to_string())
        .spawn(move || {
            if let Some(st) = app_bg.try_state::<AppState>() {
                if let Some(path) = removed_path {
                    if !path.is_empty() {
                        let pb = Path::new(&path);
                        if st.is_path_inside_managed_storage(pb) {
                            let _ = fs::remove_file(pb);
                        }
                    }
                }
                st.remove_cached_thumbnail(&eid_bg);
            }
        });
    let _ = app.emit("clipboard-updated", true);
    Ok(())
}

#[tauri::command]
pub async fn clear_clipboard_entries(
    app: AppHandle,
    state: State<'_, AppState>,
    keep_pinned: Option<bool>,
) -> Result<u32, String> {
    let preserve_pinned = keep_pinned.unwrap_or(true);
    let (removed_count, removed_paths, removed_ids) = {
        let mut guard = state
            .clipboard_entries
            .lock()
            .map_err(|_| "clipboard_entries lock poisoned".to_string())?;
        let mut paths = Vec::new();
        let mut ids = Vec::new();
        let mut kept = Vec::with_capacity(guard.len());
        let mut count = 0u32;
        for item in guard.drain(..) {
            if preserve_pinned && item.pinned {
                kept.push(item);
            } else {
                count = count.saturating_add(1);
                ids.push(item.id);
                if let Some(p) = item.image_path {
                    if !p.is_empty() {
                        paths.push(p);
                    }
                }
            }
        }
        *guard = kept;
        state.persist_clipboard_entries();
        (count, paths, ids)
    };
    let surviving_ids: std::collections::HashSet<String> = state
        .clipboard_entries
        .lock()
        .map(|entries| entries.iter().map(|e| e.id.clone()).collect())
        .unwrap_or_default();
    if let Ok(mut q) = state.clipboard_queue.lock() {
        q.retain(|id| surviving_ids.contains(id));
    }
    // Up to 1000 image files may go; delete them off the UI thread (this command is sync).
    let app_bg = app.clone();
    let _ = thread::Builder::new()
        .name("pinshot-clipboard-clear".to_string())
        .spawn(move || {
            if let Some(st) = app_bg.try_state::<AppState>() {
                for p in removed_paths {
                    let pb = Path::new(&p);
                    if st.is_path_inside_managed_storage(pb) {
                        let _ = fs::remove_file(pb);
                    }
                }
                for id in removed_ids {
                    st.remove_cached_thumbnail(&id);
                }
            }
        });
    let _ = app.emit("clipboard-updated", true);
    Ok(removed_count)
}

#[tauri::command]
pub async fn open_clipboard_popup(app: AppHandle) -> Result<(), String> {
    windows::open_clipboard_popup_window(&app)
}

#[tauri::command]
pub async fn close_clipboard_popup(app: AppHandle) -> Result<(), String> {
    windows::hide_clipboard_popup_window(&app);
    Ok(())
}

// ---------- Recording-Invisible Floating Teleprompter ----------

#[tauri::command]
pub async fn open_teleprompter_with_text(
    app: AppHandle,
    state: State<'_, AppState>,
    text: Option<String>,
) -> Result<(), String> {
    if let Some(raw) = text {
        if !raw.trim().is_empty() {
            if let Ok(mut guard) = state.teleprompter_text.lock() {
                *guard = raw;
            }
        }
    }
    windows::hide_clipboard_popup_window(&app);
    windows::open_teleprompter_window(&app)
}

#[tauri::command]
pub fn get_teleprompter_text(state: State<'_, AppState>) -> Result<String, String> {
    let guard = state
        .teleprompter_text
        .lock()
        .map_err(|_| "teleprompter_text lock poisoned".to_string())?;
    Ok(guard.clone())
}

#[tauri::command]
pub fn set_teleprompter_text(
    app: AppHandle,
    state: State<'_, AppState>,
    text: String,
) -> Result<(), String> {
    {
        let mut guard = state
            .teleprompter_text
            .lock()
            .map_err(|_| "teleprompter_text lock poisoned".to_string())?;
        *guard = text;
    }
    let _ = app.emit("teleprompter-updated", true);
    Ok(())
}

#[tauri::command]
pub async fn close_teleprompter_window(app: AppHandle) -> Result<(), String> {
    windows::hide_teleprompter_window(&app);
    Ok(())
}

// ---------- Cross-Module Staging Shelf (Dropzone中转暂存篮) ----------

#[tauri::command]
pub fn list_staging_shelf(state: State<'_, AppState>) -> Result<Vec<StagingShelfItem>, String> {
    let guard = state
        .staging_shelf
        .lock()
        .map_err(|_| "staging_shelf lock poisoned".to_string())?;
    Ok(guard.clone())
}

#[tauri::command]
pub fn add_to_staging_shelf(
    app: AppHandle,
    state: State<'_, AppState>,
    mut item: StagingShelfItem,
) -> Result<Vec<StagingShelfItem>, String> {
    if item.id.trim().is_empty() {
        item.id = format!("shelf_{}", uuid::Uuid::new_v4().simple());
    }
    if item.created_at == 0 {
        item.created_at = now_epoch_ms();
    }
    if item.preview_text.trim().is_empty() && !item.subtitle.trim().is_empty() {
        item.preview_text = item.subtitle.clone();
    } else if item.subtitle.trim().is_empty() && !item.preview_text.trim().is_empty() {
        item.subtitle = item.preview_text.clone();
    }
    let (snapshot, evicted_frames) = {
        let mut guard = state
            .staging_shelf
            .lock()
            .map_err(|_| "staging_shelf lock poisoned".to_string())?;
        // Avoid exact duplicate frame/path/history entries without falsely deduplicating
        // distinct images that share identical or short OCR preview text.
        let dup = guard.iter().any(|existing| {
            (item.history_id.is_some() && existing.history_id == item.history_id)
                || (item.clipboard_id.is_some() && existing.clipboard_id == item.clipboard_id)
                || (!item.frame_id.is_empty() && existing.frame_id == item.frame_id)
                || (!item.file_path.is_empty() && existing.file_path == item.file_path)
                || (item.kind == "text"
                    && !item.text_content.is_empty()
                    && existing.kind == "text"
                    && existing.text_content == item.text_content)
        });
        let mut evicted_fids = Vec::new();
        if !dup {
            guard.insert(0, item);
            if guard.len() > 40 {
                for dropped in guard.drain(40..) {
                    if !dropped.frame_id.is_empty() {
                        evicted_fids.push(dropped.frame_id);
                    }
                }
            }
        }
        (guard.clone(), evicted_fids)
    };
    for fid in evicted_frames {
        let _ = state.release_frame_if_unreferenced(&fid);
    }
    let _ = app.emit("staging-shelf-updated", true);
    Ok(snapshot)
}

#[tauri::command]
pub fn remove_from_staging_shelf(
    app: AppHandle,
    state: State<'_, AppState>,
    item_id: String,
) -> Result<Vec<StagingShelfItem>, String> {
    let (snapshot, removed_frames) = {
        let mut guard = state
            .staging_shelf
            .lock()
            .map_err(|_| "staging_shelf lock poisoned".to_string())?;
        let mut removed_fids = Vec::new();
        guard.retain(|it| {
            if it.id == item_id {
                if !it.frame_id.is_empty() {
                    removed_fids.push(it.frame_id.clone());
                }
                false
            } else {
                true
            }
        });
        (guard.clone(), removed_fids)
    };
    for fid in removed_frames {
        let _ = state.release_frame_if_unreferenced(&fid);
    }
    let _ = app.emit("staging-shelf-updated", true);
    Ok(snapshot)
}

#[tauri::command]
pub fn clear_staging_shelf(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<StagingShelfItem>, String> {
    let (snapshot, cleared_frames) = {
        let mut guard = state
            .staging_shelf
            .lock()
            .map_err(|_| "staging_shelf lock poisoned".to_string())?;
        let cleared_fids: Vec<String> = guard
            .drain(..)
            .filter_map(|it| (!it.frame_id.is_empty()).then_some(it.frame_id))
            .collect();
        (guard.clone(), cleared_fids)
    };
    for fid in cleared_frames {
        let _ = state.release_frame_if_unreferenced(&fid);
    }
    let _ = app.emit("staging-shelf-updated", true);
    Ok(snapshot)
}

// ---------- Local In-Memory Bidirectional Privacy Redaction Vault ----------

#[tauri::command]
pub fn get_privacy_vault_status(state: State<'_, AppState>) -> Result<PrivacyVaultStatus, String> {
    let guard = state
        .privacy_vault
        .lock()
        .map_err(|_| "privacy_vault lock poisoned".to_string())?;
    Ok(guard.status())
}

#[tauri::command]
pub fn set_privacy_vault_custom_terms(
    app: AppHandle,
    state: State<'_, AppState>,
    terms: Vec<String>,
) -> Result<PrivacyVaultStatus, String> {
    let status = {
        let mut guard = state
            .privacy_vault
            .lock()
            .map_err(|_| "privacy_vault lock poisoned".to_string())?;
        guard.set_custom_terms(terms);
        guard.status()
    };
    let _ = app.emit("privacy-vault-updated", &status);
    Ok(status)
}

#[tauri::command]
pub fn clear_privacy_vault(
    app: AppHandle,
    state: State<'_, AppState>,
    clear_custom_terms: Option<bool>,
) -> Result<PrivacyVaultStatus, String> {
    let status = {
        let mut guard = state
            .privacy_vault
            .lock()
            .map_err(|_| "privacy_vault lock poisoned".to_string())?;
        if clear_custom_terms.unwrap_or(false) {
            guard.clear_all();
        } else {
            guard.clear_mappings();
        }
        guard.status()
    };
    let _ = app.emit("privacy-vault-updated", &status);
    Ok(status)
}

#[tauri::command]
pub async fn anonymize_text_with_vault(
    app: AppHandle,
    state: State<'_, AppState>,
    text: Option<String>,
    copy_to_clipboard: Option<bool>,
) -> Result<VaultAnonymizeResult, String> {
    let source_text = match text {
        Some(raw) if !raw.trim().is_empty() => raw,
        _ => tauri::async_runtime::spawn_blocking(read_clipboard_payload)
            .await
            .map_err(|e| format!("读取剪贴板线程异常: {e}"))?
            .map_err(|e| format!("读取剪贴板失败: {e}"))
            .and_then(|payload| match payload {
                ClipboardPayload::Text(t) if !t.trim().is_empty() => Ok(t),
                _ => Err("当前剪贴板中没有可脱敏的文本内容".to_string()),
            })?,
    };

    let result = {
        let mut guard = state
            .privacy_vault
            .lock()
            .map_err(|_| "privacy_vault lock poisoned".to_string())?;
        guard.anonymize(&source_text)
    };

    if copy_to_clipboard.unwrap_or(true) && !result.masked_text.is_empty() {
        let clipped: String = result
            .masked_text
            .chars()
            .take(MAX_CLIPBOARD_TEXT_CHARS)
            .collect();
        let hash = compute_clipboard_text_hash(&clipped);
        if let Ok(mut last) = state.clipboard_last_hash.lock() {
            *last = Some(hash);
        }
        let to_copy = result.masked_text.clone();
        tauri::async_runtime::spawn_blocking(move || {
            copy_text_to_clipboard(&to_copy).map_err(|e| format!("复制脱敏文本失败: {e}"))
        })
        .await
        .map_err(|e| format!("复制脱敏文本线程异常: {e}"))??;
    }

    let _ = app.emit("privacy-vault-updated", &result.status);
    if result.replacement_count > 0 {
        windows::maybe_show_tray_toast(
            &app,
            &state,
            "已离线替换为占位符",
            &format!(
                "替换 {} 处敏感信息（映射仅存内存，可一键还原）",
                result.replacement_count
            ),
            "success",
        );
    }
    Ok(result)
}

#[tauri::command]
pub async fn restore_text_with_vault(
    app: AppHandle,
    state: State<'_, AppState>,
    text: Option<String>,
    copy_to_clipboard: Option<bool>,
) -> Result<VaultRestoreResult, String> {
    let source_text = match text {
        Some(raw) if !raw.trim().is_empty() => raw,
        _ => tauri::async_runtime::spawn_blocking(read_clipboard_payload)
            .await
            .map_err(|e| format!("读取剪贴板线程异常: {e}"))?
            .map_err(|e| format!("读取剪贴板失败: {e}"))
            .and_then(|payload| match payload {
                ClipboardPayload::Text(t) if !t.trim().is_empty() => Ok(t),
                _ => Err("当前剪贴板中没有可还原的文本内容".to_string()),
            })?,
    };

    let result = {
        let guard = state
            .privacy_vault
            .lock()
            .map_err(|_| "privacy_vault lock poisoned".to_string())?;
        guard.restore(&source_text)
    };

    if copy_to_clipboard.unwrap_or(true) && !result.restored_text.is_empty() {
        // Set clipboard_last_hash BEFORE writing raw restored secrets so the background watcher
        // never records restored confidential data into clipboard.json on disk.
        let clipped: String = result
            .restored_text
            .chars()
            .take(MAX_CLIPBOARD_TEXT_CHARS)
            .collect();
        let hash = compute_clipboard_text_hash(&clipped);
        if let Ok(mut last) = state.clipboard_last_hash.lock() {
            *last = Some(hash);
        }
        let to_copy = result.restored_text.clone();
        tauri::async_runtime::spawn_blocking(move || {
            copy_text_to_clipboard(&to_copy).map_err(|e| format!("复制还原文本失败: {e}"))
        })
        .await
        .map_err(|e| format!("复制还原文本线程异常: {e}"))??;
    }

    if result.restored_count > 0 {
        windows::maybe_show_tray_toast(
            &app,
            &state,
            "已本地还原真实信息",
            &format!(
                "已还原 {} 处占位符并写入剪贴板（不落盘留痕）",
                result.restored_count
            ),
            "success",
        );
    }
    Ok(result)
}
