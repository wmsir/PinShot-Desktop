use crate::commands::capture::{
    clamp_rect_to_bounds, decode_binary_image_payload, extract_raw_ipc_bytes,
    open_frame_in_reannotate_overlay_async, parse_framed_binary_payload, save_frame_with_policy,
    BinaryImageMeta, CaptureActionResponse,
};
use crate::commands::pin::create_and_open_pin;
use crate::state::AppState;
use crate::windows;
use base64::{engine::general_purpose::STANDARD as BASE64_STANDARD, Engine as _};
use pinshot_core::{
    decode_qr_from_rgba, detect_pii_in_ocr_blocks, encode_rgba_frames_to_pdf,
    format_export_file_name, is_safe_http_url, match_history_item, normalize_history_title,
    render_beautified_rgba, render_operation_guide_html, render_operation_guide_markdown,
    render_sop_steps_long_rgba, sanitize_filename_segment, stitch_rgba_frames, BatchOcrIndexResult,
    BeautifyConfig, CaptureHistoryItem, CaptureHistoryKind, CaptureSessionData,
    GuideStepRenderInput, HistoryExportResult, HistorySearchHit, ImageUploadProvider,
    MultiStitchOptions, OcrEngineDownloadProgress, OcrEngineMode, OcrEngineStatus, OcrResultData,
    OperationGuideFormat, OperationGuideRequest, OperationGuideResult, PdfExportOptions,
    PdfPageSizeMode, PiiMatchItem, PinWindowMeta, ProFeatureKey, QrScanResultData, RectArea,
    SopLongImageStep, APP_VERSION, MAX_PDF_PAGES,
};
use pinshot_platform::{
    check_permissions, copy_rgba_to_clipboard, copy_text_to_clipboard as platform_copy_text,
    crop_rgba, current_ocr_platform_pack_key, decode_image_bytes, decode_image_file,
    default_ppocr_pack_size_label, encode_rgba_png_fast, inspect_ppocr_install,
    install_ppocr_pack_from_zip_bytes, list_native_ocr_languages, resolve_unique_file_path,
    save_bytes_to_dir, uninstall_ppocr_pack, RgbaFrame, DEFAULT_PPOCR_MANIFEST_URL,
};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;

const MAX_PPOCR_ZIP_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemoteOcrPackEntry {
    url: String,
    #[serde(default)]
    sha256: String,
    #[serde(default, alias = "sizeBytes", alias = "size_bytes")]
    bytes: u64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemoteOcrManifest {
    #[serde(default)]
    version: String,
    #[serde(default, alias = "packs")]
    platforms: HashMap<String, RemoteOcrPackEntry>,
}

struct AtomicFlagResetGuard<'a>(&'a AtomicBool);

impl Drop for AtomicFlagResetGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

fn native_ocr_display_name() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "Windows 原生离线 OCR（0-MB 增强版）"
    }
    #[cfg(target_os = "macos")]
    {
        "macOS Apple Vision 离线 OCR（0-MB 增强版）"
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        "系统离线 OCR"
    }
}

fn resolve_ocr_platform_pack_key() -> &'static str {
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

fn build_ocr_engine_status_sync(state: &AppState) -> OcrEngineStatus {
    let install = inspect_ppocr_install(&state.app_data_dir);
    let native_languages = list_native_ocr_languages();
    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
    let perms = check_permissions();
    OcrEngineStatus {
        active_mode: settings.ocr_engine_mode,
        native_available: perms.native_ocr_available,
        native_engine_label: native_ocr_display_name().to_string(),
        native_languages,
        preferred_language: settings.ocr_preferred_language,
        enhance_preprocessing: settings.ocr_enhance_preprocessing,
        ppocr_installed: install.installed,
        ppocr_version: install.version,
        ppocr_model_dir: install.model_dir.to_string_lossy().into_owned(),
        ppocr_disk_bytes: install.disk_bytes,
        ppocr_pack_size_label: default_ppocr_pack_size_label().to_string(),
        ppocr_manifest_url: DEFAULT_PPOCR_MANIFEST_URL.to_string(),
        platform_pack_key: resolve_ocr_platform_pack_key().to_string(),
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BinaryBeautifyMeta {
    config: BeautifyConfig,
    #[serde(default)]
    pixel_format: Option<String>,
    #[serde(default)]
    width: Option<u32>,
    #[serde(default)]
    height: Option<u32>,
}

async fn check_pro_feature_async(app: &AppHandle, feature: ProFeatureKey) -> Result<bool, String> {
    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        app_bg.state::<AppState>().is_pro_feature_unlocked(feature)
    })
    .await
    .map_err(|e| format!("校验授权状态失败: {e}"))
}

async fn crop_stored_frame_async(
    app: &AppHandle,
    frame_id: String,
    crop_rect: RectArea,
) -> Result<RgbaFrame, String> {
    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let source = st
            .load_frame_or_history(&frame_id)
            .ok_or_else(|| "源图像帧不存在或已释放".to_string())?;
        let safe = clamp_rect_to_bounds(crop_rect, source.width, source.height)
            .ok_or_else(|| "选区超出画面边界，请重新框选".to_string())?;
        crop_rgba(&source, safe).map_err(|e| format!("裁剪选区失败: {e}"))
    })
    .await
    .map_err(|e| format!("裁剪图像线程异常: {e}"))?
}

async fn decode_framed_binary_image_async(raw_bytes: Vec<u8>) -> Result<RgbaFrame, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (meta_bytes, payload_bytes) = parse_framed_binary_payload(&raw_bytes)?;
        let meta: BinaryImageMeta = if meta_bytes.is_empty() {
            BinaryImageMeta::default()
        } else {
            serde_json::from_slice(meta_bytes)
                .map_err(|e| format!("解析二进制图像元数据失败: {e}"))?
        };
        decode_binary_image_payload(
            payload_bytes,
            meta.pixel_format.as_deref(),
            meta.width,
            meta.height,
        )
    })
    .await
    .map_err(|e| format!("解码二进制图像线程异常: {e}"))?
}

pub(crate) async fn finish_ocr_on_frame(
    app: AppHandle,
    state: &AppState,
    frame: RgbaFrame,
) -> Result<OcrResultData, String> {
    let (frame_id, entry) = state
        .frames
        .lock()
        .map_err(|_| "frames lock poisoned".to_string())?
        .insert_and_get_entry(frame.clone(), "ocr");
    tauri::async_runtime::spawn_blocking(move || {
        let _ = entry.encoded_png();
    });

    let fid = frame_id.clone();
    let app_bg = app.clone();
    let ocr_res = tauri::async_runtime::spawn_blocking(move || {
        app_bg
            .state::<AppState>()
            .recognize_frame_ocr(&frame, &fid, None)
    })
    .await
    .map_err(|e| format!("离线 OCR 线程异常: {e}"));
    let result = match ocr_res {
        Ok(Ok(r)) => r,
        Ok(Err(err)) => {
            let _ = state.release_frame_if_unreferenced(&frame_id);
            return Err(err);
        }
        Err(err) => {
            let _ = state.release_frame_if_unreferenced(&frame_id);
            return Err(err);
        }
    };

    let prev_fid = state
        .active_ocr
        .lock()
        .ok()
        .and_then(|mut active| active.replace(result.clone()).map(|o| o.source_frame_id));
    if let Some(old_fid) = prev_fid {
        if old_fid != result.source_frame_id {
            let _ = state.release_frame_if_unreferenced(&old_fid);
        }
    }
    windows::open_ocr_result_window(&app)?;
    let _ = app.emit("ocr-result-updated", true);
    Ok(result)
}

pub(crate) async fn ensure_ocr_pro_or_paywall(
    app: &AppHandle,
    state: &AppState,
    preserve_capture: bool,
    err_msg: &str,
) -> Result<(), String> {
    if check_pro_feature_async(app, ProFeatureKey::OfflineOcr).await? {
        return Ok(());
    }
    let app_pw = app.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        app_pw
            .state::<AppState>()
            .track_paywall_view(Some(ProFeatureKey::OfflineOcr));
    })
    .await;
    if let Ok(mut trig) = state.active_paywall_trigger.lock() {
        *trig = Some(ProFeatureKey::OfflineOcr);
    }
    if preserve_capture {
        if let Ok(mut preserved) = state.active_capture_preserved.lock() {
            *preserved = true;
        }
    }
    let _ = windows::open_paywall_window(app);
    Err(err_msg.to_string())
}

#[tauri::command]
pub async fn run_ocr_on_frame(
    app: AppHandle,
    state: State<'_, AppState>,
    frame_id: String,
) -> Result<OcrResultData, String> {
    ensure_ocr_pro_or_paywall(
        &app,
        &state,
        false,
        "0-MB 原生离线 OCR 识字为 Pro 专业版功能",
    )
    .await?;

    let app_bg = app.clone();
    let fid = frame_id.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let frame = st
            .load_frame_or_history(&fid)
            .ok_or_else(|| "源图像帧不存在或已释放".to_string())?;
        st.recognize_frame_ocr(&frame, &fid, None)
    })
    .await
    .map_err(|e| format!("离线 OCR 线程异常: {e}"))??;

    let prev_fid = state
        .active_ocr
        .lock()
        .ok()
        .and_then(|mut active| active.replace(result.clone()).map(|o| o.source_frame_id));
    if let Some(old_fid) = prev_fid {
        if old_fid != result.source_frame_id {
            let _ = state.release_frame_if_unreferenced(&old_fid);
        }
    }
    windows::open_ocr_result_window(&app)?;
    let _ = app.emit("ocr-result-updated", true);
    Ok(result)
}

