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
    compose_magazine_collage_rgba, compose_multi_photo_animated_gif, compose_print_sheet_300dpi_rgba,
    decode_photo_archive_entry, decode_photo_pro_universal_bytes, decode_photo_pro_universal_file,
    decode_tiff_page_rgba, develop_raw_file_linear, develop_raw_rgba_linear,
    export_psd_layer_png_file, inspect_icc_color_profile, inspect_photo_archive,
    inspect_psd_layers, inspect_tiff_page_count, is_lossless_metadata_photo_bytes,
    is_supported_photo_archive_path, lossless_rotate_photo_file, normalize_exif_datetime,
    parse_cad_vector_scene, render_psd_layers_file_rgba, scan_gallery_folder_fast,
    set_gallery_item_rating_tag, slice_image_custom_grid_v18, slice_long_image_smart_pages_v18,
    strip_exif_privacy_lossless, update_photo_exif_datetime_lossless, AnimatedGifComposeOptions,
    ArchiveInspectResult, CadVectorScene, ColorProfileInfo, GalleryFolderScanResult,
    GalleryItemUserMeta, MagazineCollageOptions, PrintSheetComposeOptions, PrintSheetMetadata,
    PsdLayerInfo, RawDevelopParams, SmartLongPageOptionsV18, SocialGridSliceOptionsV18,
    MAX_GALLERY_WALL_ITEMS,
};
use pinshot_platform::photo_v17_pro::{
    compose_multi_photo_animation_v17, decode_animation_frames_v17,
    decode_photo_archive_entry_with_password, export_cad_to_svg_v18, export_cad_to_vector_pdf_v18,
    extract_animation_frames_to_dir_v17, inspect_camera_raw_or_container_v17,
    inspect_photo_archive_with_password, pack_multi_size_ico_v18, parse_cad_vector_scene_v17_file,
    probe_archive_encryption_file, render_psd_layers_v17_file, AnimatedComposeV17Options,
    ArchiveEncryptionProbe, CadVectorSceneV17, CameraRawInspectV17, PsdLayerNodeV17,
};
use pinshot_platform::{
    encode_photo_bytes, encode_rgba_png_fast, is_supported_photo_path,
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
    let extra_pro = matches!(
        ext.as_str(),
        "dxf"
            | "dwg"
            | "eps"
            | "ai"
            | "cdr"
            | "exr"
            | "jxl"
            | "psd"
            | "psb"
            | "tga"
            | "dds"
            | "hdr"
            | "qoi"
            | "pnm"
            | "ppm"
            | "pgm"
            | "pbm"
            | "pam"
            | "heic"
            | "heif"
            | "heics"
            | "hif"
            | "avif"
            | "avifs"
            | "cur"
            | "dng"
            | "cr2"
            | "cr3"
            | "nef"
            | "nrw"
            | "arw"
            | "raf"
            | "orf"
            | "rw2"
            | "pef"
            | "srw"
    );
    if !extra_pro && !is_supported_photo_path(&pb) {
        return Err("该文件不属于受支持的图片或图纸格式".to_string());
    }
    Ok(pb)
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
            is_lossless_jpeg = is_lossless_metadata_photo_bytes(&bytes);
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
        lossless_rotate_photo_file(&pb, clockwise_degrees).map_err(|e| e.to_string())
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
        let normalized = normalize_exif_datetime(&datetime_text).map_err(|e| e.to_string())?;
        update_photo_exif_datetime_lossless(&pb, &normalized).map_err(|e| e.to_string())?;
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
                decode_photo_pro_universal_bytes(&bytes, ext, MAX_PHOTO_DECODE_DIMENSION)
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

// =============================================================================
// Deep Photo Viewer Suite: Archive Reader, GIF Maker, Social Slicer, Magazine
// Collage, Slideshow Audio BGM, PSD Per-Layer Compositor & Long-Tail Formats
// =============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveEntryDecodeResponse {
    pub frame_id: String,
    pub archive_path: String,
    pub entry_path: String,
    pub file_name: String,
    pub format_label: String,
    pub width: u32,
    pub height: u32,
    pub original_width: u32,
    pub original_height: u32,
    pub data_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComposeAnimatedGifRequest {
    pub source_paths: Vec<String>,
    pub fps: u32,
    pub max_edge: u32,
    pub playback_mode: Option<String>,
    pub ping_pong: Option<bool>,
    pub reverse: Option<bool>,
    pub fit_mode: Option<String>,
    pub background_hex: Option<String>,
    pub target_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComposeAnimatedGifResult {
    pub saved_path: String,
    pub width: u32,
    pub height: u32,
    pub frame_count: u32,
    pub fps: u32,
    pub file_size_bytes: u64,
    pub preview_data_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SliceSocialGridRequest {
    pub source_path: Option<String>,
    pub frame_id: Option<String>,
    pub rows: u32,
    pub cols: u32,
    pub square_cells: Option<bool>,
    #[serde(default)]
    pub corner_radius_px: Option<u32>,
    #[serde(default)]
    pub outer_padding_px: Option<u32>,
    #[serde(default)]
    pub gap_px: Option<u32>,
    #[serde(default)]
    pub background_hex: Option<String>,
    pub output_format: Option<String>,
    pub quality: Option<u8>,
    pub file_prefix: Option<String>,
    pub target_dir: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SliceSocialGridResult {
    pub target_dir: String,
    pub rows: u32,
    pub cols: u32,
    pub cell_width: u32,
    pub cell_height: u32,
    pub saved_paths: Vec<String>,
    pub preview_tiles: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComposeMagazineCollageRequest {
    pub source_paths: Vec<String>,
    pub frame_id: Option<String>,
    pub template_id: String,
    pub title_text: Option<String>,
    pub subtitle_text: Option<String>,
    pub canvas_width: Option<u32>,
    pub target_path: Option<String>,
    pub quality: Option<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComposeMagazineCollageResult {
    pub frame_id: String,
    pub png_data_url: String,
    pub width: u32,
    pub height: u32,
    pub saved_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioBgmDataResponse {
    pub file_name: String,
    pub mime_type: String,
    pub size_bytes: u64,
    pub data_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PsdCompositeResponse {
    pub frame_id: String,
    pub png_data_url: String,
    pub width: u32,
    pub height: u32,
    pub doc_width: u32,
    pub doc_height: u32,
    pub layers: Vec<PsdLayerInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PsdLayerExportResult {
    pub saved_path: String,
    pub layer_index: usize,
    pub layer_name: String,
    pub width: u32,
    pub height: u32,
    pub bytes_written: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProFormatPreviewResponse {
    pub frame_id: String,
    pub png_data_url: String,
    pub file_name: String,
    pub format_label: String,
    pub width: u32,
    pub height: u32,
    pub original_width: u32,
    pub original_height: u32,
    pub file_size_bytes: u64,
    pub psd_layers: Vec<PsdLayerInfo>,
}

fn validate_local_archive_path(raw: &str) -> Result<PathBuf, String> {
    let normalized = normalize_local_image_path(raw);
    if normalized.is_empty() {
        return Err("请先选择有效的本地漫画或图片压缩包".to_string());
    }
    let pb = PathBuf::from(&normalized);
    if !pb.is_file() {
        return Err("所选压缩包文件不存在或已被移动".to_string());
    }
    if !is_supported_photo_archive_path(&pb) {
        return Err(
            "仅支持 .zip / .cbz / .7z / .rar / .cbr / .epub / .tar / .tar.gz / .tgz / .tar.zst 图包与归档格式"
                .to_string(),
        );
    }
    Ok(pb)
}

#[tauri::command]
pub async fn photo_inspect_archive(archive_path: String) -> Result<ArchiveInspectResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let pb = validate_local_archive_path(&archive_path)?;
        inspect_photo_archive(&pb).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("读取压缩包图片目录失败: {e}"))?
}

#[tauri::command]
pub async fn photo_decode_archive_entry(
    state: State<'_, AppState>,
    archive_path: String,
    entry_path: String,
    max_edge: Option<u32>,
) -> Result<ArchiveEntryDecodeResponse, String> {
    let frames_store = std::sync::Arc::clone(&state.frames);
    let target_edge = max_edge.unwrap_or(2560).clamp(256, 4096);
    tauri::async_runtime::spawn_blocking(move || {
        let pb = validate_local_archive_path(&archive_path)?;
        let decoded =
            decode_photo_archive_entry(&pb, &entry_path, target_edge).map_err(|e| e.to_string())?;
        let fid = frames_store
            .lock()
            .map_err(|_| "图像缓存锁异常".to_string())?
            .insert(decoded.frame, "photo_arc");
        Ok::<ArchiveEntryDecodeResponse, String>(ArchiveEntryDecodeResponse {
            frame_id: fid,
            archive_path: decoded.archive_path,
            entry_path: decoded.entry_path,
            file_name: decoded.file_name,
            format_label: decoded.format_label,
            width: decoded.width,
            height: decoded.height,
            original_width: decoded.original_width,
            original_height: decoded.original_height,
            data_url: decoded.data_url,
        })
    })
    .await
    .map_err(|e| format!("解码压缩包内图片失败: {e}"))?
}

#[tauri::command]
pub async fn photo_compose_animated_gif(
    state: State<'_, AppState>,
    request: ComposeAnimatedGifRequest,
) -> Result<ComposeAnimatedGifResult, String> {
    if request.source_paths.len() < 2 {
        return Err("请至少选择 2 张图片后再合成动态 GIF".to_string());
    }
    let app_data_dir = state.app_data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let safe_target = crate::state::validate_export_target_path(
            &request.target_path,
            &["gif"],
            &app_data_dir,
        )?;
        let safe_edge = request.max_edge.clamp(240, 1280);
        let mut frames = Vec::new();
        for raw in request.source_paths.iter().take(120) {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                continue;
            }
            let pb = validate_local_pro_photo_path(trimmed)?;
            let decoded =
                decode_photo_pro_universal_file(&pb, safe_edge).map_err(|e| e.to_string())?;
            frames.push(decoded.frame);
        }
        if frames.len() < 2 {
            return Err("有效图片数量不足 2 张，无法生成动态 GIF".to_string());
        }

        let mode = if let Some(ref explicit) = request.playback_mode {
            explicit.clone()
        } else if request.ping_pong.unwrap_or(false) {
            "pingpong".to_string()
        } else if request.reverse.unwrap_or(false) {
            "reverse".to_string()
        } else {
            "normal".to_string()
        };

        let opts = AnimatedGifComposeOptions {
            fps: request.fps.clamp(1, 24),
            max_edge: safe_edge,
            playback_mode: mode,
            fit_mode: request.fit_mode.unwrap_or_else(|| "contain".to_string()),
            background_hex: request
                .background_hex
                .unwrap_or_else(|| "#0F172A".to_string()),
        };

        let composed = compose_multi_photo_animated_gif(&frames, &opts).map_err(|e| e.to_string())?;
        if let Some(parent) = safe_target.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = fs::create_dir_all(parent);
            }
        }
        let file_size_bytes = composed.gif_bytes.len() as u64;
        fs::write(&safe_target, &composed.gif_bytes)
            .map_err(|e| format!("保存 GIF 动图文件失败: {e}"))?;

        let preview_data_url = if composed.gif_bytes.len() <= 16 * 1024 * 1024 {
            format!(
                "data:image/gif;base64,{}",
                BASE64_STD.encode(&composed.gif_bytes)
            )
        } else {
            String::new()
        };

        Ok::<ComposeAnimatedGifResult, String>(ComposeAnimatedGifResult {
            saved_path: safe_target.to_string_lossy().into_owned(),
            width: composed.width,
            height: composed.height,
            frame_count: composed.frame_count,
            fps: composed.fps,
            file_size_bytes,
            preview_data_url,
        })
    })
    .await
    .map_err(|e| format!("多图合成动态 GIF 失败: {e}"))?
}

#[tauri::command]
pub async fn photo_slice_social_grid(
    state: State<'_, AppState>,
    request: SliceSocialGridRequest,
) -> Result<SliceSocialGridResult, String> {
    let maybe_mem = request
        .frame_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|fid| state.load_frame_or_history(fid).map(|arc| (*arc).clone()));
    let app_data_dir = state.app_data_dir.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let safe_dir =
            crate::state::validate_export_target_dir(&request.target_dir, &app_data_dir)?;
        let (src_frame, default_stem) = if let Some(raw_path) = request
            .source_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let pb = validate_local_pro_photo_path(raw_path)?;
            let stem = pb
                .file_stem()
                .and_then(|s| s.to_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("grid")
                .to_string();
            let decoded = decode_photo_pro_universal_file(&pb, MAX_PHOTO_DECODE_DIMENSION)
                .map_err(|e| e.to_string())?;
            (decoded.frame, stem)
        } else if let Some(mem) = maybe_mem {
            (mem, "grid".to_string())
        } else {
            return Err("请先打开或选择一张待切分的原图".to_string());
        };

        let tiles = slice_image_custom_grid_v18(
            &src_frame,
            &SocialGridSliceOptionsV18 {
                rows: request.rows,
                cols: request.cols,
                square_cells: request.square_cells.unwrap_or(true),
                corner_radius_px: request.corner_radius_px.unwrap_or(0),
                outer_padding_px: request.outer_padding_px.unwrap_or(0),
                gap_px: request.gap_px.unwrap_or(0),
                background_hex: request
                    .background_hex
                    .unwrap_or_else(|| "#FFFFFF".to_string()),
            },
        )
        .map_err(|e| e.to_string())?;

        let use_jpg = request
            .output_format
            .as_deref()
            .is_some_and(|f| matches!(f.trim().to_ascii_lowercase().as_str(), "jpg" | "jpeg"));
        let (export_fmt, ext) = if use_jpg {
            (pinshot_core::PhotoExportFormat::Jpeg, "jpg")
        } else {
            (pinshot_core::PhotoExportFormat::Png, "png")
        };
        let quality = request.quality.unwrap_or(95).clamp(60, 100);
        let raw_prefix = request
            .file_prefix
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&default_stem);
        let clean_prefix = pinshot_core::sanitize_filename_segment(raw_prefix);
        let prefix = if clean_prefix.is_empty() {
            "grid".to_string()
        } else {
            clean_prefix
        };

        let cell_width = tiles.first().map_or(0, |t| t.frame.width);
        let cell_height = tiles.first().map_or(0, |t| t.frame.height);
        let mut saved_paths = Vec::with_capacity(tiles.len());
        let mut preview_tiles = Vec::with_capacity(tiles.len());

        for tile in &tiles {
            let fname = format!("{prefix}_{:02}.{ext}", tile.index_1based);
            let out_path = resolve_unique_file_path(&safe_dir, &fname);
            let encoded =
                encode_photo_bytes(&tile.frame, export_fmt, quality).map_err(|e| e.to_string())?;
            fs::write(&out_path, &encoded).map_err(|e| format!("保存宫格切片文件失败: {e}"))?;
            saved_paths.push(out_path.to_string_lossy().into_owned());

            let thumb_edge = 240u32;
            let preview_frame = if tile.frame.width > thumb_edge || tile.frame.height > thumb_edge {
                let s = f64::from(thumb_edge) / f64::from(tile.frame.width.max(tile.frame.height));
                resize_rgba_bilinear_platform(
                    &tile.frame,
                    ((f64::from(tile.frame.width) * s).round() as u32).max(1),
                    ((f64::from(tile.frame.height) * s).round() as u32).max(1),
                )
            } else {
                tile.frame.clone()
            };
            let prev_jpg = encode_photo_bytes(
                &preview_frame,
                pinshot_core::PhotoExportFormat::Jpeg,
                86,
            )
            .map_err(|e| e.to_string())?;
            preview_tiles.push(format!(
                "data:image/jpeg;base64,{}",
                BASE64_STD.encode(&prev_jpg)
            ));
        }

        Ok::<SliceSocialGridResult, String>(SliceSocialGridResult {
            target_dir: safe_dir.to_string_lossy().into_owned(),
            rows: request.rows,
            cols: request.cols,
            cell_width,
            cell_height,
            saved_paths,
            preview_tiles,
        })
    })
    .await
    .map_err(|e| format!("执行宫格切图失败: {e}"))?
}

