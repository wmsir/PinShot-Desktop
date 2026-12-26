//! Single-monitor Split-Screen Reference Dock (with OS work-area reservation & external window
//! side-by-side fit) and Dual-Image Split / Curtain / Diff Compare Studio commands.

use crate::commands::capture::save_frame_with_policy;
use crate::commands::pin::{
    apply_pin_frame_transform, create_and_open_pin, pin_has_visual_transform,
};
use crate::state::AppState;
use crate::windows;
use pinshot_core::{
    compute_split_dock_geometry, is_feature_unlocked, CaptureHistoryKind, CompareImageSlot,
    CompareViewMode, DisplayTargetInfo, PinWindowMeta, ProFeatureKey, SplitCompareSession,
    SplitDockConfig, SplitDockEdge, SplitDockItem, SplitDockItemKind, SplitDockState,
    DEFAULT_FREE_PIN_LIMIT, MAX_SPLIT_DOCK_LOGICAL_WIDTH, MIN_SPLIT_DOCK_LOGICAL_WIDTH,
};
use pinshot_platform::{
    apply_split_dock_work_area, copy_rgba_to_clipboard, copy_text_to_clipboard, decode_image_file,
    fit_external_window_to_rect, get_cursor_position_physical, list_displays, now_epoch_ms,
    query_display_work_area, read_clipboard_payload, record_active_external_window,
    release_split_dock_work_area, render_text_card_rgba, restore_fitted_external_window,
    select_display_for_cursor, ClipboardPayload, RgbaFrame,
};
use std::path::Path;
use tauri::{AppHandle, Emitter, Manager, State};

const SPLIT_VIDEO_PREFIX: &str = "pinshot-media::";

fn is_video_file_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| matches!(ext.to_ascii_lowercase().as_str(), "mp4" | "webm" | "mov"))
}

fn is_gif_file_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("gif"))
}

fn encode_split_dock_video_marker(media_id: &str, path: &Path) -> String {
    format!("{SPLIT_VIDEO_PREFIX}{media_id}::{}", path.to_string_lossy())
}

fn parse_split_dock_video_marker(raw: &str) -> Option<(String, String)> {
    let rest = raw.strip_prefix(SPLIT_VIDEO_PREFIX)?;
    let (media_id, file_path) = rest.split_once("::")?;
    if media_id.trim().is_empty() || file_path.trim().is_empty() {
        return None;
    }
    Some((media_id.to_string(), file_path.to_string()))
}

fn build_video_cover_or_fallback_frame(state: &AppState, path: &Path) -> RgbaFrame {
    if let Some(cover) = state
        .media_manager
        .extract_cover_rgba(path, 200, 1280)
        .ok()
        .filter(|c| c.width > 0 && c.height > 0)
    {
        return cover;
    }
    let w = 640u32;
    let h = 360u32;
    let mut rgba = vec![0u8; (w as usize) * (h as usize) * 4];
    for px in rgba.chunks_exact_mut(4) {
        px[0] = 15;
        px[1] = 23;
        px[2] = 42;
        px[3] = 255;
    }
    RgbaFrame {
        width: w,
        height: h,
        rgba,
    }
}

fn load_video_compare_slot(
    state: &AppState,
    resolved: &Path,
    label_override: Option<&str>,
) -> Result<CompareImageSlot, String> {
    let media_id = state.register_media_file(resolved);
    let cover = build_video_cover_or_fallback_frame(state, resolved);
    let (fid, w, h) = store_frame_pinned(state, cover, "cmp_vid")?;
    let label = label_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| {
            resolved
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| format!("录屏视频 ({w}×{h})"))
        });
    Ok(CompareImageSlot {
        label,
        frame_id: fid,
        width: w,
        height: h,
        source_kind: format!("video:{media_id}:{}", resolved.to_string_lossy()),
    })
}

fn build_gif_cover_or_fallback_frame(state: &AppState, path: &Path) -> RgbaFrame {
    if let Ok(frame) = decode_image_file(path) {
        if frame.width > 0 && frame.height > 0 {
            return frame;
        }
    }
    build_video_cover_or_fallback_frame(state, path)
}

fn load_gif_compare_slot(
    state: &AppState,
    resolved: &Path,
    label_override: Option<&str>,
) -> Result<CompareImageSlot, String> {
    let media_id = state.register_media_file(resolved);
    let cover = build_gif_cover_or_fallback_frame(state, resolved);
    let (fid, w, h) = store_frame_pinned(state, cover, "cmp_gif")?;
    let label = label_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| {
            resolved
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| format!("动图 ({w}×{h})"))
        });
    Ok(CompareImageSlot {
        label,
        frame_id: fid,
        width: w,
        height: h,
        source_kind: format!("gif:{media_id}:{}", resolved.to_string_lossy()),
    })
}

fn resolve_target_display(preferred_id: Option<u32>) -> DisplayTargetInfo {
    let displays = list_displays().unwrap_or_default();
    if let Some(found) = preferred_id.and_then(|id| displays.iter().find(|d| d.display_id == id)) {
        return found.clone();
    }
    let cursor = get_cursor_position_physical();
    let by_cursor = select_display_for_cursor(&displays, cursor);
    by_cursor
        .and_then(|id| displays.iter().find(|d| d.display_id == id).cloned())
        .or_else(|| displays.iter().find(|d| d.is_default).cloned())
        .or_else(|| displays.into_iter().next())
        .unwrap_or(DisplayTargetInfo {
            display_id: 1,
            name: "Primary".to_string(),
            x: 0,
            y: 0,
            width_px: 1920,
            height_px: 1080,
            scale_factor: 1.0,
            is_default: true,
        })
}

fn persist_split_dock_config(app: &AppHandle, state: &AppState, cfg: SplitDockConfig) {
    let updated = state.settings.lock().ok().map(|mut settings| {
        settings.split_dock_config = cfg;
        settings.clone()
    });
    if let Some(s) = updated {
        let app_bg = app.clone();
        let snap = s.clone();
        tauri::async_runtime::spawn_blocking(move || {
            app_bg.state::<AppState>().persist_settings(&snap);
        });
        let _ = app.emit("settings-updated", &s);
    }
}