#[tauri::command]
pub async fn run_ocr_on_png(
    app: AppHandle,
    state: State<'_, AppState>,
    png_bytes: Vec<u8>,
) -> Result<OcrResultData, String> {
    ensure_ocr_pro_or_paywall(
        &app,
        &state,
        false,
        "0-MB 原生离线 OCR 识字为 Pro 专业版功能",
    )
    .await?;

    let frame = tauri::async_runtime::spawn_blocking(move || {
        decode_image_bytes(&png_bytes).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("解码 PNG 线程异常: {e}"))??;

    finish_ocr_on_frame(app, &state, frame).await
}

#[tauri::command]
pub async fn run_ocr_on_binary(
    app: AppHandle,
    state: State<'_, AppState>,
    request: tauri::ipc::Request<'_>,
) -> Result<OcrResultData, String> {
    let raw_bytes = extract_raw_ipc_bytes(request)?;
    ensure_ocr_pro_or_paywall(
        &app,
        &state,
        false,
        "0-MB 原生离线 OCR 识字为 Pro 专业版功能",
    )
    .await?;

    let frame = decode_framed_binary_image_async(raw_bytes).await?;
    finish_ocr_on_frame(app, &state, frame).await
}

#[tauri::command]
pub fn get_active_ocr_result(state: State<'_, AppState>) -> Result<Option<OcrResultData>, String> {
    let guard = state
        .active_ocr
        .lock()
        .map_err(|_| "active_ocr lock poisoned".to_string())?;
    Ok(guard.clone())
}

#[tauri::command]
pub async fn close_ocr_result_window(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let prev_source_id = state
        .active_ocr
        .lock()
        .ok()
        .and_then(|mut active| active.take().map(|o| o.source_frame_id));
    if let Some(fid) = prev_source_id {
        let _ = state.release_frame_if_unreferenced(&fid);
    }
    windows::close_window_if_open(&app, windows::WINDOW_OCR_RESULT);
    Ok(())
}

/// Re-runs offline OCR on the currently open OCR workbench frame with overridden engine/language/preprocessing
/// options so users can immediately compare or switch between PP-OCRv5 and native OS OCR without re-capturing.
#[tauri::command]
pub async fn rerun_ocr_on_active_frame(
    app: AppHandle,
    state: State<'_, AppState>,
    engine_mode: Option<OcrEngineMode>,
    language: Option<String>,
    enhance_preprocessing: Option<bool>,
) -> Result<OcrResultData, String> {
    ensure_ocr_pro_or_paywall(&app, &state, false, "离线 OCR 识字为 Pro 专业版功能").await?;

    let source_frame_id = state
        .active_ocr
        .lock()
        .map_err(|_| "active_ocr lock poisoned".to_string())?
        .as_ref()
        .map(|r| r.source_frame_id.clone())
        .filter(|id| !id.trim().is_empty())
        .ok_or_else(|| "当前没有可重新识别的图像帧，请重新截图".to_string())?;

    let mut opts = state.default_ocr_options();
    if let Some(m) = engine_mode {
        opts.engine_mode = m;
    }
    if let Some(lang) = language {
        opts.language = lang.trim().to_string();
    }
    if let Some(enh) = enhance_preprocessing {
        opts.enhance_preprocessing = enh;
    }

    let app_bg = app.clone();
    let fid = source_frame_id.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let frame = st
            .load_frame_or_history(&fid)
            .ok_or_else(|| "源图像帧已释放，请重新截图后再识别".to_string())?;
        st.recognize_frame_ocr(&frame, &fid, Some(opts))
    })
    .await
    .map_err(|e| format!("重新识别线程异常: {e}"))??;

    let prev_fid = state
        .active_ocr
        .lock()
        .ok()
        .and_then(|mut active| active.replace(result.clone()).map(|o| o.source_frame_id));
    if let Some(old_fid) = prev_fid {
        if old_fid != result.source_frame_id {
            let _ = state.release_frame_if_unreferenced(&old_fid);
        }
    }
    let _ = app.emit("ocr-result-updated", true);
    Ok(result)
}

/// Spawns a single bounded background OCR worker thread (`pinshot-bg-ocr`) handling both
/// silent clipboard image indexing and post-capture history indexing without spawning unbounded threads.
pub fn spawn_background_ocr_worker(app: AppHandle) {
    let (tx, rx) = std::sync::mpsc::sync_channel::<crate::state::BgOcrJob>(16);
    if let Some(st) = app.try_state::<AppState>() {
        st.set_background_ocr_sender(tx);
    } else {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("pinshot-bg-ocr".to_string())
        .spawn(move || {
            while let Ok(job) = rx.recv() {
                let app_iter = app.clone();
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
                    let Some(st) = app_iter.try_state::<AppState>() else {
                        return;
                    };
                    match job {
                        crate::state::BgOcrJob::Clipboard { entry_id, frame } => {
                            if let Ok(ocr) = st.recognize_frame_ocr(&frame, &entry_id, None) {
                                if !ocr.full_text.trim().is_empty()
                                    && st.update_clipboard_entry_ocr_text(&entry_id, &ocr.full_text)
                                {
                                    let _ = app_iter.emit("clipboard-updated", true);
                                }
                            }
                        }
                        crate::state::BgOcrJob::History { history_id, frame } => {
                            if let Ok(ocr) = st.recognize_frame_ocr(&frame, &history_id, None) {
                                if st.update_history_ocr_text(&history_id, &ocr.full_text) {
                                    let _ = app_iter.emit("history-updated", true);
                                }
                            }
                        }
                    }
                }));
            }
        });
}

#[tauri::command]
pub async fn get_ocr_engine_status(app: AppHandle) -> Result<OcrEngineStatus, String> {
    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        build_ocr_engine_status_sync(&st)
    })
    .await
    .map_err(|e| format!("查询离线 OCR 引擎状态失败: {e}"))
}

fn emit_ocr_progress(
    app: &AppHandle,
    stage: &str,
    downloaded_bytes: u64,
    total_bytes: u64,
    percent: f64,
    message: impl Into<String>,
) {
    let _ = app.emit(
        "ocr-engine-progress",
        OcrEngineDownloadProgress {
            stage: stage.to_string(),
            downloaded_bytes,
            total_bytes,
            percent: percent.round().clamp(0.0, 100.0) as u8,
            message: message.into(),
        },
    );
}

