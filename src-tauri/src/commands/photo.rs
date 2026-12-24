use crate::commands::capture::{
    decode_binary_image_payload, extract_raw_ipc_bytes, normalize_local_image_path,
    parse_framed_binary_payload,
};
use crate::commands::pin::create_and_open_pin;
use crate::commands::upload::{
    ensure_cloud_upload_pro, ensure_upload_configured_fast, upload_rgba_with_active_config,
};
use crate::state::AppState;
use crate::windows;
use base64::{engine::general_purpose::STANDARD as BASE64_STD, Engine as _};
use pinshot_core::{
    encode_rgba_frames_to_pdf, format_export_file_name, sanitize_filename_segment,
    stitch_rgba_frames, CaptureHistoryItem, CaptureHistoryKind, ImageUploadResult,
    MultiStitchDirection, MultiStitchOptions, PdfExportOptions, PhotoBatchItemResult,
    PhotoBatchMode, PhotoBatchRequest, PhotoBatchResizeMode, PhotoBatchResult, PhotoEditorSession,
    PhotoExifMetadata, PhotoExportFormat, PhotoSiblingEntry, PinWindowMeta, ProFeatureKey,
};
use pinshot_platform::{
    copy_rgba_to_clipboard, decode_gif_frame_rgba, decode_photo_file_universal, encode_photo_bytes,
    encode_rgba_png_fast, extract_gif_frames_to_dir, inspect_photo_animation,
    is_overwritable_photo_path, is_supported_photo_path, is_svg_photo_path,
    list_folder_photo_entries, list_sibling_photo_entries, move_file_to_trash, now_epoch_ms,
    read_photo_exif_metadata, resize_rgba_bilinear_platform, resolve_unique_file_path,
    save_bytes_to_dir, set_desktop_wallpaper, system_time_to_epoch_ms, RgbaFrame,
    MAX_PHOTO_DECODE_DIMENSION,
};
use serde::Deserialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;

