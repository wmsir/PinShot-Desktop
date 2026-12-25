use crate::common::{
    crop_rgba, merge_tiled_ocr_blocks, now_epoch_ms, PlatformError, PlatformResult, RgbaFrame,
};
use crate::ocr_preprocess::{
    compute_ocr_2d_tiles, pad_rgba_frame, resize_rgba_bicubic, sample_edge_background_rgba,
};
use ort::{
    environment::Environment,
    session::{builder::GraphOptimizationLevel, Session},
    value::Tensor,
};
use pinshot_core::types::{OcrResultData, OcrTextBlock, RectArea};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;
use zip::ZipArchive;

pub const DEFAULT_PPOCR_MANIFEST_URL: &str =
    "https://fwpt.cn/downloads/pinshot-ocr/manifest.json";
pub const DEFAULT_PPOCR_VERSION: &str = "ppocrv5-mobile-ort1.20.1";

const DET_FILE: &str = "det.onnx";
const REC_FILE: &str = "rec.onnx";
const CLS_FILE: &str = "cls.onnx";
const DICT_FILE: &str = "dict.txt";
const INSTALLED_META_FILE: &str = "installed.json";

#[cfg(target_os = "windows")]
pub const ORT_RUNTIME_LIB_NAME: &str = "onnxruntime.dll";
#[cfg(target_os = "macos")]
pub const ORT_RUNTIME_LIB_NAME: &str = "libonnxruntime.dylib";
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub const ORT_RUNTIME_LIB_NAME: &str = "libonnxruntime.so";

/// Returns the platform pack key matching `https://fwpt.cn/downloads/pinshot-ocr/manifest.json`.
pub fn current_ocr_platform_pack_key() -> &'static str {
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        "windows-x64"
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        "macos-arm64"
    }
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    {
        "macos-x64"
    }
    #[cfg(not(any(
        all(target_os = "windows", target_arch = "x86_64"),
        all(target_os = "macos", target_arch = "aarch64"),
        all(target_os = "macos", target_arch = "x86_64")
    )))]
    {
        "unsupported"
    }
}

pub fn default_ppocr_pack_size_label() -> &'static str {
    match current_ocr_platform_pack_key() {
        "windows-x64" => "22.9 MB",
        "macos-arm64" | "macos-x64" => "19.6 MB",
        _ => "22 MB",
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct InstalledPpOcrMeta {
    pub version: String,
    pub pack_sha256: String,
    pub runtime_lib_sha256: String,
    pub installed_at: u64,
}

#[derive(Debug, Clone)]
pub struct PpOcrInstallInfo {
    pub installed: bool,
    pub version: String,
    pub model_dir: PathBuf,
    pub disk_bytes: u64,
}

struct LoadedPpOcrSessions {
    model_dir: PathBuf,
    det: Session,
    cls: Option<Session>,
    rec: Session,
    charset: Vec<String>,
}

static GLOBAL_ORT_ENV: OnceLock<Mutex<Option<&'static Environment>>> = OnceLock::new();
static CACHED_SESSIONS: OnceLock<Mutex<Option<LoadedPpOcrSessions>>> = OnceLock::new();
static LAST_USED_MS: AtomicU64 = AtomicU64::new(0);

const REC_BATCH_SIZE: usize = 6;

fn session_cache() -> &'static Mutex<Option<LoadedPpOcrSessions>> {
    CACHED_SESSIONS.get_or_init(|| Mutex::new(None))
}

/// Pre-loads PP-OCRv5 ONNX sessions into the process cache so the first capture OCR runs
/// without model-load latency. No-op when the optional PP-OCRv5 pack is not installed.
pub fn warmup_ppocr_sessions(app_data_dir: &Path) -> PlatformResult<()> {
    if !inspect_ppocr_install(app_data_dir).installed {
        return Ok(());
    }
    let model_dir = ppocr_model_dir(app_data_dir);
    let mut cache_guard = session_cache()
        .lock()
        .map_err(|_| PlatformError::Ocr("PP-OCRv5 会话锁异常".to_string()))?;
    let _ = load_or_get_sessions(&mut cache_guard, &model_dir)?;
    LAST_USED_MS.store(now_epoch_ms(), Ordering::SeqCst);
    Ok(())
}

/// Releases cached PP-OCRv5 ONNX sessions after `idle_ms` of inactivity to reclaim ~150-220 MB RAM.
/// Uses `try_lock()` so it never blocks an active recognition request.
pub fn unload_ppocr_sessions_if_idle(idle_ms: u64) -> bool {
    let Ok(mut guard) = session_cache().try_lock() else {
        return false;
    };
    if guard.is_none() {
        return false;
    }
    let last = LAST_USED_MS.load(Ordering::SeqCst);
    if last > 0 && now_epoch_ms().saturating_sub(last) >= idle_ms {
        *guard = None;
        return true;
    }
    false
}

/// Groups crop indices sorted by ascending scaled width into fixed-size batches to minimize
/// right-padding waste during batched CRNN recognition.
pub fn plan_rec_batches(widths: &[u32], batch_size: usize) -> Vec<Vec<usize>> {
    if widths.is_empty() {
        return Vec::new();
    }
    let step = batch_size.max(1);
    let mut order: Vec<usize> = (0..widths.len()).collect();
    order.sort_by_key(|&i| widths[i]);
    order.chunks(step).map(|c| c.to_vec()).collect()
}