#[tauri::command]
pub async fn download_ppocr_engine(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<OcrEngineStatus, String> {
    let pack_key = resolve_ocr_platform_pack_key();
    if pack_key == "unsupported" {
        return Err(
            "当前系统架构暂未提供预编译的高精度 OCR 引擎包，请继续使用系统原生增强引擎".to_string(),
        );
    }

    if state
        .ppocr_downloading
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err("高精度离线 OCR 引擎正在下载中，请稍候...".to_string());
    }
    let _guard = AtomicFlagResetGuard(&state.ppocr_downloading);

    emit_ocr_progress(
        &app,
        "manifest",
        0,
        0,
        2.0,
        "正在获取高精度离线 OCR 引擎清单...",
    );

    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(240))
        .user_agent(format!("PinShot-Desktop/{APP_VERSION}"))
        .build()
        .map_err(|e| format!("初始化下载客户端失败: {e}"))?;

    let manifest_resp = client
        .get(DEFAULT_PPOCR_MANIFEST_URL)
        .send()
        .await
        .map_err(|e| format!("获取引擎清单失败，请检查网络连接 ({e})"))?;
    if !manifest_resp.status().is_success() {
        return Err(format!(
            "获取引擎清单失败 (HTTP {})，请稍后重试",
            manifest_resp.status()
        ));
    }
    let manifest: RemoteOcrManifest = manifest_resp
        .json()
        .await
        .map_err(|e| format!("解析引擎清单失败: {e}"))?;

    let pack = manifest
        .platforms
        .get(pack_key)
        .ok_or_else(|| format!("远端清单未包含当前平台 ({pack_key}) 的高精度 OCR 引擎包"))?;
    if !is_safe_http_url(&pack.url) || !pack.url.starts_with("https://") {
        return Err("引擎包下载地址不安全，已拒绝下载".to_string());
    }
    if pack.bytes > MAX_PPOCR_ZIP_BYTES {
        return Err("远端引擎包体积超出安全上限，已拒绝下载".to_string());
    }

    emit_ocr_progress(
        &app,
        "downloading",
        0,
        pack.bytes,
        5.0,
        "正在连接下载 PaddleOCR PP-OCRv5 离线引擎...",
    );

    let mut resp = client
        .get(&pack.url)
        .send()
        .await
        .map_err(|e| format!("下载高精度 OCR 引擎包失败 ({e})"))?;
    if !resp.status().is_success() {
        return Err(format!(
            "下载高精度 OCR 引擎包失败 (HTTP {})",
            resp.status()
        ));
    }

    let total_bytes = resp.content_length().unwrap_or(pack.bytes);
    if total_bytes > MAX_PPOCR_ZIP_BYTES {
        return Err("下载文件体积超出 64 MB 安全限制，已中止".to_string());
    }

    let mut zip_bytes = Vec::with_capacity(usize::try_from(total_bytes).unwrap_or(0));
    let mut last_emit = Instant::now();
    let mut last_emitted_bytes = 0u64;

    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("读取下载数据流中断 ({e})"))?
    {
        if (zip_bytes.len() as u64).saturating_add(chunk.len() as u64) > MAX_PPOCR_ZIP_BYTES {
            return Err("下载体积超过 64 MB 上限，已安全中止".to_string());
        }
        zip_bytes.extend_from_slice(&chunk);
        let downloaded = zip_bytes.len() as u64;
        if downloaded.saturating_sub(last_emitted_bytes) >= 128 * 1024
            || last_emit.elapsed() >= Duration::from_millis(160)
        {
            let ratio = if total_bytes > 0 {
                (downloaded as f64 / total_bytes as f64).clamp(0.0, 1.0)
            } else {
                0.5
            };
            let pct = 5.0 + ratio * 83.0;
            let dl_mb = downloaded as f64 / (1024.0 * 1024.0);
            let tot_mb = total_bytes.max(downloaded) as f64 / (1024.0 * 1024.0);
            emit_ocr_progress(
                &app,
                "downloading",
                downloaded,
                total_bytes,
                pct,
                format!("正在下载高精度离线引擎 {dl_mb:.1} / {tot_mb:.1} MB..."),
            );
            last_emitted_bytes = downloaded;
            last_emit = Instant::now();
        }
    }

    let final_len = zip_bytes.len() as u64;
    emit_ocr_progress(
        &app,
        "verifying",
        final_len,
        total_bytes.max(final_len),
        92.0,
        "正在校验 SHA-256 指纹并解压模型...",
    );

    let expected_sha = pack.sha256.trim().to_string();
    if expected_sha.len() != 64 || !expected_sha.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("远端 OCR 引擎清单缺少有效 SHA-256 校验指纹，已拒绝安装".to_string());
    }
    let version_label = manifest.version.clone();
    let app_bg = app.clone();
    let status =
        tauri::async_runtime::spawn_blocking(move || -> Result<OcrEngineStatus, String> {
            let st = app_bg.state::<AppState>();
            install_ppocr_pack_from_zip_bytes(
                &st.app_data_dir,
                &zip_bytes,
                Some(expected_sha.as_str()),
                if version_label.trim().is_empty() {
                    None
                } else {
                    Some(version_label.as_str())
                },
            )
            .map_err(|e| e.to_string())?;
            Ok(build_ocr_engine_status_sync(&st))
        })
        .await
        .map_err(|e| format!("安装 OCR 引擎线程异常: {e}"))??;

    emit_ocr_progress(
        &app,
        "done",
        final_len,
        total_bytes.max(final_len),
        100.0,
        "PaddleOCR PP-OCRv5 高精度离线引擎已安装完成",
    );
    let _ = app.emit("ocr-engine-updated", &status);
    windows::maybe_show_tray_toast(
        &app,
        &state,
        "高精度离线 OCR 引擎已就绪",
        "已通过 SHA-256 校验，后续截图识字将自动优先使用 PP-OCRv5 离线推理",
        "success",
    );
    Ok(status)
}

#[tauri::command]
pub async fn install_ppocr_engine_from_zip(
    app: AppHandle,
    state: State<'_, AppState>,
    zip_path: String,
) -> Result<OcrEngineStatus, String> {
    let trimmed = zip_path.trim().to_string();
    if trimmed.is_empty() {
        return Err("请选择本地高精度 OCR 引擎 ZIP 压缩包".to_string());
    }
    let app_bg = app.clone();
    let status =
        tauri::async_runtime::spawn_blocking(move || -> Result<OcrEngineStatus, String> {
            let path = Path::new(&trimmed);
            let meta = fs::metadata(path).map_err(|e| format!("无法读取选中的引擎包: {e}"))?;
            if !meta.is_file() {
                return Err("选中的路径不是有效文件".to_string());
            }
            if meta.len() > MAX_PPOCR_ZIP_BYTES {
                return Err("选中的压缩包体积超过 64 MB 限制".to_string());
            }
            let bytes = fs::read(path).map_err(|e| format!("读取本地引擎包失败: {e}"))?;
            let st = app_bg.state::<AppState>();
            install_ppocr_pack_from_zip_bytes(&st.app_data_dir, &bytes, None, None)
                .map_err(|e| e.to_string())?;
            Ok(build_ocr_engine_status_sync(&st))
        })
        .await
        .map_err(|e| format!("导入本地 OCR 引擎线程异常: {e}"))??;

    let _ = app.emit("ocr-engine-updated", &status);
    windows::maybe_show_tray_toast(
        &app,
        &state,
        "已导入高精度离线 OCR 引擎",
        "PaddleOCR PP-OCRv5 离线模型包已就绪",
        "success",
    );
    Ok(status)
}

#[tauri::command]
pub async fn uninstall_ppocr_engine(app: AppHandle) -> Result<OcrEngineStatus, String> {
    let app_bg = app.clone();
    let (status, updated_settings) = tauri::async_runtime::spawn_blocking(
        move || -> Result<(OcrEngineStatus, Option<pinshot_core::AppSettings>), String> {
            let st = app_bg.state::<AppState>();
            uninstall_ppocr_pack(&st.app_data_dir).map_err(|e| e.to_string())?;
            let updated_settings = if let Ok(mut guard) = st.settings.lock() {
                if guard.ocr_engine_mode == OcrEngineMode::PpOcrV5 {
                    guard.ocr_engine_mode = OcrEngineMode::Auto;
                    st.persist_settings(&guard);
                    Some(guard.clone())
                } else {
                    None
                }
            } else {
                None
            };
            Ok((build_ocr_engine_status_sync(&st), updated_settings))
        },
    )
    .await
    .map_err(|e| format!("卸载 OCR 引擎线程异常: {e}"))??;

    if let Some(cfg) = updated_settings {
        let _ = app.emit("settings-updated", &cfg);
    }
    let _ = app.emit("ocr-engine-updated", &status);
    Ok(status)
}

/// Runs 100% offline Smart Privacy Auto-Redaction (native OCR + checksum-verified PII detector)
/// without overwriting any active OCR workbench window.
#[tauri::command]
pub async fn run_smart_auto_redact(
    app: AppHandle,
    state: State<'_, AppState>,
    png_bytes: Vec<u8>,
) -> Result<Vec<PiiMatchItem>, String> {
    ensure_ocr_pro_or_paywall(
        &app,
        &state,
        true,
        "智能敏感信息脱敏为 Pro 专业版功能（手动马赛克/模糊永久免费）",
    )
    .await?;

    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let frame = decode_image_bytes(&png_bytes).map_err(|e| e.to_string())?;
        let ocr = app_bg
            .state::<AppState>()
            .recognize_frame_ocr(&frame, "pii_scan", None)?;
        Ok(detect_pii_in_ocr_blocks(
            &ocr.blocks,
            frame.width,
            frame.height,
        ))
    })
    .await
    .map_err(|e| format!("智能脱敏扫描线程异常: {e}"))?
}

/// Zero-IPC region fast path for Smart Privacy Auto-Redaction on an unannotated capture selection.
#[tauri::command]
pub async fn run_smart_auto_redact_region(
    app: AppHandle,
    state: State<'_, AppState>,
    frame_id: String,
    crop_rect: RectArea,
) -> Result<Vec<PiiMatchItem>, String> {
    ensure_ocr_pro_or_paywall(
        &app,
        &state,
        true,
        "智能敏感信息脱敏为 Pro 专业版功能（手动马赛克/模糊永久免费）",
    )
    .await?;

    let frame = crop_stored_frame_async(&app, frame_id, crop_rect).await?;
    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let ocr = app_bg
            .state::<AppState>()
            .recognize_frame_ocr(&frame, "pii_scan", None)?;
        Ok(detect_pii_in_ocr_blocks(
            &ocr.blocks,
            frame.width,
            frame.height,
        ))
    })
    .await
    .map_err(|e| format!("智能脱敏扫描线程异常: {e}"))?
}

/// Framed binary IPC fast path for Smart Privacy Auto-Redaction (`rgba` or `png` payload).
#[tauri::command]
pub async fn run_smart_auto_redact_binary(
    app: AppHandle,
    state: State<'_, AppState>,
    request: tauri::ipc::Request<'_>,
) -> Result<Vec<PiiMatchItem>, String> {
    let raw_bytes = extract_raw_ipc_bytes(request)?;
    ensure_ocr_pro_or_paywall(
        &app,
        &state,
        true,
        "智能敏感信息脱敏为 Pro 专业版功能（手动马赛克/模糊永久免费）",
    )
    .await?;

    let frame = decode_framed_binary_image_async(raw_bytes).await?;
    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let ocr = app_bg
            .state::<AppState>()
            .recognize_frame_ocr(&frame, "pii_scan", None)?;
        Ok(detect_pii_in_ocr_blocks(
            &ocr.blocks,
            frame.width,
            frame.height,
        ))
    })
    .await
    .map_err(|e| format!("智能脱敏扫描线程异常: {e}"))?
}

