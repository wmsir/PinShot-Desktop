use crate::commands::capture::{
    decode_binary_image_payload, extract_raw_ipc_bytes, parse_framed_binary_payload,
};
use crate::state::AppState;
use base64::{engine::general_purpose::STANDARD as BASE64_STD, Engine as _};
use pinshot_core::{is_safe_http_url, RectArea, APP_VERSION};
use pinshot_platform::ai_vision::{
    compute_hair_level_alpha_matte_rgba, enhance_super_resolution_rgba,
    exemplar_inpaint_region_rgba, inspect_vision_packs, install_vision_pack_from_file,
    uninstall_vision_pack, vision_models_dir, VisionPackId, VisionPackStatus,
    MAX_VISION_PACK_BYTES,
};
use pinshot_platform::{encode_rgba_png_fast, RgbaFrame};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, State};

static ACTIVE_VISION_DOWNLOADS: OnceLock<Mutex<HashSet<VisionPackId>>> = OnceLock::new();

struct VisionDownloadGuard {
    pack_id: VisionPackId,
}

impl VisionDownloadGuard {
    fn try_acquire(pack_id: VisionPackId) -> Result<Self, String> {
        let set = ACTIVE_VISION_DOWNLOADS.get_or_init(|| Mutex::new(HashSet::new()));
        let mut guard = set
            .lock()
            .map_err(|_| "增强包下载状态锁异常，请重试".to_string())?;
        if !guard.insert(pack_id) {
            return Err(format!("「{}」正在下载中，请稍候…", pack_id.display_name()));
        }
        Ok(Self { pack_id })
    }
}