#[tauri::command]
pub async fn photo_compose_magazine_collage(
    state: State<'_, AppState>,
    request: ComposeMagazineCollageRequest,
) -> Result<ComposeMagazineCollageResult, String> {
    let maybe_mem = request
        .frame_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|fid| state.load_frame_or_history(fid).map(|arc| (*arc).clone()));
    let app_data_dir = state.app_data_dir.clone();
    let frames_store = std::sync::Arc::clone(&state.frames);

    tauri::async_runtime::spawn_blocking(move || {
        let mut frames = Vec::new();
        for raw in request.source_paths.iter().take(12) {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                continue;
            }
            let pb = validate_local_pro_photo_path(trimmed)?;
            let decoded =
                decode_photo_pro_universal_file(&pb, 2400).map_err(|e| e.to_string())?;
            frames.push(decoded.frame);
        }
        if frames.is_empty() {
            if let Some(mem) = maybe_mem {
                frames.push(mem);
            }
        }
        if frames.is_empty() {
            return Err("请至少选择 1 张照片后再生成杂志画报拼图".to_string());
        }

        let opts = MagazineCollageOptions {
            template_id: request.template_id,
            title_text: request
                .title_text
                .unwrap_or_else(|| "VISUAL JOURNAL".to_string()),
            subtitle_text: request
                .subtitle_text
                .unwrap_or_else(|| "2026 EDITION".to_string()),
            canvas_width: request.canvas_width.unwrap_or(1600).clamp(800, 2400),
        };
        let composed = compose_magazine_collage_rgba(&frames, &opts).map_err(|e| e.to_string())?;
        let width = composed.width;
        let height = composed.height;

        let mut saved_path = None;
        if let Some(raw_target) = request
            .target_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let safe_out = crate::state::validate_export_target_path(
                raw_target,
                &["png", "jpg", "jpeg", "webp"],
                &app_data_dir,
            )?;
            let ext = safe_out
                .extension()
                .and_then(|e| e.to_str())
                .map(str::to_ascii_lowercase)
                .unwrap_or_else(|| "png".to_string());
            let fmt = match ext.as_str() {
                "jpg" | "jpeg" => pinshot_core::PhotoExportFormat::Jpeg,
                "webp" => pinshot_core::PhotoExportFormat::Webp,
                _ => pinshot_core::PhotoExportFormat::Png,
            };
            let encoded =
                encode_photo_bytes(&composed, fmt, request.quality.unwrap_or(94).clamp(60, 100))
                    .map_err(|e| e.to_string())?;
            if let Some(parent) = safe_out.parent() {
                if !parent.as_os_str().is_empty() {
                    let _ = fs::create_dir_all(parent);
                }
            }
            fs::write(&safe_out, encoded).map_err(|e| format!("保存杂志画报文件失败: {e}"))?;
            saved_path = Some(safe_out.to_string_lossy().into_owned());
        }

        let preview = if width > 1200 || height > 1200 {
            let s = 1200.0 / f64::from(width.max(height));
            resize_rgba_bilinear_platform(
                &composed,
                ((f64::from(width) * s).round() as u32).max(1),
                ((f64::from(height) * s).round() as u32).max(1),
            )
        } else {
            composed.clone()
        };
        let png = encode_rgba_png_fast(&preview).map_err(|e| e.to_string())?;
        let png_data_url = format!("data:image/png;base64,{}", BASE64_STD.encode(&png));
        let fid = frames_store
            .lock()
            .map_err(|_| "图像缓存锁异常".to_string())?
            .insert(composed, "photo_magazine");

        Ok::<ComposeMagazineCollageResult, String>(ComposeMagazineCollageResult {
            frame_id: fid,
            png_data_url,
            width,
            height,
            saved_path,
        })
    })
    .await
    .map_err(|e| format!("生成杂志画报拼图失败: {e}"))?
}