/// Applies the live SplitDock window placement and optional OS work-area reservation, updating
/// `AppState::split_dock` and broadcasting `"split-dock-updated"`.
pub fn apply_split_dock_window_and_work_area(
    app: &AppHandle,
    state: &AppState,
    auto_fit_external: bool,
) -> Result<SplitDockState, String> {
    let snap = state
        .split_dock
        .lock()
        .map_err(|_| "split_dock lock poisoned".to_string())?
        .clone();

    if !snap.open {
        let _ = release_split_dock_work_area();
        let _ = restore_fitted_external_window();
        windows::close_split_dock_window(app);
        let updated = {
            let mut guard = state
                .split_dock
                .lock()
                .map_err(|_| "split_dock lock poisoned".to_string())?;
            guard.work_area_reserved_active = false;
            guard.clone()
        };
        let _ = app.emit("split-dock-updated", &updated);
        return Ok(updated);
    }

    let disp = resolve_target_display(Some(snap.display_id));
    let scale = if disp.scale_factor.is_finite() {
        disp.scale_factor.clamp(0.5, 4.0)
    } else {
        1.0
    };

    // Release any prior reservation first when collapsed or when exclusive work-area mode is off
    // so `query_display_work_area` reads the clean un-shrunk monitor work area.
    if snap.collapsed || !snap.reserve_work_area {
        let _ = release_split_dock_work_area();
    }

    let base_work = query_display_work_area(&disp);
    let (mut dock_rect, mut remaining_rect) = compute_split_dock_geometry(
        base_work,
        scale,
        snap.edge,
        snap.width_logical,
        snap.collapsed,
    );

    let defer_to_win_appbar =
        cfg!(target_os = "windows") && snap.reserve_work_area && !snap.collapsed;
    let hwnd_raw = windows::open_or_position_split_dock_window(
        app,
        dock_rect,
        snap.exclude_from_capture,
        !defer_to_win_appbar,
    )?;

    let mut reserved_active = false;
    if snap.reserve_work_area && !snap.collapsed {
        if let Some((os_dock, os_rem)) =
            apply_split_dock_work_area(hwnd_raw, &disp, snap.edge, dock_rect.width)
        {
            dock_rect = os_dock;
            remaining_rect = os_rem;
            reserved_active = true;
            if defer_to_win_appbar {
                // `apply_split_dock_work_area` reveals the HWND via Win32 `SWP_SHOWWINDOW`, which
                // bypasses Tauri/WebView2 controller visibility notifications; explicitly wake
                // the WebView2 compositor so re-opened Split Dock never appears blank/white.
                if let Some(win) = app.get_webview_window(windows::WINDOW_SPLIT_DOCK) {
                    let _ = win.show();
                    windows::wake_webview_compositor(&win, true);
                }
            }
            if auto_fit_external {
                let _ = fit_external_window_to_rect(remaining_rect, scale);
            }
        } else {
            if defer_to_win_appbar {
                let _ = windows::open_or_position_split_dock_window(
                    app,
                    dock_rect,
                    snap.exclude_from_capture,
                    true,
                );
            }
            if auto_fit_external && fit_external_window_to_rect(remaining_rect, scale) {
                reserved_active = true;
            }
        }
    }

    let updated = {
        let mut guard = state
            .split_dock
            .lock()
            .map_err(|_| "split_dock lock poisoned".to_string())?;
        guard.display_id = disp.display_id;
        guard.dock_rect = dock_rect;
        guard.remaining_work_rect = remaining_rect;
        guard.work_area_reserved_active = reserved_active;
        guard.clone()
    };

    let _ = app.emit("split-dock-updated", &updated);
    Ok(updated)
}

fn store_frame_pinned(
    state: &AppState,
    frame: RgbaFrame,
    prefix: &str,
) -> Result<(String, u32, u32), String> {
    let (w, h) = (frame.width.max(1), frame.height.max(1));
    let (fid, entry) = {
        let mut store = state
            .frames
            .lock()
            .map_err(|_| "frame store lock poisoned".to_string())?;
        let (id, ent) = store.insert_and_get_entry(frame, prefix);
        store.mark_pinned(&id);
        (id, ent)
    };
    tauri::async_runtime::spawn_blocking(move || {
        let _ = entry.encoded_png();
    });
    Ok((fid, w, h))
}

fn check_dock_capacity_unlocked(app: &AppHandle, state: &AppState) -> Result<(), String> {
    let current_count = state
        .split_dock
        .lock()
        .map(|g| g.items.len() as u32)
        .unwrap_or(0);
    let status = state.resolve_entitlement_status();
    if is_feature_unlocked(&status, ProFeatureKey::UnlimitedPin, current_count) {
        return Ok(());
    }
    state.track_paywall_view(Some(ProFeatureKey::UnlimitedPin));
    if let Ok(mut trig) = state.active_paywall_trigger.lock() {
        *trig = Some(ProFeatureKey::UnlimitedPin);
    }
    let _ = windows::open_paywall_window(app);
    Err(format!(
        "免费版分屏停靠栏同时支持 {DEFAULT_FREE_PIN_LIMIT} 张参考卡，升级专业版可不限张数"
    ))
}

/// Inserts an already-stored RGBA frame into the Split-Screen Reference Dock and opens the dock.
pub fn push_frame_into_split_dock(
    app: &AppHandle,
    state: &AppState,
    frame: RgbaFrame,
    title: String,
    text_content: Option<String>,
) -> Result<SplitDockState, String> {
    check_dock_capacity_unlocked(app, state)?;
    record_active_external_window();

    let is_text = text_content
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());
    let (fid, w, h) = store_frame_pinned(state, frame, "dock")?;
    let item = SplitDockItem {
        id: format!("dock_{}", uuid::Uuid::new_v4().simple()),
        kind: if is_text {
            SplitDockItemKind::Text
        } else {
            SplitDockItemKind::Image
        },
        title,
        frame_id: fid,
        width: w,
        height: h,
        text_content: text_content.unwrap_or_default(),
        created_at: now_epoch_ms(),
    };

    {
        let mut guard = state
            .split_dock
            .lock()
            .map_err(|_| "split_dock lock poisoned".to_string())?;
        guard.items.insert(0, item);
        guard.open = true;
        guard.collapsed = false;
    }

    apply_split_dock_window_and_work_area(app, state, true)
}

fn materialize_pin_frame_for_split(
    state: &AppState,
    meta: &PinWindowMeta,
    prefix: &str,
) -> Result<(String, u32, u32), String> {
    if !pin_has_visual_transform(meta) {
        let mut store = state
            .frames
            .lock()
            .map_err(|_| "frame store lock poisoned".to_string())?;
        store.mark_pinned(&meta.frame_id);
        let (w, h) = store
            .get(&meta.frame_id)
            .map(|f| (f.width.max(1), f.height.max(1)))
            .unwrap_or((meta.original_width.max(1), meta.original_height.max(1)));
        return Ok((meta.frame_id.clone(), w, h));
    }

    let source_frame = state
        .frames
        .lock()
        .map_err(|_| "frame store lock poisoned".to_string())?
        .get(&meta.frame_id)
        .ok_or_else(|| "贴图源图像已释放".to_string())?;
    let transformed = apply_pin_frame_transform(&source_frame, meta)?;
    store_frame_pinned(state, transformed, prefix)
}