const MAX_SVG_FILE_BYTES: u64 = 4 * 1024 * 1024;
const MAX_BATCH_PHOTOS: usize = 200;

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct PhotoSaveBinaryMeta {
    pub pixel_format: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub format: PhotoExportFormat,
    pub quality: Option<u8>,
    pub target_path: Option<String>,
    pub overwrite_original: Option<bool>,
    pub source_path: Option<String>,
    pub title: Option<String>,
    pub save_to_history: Option<bool>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct PhotoActionBinaryMeta {
    pub pixel_format: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub title: Option<String>,
}

struct PhotoSessionBuildInput {
    frame: RgbaFrame,
    source_path: Option<String>,
    file_name: String,
    format_label: String,
    orig_w: u32,
    orig_h: u32,
    file_size_bytes: u64,
    exif_orientation: u8,
    can_overwrite_original: bool,
    svg_data_url: Option<String>,
    siblings: Vec<PhotoSiblingEntry>,
    current_sibling_index: i32,
    is_animated: bool,
    frame_count: u32,
    frame_delays_ms: Vec<u32>,
    exif: PhotoExifMetadata,
    created_at_ms: u64,
    modified_at_ms: u64,
    folder_path: Option<String>,
}

/// Strips active/dangerous SVG elements (`<script>`, `<foreignObject>`, `<iframe>`, `<object>`,
/// `<embed>`), inline event handlers (`on*=`), and active `javascript:`/`vbscript:`/`data:text/html`
/// URIs before rendering inside WebView `<img>` tags.
fn strip_svg_tag_block(raw: &str, tag: &str) -> String {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let mut out = String::with_capacity(raw.len());
    let lower = raw.to_ascii_lowercase();
    let mut cursor = 0usize;
    while let Some(rel_start) = lower[cursor..].find(&open) {
        let start = cursor + rel_start;
        out.push_str(&raw[cursor..start]);
        if let Some(rel_end) = lower[start..].find(&close) {
            cursor = start + rel_end + close.len();
        } else if let Some(rel_gt) = lower[start..].find('>') {
            cursor = start + rel_gt + 1;
        } else {
            cursor = raw.len();
            break;
        }
    }
    if cursor < raw.len() {
        out.push_str(&raw[cursor..]);
    }
    out
}

pub(crate) fn sanitize_svg_markup(raw: &str) -> String {
    let mut cleaned = raw.to_string();
    for tag in ["script", "foreignobject", "iframe", "object", "embed"] {
        cleaned = strip_svg_tag_block(&cleaned, tag);
    }
    // Neutralize inline event handlers (`onload=`, `onerror=`, `onclick=`, etc.) and active URIs.
    let bytes = cleaned.as_bytes();
    let mut out = String::with_capacity(cleaned.len());
    let mut i = 0usize;
    while i < bytes.len() {
        let ch = cleaned[i..].chars().next().unwrap_or(' ');
        if ch.is_ascii_whitespace() && i + 4 < bytes.len() {
            let tail = &cleaned[i + 1..];
            let tail_lower = tail.to_ascii_lowercase();
            if tail_lower.starts_with("on") {
                let mut k = 2usize;
                let tb = tail.as_bytes();
                while k < tb.len() && tb[k].is_ascii_alphabetic() {
                    k += 1;
                }
                while k < tb.len() && tb[k].is_ascii_whitespace() {
                    k += 1;
                }
                if k > 2 && k < tb.len() && tb[k] == b'=' {
                    out.push(ch);
                    out.push_str("data-blocked-");
                    i += 1;
                    continue;
                }
            }
        }
        out.push(ch);
        i += ch.len_utf8();
    }
    for scheme in ["javascript:", "vbscript:", "data:text/html"] {
        loop {
            let lower = out.to_ascii_lowercase();
            let Some(pos) = lower.find(scheme) else {
                break;
            };
            out.replace_range(pos..pos + scheme.len(), "blocked:");
        }
    }
    out
}

fn validate_session_photo_path(state: &AppState, raw_path: &str) -> Result<PathBuf, String> {
    let normalized = normalize_local_image_path(raw_path);
    if normalized.is_empty() {
        return Err("无效的图片路径".to_string());
    }
    let pb = PathBuf::from(&normalized);
    if !pb.is_file() {
        return Err("目标图片文件已不存在或已被移动".to_string());
    }
    if !state.is_path_in_photo_viewer_session(&pb) {
        return Err("出于安全考虑，仅允许操作当前看图会话目录内的图片文件".to_string());
    }
    Ok(pb)
}

fn store_and_activate_photo_session(
    app: &AppHandle,
    state: &AppState,
    mut input: PhotoSessionBuildInput,
) -> Result<PhotoEditorSession, String> {
    let w = input.frame.width;
    let h = input.frame.height;
    let (frame_id, entry) = state
        .frames
        .lock()
        .map_err(|_| "frame store lock poisoned".to_string())?
        .insert_and_get_entry(input.frame, "photo");

    tauri::async_runtime::spawn_blocking(move || {
        let _ = entry.encoded_png();
    });

    let active_pb = input.source_path.as_deref().map(PathBuf::from);
    let raw_media_token =
        state.register_photo_viewer_tokens(&mut input.siblings, active_pb.as_deref());

    let session = PhotoEditorSession {
        session_id: format!("photo_{}", uuid::Uuid::new_v4().simple()),
        frame_id,
        source_path: input.source_path,
        file_name: input.file_name,
        format_label: input.format_label,
        width: w,
        height: h,
        original_width: input.orig_w,
        original_height: input.orig_h,
        file_size_bytes: input.file_size_bytes,
        exif_orientation: input.exif_orientation,
        can_overwrite_original: input.can_overwrite_original,
        svg_data_url: input.svg_data_url,
        siblings: input.siblings,
        current_sibling_index: input.current_sibling_index,
        opened_at: now_epoch_ms(),
        is_animated: input.is_animated,
        frame_count: input.frame_count.max(1),
        frame_delays_ms: input.frame_delays_ms,
        raw_media_token,
        exif: input.exif,
        created_at_ms: input.created_at_ms,
        modified_at_ms: input.modified_at_ms,
        folder_path: input.folder_path,
    };

    let prev_fid = state
        .active_photo_editor
        .lock()
        .ok()
        .and_then(|mut active| active.replace(session.clone()).map(|prev| prev.frame_id));
    if let Some(old_fid) = prev_fid {
        let _ = state.release_frame_if_unreferenced(&old_fid);
    }

    windows::open_photo_editor_window(app)?;
    let _ = app.emit_to(windows::WINDOW_PHOTO_EDITOR, "photo-editor-updated", &session);
    Ok(session)
}

/// Core reusable helper: opens any local photo (PNG/JPEG/WebP/BMP/GIF/TIFF/ICO/HEIC/HEIF/AVIF/
/// RAW/PSD/SVG/TGA/PNM/QOI/DDS/HDR/JXR/JP2/EXR/ICNS) directly inside the Photo Viewer & Studio.
pub async fn open_photo_file_in_editor_internal(
    app: &AppHandle,
    file_path: String,
) -> Result<PhotoEditorSession, String> {
    let normalized = normalize_local_image_path(&file_path);
    if normalized.is_empty() {
        return Err("请先选择需要打开的照片文件".to_string());
    }
    let app_bg = app.clone();
    let normalized_for_io = normalized.clone();
    let prepared = tauri::async_runtime::spawn_blocking(move || {
        let path_for_io = PathBuf::from(&normalized_for_io);
        if !path_for_io.is_file() {
            return Err(format!(
                "照片文件不存在或无法访问：{}",
                path_for_io.display()
            ));
        }
        let meta = fs::metadata(&path_for_io).ok();
        let file_size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
        let created_at_ms = meta
            .as_ref()
            .map(|m| system_time_to_epoch_ms(m.created()))
            .unwrap_or(0);
        let modified_at_ms = meta
            .as_ref()
            .map(|m| system_time_to_epoch_ms(m.modified()))
            .unwrap_or(0);
        let file_name = path_for_io
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("photo")
            .to_string();
        let folder_path = path_for_io
            .parent()
            .map(|p| p.to_string_lossy().into_owned());
        let (siblings, sibling_idx) = list_sibling_photo_entries(&path_for_io);

        if is_svg_photo_path(&path_for_io) {
            if file_size > MAX_SVG_FILE_BYTES {
                return Err("SVG 文件体积超过 4 MB 限制，无法在内置看图器打开".to_string());
            }
            let raw_svg = fs::read_to_string(&path_for_io)
                .map_err(|e| format!("读取 SVG 文件失败: {e}"))?;
            let clean_svg = sanitize_svg_markup(&raw_svg);
            let data_url = format!(
                "data:image/svg+xml;base64,{}",
                BASE64_STD.encode(clean_svg.as_bytes())
            );
            let placeholder = RgbaFrame::new(1, 1, vec![0, 0, 0, 0]).map_err(|e| e.to_string())?;
            return Ok(PhotoSessionBuildInput {
                frame: placeholder,
                source_path: Some(normalized_for_io),
                file_name,
                format_label: "SVG".to_string(),
                orig_w: 1024,
                orig_h: 1024,
                file_size_bytes: file_size,
                exif_orientation: 1,
                can_overwrite_original: false,
                svg_data_url: Some(data_url),
                siblings,
                current_sibling_index: sibling_idx,
                is_animated: false,
                frame_count: 1,
                frame_delays_ms: Vec::new(),
                exif: PhotoExifMetadata::default(),
                created_at_ms,
                modified_at_ms,
                folder_path,
            });
        }

        // Reuse background-prefetched decoded frame when stepping through siblings for near-instant switch.
        let prefetched = app_bg
            .state::<AppState>()
            .photo_prefetch_cache
            .lock()
            .ok()
            .and_then(|mut slot| {
                if slot
                    .as_ref()
                    .is_some_and(|(cached_path, _)| cached_path == &normalized_for_io)
                {
                    slot.take().map(|(_, frame)| frame)
                } else {
                    None
                }
            });

        let decoded = match prefetched {
            Some(hit) => hit,
            None => decode_photo_file_universal(&path_for_io, MAX_PHOTO_DECODE_DIMENSION)
                .map_err(|e| format!("无法解码该照片文件：{e}"))?,
        };

        // Read bounded header/file bytes for EXIF metadata & animation frame inspection.
        let mut exif = PhotoExifMetadata::default();
        let mut anim = pinshot_platform::PhotoAnimationInfo::default();
        if file_size > 0 && file_size <= 64 * 1024 * 1024 {
            if let Ok(raw_bytes) = fs::read(&path_for_io) {
                exif = read_photo_exif_metadata(&raw_bytes);
                if matches!(
                    decoded.format_label.as_str(),
                    "GIF" | "WEBP" | "WebP" | "PNG" | "APNG"
                ) {
                    anim = inspect_photo_animation(&raw_bytes, &decoded.format_label);
                }
            }
        }

        let overwritable = is_overwritable_photo_path(&path_for_io) && !anim.is_animated;
        Ok(PhotoSessionBuildInput {
            frame: decoded.frame,
            source_path: Some(normalized_for_io),
            file_name,
            format_label: decoded.format_label,
            orig_w: decoded.original_width,
            orig_h: decoded.original_height,
            file_size_bytes: file_size,
            exif_orientation: decoded.exif_orientation,
            can_overwrite_original: overwritable,
            svg_data_url: None,
            siblings,
            current_sibling_index: sibling_idx,
            is_animated: anim.is_animated,
            frame_count: anim.frame_count.max(1),
            frame_delays_ms: anim.frame_delays_ms,
            exif,
            created_at_ms,
            modified_at_ms,
            folder_path,
        })
    })
    .await
    .map_err(|e| format!("解码照片线程异常: {e}"))??;

    let state = app.state::<AppState>();
    store_and_activate_photo_session(app, &state, prepared)
}

#[tauri::command]
pub async fn open_photo_in_editor(
    app: AppHandle,
    file_path: String,
) -> Result<PhotoEditorSession, String> {
    open_photo_file_in_editor_internal(&app, file_path).await
}

/// Opens a local folder directly in the Photo Viewer, loading its first supported photo
/// and exposing all sibling photos for filmstrip & gallery grid browsing.
#[tauri::command]
pub async fn open_photo_folder_in_viewer(
    app: AppHandle,
    folder_path: String,
) -> Result<PhotoEditorSession, String> {
    let trimmed = normalize_local_image_path(&folder_path);
    if trimmed.is_empty() {
        return Err("请先选择包含图片的文件夹".to_string());
    }
    let dir = PathBuf::from(&trimmed);
    let first_photo = tauri::async_runtime::spawn_blocking(move || {
        if !dir.is_dir() {
            return Err("所选路径不是有效文件夹".to_string());
        }
        let entries = list_folder_photo_entries(&dir);
        entries
            .into_iter()
            .next()
            .map(|e| e.path)
            .ok_or_else(|| "该文件夹中未找到受支持的图片文件".to_string())
    })
    .await
    .map_err(|e| format!("扫描文件夹图片线程异常: {e}"))??;

    open_photo_file_in_editor_internal(&app, first_photo).await
}

/// Opens or focuses the Photo Viewer window cleanly without requiring an initial image path.
#[tauri::command]
pub fn open_photo_viewer_empty(app: AppHandle) -> Result<(), String> {
    windows::open_photo_editor_window(&app)
}

#[tauri::command]
pub async fn open_frame_in_photo_editor(
    app: AppHandle,
    state: State<'_, AppState>,
    frame_id: String,
    title: Option<String>,
) -> Result<PhotoEditorSession, String> {
    let fid = frame_id.trim().to_string();
    let app_bg = app.clone();
    let frame = tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        st.load_frame_or_history(&fid)
            .map(|arc| (*arc).clone())
            .ok_or_else(|| "未找到对应的图像帧，可能已被清理".to_string())
    })
    .await
    .map_err(|e| format!("读取图像帧线程异常: {e}"))??;

    let w = frame.width;
    let h = frame.height;
    let fname = title
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "未命名图片.png".to_string());
    store_and_activate_photo_session(
        &app,
        &state,
        PhotoSessionBuildInput {
            frame,
            source_path: None,
            file_name: fname,
            format_label: "PNG".to_string(),
            orig_w: w,
            orig_h: h,
            file_size_bytes: 0,
            exif_orientation: 1,
            can_overwrite_original: false,
            svg_data_url: None,
            siblings: Vec::new(),
            current_sibling_index: -1,
            is_animated: false,
            frame_count: 1,
            frame_delays_ms: Vec::new(),
            exif: PhotoExifMetadata::default(),
            created_at_ms: 0,
            modified_at_ms: 0,
            folder_path: None,
        },
    )
}

