use crate::commands::capture::normalize_local_image_path;
use crate::state::AppState;
use base64::{engine::general_purpose::STANDARD as BASE64_STD, Engine as _};
use pinshot_core::{PhotoBatchItemResult, PhotoBatchResult};
use pinshot_platform::file_assoc::{
    get_photo_file_association_status as platform_get_file_assoc_status,
    open_os_default_apps_settings as platform_open_default_apps,
    register_photo_file_associations as platform_register_file_assoc,
    unregister_photo_file_associations as platform_unregister_file_assoc, FileAssociationStatus,
};
use pinshot_platform::photo_pro::{
    decode_tiff_page_rgba, inspect_icc_color_profile, inspect_psd_layers, inspect_tiff_page_count,
    lossless_rotate_jpeg_file, normalize_exif_datetime, strip_exif_privacy_lossless,
    update_jpeg_exif_datetime_lossless, ColorProfileInfo, PsdLayerInfo,
};
use pinshot_platform::{encode_rgba_png_fast, is_supported_photo_path, resolve_unique_file_path};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

const MAX_METADATA_READ_BYTES: u64 = 64 * 1024 * 1024;
const MAX_BATCH_PRIVACY_FILES: usize = 200;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhotoProMetadata {
    pub tiff_pages: u32,
    pub psd_layers: Vec<PsdLayerInfo>,
    pub color_profile: ColorProfileInfo,
    pub is_lossless_jpeg: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhotoPrivacyStripResult {
    pub saved_path: String,
    pub bytes_stripped: usize,
}

fn validate_local_pro_photo_path(raw: &str) -> Result<PathBuf, String> {
    let normalized = normalize_local_image_path(raw);
    if normalized.is_empty() {
        return Err("请先选择有效的本地图片文件".to_string());
    }
    let pb = PathBuf::from(&normalized);
    if !pb.is_file() {
        return Err("目标图片文件不存在或已被移动".to_string());
    }
    let ext = pb
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let extra_pro = matches!(ext.as_str(), "dxf" | "eps" | "ai");
    if !extra_pro && !is_supported_photo_path(&pb) {
        return Err("该文件不属于受支持的图片或图纸格式".to_string());
    }
    Ok(pb)
}

fn is_jpeg_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "jpg" | "jpeg" | "jpe" | "jfif"))
}

#[tauri::command]
pub async fn get_photo_file_association_status() -> Result<FileAssociationStatus, String> {
    tauri::async_runtime::spawn_blocking(platform_get_file_assoc_status)
        .await
        .map_err(|e| format!("查询默认看图关联状态失败: {e}"))
}

#[tauri::command]
pub async fn register_photo_file_associations(
    extensions: Vec<String>,
    register_context_menu: bool,
) -> Result<FileAssociationStatus, String> {
    tauri::async_runtime::spawn_blocking(move || {
        platform_register_file_assoc(&extensions, register_context_menu).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("设置默认看图软件失败: {e}"))?
}

#[tauri::command]
pub async fn unregister_photo_file_associations() -> Result<FileAssociationStatus, String> {
    tauri::async_runtime::spawn_blocking(move || {
        platform_unregister_file_assoc().map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("取消默认看图关联失败: {e}"))?
}

#[tauri::command]
pub async fn open_os_default_apps_settings() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        platform_open_default_apps().map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("打开系统默认应用设置失败: {e}"))?
}

#[tauri::command]
pub async fn photo_inspect_pro_metadata(file_path: String) -> Result<PhotoProMetadata, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let pb = validate_local_pro_photo_path(&file_path)?;
        let ext = pb
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();

        let tiff_pages = if matches!(ext.as_str(), "tif" | "tiff") {
            inspect_tiff_page_count(&pb)
        } else {
            0
        };
        let psd_layers = if matches!(ext.as_str(), "psd" | "psb") {
            inspect_psd_layers(&pb)
        } else {
            Vec::new()
        };

        let mut color_profile = ColorProfileInfo::default();
        let mut is_lossless_jpeg = false;
        let maybe_bytes = fs::metadata(&pb)
            .ok()
            .filter(|m| m.len() >= 4 && m.len() <= MAX_METADATA_READ_BYTES)
            .and_then(|_| fs::read(&pb).ok());
        if let Some(bytes) = maybe_bytes {
            is_lossless_jpeg = bytes.len() >= 4 && bytes[0] == 0xFF && bytes[1] == 0xD8;
            color_profile = inspect_icc_color_profile(&bytes);
        }

        Ok::<PhotoProMetadata, String>(PhotoProMetadata {
            tiff_pages,
            psd_layers,
            color_profile,
            is_lossless_jpeg,
        })
    })
    .await
    .map_err(|e| format!("读取专业照片元信息失败: {e}"))?
}