#[tauri::command]
pub async fn photo_read_audio_data_url(audio_path: String) -> Result<AudioBgmDataResponse, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let normalized = normalize_local_image_path(&audio_path);
        if normalized.is_empty() {
            return Err("请选择有效的本地音乐文件".to_string());
        }
        let pb = PathBuf::from(&normalized);
        if !pb.is_file() {
            return Err("所选音乐文件不存在或已被移动".to_string());
        }
        let ext = pb
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        let mime_type = match ext.as_str() {
            "mp3" => "audio/mpeg",
            "wav" => "audio/wav",
            "flac" => "audio/flac",
            "m4a" | "aac" => "audio/mp4",
            "ogg" | "opus" => "audio/ogg",
            _ => return Err("仅支持 .mp3 / .wav / .flac / .m4a / .ogg 音频格式".to_string()),
        };
        let meta = fs::metadata(&pb).map_err(|e| format!("读取音频文件信息失败: {e}"))?;
        const MAX_BGM_BYTES: u64 = 48 * 1024 * 1024;
        if meta.len() == 0 || meta.len() > MAX_BGM_BYTES {
            return Err("背景音乐文件大小需在 48 MB 以内".to_string());
        }
        let raw = fs::read(&pb).map_err(|e| format!("读取背景音乐文件失败: {e}"))?;
        let file_name = pb
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("bgm")
            .to_string();
        Ok::<AudioBgmDataResponse, String>(AudioBgmDataResponse {
            file_name,
            mime_type: mime_type.to_string(),
            size_bytes: meta.len(),
            data_url: format!("data:{mime_type};base64,{}", BASE64_STD.encode(&raw)),
        })
    })
    .await
    .map_err(|e| format!("载入幻灯片背景音乐失败: {e}"))?
}

