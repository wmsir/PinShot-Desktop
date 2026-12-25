use crate::commands::capture::normalize_local_image_path;
use crate::state::AppState;
use base64::{engine::general_purpose::STANDARD as BASE64_STD, Engine as _};
use pinshot_core::{PhotoBatchItemResult, PhotoBatchResult};
use pinshot_platform::doc_reader::{is_pdf_document_path, render_pdf_single_page_rgba};
use pinshot_platform::file_assoc::{
    get_photo_file_association_status as platform_get_file_assoc_status,
    open_os_default_apps_settings as platform_open_default_apps,
    register_photo_file_associations as platform_register_file_assoc,
    unregister_photo_file_associations as platform_unregister_file_assoc, FileAssociationStatus,
};
use pinshot_platform::photo_pro::{
    compose_print_sheet_300dpi_rgba, decode_tiff_page_rgba, develop_raw_file_linear,
    develop_raw_rgba_linear, inspect_icc_color_profile, inspect_psd_layers,
    inspect_tiff_page_count, lossless_rotate_jpeg_file, normalize_exif_datetime,
    parse_cad_vector_scene, scan_gallery_folder_fast, set_gallery_item_rating_tag,
    strip_exif_privacy_lossless, update_jpeg_exif_datetime_lossless, CadVectorScene,
    ColorProfileInfo, GalleryFolderScanResult, GalleryItemUserMeta, PrintSheetComposeOptions,
    PrintSheetMetadata, PsdLayerInfo, RawDevelopParams, MAX_GALLERY_WALL_ITEMS,
};
use pinshot_platform::{
    decode_photo_bytes_universal, encode_rgba_png_fast, is_supported_photo_path,
    resize_rgba_bilinear_platform, resolve_unique_file_path, MAX_PHOTO_DECODE_DIMENSION,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, State};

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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderedPdfPageResult {
    pub page_index: u32,
    pub page_count: u32,
    pub width: u32,
    pub height: u32,
    pub png_data_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawDevelopPreviewResponse {
    pub frame_id: String,
    pub png_data_url: String,
    pub width: u32,
    pub height: u32,
    pub hist_r: Vec<u32>,
    pub hist_g: Vec<u32>,
    pub hist_b: Vec<u32>,
    pub hist_luma: Vec<u32>,
    pub highlight_clipped_pct: f32,
    pub shadow_clipped_pct: f32,
    pub bit_depth_label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrintSheetComposeResponse {
    pub frame_id: String,
    pub png_data_url: String,
    pub metadata: PrintSheetMetadata,
    pub saved_pdf_path: Option<String>,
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

#[tauri::command]
pub async fn photo_render_pdf_page(
    file_path: String,
    page_index: u32,
    max_dim: Option<u32>,
) -> Result<RenderedPdfPageResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let normalized = normalize_local_image_path(&file_path);
        if normalized.is_empty() {
            return Err("请先选择有效的本地 PDF 文档".to_string());
        }
        let pb = PathBuf::from(&normalized);
        if !pb.is_file() || !is_pdf_document_path(&pb) {
            return Err("目标文件不是有效的本地 PDF 文档".to_string());
        }
        let target_dim = max_dim.unwrap_or(2048).clamp(512, 4096);
        let (frame, page_count) =
            render_pdf_single_page_rgba(&pb, page_index, target_dim).map_err(|e| e.to_string())?;
        let png = encode_rgba_png_fast(&frame).map_err(|e| format!("编码 PDF 页面图像失败: {e}"))?;
        Ok::<RenderedPdfPageResult, String>(RenderedPdfPageResult {
            page_index,
            page_count,
            width: frame.width,
            height: frame.height,
            png_data_url: format!("data:image/png;base64,{}", BASE64_STD.encode(&png)),
        })
    })
    .await
    .map_err(|e| format!("渲染 PDF 页面失败: {e}"))?
}

