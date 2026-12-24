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
    format_export_file_name, CaptureHistoryItem, CaptureHistoryKind, ImageUploadResult,
    PhotoEditorSession, PhotoExportFormat, PhotoSiblingEntry, PinWindowMeta, ProFeatureKey,
};
use pinshot_platform::{
    copy_rgba_to_clipboard, decode_photo_file_universal, encode_photo_bytes, encode_rgba_png_fast,
    is_overwritable_photo_path, is_svg_photo_path, list_sibling_photo_entries, now_epoch_ms,
    save_bytes_to_dir, RgbaFrame, MAX_PHOTO_DECODE_DIMENSION,
};
use serde::Deserialize;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};

const MAX_SVG_FILE_BYTES: u64 = 4 * 1024 * 1024;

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

fn sanitize_svg_markup(raw: &str) -> String {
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
                    // Replace attribute name prefix `on` -> `data-blocked-on`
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

#[allow(clippy::too_many_arguments)]
fn store_and_activate_photo_session(
    app: &AppHandle,
    state: &AppState,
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
) -> Result<PhotoEditorSession, String> {
    let w = frame.width;
    let h = frame.height;
    let (frame_id, entry) = state
        .frames
        .lock()
        .map_err(|_| "frame store lock poisoned".to_string())?
        .insert_and_get_entry(frame, "photo");

    tauri::async_runtime::spawn_blocking(move || {
        let _ = entry.encoded_png();
    });

    let session = PhotoEditorSession {
        session_id: format!("photo_{}", uuid::Uuid::new_v4().simple()),
        frame_id,
        source_path,
        file_name,
        format_label,
        width: w,
        height: h,
        original_width: orig_w,
        original_height: orig_h,
        file_size_bytes,
        exif_orientation,
        can_overwrite_original,
        svg_data_url,
        siblings,
        current_sibling_index,
        opened_at: now_epoch_ms(),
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
/// RAW/PSD/SVG/TGA/PNM/QOI/DDS/HDR/JXR/JP2/EXR/ICNS) directly inside the Photo Editor Studio.
pub async fn open_photo_file_in_editor_internal(
    app: &AppHandle,
    file_path: String,
) -> Result<PhotoEditorSession, String> {
    let normalized = normalize_local_image_path(&file_path);
    if normalized.is_empty() {
        return Err("请先选择需要打开的照片文件".to_string());
    }
    let path_for_io = PathBuf::from(&normalized);
    let prepared = tauri::async_runtime::spawn_blocking(move || {
        if !path_for_io.is_file() {
            return Err(format!("照片文件不存在或无法访问：{}", path_for_io.display()));
        }
        let file_size = fs::metadata(&path_for_io).map(|m| m.len()).unwrap_or(0);
        let file_name = path_for_io
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("photo")
            .to_string();
        let (siblings, sibling_idx) = list_sibling_photo_entries(&path_for_io);

        if is_svg_photo_path(&path_for_io) {
            if file_size > MAX_SVG_FILE_BYTES {
                return Err("SVG 文件体积超过 4 MB 限制，无法在内置编辑器打开".to_string());
            }
            let raw_svg = fs::read_to_string(&path_for_io)
                .map_err(|e| format!("读取 SVG 文件失败: {e}"))?;
            let clean_svg = sanitize_svg_markup(&raw_svg);
            let data_url = format!(
                "data:image/svg+xml;base64,{}",
                BASE64_STD.encode(clean_svg.as_bytes())
            );
            let placeholder = RgbaFrame::new(1, 1, vec![0, 0, 0, 0]).map_err(|e| e.to_string())?;
            return Ok((
                placeholder,
                file_name,
                "SVG".to_string(),
                1024u32,
                1024u32,
                file_size,
                1u8,
                false,
                Some(data_url),
                siblings,
                sibling_idx,
            ));
        }

        let decoded = decode_photo_file_universal(&path_for_io, MAX_PHOTO_DECODE_DIMENSION)
            .map_err(|e| format!("无法解码该照片文件：{e}"))?;
        let overwritable = is_overwritable_photo_path(&path_for_io);
        Ok((
            decoded.frame,
            file_name,
            decoded.format_label,
            decoded.original_width,
            decoded.original_height,
            file_size,
            decoded.exif_orientation,
            overwritable,
            None,
            siblings,
            sibling_idx,
        ))
    })
    .await
    .map_err(|e| format!("解码照片线程异常: {e}"))??;

    let (
        frame,
        file_name,
        format_label,
        orig_w,
        orig_h,
        file_size,
        exif_ori,
        can_overwrite,
        svg_data_url,
        siblings,
        sibling_idx,
    ) = prepared;
    let state = app.state::<AppState>();
    store_and_activate_photo_session(
        app,
        &state,
        frame,
        Some(normalized),
        file_name,
        format_label,
        orig_w,
        orig_h,
        file_size,
        exif_ori,
        can_overwrite,
        svg_data_url,
        siblings,
        sibling_idx,
    )
}

#[tauri::command]
pub async fn open_photo_in_editor(
    app: AppHandle,
    file_path: String,
) -> Result<PhotoEditorSession, String> {
    open_photo_file_in_editor_internal(&app, file_path).await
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
        frame,
        None,
        fname,
        "PNG".to_string(),
        w,
        h,
        0,
        1,
        false,
        None,
        Vec::new(),
        -1,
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
        return open_photo_file_in_editor_internal(
            &app,
            resolved.to_string_lossy().into_owned(),
        )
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
    windows::close_window_if_open(&app, windows::WINDOW_PHOTO_EDITOR);
    Ok(())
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
            // Write via sibling temp file and rename for atomic crash-safe overwrite
            let tmp_name = format!(
                ".pinshot_tmp_{}.{}",
                uuid::Uuid::new_v4().simple(),
                format.extension()
            );
            let tmp_path = target
                .parent()
                .map(|p| p.join(&tmp_name))
                .unwrap_or_else(|| PathBuf::from(&tmp_name));
            fs::write(&tmp_path, &encoded)
                .map_err(|e| format!("写入照片文件失败: {e}"))?;
            if fs::rename(&tmp_path, &target).is_err() {
                fs::write(&target, &encoded)
                    .map_err(|e| format!("保存照片文件失败: {e}"))?;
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
        &format!("{width}×{height} ({:.1} KB) · {saved_path}", (file_size as f64) / 1024.0),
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

    // Record in history if enabled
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