#[tauri::command]
pub async fn photo_render_psd_layers(
    state: State<'_, AppState>,
    file_path: String,
    visible_indices: Option<Vec<usize>>,
    max_edge: Option<u32>,
) -> Result<PsdCompositeResponse, String> {
    let frames_store = std::sync::Arc::clone(&state.frames);
    let target_edge = max_edge.unwrap_or(2560).clamp(256, 4096);
    tauri::async_runtime::spawn_blocking(move || {
        let pb = validate_local_pro_photo_path(&file_path)?;
        let ext = pb
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        if !matches!(ext.as_str(), "psd" | "psb") {
            return Err("仅支持对 .psd 或 .psb 图层文件执行分层合成".to_string());
        }
        let comp = render_psd_layers_file_rgba(&pb, visible_indices.as_deref(), target_edge)
            .map_err(|e| e.to_string())?;
        let width = comp.frame.width;
        let height = comp.frame.height;
        let png =
            encode_rgba_png_fast(&comp.frame).map_err(|e| format!("编码分层合成画面失败: {e}"))?;
        let png_data_url = format!("data:image/png;base64,{}", BASE64_STD.encode(&png));
        let fid = frames_store
            .lock()
            .map_err(|_| "图像缓存锁异常".to_string())?
            .insert(comp.frame, "photo_psd");

        Ok::<PsdCompositeResponse, String>(PsdCompositeResponse {
            frame_id: fid,
            png_data_url,
            width,
            height,
            doc_width: comp.doc_width,
            doc_height: comp.doc_height,
            layers: comp.layers,
        })
    })
    .await
    .map_err(|e| format!("重绘 PSD 图层失败: {e}"))?
}

#[tauri::command]
pub async fn photo_export_psd_layer_png(
    state: State<'_, AppState>,
    file_path: String,
    layer_index: usize,
    target_path: String,
) -> Result<PsdLayerExportResult, String> {
    let app_data_dir = state.app_data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let pb = validate_local_pro_photo_path(&file_path)?;
        let safe_target =
            crate::state::validate_export_target_path(&target_path, &["png"], &app_data_dir)?;
        let (info, width, height, bytes_written) =
            export_psd_layer_png_file(&pb, layer_index, &safe_target).map_err(|e| e.to_string())?;
        Ok::<PsdLayerExportResult, String>(PsdLayerExportResult {
            saved_path: safe_target.to_string_lossy().into_owned(),
            layer_index,
            layer_name: info.name,
            width,
            height,
            bytes_written,
        })
    })
    .await
    .map_err(|e| format!("导出 PSD 单图层透明 PNG 失败: {e}"))?
}