#[tauri::command]
pub async fn scan_qr_on_frame(
    app: AppHandle,
    state: State<'_, AppState>,
    frame_id: String,
) -> Result<QrScanResultData, String> {
    let app_bg = app.clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let frame = st
            .load_frame_or_history(&frame_id)
            .ok_or_else(|| "源图像帧不存在或已释放".to_string())?;
        Ok::<_, String>(decode_qr_from_rgba(&frame.rgba, frame.width, frame.height))
    })
    .await
    .map_err(|e| format!("二维码识别线程异常: {e}"))??;

    if let Ok(mut active) = state.active_qr.lock() {
        *active = Some(res.clone());
    }
    let _ = app.emit("qr-result-updated", true);
    Ok(res)
}

#[tauri::command]
pub async fn scan_qr_on_png(
    app: AppHandle,
    state: State<'_, AppState>,
    png_bytes: Vec<u8>,
) -> Result<QrScanResultData, String> {
    let res = tauri::async_runtime::spawn_blocking(move || {
        let frame = decode_image_bytes(&png_bytes).map_err(|e| e.to_string())?;
        Ok::<_, String>(decode_qr_from_rgba(&frame.rgba, frame.width, frame.height))
    })
    .await
    .map_err(|e| format!("二维码识别线程异常: {e}"))??;

    if let Ok(mut active) = state.active_qr.lock() {
        *active = Some(res.clone());
    }
    let _ = app.emit("qr-result-updated", true);
    Ok(res)
}

/// Zero-IPC region fast path for offline QR scanning on an unannotated capture selection.
#[tauri::command]
pub async fn scan_qr_on_region(
    app: AppHandle,
    state: State<'_, AppState>,
    frame_id: String,
    crop_rect: RectArea,
) -> Result<QrScanResultData, String> {
    let frame = crop_stored_frame_async(&app, frame_id, crop_rect).await?;
    let res = tauri::async_runtime::spawn_blocking(move || {
        decode_qr_from_rgba(&frame.rgba, frame.width, frame.height)
    })
    .await
    .map_err(|e| format!("二维码识别线程异常: {e}"))?;

    if let Ok(mut active) = state.active_qr.lock() {
        *active = Some(res.clone());
    }
    let _ = app.emit("qr-result-updated", true);
    Ok(res)
}

/// Framed binary IPC fast path for offline QR scanning (`rgba` or `png` payload).
#[tauri::command]
pub async fn scan_qr_on_binary(
    app: AppHandle,
    state: State<'_, AppState>,
    request: tauri::ipc::Request<'_>,
) -> Result<QrScanResultData, String> {
    let raw_bytes = extract_raw_ipc_bytes(request)?;
    let frame = decode_framed_binary_image_async(raw_bytes).await?;
    let res = tauri::async_runtime::spawn_blocking(move || {
        decode_qr_from_rgba(&frame.rgba, frame.width, frame.height)
    })
    .await
    .map_err(|e| format!("二维码识别线程异常: {e}"))?;

    if let Ok(mut active) = state.active_qr.lock() {
        *active = Some(res.clone());
    }
    let _ = app.emit("qr-result-updated", true);
    Ok(res)
}

#[tauri::command]
pub fn get_active_qr_result(
    state: State<'_, AppState>,
) -> Result<Option<QrScanResultData>, String> {
    let guard = state
        .active_qr
        .lock()
        .map_err(|_| "active_qr lock poisoned".to_string())?;
    Ok(guard.clone())
}

#[tauri::command]
pub async fn copy_text_to_clipboard(
    state: State<'_, AppState>,
    text: String,
) -> Result<(), String> {
    let clipped: String = text
        .chars()
        .take(pinshot_core::MAX_CLIPBOARD_TEXT_CHARS)
        .collect();
    if !clipped.trim().is_empty() {
        let hash = pinshot_core::compute_clipboard_text_hash(&clipped);
        if let Ok(mut last) = state.clipboard_last_hash.lock() {
            *last = Some(hash);
        }
    }
    tauri::async_runtime::spawn_blocking(move || {
        platform_copy_text(&text).map_err(|e| format!("复制文本失败: {e}"))
    })
    .await
    .map_err(|e| format!("复制文本线程异常: {e}"))?
}

#[tauri::command]
pub async fn save_text_file(
    state: State<'_, AppState>,
    content: String,
    target_path: Option<String>,
    prefix: Option<String>,
) -> Result<String, String> {
    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
    let default_dir = state.effective_images_dir();
    let app_data_dir = state.app_data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(path_str) = target_path {
            let trimmed = path_str.trim();
            if !trimmed.is_empty() {
                let safe_path = crate::state::validate_export_target_path(
                    trimmed,
                    &["txt", "md", "json", "csv", "tsv", "srt", "vtt", "ass", "html"],
                    &app_data_dir,
                )?;
                fs::write(&safe_path, content.as_bytes())
                    .map_err(|e| format!("写入文本文件失败: {e}"))?;
                return Ok(safe_path.to_string_lossy().into_owned());
            }
        }
        let tag = prefix
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Text");
        let base = format_export_file_name(&settings.filename_template, tag, None, None);
        let file_name = format!("{base}.txt");
        let saved = save_bytes_to_dir(&default_dir, content.as_bytes(), &file_name)
            .map_err(|e| format!("保存文本文件失败: {e}"))?;
        Ok(saved.to_string_lossy().into_owned())
    })
    .await
    .map_err(|e| format!("保存文本文件线程异常: {e}"))?
}

#[tauri::command]
pub async fn beautify_png_preview(
    state: State<'_, AppState>,
    png_bytes: Vec<u8>,
    config: BeautifyConfig,
) -> Result<String, String> {
    let beautified = tauri::async_runtime::spawn_blocking(move || {
        let frame = decode_image_bytes(&png_bytes).map_err(|e| e.to_string())?;
        let (rgba, w, h) = render_beautified_rgba(&frame.rgba, frame.width, frame.height, &config)?;
        RgbaFrame::new(w, h, rgba).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("美化预览线程异常: {e}"))??;

    let (frame_id, entry) = state
        .frames
        .lock()
        .map_err(|_| "frames lock poisoned".to_string())?
        .insert_and_get_entry(beautified, "beautify");
    tauri::async_runtime::spawn_blocking(move || {
        let _ = entry.encoded_png();
    });
    Ok(frame_id)
}

/// Framed binary IPC fast path for Beautify preview (`meta = { config, pixelFormat, width, height }`).
#[tauri::command]
pub async fn beautify_binary_preview(
    state: State<'_, AppState>,
    request: tauri::ipc::Request<'_>,
) -> Result<String, String> {
    let raw_bytes = extract_raw_ipc_bytes(request)?;

    let beautified = tauri::async_runtime::spawn_blocking(move || {
        let (meta_bytes, payload_bytes) = parse_framed_binary_payload(&raw_bytes)?;
        let meta: BinaryBeautifyMeta = serde_json::from_slice(meta_bytes)
            .map_err(|e| format!("解析美化预览元数据失败: {e}"))?;
        let frame = decode_binary_image_payload(
            payload_bytes,
            meta.pixel_format.as_deref(),
            meta.width,
            meta.height,
        )?;
        let (rgba, w, h) =
            render_beautified_rgba(&frame.rgba, frame.width, frame.height, &meta.config)?;
        RgbaFrame::new(w, h, rgba).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("美化预览线程异常: {e}"))??;

    let (frame_id, entry) = state
        .frames
        .lock()
        .map_err(|_| "frames lock poisoned".to_string())?
        .insert_and_get_entry(beautified, "beautify");
    tauri::async_runtime::spawn_blocking(move || {
        let _ = entry.encoded_png();
    });
    Ok(frame_id)
}

// --- History & Multi-Image Collage Stitching ---

/// Returns the capture history list. Async so cloning and serializing up to 1,000 items (with
/// their OCR full text) happens off the main UI thread.
#[tauri::command]
pub async fn list_history(app: AppHandle) -> Result<Vec<CaptureHistoryItem>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let guard = state
            .history
            .lock()
            .map_err(|_| "history lock poisoned".to_string())?;
        Ok(guard.iter().map(CaptureHistoryItem::list_view).collect())
    })
    .await
    .map_err(|e| format!("读取历史记录线程异常: {e}"))?
}

#[tauri::command]
pub async fn delete_history_item(app: AppHandle, history_id: String) -> Result<(), String> {
    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let _ = st.remove_history_item_and_files(&history_id);
    })
    .await
    .map_err(|e| format!("删除历史记录线程异常: {e}"))?;

    let _ = app.emit("history-updated", true);
    Ok(())
}