pub(crate) fn ensure_shared_ort_env(runtime_lib_path: &Path) -> PlatformResult<&'static Environment> {
    let slot = GLOBAL_ORT_ENV.get_or_init(|| Mutex::new(None));
    let mut guard = slot
        .lock()
        .map_err(|_| PlatformError::Ocr("初始化离线推理运行环境锁异常".to_string()))?;
    if let Some(env) = *guard {
        return Ok(env);
    }
    let env = ort::init_from(runtime_lib_path)
        .map_err(|e| {
            PlatformError::Ocr(format!(
                "无法加载离线推理运行库 ({}): {e}",
                runtime_lib_path.display()
            ))
        })?
        .with_name("pinshot-ort")
        .build()
        .map_err(|e| PlatformError::Ocr(format!("初始化离线推理运行环境失败: {e}")))?;
    let leaked: &'static Environment = Box::leak(Box::new(env));
    *guard = Some(leaked);
    Ok(leaked)
}

fn ensure_ort_env(runtime_lib_path: &Path) -> PlatformResult<&'static Environment> {
    ensure_shared_ort_env(runtime_lib_path)
}

pub fn ppocr_model_dir(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join("ocr_models").join("ppocrv5")
}

/// Inspects whether a complete, valid PP-OCRv5 engine pack is installed under `app_data_dir`.
pub fn inspect_ppocr_install(app_data_dir: &Path) -> PpOcrInstallInfo {
    let dir = ppocr_model_dir(app_data_dir);
    let required = [ORT_RUNTIME_LIB_NAME, DET_FILE, REC_FILE, DICT_FILE];
    let mut all_present = true;
    let mut disk_bytes = 0u64;

    for name in &required {
        let p = dir.join(name);
        match fs::metadata(&p) {
            Ok(meta) if meta.is_file() && meta.len() > 1024 => {
                disk_bytes = disk_bytes.saturating_add(meta.len());
            }
            _ => {
                all_present = false;
            }
        }
    }
    if let Ok(meta) = fs::metadata(dir.join(CLS_FILE)) {
        if meta.is_file() {
            disk_bytes = disk_bytes.saturating_add(meta.len());
        }
    }

    let meta_version = fs::read_to_string(dir.join(INSTALLED_META_FILE))
        .ok()
        .and_then(|s| serde_json::from_str::<InstalledPpOcrMeta>(&s).ok())
        .map(|m| m.version)
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_PPOCR_VERSION.to_string());

    PpOcrInstallInfo {
        installed: all_present,
        version: if all_present { meta_version } else { String::new() },
        model_dir: dir,
        disk_bytes: if all_present { disk_bytes } else { 0 },
    }
}

pub fn sha256_hex_bytes(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    let mut hex = String::with_capacity(64);
    for b in digest {
        let _ = write!(hex, "{b:02x}");
    }
    hex
}