#[tauri::command]
pub async fn photo_decode_pro_format_preview(
    state: State<'_, AppState>,
    file_path: String,
    max_edge: Option<u32>,
) -> Result<ProFormatPreviewResponse, String> {
    let frames_store = std::sync::Arc::clone(&state.frames);
    let target_edge = max_edge.unwrap_or(3200).clamp(256, 8192);
    tauri::async_runtime::spawn_blocking(move || {
        let pb = validate_local_pro_photo_path(&file_path)?;
        let file_size_bytes = fs::metadata(&pb).map(|m| m.len()).unwrap_or(0);
        let file_name = pb
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("photo")
            .to_string();
        let ext_lower = pb
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();

        let decoded =
            decode_photo_pro_universal_file(&pb, target_edge).map_err(|e| e.to_string())?;
        let psd_layers = if matches!(ext_lower.as_str(), "psd" | "psb") {
            inspect_psd_layers(&pb)
        } else {
            Vec::new()
        };
        let width = decoded.frame.width;
        let height = decoded.frame.height;
        let png = encode_rgba_png_fast(&decoded.frame)
            .map_err(|e| format!("编码预览画面失败: {e}"))?;
        let png_data_url = format!("data:image/png;base64,{}", BASE64_STD.encode(&png));
        let fid = frames_store
            .lock()
            .map_err(|_| "图像缓存锁异常".to_string())?
            .insert(decoded.frame, "photo_pro_fmt");

        Ok::<ProFormatPreviewResponse, String>(ProFormatPreviewResponse {
            frame_id: fid,
            png_data_url,
            file_name,
            format_label: decoded.format_label,
            width,
            height,
            original_width: decoded.original_width,
            original_height: decoded.original_height,
            file_size_bytes,
            psd_layers,
        })
    })
    .await
    .map_err(|e| format!("解析专业格式图像失败: {e}"))?
}

// =============================================================================
// PinShot v1.17.0 Deep Photo, CAD, Encrypted Archive, Full PSD, RAW/EXR &
// Animated GIF / APNG / WebP Timeline + 24-bit Transparent Maker Commands
// =============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PsdCompositeV17Response {
    pub frame_id: String,
    pub png_data_url: String,
    pub width: u32,
    pub height: u32,
    pub doc_width: u32,
    pub doc_height: u32,
    pub color_mode: u16,
    pub depth: u16,
    pub layers: Vec<PsdLayerInfo>,
    pub nodes: Vec<PsdLayerNodeV17>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnimationTimelineFrameDto {
    pub index: u32,
    pub delay_ms: u32,
    pub png_data_url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnimationTimelineResponse {
    pub format_label: String,
    pub width: u32,
    pub height: u32,
    pub frame_count: u32,
    pub total_duration_ms: u64,
    pub loop_count: u32,
    pub frames: Vec<AnimationTimelineFrameDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractAnimFramesV17Result {
    pub target_dir: String,
    pub format_label: String,
    pub exported_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComposeAnimatedApngWebpRequest {
    pub source_paths: Vec<String>,
    pub output_format: String, // "apng" | "webp"
    pub fps: u32,
    pub max_edge: u32,
    pub playback_mode: Option<String>,
    pub fit_mode: Option<String>,
    pub transparent_bg: Option<bool>,
    pub background_hex: Option<String>,
    pub loop_count: Option<u32>,
    pub target_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComposeAnimatedApngWebpResult {
    pub saved_path: String,
    pub format_label: String,
    pub width: u32,
    pub height: u32,
    pub frame_count: u32,
    pub fps: u32,
    pub file_size_bytes: u64,
    pub preview_data_url: String,
}

#[tauri::command]
pub async fn photo_parse_cad_scene_v17(file_path: String) -> Result<CadVectorSceneV17, String> {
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
        parse_cad_vector_scene_v17_file(&pb).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("解析 CAD 扩展图纸场景失败: {e}"))?
}

#[tauri::command]
pub async fn photo_probe_archive_encryption(
    archive_path: String,
) -> Result<ArchiveEncryptionProbe, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let pb = validate_local_archive_path(&archive_path)?;
        probe_archive_encryption_file(&pb).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("检测压缩包加密状态失败: {e}"))?
}

#[tauri::command]
pub async fn photo_inspect_archive_with_password(
    archive_path: String,
    password: Option<String>,
) -> Result<ArchiveInspectResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let pb = validate_local_archive_path(&archive_path)?;
        inspect_photo_archive_with_password(&pb, password.as_deref()).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("解密读取压缩包目录失败: {e}"))?
}

#[tauri::command]
pub async fn photo_decode_archive_entry_with_password(
    state: State<'_, AppState>,
    archive_path: String,
    entry_path: String,
    max_edge: Option<u32>,
    password: Option<String>,
) -> Result<ArchiveEntryDecodeResponse, String> {
    let frames_store = std::sync::Arc::clone(&state.frames);
    let target_edge = max_edge.unwrap_or(2560).clamp(256, 4096);
    tauri::async_runtime::spawn_blocking(move || {
        let pb = validate_local_archive_path(&archive_path)?;
        let decoded = decode_photo_archive_entry_with_password(
            &pb,
            &entry_path,
            target_edge,
            password.as_deref(),
        )
        .map_err(|e| e.to_string())?;
        let fid = frames_store
            .lock()
            .map_err(|_| "图像缓存锁异常".to_string())?
            .insert(decoded.frame, "photo_arc_v17");
        Ok::<ArchiveEntryDecodeResponse, String>(ArchiveEntryDecodeResponse {
            frame_id: fid,
            archive_path: decoded.archive_path,
            entry_path: decoded.entry_path,
            file_name: decoded.file_name,
            format_label: decoded.format_label,
            width: decoded.width,
            height: decoded.height,
            original_width: decoded.original_width,
            original_height: decoded.original_height,
            data_url: decoded.data_url,
        })
    })
    .await
    .map_err(|e| format!("内存解密解码压缩包图片失败: {e}"))?
}