#[tauri::command]
pub async fn clear_all_history(app: AppHandle) -> Result<u32, String> {
    let app_bg = app.clone();
    let count = tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        // Take the items out under the lock, then delete files without holding it so list /
        // capture commands are not blocked behind slow disk IO.
        let removed: Vec<CaptureHistoryItem> = {
            let mut guard = st
                .history
                .lock()
                .map_err(|_| "history lock poisoned".to_string())?;
            // Starred records survive "clear history"; they are removed one by one on purpose.
            let (removed, kept): (Vec<CaptureHistoryItem>, Vec<CaptureHistoryItem>) =
                std::mem::take(&mut *guard)
                    .into_iter()
                    .partition(|item| !item.starred);
            *guard = kept;
            st.persist_history();
            removed
        };
        for item in &removed {
            st.delete_history_item_files(item);
        }
        let _ = st.prune_orphaned_history_files();
        // Report the number of history records removed (what the UI message says).
        Ok::<u32, String>(u32::try_from(removed.len()).unwrap_or(u32::MAX))
    })
    .await
    .map_err(|e| format!("清空历史记录线程异常: {e}"))??;

    let _ = app.emit("history-updated", true);
    Ok(count)
}

/// Updates one history record in place and returns its list view. Emits `history-updated` so
/// every open window (dashboard, clipboard popup, split dock) refreshes.
fn update_history_item<F>(
    app: &AppHandle,
    history_id: &str,
    apply: F,
) -> Result<CaptureHistoryItem, String>
where
    F: FnOnce(&mut CaptureHistoryItem),
{
    let st = app.state::<AppState>();
    let updated = {
        let mut guard = st
            .history
            .lock()
            .map_err(|_| "history lock poisoned".to_string())?;
        let item = guard
            .iter_mut()
            .find(|h| h.id == history_id)
            .ok_or_else(|| "未找到目标历史记录".to_string())?;
        apply(item);
        let view = item.list_view();
        st.persist_history();
        view
    };
    let _ = app.emit("history-updated", true);
    Ok(updated)
}

/// Stars or unstars a history record. Starred records are kept by auto-cleanup, the 1,000-item
/// cap and "clear history". With `starred` omitted the current state is flipped.
#[tauri::command]
pub async fn toggle_history_item_starred(
    app: AppHandle,
    history_id: String,
    starred: Option<bool>,
) -> Result<CaptureHistoryItem, String> {
    update_history_item(&app, &history_id, |item| {
        item.starred = starred.unwrap_or(!item.starred);
    })
}

/// Renames a history record (the title is what search and exported file names use).
#[tauri::command]
pub async fn rename_history_item(
    app: AppHandle,
    history_id: String,
    title: String,
) -> Result<CaptureHistoryItem, String> {
    let clean = normalize_history_title(&title).ok_or_else(|| "名称不能为空".to_string())?;
    update_history_item(&app, &history_id, |item| {
        item.title = clean;
    })
}

/// Opens the system file manager with the record's file selected.
/// Resolves portable / relocated media paths via `resolve_existing_media_path`.
#[tauri::command]
pub async fn reveal_history_item_in_folder(
    app: AppHandle,
    history_id: String,
) -> Result<(), String> {
    let (raw_path, kind) = {
        let st = app.state::<AppState>();
        let guard = st
            .history
            .lock()
            .map_err(|_| "history lock poisoned".to_string())?;
        let item = guard
            .iter()
            .find(|h| h.id == history_id)
            .ok_or_else(|| "未找到目标历史记录".to_string())?;
        (item.file_path.clone(), item.kind)
    };
    let app_bg = app.clone();
    let path = tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let Some(resolved) = st.resolve_existing_media_path(&raw_path, kind) else {
            return Err("文件已被移动、删除或超出受管目录，无法在文件夹中显示".to_string());
        };
        if !resolved.is_file() {
            return Err("文件已被移动或删除，无法在文件夹中显示".to_string());
        }
        Ok::<PathBuf, String>(resolved)
    })
    .await
    .map_err(|e| format!("定位历史文件线程异常: {e}"))??;
    app.opener()
        .reveal_item_in_dir(&path)
        .map_err(|e| format!("打开所在文件夹失败: {e}"))
}

/// Upper bound on files copied or deleted by one batch history action, matching the multi-select limit.
const MAX_HISTORY_EXPORT_ITEMS: usize = 200;

/// Deletes multiple selected history records in one atomic lock + single persistence pass,
/// cleaning up disk files and frame caches outside the history mutex.
#[tauri::command]
pub async fn delete_history_items_batch(
    app: AppHandle,
    history_ids: Vec<String>,
) -> Result<u32, String> {
    if history_ids.is_empty() {
        return Ok(0);
    }
    let id_set: HashSet<String> = history_ids
        .into_iter()
        .take(MAX_HISTORY_EXPORT_ITEMS)
        .collect();
    let app_bg = app.clone();
    let count = tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let removed: Vec<CaptureHistoryItem> = {
            let mut guard = st
                .history
                .lock()
                .map_err(|_| "history lock poisoned".to_string())?;
            let (removed, kept): (Vec<CaptureHistoryItem>, Vec<CaptureHistoryItem>) =
                std::mem::take(&mut *guard)
                    .into_iter()
                    .partition(|item| id_set.contains(&item.id));
            *guard = kept;
            if !removed.is_empty() {
                st.persist_history();
            }
            removed
        };
        for item in &removed {
            st.delete_history_item_files(item);
        }
        Ok::<u32, String>(u32::try_from(removed.len()).unwrap_or(u32::MAX))
    })
    .await
    .map_err(|e| format!("批量删除历史记录线程异常: {e}"))??;

    if count > 0 {
        let _ = app.emit("history-updated", true);
    }
    Ok(count)
}

/// Copies the selected history files (images, GIFs, or recordings) into a folder the user picked,
/// named after each record's title (unique names, nothing overwritten).
#[tauri::command]
pub async fn export_history_items_to_folder(
    app: AppHandle,
    history_ids: Vec<String>,
    target_dir: String,
) -> Result<HistoryExportResult, String> {
    if history_ids.is_empty() {
        return Err("请先选择要导出的记录".to_string());
    }
    let dir = {
        let st = app.state::<AppState>();
        crate::state::validate_export_target_dir(&target_dir, &st.app_data_dir)?
    };
    let selected: Vec<(CaptureHistoryItem, String, CaptureHistoryKind)> = {
        let st = app.state::<AppState>();
        let guard = st
            .history
            .lock()
            .map_err(|_| "history lock poisoned".to_string())?;
        let mut seen = HashSet::new();
        history_ids
            .iter()
            .filter(|id| seen.insert(id.as_str()))
            .take(MAX_HISTORY_EXPORT_ITEMS)
            .filter_map(|id| {
                guard
                    .iter()
                    .find(|h| &h.id == id)
                    .map(|h| (h.list_view(), h.file_path.clone(), h.kind))
            })
            .collect()
    };
    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let mut exported = 0u32;
        let mut failed = 0u32;
        for (item, raw_path, kind) in &selected {
            let Some(src) = st.resolve_existing_media_path(raw_path, *kind) else {
                failed = failed.saturating_add(1);
                continue;
            };
            let ext = src
                .extension()
                .and_then(|e| e.to_str())
                .filter(|e| !e.is_empty())
                .unwrap_or(match item.kind {
                    CaptureHistoryKind::Recording => "mp4",
                    CaptureHistoryKind::Gif => "gif",
                    _ => "png",
                });
            let stem = sanitize_filename_segment(&item.title);
            let file_name = if stem.trim().is_empty() {
                src.file_name()
                    .and_then(|n| n.to_str())
                    .map(ToString::to_string)
                    .unwrap_or_else(|| format!("PinShot_{}.{ext}", item.id))
            } else {
                format!("{stem}.{ext}")
            };
            let dst = resolve_unique_file_path(&dir, &file_name);
            if src.is_file() && fs::copy(&src, &dst).is_ok() {
                exported = exported.saturating_add(1);
            } else {
                let _ = fs::remove_file(&dst);
                failed = failed.saturating_add(1);
            }
        }
        HistoryExportResult {
            exported,
            failed,
            target_dir: dir.to_string_lossy().into_owned(),
        }
    })
    .await
    .map_err(|e| format!("导出历史记录线程异常: {e}"))
}

#[tauri::command]
pub async fn re_edit_history_item(
    app: AppHandle,
    state: State<'_, AppState>,
    history_id: String,
) -> Result<CaptureSessionData, String> {
    let item = state
        .history
        .lock()
        .map_err(|_| "history lock poisoned".to_string())?
        .iter()
        .find(|h| h.id == history_id)
        .cloned()
        .ok_or_else(|| "未找到目标历史记录".to_string())?;

    if matches!(
        item.kind,
        CaptureHistoryKind::Recording | CaptureHistoryKind::Gif
    ) {
        return Err("视频或 GIF 记录不支持图片标注重编辑".to_string());
    }
    let path = state
        .resolve_existing_media_path(&item.file_path, item.kind)
        .ok_or_else(|| "历史图片文件已移动或超出受管目录".to_string())?;
    let frame = tauri::async_runtime::spawn_blocking(move || {
        decode_image_file(&path).map_err(|e| format!("读取历史图片失败: {e}"))
    })
    .await
    .map_err(|e| format!("读取历史图片线程异常: {e}"))??;

    open_frame_in_reannotate_overlay_async(&app, &state, frame, "reedit", None).await
}