/// Verifies (when `expected_sha256` is non-empty) and extracts a PP-OCRv5 engine ZIP archive
/// safely into `<app_data_dir>/ocr_models/ppocrv5/` with strict filename allowlisting.
pub fn install_ppocr_pack_from_zip_bytes(
    app_data_dir: &Path,
    zip_bytes: &[u8],
    expected_sha256: Option<&str>,
    version_label: Option<&str>,
) -> PlatformResult<PpOcrInstallInfo> {
    let actual_sha = sha256_hex_bytes(zip_bytes);
    if let Some(exp) = expected_sha256.map(str::trim).filter(|s| !s.is_empty()) {
        if !actual_sha.eq_ignore_ascii_case(exp) {
            return Err(PlatformError::Ocr(format!(
                "高精度离线 OCR 引擎包 SHA-256 校验失败（期望 {exp}，实际 {actual_sha}），已拒绝安装"
            )));
        }
    }

    let cursor = Cursor::new(zip_bytes);
    let mut archive = ZipArchive::new(cursor)
        .map_err(|e| PlatformError::Ocr(format!("无法解压 OCR 引擎包（非有效 ZIP 文件）: {e}")))?;

    let target_dir = ppocr_model_dir(app_data_dir);
    let stage_dir = app_data_dir
        .join("ocr_models")
        .join(format!(".stage_{}", uuid::Uuid::new_v4().simple()));
    fs::create_dir_all(&stage_dir)
        .map_err(|e| PlatformError::Storage(format!("创建 OCR 临时目录失败: {e}")))?;

    let allowed_names = [
        "onnxruntime.dll",
        "libonnxruntime.dylib",
        "libonnxruntime.so",
        DET_FILE,
        REC_FILE,
        CLS_FILE,
        DICT_FILE,
    ];

    const MAX_PPOCR_ENTRY_BYTES: u64 = 96 * 1024 * 1024;
    let mut extracted_count = 0usize;
    let mut runtime_lib_sha256 = String::new();
    let extract_res: PlatformResult<()> = (|| {
        for idx in 0..archive.len() {
            let file = archive
                .by_index(idx)
                .map_err(|e| PlatformError::Ocr(format!("读取 ZIP 条目失败: {e}")))?;
            if file.is_dir() {
                continue;
            }
            let raw_name = file.name().replace('\\', "/");
            if raw_name.contains("..") {
                return Err(PlatformError::Ocr("检测到非法压缩包路径，已拒绝解压".to_string()));
            }
            let file_name = Path::new(&raw_name)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("");
            if !allowed_names.contains(&file_name) {
                continue;
            }
            let mut buf = Vec::with_capacity(file.size().min(16 * 1024 * 1024) as usize);
            file.take(MAX_PPOCR_ENTRY_BYTES + 1)
                .read_to_end(&mut buf)
                .map_err(|e| PlatformError::Ocr(format!("读取 {file_name} 失败: {e}")))?;
            if (buf.len() as u64) > MAX_PPOCR_ENTRY_BYTES {
                return Err(PlatformError::Ocr(format!(
                    "压缩包内文件 `{file_name}` 解压体积超过安全上限，已拒绝安装"
                )));
            }
            if file_name == ORT_RUNTIME_LIB_NAME {
                runtime_lib_sha256 = sha256_hex_bytes(&buf);
            }
            fs::write(stage_dir.join(file_name), &buf)
                .map_err(|e| PlatformError::Storage(format!("写入 {file_name} 失败: {e}")))?;
            extracted_count += 1;
        }
        Ok(())
    })();

    if let Err(err) = extract_res {
        let _ = fs::remove_dir_all(&stage_dir);
        return Err(err);
    }

    // Validate required files exist in staging directory before committing
    for req in [ORT_RUNTIME_LIB_NAME, DET_FILE, REC_FILE, DICT_FILE] {
        let p = stage_dir.join(req);
        if !p.is_file() || fs::metadata(&p).map(|m| m.len()).unwrap_or(0) <= 1024 {
            let _ = fs::remove_dir_all(&stage_dir);
            return Err(PlatformError::Ocr(format!(
                "引擎包缺少当前平台必需文件 `{req}`（共解压 {extracted_count} 个文件），请确认下载与本机系统/架构匹配的高精度 OCR 包"
            )));
        }
    }

    // Drop any cached ONNX sessions before replacing model files
    if let Ok(mut guard) = session_cache().lock() {
        *guard = None;
    }

    fs::create_dir_all(&target_dir)
        .map_err(|e| PlatformError::Storage(format!("创建 OCR 模型目录失败: {e}")))?;

    for name in [ORT_RUNTIME_LIB_NAME, DET_FILE, REC_FILE, CLS_FILE, DICT_FILE] {
        let src = stage_dir.join(name);
        if !src.is_file() {
            continue;
        }
        let dst = target_dir.join(name);
        if let Err(copy_err) = fs::copy(&src, &dst) {
            // If runtime DLL is already loaded in-process on Windows, keep the active on-disk DLL
            // and record its actual SHA-256 so the manifest stays consistent on next startup.
            if name == ORT_RUNTIME_LIB_NAME && dst.is_file() {
                if let Ok(existing_bytes) = fs::read(&dst) {
                    runtime_lib_sha256 = sha256_hex_bytes(&existing_bytes);
                }
                continue;
            }
            let _ = fs::remove_dir_all(&stage_dir);
            return Err(PlatformError::Storage(format!(
                "安装模型文件 {name} 失败: {copy_err}"
            )));
        }
    }

    let meta = InstalledPpOcrMeta {
        version: version_label
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(DEFAULT_PPOCR_VERSION)
            .to_string(),
        pack_sha256: actual_sha,
        runtime_lib_sha256,
        installed_at: now_epoch_ms(),
    };
    if let Ok(meta_json) = serde_json::to_string_pretty(&meta) {
        let _ = fs::write(target_dir.join(INSTALLED_META_FILE), meta_json);
    }
    let _ = fs::remove_dir_all(&stage_dir);

    Ok(inspect_ppocr_install(app_data_dir))
}

/// Unloads cached ONNX sessions and removes installed PP-OCRv5 model files to free disk space.
pub fn uninstall_ppocr_pack(app_data_dir: &Path) -> PlatformResult<()> {
    if let Ok(mut guard) = session_cache().lock() {
        *guard = None;
    }
    let dir = ppocr_model_dir(app_data_dir);
    if dir.exists() {
        for name in [DET_FILE, REC_FILE, CLS_FILE, DICT_FILE, INSTALLED_META_FILE] {
            let _ = fs::remove_file(dir.join(name));
        }
        // Best-effort remove runtime lib (may remain locked until restart if already loaded on Windows)
        let _ = fs::remove_file(dir.join(ORT_RUNTIME_LIB_NAME));
        let _ = fs::remove_dir_all(&dir);
    }
    Ok(())
}

/// Builds the CTC character table matching RapidOCR's `CTCLabelDecode`:
/// `[0] = "<blank>"`, `[1..=N] = lines of dict.txt`, `[N+1] = " "`.
pub fn parse_ppocr_dictionary(raw_dict: &str) -> Vec<String> {
    let mut table = Vec::with_capacity(18_400);
    table.push(String::new()); // index 0 = CTC blank
    for line in raw_dict.lines() {
        let cleaned = line.trim_end_matches('\r');
        table.push(cleaned.to_string());
    }
    table.push(" ".to_string()); // trailing space token
    table
}

fn build_ort_session(env: &Environment, model_path: &Path, threads: usize) -> ort::Result<Session> {
    let mut builder = Session::builder(env)?
        .with_optimization_level(GraphOptimizationLevel::All)?
        .with_intra_threads(threads)?;
    builder.commit_from_file(model_path)
}