#[tauri::command]
pub async fn photo_render_psd_layers_v17(
    state: State<'_, AppState>,
    file_path: String,
    visible_indices: Option<Vec<usize>>,
    max_edge: Option<u32>,
) -> Result<PsdCompositeV17Response, String> {
    let frames_store = std::sync::Arc::clone(&state.frames);
    let target_edge = max_edge.unwrap_or(2560).clamp(256, 4096);
    tauri::async_runtime::spawn_blocking(move || {
        let pb = validate_local_pro_photo_path(&file_path)?;
        let ext = pb
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        if !matches!(ext.as_str(), "psd" | "psb") {
            return Err("仅支持对 .psd 或 .psb 图层文件执行完整合成".to_string());
        }
        let comp = render_psd_layers_v17_file(&pb, visible_indices.as_deref(), target_edge)
            .map_err(|e| e.to_string())?;
        let width = comp.frame.width;
        let height = comp.frame.height;
        let png =
            encode_rgba_png_fast(&comp.frame).map_err(|e| format!("编码分层合成画面失败: {e}"))?;
        let png_data_url = format!("data:image/png;base64,{}", BASE64_STD.encode(&png));
        let fid = frames_store
            .lock()
            .map_err(|_| "图像缓存锁异常".to_string())?
            .insert(comp.frame, "photo_psd_v17");

        Ok::<PsdCompositeV17Response, String>(PsdCompositeV17Response {
            frame_id: fid,
            png_data_url,
            width,
            height,
            doc_width: comp.doc_width,
            doc_height: comp.doc_height,
            color_mode: comp.color_mode,
            depth: comp.depth,
            layers: comp.layers,
            nodes: comp.nodes,
        })
    })
    .await
    .map_err(|e| format!("渲染完整 PSD 图层树失败: {e}"))?
}

#[tauri::command]
pub async fn photo_inspect_camera_raw_v17(
    file_path: String,
) -> Result<CameraRawInspectV17, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let pb = validate_local_pro_photo_path(&file_path)?;
        inspect_camera_raw_or_container_v17(&pb).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("解析专业原始图像与容器元信息失败: {e}"))?
}

#[tauri::command]
pub async fn photo_decode_animation_timeline(
    file_path: String,
    max_edge: Option<u32>,
) -> Result<AnimationTimelineResponse, String> {
    let target_edge = max_edge.unwrap_or(1440).clamp(256, 2560);
    tauri::async_runtime::spawn_blocking(move || {
        let pb = validate_local_pro_photo_path(&file_path)?;
        let meta = fs::metadata(&pb).map_err(|e| format!("读取动图文件信息失败: {e}"))?;
        if meta.len() > MAX_METADATA_READ_BYTES {
            return Err("动图文件体积超过 64 MB 逐帧解析上限".to_string());
        }
        let bytes = fs::read(&pb).map_err(|e| format!("读取动图文件失败: {e}"))?;
        let seq = decode_animation_frames_v17(&bytes, target_edge).map_err(|e| e.to_string())?;
        let mut total_duration_ms = 0u64;
        let mut frames = Vec::with_capacity(seq.frames.len());
        for item in &seq.frames {
            total_duration_ms = total_duration_ms.saturating_add(u64::from(item.delay_ms));
            let png = encode_rgba_png_fast(&item.frame)
                .map_err(|e| format!("编码第 {} 帧预览失败: {e}", item.index + 1))?;
            frames.push(AnimationTimelineFrameDto {
                index: item.index,
                delay_ms: item.delay_ms,
                png_data_url: format!("data:image/png;base64,{}", BASE64_STD.encode(&png)),
                label: item.label.clone(),
            });
        }
        Ok::<AnimationTimelineResponse, String>(AnimationTimelineResponse {
            format_label: seq.format_label,
            width: seq.width,
            height: seq.height,
            frame_count: frames.len() as u32,
            total_duration_ms,
            loop_count: seq.loop_count,
            frames,
        })
    })
    .await
    .map_err(|e| format!("解码动图时间轴帧序列失败: {e}"))?
}

#[tauri::command]
pub async fn photo_extract_animation_frames_v17(
    app: AppHandle,
    file_path: String,
    target_dir: String,
) -> Result<ExtractAnimFramesV17Result, String> {
    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let safe_dir = crate::state::validate_export_target_dir(&target_dir, &st.app_data_dir)?;
        let pb = validate_local_pro_photo_path(&file_path)?;
        let meta = fs::metadata(&pb).map_err(|e| format!("读取动图文件信息失败: {e}"))?;
        if meta.len() > MAX_METADATA_READ_BYTES {
            return Err("动图文件体积超过 64 MB 拆帧上限".to_string());
        }
        let bytes = fs::read(&pb).map_err(|e| format!("读取动图文件失败: {e}"))?;
        let stem = pb
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("animation");
        let (exported_count, format_label) =
            extract_animation_frames_to_dir_v17(&bytes, &safe_dir, stem)
                .map_err(|e| e.to_string())?;
        Ok::<ExtractAnimFramesV17Result, String>(ExtractAnimFramesV17Result {
            target_dir: safe_dir.to_string_lossy().into_owned(),
            format_label,
            exported_count,
        })
    })
    .await
    .map_err(|e| format!("一键拆解动图全部帧失败: {e}"))?
}