fn load_image_slot_from_source(
    state: &AppState,
    source_kind: &str,
    source_id: Option<&str>,
) -> Result<CompareImageSlot, String> {
    let kind = source_kind.trim().to_ascii_lowercase();
    match kind.as_str() {
        "pin" => {
            let pid = source_id.ok_or_else(|| "缺少贴图 ID".to_string())?;
            let meta = state
                .pins
                .lock()
                .map_err(|_| "pins lock poisoned".to_string())?
                .iter()
                .find(|p| p.pin_id == pid)
                .cloned()
                .ok_or_else(|| "未找到目标置顶贴图".to_string())?;
            let (fid, w, h) = materialize_pin_frame_for_split(state, &meta, "cmp")?;
            Ok(CompareImageSlot {
                label: if meta.is_text_card {
                    "文字贴图".to_string()
                } else {
                    format!("桌面贴图 ({w}×{h})")
                },
                frame_id: fid,
                width: w,
                height: h,
                source_kind: "pin".to_string(),
            })
        }
        "dock" => {
            let did = source_id.ok_or_else(|| "缺少分屏卡 ID".to_string())?;
            let item = state
                .split_dock
                .lock()
                .map_err(|_| "split_dock lock poisoned".to_string())?
                .items
                .iter()
                .find(|it| it.id == did)
                .cloned()
                .ok_or_else(|| "未找到目标分屏参考卡".to_string())?;
            let source_kind = if let Some((media_id, file_path)) =
                parse_split_dock_video_marker(&item.text_content)
            {
                if is_gif_file_path(Path::new(&file_path)) {
                    format!("gif:{media_id}:{file_path}")
                } else {
                    format!("video:{media_id}:{file_path}")
                }
            } else {
                "dock".to_string()
            };
            Ok(CompareImageSlot {
                label: if item.title.trim().is_empty() {
                    format!("分屏卡 ({}×{})", item.width, item.height)
                } else {
                    item.title
                },
                frame_id: item.frame_id,
                width: item.width.max(1),
                height: item.height.max(1),
                source_kind,
            })
        }
        "history" => {
            let hid = source_id.ok_or_else(|| "缺少历史截图 ID".to_string())?;
            let hist = state
                .history
                .lock()
                .map_err(|_| "history lock poisoned".to_string())?
                .iter()
                .find(|h| h.id == hid)
                .cloned()
                .ok_or_else(|| "未找到目标历史记录".to_string())?;
            let resolved = state
                .resolve_existing_media_path(&hist.file_path, hist.kind)
                .ok_or_else(|| "历史媒体文件已移动或超出受管目录".to_string())?;
            if hist.kind == CaptureHistoryKind::Gif || is_gif_file_path(&resolved) {
                return load_gif_compare_slot(state, &resolved, Some(&hist.title));
            }
            if hist.kind == CaptureHistoryKind::Recording || is_video_file_path(&resolved) {
                return load_video_compare_slot(state, &resolved, Some(&hist.title));
            }
            let frame = decode_image_file(&resolved)
                .map_err(|e| format!("读取历史截图失败: {e}"))?;
            let (fid, w, h) = store_frame_pinned(state, frame, "cmp")?;
            Ok(CompareImageSlot {
                label: if hist.title.trim().is_empty() {
                    format!("历史截图 ({w}×{h})")
                } else {
                    hist.title
                },
                frame_id: fid,
                width: w,
                height: h,
                source_kind: "history".to_string(),
            })
        }
        "clipboard" => {
            if let Some(eid) = source_id.filter(|s| !s.trim().is_empty()) {
                let entry = state
                    .clipboard_entries
                    .lock()
                    .map_err(|_| "clipboard lock poisoned".to_string())?
                    .iter()
                    .find(|c| c.id == eid)
                    .cloned()
                    .ok_or_else(|| "未找到目标剪贴板条目".to_string())?;
                if let Some(ref img_path) = entry.image_path {
                    let resolved = state
                        .resolve_existing_clipboard_image_path(img_path)
                        .ok_or_else(|| "剪贴板图片文件已移动或超出受管目录".to_string())?;
                    if is_gif_file_path(&resolved) {
                        return load_gif_compare_slot(state, &resolved, Some("剪贴板动图"));
                    }
                    let frame = decode_image_file(&resolved)
                        .map_err(|e| format!("读取剪贴板图片失败: {e}"))?;
                    let (fid, w, h) = store_frame_pinned(state, frame, "cmp")?;
                    return Ok(CompareImageSlot {
                        label: format!("剪贴板图片 ({w}×{h})"),
                        frame_id: fid,
                        width: w,
                        height: h,
                        source_kind: "clipboard".to_string(),
                    });
                }
                return Err("该剪贴板条目不是图片".to_string());
            }
            match read_clipboard_payload().map_err(|e| format!("读取系统剪贴板失败: {e}"))?
            {
                ClipboardPayload::Image(frame) => {
                    let (fid, w, h) = store_frame_pinned(state, frame, "cmp")?;
                    Ok(CompareImageSlot {
                        label: format!("系统剪贴板 ({w}×{h})"),
                        frame_id: fid,
                        width: w,
                        height: h,
                        source_kind: "clipboard".to_string(),
                    })
                }
                _ => Err("当前系统剪贴板中没有图片".to_string()),
            }
        }
        "file" => {
            let path = source_id
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "请选择有效的本地图片或视频文件".to_string())?;
            let p = Path::new(path);
            if is_gif_file_path(p) {
                if !p.is_file() {
                    return Err("目标本地动图文件不存在或无法访问".to_string());
                }
                return load_gif_compare_slot(state, p, None);
            }
            if is_video_file_path(p) {
                if !p.is_file() {
                    return Err("目标本地视频文件不存在或无法访问".to_string());
                }
                return load_video_compare_slot(state, p, None);
            }
            let frame = decode_image_file(p).map_err(|e| format!("无法解码本地图片: {e}"))?;
            let (fid, w, h) = store_frame_pinned(state, frame, "cmp")?;
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| format!("本地图片 ({w}×{h})"));
            Ok(CompareImageSlot {
                label: name,
                frame_id: fid,
                width: w,
                height: h,
                source_kind: "file".to_string(),
            })
        }
        "frame" => {
            let fid = source_id
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "缺少图像帧 ID".to_string())?;
            let mut store = state
                .frames
                .lock()
                .map_err(|_| "frame store lock poisoned".to_string())?;
            let frame = store
                .get(fid)
                .ok_or_else(|| "目标图像帧已过期或不存在".to_string())?;
            store.mark_pinned(fid);
            Ok(CompareImageSlot {
                label: format!("截图 ({}×{})", frame.width, frame.height),
                frame_id: fid.to_string(),
                width: frame.width.max(1),
                height: frame.height.max(1),
                source_kind: "frame".to_string(),
            })
        }
        other => Err(format!("不支持的图片来源类型: {other}")),
    }
}

// ============================================================================
// Tauri Commands: Split-Screen Reference Dock
// ============================================================================

#[tauri::command]
pub fn get_split_dock_state(state: State<'_, AppState>) -> Result<SplitDockState, String> {
    let guard = state
        .split_dock
        .lock()
        .map_err(|_| "split_dock lock poisoned".to_string())?;
    Ok(guard.clone())
}

#[tauri::command]
pub async fn open_or_toggle_split_dock(
    app: AppHandle,
    state: State<'_, AppState>,
    edge: Option<SplitDockEdge>,
    display_id: Option<u32>,
) -> Result<SplitDockState, String> {
    record_active_external_window();
    let mut cfg_to_save: Option<SplitDockConfig> = None;
    {
        let mut guard = state
            .split_dock
            .lock()
            .map_err(|_| "split_dock lock poisoned".to_string())?;
        if let Some(e) = edge {
            guard.edge = e;
            cfg_to_save = Some(SplitDockConfig {
                edge: guard.edge,
                width_logical: guard.width_logical,
                reserve_work_area: guard.reserve_work_area,
                exclude_from_capture: guard.exclude_from_capture,
            });
        }
        if let Some(did) = display_id {
            guard.display_id = did;
        }
        if !guard.open {
            guard.open = true;
            guard.collapsed = false;
        } else if edge.is_none() {
            // Hotkey / toggle behavior: collapse when expanded, expand when collapsed
            guard.collapsed = !guard.collapsed;
        } else {
            guard.collapsed = false;
        }
    }
    if let Some(cfg) = cfg_to_save {
        persist_split_dock_config(&app, &state, cfg);
    }
    apply_split_dock_window_and_work_area(&app, &state, true)
}