fn load_or_get_sessions<'a>(
    guard: &'a mut Option<LoadedPpOcrSessions>,
    model_dir: &Path,
) -> PlatformResult<&'a mut LoadedPpOcrSessions> {
    let needs_reload = match guard.as_ref() {
        Some(loaded) => loaded.model_dir != model_dir,
        None => true,
    };

    if needs_reload {
        let lib_path = model_dir.join(ORT_RUNTIME_LIB_NAME);
        let det_path = model_dir.join(DET_FILE);
        let rec_path = model_dir.join(REC_FILE);
        let cls_path = model_dir.join(CLS_FILE);
        let dict_path = model_dir.join(DICT_FILE);

        if !lib_path.is_file() || !det_path.is_file() || !rec_path.is_file() || !dict_path.is_file() {
            return Err(PlatformError::Ocr(
                "尚未安装高精度离线 OCR 引擎包（PP-OCRv5），请在设置中心或 OCR 窗口点击一键安装".to_string(),
            ));
        }

        // Verify runtime library integrity against installed manifest before dynamic loading.
        let meta_path = model_dir.join(INSTALLED_META_FILE);
        let installed_meta: InstalledPpOcrMeta = fs::read_to_string(&meta_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .ok_or_else(|| {
                PlatformError::Ocr(
                    "高精度 OCR 引擎包缺少完整性清单，请重新安装官方引擎包".to_string(),
                )
            })?;
        let expected_rt_sha = installed_meta.runtime_lib_sha256.trim();
        if expected_rt_sha.is_empty() {
            return Err(PlatformError::Ocr(
                "高精度 OCR 引擎包缺少运行库完整性摘要，已阻止加载，请重新安装".to_string(),
            ));
        }
        let rt_bytes = fs::read(&lib_path)
            .map_err(|e| PlatformError::Ocr(format!("读取推理运行库失败: {e}")))?;
        let actual_rt_sha = sha256_hex_bytes(&rt_bytes);
        if !actual_rt_sha.eq_ignore_ascii_case(expected_rt_sha) {
            return Err(PlatformError::Ocr(
                "高精度 OCR 推理运行库 SHA-256 完整性校验失败，已阻止加载，请重新安装".to_string(),
            ));
        }

        let env = ensure_ort_env(&lib_path)?;
        let threads = std::thread::available_parallelism()
            .map(|n| n.get().clamp(2, 6))
            .unwrap_or(4);

        let det = build_ort_session(env, &det_path, threads)
            .map_err(|e| PlatformError::Ocr(format!("加载 PP-OCRv5 文本检测模型失败: {e}")))?;

        let rec = build_ort_session(env, &rec_path, threads)
            .map_err(|e| PlatformError::Ocr(format!("加载 PP-OCRv5 文本识别模型失败: {e}")))?;

        let cls = if cls_path.is_file() {
            build_ort_session(env, &cls_path, 2).ok()
        } else {
            None
        };

        let raw_dict = fs::read_to_string(&dict_path)
            .map_err(|e| PlatformError::Ocr(format!("读取 PP-OCRv5 词表失败: {e}")))?;
        let charset = parse_ppocr_dictionary(&raw_dict);

        *guard = Some(LoadedPpOcrSessions {
            model_dir: model_dir.to_path_buf(),
            det,
            cls,
            rec,
            charset,
        });
    }

    guard
        .as_mut()
        .ok_or_else(|| PlatformError::Ocr("PP-OCRv5 会话初始化异常".to_string()))
}

/// Converts an `RgbaFrame` into a contiguous NCHW `[1, 3, H, W]` BGR `f32` tensor normalized
/// with ImageNet mean/std (`mean = [0.485, 0.456, 0.406]`, `std = [0.229, 0.224, 0.225]`),
/// matching RapidOCR / PaddleOCR PP-OCRv5 DBNet `det.onnx` preprocessing.
fn rgba_to_bgr_chw_imagenet_norm(frame: &RgbaFrame) -> (Vec<usize>, Vec<f32>) {
    let w = frame.width as usize;
    let h = frame.height as usize;
    let plane = w * h;
    let mut data = vec![0.0f32; 3 * plane];
    let inv255 = 1.0f32 / 255.0f32;
    for y in 0..h {
        let src_row = y * w * 4;
        let dst_row = y * w;
        for x in 0..w {
            let si = src_row + x * 4;
            let di = dst_row + x;
            // BGR channel order with standard PaddleOCR DBNet ImageNet normalization
            let b = f32::from(frame.rgba[si + 2]) * inv255;
            let g = f32::from(frame.rgba[si + 1]) * inv255;
            let r = f32::from(frame.rgba[si]) * inv255;
            data[di] = (b - 0.485) / 0.229;
            data[plane + di] = (g - 0.456) / 0.224;
            data[2 * plane + di] = (r - 0.406) / 0.225;
        }
    }
    (vec![1, 3, h, w], data)
}

/// Converts an `RgbaFrame` into a contiguous NCHW `[1, 3, H, W]` BGR `f32` tensor normalized
/// to `[-1.0, 1.0]` (`(px / 255.0 - 0.5) / 0.5`), matching RapidOCR PP-OCRv5 `cls`/`rec` preprocessing.
fn rgba_to_bgr_chw_norm(frame: &RgbaFrame, pad_right_to_w: Option<u32>) -> (Vec<usize>, Vec<f32>) {
    let src_w = frame.width as usize;
    let src_h = frame.height as usize;
    let dst_w = pad_right_to_w.map(|v| (v as usize).max(src_w)).unwrap_or(src_w);
    let plane = src_h * dst_w;
    let mut data = vec![0.0f32; 3 * plane];

    let scale = 1.0f32 / 127.5f32;
    for y in 0..src_h {
        let src_row = y * src_w * 4;
        let dst_row = y * dst_w;
        for x in 0..src_w {
            let si = src_row + x * 4;
            let di = dst_row + x;
            // BGR channel order (OpenCV / RapidOCR convention)
            data[di] = f32::from(frame.rgba[si + 2]) * scale - 1.0;
            data[plane + di] = f32::from(frame.rgba[si + 1]) * scale - 1.0;
            data[2 * plane + di] = f32::from(frame.rgba[si]) * scale - 1.0;
        }
    }

    (vec![1, 3, src_h, dst_w], data)
}