impl Drop for VisionDownloadGuard {
    fn drop(&mut self) {
        if let Some(set) = ACTIVE_VISION_DOWNLOADS.get() {
            if let Ok(mut guard) = set.lock() {
                guard.remove(&self.pack_id);
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VisionPackDownloadProgress {
    pub pack_id: VisionPackId,
    pub stage: String,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub percent: u8,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhotoAiProcessResult {
    pub frame_id: String,
    pub png_data_url: String,
    pub width: u32,
    pub height: u32,
    pub used_ai_pack: bool,
    pub elapsed_ms: u64,
    pub mode_label: String,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct PhotoAiSuperResMeta {
    pub pixel_format: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub frame_id: Option<String>,
    pub scale: Option<u32>,
    pub sharpen_amount: Option<f32>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct PhotoAiCutoutMeta {
    pub pixel_format: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub frame_id: Option<String>,
    pub feather_px: Option<f32>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct PhotoAiInpaintMeta {
    pub pixel_format: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub frame_id: Option<String>,
    pub rect: RectArea,
}

fn parse_pack_id(raw: &str) -> Result<VisionPackId, String> {
    VisionPackId::parse(raw).ok_or_else(|| format!("未知的视觉增强包标识：{raw}"))
}

fn emit_pack_progress(
    app: &AppHandle,
    pack_id: VisionPackId,
    stage: &str,
    downloaded_bytes: u64,
    total_bytes: u64,
    percent: f64,
    message: impl Into<String>,
) {
    let _ = app.emit(
        "vision-pack-progress",
        VisionPackDownloadProgress {
            pack_id,
            stage: stage.to_string(),
            downloaded_bytes,
            total_bytes,
            percent: percent.round().clamp(0.0, 100.0) as u8,
            message: message.into(),
        },
    );
}

fn resolve_source_frame(
    state: &AppState,
    payload: &[u8],
    pixel_format: Option<&str>,
    width: Option<u32>,
    height: Option<u32>,
    frame_id: Option<&str>,
) -> Result<RgbaFrame, String> {
    if !payload.is_empty() {
        return decode_binary_image_payload(payload, pixel_format, width, height);
    }
    if let Some(fid) = frame_id.map(str::trim).filter(|s| !s.is_empty()) {
        return state
            .load_frame_or_history(fid)
            .map(|arc| (*arc).clone())
            .ok_or_else(|| "未找到对应的图像画面，请重新载入图片后再试".to_string());
    }
    Err("缺少待处理的图像数据".to_string())
}

fn store_and_encode_result(
    frames_store: &Arc<Mutex<crate::state::PixelFrameStore>>,
    frame: RgbaFrame,
    prefix: &str,
    used_ai_pack: bool,
    elapsed_ms: u64,
    mode_label: &str,
) -> Result<PhotoAiProcessResult, String> {
    let width = frame.width;
    let height = frame.height;
    let png_bytes = encode_rgba_png_fast(&frame)
        .map_err(|e| format!("生成处理结果图像失败: {e}"))?;
    let png_data_url = format!("data:image/png;base64,{}", BASE64_STD.encode(&png_bytes));
    let frame_id = frames_store
        .lock()
        .map_err(|_| "图像缓存锁异常".to_string())?
        .insert(frame, prefix);
    Ok(PhotoAiProcessResult {
        frame_id,
        png_data_url,
        width,
        height,
        used_ai_pack,
        elapsed_ms,
        mode_label: mode_label.to_string(),
    })
}

#[tauri::command]
pub async fn get_vision_ai_packs(
    state: State<'_, AppState>,
) -> Result<Vec<VisionPackStatus>, String> {
    let app_data_dir = state.app_data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || inspect_vision_packs(&app_data_dir))
        .await
        .map_err(|e| format!("读取离线增强包状态失败: {e}"))
}

#[tauri::command]
pub async fn download_vision_ai_pack(
    app: AppHandle,
    state: State<'_, AppState>,
    pack_id: String,
    mirror_base_url: Option<String>,
) -> Result<VisionPackStatus, String> {
    let pack = parse_pack_id(&pack_id)?;
    let _guard = VisionDownloadGuard::try_acquire(pack)?;
    let app_data_dir = state.app_data_dir.clone();

    let url = if let Some(base) = mirror_base_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let cleaned = base.trim_end_matches('/');
        let candidate = format!("{cleaned}/{}", pack.file_name());
        if !is_safe_http_url(&candidate) || !candidate.starts_with("https://") {
            return Err("备用下载地址不安全，请使用官方下载地址或导入本地增强包".to_string());
        }
        candidate
    } else {
        pack.default_download_url()
    };

    emit_pack_progress(
        &app,
        pack,
        "connecting",
        0,
        0,
        3.0,
        format!("正在连接下载「{}」…", pack.display_name()),
    );

    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(240))
        .user_agent(format!("PinShot-Desktop/{APP_VERSION}"))
        .build()
        .map_err(|e| format!("初始化下载服务失败: {e}"))?;

    let mut resp = match client.get(&url).send().await {
        Ok(r) => r,
        Err(_) => {
            let msg = format!(
                "当前无法连接在线增强包服务器，您可先直接使用内置实时增强效果，或稍后重试 / 导入本地「{}」",
                pack.display_name()
            );
            emit_pack_progress(&app, pack, "error", 0, 0, 0.0, &msg);
            return Err(msg);
        }
    };

    if !resp.status().is_success() {
        let msg = format!(
            "「{}」在线增强包暂不可用（状态码 {}），您可先直接使用内置极速引擎，或点击「导入本地包」",
            pack.display_name(),
            resp.status().as_u16()
        );
        emit_pack_progress(&app, pack, "error", 0, 0, 0.0, &msg);
        return Err(msg);
    }

    let total_bytes = resp.content_length().unwrap_or(0);
    if total_bytes > MAX_VISION_PACK_BYTES {
        let msg = "远端增强包体积超出安全上限，已中止下载".to_string();
        emit_pack_progress(&app, pack, "error", 0, total_bytes, 0.0, &msg);
        return Err(msg);
    }

    let models_dir = vision_models_dir(&app_data_dir);
    fs::create_dir_all(&models_dir)
        .map_err(|e| format!("创建增强包存储目录失败: {e}"))?;
    let part_path = models_dir.join(format!(
        ".dl_{}_{}.part",
        pack.as_str(),
        uuid::Uuid::new_v4().simple()
    ));

    let mut part_file = File::create(&part_path)
        .map_err(|e| format!("创建增强包临时下载文件失败: {e}"))?;

    let mut downloaded = 0u64;
    let mut last_emit = Instant::now();
    let mut last_bytes = 0u64;

    loop {
        match resp.chunk().await {
            Ok(Some(chunk)) => {
                downloaded = downloaded.saturating_add(chunk.len() as u64);
                if downloaded > MAX_VISION_PACK_BYTES {
                    drop(part_file);
                    let _ = fs::remove_file(&part_path);
                    let msg = "下载体积超过安全上限，已中止保存".to_string();
                    emit_pack_progress(&app, pack, "error", downloaded, total_bytes, 0.0, &msg);
                    return Err(msg);
                }
                if let Err(write_err) = part_file.write_all(&chunk) {
                    drop(part_file);
                    let _ = fs::remove_file(&part_path);
                    return Err(format!("写入下载临时文件失败: {write_err}"));
                }
                if downloaded.saturating_sub(last_bytes) >= 96 * 1024
                    || last_emit.elapsed() >= Duration::from_millis(160)
                {
                    let pct = if total_bytes > 0 {
                        5.0 + ((downloaded as f64 / total_bytes as f64).clamp(0.0, 1.0)) * 87.0
                    } else {
                        48.0
                    };
                    let dl_mb = downloaded as f64 / (1024.0 * 1024.0);
                    let tot_mb = total_bytes.max(downloaded) as f64 / (1024.0 * 1024.0);
                    emit_pack_progress(
                        &app,
                        pack,
                        "downloading",
                        downloaded,
                        total_bytes,
                        pct,
                        format!("正在下载「{}」{dl_mb:.1} / {tot_mb:.1} MB…", pack.display_name()),
                    );
                    last_bytes = downloaded;
                    last_emit = Instant::now();
                }
            }
            Ok(None) => break,
            Err(_) => {
                drop(part_file);
                let _ = fs::remove_file(&part_path);
                let msg = format!(
                    "下载「{}」时网络连接中断，请检查网络后重试（内置实时引擎仍可离线使用）",
                    pack.display_name()
                );
                emit_pack_progress(&app, pack, "error", downloaded, total_bytes, 0.0, &msg);
                return Err(msg);
            }
        }
    }

    if let Err(flush_err) = part_file.flush() {
        drop(part_file);
        let _ = fs::remove_file(&part_path);
        return Err(format!("完成下载写入失败: {flush_err}"));
    }
    drop(part_file);

    emit_pack_progress(
        &app,
        pack,
        "installing",
        downloaded,
        total_bytes.max(downloaded),
        94.0,
        format!("正在校验并启用「{}」…", pack.display_name()),
    );

    let install_res = tauri::async_runtime::spawn_blocking(move || {
        let install_out = install_vision_pack_from_file(&app_data_dir, pack, &part_path)
            .map_err(|e| e.to_string());
        let _ = fs::remove_file(&part_path);
        let status = install_out?;
        let all_packs = inspect_vision_packs(&app_data_dir);
        Ok::<(VisionPackStatus, Vec<VisionPackStatus>), String>((status, all_packs))
    })
    .await
    .map_err(|e| format!("安装增强包线程异常: {e}"))?;

    let (status, all_packs) = match install_res {
        Ok(pair) => pair,
        Err(err) => {
            emit_pack_progress(&app, pack, "error", downloaded, total_bytes, 0.0, &err);
            return Err(err);
        }
    };

    emit_pack_progress(
        &app,
        pack,
        "done",
        downloaded,
        total_bytes.max(downloaded),
        100.0,
        format!("「{}」已安装完成，可立即离线使用", pack.display_name()),
    );
    let _ = app.emit("vision-packs-updated", all_packs);
    Ok(status)
}

#[tauri::command]
pub async fn import_vision_ai_pack_file(
    app: AppHandle,
    state: State<'_, AppState>,
    pack_id: String,
    local_path: String,
) -> Result<VisionPackStatus, String> {
    let pack = parse_pack_id(&pack_id)?;
    let trimmed = local_path.trim().to_string();
    if trimmed.is_empty() {
        return Err("请选择本地视觉增强包文件".to_string());
    }
    let app_data_dir = state.app_data_dir.clone();
    let (status, all_packs) = tauri::async_runtime::spawn_blocking(move || {
        let st = install_vision_pack_from_file(&app_data_dir, pack, Path::new(&trimmed))
            .map_err(|e| e.to_string())?;
        let all = inspect_vision_packs(&app_data_dir);
        Ok::<(VisionPackStatus, Vec<VisionPackStatus>), String>((st, all))
    })
    .await
    .map_err(|e| format!("导入本地增强包线程异常: {e}"))??;

    let _ = app.emit("vision-packs-updated", all_packs);
    Ok(status)
}

#[tauri::command]
pub async fn uninstall_vision_ai_pack(
    app: AppHandle,
    state: State<'_, AppState>,
    pack_id: String,
) -> Result<VisionPackStatus, String> {
    let pack = parse_pack_id(&pack_id)?;
    let app_data_dir = state.app_data_dir.clone();
    let (status, all_packs) = tauri::async_runtime::spawn_blocking(move || {
        let st = uninstall_vision_pack(&app_data_dir, pack).map_err(|e| e.to_string())?;
        let all = inspect_vision_packs(&app_data_dir);
        Ok::<(VisionPackStatus, Vec<VisionPackStatus>), String>((st, all))
    })
    .await
    .map_err(|e| format!("卸载增强包线程异常: {e}"))??;

    let _ = app.emit("vision-packs-updated", all_packs);
    Ok(status)
}

#[tauri::command]
pub async fn photo_ai_super_res(
    state: State<'_, AppState>,
    request: tauri::ipc::Request<'_>,
) -> Result<PhotoAiProcessResult, String> {
    let raw_bytes = extract_raw_ipc_bytes(request)?;
    let (meta_bytes, payload_bytes) = parse_framed_binary_payload(&raw_bytes)?;
    let meta: PhotoAiSuperResMeta = if meta_bytes.is_empty() {
        PhotoAiSuperResMeta::default()
    } else {
        serde_json::from_slice(meta_bytes)
            .map_err(|e| format!("解析画质增强参数失败: {e}"))?
    };

    let source_frame = resolve_source_frame(
        &state,
        payload_bytes,
        meta.pixel_format.as_deref(),
        meta.width,
        meta.height,
        meta.frame_id.as_deref(),
    )?;
    let scale = meta.scale.unwrap_or(2).clamp(1, 4);
    let sharpen = meta.sharpen_amount.unwrap_or(0.35).clamp(0.0, 1.5);
    let app_data_dir: PathBuf = state.app_data_dir.clone();
    let frames_store = Arc::clone(&state.frames);

    tauri::async_runtime::spawn_blocking(move || {
        let started = Instant::now();
        let (out_frame, used_ai) =
            enhance_super_resolution_rgba(&app_data_dir, &source_frame, scale, sharpen)
                .map_err(|e| format!("画质超清增强失败: {e}"))?;
        let elapsed_ms = started.elapsed().as_millis() as u64;
        let mode_label = if used_ai {
            "高清增强包加速"
        } else {
            "内置极速引擎"
        };
        store_and_encode_result(
            &frames_store,
            out_frame,
            "photo_ai_sr",
            used_ai,
            elapsed_ms,
            mode_label,
        )
    })
    .await
    .map_err(|e| format!("画质增强线程异常: {e}"))?
}

#[tauri::command]
pub async fn photo_ai_smart_cutout(
    state: State<'_, AppState>,
    request: tauri::ipc::Request<'_>,
) -> Result<PhotoAiProcessResult, String> {
    let raw_bytes = extract_raw_ipc_bytes(request)?;
    let (meta_bytes, payload_bytes) = parse_framed_binary_payload(&raw_bytes)?;
    let meta: PhotoAiCutoutMeta = if meta_bytes.is_empty() {
        PhotoAiCutoutMeta::default()
    } else {
        serde_json::from_slice(meta_bytes)
            .map_err(|e| format!("解析智能抠图参数失败: {e}"))?
    };

    let source_frame = resolve_source_frame(
        &state,
        payload_bytes,
        meta.pixel_format.as_deref(),
        meta.width,
        meta.height,
        meta.frame_id.as_deref(),
    )?;
    let feather_px = meta.feather_px.unwrap_or(2.0).clamp(0.0, 16.0);
    let app_data_dir: PathBuf = state.app_data_dir.clone();
    let frames_store = Arc::clone(&state.frames);

    tauri::async_runtime::spawn_blocking(move || {
        let started = Instant::now();
        let (out_frame, used_ai) =
            compute_hair_level_alpha_matte_rgba(&app_data_dir, &source_frame, feather_px)
                .map_err(|e| format!("发丝级智能抠图失败: {e}"))?;
        let elapsed_ms = started.elapsed().as_millis() as u64;
        let mode_label = if used_ai {
            "发丝抠图增强包"
        } else {
            "内置发丝引擎"
        };
        store_and_encode_result(
            &frames_store,
            out_frame,
            "photo_ai_cutout",
            used_ai,
            elapsed_ms,
            mode_label,
        )
    })
    .await
    .map_err(|e| format!("智能抠图线程异常: {e}"))?
}

#[tauri::command]
pub async fn photo_ai_smart_inpaint(
    state: State<'_, AppState>,
    request: tauri::ipc::Request<'_>,
) -> Result<PhotoAiProcessResult, String> {
    let raw_bytes = extract_raw_ipc_bytes(request)?;
    let (meta_bytes, payload_bytes) = parse_framed_binary_payload(&raw_bytes)?;
    let meta: PhotoAiInpaintMeta = if meta_bytes.is_empty() {
        PhotoAiInpaintMeta::default()
    } else {
        serde_json::from_slice(meta_bytes)
            .map_err(|e| format!("解析无痕消除参数失败: {e}"))?
    };

    let source_frame = resolve_source_frame(
        &state,
        payload_bytes,
        meta.pixel_format.as_deref(),
        meta.width,
        meta.height,
        meta.frame_id.as_deref(),
    )?;
    let rect = meta.rect;
    let app_data_dir: PathBuf = state.app_data_dir.clone();
    let frames_store = Arc::clone(&state.frames);

    tauri::async_runtime::spawn_blocking(move || {
        let started = Instant::now();
        let (out_frame, used_ai) =
            exemplar_inpaint_region_rgba(&app_data_dir, &source_frame, rect)
                .map_err(|e| format!("复杂背景无痕消除失败: {e}"))?;
        let elapsed_ms = started.elapsed().as_millis() as u64;
        let mode_label = if used_ai {
            "无痕消除增强包"
        } else {
            "内置纹理补全引擎"
        };
        store_and_encode_result(
            &frames_store,
            out_frame,
            "photo_ai_inpaint",
            used_ai,
            elapsed_ms,
            mode_label,
        )
    })
    .await
    .map_err(|e| format!("无痕消除线程异常: {e}"))?
}