#[tauri::command]
pub async fn open_history_item_in_photo_editor(
    app: AppHandle,
    state: State<'_, AppState>,
    history_id: String,
) -> Result<PhotoEditorSession, String> {
    let hid = history_id.trim().to_string();
    let item = state
        .history
        .lock()
        .map_err(|_| "history lock poisoned".to_string())?
        .iter()
        .find(|i| i.id == hid)
        .cloned()
        .ok_or_else(|| "未找到对应的历史记录".to_string())?;
    if let Some(resolved) = (!item.file_path.trim().is_empty())
        .then(|| state.resolve_existing_media_path(&item.file_path, item.kind))
        .flatten()
        .filter(|p| p.is_file())
    {
        return open_photo_file_in_editor_internal(&app, resolved.to_string_lossy().into_owned())
            .await;
    }
    open_frame_in_photo_editor(app, state, item.frame_id, Some(item.title)).await
}

#[tauri::command]
pub fn get_active_photo_editor_session(
    state: State<'_, AppState>,
) -> Result<Option<PhotoEditorSession>, String> {
    state
        .active_photo_editor
        .lock()
        .map(|g| g.clone())
        .map_err(|_| "active_photo_editor lock poisoned".to_string())
}

#[tauri::command]
pub fn close_photo_editor(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let prev = state
        .active_photo_editor
        .lock()
        .ok()
        .and_then(|mut g| g.take().map(|s| s.frame_id));
    if let Some(fid) = prev {
        let _ = state.release_frame_if_unreferenced(&fid);
    }
    state.clear_photo_viewer_caches();
    windows::close_window_if_open(&app, windows::WINDOW_PHOTO_EDITOR);
    Ok(())
}

/// Sets the active viewer photo as the OS desktop wallpaper (converting exotic formats like
/// WebP/HEIC/RAW/SVG to a clean PNG copy first when needed so Windows/macOS wallpaper APIs always succeed).
#[tauri::command]
pub async fn photo_set_wallpaper(app: AppHandle, file_path: String) -> Result<String, String> {
    let app_bg = app.clone();
    let target_label = tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let pb = validate_session_photo_path(&st, &file_path)?;
        let ext = pb
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();

        let wallpaper_path = if matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "bmp") {
            pb.clone()
        } else {
            let decoded = decode_photo_file_universal(&pb, MAX_PHOTO_DECODE_DIMENSION)
                .map_err(|e| format!("转换壁纸图片失败: {e}"))?;
            let png = encode_photo_bytes(&decoded.frame, PhotoExportFormat::Png, 95)
                .map_err(|e| format!("编码壁纸 PNG 失败: {e}"))?;
            let cache_dir = st.app_data_dir.join("cache");
            let _ = fs::create_dir_all(&cache_dir);
            let wp = cache_dir.join("pinshot_desktop_wallpaper.png");
            fs::write(&wp, &png).map_err(|e| format!("写入壁纸缓存文件失败: {e}"))?;
            wp
        };

        set_desktop_wallpaper(&wallpaper_path).map_err(|e| e.to_string())?;
        Ok::<String, String>(
            pb.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("wallpaper")
                .to_string(),
        )
    })
    .await
    .map_err(|e| format!("设置壁纸线程异常: {e}"))??;

    let st = app.state::<AppState>();
    windows::show_action_result_toast(
        &app,
        &st,
        "已设为桌面壁纸",
        &format!("当前桌面背景已更新为 {target_label}"),
        "success",
    );
    Ok(target_label)
}