/// Computes DBNet `det` dimensions (multiples of 32, minimum 32, capped safely at 1920px).
pub fn compute_det_resize_dims(width: u32, height: u32) -> (u32, u32) {
    let w = width.max(1);
    let h = height.max(1);
    let min_side = w.min(h);
    let max_side = w.max(h);

    let mut ratio = if min_side < 736 {
        736.0 / f64::from(min_side)
    } else {
        1.0
    };
    if f64::from(max_side) * ratio > 1920.0 {
        ratio = 1920.0 / f64::from(max_side);
    }

    let rw = (((f64::from(w) * ratio) / 32.0).round() as u32)
        .saturating_mul(32)
        .clamp(32, 1920);
    let rh = (((f64::from(h) * ratio) / 32.0).round() as u32)
        .saturating_mul(32)
        .clamp(32, 1920);
    (rw, rh)
}

/// Pure-Rust DBNet probability map post-processor:
/// 1. Thresholds `prob > thresh` (0.30) and applies 3×3 binary dilation.
/// 2. Extracts connected components via 4-connected BFS.
/// 3. Computes mean probability score over each component (`>= box_thresh`) and applies DB unclip
///    expansion (`area * unclip_ratio / perimeter`), mapping boxes back into `padded_w × padded_h`.
#[allow(clippy::too_many_arguments)]
pub fn extract_dbnet_boxes(
    prob_map: &[f32],
    map_w: usize,
    map_h: usize,
    padded_w: u32,
    padded_h: u32,
    thresh: f32,
    box_thresh: f32,
    unclip_ratio: f32,
) -> Vec<RectArea> {
    if map_w == 0 || map_h == 0 || prob_map.len() < map_w * map_h {
        return Vec::new();
    }

    // Step 1: Binary threshold + 3x3 dilation (reconnecting split strokes horizontally & vertically)
    let mut bin = vec![0u8; map_w * map_h];
    for (idx, &p) in prob_map.iter().take(map_w * map_h).enumerate() {
        if p > thresh {
            bin[idx] = 1;
        }
    }
    let mut dilated = vec![0u8; map_w * map_h];
    for y in 0..map_h {
        let y0 = y.saturating_sub(1);
        let y1 = (y + 1).min(map_h - 1);
        for x in 0..map_w {
            if bin[y * map_w + x] == 0 {
                continue;
            }
            let x0 = x.saturating_sub(1);
            let x1 = (x + 1).min(map_w - 1);
            for ny in y0..=y1 {
                let row = ny * map_w;
                for nx in x0..=x1 {
                    dilated[row + nx] = 1;
                }
            }
        }
    }

    // Step 2: Connected components via BFS
    let mut visited = vec![false; map_w * map_h];
    let mut queue = VecDeque::with_capacity(256);
    let mut boxes = Vec::new();
    let sx = f64::from(padded_w) / (map_w as f64);
    let sy = f64::from(padded_h) / (map_h as f64);

    for start_y in 0..map_h {
        for start_x in 0..map_w {
            let start_idx = start_y * map_w + start_x;
            if dilated[start_idx] == 0 || visited[start_idx] {
                continue;
            }
            visited[start_idx] = true;
            queue.clear();
            queue.push_back((start_x, start_y));

            let mut min_x = start_x;
            let mut max_x = start_x;
            let mut min_y = start_y;
            let mut max_y = start_y;
            let mut area = 0usize;
            let mut prob_sum = 0.0f64;

            while let Some((cx, cy)) = queue.pop_front() {
                let cidx = cy * map_w + cx;
                area += 1;
                prob_sum += f64::from(prob_map[cidx]);
                min_x = min_x.min(cx);
                max_x = max_x.max(cx);
                min_y = min_y.min(cy);
                max_y = max_y.max(cy);

                if cx > 0 {
                    let ni = cidx - 1;
                    if dilated[ni] != 0 && !visited[ni] {
                        visited[ni] = true;
                        queue.push_back((cx - 1, cy));
                    }
                }
                if cx + 1 < map_w {
                    let ni = cidx + 1;
                    if dilated[ni] != 0 && !visited[ni] {
                        visited[ni] = true;
                        queue.push_back((cx + 1, cy));
                    }
                }
                if cy > 0 {
                    let ni = cidx - map_w;
                    if dilated[ni] != 0 && !visited[ni] {
                        visited[ni] = true;
                        queue.push_back((cx, cy - 1));
                    }
                }
                if cy + 1 < map_h {
                    let ni = cidx + map_w;
                    if dilated[ni] != 0 && !visited[ni] {
                        visited[ni] = true;
                        queue.push_back((cx, cy + 1));
                    }
                }
            }

            let bw = max_x - min_x + 1;
            let bh = max_y - min_y + 1;
            if area < 10 || bw < 3 || bh < 3 {
                continue;
            }
            let mean_score = (prob_sum / area as f64) as f32;
            if mean_score < box_thresh {
                continue;
            }

            // DB unclip distance using bounding box area & perimeter
            let box_area = (bw * bh) as f64;
            let perimeter = 2.0 * ((bw + bh) as f64);
            let dist = (box_area * f64::from(unclip_ratio)) / perimeter.max(1.0);
            let pad_x = (dist * 1.25 + 2.5).min((bh as f64) * 1.45);
            let pad_y = (dist * 0.78 + 1.0).min((bh as f64) * 0.75);

            let fx0 = ((min_x as f64) - pad_x).max(0.0) * sx;
            let fy0 = ((min_y as f64) - pad_y).max(0.0) * sy;
            let fx1 = (((max_x + 1) as f64) + pad_x).min(map_w as f64) * sx;
            let fy1 = (((max_y + 1) as f64) + pad_y).min(map_h as f64) * sy;

            let x0 = (fx0.floor() as i32).clamp(0, padded_w.saturating_sub(1) as i32);
            let y0 = (fy0.floor() as i32).clamp(0, padded_h.saturating_sub(1) as i32);
            let x1 = (fx1.ceil() as i32).clamp(x0 + 1, padded_w as i32);
            let y1 = (fy1.ceil() as i32).clamp(y0 + 1, padded_h as i32);

            boxes.push(RectArea {
                x: x0,
                y: y0,
                width: (x1 - x0) as u32,
                height: (y1 - y0) as u32,
            });
            if boxes.len() >= 1000 {
                break;
            }
        }
    }

    // Sort in reading order: row-banded top-to-bottom, then left-to-right
    boxes.sort_by(|a, b| {
        let cy_a = a.y + (a.height as i32) / 2;
        let cy_b = b.y + (b.height as i32) / 2;
        let tol = (a.height.min(b.height) as i32 / 2).max(8);
        if (cy_a - cy_b).abs() <= tol {
            a.x.cmp(&b.x)
        } else {
            cy_a.cmp(&cy_b)
        }
    });
    boxes
}