#[tauri::command]
pub async fn pin_history_item(
    app: AppHandle,
    state: State<'_, AppState>,
    history_id: String,
) -> Result<PinWindowMeta, String> {
    if !check_pro_feature_async(&app, ProFeatureKey::UnlimitedPin).await? {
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

    let item = state
        .history
        .lock()
        .map_err(|_| "history lock poisoned".to_string())?
        .iter()
        .find(|h| h.id == history_id)
        .cloned()
        .ok_or_else(|| "未找到目标历史记录".to_string())?;

    let path = state
        .resolve_existing_media_path(&item.file_path, item.kind)
        .ok_or_else(|| "历史图片文件已移动或超出受管目录".to_string())?;
    let frame = tauri::async_runtime::spawn_blocking(move || {
        decode_image_file(&path).map_err(|e| format!("读取历史图片失败: {e}"))
    })
    .await
    .map_err(|e| format!("读取历史图片线程异常: {e}"))??;

    let (w, h) = (frame.width, frame.height);
    let (fid, entry) = {
        let mut store = state
            .frames
            .lock()
            .map_err(|_| "frames lock poisoned".to_string())?;
        let (fid, ent) = store.insert_and_get_entry(frame, "hist_pin");
        store.mark_pinned(&fid);
        (fid, ent)
    };
    tauri::async_runtime::spawn_blocking(move || {
        let _ = entry.encoded_png();
    });
    create_and_open_pin(&app, &state, fid, w, h, None, false, None)
}

#[tauri::command]
pub async fn copy_history_item(
    state: State<'_, AppState>,
    history_id: String,
) -> Result<(), String> {
    let item = state
        .history
        .lock()
        .map_err(|_| "history lock poisoned".to_string())?
        .iter()
        .find(|h| h.id == history_id)
        .cloned()
        .ok_or_else(|| "未找到目标历史记录".to_string())?;
    let path = state
        .resolve_existing_media_path(&item.file_path, item.kind)
        .ok_or_else(|| "历史图片文件已移动或超出受管目录".to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        let frame = decode_image_file(&path).map_err(|e| format!("读取历史图片失败: {e}"))?;
        copy_rgba_to_clipboard(&frame).map_err(|e| format!("复制图片失败: {e}"))
    })
    .await
    .map_err(|e| format!("复制历史图片线程异常: {e}"))?
}

#[tauri::command]
pub async fn stitch_history_items(
    app: AppHandle,
    state: State<'_, AppState>,
    history_ids: Vec<String>,
    options: MultiStitchOptions,
    action: String,
    target_path: Option<String>,
) -> Result<CaptureActionResponse, String> {
    if !check_pro_feature_async(&app, ProFeatureKey::ScreenRecord).await? {
        let app_pw = app.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || {
            app_pw
                .state::<AppState>()
                .track_paywall_view(Some(ProFeatureKey::ScreenRecord));
        })
        .await;
        if let Ok(mut trig) = state.active_paywall_trigger.lock() {
            *trig = Some(ProFeatureKey::ScreenRecord);
        }
        let _ = windows::open_paywall_window(&app);
        return Err("多图拼图为 Pro 专业版功能".to_string());
    }
    if !(2..=6).contains(&history_ids.len()) {
        return Err("请选择 2 至 6 张图片进行拼图".to_string());
    }

    let items = state
        .history
        .lock()
        .map_err(|_| "history lock poisoned".to_string())?
        .clone();
    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();

    let resolved_paths: Vec<PathBuf> = history_ids
        .iter()
        .filter_map(|id| {
            let item = items.iter().find(|h| h.id == *id)?;
            if matches!(
                item.kind,
                CaptureHistoryKind::Recording | CaptureHistoryKind::Gif
            ) {
                return None;
            }
            state.resolve_existing_media_path(&item.file_path, item.kind)
        })
        .collect();

    let (stitched, loaded_count) = tauri::async_runtime::spawn_blocking(move || {
        let mut loaded: Vec<RgbaFrame> = Vec::with_capacity(resolved_paths.len());
        for path in &resolved_paths {
            let f = decode_image_file(path).map_err(|e| format!("读取拼图素材失败: {e}"))?;
            loaded.push(f);
        }
        if loaded.len() < 2 {
            return Err("有效图片素材不足 2 张".to_string());
        }
        let refs: Vec<(&[u8], u32, u32)> = loaded
            .iter()
            .map(|f| (f.rgba.as_slice(), f.width, f.height))
            .collect();
        let (rgba, w, h) = stitch_rgba_frames(&refs, &options)?;
        let stitched = RgbaFrame::new(w, h, rgba).map_err(|e| e.to_string())?;
        Ok::<_, String>((stitched, loaded.len()))
    })
    .await
    .map_err(|e| format!("多图拼图线程异常: {e}"))??;

    let (w, h) = (stitched.width, stitched.height);
    let stitched_bg = stitched.clone();
    let app_hist = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        app_hist
            .state::<AppState>()
            .save_capture_to_history_if_enabled(
                &stitched_bg,
                &format!("多图拼图 ({loaded_count} 张)"),
                CaptureHistoryKind::LongScreenshot,
                "",
            );
        let _ = app_hist.emit("history-updated", true);
    });

    match action.trim().to_ascii_lowercase().as_str() {
        "pin" => {
            let copy_frame = if settings.auto_copy_after_capture {
                Some(stitched.clone())
            } else {
                None
            };
            let (fid, entry) = {
                let mut store = state
                    .frames
                    .lock()
                    .map_err(|_| "frames lock poisoned".to_string())?;
                let (fid, ent) = store.insert_and_get_entry(stitched, "stitch_pin");
                store.mark_pinned(&fid);
                (fid, ent)
            };
            tauri::async_runtime::spawn_blocking(move || {
                let _ = entry.encoded_png();
            });
            let meta = match create_and_open_pin(&app, &state, fid.clone(), w, h, None, false, None)
            {
                Ok(m) => m,
                Err(err) => {
                    let _ = state.release_frame_if_unreferenced(&fid);
                    return Err(err);
                }
            };
            if let Some(frame_copy) = copy_frame {
                let _ = tauri::async_runtime::spawn_blocking(move || {
                    let _ = copy_rgba_to_clipboard(&frame_copy);
                })
                .await;
            }
            Ok(CaptureActionResponse {
                action: "pin".to_string(),
                success: true,
                saved_path: String::new(),
                frame_id: fid,
                message: "拼图已置顶贴图".to_string(),
                pin_meta: Some(meta),
            })
        }
        "save" => {
            let auto_copy = settings.auto_copy_after_capture;
            let default_dir = state.effective_images_dir();
            let saved = tauri::async_runtime::spawn_blocking(move || {
                let path = save_frame_with_policy(
                    &stitched,
                    "Stitch",
                    &settings,
                    target_path.as_deref(),
                    &default_dir,
                )?;
                if auto_copy {
                    let _ = copy_rgba_to_clipboard(&stitched);
                }
                Ok::<String, String>(path)
            })
            .await
            .map_err(|e| format!("保存拼图线程异常: {e}"))??;
            Ok(CaptureActionResponse {
                action: "save".to_string(),
                success: true,
                saved_path: saved.clone(),
                frame_id: String::new(),
                message: format!("拼图已保存至 {saved}"),
                pin_meta: None,
            })
        }
        _ => {
            tauri::async_runtime::spawn_blocking(move || {
                copy_rgba_to_clipboard(&stitched).map_err(|e| format!("复制拼图失败: {e}"))
            })
            .await
            .map_err(|e| format!("复制拼图线程异常: {e}"))??;
            Ok(CaptureActionResponse {
                action: "copy".to_string(),
                success: true,
                saved_path: String::new(),
                frame_id: String::new(),
                message: "拼图已复制到系统剪贴板".to_string(),
                pin_meta: None,
            })
        }
    }
}