/// Safely renames a photo inside the active viewer folder (preserving extension if omitted and
/// forbidding path separators or overwriting another existing file).
#[tauri::command]
pub async fn photo_rename_file(
    app: AppHandle,
    file_path: String,
    new_name: String,
) -> Result<PhotoEditorSession, String> {
    let app_bg = app.clone();
    let new_path = tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let old_pb = validate_session_photo_path(&st, &file_path)?;
        let trimmed = new_name.trim();
        if trimmed.is_empty()
            || trimmed.contains('/')
            || trimmed.contains('\\')
            || trimmed.contains("..")
            || trimmed.contains('\0')
        {
            return Err("新文件名不能为空，且不能包含路径分隔符".to_string());
        }
        let forbidden = ['<', '>', ':', '"', '|', '?', '*'];
        if trimmed.chars().any(|c| forbidden.contains(&c)) {
            return Err("文件名不能包含非法字符 (< > : \" | ? *)".to_string());
        }
        let parent = old_pb
            .parent()
            .ok_or_else(|| "无法解析原图所在文件夹".to_string())?;
        let old_ext = old_pb
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default();
        let candidate_name = if Path::new(trimmed).extension().is_none() && !old_ext.is_empty() {
            format!("{trimmed}.{old_ext}")
        } else {
            trimmed.to_string()
        };
        let target_pb = parent.join(&candidate_name);
        if target_pb == old_pb {
            return Ok::<PathBuf, String>(old_pb);
        }
        if target_pb.exists() {
            return Err(format!("同目录已存在同名文件：{candidate_name}"));
        }
        if !is_supported_photo_path(&target_pb) {
            return Err("新扩展名不属于受支持的图片格式，请保留原图片后缀".to_string());
        }
        fs::rename(&old_pb, &target_pb).map_err(|e| format!("重命名文件失败: {e}"))?;
        Ok::<PathBuf, String>(target_pb)
    })
    .await
    .map_err(|e| format!("重命名文件线程异常: {e}"))??;

    open_photo_file_in_editor_internal(&app, new_path.to_string_lossy().into_owned()).await
}

/// Safely moves the current photo to OS Recycle Bin / Trash and seamlessly switches to the next
/// (or previous) remaining photo in the folder.
#[tauri::command]
pub async fn photo_trash_file(
    app: AppHandle,
    file_path: String,
) -> Result<Option<PhotoEditorSession>, String> {
    let app_bg = app.clone();
    let next_photo_path = tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let target_pb = validate_session_photo_path(&st, &file_path)?;
        let (siblings_before, cur_idx) = list_sibling_photo_entries(&target_pb);
        let fallback_next = if cur_idx >= 0 {
            let idx = cur_idx as usize;
            if idx + 1 < siblings_before.len() {
                Some(siblings_before[idx + 1].path.clone())
            } else if idx > 0 {
                Some(siblings_before[idx - 1].path.clone())
            } else {
                None
            }
        } else {
            None
        };

        move_file_to_trash(&target_pb).map_err(|e| e.to_string())?;
        Ok::<Option<String>, String>(fallback_next)
    })
    .await
    .map_err(|e| format!("移入回收站线程异常: {e}"))??;

    if let Some(next_p) = next_photo_path {
        let sess = open_photo_file_in_editor_internal(&app, next_p).await?;
        Ok(Some(sess))
    } else {
        let st = app.state::<AppState>();
        let prev_fid = st
            .active_photo_editor
            .lock()
            .ok()
            .and_then(|mut g| g.take().map(|s| s.frame_id));
        if let Some(fid) = prev_fid {
            let _ = st.release_frame_if_unreferenced(&fid);
        }
        st.clear_photo_viewer_caches();
        let _ = app.emit_to(
            windows::WINDOW_PHOTO_EDITOR,
            "photo-editor-updated",
            Option::<PhotoEditorSession>::None,
        );
        Ok(None)
    }
}

/// Opens the OS file manager highlighting the active viewer photo.
#[tauri::command]
pub async fn photo_reveal_in_folder(app: AppHandle, file_path: String) -> Result<(), String> {
    let app_bg = app.clone();
    let pb = tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        validate_session_photo_path(&st, &file_path)
    })
    .await
    .map_err(|e| format!("定位文件线程异常: {e}"))??;

    app.opener()
        .reveal_item_in_dir(&pb)
        .map_err(|e| format!("打开所在文件夹失败: {e}"))
}

/// Decodes a specific 0-based frame of an animated GIF into `AppState.frames` for single-frame stepping.
#[tauri::command]
pub async fn photo_extract_animation_frame(
    app: AppHandle,
    file_path: String,
    frame_index: u32,
) -> Result<String, String> {
    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let pb = validate_session_photo_path(&st, &file_path)?;
        let bytes = fs::read(&pb).map_err(|e| format!("读取动图文件失败: {e}"))?;
        let frame = decode_gif_frame_rgba(&bytes, frame_index).map_err(|e| e.to_string())?;
        let (fid, entry) = st
            .frames
            .lock()
            .map_err(|_| "frame store lock poisoned".to_string())?
            .insert_and_get_entry(frame, "gif_step");
        let _ = entry.encoded_png();
        Ok::<String, String>(fid)
    })
    .await
    .map_err(|e| format!("解析动图单帧线程异常: {e}"))?
}