#[tauri::command]
pub async fn photo_compose_animated_apng_webp(
    state: State<'_, AppState>,
    request: ComposeAnimatedApngWebpRequest,
) -> Result<ComposeAnimatedApngWebpResult, String> {
    if request.source_paths.len() < 2 {
        return Err("请至少选择 2 张图片后再合成透明 APNG 或动态 WebP".to_string());
    }
    let app_data_dir = state.app_data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let is_webp = request.output_format.trim().eq_ignore_ascii_case("webp");
        let allowed_exts: &[&str] = if is_webp { &["webp"] } else { &["png", "apng"] };
        let safe_target = crate::state::validate_export_target_path(
            &request.target_path,
            allowed_exts,
            &app_data_dir,
        )?;
        let safe_edge = request.max_edge.clamp(240, 1280);
        let mut frames = Vec::new();
        for raw in request.source_paths.iter().take(120) {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                continue;
            }
            let pb = validate_local_pro_photo_path(trimmed)?;
            let decoded =
                decode_photo_pro_universal_file(&pb, safe_edge).map_err(|e| e.to_string())?;
            frames.push(decoded.frame);
        }
        if frames.len() < 2 {
            return Err("有效图片数量不足 2 张，无法合成动图".to_string());
        }

        let opts = AnimatedComposeV17Options {
            output_format: if is_webp {
                "webp".to_string()
            } else {
                "apng".to_string()
            },
            fps: request.fps.clamp(1, 30),
            max_edge: safe_edge,
            playback_mode: request.playback_mode.unwrap_or_else(|| "normal".to_string()),
            fit_mode: request.fit_mode.unwrap_or_else(|| "contain".to_string()),
            transparent_bg: request.transparent_bg.unwrap_or(true),
            background_hex: request
                .background_hex
                .unwrap_or_else(|| "#0F172A".to_string()),
            loop_count: request.loop_count.unwrap_or(0),
        };
        let composed =
            compose_multi_photo_animation_v17(&frames, &opts).map_err(|e| e.to_string())?;
        if let Some(parent) = safe_target.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = fs::create_dir_all(parent);
            }
        }
        let file_size_bytes = composed.bytes.len() as u64;
        fs::write(&safe_target, &composed.bytes)
            .map_err(|e| format!("保存透明动图文件失败: {e}"))?;

        let preview_data_url = if composed.bytes.len() <= 16 * 1024 * 1024 {
            format!(
                "data:{};base64,{}",
                composed.mime_type,
                BASE64_STD.encode(&composed.bytes)
            )
        } else {
            String::new()
        };

        Ok::<ComposeAnimatedApngWebpResult, String>(ComposeAnimatedApngWebpResult {
            saved_path: safe_target.to_string_lossy().into_owned(),
            format_label: composed.format_label,
            width: composed.width,
            height: composed.height,
            frame_count: composed.frame_count,
            fps: composed.fps,
            file_size_bytes,
            preview_data_url,
        })
    })
    .await
    .map_err(|e| format!("合成 24 位透明 APNG / 动态 WebP 失败: {e}"))?
}

// =============================================================================
// PinShot v1.18.0 Deep Format & CAD / Grid Studio Parity Commands (Items #5, #9, #10)
// =============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportMultiSizeIcoRequest {
    pub source_path: Option<String>,
    pub frame_id: Option<String>,
    pub sizes: Vec<u32>,
    pub target_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportMultiSizeIcoResult {
    pub saved_path: String,
    pub sizes: Vec<u32>,
    pub layer_count: usize,
    pub file_size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SliceLongImagePagesRequest {
    pub source_path: Option<String>,
    pub frame_id: Option<String>,
    pub aspect_preset: String, // "3:4" | "9:16" | "1:1" | "A4" | "custom"
    pub custom_page_height: Option<u32>,
    pub search_band_pct: Option<f32>,
    pub corner_radius_px: Option<u32>,
    pub outer_padding_px: Option<u32>,
    pub background_hex: Option<String>,
    pub output_format: Option<String>,
    pub quality: Option<u8>,
    pub file_prefix: Option<String>,
    pub target_dir: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SliceLongImagePagesResult {
    pub target_dir: String,
    pub aspect_preset: String,
    pub page_count: u32,
    pub cut_ys: Vec<u32>,
    pub saved_paths: Vec<String>,
    pub preview_tiles: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportCadVectorRequest {
    pub file_path: String,
    pub output_format: String, // "svg" | "pdf"
    pub active_layout: Option<String>,
    pub visible_layers: Option<Vec<String>>,
    pub light_paper: Option<bool>,
    pub target_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportCadVectorResult {
    pub saved_path: String,
    pub format: String,
    pub bytes_written: u64,
}

#[tauri::command]
pub async fn export_photo_multi_size_ico(
    state: State<'_, AppState>,
    request: ExportMultiSizeIcoRequest,
) -> Result<ExportMultiSizeIcoResult, String> {
    let maybe_mem = request
        .frame_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|fid| state.load_frame_or_history(fid).map(|arc| (*arc).clone()));
    let app_data_dir = state.app_data_dir.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let safe_target = crate::state::validate_export_target_path(
            &request.target_path,
            &["ico"],
            &app_data_dir,
        )?;
        let src_frame = if let Some(raw_path) = request
            .source_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let pb = validate_local_pro_photo_path(raw_path)?;
            decode_photo_pro_universal_file(&pb, 2048)
                .map_err(|e| e.to_string())?
                .frame
        } else if let Some(mem) = maybe_mem {
            mem
        } else {
            return Err("请先打开或选择一张图片后再生成多尺寸 ICO 图标".to_string());
        };

        let mut clean_sizes: Vec<u32> = request
            .sizes
            .into_iter()
            .filter(|&s| (1..=256).contains(&s))
            .collect();
        if clean_sizes.is_empty() {
            clean_sizes = vec![16, 32, 48, 64, 128, 256];
        }
        clean_sizes.sort_unstable();
        clean_sizes.dedup();

        let ico_bytes =
            pack_multi_size_ico_v18(&src_frame, &clean_sizes).map_err(|e| e.to_string())?;
        if let Some(parent) = safe_target.parent().filter(|p| !p.as_os_str().is_empty()) {
            let _ = fs::create_dir_all(parent);
        }
        let file_size_bytes = ico_bytes.len() as u64;
        fs::write(&safe_target, &ico_bytes).map_err(|e| format!("保存多尺寸 ICO 文件失败: {e}"))?;

        Ok::<ExportMultiSizeIcoResult, String>(ExportMultiSizeIcoResult {
            saved_path: safe_target.to_string_lossy().into_owned(),
            layer_count: clean_sizes.len(),
            sizes: clean_sizes,
            file_size_bytes,
        })
    })
    .await
    .map_err(|e| format!("生成多尺寸 ICO 图标失败: {e}"))?
}