#[tauri::command]
pub async fn close_split_dock(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SplitDockState, String> {
    {
        let mut guard = state
            .split_dock
            .lock()
            .map_err(|_| "split_dock lock poisoned".to_string())?;
        guard.open = false;
        guard.collapsed = false;
    }
    apply_split_dock_window_and_work_area(&app, &state, false)
}

#[tauri::command]
pub async fn set_split_dock_collapsed(
    app: AppHandle,
    state: State<'_, AppState>,
    collapsed: bool,
) -> Result<SplitDockState, String> {
    if !collapsed {
        record_active_external_window();
    }
    {
        let mut guard = state
            .split_dock
            .lock()
            .map_err(|_| "split_dock lock poisoned".to_string())?;
        guard.open = true;
        guard.collapsed = collapsed;
    }
    apply_split_dock_window_and_work_area(&app, &state, !collapsed)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn update_split_dock_layout(
    app: AppHandle,
    state: State<'_, AppState>,
    edge: Option<SplitDockEdge>,
    width_logical: Option<u32>,
    reserve_work_area: Option<bool>,
    exclude_from_capture: Option<bool>,
    display_id: Option<u32>,
) -> Result<SplitDockState, String> {
    let cfg = {
        let mut guard = state
            .split_dock
            .lock()
            .map_err(|_| "split_dock lock poisoned".to_string())?;
        if let Some(e) = edge {
            guard.edge = e;
        }
        if let Some(w) = width_logical {
            guard.width_logical =
                w.clamp(MIN_SPLIT_DOCK_LOGICAL_WIDTH, MAX_SPLIT_DOCK_LOGICAL_WIDTH);
        }
        if let Some(r) = reserve_work_area {
            guard.reserve_work_area = r;
        }
        if let Some(ex) = exclude_from_capture {
            guard.exclude_from_capture = ex;
        }
        if let Some(did) = display_id {
            guard.display_id = did;
        }
        SplitDockConfig {
            edge: guard.edge,
            width_logical: guard.width_logical,
            reserve_work_area: guard.reserve_work_area,
            exclude_from_capture: guard.exclude_from_capture,
        }
    };
    persist_split_dock_config(&app, &state, cfg);
    apply_split_dock_window_and_work_area(&app, &state, true)
}

#[tauri::command]
pub async fn fit_active_window_beside_dock(state: State<'_, AppState>) -> Result<bool, String> {
    let (open, collapsed, remaining, disp_id) = {
        let guard = state
            .split_dock
            .lock()
            .map_err(|_| "split_dock lock poisoned".to_string())?;
        (
            guard.open,
            guard.collapsed,
            guard.remaining_work_rect,
            guard.display_id,
        )
    };
    if !open || collapsed || remaining.width < 200 || remaining.height < 160 {
        return Ok(false);
    }
    let disp = resolve_target_display(Some(disp_id));
    let scale = if disp.scale_factor.is_finite() {
        disp.scale_factor.clamp(0.5, 4.0)
    } else {
        1.0
    };
    let fitted =
        tauri::async_runtime::spawn_blocking(move || fit_external_window_to_rect(remaining, scale))
            .await
            .map_err(|e| format!("调整主窗口分屏布局异常: {e}"))?;
    Ok(fitted)
}

#[tauri::command]
pub async fn add_item_to_split_dock(
    app: AppHandle,
    state: State<'_, AppState>,
    source_kind: String,
    source_id: Option<String>,
    text: Option<String>,
) -> Result<SplitDockState, String> {
    let kind = source_kind.trim().to_ascii_lowercase();
    match kind.as_str() {
        "all_pins" => {
            let active_pins = state
                .pins
                .lock()
                .map_err(|_| "pins lock poisoned".to_string())?
                .clone();
            if active_pins.is_empty() {
                return Err("当前桌面没有可收拢的置顶贴图".to_string());
            }
            record_active_external_window();
            let status = state.resolve_entitlement_status();
            let mut moved = 0usize;
            for meta in active_pins {
                let current_count = state
                    .split_dock
                    .lock()
                    .map(|g| g.items.len() as u32)
                    .unwrap_or(0);
                if !is_feature_unlocked(&status, ProFeatureKey::UnlimitedPin, current_count) {
                    break;
                }
                let Ok((fid, w, h)) = materialize_pin_frame_for_split(&state, &meta, "dock") else {
                    continue;
                };
                let item = SplitDockItem {
                    id: format!("dock_{}", uuid::Uuid::new_v4().simple()),
                    kind: if meta.is_text_card {
                        SplitDockItemKind::Text
                    } else {
                        SplitDockItemKind::Image
                    },
                    title: if meta.is_text_card {
                        meta.card_text
                            .as_deref()
                            .unwrap_or("文字便签")
                            .lines()
                            .next()
                            .unwrap_or("文字便签")
                            .chars()
                            .take(28)
                            .collect()
                    } else {
                        format!("贴图 ({w}×{h})")
                    },
                    frame_id: fid.clone(),
                    width: w,
                    height: h,
                    text_content: meta.card_text.clone().unwrap_or_default(),
                    created_at: now_epoch_ms(),
                };
                if let Ok(mut dock) = state.split_dock.lock() {
                    dock.items.insert(0, item);
                    dock.open = true;
                    dock.collapsed = false;
                }
                if let Ok(mut pins) = state.pins.lock() {
                    pins.retain(|p| p.pin_id != meta.pin_id);
                }
                if let Some(win) = app.get_webview_window(&meta.window_label) {
                    let _ = win.close();
                }
                if fid != meta.frame_id {
                    let _ = state.release_frame_if_unreferenced(&meta.frame_id);
                }
                moved += 1;
            }
            if moved == 0 {
                check_dock_capacity_unlocked(&app, &state)?;
            }
            let _ = app.emit("pins-updated", true);
            apply_split_dock_window_and_work_area(&app, &state, true)
        }
        "pin" => {
            check_dock_capacity_unlocked(&app, &state)?;
            let pid = source_id
                .as_deref()
                .ok_or_else(|| "缺少贴图 ID".to_string())?;
            let meta = state
                .pins
                .lock()
                .map_err(|_| "pins lock poisoned".to_string())?
                .iter()
                .find(|p| p.pin_id == pid)
                .cloned()
                .ok_or_else(|| "未找到目标置顶贴图".to_string())?;
            record_active_external_window();
            let (fid, w, h) = materialize_pin_frame_for_split(&state, &meta, "dock")?;
            let item = SplitDockItem {
                id: format!("dock_{}", uuid::Uuid::new_v4().simple()),
                kind: if meta.is_text_card {
                    SplitDockItemKind::Text
                } else {
                    SplitDockItemKind::Image
                },
                title: if meta.is_text_card {
                    meta.card_text
                        .as_deref()
                        .unwrap_or("文字便签")
                        .lines()
                        .next()
                        .unwrap_or("文字便签")
                        .chars()
                        .take(28)
                        .collect()
                } else {
                    format!("贴图 ({w}×{h})")
                },
                frame_id: fid.clone(),
                width: w,
                height: h,
                text_content: meta.card_text.clone().unwrap_or_default(),
                created_at: now_epoch_ms(),
            };
            {
                let mut dock = state
                    .split_dock
                    .lock()
                    .map_err(|_| "split_dock lock poisoned".to_string())?;
                dock.items.insert(0, item);
                dock.open = true;
                dock.collapsed = false;
            }
            if let Ok(mut pins) = state.pins.lock() {
                pins.retain(|p| p.pin_id != meta.pin_id);
            }
            if let Some(win) = app.get_webview_window(&meta.window_label) {
                let _ = win.close();
            }
            if fid != meta.frame_id {
                let _ = state.release_frame_if_unreferenced(&meta.frame_id);
            }
            let _ = app.emit("pins-updated", true);
            apply_split_dock_window_and_work_area(&app, &state, true)
        }
        "history" => {
            check_dock_capacity_unlocked(&app, &state)?;
            let hid = source_id
                .as_deref()
                .ok_or_else(|| "缺少历史记录 ID".to_string())?;
            let hist = state
                .history
                .lock()
                .map_err(|_| "history lock poisoned".to_string())?
                .iter()
                .find(|h| h.id == hid)
                .cloned()
                .ok_or_else(|| "未找到目标历史记录".to_string())?;
            let resolved = state
                .resolve_existing_media_path(&hist.file_path, hist.kind)
                .ok_or_else(|| "历史媒体文件已移动或超出受管目录".to_string())?;
            if hist.kind == CaptureHistoryKind::Gif || is_gif_file_path(&resolved) {
                record_active_external_window();
                let media_id = state.register_media_file(&resolved);
                let marker = encode_split_dock_video_marker(&media_id, &resolved);
                let app_bg = app.clone();
                let resolved_bg = resolved.clone();
                let cover = tauri::async_runtime::spawn_blocking(move || {
                    let st = app_bg.state::<AppState>();
                    build_gif_cover_or_fallback_frame(&st, &resolved_bg)
                })
                .await
                .map_err(|e| format!("提取动图首帧线程异常: {e}"))?;
                let (fid, w, h) = store_frame_pinned(&state, cover, "dock_gif")?;
                let title = if hist.title.trim().is_empty() {
                    resolved
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| format!("动图参考 ({w}×{h})"))
                } else {
                    hist.title
                };
                let item = SplitDockItem {
                    id: format!("dock_{}", uuid::Uuid::new_v4().simple()),
                    kind: SplitDockItemKind::Image,
                    title,
                    frame_id: fid,
                    width: w,
                    height: h,
                    text_content: marker,
                    created_at: now_epoch_ms(),
                };
                {
                    let mut dock = state
                        .split_dock
                        .lock()
                        .map_err(|_| "split_dock lock poisoned".to_string())?;
                    dock.items.insert(0, item);
                    dock.open = true;
                    dock.collapsed = false;
                }
                return apply_split_dock_window_and_work_area(&app, &state, true);
            }
            if hist.kind == CaptureHistoryKind::Recording || is_video_file_path(&resolved) {
                record_active_external_window();
                let media_id = state.register_media_file(&resolved);
                let marker = encode_split_dock_video_marker(&media_id, &resolved);
                let app_bg = app.clone();
                let resolved_bg = resolved.clone();
                let cover = tauri::async_runtime::spawn_blocking(move || {
                    let st = app_bg.state::<AppState>();
                    build_video_cover_or_fallback_frame(&st, &resolved_bg)
                })
                .await
                .map_err(|e| format!("提取视频封面线程异常: {e}"))?;
                let (fid, w, h) = store_frame_pinned(&state, cover, "dock_vid")?;
                let title = if hist.title.trim().is_empty() {
                    resolved
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| format!("录屏参考 ({w}×{h})"))
                } else {
                    hist.title
                };
                let item = SplitDockItem {
                    id: format!("dock_{}", uuid::Uuid::new_v4().simple()),
                    kind: SplitDockItemKind::Image,
                    title,
                    frame_id: fid,
                    width: w,
                    height: h,
                    text_content: marker,
                    created_at: now_epoch_ms(),
                };
                {
                    let mut dock = state
                        .split_dock
                        .lock()
                        .map_err(|_| "split_dock lock poisoned".to_string())?;
                    dock.items.insert(0, item);
                    dock.open = true;
                    dock.collapsed = false;
                }
                return apply_split_dock_window_and_work_area(&app, &state, true);
            }
            let frame = tauri::async_runtime::spawn_blocking(move || {
                decode_image_file(&resolved)
                    .map_err(|e| format!("读取历史截图失败: {e}"))
            })
            .await
            .map_err(|e| format!("读取历史截图线程异常: {e}"))??;
            let title = if hist.title.trim().is_empty() {
                format!("历史截图 ({}×{})", frame.width, frame.height)
            } else {
                hist.title
            };
            push_frame_into_split_dock(&app, &state, frame, title, None)
        }
        "file" => {
            check_dock_capacity_unlocked(&app, &state)?;
            let raw_path = source_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "请选择有效的本地图片或视频文件".to_string())?;
            let path = Path::new(raw_path).to_path_buf();
            if !path.is_file() {
                return Err("目标本地文件不存在或无法访问".to_string());
            }
            let file_label = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "本地媒体".to_string());
            if is_gif_file_path(&path) {
                record_active_external_window();
                let media_id = state.register_media_file(&path);
                let marker = encode_split_dock_video_marker(&media_id, &path);
                let app_bg = app.clone();
                let path_bg = path.clone();
                let cover = tauri::async_runtime::spawn_blocking(move || {
                    let st = app_bg.state::<AppState>();
                    build_gif_cover_or_fallback_frame(&st, &path_bg)
                })
                .await
                .map_err(|e| format!("提取动图首帧线程异常: {e}"))?;
                let (fid, w, h) = store_frame_pinned(&state, cover, "dock_gif")?;
                let item = SplitDockItem {
                    id: format!("dock_{}", uuid::Uuid::new_v4().simple()),
                    kind: SplitDockItemKind::Image,
                    title: file_label,
                    frame_id: fid,
                    width: w,
                    height: h,
                    text_content: marker,
                    created_at: now_epoch_ms(),
                };
                {
                    let mut dock = state
                        .split_dock
                        .lock()
                        .map_err(|_| "split_dock lock poisoned".to_string())?;
                    dock.items.insert(0, item);
                    dock.open = true;
                    dock.collapsed = false;
                }
                return apply_split_dock_window_and_work_area(&app, &state, true);
            }
            if is_video_file_path(&path) {
                record_active_external_window();
                let media_id = state.register_media_file(&path);
                let marker = encode_split_dock_video_marker(&media_id, &path);
                let app_bg = app.clone();
                let path_bg = path.clone();
                let cover = tauri::async_runtime::spawn_blocking(move || {
                    let st = app_bg.state::<AppState>();
                    build_video_cover_or_fallback_frame(&st, &path_bg)
                })
                .await
                .map_err(|e| format!("提取视频封面线程异常: {e}"))?;
                let (fid, w, h) = store_frame_pinned(&state, cover, "dock_vid")?;
                let item = SplitDockItem {
                    id: format!("dock_{}", uuid::Uuid::new_v4().simple()),
                    kind: SplitDockItemKind::Image,
                    title: file_label,
                    frame_id: fid,
                    width: w,
                    height: h,
                    text_content: marker,
                    created_at: now_epoch_ms(),
                };
                {
                    let mut dock = state
                        .split_dock
                        .lock()
                        .map_err(|_| "split_dock lock poisoned".to_string())?;
                    dock.items.insert(0, item);
                    dock.open = true;
                    dock.collapsed = false;
                }
                return apply_split_dock_window_and_work_area(&app, &state, true);
            }
            let frame = tauri::async_runtime::spawn_blocking(move || {
                decode_image_file(&path).map_err(|e| format!("读取本地图片失败: {e}"))
            })
            .await
            .map_err(|e| format!("读取本地图片线程异常: {e}"))??;
            push_frame_into_split_dock(&app, &state, frame, file_label, None)
        }
        "clipboard" => {
            check_dock_capacity_unlocked(&app, &state)?;
            if let Some(eid) = source_id.as_deref().filter(|s| !s.trim().is_empty()) {
                let entry = state
                    .clipboard_entries
                    .lock()
                    .map_err(|_| "clipboard lock poisoned".to_string())?
                    .iter()
                    .find(|c| c.id == eid)
                    .cloned()
                    .ok_or_else(|| "未找到目标剪贴板条目".to_string())?;
                if let Some(img_path) = entry.image_path.clone() {
                    let resolved = state
                        .resolve_existing_clipboard_image_path(&img_path)
                        .ok_or_else(|| "剪贴板图片文件已移动或超出受管目录".to_string())?;
                    if is_gif_file_path(&resolved) {
                        record_active_external_window();
                        let media_id = state.register_media_file(&resolved);
                        let marker = encode_split_dock_video_marker(&media_id, &resolved);
                        let app_bg = app.clone();
                        let resolved_bg = resolved.clone();
                        let cover = tauri::async_runtime::spawn_blocking(move || {
                            let st = app_bg.state::<AppState>();
                            build_gif_cover_or_fallback_frame(&st, &resolved_bg)
                        })
                        .await
                        .map_err(|e| format!("提取剪贴板动图首帧线程异常: {e}"))?;
                        let (fid, w, h) = store_frame_pinned(&state, cover, "dock_gif")?;
                        let item = SplitDockItem {
                            id: format!("dock_{}", uuid::Uuid::new_v4().simple()),
                            kind: SplitDockItemKind::Image,
                            title: format!("剪贴板动图 ({w}×{h})"),
                            frame_id: fid,
                            width: w,
                            height: h,
                            text_content: marker,
                            created_at: now_epoch_ms(),
                        };
                        {
                            let mut dock = state
                                .split_dock
                                .lock()
                                .map_err(|_| "split_dock lock poisoned".to_string())?;
                            dock.items.insert(0, item);
                            dock.open = true;
                            dock.collapsed = false;
                        }
                        return apply_split_dock_window_and_work_area(&app, &state, true);
                    }
                    let frame = tauri::async_runtime::spawn_blocking(move || {
                        decode_image_file(&resolved)
                            .map_err(|e| format!("读取剪贴板图片失败: {e}"))
                    })
                    .await
                    .map_err(|e| format!("读取剪贴板图片线程异常: {e}"))??;
                    let title = format!("剪贴板图 ({}×{})", frame.width, frame.height);
                    return push_frame_into_split_dock(&app, &state, frame, title, None);
                }
                let content = entry.text_content.clone();
                if content.trim().is_empty() {
                    return Err("剪贴板条目为空".to_string());
                }
                let content_for_render = content.clone();
                let frame = tauri::async_runtime::spawn_blocking(move || {
                    render_text_card_rgba(&content_for_render)
                })
                .await
                .map_err(|e| format!("渲染文字卡片异常: {e}"))?;
                let title: String = content
                    .lines()
                    .next()
                    .unwrap_or("剪贴板文本")
                    .chars()
                    .take(28)
                    .collect();
                return push_frame_into_split_dock(&app, &state, frame, title, Some(content));
            }

            let payload = tauri::async_runtime::spawn_blocking(|| {
                read_clipboard_payload().map_err(|e| format!("读取系统剪贴板失败: {e}"))
            })
            .await
            .map_err(|e| format!("读取系统剪贴板线程异常: {e}"))??;
            match payload {
                ClipboardPayload::Image(frame) => {
                    let title = format!("剪贴板图 ({}×{})", frame.width, frame.height);
                    push_frame_into_split_dock(&app, &state, frame, title, None)
                }
                ClipboardPayload::Text(raw) if !raw.trim().is_empty() => {
                    let raw_c = raw.clone();
                    let frame =
                        tauri::async_runtime::spawn_blocking(move || render_text_card_rgba(&raw_c))
                            .await
                            .map_err(|e| format!("渲染文字卡片异常: {e}"))?;
                    let title: String = raw
                        .lines()
                        .next()
                        .unwrap_or("剪贴板文本")
                        .chars()
                        .take(28)
                        .collect();
                    push_frame_into_split_dock(&app, &state, frame, title, Some(raw))
                }
                _ => Err("当前系统剪贴板中没有可放入分屏栏的图片或文本".to_string()),
            }
        }
        "text" => {
            check_dock_capacity_unlocked(&app, &state)?;
            let raw = text
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| "请输入要放入分屏栏的参考文本".to_string())?;
            let raw_c = raw.clone();
            let frame = tauri::async_runtime::spawn_blocking(move || render_text_card_rgba(&raw_c))
                .await
                .map_err(|e| format!("渲染文字卡片异常: {e}"))?;
            let title: String = raw
                .lines()
                .next()
                .unwrap_or("参考便签")
                .chars()
                .take(28)
                .collect();
            push_frame_into_split_dock(&app, &state, frame, title, Some(raw))
        }
        "frame" => {
            check_dock_capacity_unlocked(&app, &state)?;
            let fid = source_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "缺少图像帧 ID".to_string())?;
            let (w, h) = {
                let mut store = state
                    .frames
                    .lock()
                    .map_err(|_| "frame store lock poisoned".to_string())?;
                let f = store
                    .get(fid)
                    .ok_or_else(|| "目标图像帧不存在或已失效".to_string())?;
                store.mark_pinned(fid);
                (f.width.max(1), f.height.max(1))
            };
            record_active_external_window();
            let item = SplitDockItem {
                id: format!("dock_{}", uuid::Uuid::new_v4().simple()),
                kind: SplitDockItemKind::Image,
                title: format!("截图 ({w}×{h})"),
                frame_id: fid.to_string(),
                width: w,
                height: h,
                text_content: String::new(),
                created_at: now_epoch_ms(),
            };
            {
                let mut dock = state
                    .split_dock
                    .lock()
                    .map_err(|_| "split_dock lock poisoned".to_string())?;
                dock.items.insert(0, item);
                dock.open = true;
                dock.collapsed = false;
            }
            apply_split_dock_window_and_work_area(&app, &state, true)
        }
        other => Err(format!("不支持的分屏栏来源类型: {other}")),
    }
}