/// Extracts all frames of an animated GIF as numbered PNG files into `target_dir`.
#[tauri::command]
pub async fn photo_export_animation_frames(
    app: AppHandle,
    file_path: String,
    target_dir: String,
) -> Result<u32, String> {
    let app_bg = app.clone();
    let count = tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let pb = validate_session_photo_path(&st, &file_path)?;
        let safe_dir = crate::state::validate_export_target_dir(&target_dir, &st.app_data_dir)?;
        let bytes = fs::read(&pb).map_err(|e| format!("读取动图文件失败: {e}"))?;
        let stem = pb
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("animation");
        extract_gif_frames_to_dir(&bytes, &safe_dir, stem).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("动图拆帧线程异常: {e}"))??;

    let st = app.state::<AppState>();
    windows::show_action_result_toast(
        &app,
        &st,
        "动图拆帧导出完成",
        &format!("已成功导出 {count} 帧高清 PNG 图片"),
        "success",
    );
    Ok(count)
}

/// Background-prefetches the next/previous sibling photo into a 1-slot decoded cache for instant switching.
#[tauri::command]
pub async fn photo_prefetch_sibling(app: AppHandle, file_path: String) -> Result<(), String> {
    let normalized = normalize_local_image_path(&file_path);
    if normalized.is_empty() {
        return Ok(());
    }
    let app_bg = app.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let Ok(pb) = validate_session_photo_path(&st, &normalized) else {
            return;
        };
        if is_svg_photo_path(&pb) {
            return;
        }
        let already = st
            .photo_prefetch_cache
            .lock()
            .ok()
            .is_some_and(|g| g.as_ref().is_some_and(|(p, _)| p == &normalized));
        if already {
            return;
        }
        if let Ok(decoded) = decode_photo_file_universal(&pb, MAX_PHOTO_DECODE_DIMENSION) {
            if let Ok(mut slot) = st.photo_prefetch_cache.lock() {
                *slot = Some((normalized, decoded));
            }
        }
    })
    .await;
    Ok(())
}

fn apply_batch_resize(frame: RgbaFrame, req: &PhotoBatchRequest) -> RgbaFrame {
    let sw = frame.width.max(1);
    let sh = frame.height.max(1);
    let (tw, th) = match req.resize_mode {
        PhotoBatchResizeMode::Original => return frame,
        PhotoBatchResizeMode::Percent => {
            let pct = req.resize_percent.clamp(5, 400);
            if pct == 100 {
                return frame;
            }
            let scale = f64::from(pct) / 100.0;
            (
                ((f64::from(sw) * scale).round() as u32).clamp(1, 8192),
                ((f64::from(sh) * scale).round() as u32).clamp(1, 8192),
            )
        }
        PhotoBatchResizeMode::FitLongEdge => {
            let limit = req.resize_width.max(req.resize_height).clamp(64, 8192);
            let longest = sw.max(sh);
            if longest <= limit {
                return frame;
            }
            let scale = f64::from(limit) / f64::from(longest);
            (
                ((f64::from(sw) * scale).round() as u32).clamp(1, 8192),
                ((f64::from(sh) * scale).round() as u32).clamp(1, 8192),
            )
        }
        PhotoBatchResizeMode::Exact => {
            let rw = req.resize_width;
            let rh = req.resize_height;
            if rw == 0 && rh == 0 {
                return frame;
            }
            if rw > 0 && rh > 0 {
                (rw.clamp(1, 8192), rh.clamp(1, 8192))
            } else if rw > 0 {
                let tw = rw.clamp(1, 8192);
                let th = ((f64::from(sh) * f64::from(tw) / f64::from(sw)).round() as u32)
                    .clamp(1, 8192);
                (tw, th)
            } else {
                let th = rh.clamp(1, 8192);
                let tw = ((f64::from(sw) * f64::from(th) / f64::from(sh)).round() as u32)
                    .clamp(1, 8192);
                (tw, th)
            }
        }
    };
    if tw == sw && th == sh {
        return frame;
    }
    resize_rgba_bilinear_platform(&frame, tw, th)
}

