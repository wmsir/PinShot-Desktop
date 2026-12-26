use crate::commands::capture::{
    decode_binary_image_payload, extract_raw_ipc_bytes, parse_framed_binary_payload,
};
use crate::state::AppState;
use base64::{engine::general_purpose::STANDARD as BASE64_STD, Engine as _};
use pinshot_core::{is_safe_http_url, RectArea, APP_VERSION};
use pinshot_platform::ai_vision::{
    compute_hair_level_alpha_matte_rgba, enhance_super_resolution_rgba,
    exemplar_inpaint_region_rgba, inspect_vision_packs, install_vision_pack_from_file,
    install_vision_pack_from_file_verified, install_vision_runtime_from_bytes, is_valid_sha256_hex,
    restore_and_colorize_old_photo_rgba, save_manifest_size_hints, uninstall_vision_pack,
    verify_ort_runtime_lib, vision_models_dir, VisionManifestPackEntry, VisionManifestRuntimeEntry,
    VisionPackId, VisionPackStatus, VisionPacksManifest, DEFAULT_VISION_MANIFEST_URL,
    MAX_VISION_PACK_BYTES, MAX_VISION_RUNTIME_BYTES,
};
use pinshot_platform::{
    current_ocr_platform_pack_key, encode_rgba_png_fast, RgbaFrame, DEFAULT_PPOCR_MANIFEST_URL,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, State};

static ACTIVE_VISION_DOWNLOADS: OnceLock<Mutex<HashSet<VisionPackId>>> = OnceLock::new();
static RUNTIME_PROVISION_LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FallbackOcrPackEntry {
    url: String,
    #[serde(default)]
    sha256: String,
    #[serde(default, alias = "sizeBytes", alias = "size_bytes")]
    bytes: u64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FallbackOcrManifest {
    #[serde(default, alias = "packs")]
    platforms: HashMap<String, FallbackOcrPackEntry>,
}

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

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct PhotoAiRestoreOldPhotoMeta {
    pub pixel_format: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub frame_id: Option<String>,
    pub remove_scratches: Option<bool>,
    pub colorize: Option<bool>,
    pub warmth: Option<f32>,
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

fn validate_safe_https_url(url: &str) -> bool {
    is_safe_http_url(url) && url.starts_with("https://")
}

async fn fetch_vision_manifest(
    client: &reqwest::Client,
    manifest_url: &str,
) -> Option<VisionPacksManifest> {
    if !validate_safe_https_url(manifest_url) {
        return None;
    }
    let resp = client.get(manifest_url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    resp.json::<VisionPacksManifest>().await.ok()
}

async fn resolve_runtime_download_entry(
    client: &reqwest::Client,
    manifest: Option<&VisionPacksManifest>,
    platform_key: &str,
) -> Result<VisionManifestRuntimeEntry, String> {
    if let Some(entry) = manifest.and_then(|m| m.runtimes.get(platform_key)) {
        if validate_safe_https_url(&entry.url) && is_valid_sha256_hex(&entry.sha256) {
            return Ok(entry.clone());
        }
    }

    // Fallback: reuse the verified platform archive from pinshot-ocr manifest
    let resp = client
        .get(DEFAULT_PPOCR_MANIFEST_URL)
        .send()
        .await
        .map_err(|_| "获取离线加速组件清单失败，请检查网络连接后重试".to_string())?;
    if !resp.status().is_success() {
        return Err(format!(
            "获取离线加速组件清单失败（状态码 {}），请稍后重试",
            resp.status().as_u16()
        ));
    }
    let ocr_manifest = resp
        .json::<FallbackOcrManifest>()
        .await
        .map_err(|_| "解析离线加速组件清单失败，请稍后重试".to_string())?;
    let entry = ocr_manifest
        .platforms
        .get(platform_key)
        .ok_or_else(|| "当前系统暂未提供预编译的离线加速组件".to_string())?;
    if !validate_safe_https_url(&entry.url) || !is_valid_sha256_hex(&entry.sha256) {
        return Err("离线加速组件清单校验异常，已拒绝下载".to_string());
    }
    Ok(VisionManifestRuntimeEntry {
        file_name: String::new(),
        url: entry.url.clone(),
        size_bytes: entry.bytes,
        size_label: String::new(),
        sha256: entry.sha256.clone(),
        runtime_lib: String::new(),
        runtime_lib_sha256: String::new(),
        runtime_lib_bytes: 0,
    })
}

fn resolve_vision_platform_pack_key() -> &'static str {
    let key = current_ocr_platform_pack_key();
    if key != "unsupported" {
        return key;
    }
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        "linux-x64"
    }
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    {
        "linux-arm64"
    }
    #[cfg(not(any(
        all(target_os = "linux", target_arch = "x86_64"),
        all(target_os = "linux", target_arch = "aarch64")
    )))]
    {
        "unsupported"
    }
}