/// Exports 1..=50 selected image history items into a pure-Rust multi-page PDF 1.4 document.
#[tauri::command]
pub async fn export_history_to_pdf(
    app: AppHandle,
    state: State<'_, AppState>,
    history_ids: Vec<String>,
    page_size_mode: String,
    target_path: Option<String>,
) -> Result<String, String> {
    if history_ids.is_empty() {
        return Err("请至少选择 1 张历史图片导出 PDF".to_string());
    }
    if history_ids.len() > MAX_PDF_PAGES {
        return Err(format!("单次最多支持导出 {MAX_PDF_PAGES} 页 PDF"));
    }

    let items = state
        .history
        .lock()
        .map_err(|_| "history lock poisoned".to_string())?
        .clone();
    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
    let default_dir = state.effective_images_dir();
    let app_data_dir = state.app_data_dir.clone();
    let pdf_source_paths: Vec<PathBuf> = history_ids
        .iter()
        .filter_map(|id| {
            let item = items.iter().find(|h| h.id == *id)?;
            if item.kind == CaptureHistoryKind::Recording || item.file_path.is_empty() {
                return None;
            }
            state.resolve_existing_media_path(&item.file_path, item.kind)
        })
        .collect();

    let (saved_path, page_count) = tauri::async_runtime::spawn_blocking(move || {
        let mut frames: Vec<(u32, u32, Vec<u8>)> = Vec::with_capacity(pdf_source_paths.len());
        for path in &pdf_source_paths {
            let decoded = decode_image_file(path).map_err(|e| format!("读取历史图片失败: {e}"))?;
            frames.push((decoded.width, decoded.height, decoded.rgba));
        }
        if frames.is_empty() {
            return Err("所选历史记录中不包含可导出的图片素材".to_string());
        }

        let mode = match page_size_mode.trim().to_ascii_lowercase().as_str() {
            "a4_portrait" | "a4" | "a4portrait" => PdfPageSizeMode::A4Portrait,
            _ => PdfPageSizeMode::FitImage,
        };
        let opts = PdfExportOptions {
            page_size_mode: mode,
            ..PdfExportOptions::default()
        };
        let pdf_bytes = encode_rgba_frames_to_pdf(&frames, &opts)?;

        let saved_path = if let Some(path_str) = target_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let safe_pdf = crate::state::validate_export_target_path(
                path_str,
                &["pdf"],
                &app_data_dir,
            )?;
            fs::write(&safe_pdf, &pdf_bytes).map_err(|e| format!("写入 PDF 文件失败: {e}"))?;
            safe_pdf.to_string_lossy().into_owned()
        } else {
            let base = format_export_file_name(&settings.filename_template, "Export", None, None);
            let file_name = format!("{base}.pdf");
            let saved = save_bytes_to_dir(&default_dir, &pdf_bytes, &file_name)
                .map_err(|e| format!("保存 PDF 文件失败: {e}"))?;
            saved.to_string_lossy().into_owned()
        };
        Ok::<_, String>((saved_path, frames.len()))
    })
    .await
    .map_err(|e| format!("导出 PDF 线程异常: {e}"))??;

    windows::maybe_show_tray_toast(
        &app,
        &state,
        "PDF 导出成功",
        &format!("已合并 {page_count} 页并保存至 {saved_path}"),
        "success",
    );
    Ok(saved_path)
}

/// Searches local capture history by title, filename, and (when Pro is active) indexed full-text OCR content.
#[tauri::command]
pub async fn search_history(
    app: AppHandle,
    query: String,
    kind: Option<CaptureHistoryKind>,
) -> Result<Vec<HistorySearchHit>, String> {
    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<Vec<HistorySearchHit>, String> {
        let st = app_bg.state::<AppState>();
        let include_ocr_text = st.is_pro_feature_unlocked(ProFeatureKey::OfflineOcr);
        let items = st
            .history
            .lock()
            .map_err(|_| "history lock poisoned".to_string())?
            .clone();

        let mut hits: Vec<HistorySearchHit> = Vec::new();
        for item in items {
            if let Some(filter_kind) = kind {
                if item.kind != filter_kind {
                    continue;
                }
            }
            if let Some((score, snippet)) = match_history_item(
                &item.title,
                &item.ocr_preview,
                &item.ocr_full_text,
                &item.file_path,
                &query,
                include_ocr_text,
            ) {
                hits.push(HistorySearchHit {
                    item: item.list_view(),
                    score,
                    snippet,
                });
            }
        }

        hits.sort_by(|a, b| {
            b.score
                .cmp(&a.score)
                .then_with(|| b.item.created_at.cmp(&a.item.created_at))
        });
        Ok(hits)
    })
    .await
    .map_err(|e| format!("搜索历史记录线程异常: {e}"))?
}

/// Batch-indexes unindexed image history items using local native offline OCR (Pro-gated on `OfflineOcr`).
#[tauri::command]
pub async fn index_history_ocr_batch(
    app: AppHandle,
    state: State<'_, AppState>,
    max_items: Option<u32>,
) -> Result<BatchOcrIndexResult, String> {
    ensure_ocr_pro_or_paywall(
        &app,
        &state,
        false,
        "历史截图全文文字索引为专业版功能，请先升级专业版",
    )
    .await?;

    let limit = max_items.unwrap_or(30).clamp(1, 100) as usize;
    let app_bg = app.clone();
    let result =
        tauri::async_runtime::spawn_blocking(move || -> Result<BatchOcrIndexResult, String> {
            let st = app_bg.state::<AppState>();
            let items = st
                .history
                .lock()
                .map_err(|_| "history lock poisoned".to_string())?
                .clone();

            let mut indexed_count: u32 = 0;
            let mut skipped_count: u32 = 0;
            let mut failed_count: u32 = 0;
            let mut processed: usize = 0;

            for item in items {
                if matches!(
                    item.kind,
                    CaptureHistoryKind::Recording | CaptureHistoryKind::Gif
                ) || item.file_path.is_empty()
                {
                    continue;
                }
                if item.ocr_indexed {
                    skipped_count = skipped_count.saturating_add(1);
                    continue;
                }
                if processed >= limit {
                    break;
                }
                processed += 1;

                let Some(resolved_item_path) =
                    st.resolve_existing_media_path(&item.file_path, item.kind)
                else {
                    st.update_history_ocr_text(&item.id, "");
                    failed_count = failed_count.saturating_add(1);
                    continue;
                };
                // A missing or undecodable file can never be indexed. Mark it as indexed (with no
                // text) so it stops occupying the front of every later batch and starving the
                // remaining screenshots.
                let frame = match decode_image_file(&resolved_item_path) {
                    Ok(frame) => frame,
                    Err(_) => {
                        st.update_history_ocr_text(&item.id, "");
                        failed_count = failed_count.saturating_add(1);
                        continue;
                    }
                };
                match st.recognize_frame_ocr(&frame, &item.id, None) {
                    Ok(ocr) => {
                        if st.update_history_ocr_text(&item.id, &ocr.full_text) {
                            indexed_count = indexed_count.saturating_add(1);
                        } else {
                            failed_count = failed_count.saturating_add(1);
                        }
                    }
                    Err(_) => {
                        failed_count = failed_count.saturating_add(1);
                    }
                }
            }

            let total_indexed = st
                .history
                .lock()
                .map(|guard| guard.iter().filter(|h| h.ocr_indexed).count() as u32)
                .unwrap_or(0);

            Ok(BatchOcrIndexResult {
                indexed_count,
                skipped_count,
                failed_count,
                total_indexed,
            })
        })
        .await
        .map_err(|e| format!("批量建立文字索引线程异常: {e}"))??;

    if result.indexed_count > 0 || result.failed_count > 0 {
        let _ = app.emit("history-updated", true);
    }
    Ok(result)
}

struct LoadedGuideStep {
    step_number: u32,
    title: String,
    note: String,
    frame: RgbaFrame,
}