/// High-speed native Rust batch photo processor: supports batch format conversion, resize,
/// compression, rename, EXIF strip, multi-image vertical/horizontal stitch, and multi-page PDF merge.
#[tauri::command]
pub async fn photo_batch_process(
    app: AppHandle,
    request: PhotoBatchRequest,
) -> Result<PhotoBatchResult, String> {
    if request.source_paths.is_empty() {
        return Err("请至少选择 1 张图片进行批量处理".to_string());
    }
    let app_bg = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let safe_dir =
            crate::state::validate_export_target_dir(&request.target_dir, &st.app_data_dir)?;
        let quality = request.quality.clamp(50, 100);
        let paths: Vec<PathBuf> = request
            .source_paths
            .iter()
            .take(MAX_BATCH_PHOTOS)
            .map(|p| PathBuf::from(normalize_local_image_path(p)))
            .filter(|p| p.is_file() && is_supported_photo_path(p) && !is_svg_photo_path(p))
            .collect();
        if paths.is_empty() {
            return Err("没有可批量处理的有效位图文件（SVG 矢量图请单张打开后导出）".to_string());
        }

        let total = paths.len() as u32;
        match request.mode {
            PhotoBatchMode::ConvertResize => {
                let mut items = Vec::with_capacity(paths.len());
                let mut succeeded = 0u32;
                let mut failed = 0u32;
                let mut total_bytes = 0u64;
                let pad = request.rename_pad_digits.clamp(1, 6) as usize;
                let raw_prefix = sanitize_filename_segment(request.rename_prefix.trim());
                let prefix = if raw_prefix.is_empty() {
                    "Photo".to_string()
                } else {
                    raw_prefix
                };

                for (idx, src) in paths.iter().enumerate() {
                    let src_str = src.to_string_lossy().into_owned();
                    let decoded = match decode_photo_file_universal(src, MAX_PHOTO_DECODE_DIMENSION)
                    {
                        Ok(d) => d,
                        Err(e) => {
                            failed = failed.saturating_add(1);
                            items.push(PhotoBatchItemResult {
                                source_path: src_str,
                                output_path: String::new(),
                                success: false,
                                error: e.to_string(),
                                output_bytes: 0,
                            });
                            continue;
                        }
                    };
                    let resized = apply_batch_resize(decoded.frame, &request);
                    let encoded = match encode_photo_bytes(&resized, request.format, quality) {
                        Ok(b) => b,
                        Err(e) => {
                            failed = failed.saturating_add(1);
                            items.push(PhotoBatchItemResult {
                                source_path: src_str,
                                output_path: String::new(),
                                success: false,
                                error: e.to_string(),
                                output_bytes: 0,
                            });
                            continue;
                        }
                    };
                    let base_name = if request.rename_enabled {
                        let seq = request.rename_start_index.saturating_add(idx as u32);
                        format!("{prefix}_{seq:0width$}", width = pad)
                    } else {
                        src.file_stem()
                            .and_then(|s| s.to_str())
                            .map(sanitize_filename_segment)
                            .filter(|s| !s.is_empty())
                            .unwrap_or_else(|| format!("photo_{}", idx + 1))
                    };
                    let desired_name = format!("{base_name}.{}", request.format.extension());
                    let out_path = resolve_unique_file_path(&safe_dir, &desired_name);
                    match fs::write(&out_path, &encoded) {
                        Ok(()) => {
                            let len = encoded.len() as u64;
                            succeeded = succeeded.saturating_add(1);
                            total_bytes = total_bytes.saturating_add(len);
                            items.push(PhotoBatchItemResult {
                                source_path: src_str,
                                output_path: out_path.to_string_lossy().into_owned(),
                                success: true,
                                error: String::new(),
                                output_bytes: len,
                            });
                        }
                        Err(e) => {
                            failed = failed.saturating_add(1);
                            items.push(PhotoBatchItemResult {
                                source_path: src_str,
                                output_path: String::new(),
                                success: false,
                                error: format!("写入输出文件失败: {e}"),
                                output_bytes: 0,
                            });
                        }
                    }
                }

                Ok::<PhotoBatchResult, String>(PhotoBatchResult {
                    target_dir: safe_dir.to_string_lossy().into_owned(),
                    total,
                    succeeded,
                    failed,
                    total_output_bytes: total_bytes,
                    combined_output_path: None,
                    items,
                })
            }
            PhotoBatchMode::StitchVertical | PhotoBatchMode::StitchHorizontal => {
                let mut decoded_frames: Vec<RgbaFrame> = Vec::new();
                let mut items = Vec::new();
                let mut failed = 0u32;
                for src in paths.iter().take(40) {
                    let src_str = src.to_string_lossy().into_owned();
                    match decode_photo_file_universal(src, 3200) {
                        Ok(d) => {
                            let resized = apply_batch_resize(d.frame, &request);
                            decoded_frames.push(resized);
                            items.push(PhotoBatchItemResult {
                                source_path: src_str,
                                output_path: String::new(),
                                success: true,
                                error: String::new(),
                                output_bytes: 0,
                            });
                        }
                        Err(e) => {
                            failed = failed.saturating_add(1);
                            items.push(PhotoBatchItemResult {
                                source_path: src_str,
                                output_path: String::new(),
                                success: false,
                                error: e.to_string(),
                                output_bytes: 0,
                            });
                        }
                    }
                }
                if decoded_frames.is_empty() {
                    return Err("所选图片均无法解码，拼图失败".to_string());
                }
                let refs: Vec<(&[u8], u32, u32)> = decoded_frames
                    .iter()
                    .map(|f| (f.rgba.as_slice(), f.width, f.height))
                    .collect();
                let opts = MultiStitchOptions {
                    direction: if request.mode == PhotoBatchMode::StitchHorizontal {
                        MultiStitchDirection::Horizontal
                    } else {
                        MultiStitchDirection::Vertical
                    },
                    gap_px: request.stitch_gap_px.min(120),
                    padding_px: 16,
                    corner_radius_px: 8,
                    background_color: "#F8FAFC".to_string(),
                };
                let (rgba, w, h) = stitch_rgba_frames(&refs, &opts)?;
                let combined_frame = RgbaFrame::new(w, h, rgba).map_err(|e| e.to_string())?;
                let out_fmt = if request.format == PhotoExportFormat::Ico {
                    PhotoExportFormat::Png
                } else {
                    request.format
                };
                let encoded = encode_photo_bytes(&combined_frame, out_fmt, quality)
                    .map_err(|e| format!("编码拼图结果失败: {e}"))?;
                let raw_prefix = sanitize_filename_segment(request.rename_prefix.trim());
                let stem = if request.rename_enabled && !raw_prefix.is_empty() {
                    raw_prefix
                } else {
                    format!("PinShot_Stitch_{}", now_epoch_ms() / 1000)
                };
                let out_path =
                    resolve_unique_file_path(&safe_dir, &format!("{stem}.{}", out_fmt.extension()));
                fs::write(&out_path, &encoded).map_err(|e| format!("写入拼图文件失败: {e}"))?;
                let out_str = out_path.to_string_lossy().into_owned();
                let succeeded = decoded_frames.len() as u32;

                Ok(PhotoBatchResult {
                    target_dir: safe_dir.to_string_lossy().into_owned(),
                    total,
                    succeeded,
                    failed,
                    total_output_bytes: encoded.len() as u64,
                    combined_output_path: Some(out_str),
                    items,
                })
            }
            PhotoBatchMode::MergePdf => {
                let mut pages: Vec<(u32, u32, Vec<u8>)> = Vec::new();
                let mut items = Vec::new();
                let mut failed = 0u32;
                for src in paths.iter().take(pinshot_core::MAX_PDF_PAGES) {
                    let src_str = src.to_string_lossy().into_owned();
                    match decode_photo_file_universal(src, 3200) {
                        Ok(d) => {
                            let resized = apply_batch_resize(d.frame, &request);
                            pages.push((resized.width, resized.height, resized.rgba));
                            items.push(PhotoBatchItemResult {
                                source_path: src_str,
                                output_path: String::new(),
                                success: true,
                                error: String::new(),
                                output_bytes: 0,
                            });
                        }
                        Err(e) => {
                            failed = failed.saturating_add(1);
                            items.push(PhotoBatchItemResult {
                                source_path: src_str,
                                output_path: String::new(),
                                success: false,
                                error: e.to_string(),
                                output_bytes: 0,
                            });
                        }
                    }
                }
                if pages.is_empty() {
                    return Err("所选图片均无法解码，合成 PDF 失败".to_string());
                }
                let pdf_bytes = encode_rgba_frames_to_pdf(
                    &pages,
                    &PdfExportOptions {
                        page_size_mode: request.pdf_page_size,
                        margin_pt: 12.0,
                        jpeg_quality: quality.clamp(60, 98),
                    },
                )?;
                let raw_prefix = sanitize_filename_segment(request.rename_prefix.trim());
                let stem = if request.rename_enabled && !raw_prefix.is_empty() {
                    raw_prefix
                } else {
                    format!("PinShot_Album_{}", now_epoch_ms() / 1000)
                };
                let out_path = resolve_unique_file_path(&safe_dir, &format!("{stem}.pdf"));
                fs::write(&out_path, &pdf_bytes).map_err(|e| format!("写入 PDF 文件失败: {e}"))?;
                let out_str = out_path.to_string_lossy().into_owned();
                let succeeded = pages.len() as u32;

                Ok(PhotoBatchResult {
                    target_dir: safe_dir.to_string_lossy().into_owned(),
                    total,
                    succeeded,
                    failed,
                    total_output_bytes: pdf_bytes.len() as u64,
                    combined_output_path: Some(out_str),
                    items,
                })
            }
        }
    })
    .await
    .map_err(|e| format!("批量图片处理线程异常: {e}"))??;

    let st = app.state::<AppState>();
    windows::show_action_result_toast(
        &app,
        &st,
        "批量图片处理完成",
        &format!(
            "成功 {} 张，失败 {} 张 · 输出至 {}",
            result.succeeded, result.failed, result.target_dir
        ),
        "success",
    );
    Ok(result)
}