#[tauri::command]
pub async fn photo_extract_tiff_page(
    file_path: String,
    page_index: u32,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let pb = validate_local_pro_photo_path(&file_path)?;
        let frame = decode_tiff_page_rgba(&pb, page_index).map_err(|e| e.to_string())?;
        let png = encode_rgba_png_fast(&frame).map_err(|e| format!("编码分页预览失败: {e}"))?;
        Ok::<String, String>(format!("data:image/png;base64,{}", BASE64_STD.encode(&png)))
    })
    .await
    .map_err(|e| format!("解析多页 TIFF 分页失败: {e}"))?
}

#[tauri::command]
pub async fn photo_lossless_rotate_jpeg(
    file_path: String,
    clockwise_degrees: i32,
) -> Result<u16, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let pb = validate_local_pro_photo_path(&file_path)?;
        if !is_jpeg_extension(&pb) {
            return Err("无损旋转仅支持 JPEG 照片文件".to_string());
        }
        lossless_rotate_jpeg_file(&pb, clockwise_degrees).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("执行无损旋转失败: {e}"))?
}

#[tauri::command]
pub async fn photo_strip_exif_privacy(
    file_path: String,
    overwrite: bool,
) -> Result<PhotoPrivacyStripResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let pb = validate_local_pro_photo_path(&file_path)?;
        let out_path = if overwrite {
            pb.clone()
        } else {
            let parent = pb
                .parent()
                .ok_or_else(|| "无法解析原图所在文件夹".to_string())?;
            let stem = pb
                .file_stem()
                .and_then(|s| s.to_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("photo");
            let ext = pb
                .extension()
                .and_then(|e| e.to_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("jpg");
            resolve_unique_file_path(parent, &format!("{stem}_clean.{ext}"))
        };
        let bytes_stripped =
            strip_exif_privacy_lossless(&pb, &out_path).map_err(|e| e.to_string())?;
        Ok::<PhotoPrivacyStripResult, String>(PhotoPrivacyStripResult {
            saved_path: out_path.to_string_lossy().into_owned(),
            bytes_stripped,
        })
    })
    .await
    .map_err(|e| format!("执行无损隐私清理失败: {e}"))?
}

#[tauri::command]
pub async fn photo_strip_exif_privacy_batch(
    app: AppHandle,
    source_paths: Vec<String>,
    target_dir: String,
) -> Result<PhotoBatchResult, String> {
    if source_paths.is_empty() {
        return Err("请至少勾选 1 张需要清除隐私信息的图片".to_string());
    }
    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let safe_dir = crate::state::validate_export_target_dir(&target_dir, &st.app_data_dir)?;
        let mut items = Vec::new();
        let mut succeeded = 0u32;
        let mut failed = 0u32;
        let mut total_bytes = 0u64;

        for raw in source_paths.iter().take(MAX_BATCH_PRIVACY_FILES) {
            let pb = match validate_local_pro_photo_path(raw) {
                Ok(p) => p,
                Err(err) => {
                    failed = failed.saturating_add(1);
                    items.push(PhotoBatchItemResult {
                        source_path: raw.clone(),
                        output_path: String::new(),
                        success: false,
                        error: err,
                        output_bytes: 0,
                    });
                    continue;
                }
            };
            let fname = pb
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("photo.jpg");
            let out_path = resolve_unique_file_path(&safe_dir, fname);
            match strip_exif_privacy_lossless(&pb, &out_path) {
                Ok(_) => {
                    let size = fs::metadata(&out_path).map(|m| m.len()).unwrap_or(0);
                    succeeded = succeeded.saturating_add(1);
                    total_bytes = total_bytes.saturating_add(size);
                    items.push(PhotoBatchItemResult {
                        source_path: pb.to_string_lossy().into_owned(),
                        output_path: out_path.to_string_lossy().into_owned(),
                        success: true,
                        error: String::new(),
                        output_bytes: size,
                    });
                }
                Err(e) => {
                    failed = failed.saturating_add(1);
                    items.push(PhotoBatchItemResult {
                        source_path: pb.to_string_lossy().into_owned(),
                        output_path: String::new(),
                        success: false,
                        error: e.to_string(),
                        output_bytes: 0,
                    });
                }
            }
        }

        Ok::<PhotoBatchResult, String>(PhotoBatchResult {
            target_dir: safe_dir.to_string_lossy().into_owned(),
            total: items.len() as u32,
            succeeded,
            failed,
            total_output_bytes: total_bytes,
            combined_output_path: None,
            items,
        })
    })
    .await
    .map_err(|e| format!("批量清除隐私信息失败: {e}"))?
}

#[tauri::command]
pub async fn photo_update_exif_datetime(
    file_path: String,
    datetime_text: String,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let pb = validate_local_pro_photo_path(&file_path)?;
        if !is_jpeg_extension(&pb) {
            return Err("无损修改拍摄时间仅支持 JPEG 照片文件".to_string());
        }
        let normalized = normalize_exif_datetime(&datetime_text).map_err(|e| e.to_string())?;
        update_jpeg_exif_datetime_lossless(&pb, &normalized).map_err(|e| e.to_string())?;
        Ok::<String, String>(normalized)
    })
    .await
    .map_err(|e| format!("修改拍摄时间失败: {e}"))?
}