async fn ensure_vision_runtime_provisioned(
    app: &AppHandle,
    client: &reqwest::Client,
    app_data_dir: &Path,
    pack: VisionPackId,
    manifest: Option<&VisionPacksManifest>,
) -> Result<bool, String> {
    let check_dir = app_data_dir.to_path_buf();
    let already_ready = tauri::async_runtime::spawn_blocking(move || {
        verify_ort_runtime_lib(&check_dir).is_some()
    })
    .await
    .map_err(|e| format!("检查离线加速组件状态异常: {e}"))?;
    if already_ready {
        return Ok(false);
    }

    let lock = RUNTIME_PROVISION_LOCK.get_or_init(|| tokio::sync::Mutex::new(()));
    let _rt_guard = lock.lock().await;

    // Re-check after acquiring lock in case another concurrent pack download just finished it.
    let recheck_dir = app_data_dir.to_path_buf();
    let now_ready = tauri::async_runtime::spawn_blocking(move || {
        verify_ort_runtime_lib(&recheck_dir).is_some()
    })
    .await
    .map_err(|e| format!("复检离线加速组件状态异常: {e}"))?;
    if now_ready {
        return Ok(false);
    }

    let platform_key = resolve_vision_platform_pack_key();
    if platform_key == "unsupported" {
        return Err("当前系统暂不支持离线加速组件，您仍可正常使用内置极速处理".to_string());
    }

    let entry = resolve_runtime_download_entry(client, manifest, platform_key).await?;
    if entry.size_bytes > MAX_VISION_RUNTIME_BYTES {
        return Err("离线加速组件体积超出安全上限，已中止下载".to_string());
    }

    emit_pack_progress(
        app,
        pack,
        "runtime",
        0,
        entry.size_bytes,
        6.0,
        "首次下载正在自动配置本机离线加速组件…",
    );

    let mut resp = client
        .get(&entry.url)
        .send()
        .await
        .map_err(|_| "下载离线加速组件失败，请检查网络连接后重试".to_string())?;
    if !resp.status().is_success() {
        return Err(format!(
            "下载离线加速组件失败（状态码 {}），请稍后重试",
            resp.status().as_u16()
        ));
    }

    let total_bytes = resp.content_length().unwrap_or(entry.size_bytes);
    if total_bytes > MAX_VISION_RUNTIME_BYTES {
        return Err("离线加速组件体积超出安全上限，已中止下载".to_string());
    }

    let mut payload = Vec::with_capacity(usize::try_from(total_bytes).unwrap_or(0));
    let mut last_emit = Instant::now();
    let mut last_bytes = 0u64;

    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|_| "下载离线加速组件时网络中断，请稍后重试".to_string())?
    {
        if (payload.len() as u64).saturating_add(chunk.len() as u64) > MAX_VISION_RUNTIME_BYTES {
            return Err("离线加速组件体积超出安全上限，已中止保存".to_string());
        }
        payload.extend_from_slice(&chunk);
        let downloaded = payload.len() as u64;
        if downloaded.saturating_sub(last_bytes) >= 96 * 1024
            || last_emit.elapsed() >= Duration::from_millis(160)
        {
            let ratio = if total_bytes > 0 {
                (downloaded as f64 / total_bytes as f64).clamp(0.0, 1.0)
            } else {
                0.5
            };
            let pct = 6.0 + ratio * 30.0;
            let dl_mb = downloaded as f64 / (1024.0 * 1024.0);
            let tot_mb = total_bytes.max(downloaded) as f64 / (1024.0 * 1024.0);
            emit_pack_progress(
                app,
                pack,
                "runtime",
                downloaded,
                total_bytes,
                pct,
                format!("正在配置离线加速组件 {dl_mb:.1} / {tot_mb:.1} MB…"),
            );
            last_bytes = downloaded;
            last_emit = Instant::now();
        }
    }

    emit_pack_progress(
        app,
        pack,
        "runtime",
        payload.len() as u64,
        total_bytes.max(payload.len() as u64),
        38.0,
        "正在校验并启用离线加速组件…",
    );

    let install_dir = app_data_dir.to_path_buf();
    let exp_archive_sha = entry.sha256.clone();
    let exp_lib_sha = entry.runtime_lib_sha256.clone();
    tauri::async_runtime::spawn_blocking(move || {
        install_vision_runtime_from_bytes(
            &install_dir,
            &payload,
            Some(exp_archive_sha.as_str()),
            if exp_lib_sha.trim().is_empty() {
                None
            } else {
                Some(exp_lib_sha.as_str())
            },
        )
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("安装离线加速组件线程异常: {e}"))??;

    Ok(true)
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

    let custom_base = mirror_base_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.trim_end_matches('/').to_string());
    if let Some(ref base) = custom_base {
        let probe_url = format!("{base}/{}", pack.file_name());
        if !validate_safe_https_url(&probe_url) {
            return Err("备用下载地址不安全，请使用官方下载地址或导入本地增强包".to_string());
        }
    }

    emit_pack_progress(
        &app,
        pack,
        "manifest",
        0,
        0,
        2.0,
        format!("正在获取「{}」下载清单…", pack.display_name()),
    );

    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(240))
        .user_agent(format!("PinShot-Desktop/{APP_VERSION}"))
        .build()
        .map_err(|e| format!("初始化下载服务失败: {e}"))?;

    let manifest_url = custom_base
        .as_ref()
        .map(|b| format!("{b}/manifest.json"))
        .unwrap_or_else(|| DEFAULT_VISION_MANIFEST_URL.to_string());
    let manifest = fetch_vision_manifest(&client, &manifest_url).await;

    if let Some(ref m) = manifest {
        let hint_dir = app_data_dir.clone();
        let m_clone = m.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || {
            save_manifest_size_hints(&hint_dir, &m_clone);
        })
        .await;
    }

    // Zero-config step: automatically provision & SHA-256 verify platform runtime lib on first click.
    let downloaded_runtime = match ensure_vision_runtime_provisioned(
        &app,
        &client,
        &app_data_dir,
        pack,
        manifest.as_ref(),
    )
    .await
    {
        Ok(did_dl) => did_dl,
        Err(err) => {
            emit_pack_progress(&app, pack, "error", 0, 0, 0.0, &err);
            return Err(err);
        }
    };

    let manifest_pack: Option<&VisionManifestPackEntry> =
        manifest.as_ref().and_then(|m| m.packs.get(pack.as_str()));

    let (url, manifest_size, expected_sha) = if let Some(entry) = manifest_pack {
        if !validate_safe_https_url(&entry.url) {
            let msg = "远端增强包下载地址不安全，已拒绝下载".to_string();
            emit_pack_progress(&app, pack, "error", 0, 0, 0.0, &msg);
            return Err(msg);
        }
        let sha = entry.sha256.trim().to_string();
        if !sha.is_empty() && !is_valid_sha256_hex(&sha) {
            let msg = "远端增强包清单缺少有效校验指纹，已拒绝下载".to_string();
            emit_pack_progress(&app, pack, "error", 0, 0, 0.0, &msg);
            return Err(msg);
        }
        (
            entry.url.clone(),
            entry.size_bytes,
            if sha.is_empty() { None } else { Some(sha) },
        )
    } else {
        let direct_url = custom_base
            .as_ref()
            .map(|b| format!("{b}/{}", pack.file_name()))
            .unwrap_or_else(|| pack.default_download_url());
        (direct_url, 0u64, None)
    };

    let base_pct = if downloaded_runtime { 42.0 } else { 5.0 };
    let span_pct = 92.0 - base_pct;

    emit_pack_progress(
        &app,
        pack,
        "downloading",
        0,
        manifest_size,
        base_pct,
        format!("正在连接下载「{}」…", pack.display_name()),
    );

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

    let total_bytes = resp.content_length().unwrap_or(manifest_size);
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
                        base_pct
                            + ((downloaded as f64 / total_bytes as f64).clamp(0.0, 1.0)) * span_pct
                    } else {
                        base_pct + span_pct * 0.5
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
        95.0,
        format!("正在校验并启用「{}」…", pack.display_name()),
    );

    let install_res = tauri::async_runtime::spawn_blocking(move || {
        let install_out = install_vision_pack_from_file_verified(
            &app_data_dir,
            pack,
            &part_path,
            expected_sha.as_deref(),
        )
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
        format!("「{}」已安装就绪，可立即离线使用", pack.display_name()),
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

#[tauri::command]
pub async fn photo_ai_restore_old_photo(
    state: State<'_, AppState>,
    request: tauri::ipc::Request<'_>,
) -> Result<PhotoAiProcessResult, String> {
    let raw_bytes = extract_raw_ipc_bytes(request)?;
    let (meta_bytes, payload_bytes) = parse_framed_binary_payload(&raw_bytes)?;
    let meta: PhotoAiRestoreOldPhotoMeta = if meta_bytes.is_empty() {
        PhotoAiRestoreOldPhotoMeta::default()
    } else {
        serde_json::from_slice(meta_bytes)
            .map_err(|e| format!("解析老照片修复参数失败: {e}"))?
    };

    let source_frame = resolve_source_frame(
        &state,
        payload_bytes,
        meta.pixel_format.as_deref(),
        meta.width,
        meta.height,
        meta.frame_id.as_deref(),
    )?;
    let remove_scratches = meta.remove_scratches.unwrap_or(true);
    let colorize = meta.colorize.unwrap_or(true);
    let warmth = meta.warmth.unwrap_or(0.25);
    let app_data_dir: PathBuf = state.app_data_dir.clone();
    let frames_store = Arc::clone(&state.frames);

    tauri::async_runtime::spawn_blocking(move || {
        let started = Instant::now();
        let (out_frame, used_ai) = restore_and_colorize_old_photo_rgba(
            &app_data_dir,
            &source_frame,
            remove_scratches,
            colorize,
            warmth,
        )
        .map_err(|e| format!("老照片修复与上色失败: {e}"))?;
        let elapsed_ms = started.elapsed().as_millis() as u64;
        let mode_label = if used_ai {
            "老照片上色增强包"
        } else {
            "内置修复上色引擎"
        };
        store_and_encode_result(
            &frames_store,
            out_frame,
            "photo_ai_old_restore",
            used_ai,
            elapsed_ms,
            mode_label,
        )
    })
    .await
    .map_err(|e| format!("老照片修复线程异常: {e}"))?
}