#[tauri::command]
pub async fn photo_slice_long_image_smart_pages(
    state: State<'_, AppState>,
    request: SliceLongImagePagesRequest,
) -> Result<SliceLongImagePagesResult, String> {
    let maybe_mem = request
        .frame_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|fid| state.load_frame_or_history(fid).map(|arc| (*arc).clone()));
    let app_data_dir = state.app_data_dir.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let safe_dir =
            crate::state::validate_export_target_dir(&request.target_dir, &app_data_dir)?;
        let (src_frame, default_stem) = if let Some(raw_path) = request
            .source_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let pb = validate_local_pro_photo_path(raw_path)?;
            let stem = pb
                .file_stem()
                .and_then(|s| s.to_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("longpage")
                .to_string();
            let decoded = decode_photo_pro_universal_file(&pb, MAX_PHOTO_DECODE_DIMENSION)
                .map_err(|e| e.to_string())?;
            (decoded.frame, stem)
        } else if let Some(mem) = maybe_mem {
            (mem, "longpage".to_string())
        } else {
            return Err("请先打开或选择一张长图后再执行智能分页切图".to_string());
        };

        let opts = SmartLongPageOptionsV18 {
            aspect_preset: request.aspect_preset.clone(),
            custom_page_height: request.custom_page_height,
            search_band_pct: request.search_band_pct.unwrap_or(0.12),
            corner_radius_px: request.corner_radius_px.unwrap_or(0),
            outer_padding_px: request.outer_padding_px.unwrap_or(0),
            background_hex: request
                .background_hex
                .unwrap_or_else(|| "#FFFFFF".to_string()),
        };
        let pages = slice_long_image_smart_pages_v18(&src_frame, &opts).map_err(|e| e.to_string())?;

        let use_jpg = request
            .output_format
            .as_deref()
            .is_some_and(|f| matches!(f.trim().to_ascii_lowercase().as_str(), "jpg" | "jpeg"));
        let (export_fmt, ext) = if use_jpg {
            (pinshot_core::PhotoExportFormat::Jpeg, "jpg")
        } else {
            (pinshot_core::PhotoExportFormat::Png, "png")
        };
        let quality = request.quality.unwrap_or(95).clamp(60, 100);
        let raw_prefix = request
            .file_prefix
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&default_stem);
        let clean_prefix = pinshot_core::sanitize_filename_segment(raw_prefix);
        let prefix = if clean_prefix.is_empty() {
            "page".to_string()
        } else {
            clean_prefix
        };

        let mut cut_ys = Vec::with_capacity(pages.len());
        let mut saved_paths = Vec::with_capacity(pages.len());
        let mut preview_tiles = Vec::with_capacity(pages.len());

        for page in &pages {
            cut_ys.push(page.end_y);
            let fname = format!("{prefix}_p{:02}.{ext}", page.page_index_1based);
            let out_path = resolve_unique_file_path(&safe_dir, &fname);
            let encoded =
                encode_photo_bytes(&page.frame, export_fmt, quality).map_err(|e| e.to_string())?;
            fs::write(&out_path, &encoded).map_err(|e| format!("保存长图分页文件失败: {e}"))?;
            saved_paths.push(out_path.to_string_lossy().into_owned());

            let thumb_edge = 260u32;
            let preview_frame = if page.frame.width > thumb_edge || page.frame.height > thumb_edge {
                let s = f64::from(thumb_edge) / f64::from(page.frame.width.max(page.frame.height));
                resize_rgba_bilinear_platform(
                    &page.frame,
                    ((f64::from(page.frame.width) * s).round() as u32).max(1),
                    ((f64::from(page.frame.height) * s).round() as u32).max(1),
                )
            } else {
                page.frame.clone()
            };
            let prev_jpg =
                encode_photo_bytes(&preview_frame, pinshot_core::PhotoExportFormat::Jpeg, 86)
                    .map_err(|e| e.to_string())?;
            preview_tiles.push(format!(
                "data:image/jpeg;base64,{}",
                BASE64_STD.encode(&prev_jpg)
            ));
        }

        Ok::<SliceLongImagePagesResult, String>(SliceLongImagePagesResult {
            target_dir: safe_dir.to_string_lossy().into_owned(),
            aspect_preset: request.aspect_preset,
            page_count: pages.len() as u32,
            cut_ys,
            saved_paths,
            preview_tiles,
        })
    })
    .await
    .map_err(|e| format!("执行长图智能防切字分页失败: {e}"))?
}

#[tauri::command]
pub async fn export_photo_cad_vector(
    state: State<'_, AppState>,
    request: ExportCadVectorRequest,
) -> Result<ExportCadVectorResult, String> {
    let app_data_dir = state.app_data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let pb = validate_local_pro_photo_path(&request.file_path)?;
        let ext = pb
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        if !matches!(ext.as_str(), "dxf" | "dwg") {
            return Err("仅支持从 .dxf 或 .dwg 图纸导出矢量文件".to_string());
        }
        let is_pdf = request.output_format.trim().eq_ignore_ascii_case("pdf");
        let allowed_exts: &[&str] = if is_pdf { &["pdf"] } else { &["svg"] };
        let safe_target = crate::state::validate_export_target_path(
            &request.target_path,
            allowed_exts,
            &app_data_dir,
        )?;
        let scene = parse_cad_vector_scene_v17_file(&pb).map_err(|e| e.to_string())?;
        let light_paper = request.light_paper.unwrap_or(true);

        let payload: Vec<u8> = if is_pdf {
            export_cad_to_vector_pdf_v18(
                &scene,
                request.active_layout.as_deref(),
                request.visible_layers.as_deref(),
                light_paper,
            )
            .map_err(|e| e.to_string())?
        } else {
            export_cad_to_svg_v18(
                &scene,
                request.active_layout.as_deref(),
                request.visible_layers.as_deref(),
                light_paper,
            )
            .map_err(|e| e.to_string())?
            .into_bytes()
        };

        if let Some(parent) = safe_target.parent().filter(|p| !p.as_os_str().is_empty()) {
            let _ = fs::create_dir_all(parent);
        }
        let bytes_written = payload.len() as u64;
        fs::write(&safe_target, &payload).map_err(|e| format!("保存 CAD 矢量导出文件失败: {e}"))?;

        Ok::<ExportCadVectorResult, String>(ExportCadVectorResult {
            saved_path: safe_target.to_string_lossy().into_owned(),
            format: if is_pdf { "PDF" } else { "SVG" }.to_string(),
            bytes_written,
        })
    })
    .await
    .map_err(|e| format!("导出 CAD 无损矢量图失败: {e}"))?
}