fn rotate_rgba_180(frame: &RgbaFrame) -> RgbaFrame {
    let w = frame.width as usize;
    let h = frame.height as usize;
    let mut out = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let si = (y * w + x) * 4;
            let di = ((h - 1 - y) * w + (w - 1 - x)) * 4;
            out[di..di + 4].copy_from_slice(&frame.rgba[si..si + 4]);
        }
    }
    RgbaFrame {
        width: frame.width,
        height: frame.height,
        rgba: out,
    }
}

/// Decodes a PP-OCRv5 CTC logits/probabilities slice `[T, C]` greedily into `(text, avg_confidence)`.
pub fn ctc_greedy_decode(
    probs: &[f32],
    timesteps: usize,
    classes: usize,
    charset: &[String],
) -> (String, f32) {
    if timesteps == 0 || classes == 0 || probs.len() < timesteps * classes {
        return (String::new(), 0.0);
    }
    let mut text = String::new();
    let mut conf_sum = 0.0f64;
    let mut conf_cnt = 0usize;
    let mut prev_idx = 0usize;

    for t in 0..timesteps {
        let row = &probs[t * classes..(t + 1) * classes];
        let mut best_idx = 0usize;
        let mut best_val = f32::NEG_INFINITY;
        for (c, &val) in row.iter().enumerate() {
            if val > best_val {
                best_val = val;
                best_idx = c;
            }
        }
        if best_idx > 0 && best_idx != prev_idx {
            if let Some(tok) = charset.get(best_idx) {
                text.push_str(tok);
                conf_sum += f64::from(best_val.clamp(0.0, 1.0));
                conf_cnt += 1;
            }
        }
        prev_idx = best_idx;
    }

    let avg_conf = if conf_cnt > 0 {
        (conf_sum / conf_cnt as f64) as f32
    } else {
        0.0
    };
    (text, avg_conf)
}