#[tauri::command]
pub async fn save_edited_photo_binary(
    app: AppHandle,
    request: tauri::ipc::Request<'_>,
) -> Result<String, String> {
    let raw_bytes = extract_raw_ipc_bytes(request)?;
    let app_bg = app.clone();
    let (saved_path, width, height, file_size) = tauri::async_runtime::spawn_blocking(move || {
        let (meta_bytes, payload_bytes) = parse_framed_binary_payload(&raw_bytes)?;
        let meta: PhotoSaveBinaryMeta = if meta_bytes.is_empty() {
            PhotoSaveBinaryMeta::default()
        } else {
            serde_json::from_slice(meta_bytes)
                .map_err(|e| format!("解析照片导出参数失败: {e}"))?
        };
        let frame = decode_binary_image_payload(
            payload_bytes,
            meta.pixel_format.as_deref(),
            meta.width,
            meta.height,
        )?;
        let quality = meta.quality.unwrap_or(92).clamp(50, 100);
        let overwrite = meta.overwrite_original.unwrap_or(false);

        let (format, dest_path) = if overwrite {
            let src_raw = meta
                .source_path
                .as_deref()
                .map(normalize_local_image_path)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "当前图片无原始文件路径，请使用「另存为」".to_string())?;
            let src_path = PathBuf::from(&src_raw);
            let inferred = src_path
                .extension()
                .and_then(|e| e.to_str())
                .and_then(PhotoExportFormat::from_extension)
                .filter(|&f| f != PhotoExportFormat::Pdf)
                .ok_or_else(|| {
                    "原图格式为只读格式（如 HEIC / RAW / SVG），请使用「另存为」导出新文件"
                        .to_string()
                })?;
            (inferred, Some(src_path))
        } else if let Some(explicit) = meta
            .target_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            (meta.format, Some(PathBuf::from(explicit)))
        } else {
            (meta.format, None)
        };

        let encoded = encode_photo_bytes(&frame, format, quality)
            .map_err(|e| format!("编码导出照片失败: {e}"))?;
        let st = app_bg.state::<AppState>();
        let settings = st.settings.lock().map(|s| s.clone()).unwrap_or_default();

        let final_path = if let Some(target) = dest_path {
            let target = crate::state::validate_export_target_path(
                &target.to_string_lossy(),
                &[
                    "png", "jpg", "jpeg", "webp", "bmp", "gif", "tif", "tiff", "ico", "pdf", "avif",
                ],
                &st.app_data_dir,
            )?;
            if let Some(parent) = target.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let tmp_name = format!(
                ".pinshot_tmp_{}.{}",
                uuid::Uuid::new_v4().simple(),
                format.extension()
            );
            let tmp_path = target
                .parent()
                .map(|p| p.join(&tmp_name))
                .unwrap_or_else(|| PathBuf::from(&tmp_name));
            fs::write(&tmp_path, &encoded).map_err(|e| format!("写入照片文件失败: {e}"))?;
            if fs::rename(&tmp_path, &target).is_err() {
                fs::write(&target, &encoded).map_err(|e| format!("保存照片文件失败: {e}"))?;
                let _ = fs::remove_file(&tmp_path);
            }
            target
        } else {
            let base = format_export_file_name(&settings.filename_template, "Photo", None, None);
            let fname = format!("{base}.{}", format.extension());
            save_bytes_to_dir(&st.effective_images_dir(), &encoded, &fname)
                .map_err(|e| format!("保存照片到默认目录失败: {e}"))?
        };

        let path_str = final_path.to_string_lossy().into_owned();
        if meta.save_to_history.unwrap_or(true)
            && settings.auto_save_to_history
            && format != PhotoExportFormat::Pdf
        {
            let hist_id = format!("photo_{}", uuid::Uuid::new_v4().simple());
            let hist_file_path = if st.is_path_inside_managed_storage(&final_path) {
                Some(path_str.clone())
            } else {
                let managed_copy = st
                    .effective_images_captures_dir()
                    .join(format!("{hist_id}.{}", format.extension()));
                fs::write(&managed_copy, &encoded)
                    .ok()
                    .map(|_| managed_copy.to_string_lossy().into_owned())
            };
            if let Some(hist_path_str) = hist_file_path {
                let title = meta
                    .title
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(|t| format!("照片精修 · {t}"))
                    .unwrap_or_else(|| "照片精修导出".to_string());
                st.record_history_item(CaptureHistoryItem {
                    id: hist_id.clone(),
                    frame_id: hist_id,
                    file_path: hist_path_str,
                    title,
                    kind: CaptureHistoryKind::Screenshot,
                    width: frame.width,
                    height: frame.height,
                    created_at: now_epoch_ms(),
                    file_size_bytes: encoded.len() as u64,
                    ocr_preview: String::new(),
                    ocr_full_text: String::new(),
                    ocr_indexed: false,
                    thumbnail_path: None,
                    starred: false,
                });
            }
        }

        Ok::<_, String>((path_str, frame.width, frame.height, encoded.len() as u64))
    })
    .await
    .map_err(|e| format!("保存编辑后照片线程异常: {e}"))??;

    let _ = app.emit("history-updated", true);
    let st = app.state::<AppState>();
    windows::show_action_result_toast(
        &app,
        &st,
        "照片已保存",
        &format!(
            "{width}×{height} ({:.1} KB) · {saved_path}",
            (file_size as f64) / 1024.0
        ),
        "success",
    );
    Ok(saved_path)
}