#[tauri::command]
pub async fn pop_dock_item_to_pin(
    app: AppHandle,
    state: State<'_, AppState>,
    item_id: String,
) -> Result<PinWindowMeta, String> {
    let app_chk = app.clone();
    let unlocked = tauri::async_runtime::spawn_blocking(move || {
        app_chk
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
        return Err(format!(
            "免费版同时支持 {DEFAULT_FREE_PIN_LIMIT} 张置顶贴图，升级专业版可不限张数"
        ));
    }

    let (popped_idx, popped) = {
        let mut dock = state
            .split_dock
            .lock()
            .map_err(|_| "split_dock lock poisoned".to_string())?;
        let idx = dock
            .items
            .iter()
            .position(|it| it.id == item_id)
            .ok_or_else(|| "未找到目标分屏参考卡".to_string())?;
        let item = dock.items.remove(idx);
        let updated = dock.clone();
        drop(dock);
        let _ = app.emit("split-dock-updated", &updated);
        (idx, item)
    };

    let is_text = popped.kind == SplitDockItemKind::Text && !popped.text_content.trim().is_empty();
    let card_text = if is_text {
        Some(popped.text_content.clone())
    } else {
        None
    };
    match create_and_open_pin(
        &app,
        &state,
        popped.frame_id.clone(),
        popped.width.max(1),
        popped.height.max(1),
        None,
        is_text,
        card_text,
    ) {
        Ok(meta) => Ok(meta),
        Err(err) => {
            if let Ok(mut dock) = state.split_dock.lock() {
                let insert_at = popped_idx.min(dock.items.len());
                dock.items.insert(insert_at, popped);
                let restored = dock.clone();
                drop(dock);
                let _ = app.emit("split-dock-updated", &restored);
            }
            Err(err)
        }
    }
}

#[tauri::command]
pub fn remove_split_dock_item(
    app: AppHandle,
    state: State<'_, AppState>,
    item_id: String,
) -> Result<SplitDockState, String> {
    let (removed_fid, updated) = {
        let mut dock = state
            .split_dock
            .lock()
            .map_err(|_| "split_dock lock poisoned".to_string())?;
        let fid = dock
            .items
            .iter()
            .position(|it| it.id == item_id)
            .map(|pos| dock.items.remove(pos).frame_id);
        (fid, dock.clone())
    };
    if let Some(fid) = removed_fid {
        let _ = state.release_frame_if_unreferenced(&fid);
    }
    let _ = app.emit("split-dock-updated", &updated);
    Ok(updated)
}

#[tauri::command]
pub fn reorder_split_dock_item(
    app: AppHandle,
    state: State<'_, AppState>,
    item_id: String,
    direction: i32,
) -> Result<SplitDockState, String> {
    let updated = {
        let mut dock = state
            .split_dock
            .lock()
            .map_err(|_| "split_dock lock poisoned".to_string())?;
        if let Some(pos) = dock.items.iter().position(|it| it.id == item_id) {
            if direction < 0 && pos > 0 {
                dock.items.swap(pos, pos - 1);
            } else if direction > 0 && pos + 1 < dock.items.len() {
                dock.items.swap(pos, pos + 1);
            }
        }
        dock.clone()
    };
    let _ = app.emit("split-dock-updated", &updated);
    Ok(updated)
}

#[tauri::command]
pub fn clear_split_dock_items(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SplitDockState, String> {
    let (drained_fids, updated) = {
        let mut dock = state
            .split_dock
            .lock()
            .map_err(|_| "split_dock lock poisoned".to_string())?;
        let fids: Vec<String> = dock.items.drain(..).map(|it| it.frame_id).collect();
        (fids, dock.clone())
    };
    for fid in drained_fids {
        let _ = state.release_frame_if_unreferenced(&fid);
    }
    let _ = app.emit("split-dock-updated", &updated);
    Ok(updated)
}

#[tauri::command]
pub async fn copy_split_dock_item(
    app: AppHandle,
    state: State<'_, AppState>,
    item_id: String,
) -> Result<(), String> {
    let item = state
        .split_dock
        .lock()
        .map_err(|_| "split_dock lock poisoned".to_string())?
        .items
        .iter()
        .find(|it| it.id == item_id)
        .cloned()
        .ok_or_else(|| "未找到目标分屏参考卡".to_string())?;

    if item.kind == SplitDockItemKind::Text && !item.text_content.trim().is_empty() {
        let text = item.text_content;
        tauri::async_runtime::spawn_blocking(move || {
            copy_text_to_clipboard(&text).map_err(|e| format!("复制便签文字失败: {e}"))
        })
        .await
        .map_err(|e| format!("复制便签文字线程异常: {e}"))??;
        windows::maybe_show_tray_toast(&app, &state, "已复制参考文字", &item.title, "success");
        return Ok(());
    }

    let frame = state
        .frames
        .lock()
        .map_err(|_| "frame store lock poisoned".to_string())?
        .get(&item.frame_id)
        .ok_or_else(|| "分屏参考图源帧已释放".to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        copy_rgba_to_clipboard(&frame).map_err(|e| format!("复制分屏参考图失败: {e}"))
    })
    .await
    .map_err(|e| format!("复制分屏参考图线程异常: {e}"))??;
    windows::maybe_show_tray_toast(&app, &state, "已复制分屏参考图", &item.title, "success");
    Ok(())
}

#[tauri::command]
pub async fn save_split_dock_item(
    state: State<'_, AppState>,
    item_id: String,
    target_path: Option<String>,
) -> Result<String, String> {
    let item = state
        .split_dock
        .lock()
        .map_err(|_| "split_dock lock poisoned".to_string())?
        .items
        .iter()
        .find(|it| it.id == item_id)
        .cloned()
        .ok_or_else(|| "未找到目标分屏参考卡".to_string())?;

    let default_dir = state.effective_images_dir();
    if let Some((media_id, marker_path)) = parse_split_dock_video_marker(&item.text_content) {
        if is_gif_file_path(Path::new(&marker_path)) {
            let wants_gif = target_path.as_deref().is_none_or(|tp| {
                tp.trim().is_empty() || is_gif_file_path(Path::new(tp.trim()))
            });
            if wants_gif {
                if let Some(src_gif) = state
                    .resolve_media_file_path(&media_id)
                    .filter(|p| p.is_file())
                {
                    let dest = target_path
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(std::path::PathBuf::from)
                        .unwrap_or_else(|| {
                            default_dir.join(format!("SplitDock_{}.gif", now_epoch_ms()))
                        });
                    return tauri::async_runtime::spawn_blocking(move || {
                        if let Some(parent) = dest.parent() {
                            if !parent.as_os_str().is_empty() {
                                std::fs::create_dir_all(parent)
                                    .map_err(|e| format!("创建保存目录失败: {e}"))?;
                            }
                        }
                        std::fs::copy(&src_gif, &dest)
                            .map_err(|e| format!("保存动图文件失败: {e}"))?;
                        Ok(dest.to_string_lossy().into_owned())
                    })
                    .await
                    .map_err(|e| format!("保存分屏动图线程异常: {e}"))?;
                }
            }
        }
    }

    let frame = state
        .frames
        .lock()
        .map_err(|_| "frame store lock poisoned".to_string())?
        .get(&item.frame_id)
        .ok_or_else(|| "分屏参考图源帧已释放".to_string())?;
    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();

    tauri::async_runtime::spawn_blocking(move || {
        save_frame_with_policy(
            &frame,
            "SplitDock",
            &settings,
            target_path.as_deref(),
            &default_dir,
        )
    })
    .await
    .map_err(|e| format!("保存分屏参考图线程异常: {e}"))?
}

// ============================================================================
// Tauri Commands: Dual-Image Split & Curtain Compare Studio
// ============================================================================

#[tauri::command]
pub fn get_split_compare_session(
    state: State<'_, AppState>,
) -> Result<SplitCompareSession, String> {
    let guard = state
        .split_compare
        .lock()
        .map_err(|_| "split_compare lock poisoned".to_string())?;
    Ok(guard.clone())
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn open_split_compare(
    app: AppHandle,
    state: State<'_, AppState>,
    left_source_kind: Option<String>,
    left_source_id: Option<String>,
    right_source_kind: Option<String>,
    right_source_id: Option<String>,
    mode: Option<CompareViewMode>,
) -> Result<SplitCompareSession, String> {
    let app_bg = app.clone();
    let updated =
        tauri::async_runtime::spawn_blocking(move || -> Result<SplitCompareSession, String> {
            let st = app_bg.state::<AppState>();
            let (existing_left_fid, existing_right_fid) = st
                .split_compare
                .lock()
                .ok()
                .map(|g| {
                    (
                        g.left.as_ref().map(|s| s.frame_id.clone()),
                        g.right.as_ref().map(|s| s.frame_id.clone()),
                    )
                })
                .unwrap_or((None, None));
            let mut left_slot = match left_source_kind.as_deref() {
                Some(k) if !k.trim().is_empty() => Some(load_image_slot_from_source(
                    &st,
                    k,
                    left_source_id.as_deref(),
                )?),
                _ => None,
            };
            let mut right_slot = match right_source_kind.as_deref() {
                Some(k) if !k.trim().is_empty() => {
                    match load_image_slot_from_source(&st, k, right_source_id.as_deref()) {
                        Ok(slot) => Some(slot),
                        Err(err) => {
                            if let Some(ref l) = left_slot {
                                let _ = st.release_frame_if_unreferenced(&l.frame_id);
                            }
                            return Err(err);
                        }
                    }
                }
                _ => None,
            };

            // Smart auto-pairing: only fill slot(s) that are empty both in this request AND in the existing compare session
            let need_auto_left = left_slot.is_none() && existing_left_fid.is_none();
            let need_auto_right = right_slot.is_none() && existing_right_fid.is_none();
            if need_auto_left || need_auto_right {
                let mut candidates: Vec<(String, String)> = Vec::new();
                if let Ok(pins) = st.pins.lock() {
                    for p in pins.iter().rev() {
                        candidates.push(("pin".to_string(), p.pin_id.clone()));
                    }
                }
                if let Ok(dock) = st.split_dock.lock() {
                    for it in &dock.items {
                        candidates.push(("dock".to_string(), it.id.clone()));
                    }
                }
                if let Ok(hist) = st.history.lock() {
                    for h in hist.iter().take(8) {
                        candidates.push(("history".to_string(), h.id.clone()));
                    }
                }

                let skip_left = left_source_id.as_deref().unwrap_or("");
                let skip_right = right_source_id.as_deref().unwrap_or("");
                for (ck, cid) in candidates {
                    let still_need_left = need_auto_left && left_slot.is_none();
                    let still_need_right = need_auto_right && right_slot.is_none();
                    if !still_need_left && !still_need_right {
                        break;
                    }
                    if cid == skip_left || cid == skip_right {
                        continue;
                    }
                    if let Ok(slot) = load_image_slot_from_source(&st, &ck, Some(&cid)) {
                        let dup_left = left_slot
                            .as_ref()
                            .is_some_and(|l| l.frame_id == slot.frame_id)
                            || existing_left_fid.as_deref() == Some(slot.frame_id.as_str());
                        let dup_right = right_slot
                            .as_ref()
                            .is_some_and(|r| r.frame_id == slot.frame_id)
                            || existing_right_fid.as_deref() == Some(slot.frame_id.as_str());
                        if dup_left || dup_right {
                            let _ = st.release_frame_if_unreferenced(&slot.frame_id);
                            continue;
                        }
                        if still_need_left {
                            left_slot = Some(slot);
                        } else if still_need_right {
                            right_slot = Some(slot);
                        } else {
                            let _ = st.release_frame_if_unreferenced(&slot.frame_id);
                        }
                    }
                }
            }

            let (replaced_fids, next_session) = {
                let mut guard = st
                    .split_compare
                    .lock()
                    .map_err(|_| "split_compare lock poisoned".to_string())?;
                let mut old_fids: Vec<String> = Vec::new();
                if left_slot.is_some() || left_source_kind.is_some() {
                    if let Some(old) = guard.left.take() {
                        old_fids.push(old.frame_id);
                    }
                    guard.left = left_slot;
                }
                if right_slot.is_some() || right_source_kind.is_some() {
                    if let Some(old) = guard.right.take() {
                        old_fids.push(old.frame_id);
                    }
                    guard.right = right_slot;
                }
                if let Some(m) = mode {
                    guard.default_mode = m;
                }
                guard.updated_at = now_epoch_ms();
                (old_fids, guard.clone())
            };
            for fid in replaced_fids {
                let _ = st.release_frame_if_unreferenced(&fid);
            }
            Ok(next_session)
        })
        .await
        .map_err(|e| format!("初始化双图对比工作台异常: {e}"))??;

    windows::open_split_compare_window(&app)?;
    let _ = app.emit("split-compare-updated", &updated);
    let _ = state;
    Ok(updated)
}

#[tauri::command]
pub async fn set_split_compare_slot(
    app: AppHandle,
    slot: String,
    source_kind: String,
    source_id: Option<String>,
) -> Result<SplitCompareSession, String> {
    let target_left = match slot.trim().to_ascii_lowercase().as_str() {
        "left" | "a" => true,
        "right" | "b" => false,
        other => return Err(format!("无效的对比槽位: {other}")),
    };
    let app_bg = app.clone();
    let updated =
        tauri::async_runtime::spawn_blocking(move || -> Result<SplitCompareSession, String> {
            let st = app_bg.state::<AppState>();
            let loaded = load_image_slot_from_source(&st, &source_kind, source_id.as_deref())?;
            let (old_fid, next_session) = {
                let mut guard = st
                    .split_compare
                    .lock()
                    .map_err(|_| "split_compare lock poisoned".to_string())?;
                let prev = if target_left {
                    guard.left.replace(loaded)
                } else {
                    guard.right.replace(loaded)
                };
                guard.updated_at = now_epoch_ms();
                (prev.map(|p| p.frame_id), guard.clone())
            };
            if let Some(fid) = old_fid {
                let _ = st.release_frame_if_unreferenced(&fid);
            }
            Ok(next_session)
        })
        .await
        .map_err(|e| format!("载入对比图槽位异常: {e}"))??;

    let _ = app.emit("split-compare-updated", &updated);
    Ok(updated)
}

#[tauri::command]
pub fn swap_split_compare_slots(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SplitCompareSession, String> {
    let updated = {
        let mut guard = state
            .split_compare
            .lock()
            .map_err(|_| "split_compare lock poisoned".to_string())?;
        let session = &mut *guard;
        std::mem::swap(&mut session.left, &mut session.right);
        session.updated_at = now_epoch_ms();
        session.clone()
    };
    let _ = app.emit("split-compare-updated", &updated);
    Ok(updated)
}