#[tauri::command]
pub async fn photo_parse_cad_scene(file_path: String) -> Result<CadVectorScene, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let pb = validate_local_pro_photo_path(&file_path)?;
        let ext = pb
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        if !matches!(ext.as_str(), "dxf" | "dwg") {
            return Err("仅支持解析 .dxf 或 .dwg 图纸文件".to_string());
        }
        parse_cad_vector_scene(&pb).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("解析 CAD 图纸场景失败: {e}"))?
}

#[tauri::command]
pub async fn photo_develop_raw_preview(
    state: State<'_, AppState>,
    file_path: Option<String>,
    frame_id: Option<String>,
    params: RawDevelopParams,
    max_preview_edge: Option<u32>,
) -> Result<RawDevelopPreviewResponse, String> {
    let preview_max = max_preview_edge.unwrap_or(1440);
    let maybe_mem_frame = frame_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|fid| state.load_frame_or_history(fid).map(|arc| (*arc).clone()));
    let frames_store = std::sync::Arc::clone(&state.frames);

    tauri::async_runtime::spawn_blocking(move || {
        let developed = if let Some(raw_path) = file_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let pb = validate_local_pro_photo_path(raw_path)?;
            develop_raw_file_linear(&pb, &params, preview_max).map_err(|e| e.to_string())?
        } else if let Some(mem) = maybe_mem_frame {
            let working = if preview_max > 0
                && (mem.width > preview_max || mem.height > preview_max)
            {
                let scale = f64::from(preview_max) / f64::from(mem.width.max(mem.height));
                let tw = ((f64::from(mem.width) * scale).round() as u32).max(1);
                let th = ((f64::from(mem.height) * scale).round() as u32).max(1);
                resize_rgba_bilinear_platform(&mem, tw, th)
            } else {
                mem
            };
            develop_raw_rgba_linear(&working, &params).map_err(|e| e.to_string())?
        } else {
            return Err("缺少待显影的原始照片或图像缓存".to_string());
        };

        let width = developed.frame.width;
        let height = developed.frame.height;
        let png = encode_rgba_png_fast(&developed.frame)
            .map_err(|e| format!("编码显影预览图失败: {e}"))?;
        let png_data_url = format!("data:image/png;base64,{}", BASE64_STD.encode(&png));
        let new_fid = frames_store
            .lock()
            .map_err(|_| "图像缓存锁异常".to_string())?
            .insert(developed.frame, "photo_raw_dev");

        Ok::<RawDevelopPreviewResponse, String>(RawDevelopPreviewResponse {
            frame_id: new_fid,
            png_data_url,
            width,
            height,
            hist_r: developed.hist_r,
            hist_g: developed.hist_g,
            hist_b: developed.hist_b,
            hist_luma: developed.hist_luma,
            highlight_clipped_pct: developed.highlight_clipped_pct,
            shadow_clipped_pct: developed.shadow_clipped_pct,
            bit_depth_label: developed.bit_depth_label,
        })
    })
    .await
    .map_err(|e| format!("照片深度显影处理失败: {e}"))?
}