fn recognize_ppocr_single_tile(
    sessions: &mut LoadedPpOcrSessions,
    tile: &RgbaFrame,
    x_offset: i32,
    y_offset: i32,
) -> PlatformResult<Vec<OcrTextBlock>> {
    let (bg_rgba, _) = sample_edge_background_rgba(tile);
    let pad_px = 16u32;
    let padded = pad_rgba_frame(tile, pad_px, bg_rgba);

    let (det_w, det_h) = compute_det_resize_dims(padded.width, padded.height);
    let det_img = resize_rgba_bicubic(&padded, det_w, det_h);
    let (det_shape, det_data) = rgba_to_bgr_chw_imagenet_norm(&det_img);
    let det_tensor = Tensor::from_array((det_shape, det_data))
        .map_err(|e| PlatformError::Ocr(format!("构建检测输入张量失败: {e}")))?;

    let detected_boxes = {
        let outputs = sessions
            .det
            .run(ort::inputs![det_tensor])
            .map_err(|e| PlatformError::Ocr(format!("PP-OCRv5 文本检测推理失败: {e}")))?;
        let (out_shape, out_slice) = outputs[0]
            .try_extract_tensor::<f32>()
            .map_err(|e| PlatformError::Ocr(format!("读取文本检测输出失败: {e}")))?;
        let dims: &[i64] = out_shape;
        if dims.len() < 4 {
            return Ok(Vec::new());
        }
        let map_h = dims[2].max(0) as usize;
        let map_w = dims[3].max(0) as usize;
        extract_dbnet_boxes(
            out_slice,
            map_w,
            map_h,
            padded.width,
            padded.height,
            0.30,
            0.50,
            1.55,
        )
    };

    let pad_i32 = pad_px as i32;
    let rec_h = 48u32;

    struct PreparedCrop {
        orig_idx: usize,
        box_rect: RectArea,
        crop: RgbaFrame,
        scaled_w: u32,
    }

    let mut prepared: Vec<PreparedCrop> = Vec::with_capacity(detected_boxes.len());
    for (orig_idx, box_rect) in detected_boxes.into_iter().enumerate() {
        let Ok(mut crop) = crop_rgba(&padded, box_rect) else {
            continue;
        };
        if crop.width < 4 || crop.height < 4 {
            continue;
        }

        // Optional 180° orientation check via PP-LCNet textline_ori_cls (80×160)
        if let Some(cls_sess) = sessions.cls.as_mut() {
            let aspect = f64::from(crop.width) / f64::from(crop.height.max(1));
            if aspect >= 1.4 {
                let cls_h = 80u32;
                let cls_w = ((f64::from(cls_h) * aspect).ceil() as u32).clamp(8, 160);
                let cls_img = resize_rgba_bicubic(&crop, cls_w, cls_h);
                let (cls_shape, cls_data) = rgba_to_bgr_chw_norm(&cls_img, Some(160));
                if let Ok(cls_tensor) = Tensor::from_array((cls_shape, cls_data)) {
                    if let Ok(cls_out) = cls_sess.run(ort::inputs![cls_tensor]) {
                        if let Ok((_, cls_probs)) = cls_out[0].try_extract_tensor::<f32>() {
                            if cls_probs.len() >= 2 && cls_probs[1] > 0.90 && cls_probs[1] > cls_probs[0] {
                                crop = rotate_rgba_180(&crop);
                            }
                        }
                    }
                }
            }
        }

        let rec_ratio = f64::from(crop.width) / f64::from(crop.height.max(1));
        let scaled_w = ((f64::from(rec_h) * rec_ratio).ceil() as u32).clamp(8, 2048);
        prepared.push(PreparedCrop {
            orig_idx,
            box_rect,
            crop,
            scaled_w,
        });
    }

    // Batched text recognition via PP-OCRv5 rec_mobile sorted by width to minimize padding waste
    let widths: Vec<u32> = prepared.iter().map(|p| p.scaled_w).collect();
    let batches = plan_rec_batches(&widths, REC_BATCH_SIZE);
    let mut indexed_blocks: Vec<(usize, OcrTextBlock)> = Vec::with_capacity(prepared.len());

    for batch in batches {
        let batch_len = batch.len();
        let tensor_w = batch
            .iter()
            .map(|&i| prepared[i].scaled_w)
            .max()
            .unwrap_or(320)
            .max(320);

        let per_sample = 3 * (rec_h as usize) * (tensor_w as usize);
        let mut batch_data = Vec::with_capacity(batch_len * per_sample);
        for &crop_idx in &batch {
            let item = &prepared[crop_idx];
            let rec_img = resize_rgba_bicubic(&item.crop, item.scaled_w, rec_h);
            let (_, sample_data) = rgba_to_bgr_chw_norm(&rec_img, Some(tensor_w));
            batch_data.extend_from_slice(&sample_data);
        }

        let rec_tensor = match Tensor::from_array((
            vec![batch_len, 3, rec_h as usize, tensor_w as usize],
            batch_data,
        )) {
            Ok(t) => t,
            Err(_) => continue,
        };

        let outputs = match sessions.rec.run(ort::inputs![rec_tensor]) {
            Ok(o) => o,
            Err(_) => continue,
        };
        let Ok((out_shape, out_slice)) = outputs[0].try_extract_tensor::<f32>() else {
            continue;
        };
        let dims: &[i64] = out_shape;
        if dims.len() < 3 {
            continue;
        }
        let out_b = dims[0].max(0) as usize;
        let timesteps = dims[1].max(0) as usize;
        let classes = dims[2].max(0) as usize;
        let stride = timesteps.saturating_mul(classes);
        if stride == 0 {
            continue;
        }

        for (bi, &crop_idx) in batch.iter().enumerate() {
            if bi >= out_b {
                break;
            }
            let start = bi * stride;
            let end = start + stride;
            if end > out_slice.len() {
                break;
            }
            let (text, conf) =
                ctc_greedy_decode(&out_slice[start..end], timesteps, classes, &sessions.charset);
            let trimmed = text.trim();
            if trimmed.is_empty() || conf < 0.42 {
                continue;
            }

            let item = &prepared[crop_idx];
            // Unpad back into original tile coordinates + global tile offset
            let ux0 = (item.box_rect.x - pad_i32).clamp(0, tile.width.saturating_sub(1) as i32);
            let uy0 = (item.box_rect.y - pad_i32).clamp(0, tile.height.saturating_sub(1) as i32);
            let ux1 = (item.box_rect.x + item.box_rect.width as i32 - pad_i32)
                .clamp(ux0 + 1, tile.width as i32);
            let uy1 = (item.box_rect.y + item.box_rect.height as i32 - pad_i32)
                .clamp(uy0 + 1, tile.height as i32);

            indexed_blocks.push((
                item.orig_idx,
                OcrTextBlock {
                    id: format!("ppocr_{}", item.orig_idx),
                    text: trimmed.to_string(),
                    bounds: RectArea {
                        x: ux0.saturating_add(x_offset),
                        y: uy0.saturating_add(y_offset),
                        width: (ux1 - ux0).max(1) as u32,
                        height: (uy1 - uy0).max(1) as u32,
                    },
                    confidence: conf,
                },
            ));
        }
    }

    indexed_blocks.sort_by_key(|(orig_idx, _)| *orig_idx);
    let blocks: Vec<OcrTextBlock> = indexed_blocks.into_iter().map(|(_, blk)| blk).collect();
    Ok(blocks)
}