#[tauri::command]
pub async fn copy_edited_photo_binary(
    app: AppHandle,
    request: tauri::ipc::Request<'_>,
) -> Result<String, String> {
    let raw_bytes = extract_raw_ipc_bytes(request)?;
    let (w, h) = tauri::async_runtime::spawn_blocking(move || {
        let (meta_bytes, payload_bytes) = parse_framed_binary_payload(&raw_bytes)?;
        let meta: PhotoActionBinaryMeta = if meta_bytes.is_empty() {
            PhotoActionBinaryMeta::default()
        } else {
            serde_json::from_slice(meta_bytes)
                .map_err(|e| format!("解析照片复制参数失败: {e}"))?
        };
        let frame = decode_binary_image_payload(
            payload_bytes,
            meta.pixel_format.as_deref(),
            meta.width,
            meta.height,
        )?;
        copy_rgba_to_clipboard(&frame).map_err(|e| format!("复制照片到剪贴板失败: {e}"))?;
        Ok::<_, String>((frame.width, frame.height))
    })
    .await
    .map_err(|e| format!("复制照片线程异常: {e}"))??;

    let st = app.state::<AppState>();
    windows::show_action_result_toast(
        &app,
        &st,
        "已复制到剪贴板",
        &format!("照片画布 ({w}×{h}) 可直接粘贴到聊天或文档"),
        "success",
    );
    Ok(format!("{w}x{h}"))
}

#[tauri::command]
pub async fn pin_edited_photo_binary(
    app: AppHandle,
    state: State<'_, AppState>,
    request: tauri::ipc::Request<'_>,
) -> Result<PinWindowMeta, String> {
    let raw_bytes = extract_raw_ipc_bytes(request)?;
    let app_chk = app.clone();
    let pin_allowed = tauri::async_runtime::spawn_blocking(move || {
        let st = app_chk.state::<AppState>();
        st.is_pro_feature_unlocked(ProFeatureKey::UnlimitedPin)
    })
    .await
    .map_err(|e| format!("校验贴图额度线程异常: {e}"))?;
    if !pin_allowed {
        if let Ok(mut trig) = state.active_paywall_trigger.lock() {
            *trig = Some(ProFeatureKey::UnlimitedPin);
        }
        let _ = windows::open_paywall_window(&app);
        return Err("免费版同时最多置顶 5 张贴图，升级 Pro 即可不限张数".to_string());
    }

    let frame = tauri::async_runtime::spawn_blocking(move || {
        let (meta_bytes, payload_bytes) = parse_framed_binary_payload(&raw_bytes)?;
        let meta: PhotoActionBinaryMeta = if meta_bytes.is_empty() {
            PhotoActionBinaryMeta::default()
        } else {
            serde_json::from_slice(meta_bytes)
                .map_err(|e| format!("解析贴图参数失败: {e}"))?
        };
        decode_binary_image_payload(
            payload_bytes,
            meta.pixel_format.as_deref(),
            meta.width,
            meta.height,
        )
    })
    .await
    .map_err(|e| format!("解码贴图帧线程异常: {e}"))??;

    let (w, h) = (frame.width, frame.height);
    let (fid, entry) = state
        .frames
        .lock()
        .map_err(|_| "frames lock poisoned".to_string())?
        .insert_and_get_entry(frame, "photo_pin");
    tauri::async_runtime::spawn_blocking(move || {
        let _ = entry.encoded_png();
    });
    create_and_open_pin(&app, &state, fid, w, h, None, false, None)
}

#[tauri::command]
pub async fn upload_edited_photo_binary(
    app: AppHandle,
    request: tauri::ipc::Request<'_>,
) -> Result<ImageUploadResult, String> {
    let raw_bytes = extract_raw_ipc_bytes(request)?;
    ensure_cloud_upload_pro(&app, false).await?;
    ensure_upload_configured_fast(&app.state::<AppState>())?;

    let (frame, title) = tauri::async_runtime::spawn_blocking(move || {
        let (meta_bytes, payload_bytes) = parse_framed_binary_payload(&raw_bytes)?;
        let meta: PhotoActionBinaryMeta = if meta_bytes.is_empty() {
            PhotoActionBinaryMeta::default()
        } else {
            serde_json::from_slice(meta_bytes)
                .map_err(|e| format!("解析上传参数失败: {e}"))?
        };
        let frame = decode_binary_image_payload(
            payload_bytes,
            meta.pixel_format.as_deref(),
            meta.width,
            meta.height,
        )?;
        Ok::<_, String>((frame, meta.title.unwrap_or_else(|| "Photo".to_string())))
    })
    .await
    .map_err(|e| format!("解码待上传照片线程异常: {e}"))??;

    let frame_arc = Arc::new(frame);
    let result = upload_rgba_with_active_config(&app, &frame_arc, "Photo").await?;
    let st = app.state::<AppState>();
    windows::show_action_result_toast(
        &app,
        &st,
        "照片已上传并复制链接",
        &result.formatted_link,
        "success",
    );

    let app_hist = app.clone();
    let frame_hist = Arc::clone(&frame_arc);
    tauri::async_runtime::spawn_blocking(move || {
        let st = app_hist.state::<AppState>();
        let save_hist = st
            .settings
            .lock()
            .map(|s| s.auto_save_to_history)
            .unwrap_or(true);
        if let Some(png) = save_hist
            .then(|| encode_rgba_png_fast(&frame_hist).ok())
            .flatten()
        {
            let id = format!("photo_{}", uuid::Uuid::new_v4().simple());
            let p = st.effective_images_captures_dir().join(format!("{id}.png"));
            if fs::write(&p, &png).is_ok() {
                st.record_history_item(CaptureHistoryItem {
                    id: id.clone(),
                    frame_id: id,
                    file_path: p.to_string_lossy().into_owned(),
                    title: format!("照片上传 · {title}"),
                    kind: CaptureHistoryKind::Screenshot,
                    width: frame_hist.width,
                    height: frame_hist.height,
                    created_at: now_epoch_ms(),
                    file_size_bytes: png.len() as u64,
                    ocr_preview: String::new(),
                    ocr_full_text: String::new(),
                    ocr_indexed: false,
                    thumbnail_path: None,
                    starred: false,
                });
                let _ = app_hist.emit("history-updated", true);
            }
        }
    });
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_svg_markup_strips_script_tags_cleanly() {
        let raw = r#"<svg viewBox="0 0 10 10"><script>alert(1)</script><rect width="10" height="10"/></svg>"#;
        let clean = sanitize_svg_markup(raw);
        assert!(!clean.to_ascii_lowercase().contains("<script"));
        assert!(clean.contains("<rect width=\"10\" height=\"10\"/>"));
    }
}