#[tauri::command]
pub async fn photo_compose_print_sheet(
    state: State<'_, AppState>,
    source_paths: Vec<String>,
    frame_id: Option<String>,
    options: PrintSheetComposeOptions,
    export_pdf_path: Option<String>,
) -> Result<PrintSheetComposeResponse, String> {
    let maybe_mem_frame = frame_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|fid| state.load_frame_or_history(fid).map(|arc| (*arc).clone()));
    let app_data_dir = state.app_data_dir.clone();
    let frames_store = std::sync::Arc::clone(&state.frames);

    tauri::async_runtime::spawn_blocking(move || {
        let mut frames = Vec::new();
        for raw in source_paths.iter().take(16) {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                continue;
            }
            let pb = validate_local_pro_photo_path(trimmed)?;
            let bytes = fs::read(&pb).map_err(|e| format!("读取打印源照片失败: {e}"))?;
            let ext = pb.extension().and_then(|e| e.to_str());
            let decoded =
                decode_photo_bytes_universal(&bytes, ext, MAX_PHOTO_DECODE_DIMENSION)
                    .map_err(|e| e.to_string())?;
            frames.push(decoded.frame);
        }
        if frames.is_empty() {
            if let Some(mem) = maybe_mem_frame {
                frames.push(mem);
            }
        }
        if frames.is_empty() {
            return Err("请至少选择 1 张照片后再生成打印排版".to_string());
        }

        let (sheet_frame, metadata) =
            compose_print_sheet_300dpi_rgba(&frames, &options).map_err(|e| e.to_string())?;

        let mut saved_pdf_path = None;
        if let Some(pdf_raw) = export_pdf_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let safe_pdf =
                crate::state::validate_export_target_path(pdf_raw, &["pdf"], &app_data_dir)?;
            let pdf_opts = pinshot_core::PdfExportOptions {
                page_size_mode: pinshot_core::PdfPageSizeMode::A4Portrait,
                jpeg_quality: 94,
                margin_pt: 0.0,
            };
            let pdf_bytes = pinshot_core::encode_rgba_frames_to_pdf(
                &[(
                    sheet_frame.width,
                    sheet_frame.height,
                    sheet_frame.rgba.clone(),
                )],
                &pdf_opts,
            )
            .map_err(|e| format!("导出 300 DPI 打印版 PDF 失败: {e}"))?;
            fs::write(&safe_pdf, pdf_bytes)
                .map_err(|e| format!("保存打印版 PDF 文件失败: {e}"))?;
            saved_pdf_path = Some(safe_pdf.to_string_lossy().into_owned());
        }

        // Generate crisp 1240px preview PNG for instant UI & @media print rendering while storing full 2480x3508 in frame store
        let preview_frame = resize_rgba_bilinear_platform(&sheet_frame, 1240, 1754);
        let png = encode_rgba_png_fast(&preview_frame)
            .map_err(|e| format!("编码打印排版预览失败: {e}"))?;
        let png_data_url = format!("data:image/png;base64,{}", BASE64_STD.encode(&png));
        let new_fid = frames_store
            .lock()
            .map_err(|_| "图像缓存锁异常".to_string())?
            .insert(sheet_frame, "photo_print_300dpi");

        Ok::<PrintSheetComposeResponse, String>(PrintSheetComposeResponse {
            frame_id: new_fid,
            png_data_url,
            metadata,
            saved_pdf_path,
        })
    })
    .await
    .map_err(|e| format!("生成 300 DPI 打印排版失败: {e}"))?
}

#[tauri::command]
pub async fn photo_scan_gallery_folder(
    state: State<'_, AppState>,
    folder_path: String,
) -> Result<GalleryFolderScanResult, String> {
    let normalized = normalize_local_image_path(&folder_path);
    if normalized.is_empty() {
        return Err("请先选择有效的相册文件夹路径".to_string());
    }
    let app_data_dir = state.app_data_dir.clone();
    let scan_res = tauri::async_runtime::spawn_blocking(move || {
        scan_gallery_folder_fast(Path::new(&normalized), &app_data_dir, MAX_GALLERY_WALL_ITEMS)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("扫描相册文件夹失败: {e}"))??;

    // Register opaque thumbnail tokens for all scanned items (up to 25,000) so virtualized
    // gallery rows stream thumbnails on demand via `pinshot://localhost/photo-thumb/<token>`.
    if let Ok(mut tokens) = state.photo_viewer_tokens.lock() {
        for item in &scan_res.items {
            tokens
                .entry(item.thumb_token.clone())
                .or_insert_with(|| PathBuf::from(&item.path));
        }
    }

    Ok(scan_res)
}

#[tauri::command]
pub async fn photo_set_item_rating_tag(
    state: State<'_, AppState>,
    file_path: String,
    rating: Option<u8>,
    color_tag: Option<String>,
) -> Result<GalleryItemUserMeta, String> {
    let app_data_dir = state.app_data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let pb = validate_local_pro_photo_path(&file_path)?;
        set_gallery_item_rating_tag(&app_data_dir, &pb, rating, color_tag.as_deref())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("保存照片星级与颜色标签失败: {e}"))?
}