/// Runs in-process high-precision offline PaddleOCR PP-OCRv5 Mobile inference via ONNX Runtime.
pub fn recognize_rgba_ppocr(
    app_data_dir: &Path,
    frame: &RgbaFrame,
    source_frame_id: &str,
) -> PlatformResult<OcrResultData> {
    let started = Instant::now();
    if frame.width == 0 || frame.height == 0 {
        return Err(PlatformError::Ocr("待识别图像为空".to_string()));
    }

    let model_dir = ppocr_model_dir(app_data_dir);
    let mut cache_guard = session_cache()
        .lock()
        .map_err(|_| PlatformError::Ocr("PP-OCRv5 会话锁异常".to_string()))?;
    let sessions = load_or_get_sessions(&mut cache_guard, &model_dir)?;
    LAST_USED_MS.store(now_epoch_ms(), Ordering::SeqCst);

    let tiles = compute_ocr_2d_tiles(frame.width, frame.height, 1800);
    let mut blocks = if tiles.len() <= 1 {
        recognize_ppocr_single_tile(sessions, frame, 0, 0)?
    } else {
        let mut all = Vec::new();
        for tile_rect in tiles {
            if let Ok(tile_frame) = crop_rgba(frame, tile_rect) {
                if let Ok(mut tile_blocks) =
                    recognize_ppocr_single_tile(sessions, &tile_frame, tile_rect.x, tile_rect.y)
                {
                    all.append(&mut tile_blocks);
                }
            }
        }
        merge_tiled_ocr_blocks(all)
    };
    LAST_USED_MS.store(now_epoch_ms(), Ordering::SeqCst);

    for (idx, blk) in blocks.iter_mut().enumerate() {
        blk.id = format!("ppocr_{idx}");
    }

    let full_text = blocks
        .iter()
        .map(|b| b.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let char_count = full_text.chars().filter(|c| !c.is_whitespace()).count();
    let line_count = blocks.len();

    Ok(OcrResultData {
        result_id: format!("ocr_{}", uuid::Uuid::new_v4().simple()),
        source_frame_id: source_frame_id.to_string(),
        source_width: frame.width,
        source_height: frame.height,
        full_text,
        blocks,
        char_count,
        line_count,
        elapsed_ms: started.elapsed().as_millis() as u64,
        engine_name: "PaddleOCR PP-OCRv5 高精度离线引擎".to_string(),
        language_used: "multi".to_string(),
        enhanced_applied: true,
        created_at: now_epoch_ms(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dictionary_and_ctc_greedy_decode_match_rapidocr_contract() {
        let dict = parse_ppocr_dictionary("瞬\n贴\nA\nB\n");
        assert_eq!(dict.len(), 6); // blank + 4 chars + trailing space
        assert_eq!(dict[0], "");
        assert_eq!(dict[1], "瞬");
        assert_eq!(dict[2], "贴");
        assert_eq!(dict[5], " ");

        // Sequence of timesteps: [1 (瞬), 1 (dup), 0 (blank), 2 (贴), 5 (space), 3 (A), 4 (B)]
        let classes = 6usize;
        let indices = [1usize, 1, 0, 2, 5, 3, 4];
        let mut probs = vec![0.01f32; indices.len() * classes];
        for (t, &idx) in indices.iter().enumerate() {
            probs[t * classes + idx] = 0.95;
        }
        let (decoded, conf) = ctc_greedy_decode(&probs, indices.len(), classes, &dict);
        assert_eq!(decoded, "瞬贴 AB");
        assert!(conf > 0.94);
    }

    #[test]
    fn dbnet_extracts_horizontal_line_boxes_sorted_in_reading_order() {
        let map_w = 64usize;
        let map_h = 64usize;
        let mut prob = vec![0.05f32; map_w * map_h];
        // Line 1 at y=10..16, x=8..40
        for y in 10..16 {
            for x in 8..40 {
                prob[y * map_w + x] = 0.92;
            }
        }
        // Line 2 at y=36..42, x=8..36
        for y in 36..42 {
            for x in 8..36 {
                prob[y * map_w + x] = 0.88;
            }
        }
        let boxes = extract_dbnet_boxes(&prob, map_w, map_h, 640, 640, 0.30, 0.48, 1.6);
        assert_eq!(boxes.len(), 2);
        assert!(boxes[0].y < boxes[1].y);
        assert!(boxes[0].width > 200);
    }

    #[test]
    fn compute_det_resize_dims_are_always_multiples_of_32() {
        for (w, h) in [(120, 40), (800, 600), (2560, 1440), (300, 1800)] {
            let (rw, rh) = compute_det_resize_dims(w, h);
            assert_eq!(rw % 32, 0);
            assert_eq!(rh % 32, 0);
            assert!((32..=1920).contains(&rw));
            assert!((32..=1920).contains(&rh));
        }
    }

    #[test]
    fn plan_rec_batches_sorts_by_width_and_covers_all_indices_exactly_once() {
        assert!(plan_rec_batches(&[], 6).is_empty());
        let widths = [420u32, 80, 960, 140, 310, 600, 95, 500];
        let batches = plan_rec_batches(&widths, 3);
        assert_eq!(batches.len(), 3);
        assert_eq!(batches[0].len(), 3);
        assert_eq!(batches[1].len(), 3);
        assert_eq!(batches[2].len(), 2);

        let flat: Vec<usize> = batches.iter().flatten().copied().collect();
        assert_eq!(flat.len(), widths.len());
        // Sorted non-decreasing by width
        for pair in flat.windows(2) {
            assert!(widths[pair[0]] <= widths[pair[1]]);
        }
        let mut sorted_ids = flat;
        sorted_ids.sort_unstable();
        assert_eq!(sorted_ids, (0..widths.len()).collect::<Vec<_>>());
    }
}