/// Exports 1..=50 ordered screenshot steps into a polished HTML5 manual, Markdown SOP
/// (with local relative assets or cloud image links), or paginated A4 PDF (Pro-gated on `GuideExport`).
#[tauri::command]
pub async fn export_operation_guide(
    app: AppHandle,
    state: State<'_, AppState>,
    request: OperationGuideRequest,
) -> Result<OperationGuideResult, String> {
    if !check_pro_feature_async(&app, ProFeatureKey::GuideExport).await? {
        let app_pw = app.clone();
        let _ = tauri::async_runtime::spawn_blocking(move || {
            app_pw
                .state::<AppState>()
                .track_paywall_view(Some(ProFeatureKey::GuideExport));
        })
        .await;
        if let Ok(mut trig) = state.active_paywall_trigger.lock() {
            *trig = Some(ProFeatureKey::GuideExport);
        }
        let _ = windows::open_paywall_window(&app);
        return Err("一键生成图文操作手册为专业版功能，请先升级专业版".to_string());
    }

    if request.steps.is_empty() {
        return Err("请至少选择 1 张截图生成操作手册".to_string());
    }
    if request.steps.len() > MAX_PDF_PAGES {
        return Err(format!("单次最多支持导出 {MAX_PDF_PAGES} 个步骤"));
    }

    let items = state
        .history
        .lock()
        .map_err(|_| "history lock poisoned".to_string())?
        .clone();
    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
    let default_images_dir = state.effective_images_dir();
    let app_data_dir = state.app_data_dir.clone();
    let req_steps = request.steps.clone();
    let req_format = request.format;
    let req_target_path = request.target_path.clone();
    let filename_template = settings.filename_template.clone();
    let resolved_step_inputs: Vec<(PathBuf, String, String, String)> = req_steps
        .into_iter()
        .filter_map(|step_in| {
            let item = items.iter().find(|h| h.id == step_in.history_id)?;
            if matches!(
                item.kind,
                CaptureHistoryKind::Recording | CaptureHistoryKind::Gif
            ) || item.file_path.is_empty()
            {
                return None;
            }
            let path = state.resolve_existing_media_path(&item.file_path, item.kind)?;
            Some((path, step_in.title, item.title.clone(), step_in.note))
        })
        .collect();

    let (loaded_steps, output_path) = tauri::async_runtime::spawn_blocking(
        move || -> Result<(Vec<LoadedGuideStep>, PathBuf), String> {
            let mut loaded: Vec<LoadedGuideStep> = Vec::with_capacity(resolved_step_inputs.len());
            for (path, step_title, item_title, step_note) in resolved_step_inputs {
                let frame =
                    decode_image_file(&path).map_err(|e| format!("读取步骤图片失败: {e}"))?;
                let step_number = (loaded.len() + 1) as u32;
                let title = if step_title.trim().is_empty() {
                    if item_title.trim().is_empty() {
                        format!("步骤 {step_number}")
                    } else {
                        item_title.trim().to_string()
                    }
                } else {
                    step_title.trim().to_string()
                };
                loaded.push(LoadedGuideStep {
                    step_number,
                    title,
                    note: step_note.trim().to_string(),
                    frame,
                });
            }
            if loaded.is_empty() {
                return Err("所选步骤中不包含可用的图片素材".to_string());
            }

            let ext = match req_format {
                OperationGuideFormat::Html => "html",
                OperationGuideFormat::Markdown => "md",
                OperationGuideFormat::Pdf => "pdf",
                OperationGuideFormat::LongImage => "png",
            };
            let output_path = if let Some(explicit) = req_target_path
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let pb = crate::state::validate_export_target_path(
                    explicit,
                    &["html", "htm", "md", "pdf", "png"],
                    &app_data_dir,
                )?;
                if let Some(parent) = pb.parent() {
                    if !parent.as_os_str().is_empty() {
                        let _ = fs::create_dir_all(parent);
                    }
                }
                pb
            } else {
                let _ = fs::create_dir_all(&default_images_dir);
                let base = format_export_file_name(&filename_template, "Guide", None, None);
                resolve_unique_file_path(&default_images_dir, &format!("{base}.{ext}"))
            };
            Ok((loaded, output_path))
        },
    )
    .await
    .map_err(|e| format!("准备操作手册素材线程异常: {e}"))??;

    let step_count = loaded_steps.len() as u32;
    let doc_title = request.title.clone();
    let doc_subtitle = request.subtitle.clone();
    let date_str = chrono::Local::now().format("%Y-%m-%d").to_string();

    let file_size_bytes = match request.format {
        OperationGuideFormat::Html => {
            let out_path = output_path.clone();
            tauri::async_runtime::spawn_blocking(move || -> Result<u64, String> {
                let mut render_steps: Vec<GuideStepRenderInput> =
                    Vec::with_capacity(loaded_steps.len());
                for step in loaded_steps {
                    let png = encode_rgba_png_fast(&step.frame)
                        .map_err(|e| format!("编码步骤图片失败: {e}"))?;
                    let b64 = BASE64_STANDARD.encode(&png);
                    render_steps.push(GuideStepRenderInput {
                        step_number: step.step_number,
                        title: step.title,
                        note: step.note,
                        image_src: format!("data:image/png;base64,{b64}"),
                        width: step.frame.width,
                        height: step.frame.height,
                    });
                }
                let html = render_operation_guide_html(
                    &doc_title,
                    &doc_subtitle,
                    &date_str,
                    &render_steps,
                );
                let bytes = html.as_bytes();
                fs::write(&out_path, bytes).map_err(|e| format!("写入 HTML 操作手册失败: {e}"))?;
                Ok(bytes.len() as u64)
            })
            .await
            .map_err(|e| format!("导出 HTML 操作手册线程异常: {e}"))??
        }
        OperationGuideFormat::Markdown => {
            let can_upload = request.upload_images
                && settings.image_upload.enabled
                && settings.image_upload.provider != ImageUploadProvider::None
                && check_pro_feature_async(&app, ProFeatureKey::CloudUpload)
                    .await
                    .unwrap_or(false);

            if can_upload {
                let mut render_steps: Vec<GuideStepRenderInput> =
                    Vec::with_capacity(loaded_steps.len());
                for step in loaded_steps {
                    let uploaded = crate::commands::upload::upload_rgba_for_guide(
                        &app,
                        &step.frame,
                        &format!("GuideStep{:02}", step.step_number),
                    )
                    .await?;
                    render_steps.push(GuideStepRenderInput {
                        step_number: step.step_number,
                        title: step.title,
                        note: step.note,
                        image_src: uploaded.url,
                        width: step.frame.width,
                        height: step.frame.height,
                    });
                }
                let out_path = output_path.clone();
                tauri::async_runtime::spawn_blocking(move || -> Result<u64, String> {
                    let md = render_operation_guide_markdown(
                        &doc_title,
                        &doc_subtitle,
                        &date_str,
                        &render_steps,
                    );
                    let bytes = md.as_bytes();
                    fs::write(&out_path, bytes)
                        .map_err(|e| format!("写入 Markdown 操作手册失败: {e}"))?;
                    Ok(bytes.len() as u64)
                })
                .await
                .map_err(|e| format!("写入 Markdown 操作手册线程异常: {e}"))??
            } else {
                let out_path = output_path.clone();
                tauri::async_runtime::spawn_blocking(move || -> Result<u64, String> {
                    let raw_stem = out_path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("guide");
                    let clean_stem: String = sanitize_filename_segment(raw_stem)
                        .chars()
                        .map(|c| {
                            if c.is_whitespace() || c == '.' {
                                '_'
                            } else {
                                c
                            }
                        })
                        .collect();
                    let safe_stem = if clean_stem.is_empty() {
                        "guide".to_string()
                    } else {
                        clean_stem
                    };
                    let assets_folder_name = format!("{safe_stem}_assets");
                    let parent_dir = out_path
                        .parent()
                        .filter(|p| !p.as_os_str().is_empty())
                        .unwrap_or_else(|| Path::new("."));
                    let assets_dir = parent_dir.join(&assets_folder_name);
                    fs::create_dir_all(&assets_dir)
                        .map_err(|e| format!("创建操作手册图片目录失败: {e}"))?;

                    let mut render_steps: Vec<GuideStepRenderInput> =
                        Vec::with_capacity(loaded_steps.len());
                    for step in loaded_steps {
                        let png = encode_rgba_png_fast(&step.frame)
                            .map_err(|e| format!("编码步骤图片失败: {e}"))?;
                        let img_file = format!("step_{:02}.png", step.step_number);
                        fs::write(assets_dir.join(&img_file), &png)
                            .map_err(|e| format!("保存步骤图片失败: {e}"))?;
                        render_steps.push(GuideStepRenderInput {
                            step_number: step.step_number,
                            title: step.title,
                            note: step.note,
                            image_src: format!("./{assets_folder_name}/{img_file}"),
                            width: step.frame.width,
                            height: step.frame.height,
                        });
                    }
                    let md = render_operation_guide_markdown(
                        &doc_title,
                        &doc_subtitle,
                        &date_str,
                        &render_steps,
                    );
                    let bytes = md.as_bytes();
                    fs::write(&out_path, bytes)
                        .map_err(|e| format!("写入 Markdown 操作手册失败: {e}"))?;
                    Ok(bytes.len() as u64)
                })
                .await
                .map_err(|e| format!("导出 Markdown 操作手册线程异常: {e}"))??
            }
        }
        OperationGuideFormat::Pdf => {
            let out_path = output_path.clone();
            tauri::async_runtime::spawn_blocking(move || -> Result<u64, String> {
                let frames: Vec<(u32, u32, Vec<u8>)> = loaded_steps
                    .into_iter()
                    .map(|s| (s.frame.width, s.frame.height, s.frame.rgba))
                    .collect();
                let opts = PdfExportOptions {
                    page_size_mode: PdfPageSizeMode::A4Portrait,
                    ..PdfExportOptions::default()
                };
                let pdf_bytes = encode_rgba_frames_to_pdf(&frames, &opts)?;
                fs::write(&out_path, &pdf_bytes)
                    .map_err(|e| format!("写入 PDF 操作手册失败: {e}"))?;
                Ok(pdf_bytes.len() as u64)
            })
            .await
            .map_err(|e| format!("导出 PDF 操作手册线程异常: {e}"))??
        }
        OperationGuideFormat::LongImage => {
            let out_path = output_path.clone();
            tauri::async_runtime::spawn_blocking(move || -> Result<u64, String> {
                let inputs: Vec<SopLongImageStep<'_>> = loaded_steps
                    .iter()
                    .map(|s| SopLongImageStep {
                        step_number: s.step_number,
                        width: s.frame.width,
                        height: s.frame.height,
                        rgba: &s.frame.rgba,
                    })
                    .collect();
                let (rgba, w, h) = render_sop_steps_long_rgba(&inputs)?;
                let composed = RgbaFrame::new(w, h, rgba).map_err(|e| e.to_string())?;
                let png_bytes = encode_rgba_png_fast(&composed)
                    .map_err(|e| format!("编码竖版长图 SOP 失败: {e}"))?;
                fs::write(&out_path, &png_bytes)
                    .map_err(|e| format!("写入竖版长图 SOP 失败: {e}"))?;
                Ok(png_bytes.len() as u64)
            })
            .await
            .map_err(|e| format!("导出竖版长图 SOP 线程异常: {e}"))??
        }
    };

    let output_path_str = output_path.to_string_lossy().into_owned();
    windows::maybe_show_tray_toast(
        &app,
        &state,
        "操作手册已导出",
        &format!("共 {step_count} 个步骤 · {output_path_str}"),
        "success",
    );

    Ok(OperationGuideResult {
        output_path: output_path_str,
        format: request.format,
        step_count,
        file_size_bytes,
    })
}
