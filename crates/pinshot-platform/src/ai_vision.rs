use crate::common::{now_epoch_ms, PlatformError, PlatformResult, RgbaFrame};
use crate::ocr_preprocess::resize_rgba_bicubic;
use crate::ppocr_engine::{
    ppocr_model_dir, sha256_hex_bytes, InstalledPpOcrMeta, ORT_RUNTIME_LIB_NAME,
};
use image::{imageops::FilterType, RgbaImage};
use ort::{
    environment::Environment,
    session::{builder::GraphOptimizationLevel, Session},
    value::{Outlet, Tensor, TensorElementType},
};
use pinshot_core::types::RectArea;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use zip::ZipArchive;

pub const DEFAULT_VISION_PACK_BASE_URL: &str = "https://fwpt.cn/downloads/pinshot-models";
pub const DEFAULT_VISION_MANIFEST_URL: &str =
    "https://fwpt.cn/downloads/pinshot-models/manifest.json";
pub const MAX_VISION_PACK_BYTES: u64 = 160 * 1024 * 1024;
pub const MAX_VISION_RUNTIME_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_SUPER_RES_EDGE: u32 = 4096;
pub const SUPER_RES_TILE_SIZE: usize = 256;
pub const SUPER_RES_TILE_OVERLAP: usize = 24;

const PACK_META_FILE: &str = "vision_packs_meta.json";
const PPOCR_META_FILE: &str = "installed.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VisionPackId {
    SuperRes,
    PortraitMatte,
    SmartInpaint,
}

impl VisionPackId {
    pub const ALL: [Self; 3] = [Self::SuperRes, Self::PortraitMatte, Self::SmartInpaint];

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "super_res" | "superres" | "super-res" | "upscale" => Some(Self::SuperRes),
            "portrait_matte" | "portraitmatte" | "portrait-matte" | "matte" | "cutout" => {
                Some(Self::PortraitMatte)
            }
            "smart_inpaint" | "smartinpaint" | "smart-inpaint" | "inpaint" | "eraser" => {
                Some(Self::SmartInpaint)
            }
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::SuperRes => "super_res",
            Self::PortraitMatte => "portrait_matte",
            Self::SmartInpaint => "smart_inpaint",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::SuperRes => "画质超清放大包",
            Self::PortraitMatte => "发丝级智能抠图包",
            Self::SmartInpaint => "复杂背景无痕消除包",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::SuperRes => "画质超清放大（2× / 4×）与模糊细节修复，放大后纹理更清晰自然",
            Self::PortraitMatte => "发丝级人像/商品抠图，精细保留发丝、透明玻璃与复杂边缘",
            Self::SmartInpaint => "复杂背景无痕消除，自然补全水印、路人与杂物遮挡区域",
        }
    }

    pub fn size_label(self) -> &'static str {
        match self {
            Self::SuperRes => "5.2 MB",
            Self::PortraitMatte => "4.4 MB",
            Self::SmartInpaint => "28.2 MB",
        }
    }

    pub fn file_name(self) -> &'static str {
        match self {
            Self::SuperRes => "pinshot_superres_x2.onnx",
            Self::PortraitMatte => "pinshot_matte_lite.onnx",
            Self::SmartInpaint => "pinshot_inpaint_lite.onnx",
        }
    }

    pub fn default_download_url(self) -> String {
        format!("{DEFAULT_VISION_PACK_BASE_URL}/{}", self.file_name())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VisionPackStatus {
    pub id: VisionPackId,
    pub display_name: String,
    pub description: String,
    pub size_label: String,
    pub file_name: String,
    pub download_url: String,
    pub installed: bool,
    pub runtime_ready: bool,
    pub disk_bytes: u64,
    pub file_path: String,
    pub sha256: String,
    pub installed_at: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct VisionManifestPackEntry {
    pub id: String,
    pub file_name: String,
    pub url: String,
    #[serde(alias = "bytes", alias = "size_bytes")]
    pub size_bytes: u64,
    pub size_label: String,
    pub sha256: String,
    pub license: String,
    pub scale: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct VisionManifestRuntimeEntry {
    pub file_name: String,
    pub url: String,
    #[serde(alias = "bytes", alias = "size_bytes")]
    pub size_bytes: u64,
    pub size_label: String,
    pub sha256: String,
    pub runtime_lib: String,
    pub runtime_lib_sha256: String,
    pub runtime_lib_bytes: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct VisionPacksManifest {
    pub version: String,
    pub ort_api_version: u32,
    pub updated_at: String,
    pub packs: HashMap<String, VisionManifestPackEntry>,
    pub runtimes: HashMap<String, VisionManifestRuntimeEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct StoredVisionPackEntry {
    pub sha256: String,
    pub installed_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct StoredVisionPacksMeta {
    pub packs: HashMap<String, StoredVisionPackEntry>,
    pub runtime_lib_sha256: String,
    pub runtime_installed_at: u64,
    pub manifest_size_labels: HashMap<String, String>,
}

struct CachedVisionSession {
    model_path: PathBuf,
    model_sha256: String,
    session: Session,
}

static VISION_SESSIONS: OnceLock<Mutex<HashMap<VisionPackId, CachedVisionSession>>> =
    OnceLock::new();

fn session_map() -> &'static Mutex<HashMap<VisionPackId, CachedVisionSession>> {
    VISION_SESSIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn vision_models_dir(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join("vision_models")
}

pub fn is_valid_sha256_hex(raw: &str) -> bool {
    let trimmed = raw.trim();
    trimmed.len() == 64 && trimmed.bytes().all(|b| b.is_ascii_hexdigit())
}

fn runtime_lib_candidates_with_expected_sha(app_data_dir: &Path) -> Vec<(PathBuf, String)> {
    let mut out = Vec::with_capacity(2);

    let vdir = vision_models_dir(app_data_dir);
    let vlib = vdir.join(ORT_RUNTIME_LIB_NAME);
    if fs::metadata(&vlib).is_ok_and(|m| m.is_file() && m.len() > 1024) {
        let meta = load_meta(&vdir);
        if is_valid_sha256_hex(&meta.runtime_lib_sha256) {
            out.push((vlib, meta.runtime_lib_sha256));
        }
    }

    let odir = ppocr_model_dir(app_data_dir);
    let olib = odir.join(ORT_RUNTIME_LIB_NAME);
    if fs::metadata(&olib).is_ok_and(|m| m.is_file() && m.len() > 1024) {
        let ppocr_sha = fs::read_to_string(odir.join(PPOCR_META_FILE))
            .ok()
            .and_then(|s| serde_json::from_str::<InstalledPpOcrMeta>(&s).ok())
            .map(|m| m.runtime_lib_sha256)
            .unwrap_or_default();
        if is_valid_sha256_hex(&ppocr_sha) {
            out.push((olib, ppocr_sha));
        }
    }

    out
}

/// Fast check returning an installed runtime library path that has a recorded SHA-256 digest.
pub fn find_ort_runtime_lib(app_data_dir: &Path) -> Option<PathBuf> {
    runtime_lib_candidates_with_expected_sha(app_data_dir)
        .into_iter()
        .next()
        .map(|(path, _)| path)
}

/// Verifies the on-disk SHA-256 digest of any candidate runtime library before loading it.
pub fn verify_ort_runtime_lib(app_data_dir: &Path) -> Option<PathBuf> {
    for (candidate, expected_sha) in runtime_lib_candidates_with_expected_sha(app_data_dir) {
        let Ok(bytes) = fs::read(&candidate) else {
            continue;
        };
        if sha256_hex_bytes(&bytes).eq_ignore_ascii_case(expected_sha.trim()) {
            return Some(candidate);
        }
    }
    None
}

/// Verifies SHA-256 checksums and installs the platform runtime library (either raw shared library
/// bytes or a ZIP archive containing `ORT_RUNTIME_LIB_NAME`) into `<app_data_dir>/vision_models/`.
pub fn install_vision_runtime_from_bytes(
    app_data_dir: &Path,
    payload_bytes: &[u8],
    expected_archive_sha256: Option<&str>,
    expected_lib_sha256: Option<&str>,
) -> PlatformResult<PathBuf> {
    if payload_bytes.len() <= 64 {
        return Err(PlatformError::Storage(
            "离线加速组件内容不完整或已损坏，无法安装".to_string(),
        ));
    }
    if (payload_bytes.len() as u64) > MAX_VISION_RUNTIME_BYTES {
        return Err(PlatformError::Storage(
            "离线加速组件体积超出安全上限，已中止安装".to_string(),
        ));
    }

    if let Some(exp) = expected_archive_sha256
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if !is_valid_sha256_hex(exp) {
            return Err(PlatformError::Storage(
                "离线加速组件缺少有效校验指纹，已拒绝安装".to_string(),
            ));
        }
        let actual = sha256_hex_bytes(payload_bytes);
        if !actual.eq_ignore_ascii_case(exp) {
            return Err(PlatformError::Storage(
                "离线加速组件完整性校验失败，请重试下载".to_string(),
            ));
        }
    }

    let lib_bytes: Vec<u8> = if payload_bytes.starts_with(b"PK\x03\x04") {
        let cursor = Cursor::new(payload_bytes);
        let mut archive = ZipArchive::new(cursor).map_err(|e| {
            PlatformError::Storage(format!("无法解压离线加速组件压缩包: {e}"))
        })?;
        let mut extracted: Option<Vec<u8>> = None;
        for idx in 0..archive.len() {
            let file = archive
                .by_index(idx)
                .map_err(|e| PlatformError::Storage(format!("读取加速组件压缩包条目失败: {e}")))?;
            if file.is_dir() {
                continue;
            }
            let raw_name = file.name().replace('\\', "/");
            if raw_name.contains("..") {
                return Err(PlatformError::Storage(
                    "检测到非法压缩包路径，已拒绝解压".to_string(),
                ));
            }
            let file_name = Path::new(&raw_name)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("");
            if file_name != ORT_RUNTIME_LIB_NAME {
                continue;
            }
            let mut buf = Vec::with_capacity(file.size().min(16 * 1024 * 1024) as usize);
            file.take(MAX_VISION_RUNTIME_BYTES + 1)
                .read_to_end(&mut buf)
                .map_err(|e| PlatformError::Storage(format!("解压加速组件失败: {e}")))?;
            if (buf.len() as u64) > MAX_VISION_RUNTIME_BYTES || buf.len() <= 1024 {
                return Err(PlatformError::Storage(
                    "离线加速组件文件体积异常，已拒绝安装".to_string(),
                ));
            }
            extracted = Some(buf);
            break;
        }
        extracted.ok_or_else(|| {
            PlatformError::Storage("离线加速组件包缺少当前系统所需的运行文件".to_string())
        })?
    } else {
        if payload_bytes.len() <= 1024 {
            return Err(PlatformError::Storage(
                "离线加速组件内容不完整或已损坏，无法安装".to_string(),
            ));
        }
        payload_bytes.to_vec()
    };

    let lib_sha = sha256_hex_bytes(&lib_bytes);
    if let Some(exp_lib) = expected_lib_sha256.map(str::trim).filter(|s| !s.is_empty()) {
        if !is_valid_sha256_hex(exp_lib) || !lib_sha.eq_ignore_ascii_case(exp_lib) {
            return Err(PlatformError::Storage(
                "离线加速组件核心文件校验不通过，已拒绝安装".to_string(),
            ));
        }
    }

    let dir = vision_models_dir(app_data_dir);
    fs::create_dir_all(&dir)
        .map_err(|e| PlatformError::Storage(format!("创建增强包存储目录失败: {e}")))?;

    let final_path = dir.join(ORT_RUNTIME_LIB_NAME);
    let part_path = dir.join(format!(
        ".{}.{}.part",
        ORT_RUNTIME_LIB_NAME,
        uuid::Uuid::new_v4().simple()
    ));
    fs::write(&part_path, &lib_bytes)
        .map_err(|e| PlatformError::Storage(format!("写入加速组件临时文件失败: {e}")))?;

    if fs::rename(&part_path, &final_path).is_err() {
        let copy_res = fs::copy(&part_path, &final_path);
        let _ = fs::remove_file(&part_path);
        if let Err(copy_err) = copy_res {
            // If the runtime library is already loaded in-process on Windows and its on-disk hash
            // already matches the verified digest, keep the active on-disk binary intact.
            let existing_matches = fs::read(&final_path)
                .map(|existing| sha256_hex_bytes(&existing).eq_ignore_ascii_case(&lib_sha))
                .unwrap_or(false);
            if !existing_matches {
                return Err(PlatformError::Storage(format!(
                    "保存离线加速组件失败: {copy_err}"
                )));
            }
        }
    }

    let mut meta = load_meta(&dir);
    meta.runtime_lib_sha256 = lib_sha;
    meta.runtime_installed_at = now_epoch_ms();
    save_meta(&dir, &meta);
    Ok(final_path)
}

pub fn save_manifest_size_hints(app_data_dir: &Path, manifest: &VisionPacksManifest) {
    let dir = vision_models_dir(app_data_dir);
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    let mut meta = load_meta(&dir);
    for (key, entry) in &manifest.packs {
        if !entry.size_label.trim().is_empty() {
            meta.manifest_size_labels
                .insert(key.clone(), entry.size_label.trim().to_string());
        }
    }
    save_meta(&dir, &meta);
}

fn ensure_vision_ort_env(runtime_lib_path: &Path) -> PlatformResult<&'static Environment> {
    crate::ppocr_engine::ensure_shared_ort_env(runtime_lib_path)
}

fn load_meta(dir: &Path) -> StoredVisionPacksMeta {
    fs::read_to_string(dir.join(PACK_META_FILE))
        .ok()
        .and_then(|s| serde_json::from_str::<StoredVisionPacksMeta>(&s).ok())
        .unwrap_or_default()
}

fn save_meta(dir: &Path, meta: &StoredVisionPacksMeta) {
    if let Ok(json) = serde_json::to_string_pretty(meta) {
        let _ = fs::write(dir.join(PACK_META_FILE), json);
    }
}

fn evict_cached_session(pack_id: VisionPackId) {
    if let Ok(mut guard) = session_map().lock() {
        guard.remove(&pack_id);
    }
}

pub fn inspect_vision_pack(app_data_dir: &Path, pack_id: VisionPackId) -> VisionPackStatus {
    let dir = vision_models_dir(app_data_dir);
    let model_path = dir.join(pack_id.file_name());
    let runtime_ready = find_ort_runtime_lib(app_data_dir).is_some();
    let meta = load_meta(&dir);
    let stored = meta.packs.get(pack_id.as_str());

    let (installed, disk_bytes) = match fs::metadata(&model_path) {
        Ok(m) if m.is_file() && m.len() > 64 => (true, m.len()),
        _ => (false, 0),
    };

    let size_label = meta
        .manifest_size_labels
        .get(pack_id.as_str())
        .filter(|s| !s.trim().is_empty())
        .cloned()
        .unwrap_or_else(|| pack_id.size_label().to_string());

    VisionPackStatus {
        id: pack_id,
        display_name: pack_id.display_name().to_string(),
        description: pack_id.description().to_string(),
        size_label,
        file_name: pack_id.file_name().to_string(),
        download_url: pack_id.default_download_url(),
        installed,
        runtime_ready,
        disk_bytes,
        file_path: model_path.to_string_lossy().into_owned(),
        sha256: if installed {
            stored.map(|e| e.sha256.clone()).unwrap_or_default()
        } else {
            String::new()
        },
        installed_at: if installed {
            stored.map(|e| e.installed_at).unwrap_or(0)
        } else {
            0
        },
    }
}

pub fn inspect_vision_packs(app_data_dir: &Path) -> Vec<VisionPackStatus> {
    VisionPackId::ALL
        .iter()
        .map(|&pack| inspect_vision_pack(app_data_dir, pack))
        .collect()
}

pub fn install_vision_pack_from_file(
    app_data_dir: &Path,
    pack_id: VisionPackId,
    local_path: &Path,
) -> PlatformResult<VisionPackStatus> {
    install_vision_pack_from_file_verified(app_data_dir, pack_id, local_path, None)
}

pub fn install_vision_pack_from_file_verified(
    app_data_dir: &Path,
    pack_id: VisionPackId,
    local_path: &Path,
    expected_sha256: Option<&str>,
) -> PlatformResult<VisionPackStatus> {
    let meta = fs::metadata(local_path)
        .map_err(|e| PlatformError::Storage(format!("无法读取所选增强包文件: {e}")))?;
    if !meta.is_file() {
        return Err(PlatformError::Storage(
            "所选路径不是有效的增强包文件".to_string(),
        ));
    }
    if meta.len() <= 64 {
        return Err(PlatformError::Storage(
            "所选增强包文件过小或已损坏，无法导入".to_string(),
        ));
    }
    if meta.len() > MAX_VISION_PACK_BYTES {
        return Err(PlatformError::Storage(
            "增强包文件体积超出安全上限，已拒绝导入".to_string(),
        ));
    }

    let bytes = fs::read(local_path)
        .map_err(|e| PlatformError::Storage(format!("读取本地增强包文件失败: {e}")))?;
    install_vision_pack_from_bytes_verified(app_data_dir, pack_id, &bytes, expected_sha256)
}

pub fn install_vision_pack_from_bytes(
    app_data_dir: &Path,
    pack_id: VisionPackId,
    bytes: &[u8],
) -> PlatformResult<VisionPackStatus> {
    install_vision_pack_from_bytes_verified(app_data_dir, pack_id, bytes, None)
}

fn looks_like_text_error_payload(bytes: &[u8]) -> bool {
    let trimmed = bytes
        .iter()
        .copied()
        .take(64)
        .skip_while(|b| b.is_ascii_whitespace())
        .take(16)
        .collect::<Vec<u8>>();
    trimmed.starts_with(b"<") || trimmed.starts_with(b"{") || trimmed.starts_with(b"[")
}

pub fn install_vision_pack_from_bytes_verified(
    app_data_dir: &Path,
    pack_id: VisionPackId,
    bytes: &[u8],
    expected_sha256: Option<&str>,
) -> PlatformResult<VisionPackStatus> {
    if bytes.len() <= 64 {
        return Err(PlatformError::Storage(
            "增强包内容不完整或已损坏，无法安装".to_string(),
        ));
    }
    if (bytes.len() as u64) > MAX_VISION_PACK_BYTES {
        return Err(PlatformError::Storage(
            "增强包体积超出安全上限，已中止安装".to_string(),
        ));
    }
    if looks_like_text_error_payload(bytes) {
        return Err(PlatformError::Storage(
            "所选增强包格式无效，请重新下载或选择正确的离线增强包文件".to_string(),
        ));
    }

    let actual_sha = sha256_hex_bytes(bytes);
    if let Some(exp) = expected_sha256.map(str::trim).filter(|s| !s.is_empty()) {
        if !is_valid_sha256_hex(exp) {
            return Err(PlatformError::Storage(
                "远端增强包清单缺少有效完整性指纹，已拒绝安装".to_string(),
            ));
        }
        if !actual_sha.eq_ignore_ascii_case(exp) {
            return Err(PlatformError::Storage(
                "增强包完整性校验未通过，文件可能已损坏，请重试下载".to_string(),
            ));
        }
    }

    let dir = vision_models_dir(app_data_dir);
    fs::create_dir_all(&dir)
        .map_err(|e| PlatformError::Storage(format!("创建增强包存储目录失败: {e}")))?;

    evict_cached_session(pack_id);

    let final_path = dir.join(pack_id.file_name());
    let part_path = dir.join(format!(
        ".{}.{}.part",
        pack_id.file_name(),
        uuid::Uuid::new_v4().simple()
    ));
    fs::write(&part_path, bytes)
        .map_err(|e| PlatformError::Storage(format!("写入增强包临时文件失败: {e}")))?;

    if fs::rename(&part_path, &final_path).is_err() {
        let copy_res = fs::copy(&part_path, &final_path);
        let _ = fs::remove_file(&part_path);
        copy_res.map_err(|e| PlatformError::Storage(format!("保存增强包文件失败: {e}")))?;
    }

    let mut stored = load_meta(&dir);
    stored.packs.insert(
        pack_id.as_str().to_string(),
        StoredVisionPackEntry {
            sha256: actual_sha,
            installed_at: now_epoch_ms(),
        },
    );
    save_meta(&dir, &stored);

    Ok(inspect_vision_pack(app_data_dir, pack_id))
}

pub fn uninstall_vision_pack(
    app_data_dir: &Path,
    pack_id: VisionPackId,
) -> PlatformResult<VisionPackStatus> {
    evict_cached_session(pack_id);
    let dir = vision_models_dir(app_data_dir);
    let target = dir.join(pack_id.file_name());
    if target.exists() {
        fs::remove_file(&target)
            .map_err(|e| PlatformError::Storage(format!("删除增强包文件失败: {e}")))?;
    }
    let mut stored = load_meta(&dir);
    stored.packs.remove(pack_id.as_str());
    save_meta(&dir, &stored);
    Ok(inspect_vision_pack(app_data_dir, pack_id))
}

fn with_vision_session<T, F>(
    app_data_dir: &Path,
    pack_id: VisionPackId,
    op: F,
) -> Option<T>
where
    F: FnOnce(&mut Session) -> Option<T>,
{
    let runtime_lib = verify_ort_runtime_lib(app_data_dir)?;
    let dir = vision_models_dir(app_data_dir);
    let model_path = dir.join(pack_id.file_name());
    if !model_path.is_file() || fs::metadata(&model_path).map(|m| m.len()).unwrap_or(0) <= 64 {
        return None;
    }

    let stored = load_meta(&dir);
    let expected_model_sha = stored
        .packs
        .get(pack_id.as_str())
        .map(|e| e.sha256.trim().to_string())
        .filter(|s| is_valid_sha256_hex(s))?;

    let env = ensure_vision_ort_env(&runtime_lib).ok()?;
    let mut map = session_map().lock().ok()?;
    let needs_load = match map.get(&pack_id) {
        Some(cached) => {
            cached.model_path != model_path
                || !cached.model_sha256.eq_ignore_ascii_case(&expected_model_sha)
        }
        None => true,
    };
    if needs_load {
        let model_bytes = fs::read(&model_path).ok()?;
        let actual_model_sha = sha256_hex_bytes(&model_bytes);
        if !actual_model_sha.eq_ignore_ascii_case(&expected_model_sha) {
            return None;
        }
        let threads = std::thread::available_parallelism()
            .map(|n| n.get().clamp(2, 6))
            .unwrap_or(4);
        let mut builder = Session::builder(env)
            .ok()?
            .with_optimization_level(GraphOptimizationLevel::All)
            .ok()?
            .with_intra_threads(threads)
            .ok()?;
        let session = builder.commit_from_memory(&model_bytes).ok()?;
        map.insert(
            pack_id,
            CachedVisionSession {
                model_path,
                model_sha256: actual_model_sha,
                session,
            },
        );
    }
    let entry = map.get_mut(&pack_id)?;
    op(&mut entry.session)
}

// ============================================================================
// 1. Super-Resolution Upscaling & Detail Recovery (2x / 4x / 1x Deblur)
// ============================================================================

fn validate_rgba_frame(frame: &RgbaFrame) -> PlatformResult<()> {
    let expected = (frame.width as usize)
        .checked_mul(frame.height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| PlatformError::Image("图像尺寸溢出".to_string()))?;
    if frame.width == 0 || frame.height == 0 || frame.rgba.len() != expected {
        return Err(PlatformError::Image("无效的图像帧数据".to_string()));
    }
    Ok(())
}

fn compute_clamped_upscale_dims(width: u32, height: u32, scale: u32) -> (u32, u32) {
    let factor = scale.clamp(1, 4);
    let raw_w = u64::from(width).saturating_mul(u64::from(factor));
    let raw_h = u64::from(height).saturating_mul(u64::from(factor));
    let max_edge = u64::from(MAX_SUPER_RES_EDGE);
    let longest = raw_w.max(raw_h).max(1);
    if longest <= max_edge {
        return (raw_w.max(1) as u32, raw_h.max(1) as u32);
    }
    let ratio = (max_edge as f64) / (longest as f64);
    let cw = ((raw_w as f64) * ratio)
        .round()
        .clamp(1.0, f64::from(MAX_SUPER_RES_EDGE)) as u32;
    let ch = ((raw_h as f64) * ratio)
        .round()
        .clamp(1.0, f64::from(MAX_SUPER_RES_EDGE)) as u32;
    (cw, ch)
}

fn resize_rgba_lanczos3(frame: &RgbaFrame, dst_w: u32, dst_h: u32) -> RgbaFrame {
    let target_w = dst_w.clamp(1, MAX_SUPER_RES_EDGE);
    let target_h = dst_h.clamp(1, MAX_SUPER_RES_EDGE);
    if frame.width == target_w && frame.height == target_h {
        return frame.clone();
    }
    let Some(img) = RgbaImage::from_raw(frame.width, frame.height, frame.rgba.clone()) else {
        return frame.clone();
    };
    let resized = image::imageops::resize(&img, target_w, target_h, FilterType::Lanczos3);
    RgbaFrame {
        width: target_w,
        height: target_h,
        rgba: resized.into_raw(),
    }
}

/// Edge-preserving 3x3 bilateral denoise so source compression noise is never amplified.
fn bilateral_denoise_gentle(frame: &RgbaFrame, strength: f32) -> RgbaFrame {
    let w = frame.width as usize;
    let h = frame.height as usize;
    if w < 3 || h < 3 || strength <= 0.01 {
        return frame.clone();
    }
    let src = &frame.rgba;
    let mut dst = src.clone();
    let sigma_range = (14.0 + strength * 12.0).clamp(10.0, 32.0);
    let inv_two_sigma_sq = 1.0 / (2.0 * sigma_range * sigma_range);
    let blend = (strength * 0.45).clamp(0.0, 0.45);

    for y in 1..(h - 1) {
        for x in 1..(w - 1) {
            let center_off = (y * w + x) * 4;
            let cr = f32::from(src[center_off]);
            let cg = f32::from(src[center_off + 1]);
            let cb = f32::from(src[center_off + 2]);
            let ca = src[center_off + 3];
            if ca == 0 {
                continue;
            }

            let mut wr = 0.0f32;
            let mut wg = 0.0f32;
            let mut wb = 0.0f32;
            let mut w_sum = 0.0f32;

            for dy in 0..3usize {
                let ny = y + dy - 1;
                let row = ny * w;
                for dx in 0..3usize {
                    let nx = x + dx - 1;
                    let off = (row + nx) * 4;
                    let nr = f32::from(src[off]);
                    let ng = f32::from(src[off + 1]);
                    let nb = f32::from(src[off + 2]);
                    let diff_sq = (nr - cr) * (nr - cr)
                        + (ng - cg) * (ng - cg)
                        + (nb - cb) * (nb - cb);
                    let spatial_w = if dx == 1 && dy == 1 {
                        1.0f32
                    } else if dx == 1 || dy == 1 {
                        0.65f32
                    } else {
                        0.42f32
                    };
                    let range_w = (-diff_sq * inv_two_sigma_sq).exp();
                    let weight = spatial_w * range_w;
                    wr += nr * weight;
                    wg += ng * weight;
                    wb += nb * weight;
                    w_sum += weight;
                }
            }

            if w_sum > 1e-6 {
                let fr = cr + (wr / w_sum - cr) * blend;
                let fg = cg + (wg / w_sum - cg) * blend;
                let fb = cb + (wb / w_sum - cb) * blend;
                dst[center_off] = fr.round().clamp(0.0, 255.0) as u8;
                dst[center_off + 1] = fg.round().clamp(0.0, 255.0) as u8;
                dst[center_off + 2] = fb.round().clamp(0.0, 255.0) as u8;
                dst[center_off + 3] = ca;
            }
        }
    }

    RgbaFrame {
        width: frame.width,
        height: frame.height,
        rgba: dst,
    }
}

/// Halo-free edge-aware luminance unsharp detail recovery (clamps local overshoot to prevent ringing).
fn edge_aware_unsharp_rgba(frame: &RgbaFrame, amount: f32) -> RgbaFrame {
    let w = frame.width as usize;
    let h = frame.height as usize;
    let strength = amount.clamp(0.0, 1.5);
    if w < 3 || h < 3 || strength <= 0.01 {
        return frame.clone();
    }
    let src = &frame.rgba;
    let mut dst = src.clone();

    let mut luma = vec![0.0f32; w * h];
    for (i, slot) in luma.iter_mut().enumerate() {
        let off = i * 4;
        *slot = 0.299 * f32::from(src[off])
            + 0.587 * f32::from(src[off + 1])
            + 0.114 * f32::from(src[off + 2]);
    }

    for y in 1..(h - 1) {
        let row_prev = (y - 1) * w;
        let row_cur = y * w;
        let row_next = (y + 1) * w;
        for x in 1..(w - 1) {
            let idx = row_cur + x;
            let c = luma[idx];
            let tl = luma[row_prev + x - 1];
            let tc = luma[row_prev + x];
            let tr = luma[row_prev + x + 1];
            let ml = luma[row_cur + x - 1];
            let mr = luma[row_cur + x + 1];
            let bl = luma[row_next + x - 1];
            let bc = luma[row_next + x];
            let br = luma[row_next + x + 1];

            let blur =
                (tl + tr + bl + br + 2.0 * (tc + bc + ml + mr) + 4.0 * c) * (1.0 / 16.0);
            let detail = c - blur;

            // Suppress tiny sensor noise (< 2.5 luma) while softly clamping large halo jumps
            if detail.abs() < 2.2 {
                continue;
            }
            let min_n = c.min(tc).min(bc).min(ml).min(mr);
            let max_n = c.max(tc).max(bc).max(ml).max(mr);
            let local_span = (max_n - min_n).max(6.0);
            let overshoot_cap = (local_span * 0.38).min(28.0);
            let delta = (detail * strength * 1.35).clamp(-overshoot_cap, overshoot_cap);

            let off = idx * 4;
            dst[off] = (f32::from(src[off]) + delta).round().clamp(0.0, 255.0) as u8;
            dst[off + 1] = (f32::from(src[off + 1]) + delta).round().clamp(0.0, 255.0) as u8;
            dst[off + 2] = (f32::from(src[off + 2]) + delta).round().clamp(0.0, 255.0) as u8;
            dst[off + 3] = src[off + 3];
        }
    }

    RgbaFrame {
        width: frame.width,
        height: frame.height,
        rgba: dst,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SuperResInputKind {
    Rgb3,
    LumaY1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SuperResInputSpec {
    kind: SuperResInputKind,
    fixed_height: Option<usize>,
    fixed_width: Option<usize>,
}

fn parse_super_res_input_spec(shape: &[i64]) -> Option<SuperResInputSpec> {
    if shape.len() != 4 {
        return None;
    }
    let kind = match shape[1] {
        1 => SuperResInputKind::LumaY1,
        3 | ..=0 => SuperResInputKind::Rgb3,
        _ => return None,
    };
    let fixed_height = usize::try_from(shape[2]).ok().filter(|&v| v > 0);
    let fixed_width = usize::try_from(shape[3]).ok().filter(|&v| v > 0);
    Some(SuperResInputSpec {
        kind,
        fixed_height,
        fixed_width,
    })
}

fn inspect_super_res_input_spec(inputs: &[Outlet]) -> Option<SuperResInputSpec> {
    let shape = inputs.first()?.dtype().tensor_shape()?;
    parse_super_res_input_spec(shape)
}

/// Computes overlapping 1D tile `(start, len)` spans covering `[0, total)` with at least
/// `overlap` pixels of overlap between adjacent tiles.
fn plan_1d_tiles(total: usize, tile_size: usize, overlap: usize) -> Vec<(usize, usize)> {
    if total == 0 {
        return Vec::new();
    }
    let eff_tile = tile_size.max(1);
    if total <= eff_tile {
        return vec![(0, total)];
    }
    let step = eff_tile.saturating_sub(overlap.min(eff_tile / 2)).max(1);
    let mut tiles = Vec::new();
    let mut start = 0usize;
    loop {
        if start + eff_tile >= total {
            let final_start = total - eff_tile;
            if tiles.last().copied() != Some((final_start, eff_tile)) {
                tiles.push((final_start, eff_tile));
            }
            break;
        }
        tiles.push((start, eff_tile));
        start += step;
    }
    tiles
}

/// Computes smooth raised-cosine feather weights in `(0.0, 1.0]` for a tile span `[start, start+len)`
/// inside `[0, total)`. Outer image edges stay at `1.0` so boundaries never darken.
fn compute_tile_feather_weights_1d(
    start: usize,
    len: usize,
    total: usize,
    feather_px: usize,
) -> Vec<f32> {
    let mut weights = vec![1.0f32; len];
    let f = feather_px.min(len / 2);
    if f == 0 {
        return weights;
    }
    let inv_f = 1.0f32 / (f as f32);
    if start > 0 {
        for (i, slot) in weights.iter_mut().take(f).enumerate() {
            let t = ((i as f32) + 0.5) * inv_f;
            *slot = 0.5 - 0.5 * (std::f32::consts::PI * t).cos();
        }
    }
    if start + len < total {
        for (i, slot) in weights.iter_mut().rev().take(f).enumerate() {
            let t = ((i as f32) + 0.5) * inv_f;
            let w = 0.5 - 0.5 * (std::f32::consts::PI * t).cos();
            *slot = (*slot).min(w);
        }
    }
    weights
}

fn crop_tile_rgba(frame: &RgbaFrame, x0: usize, y0: usize, tw: usize, th: usize) -> Option<RgbaFrame> {
    let src_w = frame.width as usize;
    let src_h = frame.height as usize;
    if tw == 0 || th == 0 || x0 + tw > src_w || y0 + th > src_h {
        return None;
    }
    let mut rgba = vec![0u8; tw * th * 4];
    for row in 0..th {
        let src_off = ((y0 + row) * src_w + x0) * 4;
        let dst_off = row * tw * 4;
        rgba[dst_off..dst_off + tw * 4].copy_from_slice(&frame.rgba[src_off..src_off + tw * 4]);
    }
    RgbaFrame::new(tw as u32, th as u32, rgba).ok()
}

fn replicate_pad_rgba(frame: &RgbaFrame, target_w: usize, target_h: usize) -> Option<RgbaFrame> {
    let sw = frame.width as usize;
    let sh = frame.height as usize;
    if sw == target_w && sh == target_h {
        return Some(frame.clone());
    }
    if sw == 0 || sh == 0 || target_w < sw || target_h < sh {
        return None;
    }
    let mut rgba = vec![0u8; target_w * target_h * 4];
    for y in 0..target_h {
        let sy = y.min(sh - 1);
        for x in 0..target_w {
            let sx = x.min(sw - 1);
            let si = (sy * sw + sx) * 4;
            let di = (y * target_w + x) * 4;
            rgba[di..di + 4].copy_from_slice(&frame.rgba[si..si + 4]);
        }
    }
    RgbaFrame::new(target_w as u32, target_h as u32, rgba).ok()
}

fn run_super_res_session_tile_inner(
    session: &mut Session,
    tile: &RgbaFrame,
    kind: SuperResInputKind,
) -> Option<RgbaFrame> {
    let w = tile.width as usize;
    let h = tile.height as usize;
    let plane = w * h;
    let inv255 = 1.0f32 / 255.0f32;
    let pixels = tile.rgba.as_chunks::<4>().0;

    match kind {
        SuperResInputKind::Rgb3 => {
            let mut input_data = vec![0.0f32; 3 * plane];
            for (di, px) in pixels.iter().enumerate() {
                input_data[di] = f32::from(px[0]) * inv255;
                input_data[plane + di] = f32::from(px[1]) * inv255;
                input_data[2 * plane + di] = f32::from(px[2]) * inv255;
            }
            let tensor = Tensor::from_array((vec![1usize, 3, h, w], input_data)).ok()?;
            let outputs = session.run(ort::inputs![tensor]).ok()?;
            let (out_shape, out_slice) = outputs[0].try_extract_tensor::<f32>().ok()?;
            let dims: &[i64] = out_shape;
            if dims.len() < 4 || dims[1] < 3 {
                return None;
            }
            let oh = usize::try_from(dims[2]).ok()?;
            let ow = usize::try_from(dims[3]).ok()?;
            if ow == 0
                || oh == 0
                || ow > MAX_SUPER_RES_EDGE as usize
                || oh > MAX_SUPER_RES_EDGE as usize
            {
                return None;
            }
            let out_plane = ow * oh;
            if out_slice.len() < 3 * out_plane {
                return None;
            }
            let max_abs = out_slice
                .iter()
                .take(3 * out_plane)
                .copied()
                .fold(0.0f32, |acc, v| acc.max(v.abs()));
            let out_scale = if max_abs > 2.5 { 1.0f32 } else { 255.0f32 };

            let alpha_resized = resize_rgba_lanczos3(tile, ow as u32, oh as u32);
            let alpha_px = alpha_resized.rgba.as_chunks::<4>().0;
            let mut out_rgba = vec![255u8; out_plane * 4];
            for (i, dst_px) in out_rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                dst_px[0] = (out_slice[i] * out_scale).round().clamp(0.0, 255.0) as u8;
                dst_px[1] =
                    (out_slice[out_plane + i] * out_scale).round().clamp(0.0, 255.0) as u8;
                dst_px[2] =
                    (out_slice[2 * out_plane + i] * out_scale).round().clamp(0.0, 255.0) as u8;
                dst_px[3] = alpha_px[i][3];
            }
            RgbaFrame::new(ow as u32, oh as u32, out_rgba).ok()
        }
        SuperResInputKind::LumaY1 => {
            let mut y_data = vec![0.0f32; plane];
            for (di, px) in pixels.iter().enumerate() {
                let r = f32::from(px[0]) * inv255;
                let g = f32::from(px[1]) * inv255;
                let b = f32::from(px[2]) * inv255;
                y_data[di] = (0.299 * r + 0.587 * g + 0.114 * b).clamp(0.0, 1.0);
            }
            let tensor = Tensor::from_array((vec![1usize, 1, h, w], y_data)).ok()?;
            let outputs = session.run(ort::inputs![tensor]).ok()?;
            let (out_shape, out_slice) = outputs[0].try_extract_tensor::<f32>().ok()?;
            let dims: &[i64] = out_shape;
            if dims.len() < 4 || dims[1] < 1 {
                return None;
            }
            let oh = usize::try_from(dims[2]).ok()?;
            let ow = usize::try_from(dims[3]).ok()?;
            if ow == 0
                || oh == 0
                || ow > MAX_SUPER_RES_EDGE as usize
                || oh > MAX_SUPER_RES_EDGE as usize
            {
                return None;
            }
            let out_plane = ow * oh;
            if out_slice.len() < out_plane {
                return None;
            }
            let max_abs = out_slice
                .iter()
                .take(out_plane)
                .copied()
                .fold(0.0f32, |acc, v| acc.max(v.abs()));
            let y_inv_scale = if max_abs > 2.5 { inv255 } else { 1.0f32 };

            // Upscale chroma (Cb, Cr) and alpha smoothly via Lanczos3, then merge with SR Y'.
            let chroma_ref = resize_rgba_lanczos3(tile, ow as u32, oh as u32);
            let chroma_px = chroma_ref.rgba.as_chunks::<4>().0;
            let mut out_rgba = vec![255u8; out_plane * 4];
            for (i, dst_px) in out_rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let r0 = f32::from(chroma_px[i][0]) * inv255;
                let g0 = f32::from(chroma_px[i][1]) * inv255;
                let b0 = f32::from(chroma_px[i][2]) * inv255;
                let cb = -0.168_736 * r0 - 0.331_264 * g0 + 0.5 * b0;
                let cr = 0.5 * r0 - 0.418_688 * g0 - 0.081_312 * b0;
                let y_sr = (out_slice[i] * y_inv_scale).clamp(0.0, 1.0);
                let r = (y_sr + 1.402 * cr).clamp(0.0, 1.0) * 255.0;
                let g = (y_sr - 0.344_136 * cb - 0.714_136 * cr).clamp(0.0, 1.0) * 255.0;
                let b = (y_sr + 1.772 * cb).clamp(0.0, 1.0) * 255.0;
                dst_px[0] = r.round() as u8;
                dst_px[1] = g.round() as u8;
                dst_px[2] = b.round() as u8;
                dst_px[3] = chroma_px[i][3];
            }
            RgbaFrame::new(ow as u32, oh as u32, out_rgba).ok()
        }
    }
}

fn run_super_res_session_tile(
    session: &mut Session,
    tile: &RgbaFrame,
    spec: SuperResInputSpec,
) -> Option<RgbaFrame> {
    if let (Some(fh), Some(fw)) = (spec.fixed_height, spec.fixed_width) {
        let sw = tile.width as usize;
        let sh = tile.height as usize;
        if sw == fw && sh == fh {
            return run_super_res_session_tile_inner(session, tile, spec.kind);
        }
        if sw <= fw && sh <= fh {
            let padded = replicate_pad_rgba(tile, fw, fh)?;
            let out_padded = run_super_res_session_tile_inner(session, &padded, spec.kind)?;
            let crop_w = ((out_padded.width as usize) * sw)
                .div_ceil(fw)
                .clamp(1, out_padded.width as usize);
            let crop_h = ((out_padded.height as usize) * sh)
                .div_ceil(fh)
                .clamp(1, out_padded.height as usize);
            return crop_tile_rgba(&out_padded, 0, 0, crop_w, crop_h);
        }
        let resized_in = resize_rgba_bicubic(tile, fw as u32, fh as u32);
        return run_super_res_session_tile_inner(session, &resized_in, spec.kind);
    }
    run_super_res_session_tile_inner(session, tile, spec.kind)
}

fn blend_tiled_super_res<F>(
    frame: &RgbaFrame,
    tile_w: usize,
    tile_h: usize,
    overlap: usize,
    mut run_tile: F,
) -> Option<RgbaFrame>
where
    F: FnMut(&RgbaFrame) -> Option<RgbaFrame>,
{
    let src_w = frame.width as usize;
    let src_h = frame.height as usize;
    if src_w == 0 || src_h == 0 {
        return None;
    }
    if src_w <= tile_w && src_h <= tile_h {
        return run_tile(frame);
    }

    let x_tiles = plan_1d_tiles(src_w, tile_w, overlap);
    let y_tiles = plan_1d_tiles(src_h, tile_h, overlap);
    if x_tiles.is_empty() || y_tiles.is_empty() {
        return None;
    }

    let mut acc_r: Vec<f32> = Vec::new();
    let mut acc_g: Vec<f32> = Vec::new();
    let mut acc_b: Vec<f32> = Vec::new();
    let mut acc_w: Vec<f32> = Vec::new();
    let mut full_out_w = 0usize;
    let mut full_out_h = 0usize;
    let mut scale_x = 0.0f64;
    let mut scale_y = 0.0f64;

    for &(ty, th) in &y_tiles {
        for &(tx, tw) in &x_tiles {
            let sub = crop_tile_rgba(frame, tx, ty, tw, th)?;
            let out_sub = run_tile(&sub)?;
            let osw = out_sub.width as usize;
            let osh = out_sub.height as usize;
            if osw == 0 || osh == 0 {
                return None;
            }

            if acc_w.is_empty() {
                scale_x = (osw as f64) / (tw as f64);
                scale_y = (osh as f64) / (th as f64);
                full_out_w = ((src_w as f64) * scale_x).round().max(1.0) as usize;
                full_out_h = ((src_h as f64) * scale_y).round().max(1.0) as usize;
                if full_out_w > MAX_SUPER_RES_EDGE as usize
                    || full_out_h > MAX_SUPER_RES_EDGE as usize
                {
                    return None;
                }
                let total_out = full_out_w.checked_mul(full_out_h)?;
                acc_r = vec![0.0f32; total_out];
                acc_g = vec![0.0f32; total_out];
                acc_b = vec![0.0f32; total_out];
                acc_w = vec![0.0f32; total_out];
            }

            let dst_x0 = ((tx as f64) * scale_x)
                .round()
                .clamp(0.0, full_out_w.saturating_sub(osw) as f64) as usize;
            let dst_y0 = ((ty as f64) * scale_y)
                .round()
                .clamp(0.0, full_out_h.saturating_sub(osh) as f64) as usize;
            let feather_x = ((overlap as f64) * scale_x).round().max(4.0) as usize;
            let feather_y = ((overlap as f64) * scale_y).round().max(4.0) as usize;

            let wx = compute_tile_feather_weights_1d(dst_x0, osw, full_out_w, feather_x);
            let wy = compute_tile_feather_weights_1d(dst_y0, osh, full_out_h, feather_y);

            let sub_px = out_sub.rgba.as_chunks::<4>().0;
            for (ly, &weight_y) in wy.iter().enumerate() {
                let gy = dst_y0 + ly;
                if gy >= full_out_h {
                    break;
                }
                let src_row = ly * osw;
                let dst_row = gy * full_out_w + dst_x0;
                for (lx, &weight_x) in wx.iter().enumerate() {
                    let gx = dst_x0 + lx;
                    if gx >= full_out_w {
                        break;
                    }
                    let w_xy = weight_y * weight_x;
                    let px = sub_px[src_row + lx];
                    let di = dst_row + lx;
                    acc_r[di] += f32::from(px[0]) * w_xy;
                    acc_g[di] += f32::from(px[1]) * w_xy;
                    acc_b[di] += f32::from(px[2]) * w_xy;
                    acc_w[di] += w_xy;
                }
            }
        }
    }

    let alpha_full = resize_rgba_lanczos3(frame, full_out_w as u32, full_out_h as u32);
    let alpha_px = alpha_full.rgba.as_chunks::<4>().0;
    let mut out_rgba = vec![255u8; full_out_w * full_out_h * 4];
    for (i, dst_px) in out_rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let w_sum = acc_w[i];
        if w_sum > 1e-6 {
            let inv = 1.0f32 / w_sum;
            dst_px[0] = (acc_r[i] * inv).round().clamp(0.0, 255.0) as u8;
            dst_px[1] = (acc_g[i] * inv).round().clamp(0.0, 255.0) as u8;
            dst_px[2] = (acc_b[i] * inv).round().clamp(0.0, 255.0) as u8;
        } else {
            dst_px[0] = alpha_px[i][0];
            dst_px[1] = alpha_px[i][1];
            dst_px[2] = alpha_px[i][2];
        }
        dst_px[3] = alpha_px[i][3];
    }
    RgbaFrame::new(full_out_w as u32, full_out_h as u32, out_rgba).ok()
}

fn try_super_res_ai_pack(
    app_data_dir: &Path,
    frame: &RgbaFrame,
    target_w: u32,
    target_h: u32,
) -> Option<RgbaFrame> {
    if frame.width == 0
        || frame.height == 0
        || frame.width > MAX_SUPER_RES_EDGE
        || frame.height > MAX_SUPER_RES_EDGE
    {
        return None;
    }

    // Keep tiled neural output bounded within MAX_SUPER_RES_EDGE (4096px) by pre-scaling
    // oversized source frames whose 2x output would otherwise exceed the 4096px ceiling.
    let work_frame: RgbaFrame = if frame.width.saturating_mul(2) > MAX_SUPER_RES_EDGE
        || frame.height.saturating_mul(2) > MAX_SUPER_RES_EDGE
    {
        let pre_w = target_w.div_ceil(2).clamp(1, MAX_SUPER_RES_EDGE / 2);
        let pre_h = target_h.div_ceil(2).clamp(1, MAX_SUPER_RES_EDGE / 2);
        resize_rgba_lanczos3(frame, pre_w, pre_h)
    } else {
        frame.clone()
    };

    let upscaled = with_vision_session(app_data_dir, VisionPackId::SuperRes, |session| {
        let spec = inspect_super_res_input_spec(session.inputs())?;
        let tile_w = spec.fixed_width.unwrap_or(SUPER_RES_TILE_SIZE).clamp(64, 512);
        let tile_h = spec.fixed_height.unwrap_or(SUPER_RES_TILE_SIZE).clamp(64, 512);
        let overlap = if spec.fixed_width.is_some() || spec.fixed_height.is_some() {
            (tile_w.min(tile_h) / 8).clamp(8, 32)
        } else {
            SUPER_RES_TILE_OVERLAP
        };
        blend_tiled_super_res(&work_frame, tile_w, tile_h, overlap, |tile| {
            run_super_res_session_tile(session, tile, spec)
        })
    })?;

    if upscaled.width == target_w && upscaled.height == target_h {
        Some(upscaled)
    } else {
        Some(resize_rgba_lanczos3(&upscaled, target_w, target_h))
    }
}

pub fn enhance_super_resolution_rgba(
    app_data_dir: &Path,
    frame: &RgbaFrame,
    scale: u32,
    sharpen_amount: f32,
) -> PlatformResult<(RgbaFrame, bool)> {
    validate_rgba_frame(frame)?;
    let safe_scale = scale.clamp(1, 4);
    let safe_sharpen = sharpen_amount.clamp(0.0, 1.5);
    let (target_w, target_h) = compute_clamped_upscale_dims(frame.width, frame.height, safe_scale);

    if safe_scale >= 2 {
        if let Some(ai_out) = try_super_res_ai_pack(app_data_dir, frame, target_w, target_h) {
            let final_frame = if safe_sharpen > 0.05 {
                edge_aware_unsharp_rgba(&ai_out, safe_sharpen * 0.4)
            } else {
                ai_out
            };
            return Ok((final_frame, true));
        }
    }

    let cleaned = if safe_sharpen > 0.05 {
        bilateral_denoise_gentle(frame, 0.35)
    } else {
        frame.clone()
    };

    let upscaled = if safe_scale == 4 && target_w > frame.width.saturating_mul(2) {
        let mid_w = frame.width.saturating_mul(2).min(target_w);
        let mid_h = frame.height.saturating_mul(2).min(target_h);
        let stage1 = resize_rgba_lanczos3(&cleaned, mid_w, mid_h);
        let stage1_crisp = edge_aware_unsharp_rgba(&stage1, (safe_sharpen * 0.45).max(0.18));
        resize_rgba_lanczos3(&stage1_crisp, target_w, target_h)
    } else {
        resize_rgba_lanczos3(&cleaned, target_w, target_h)
    };

    let sharpened = edge_aware_unsharp_rgba(&upscaled, safe_sharpen.max(0.22));
    Ok((sharpened, false))
}

// ============================================================================
// 2. Hair-Level Perceptual Alpha Matting
// ============================================================================

#[inline]
fn srgb_to_linear(v: u8) -> f32 {
    let x = f32::from(v) / 255.0;
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

#[inline]
fn lab_f(t: f32) -> f32 {
    if t > 0.008856 {
        t.cbrt()
    } else {
        7.787 * t + (16.0 / 116.0)
    }
}

fn rgb_to_lab(r: u8, g: u8, b: u8) -> [f32; 3] {
    let rl = srgb_to_linear(r);
    let gl = srgb_to_linear(g);
    let bl = srgb_to_linear(b);

    let x = (0.4124564 * rl + 0.3575761 * gl + 0.1804375 * bl) / 0.95047;
    let y = 0.2126729 * rl + 0.7151522 * gl + 0.0721750 * bl;
    let z = (0.0193339 * rl + 0.119_192 * gl + 0.9503041 * bl) / 1.08883;

    let fx = lab_f(x);
    let fy = lab_f(y);
    let fz = lab_f(z);

    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

#[inline]
fn lab_dist_sq(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dl = a[0] - b[0];
    let da = a[1] - b[1];
    let db = a[2] - b[2];
    dl * dl + da * da + db * db
}

#[derive(Clone, Copy)]
struct BgColorCluster {
    lab: [f32; 3],
    rgb: [f32; 3],
    sigma: f32,
}

fn build_border_bg_clusters(frame: &RgbaFrame) -> Vec<BgColorCluster> {
    let w = frame.width as usize;
    let h = frame.height as usize;
    let step_x = (w / 48).max(1);
    let step_y = (h / 48).max(1);
    let mut samples: Vec<([f32; 3], [f32; 3])> = Vec::with_capacity(256);

    let mut push_sample = |x: usize, y: usize| {
        let off = (y * w + x) * 4;
        if frame.rgba[off + 3] > 20 {
            let r = frame.rgba[off];
            let g = frame.rgba[off + 1];
            let b = frame.rgba[off + 2];
            samples.push((rgb_to_lab(r, g, b), [f32::from(r), f32::from(g), f32::from(b)]));
        }
    };

    for x in (0..w).step_by(step_x) {
        push_sample(x, 0);
        if h > 1 {
            push_sample(x, h - 1);
        }
        if h > 4 {
            push_sample(x, 1);
            push_sample(x, h - 2);
        }
    }
    for y in (0..h).step_by(step_y) {
        push_sample(0, y);
        if w > 1 {
            push_sample(w - 1, y);
        }
    }

    if samples.is_empty() {
        return vec![BgColorCluster {
            lab: rgb_to_lab(255, 255, 255),
            rgb: [255.0, 255.0, 255.0],
            sigma: 10.0,
        }];
    }

    // Farthest-point seeding for up to 4 border background prototypes
    let max_k = 4usize.min(samples.len());
    let mut centers: Vec<[f32; 3]> = Vec::with_capacity(max_k);
    centers.push(samples[0].0);

    while centers.len() < max_k {
        let mut best_idx = 0usize;
        let mut best_dist = -1.0f32;
        for (idx, (lab, _)) in samples.iter().enumerate() {
            let mut min_d = f32::MAX;
            for c in &centers {
                min_d = min_d.min(lab_dist_sq(*lab, *c));
            }
            if min_d > best_dist {
                best_dist = min_d;
                best_idx = idx;
            }
        }
        if best_dist < 16.0 * 16.0 {
            break;
        }
        centers.push(samples[best_idx].0);
    }

    // 4 k-means refinement passes
    let k = centers.len();
    let mut assign = vec![0usize; samples.len()];
    for _ in 0..4 {
        let mut sum_lab = vec![[0.0f32; 3]; k];
        let mut counts = vec![0u32; k];
        for (i, (lab, _)) in samples.iter().enumerate() {
            let mut best_c = 0usize;
            let mut best_d = f32::MAX;
            for (ci, c) in centers.iter().enumerate() {
                let d = lab_dist_sq(*lab, *c);
                if d < best_d {
                    best_d = d;
                    best_c = ci;
                }
            }
            assign[i] = best_c;
            sum_lab[best_c][0] += lab[0];
            sum_lab[best_c][1] += lab[1];
            sum_lab[best_c][2] += lab[2];
            counts[best_c] += 1;
        }
        for ci in 0..k {
            if counts[ci] > 0 {
                let inv = 1.0 / (counts[ci] as f32);
                centers[ci] = [
                    sum_lab[ci][0] * inv,
                    sum_lab[ci][1] * inv,
                    sum_lab[ci][2] * inv,
                ];
            }
        }
    }

    let mut sum_rgb = vec![[0.0f32; 3]; k];
    let mut sum_var = vec![0.0f32; k];
    let mut counts = vec![0u32; k];
    for (i, (lab, rgb)) in samples.iter().enumerate() {
        let ci = assign[i];
        sum_rgb[ci][0] += rgb[0];
        sum_rgb[ci][1] += rgb[1];
        sum_rgb[ci][2] += rgb[2];
        sum_var[ci] += lab_dist_sq(*lab, centers[ci]);
        counts[ci] += 1;
    }

    let mut clusters = Vec::with_capacity(k);
    for ci in 0..k {
        if counts[ci] == 0 {
            continue;
        }
        let inv = 1.0 / (counts[ci] as f32);
        let sigma = (sum_var[ci] * inv).sqrt().clamp(4.0, 22.0);
        clusters.push(BgColorCluster {
            lab: centers[ci],
            rgb: [
                sum_rgb[ci][0] * inv,
                sum_rgb[ci][1] * inv,
                sum_rgb[ci][2] * inv,
            ],
            sigma,
        });
    }
    clusters
}

fn box_mean_f32(src: &[f32], w: usize, h: usize, radius: usize) -> Vec<f32> {
    if radius == 0 || w == 0 || h == 0 {
        return src.to_vec();
    }
    let mut tmp = vec![0.0f32; w * h];
    let mut out = vec![0.0f32; w * h];

    // Horizontal pass with sliding sum
    for y in 0..h {
        let row = y * w;
        let mut acc = 0.0f32;
        let mut count = 0usize;
        let init_end = radius.min(w - 1);
        for x in 0..=init_end {
            acc += src[row + x];
            count += 1;
        }
        for x in 0..w {
            tmp[row + x] = acc / (count as f32);
            let add_x = x + radius + 1;
            if add_x < w {
                acc += src[row + add_x];
                count += 1;
            }
            if x >= radius {
                acc -= src[row + x - radius];
                count -= 1;
            }
        }
    }

    // Vertical pass with sliding sum
    for x in 0..w {
        let mut acc = 0.0f32;
        let mut count = 0usize;
        let init_end = radius.min(h - 1);
        for y in 0..=init_end {
            acc += tmp[y * w + x];
            count += 1;
        }
        for y in 0..h {
            out[y * w + x] = acc / (count as f32);
            let add_y = y + radius + 1;
            if add_y < h {
                acc += tmp[add_y * w + x];
                count += 1;
            }
            if y >= radius {
                acc -= tmp[(y - radius) * w + x];
                count -= 1;
            }
        }
    }

    out
}

/// Fast O(N) grayscale guided filter snapping soft alpha boundaries to fine image contours/hair.
fn guided_filter_alpha(guide_luma: &[f32], alpha: &[f32], w: usize, h: usize, radius: usize) -> Vec<f32> {
    let n = w * h;
    let eps = 0.004f32;
    let mean_i = box_mean_f32(guide_luma, w, h, radius);
    let mean_p = box_mean_f32(alpha, w, h, radius);

    let mut ii = vec![0.0f32; n];
    let mut ip = vec![0.0f32; n];
    for idx in 0..n {
        let g = guide_luma[idx];
        ii[idx] = g * g;
        ip[idx] = g * alpha[idx];
    }
    let corr_i = box_mean_f32(&ii, w, h, radius);
    let corr_ip = box_mean_f32(&ip, w, h, radius);

    let mut a_buf = vec![0.0f32; n];
    let mut b_buf = vec![0.0f32; n];
    for idx in 0..n {
        let var_i = (corr_i[idx] - mean_i[idx] * mean_i[idx]).max(0.0);
        let cov_ip = corr_ip[idx] - mean_i[idx] * mean_p[idx];
        let a = cov_ip / (var_i + eps);
        let b = mean_p[idx] - a * mean_i[idx];
        a_buf[idx] = a;
        b_buf[idx] = b;
    }

    let mean_a = box_mean_f32(&a_buf, w, h, radius);
    let mean_b = box_mean_f32(&b_buf, w, h, radius);
    let mut refined = vec![0.0f32; n];
    for idx in 0..n {
        refined[idx] = (mean_a[idx] * guide_luma[idx] + mean_b[idx]).clamp(0.0, 1.0);
    }
    refined
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MatteNormMode {
    ImageNet,
    NegOneToOne,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct MatteInputSpec {
    fixed_height: Option<usize>,
    fixed_width: Option<usize>,
    norm: MatteNormMode,
}

fn parse_matte_input_spec(shape: &[i64]) -> Option<MatteInputSpec> {
    if shape.len() != 4 {
        return None;
    }
    if shape[1] > 0 && shape[1] != 3 {
        return None;
    }
    let fixed_height = usize::try_from(shape[2])
        .ok()
        .filter(|&v| (64..=1024).contains(&v));
    let fixed_width = usize::try_from(shape[3])
        .ok()
        .filter(|&v| (64..=1024).contains(&v));
    let norm = match (fixed_height, fixed_width) {
        (Some(512), Some(512)) | (None, None) => MatteNormMode::NegOneToOne,
        _ => MatteNormMode::ImageNet,
    };
    Some(MatteInputSpec {
        fixed_height,
        fixed_width,
        norm,
    })
}

fn resolve_matte_working_dims(frame_w: u32, frame_h: u32, spec: MatteInputSpec) -> (u32, u32) {
    if let (Some(fh), Some(fw)) = (spec.fixed_height, spec.fixed_width) {
        return (fw as u32, fh as u32);
    }
    let max_edge = 512.0f64;
    let w = f64::from(frame_w.max(1));
    let h = f64::from(frame_h.max(1));
    let scale = (max_edge / w.max(h)).min(1.0);
    let rw = (((w * scale) / 32.0).round() as u32).saturating_mul(32).clamp(256, 512);
    let rh = (((h * scale) / 32.0).round() as u32).saturating_mul(32).clamp(256, 512);
    (rw, rh)
}

fn try_portrait_matte_ai_pack(
    app_data_dir: &Path,
    frame: &RgbaFrame,
    feather_px: f32,
) -> Option<RgbaFrame> {
    let mask_small: (usize, usize, Vec<f32>) =
        with_vision_session(app_data_dir, VisionPackId::PortraitMatte, |session| {
            let first_input = session.inputs().first()?;
            let spec = parse_matte_input_spec(first_input.dtype().tensor_shape()?)?;
            let (in_w, in_h) = resolve_matte_working_dims(frame.width, frame.height, spec);
            let resized = resize_rgba_bicubic(frame, in_w, in_h);
            let iw = in_w as usize;
            let ih = in_h as usize;
            let plane = iw * ih;
            let mut input = vec![0.0f32; 3 * plane];
            let inv255 = 1.0f32 / 255.0f32;
            let resized_px = resized.rgba.as_chunks::<4>().0;
            for (i, px) in resized_px.iter().enumerate() {
                let r = f32::from(px[0]) * inv255;
                let g = f32::from(px[1]) * inv255;
                let b = f32::from(px[2]) * inv255;
                match spec.norm {
                    MatteNormMode::ImageNet => {
                        input[i] = (r - 0.485) / 0.229;
                        input[plane + i] = (g - 0.456) / 0.224;
                        input[2 * plane + i] = (b - 0.406) / 0.225;
                    }
                    MatteNormMode::NegOneToOne => {
                        input[i] = r * 2.0 - 1.0;
                        input[plane + i] = g * 2.0 - 1.0;
                        input[2 * plane + i] = b * 2.0 - 1.0;
                    }
                }
            }

            let tensor = Tensor::from_array((vec![1usize, 3, ih, iw], input)).ok()?;
            let outputs = session.run(ort::inputs![tensor]).ok()?;
            let (out_shape, out_slice) = outputs[0].try_extract_tensor::<f32>().ok()?;
            let dims: &[i64] = out_shape;
            let (ch, mh, mw) = if dims.len() >= 4 {
                (
                    usize::try_from(dims[1]).ok()?,
                    usize::try_from(dims[2]).ok()?,
                    usize::try_from(dims[3]).ok()?,
                )
            } else if dims.len() == 3 {
                (
                    1usize,
                    usize::try_from(dims[1]).ok()?,
                    usize::try_from(dims[2]).ok()?,
                )
            } else {
                return None;
            };
            let mask_len = mw.checked_mul(mh)?;
            if mask_len == 0 || out_slice.len() < mask_len {
                return None;
            }
            // If a 2-channel segmentation model outputs [bg, fg], read foreground channel 1.
            let channel_slice = if ch == 2 && out_slice.len() >= 2 * mask_len {
                &out_slice[mask_len..2 * mask_len]
            } else {
                &out_slice[..mask_len]
            };

            let mut min_v = f32::MAX;
            let mut max_v = f32::MIN;
            for &v in channel_slice {
                min_v = min_v.min(v);
                max_v = max_v.max(v);
            }
            let needs_sigmoid = min_v < -0.05 || max_v > 1.05;
            let mut probs = Vec::with_capacity(mask_len);
            for &v in channel_slice {
                let p = if needs_sigmoid {
                    1.0 / (1.0 + (-v).exp())
                } else {
                    v.clamp(0.0, 1.0)
                };
                probs.push(p);
            }
            Some((mw, mh, probs))
        })?;

    let (mw, mh, probs) = mask_small;
    let w = frame.width as usize;
    let h = frame.height as usize;
    let mut alpha = vec![0.0f32; w * h];
    for y in 0..h {
        let fy = (y as f32) * (mh as f32) / (h.max(1) as f32);
        let y0 = (fy.floor() as usize).min(mh - 1);
        let y1 = (y0 + 1).min(mh - 1);
        let wy = fy - (y0 as f32);
        for x in 0..w {
            let fx = (x as f32) * (mw as f32) / (w.max(1) as f32);
            let x0 = (fx.floor() as usize).min(mw - 1);
            let x1 = (x0 + 1).min(mw - 1);
            let wx = fx - (x0 as f32);
            let v00 = probs[y0 * mw + x0];
            let v10 = probs[y0 * mw + x1];
            let v01 = probs[y1 * mw + x0];
            let v11 = probs[y1 * mw + x1];
            let top = v00 + (v10 - v00) * wx;
            let bot = v01 + (v11 - v01) * wx;
            alpha[y * w + x] = (top + (bot - top) * wy).clamp(0.0, 1.0);
        }
    }

    let radius = (feather_px.round() as usize).clamp(1, 8);
    let mut guide = vec![0.0f32; w * h];
    for (slot, px) in guide.iter_mut().zip(frame.rgba.as_chunks::<4>().0.iter()) {
        *slot =
            (0.299 * f32::from(px[0]) + 0.587 * f32::from(px[1]) + 0.114 * f32::from(px[2]))
                / 255.0;
    }
    let refined = guided_filter_alpha(&guide, &alpha, w, h, radius);

    let mut out = frame.rgba.clone();
    for (dst_px, &ref_alpha) in out.as_chunks_mut::<4>().0.iter_mut().zip(refined.iter()) {
        let orig_a = f32::from(dst_px[3]) / 255.0;
        dst_px[3] = (orig_a * ref_alpha * 255.0).round().clamp(0.0, 255.0) as u8;
    }
    RgbaFrame::new(frame.width, frame.height, out).ok()
}

pub fn compute_hair_level_alpha_matte_rgba(
    app_data_dir: &Path,
    frame: &RgbaFrame,
    feather_px: f32,
) -> PlatformResult<(RgbaFrame, bool)> {
    validate_rgba_frame(frame)?;
    let safe_feather = feather_px.clamp(0.0, 16.0);

    if let Some(ai_out) = try_portrait_matte_ai_pack(app_data_dir, frame, safe_feather) {
        return Ok((ai_out, true));
    }

    let w = frame.width as usize;
    let h = frame.height as usize;
    let total = w * h;
    let clusters = build_border_bg_clusters(frame);

    let mut dist_map = vec![0.0f32; total];
    let mut nearest_cluster = vec![0usize; total];
    let mut guide_luma = vec![0.0f32; total];

    for idx in 0..total {
        let off = idx * 4;
        let r = frame.rgba[off];
        let g = frame.rgba[off + 1];
        let b = frame.rgba[off + 2];
        guide_luma[idx] =
            (0.299 * f32::from(r) + 0.587 * f32::from(g) + 0.114 * f32::from(b)) / 255.0;
        let lab = rgb_to_lab(r, g, b);
        let mut best_d = f32::MAX;
        let mut best_ci = 0usize;
        for (ci, cl) in clusters.iter().enumerate() {
            let d = lab_dist_sq(lab, cl.lab).sqrt() / cl.sigma.max(5.0);
            if d < best_d {
                best_d = d;
                best_ci = ci;
            }
        }
        dist_map[idx] = best_d;
        nearest_cluster[idx] = best_ci;
    }

    // Border-seeded BFS in normalized Lab distance space
    let bg_hard_thresh = 2.0f32;
    let bg_soft_thresh = 3.2f32 + safe_feather * 0.14;

    let mut visited = vec![false; total];
    let mut coarse_alpha = vec![1.0f32; total];
    let mut queue = VecDeque::with_capacity(w * 2 + h * 2);

    let mut try_seed = |idx: usize| {
        if !visited[idx] && dist_map[idx] <= bg_soft_thresh {
            visited[idx] = true;
            queue.push_back(idx);
        }
    };
    for x in 0..w {
        try_seed(x);
        if h > 1 {
            try_seed((h - 1) * w + x);
        }
    }
    for y in 1..h.saturating_sub(1) {
        try_seed(y * w);
        if w > 1 {
            try_seed(y * w + w - 1);
        }
    }

    while let Some(idx) = queue.pop_front() {
        let d = dist_map[idx];
        if d <= bg_hard_thresh {
            coarse_alpha[idx] = 0.0;
        } else {
            let t = ((d - bg_hard_thresh) / (bg_soft_thresh - bg_hard_thresh).max(0.25))
                .clamp(0.0, 1.0);
            coarse_alpha[idx] = t * t * (3.0 - 2.0 * t);
        }

        if d <= bg_hard_thresh + 0.75 * (bg_soft_thresh - bg_hard_thresh) {
            let x = idx % w;
            let y = idx / w;
            if x > 0 {
                let n = idx - 1;
                if !visited[n] && dist_map[n] <= bg_soft_thresh {
                    visited[n] = true;
                    queue.push_back(n);
                }
            }
            if x + 1 < w {
                let n = idx + 1;
                if !visited[n] && dist_map[n] <= bg_soft_thresh {
                    visited[n] = true;
                    queue.push_back(n);
                }
            }
            if y > 0 {
                let n = idx - w;
                if !visited[n] && dist_map[n] <= bg_soft_thresh {
                    visited[n] = true;
                    queue.push_back(n);
                }
            }
            if y + 1 < h {
                let n = idx + w;
                if !visited[n] && dist_map[n] <= bg_soft_thresh {
                    visited[n] = true;
                    queue.push_back(n);
                }
            }
        }
    }

    // Only apply guided filter on boundary band so definite background stays crisp 0 and interior stays 1
    let radius = (safe_feather.round() as usize).clamp(2, 8);
    let guided = guided_filter_alpha(&guide_luma, &coarse_alpha, w, h, radius);

    // Identify narrow transition band around non-uniform coarse alpha
    let mut is_edge_band = vec![false; total];
    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            let a = coarse_alpha[idx];
            if a > 0.01 && a < 0.99 {
                is_edge_band[idx] = true;
                continue;
            }
            let x0 = x.saturating_sub(2);
            let x1 = (x + 2).min(w - 1);
            let y0 = y.saturating_sub(2);
            let y1 = (y + 2).min(h - 1);
            let mut has_bg = false;
            let mut has_fg = false;
            for ny in y0..=y1 {
                let row = ny * w;
                for nx in x0..=x1 {
                    let na = coarse_alpha[row + nx];
                    if na < 0.1 {
                        has_bg = true;
                    } else if na > 0.9 {
                        has_fg = true;
                    }
                }
            }
            if has_bg && has_fg {
                is_edge_band[idx] = true;
            }
        }
    }

    let mut out = frame.rgba.clone();
    for idx in 0..total {
        let off = idx * 4;
        let final_a = if is_edge_band[idx] {
            (0.65 * guided[idx] + 0.35 * coarse_alpha[idx]).clamp(0.0, 1.0)
        } else {
            coarse_alpha[idx]
        };

        // Decontaminate subtle background color spill on semi-transparent hair fringe
        if final_a > 0.08 && final_a < 0.90 {
            let bg = clusters[nearest_cluster[idx]].rgb;
            let inv_a = 1.0 / final_a.max(0.25);
            let bg_w = (1.0 - final_a) * 0.55;
            let r = (f32::from(out[off]) - bg[0] * bg_w) * inv_a;
            let g = (f32::from(out[off + 1]) - bg[1] * bg_w) * inv_a;
            let b = (f32::from(out[off + 2]) - bg[2] * bg_w) * inv_a;
            out[off] = r.round().clamp(0.0, 255.0) as u8;
            out[off + 1] = g.round().clamp(0.0, 255.0) as u8;
            out[off + 2] = b.round().clamp(0.0, 255.0) as u8;
        }

        let orig_a = f32::from(out[off + 3]) / 255.0;
        out[off + 3] = (orig_a * final_a * 255.0).round().clamp(0.0, 255.0) as u8;
    }

    Ok((RgbaFrame::new(frame.width, frame.height, out)?, false))
}

// ============================================================================
// 3. Multi-Scale Exemplar Patch-Matching Inpainting + Harmonic Seam Blending
// ============================================================================

fn clamp_mask_rect(frame: &RgbaFrame, rect: RectArea) -> Option<(usize, usize, usize, usize)> {
    let w = frame.width as i32;
    let h = frame.height as i32;
    if rect.width == 0 || rect.height == 0 || w <= 0 || h <= 0 {
        return None;
    }
    let x0 = rect.x.clamp(0, w - 1);
    let y0 = rect.y.clamp(0, h - 1);
    let x1 = rect.x.saturating_add(rect.width as i32).clamp(x0, w);
    let y1 = rect.y.saturating_add(rect.height as i32).clamp(y0, h);
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    Some((x0 as usize, y0 as usize, x1 as usize, y1 as usize))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InpaintInputMode {
    /// Two `Uint8` tensors (`image [1, 3, H, W]` RGB 0..255 + `mask [1, 1, H, W]` 255=keep, 0=fill),
    /// matching MI-GAN ONNX pipeline (`migan.onnx` / `migan_pipeline_v2.onnx`).
    TwoInputUint8 { mask_first: bool },
    /// Two `Float32` tensors (`image [1, 3, H, W]` 0..1 + `mask [1, 1, H, W]` 1=fill, 0=keep),
    /// matching LaMa-style ONNX models.
    TwoInputFloat32 { mask_first: bool },
    /// Single `Float32` 4-channel tensor (`[1, 4, H, W]` = RGB + mask).
    SingleInput4ChFloat32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct InpaintInputSpec {
    mode: InpaintInputMode,
    fixed_height: Option<usize>,
    fixed_width: Option<usize>,
}

fn parse_inpaint_input_spec(
    specs: &[(&str, TensorElementType, &[i64])],
) -> Option<InpaintInputSpec> {
    if specs.len() >= 2 {
        let (n0, t0, s0) = specs[0];
        let (_, t1, s1) = specs[1];
        if s0.len() != 4 || s1.len() != 4 {
            return None;
        }
        let mask_first = s0[1] == 1
            || (s1[1] == 3 && s0[1] != 3)
            || n0.to_ascii_lowercase().contains("mask");
        let img_shape = if mask_first { s1 } else { s0 };
        let fixed_height = usize::try_from(img_shape[2])
            .ok()
            .filter(|&v| (64..=1024).contains(&v));
        let fixed_width = usize::try_from(img_shape[3])
            .ok()
            .filter(|&v| (64..=1024).contains(&v));
        let is_u8 = t0 == TensorElementType::Uint8 && t1 == TensorElementType::Uint8;
        let mode = if is_u8 {
            InpaintInputMode::TwoInputUint8 { mask_first }
        } else {
            InpaintInputMode::TwoInputFloat32 { mask_first }
        };
        return Some(InpaintInputSpec {
            mode,
            fixed_height,
            fixed_width,
        });
    }
    if specs.len() == 1 {
        let (_, _, s0) = specs[0];
        if s0.len() != 4 {
            return None;
        }
        let fixed_height = usize::try_from(s0[2])
            .ok()
            .filter(|&v| (64..=1024).contains(&v));
        let fixed_width = usize::try_from(s0[3])
            .ok()
            .filter(|&v| (64..=1024).contains(&v));
        return Some(InpaintInputSpec {
            mode: InpaintInputMode::SingleInput4ChFloat32,
            fixed_height,
            fixed_width,
        });
    }
    None
}

fn inspect_inpaint_input_spec(inputs: &[Outlet]) -> Option<InpaintInputSpec> {
    let mut descriptors = Vec::with_capacity(inputs.len().min(2));
    for inp in inputs.iter().take(2) {
        let ty = inp.dtype().tensor_type()?;
        let shape = inp.dtype().tensor_shape()?;
        descriptors.push((inp.name(), ty, shape.as_ref()));
    }
    parse_inpaint_input_spec(&descriptors)
}

fn extract_inpaint_output_frame(outputs: &ort::session::SessionOutputs<'_>) -> Option<RgbaFrame> {
    if let Ok((out_shape, out_slice)) = outputs[0].try_extract_tensor::<u8>() {
        let dims: &[i64] = out_shape;
        if dims.len() >= 4 && dims[1] >= 3 {
            let oh = usize::try_from(dims[2]).ok()?;
            let ow = usize::try_from(dims[3]).ok()?;
            let oplane = ow.checked_mul(oh)?;
            if oplane > 0 && out_slice.len() >= 3 * oplane {
                let mut rgba = vec![255u8; oplane * 4];
                for (i, dst_px) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    dst_px[0] = out_slice[i];
                    dst_px[1] = out_slice[oplane + i];
                    dst_px[2] = out_slice[2 * oplane + i];
                }
                return RgbaFrame::new(ow as u32, oh as u32, rgba).ok();
            }
        }
    }

    let (out_shape, out_slice) = outputs[0].try_extract_tensor::<f32>().ok()?;
    let dims: &[i64] = out_shape;
    if dims.len() < 4 || dims[1] < 3 {
        return None;
    }
    let oh = usize::try_from(dims[2]).ok()?;
    let ow = usize::try_from(dims[3]).ok()?;
    let oplane = ow.checked_mul(oh)?;
    if oplane == 0 || out_slice.len() < 3 * oplane {
        return None;
    }
    let max_val = out_slice
        .iter()
        .take(3 * oplane)
        .copied()
        .fold(0.0f32, f32::max);
    let scale_out = if max_val > 2.0 { 1.0f32 } else { 255.0f32 };
    let mut rgba = vec![255u8; oplane * 4];
    for (i, dst_px) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        dst_px[0] = (out_slice[i] * scale_out).round().clamp(0.0, 255.0) as u8;
        dst_px[1] = (out_slice[oplane + i] * scale_out).round().clamp(0.0, 255.0) as u8;
        dst_px[2] = (out_slice[2 * oplane + i] * scale_out).round().clamp(0.0, 255.0) as u8;
    }
    RgbaFrame::new(ow as u32, oh as u32, rgba).ok()
}

fn try_inpaint_ai_pack(
    app_data_dir: &Path,
    frame: &RgbaFrame,
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
) -> Option<RgbaFrame> {
    let w = frame.width as usize;
    let h = frame.height as usize;
    let mw = x1 - x0;
    let mh = y1 - y0;
    let pad = mw.max(mh).clamp(96, 256);
    let cx0 = x0.saturating_sub(pad);
    let cy0 = y0.saturating_sub(pad);
    let cx1 = (x1 + pad).min(w);
    let cy1 = (y1 + pad).min(h);
    let cw = cx1 - cx0;
    let ch = cy1 - cy0;
    if cw < 8 || ch < 8 {
        return None;
    }

    let crop_frame = crop_tile_rgba(frame, cx0, cy0, cw, ch)?;

    let pred_frame: RgbaFrame =
        with_vision_session(app_data_dir, VisionPackId::SmartInpaint, |session| {
            let spec = inspect_inpaint_input_spec(session.inputs())?;
            match spec.mode {
                InpaintInputMode::TwoInputUint8 { mask_first } => {
                    let (in_w, in_h) = match (spec.fixed_width, spec.fixed_height) {
                        (Some(fw), Some(fh)) => (fw, fh),
                        _ => {
                            let longest = cw.max(ch);
                            if longest > 1024 {
                                let ratio = 1024.0 / (longest as f64);
                                (
                                    ((cw as f64) * ratio).round().clamp(16.0, 1024.0) as usize,
                                    ((ch as f64) * ratio).round().clamp(16.0, 1024.0) as usize,
                                )
                            } else {
                                (cw, ch)
                            }
                        }
                    };
                    let work = if in_w == cw && in_h == ch {
                        crop_frame.clone()
                    } else {
                        resize_rgba_bicubic(&crop_frame, in_w as u32, in_h as u32)
                    };
                    let plane = in_w * in_h;
                    let mut img_u8 = vec![0u8; 3 * plane];
                    let mut mask_u8 = vec![255u8; plane];
                    let work_px = work.rgba.as_chunks::<4>().0;
                    for y in 0..in_h {
                        let sy = cy0 + (y * ch) / in_h;
                        let row = y * in_w;
                        for x in 0..in_w {
                            let sx = cx0 + (x * cw) / in_w;
                            let idx = row + x;
                            let px = work_px[idx];
                            img_u8[idx] = px[0];
                            img_u8[plane + idx] = px[1];
                            img_u8[2 * plane + idx] = px[2];
                            if sx >= x0 && sx < x1 && sy >= y0 && sy < y1 {
                                mask_u8[idx] = 0;
                            }
                        }
                    }
                    let img_t = Tensor::from_array((vec![1usize, 3, in_h, in_w], img_u8)).ok()?;
                    let mask_t =
                        Tensor::from_array((vec![1usize, 1, in_h, in_w], mask_u8)).ok()?;
                    let outputs = if mask_first {
                        session.run(ort::inputs![mask_t, img_t]).ok()?
                    } else {
                        session.run(ort::inputs![img_t, mask_t]).ok()?
                    };
                    extract_inpaint_output_frame(&outputs)
                }
                InpaintInputMode::TwoInputFloat32 { mask_first } => {
                    let in_w = spec.fixed_width.unwrap_or(512);
                    let in_h = spec.fixed_height.unwrap_or(512);
                    let resized = resize_rgba_bicubic(&crop_frame, in_w as u32, in_h as u32);
                    let plane = in_w * in_h;
                    let mut img_chw = vec![0.0f32; 3 * plane];
                    let mut mask_chw = vec![0.0f32; plane];
                    let inv255 = 1.0f32 / 255.0f32;
                    let resized_px = resized.rgba.as_chunks::<4>().0;
                    for y in 0..in_h {
                        let sy = cy0 + (y * ch) / in_h;
                        let row = y * in_w;
                        for x in 0..in_w {
                            let sx = cx0 + (x * cw) / in_w;
                            let idx = row + x;
                            let in_mask = sx >= x0 && sx < x1 && sy >= y0 && sy < y1;
                            if in_mask {
                                mask_chw[idx] = 1.0;
                            } else {
                                let px = resized_px[idx];
                                img_chw[idx] = f32::from(px[0]) * inv255;
                                img_chw[plane + idx] = f32::from(px[1]) * inv255;
                                img_chw[2 * plane + idx] = f32::from(px[2]) * inv255;
                            }
                        }
                    }
                    let img_t =
                        Tensor::from_array((vec![1usize, 3, in_h, in_w], img_chw)).ok()?;
                    let mask_t =
                        Tensor::from_array((vec![1usize, 1, in_h, in_w], mask_chw)).ok()?;
                    let outputs = if mask_first {
                        session.run(ort::inputs![mask_t, img_t]).ok()?
                    } else {
                        session.run(ort::inputs![img_t, mask_t]).ok()?
                    };
                    extract_inpaint_output_frame(&outputs)
                }
                InpaintInputMode::SingleInput4ChFloat32 => {
                    let in_w = spec.fixed_width.unwrap_or(256);
                    let in_h = spec.fixed_height.unwrap_or(256);
                    let resized = resize_rgba_bicubic(&crop_frame, in_w as u32, in_h as u32);
                    let plane = in_w * in_h;
                    let mut combined = vec![0.0f32; 4 * plane];
                    let inv255 = 1.0f32 / 255.0f32;
                    let resized_px = resized.rgba.as_chunks::<4>().0;
                    for y in 0..in_h {
                        let sy = cy0 + (y * ch) / in_h;
                        let row = y * in_w;
                        for x in 0..in_w {
                            let sx = cx0 + (x * cw) / in_w;
                            let idx = row + x;
                            let in_mask = sx >= x0 && sx < x1 && sy >= y0 && sy < y1;
                            if in_mask {
                                combined[3 * plane + idx] = 1.0;
                            } else {
                                let px = resized_px[idx];
                                combined[idx] = f32::from(px[0]) * inv255;
                                combined[plane + idx] = f32::from(px[1]) * inv255;
                                combined[2 * plane + idx] = f32::from(px[2]) * inv255;
                            }
                        }
                    }
                    let t4 = Tensor::from_array((vec![1usize, 4, in_h, in_w], combined)).ok()?;
                    let outputs = session.run(ort::inputs![t4]).ok()?;
                    extract_inpaint_output_frame(&outputs)
                }
            }
        })?;

    let back = if pred_frame.width as usize == cw && pred_frame.height as usize == ch {
        pred_frame
    } else {
        resize_rgba_bicubic(&pred_frame, cw as u32, ch as u32)
    };
    let mut out = frame.rgba.clone();
    for y in y0..y1 {
        let ly = y - cy0;
        for x in x0..x1 {
            let lx = x - cx0;
            let dst = (y * w + x) * 4;
            let src = (ly * cw + lx) * 4;
            out[dst] = back.rgba[src];
            out[dst + 1] = back.rgba[src + 1];
            out[dst + 2] = back.rgba[src + 2];
            out[dst + 3] = 255;
        }
    }
    RgbaFrame::new(frame.width, frame.height, out).ok()
}

pub fn exemplar_inpaint_region_rgba(
    app_data_dir: &Path,
    frame: &RgbaFrame,
    mask_rect: RectArea,
) -> PlatformResult<(RgbaFrame, bool)> {
    validate_rgba_frame(frame)?;
    let Some((x0, y0, x1, y1)) = clamp_mask_rect(frame, mask_rect) else {
        return Ok((frame.clone(), false));
    };

    if let Some(ai_out) = try_inpaint_ai_pack(app_data_dir, frame, x0, y0, x1, y1) {
        return Ok((ai_out, true));
    }

    let w = frame.width as usize;
    let h = frame.height as usize;
    let mw = x1 - x0;
    let mh = y1 - y0;
    let mut out = frame.rgba.clone();

    // Step 1: Boundary-interpolated harmonic membrane prior inside mask
    let has_top = y0 > 0;
    let has_bot = y1 < h;
    let has_left = x0 > 0;
    let has_right = x1 < w;
    let top_y = y0.saturating_sub(1);
    let bot_y = if has_bot { y1 } else { y1 - 1 };
    let left_x = x0.saturating_sub(1);
    let right_x = if has_right { x1 } else { x1 - 1 };

    let mut prior = vec![0.0f32; mw * mh * 3];
    for ly in 0..mh {
        let py = y0 + ly;
        let w_top = if has_top {
            1.0 / (((ly + 1) * (ly + 1)) as f32)
        } else {
            0.0
        };
        let w_bot = if has_bot {
            1.0 / (((mh - ly) * (mh - ly)) as f32)
        } else {
            0.0
        };
        let left_off = (py * w + left_x) * 4;
        let right_off = (py * w + right_x) * 4;
        for lx in 0..mw {
            let px = x0 + lx;
            let w_left = if has_left {
                1.0 / (((lx + 1) * (lx + 1)) as f32)
            } else {
                0.0
            };
            let w_right = if has_right {
                1.0 / (((mw - lx) * (mw - lx)) as f32)
            } else {
                0.0
            };
            let w_sum = w_top + w_bot + w_left + w_right;
            let top_off = (top_y * w + px) * 4;
            let bot_off = (bot_y * w + px) * 4;
            let pidx = (ly * mw + lx) * 3;
            if w_sum > 1e-6 {
                let r = (f32::from(frame.rgba[top_off]) * w_top
                    + f32::from(frame.rgba[bot_off]) * w_bot
                    + f32::from(frame.rgba[left_off]) * w_left
                    + f32::from(frame.rgba[right_off]) * w_right)
                    / w_sum;
                let g = (f32::from(frame.rgba[top_off + 1]) * w_top
                    + f32::from(frame.rgba[bot_off + 1]) * w_bot
                    + f32::from(frame.rgba[left_off + 1]) * w_left
                    + f32::from(frame.rgba[right_off + 1]) * w_right)
                    / w_sum;
                let b = (f32::from(frame.rgba[top_off + 2]) * w_top
                    + f32::from(frame.rgba[bot_off + 2]) * w_bot
                    + f32::from(frame.rgba[left_off + 2]) * w_left
                    + f32::from(frame.rgba[right_off + 2]) * w_right)
                    / w_sum;
                prior[pidx] = r;
                prior[pidx + 1] = g;
                prior[pidx + 2] = b;
            } else {
                prior[pidx] = 240.0;
                prior[pidx + 1] = 240.0;
                prior[pidx + 2] = 240.0;
            }
            let dst_off = (py * w + px) * 4;
            out[dst_off] = prior[pidx].round().clamp(0.0, 255.0) as u8;
            out[dst_off + 1] = prior[pidx + 1].round().clamp(0.0, 255.0) as u8;
            out[dst_off + 2] = prior[pidx + 2].round().clamp(0.0, 255.0) as u8;
            out[dst_off + 3] = 255;
        }
    }

    // Step 2: Patch-matching exemplar texture synthesis from surrounding context ring
    let patch_r: usize = if mw.min(mh) >= 12 { 3 } else { 2 };
    let search_pad = mw.max(mh).clamp(16, 72);
    let sx0 = x0.saturating_sub(search_pad).max(patch_r);
    let sy0 = y0.saturating_sub(search_pad).max(patch_r);
    let sx1 = (x1 + search_pad).min(w.saturating_sub(patch_r));
    let sy1 = (y1 + search_pad).min(h.saturating_sub(patch_r));

    let mut candidates: Vec<(usize, usize)> = Vec::new();
    let cand_area = sx1.saturating_sub(sx0).saturating_mul(sy1.saturating_sub(sy0));
    let cand_step = if cand_area > 12_000 {
        3usize
    } else if cand_area > 4_000 {
        2usize
    } else {
        1usize
    };

    if sx1 > sx0 && sy1 > sy0 {
        for cy in (sy0..sy1).step_by(cand_step) {
            for cx in (sx0..sx1).step_by(cand_step) {
                let overlaps_mask = cx + patch_r >= x0
                    && cx < x1 + patch_r
                    && cy + patch_r >= y0
                    && cy < y1 + patch_r;
                if !overlaps_mask {
                    candidates.push((cx, cy));
                }
            }
        }
    }

    if !candidates.is_empty() && mw * mh <= 260_000 {
        let mut known = vec![true; w * h];
        for y in y0..y1 {
            let row = y * w;
            for x in x0..x1 {
                known[row + x] = false;
            }
        }

        // Fill mask in concentric onion-peel rings from outer perimeter inward
        let max_layer = mw.min(mh).div_ceil(2);
        let fill_step = patch_r.max(2);
        for layer in 0..max_layer {
            let lx0 = x0 + layer;
            let ly0 = y0 + layer;
            let lx1 = x1.saturating_sub(layer);
            let ly1 = y1.saturating_sub(layer);
            if lx0 >= lx1 || ly0 >= ly1 {
                break;
            }

            let mut ring_pts: Vec<(usize, usize)> = Vec::new();
            for x in (lx0..lx1).step_by(fill_step) {
                ring_pts.push((x, ly0));
                if ly1 > ly0 + 1 {
                    ring_pts.push((x, ly1 - 1));
                }
            }
            for y in (ly0 + 1..ly1.saturating_sub(1)).step_by(fill_step) {
                ring_pts.push((lx0, y));
                if lx1 > lx0 + 1 {
                    ring_pts.push((lx1 - 1, y));
                }
            }

            for (tx, ty) in ring_pts {
                if tx < patch_r || ty < patch_r || tx + patch_r >= w || ty + patch_r >= h {
                    continue;
                }
                let mut best_cand = candidates[0];
                let mut best_err = f32::MAX;

                for &(cx, cy) in &candidates {
                    let mut err = 0.0f32;
                    let mut weight_cnt = 0.0f32;
                    for dy in 0..=(patch_r * 2) {
                        let py = ty + dy - patch_r;
                        let qy = cy + dy - patch_r;
                        for dx in 0..=(patch_r * 2) {
                            let px = tx + dx - patch_r;
                            let qx = cx + dx - patch_r;
                            let is_known = known[py * w + px];
                            let w_px = if is_known { 1.0f32 } else { 0.18f32 };
                            let po = (py * w + px) * 4;
                            let qo = (qy * w + qx) * 4;
                            let dr = f32::from(out[po]) - f32::from(frame.rgba[qo]);
                            let dg = f32::from(out[po + 1]) - f32::from(frame.rgba[qo + 1]);
                            let db = f32::from(out[po + 2]) - f32::from(frame.rgba[qo + 2]);
                            err += (dr * dr + dg * dg + db * db) * w_px;
                            weight_cnt += w_px;
                        }
                    }
                    let norm_err = err / weight_cnt.max(1.0);
                    if norm_err < best_err {
                        best_err = norm_err;
                        best_cand = (cx, cy);
                    }
                }

                let (bcx, bcy) = best_cand;
                for dy in 0..=(patch_r * 2) {
                    let py = ty + dy - patch_r;
                    let qy = bcy + dy - patch_r;
                    for dx in 0..=(patch_r * 2) {
                        let px = tx + dx - patch_r;
                        let qx = bcx + dx - patch_r;
                        if px >= x0 && px < x1 && py >= y0 && py < y1 && !known[py * w + px] {
                            let po = (py * w + px) * 4;
                            let qo = (qy * w + qx) * 4;
                            out[po] = frame.rgba[qo];
                            out[po + 1] = frame.rgba[qo + 1];
                            out[po + 2] = frame.rgba[qo + 2];
                            out[po + 3] = 255;
                            known[py * w + px] = true;
                        }
                    }
                }
            }
        }
    }

    // Step 3: Poisson/harmonic seam blending across mask boundary so illumination transitions seamlessly
    let seam_width = 3usize.min(mw.min(mh).div_ceil(2));
    if mw >= 3 && mh >= 3 && mw * mh <= 260_000 {
        let mut work = vec![0.0f32; mw * mh * 3];
        for ly in 0..mh {
            for lx in 0..mw {
                let off = ((y0 + ly) * w + (x0 + lx)) * 4;
                let wi = (ly * mw + lx) * 3;
                work[wi] = f32::from(out[off]);
                work[wi + 1] = f32::from(out[off + 1]);
                work[wi + 2] = f32::from(out[off + 2]);
            }
        }
        let orig_synth = work.clone();

        for _ in 0..4 {
            let prev = work.clone();
            for ly in 0..mh {
                for lx in 0..mw {
                    let dist_edge = ly
                        .min(mh - 1 - ly)
                        .min(lx)
                        .min(mw - 1 - lx);
                    if dist_edge >= seam_width {
                        continue;
                    }
                    let py = y0 + ly;
                    let px = x0 + lx;
                    let sample_rgb = |nx: usize, ny: usize| -> [f32; 3] {
                        if nx >= x0 && nx < x1 && ny >= y0 && ny < y1 {
                            let idx = ((ny - y0) * mw + (nx - x0)) * 3;
                            [prev[idx], prev[idx + 1], prev[idx + 2]]
                        } else {
                            let off = (ny * w + nx) * 4;
                            [
                                f32::from(out[off]),
                                f32::from(out[off + 1]),
                                f32::from(out[off + 2]),
                            ]
                        }
                    };
                    let up = sample_rgb(px, py.saturating_sub(1));
                    let dn = sample_rgb(px, (py + 1).min(h - 1));
                    let lt = sample_rgb(px.saturating_sub(1), py);
                    let rt = sample_rgb((px + 1).min(w - 1), py);
                    let wi = (ly * mw + lx) * 3;
                    let smooth_w = 0.55f32 / ((dist_edge + 1) as f32);
                    let keep_w = 1.0 - smooth_w;
                    work[wi] =
                        orig_synth[wi] * keep_w + (up[0] + dn[0] + lt[0] + rt[0]) * 0.25 * smooth_w;
                    work[wi + 1] = orig_synth[wi + 1] * keep_w
                        + (up[1] + dn[1] + lt[1] + rt[1]) * 0.25 * smooth_w;
                    work[wi + 2] = orig_synth[wi + 2] * keep_w
                        + (up[2] + dn[2] + lt[2] + rt[2]) * 0.25 * smooth_w;
                }
            }
        }

        for ly in 0..mh {
            for lx in 0..mw {
                let off = ((y0 + ly) * w + (x0 + lx)) * 4;
                let wi = (ly * mw + lx) * 3;
                out[off] = work[wi].round().clamp(0.0, 255.0) as u8;
                out[off + 1] = work[wi + 1].round().clamp(0.0, 255.0) as u8;
                out[off + 2] = work[wi + 2].round().clamp(0.0, 255.0) as u8;
                out[off + 3] = 255;
            }
        }
    }

    Ok((RgbaFrame::new(frame.width, frame.height, out)?, false))
}

// ============================================================================
// 4. Old-Photo AI Colorize & Crease / Scratch Restoration
// ============================================================================

const OLD_PHOTO_COLORIZE_ONNX_NAME: &str = "old_photo_colorize.onnx";

struct CachedOldPhotoSession {
    model_path: PathBuf,
    disk_bytes: u64,
    session: Session,
}

static OLD_PHOTO_SESSION: OnceLock<Mutex<Option<CachedOldPhotoSession>>> = OnceLock::new();

#[inline]
fn lab_inv_f(t: f32) -> f32 {
    if t > (6.0 / 29.0) {
        t * t * t
    } else {
        3.0 * (6.0 / 29.0) * (6.0 / 29.0) * (t - 4.0 / 29.0)
    }
}

#[inline]
fn linear_to_srgb_byte(x: f32) -> u8 {
    let c = x.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 {
        12.92 * c
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round().clamp(0.0, 255.0) as u8
}

fn lab_to_rgb(l: f32, a: f32, b: f32) -> [u8; 3] {
    let fy = (l.clamp(0.0, 100.0) + 16.0) / 116.0;
    let fx = fy + a / 500.0;
    let fz = fy - b / 200.0;

    let x = 0.95047 * lab_inv_f(fx);
    let y = lab_inv_f(fy);
    let z = 1.08883 * lab_inv_f(fz);

    let rl = 3.2404542 * x - 1.5371385 * y - 0.4985314 * z;
    let gl = -0.969_266 * x + 1.8760108 * y + 0.0415560 * z;
    let bl = 0.0556434 * x - 0.2040259 * y + 1.0572252 * z;

    [
        linear_to_srgb_byte(rl),
        linear_to_srgb_byte(gl),
        linear_to_srgb_byte(bl),
    ]
}

/// Morphological bright/dark crease & hairline scratch detector + directional harmonic/exemplar inpainting.
fn detect_and_heal_scratches_rgba(frame: &RgbaFrame) -> RgbaFrame {
    let w = frame.width as usize;
    let h = frame.height as usize;
    if w < 7 || h < 7 {
        return frame.clone();
    }

    let n = w * h;
    let mut luma = vec![0.0f32; n];
    for (idx, px) in frame.rgba.as_chunks::<4>().0.iter().enumerate() {
        luma[idx] =
            0.299 * f32::from(px[0]) + 0.587 * f32::from(px[1]) + 0.114 * f32::from(px[2]);
    }

    // Morphological greyscale opening & closing with radius 2 to isolate thin bright creases & dark hairlines
    let erode = |src: &[f32], r: usize| -> Vec<f32> {
        let mut tmp = vec![0.0f32; n];
        let mut dst = vec![0.0f32; n];
        for y in 0..h {
            let row = y * w;
            for x in 0..w {
                let mut m = 255.0f32;
                let x0 = x.saturating_sub(r);
                let x1 = (x + r).min(w - 1);
                for sx in x0..=x1 {
                    m = m.min(src[row + sx]);
                }
                tmp[row + x] = m;
            }
        }
        for y in 0..h {
            let y0 = y.saturating_sub(r);
            let y1 = (y + r).min(h - 1);
            for x in 0..w {
                let mut m = 255.0f32;
                for sy in y0..=y1 {
                    m = m.min(tmp[sy * w + x]);
                }
                dst[y * w + x] = m;
            }
        }
        dst
    };

    let dilate = |src: &[f32], r: usize| -> Vec<f32> {
        let mut tmp = vec![0.0f32; n];
        let mut dst = vec![0.0f32; n];
        for y in 0..h {
            let row = y * w;
            for x in 0..w {
                let mut m = 0.0f32;
                let x0 = x.saturating_sub(r);
                let x1 = (x + r).min(w - 1);
                for sx in x0..=x1 {
                    m = m.max(src[row + sx]);
                }
                tmp[row + x] = m;
            }
        }
        for y in 0..h {
            let y0 = y.saturating_sub(r);
            let y1 = (y + r).min(h - 1);
            for x in 0..w {
                let mut m = 0.0f32;
                for sy in y0..=y1 {
                    m = m.max(tmp[sy * w + x]);
                }
                dst[y * w + x] = m;
            }
        }
        dst
    };

    let opened = dilate(&erode(&luma, 2), 2);
    let closed = erode(&dilate(&luma, 2), 2);
    let local_mean = box_mean_f32(&luma, w, h, 4);

    // Candidate scratch pixels: sharp top-hat (white crease/crack) or bottom-hat (black scratch/speck)
    // confirmed by directional thinness (at least one axis across 3px span returns to local background).
    let mut raw_mask = vec![false; n];
    for y in 3..(h - 3) {
        let row = y * w;
        for x in 3..(w - 3) {
            let idx = row + x;
            let lv = luma[idx];
            let top_hat = lv - opened[idx];
            let bot_hat = closed[idx] - lv;
            let bg = local_mean[idx];

            let is_bright_crease = top_hat >= 26.0 && (lv - bg) >= 20.0;
            let is_dark_scratch = bot_hat >= 28.0 && (bg - lv) >= 22.0;
            if !is_bright_crease && !is_dark_scratch {
                continue;
            }

            // Directional thinness gate across 4 orientations (span = 3 px)
            let axes: [(isize, isize); 4] = [(3, 0), (0, 3), (3, 3), (3, -3)];
            let mut thin_across_axis = false;
            for (dx, dy) in axes {
                let i1 = ((y as isize - dy) as usize) * w + ((x as isize - dx) as usize);
                let i2 = ((y as isize + dy) as usize) * w + ((x as isize + dx) as usize);
                let l1 = luma[i1];
                let l2 = luma[i2];
                if is_bright_crease && (lv - l1) >= 18.0 && (lv - l2) >= 18.0 {
                    thin_across_axis = true;
                    break;
                }
                if is_dark_scratch && (l1 - lv) >= 20.0 && (l2 - lv) >= 20.0 {
                    thin_across_axis = true;
                    break;
                }
            }
            if thin_across_axis {
                raw_mask[idx] = true;
            }
        }
    }

    // 1-pixel morphological dilation to capture antialiased scratch fringes (capped at 18% of image area)
    let mut mask = raw_mask.clone();
    let mut masked_count = 0usize;
    for y in 1..(h - 1) {
        for x in 1..(w - 1) {
            let idx = y * w + x;
            let hit = raw_mask[idx]
                || raw_mask[idx - 1]
                || raw_mask[idx + 1]
                || raw_mask[idx - w]
                || raw_mask[idx + w];
            if hit {
                mask[idx] = true;
                masked_count += 1;
            }
        }
    }
    if masked_count == 0 || masked_count * 100 > n * 22 {
        return frame.clone();
    }

    // Iterative onion-peel exemplar + harmonic directional inpainting
    let mut out = frame.rgba.clone();
    let mut known: Vec<bool> = mask.iter().map(|&m| !m).collect();

    for pass in 0..8usize {
        let relax_all = pass >= 5;
        let prev_known = known.clone();
        let prev_rgba = out.clone();
        let mut newly_filled = 0usize;

        for y in 1..(h - 1) {
            for x in 1..(w - 1) {
                let idx = y * w + x;
                if prev_known[idx] && !mask[idx] {
                    continue;
                }
                if prev_known[idx] && !relax_all {
                    continue;
                }

                let mut sum_r = 0.0f32;
                let mut sum_g = 0.0f32;
                let mut sum_b = 0.0f32;
                let mut w_total = 0.0f32;

                let y0 = y.saturating_sub(2);
                let y1 = (y + 2).min(h - 1);
                let x0 = x.saturating_sub(2);
                let x1 = (x + 2).min(w - 1);

                for ny in y0..=y1 {
                    for nx in x0..=x1 {
                        if nx == x && ny == y {
                            continue;
                        }
                        let nidx = ny * w + nx;
                        if !prev_known[nidx] && !relax_all {
                            continue;
                        }
                        let dist_sq = ((nx as isize - x as isize).pow(2)
                            + (ny as isize - y as isize).pow(2))
                            as f32;
                        let weight = if prev_known[nidx] {
                            1.0 / dist_sq.max(1.0)
                        } else {
                            0.2 / dist_sq.max(1.0)
                        };
                        let noff = nidx * 4;
                        sum_r += f32::from(prev_rgba[noff]) * weight;
                        sum_g += f32::from(prev_rgba[noff + 1]) * weight;
                        sum_b += f32::from(prev_rgba[noff + 2]) * weight;
                        w_total += weight;
                    }
                }

                if w_total > 1e-5 {
                    let off = idx * 4;
                    out[off] = (sum_r / w_total).round().clamp(0.0, 255.0) as u8;
                    out[off + 1] = (sum_g / w_total).round().clamp(0.0, 255.0) as u8;
                    out[off + 2] = (sum_b / w_total).round().clamp(0.0, 255.0) as u8;
                    if !known[idx] {
                        known[idx] = true;
                        newly_filled += 1;
                    }
                }
            }
        }
        if newly_filled == 0 && pass >= 6 {
            break;
        }
    }

    RgbaFrame {
        width: frame.width,
        height: frame.height,
        rgba: out,
    }
}

fn try_old_photo_colorize_onnx(app_data_dir: &Path, frame: &RgbaFrame) -> Option<RgbaFrame> {
    let runtime_lib = verify_ort_runtime_lib(app_data_dir)?;
    let model_path = vision_models_dir(app_data_dir).join(OLD_PHOTO_COLORIZE_ONNX_NAME);
    let disk_bytes = fs::metadata(&model_path)
        .ok()
        .filter(|m| m.is_file() && m.len() > 64 && m.len() <= MAX_VISION_PACK_BYTES)?
        .len();

    let env = ensure_vision_ort_env(&runtime_lib).ok()?;
    let lock = OLD_PHOTO_SESSION.get_or_init(|| Mutex::new(None));
    let mut guard = lock.lock().ok()?;
    let needs_load = match guard.as_ref() {
        Some(c) => c.model_path != model_path || c.disk_bytes != disk_bytes,
        None => true,
    };
    if needs_load {
        let model_bytes = fs::read(&model_path).ok()?;
        let session = Session::builder(env)
            .ok()?
            .with_optimization_level(GraphOptimizationLevel::All)
            .ok()?
            .commit_from_memory(&model_bytes)
            .ok()?;
        *guard = Some(CachedOldPhotoSession {
            model_path,
            disk_bytes,
            session,
        });
    }

    let session = &mut guard.as_mut()?.session;
    let first_shape = session.inputs().first()?.dtype().tensor_shape()?;
    if first_shape.len() != 4 {
        return None;
    }
    let in_ch = first_shape[1];
    let in_h = usize::try_from(first_shape[2])
        .ok()
        .filter(|&v| (64..=1024).contains(&v))
        .unwrap_or(256);
    let in_w = usize::try_from(first_shape[3])
        .ok()
        .filter(|&v| (64..=1024).contains(&v))
        .unwrap_or(256);

    let resized = resize_rgba_bicubic(frame, in_w as u32, in_h as u32);
    let plane = in_w * in_h;

    if in_ch == 1 {
        // CIE Lab L-channel input (`[1, 1, H, W]` in `0..100` or `0..1`), `[1, 2, H, W]` ab output
        let mut l_in = vec![0.0f32; plane];
        for (i, px) in resized.rgba.as_chunks::<4>().0.iter().enumerate() {
            l_in[i] = rgb_to_lab(px[0], px[1], px[2])[0];
        }
        let t = Tensor::from_array((vec![1usize, 1, in_h, in_w], l_in)).ok()?;
        let outputs = session.run(ort::inputs![t]).ok()?;
        let (oshape, oslice) = outputs[0].try_extract_tensor::<f32>().ok()?;
        if oshape.len() < 4 || oshape[1] < 2 {
            return None;
        }
        let oh = usize::try_from(oshape[2]).ok()?;
        let ow = usize::try_from(oshape[3]).ok()?;
        let oplane = ow.checked_mul(oh)?;
        if oplane == 0 || oslice.len() < 2 * oplane {
            return None;
        }
        let mut ab_small_a = vec![0.0f32; oplane];
        let mut ab_small_b = vec![0.0f32; oplane];
        ab_small_a.copy_from_slice(&oslice[..oplane]);
        ab_small_b.copy_from_slice(&oslice[oplane..2 * oplane]);

        let w = frame.width as usize;
        let h = frame.height as usize;
        let mut out = frame.rgba.clone();
        for y in 0..h {
            let sy = ((y * oh) / h.max(1)).min(oh - 1);
            for x in 0..w {
                let sx = ((x * ow) / w.max(1)).min(ow - 1);
                let off = (y * w + x) * 4;
                let orig_l = rgb_to_lab(out[off], out[off + 1], out[off + 2])[0];
                let a = ab_small_a[sy * ow + sx].clamp(-110.0, 110.0);
                let b = ab_small_b[sy * ow + sx].clamp(-110.0, 110.0);
                let [r, g, bl] = lab_to_rgb(orig_l, a, b);
                out[off] = r;
                out[off + 1] = g;
                out[off + 2] = bl;
            }
        }
        return RgbaFrame::new(frame.width, frame.height, out).ok();
    }

    // 3-channel RGB `[1, 3, H, W]` colorizer model -> merge predicted Lab ab with full-res original L*
    let mut rgb_in = vec![0.0f32; 3 * plane];
    let inv255 = 1.0f32 / 255.0;
    for (i, px) in resized.rgba.as_chunks::<4>().0.iter().enumerate() {
        rgb_in[i] = f32::from(px[0]) * inv255;
        rgb_in[plane + i] = f32::from(px[1]) * inv255;
        rgb_in[2 * plane + i] = f32::from(px[2]) * inv255;
    }
    let t = Tensor::from_array((vec![1usize, 3, in_h, in_w], rgb_in)).ok()?;
    let outputs = session.run(ort::inputs![t]).ok()?;
    let pred = extract_inpaint_output_frame(&outputs)?;
    let pred_full = if pred.width == frame.width && pred.height == frame.height {
        pred
    } else {
        resize_rgba_bicubic(&pred, frame.width, frame.height)
    };
    let mut out = frame.rgba.clone();
    for (dst_px, col_px) in out
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(pred_full.rgba.as_chunks::<4>().0.iter())
    {
        let orig_l = rgb_to_lab(dst_px[0], dst_px[1], dst_px[2])[0];
        let pred_lab = rgb_to_lab(col_px[0], col_px[1], col_px[2]);
        let [r, g, b] = lab_to_rgb(orig_l, pred_lab[1], pred_lab[2]);
        dst_px[0] = r;
        dst_px[1] = g;
        dst_px[2] = b;
    }
    RgbaFrame::new(frame.width, frame.height, out).ok()
}

/// Multi-zone perceptual CIE Lab chrominance colorization + faded silver-gelatin tonal restoration.
fn colorize_old_photo_perceptual_lab(frame: &RgbaFrame, warmth_norm: f32) -> RgbaFrame {
    let w = frame.width as usize;
    let h = frame.height as usize;
    let n = w * h;
    if n == 0 {
        return frame.clone();
    }

    let mut l_plane = vec![0.0f32; n];
    let mut orig_a = vec![0.0f32; n];
    let mut orig_b = vec![0.0f32; n];
    let mut hist = [0u32; 101];
    let mut chroma_sum = 0.0f64;

    for (idx, px) in frame.rgba.as_chunks::<4>().0.iter().enumerate() {
        let lab = rgb_to_lab(px[0], px[1], px[2]);
        l_plane[idx] = lab[0].clamp(0.0, 100.0);
        orig_a[idx] = lab[1];
        orig_b[idx] = lab[2];
        hist[(l_plane[idx].round() as usize).min(100)] += 1;
        chroma_sum += f64::from((lab[1] * lab[1] + lab[2] * lab[2]).sqrt());
    }

    let avg_chroma = (chroma_sum / (n as f64)) as f32;

    // Gentle auto tonal stretch (1%..99%) to lift faded grey fog in vintage prints
    let low_target = (n as u32 / 100).max(1);
    let high_target = (n as u32).saturating_sub(low_target);
    let mut acc = 0u32;
    let mut p01 = 0.0f32;
    let mut p99 = 100.0f32;
    for (bin, &cnt) in hist.iter().enumerate() {
        let prev = acc;
        acc += cnt;
        if prev < low_target && acc >= low_target {
            p01 = bin as f32;
        }
        if prev < high_target && acc >= high_target {
            p99 = bin as f32;
            break;
        }
    }
    let span = (p99 - p01).max(25.0);
    let stretch_strength = if (p99 - p01) < 75.0 { 0.65f32 } else { 0.25f32 };

    // Local spatial structure (smoothness vs micro-texture variance) for multi-zone prior
    let smooth_l = box_mean_f32(&l_plane, w, h, (w.min(h) / 32).clamp(2, 12));
    let mut diff_sq = vec![0.0f32; n];
    for i in 0..n {
        let d = l_plane[i] - smooth_l[i];
        diff_sq[i] = d * d;
    }
    let local_var = box_mean_f32(&diff_sq, w, h, (w.min(h) / 28).clamp(2, 10));

    let mut pred_a = vec![0.0f32; n];
    let mut pred_b = vec![0.0f32; n];
    let w_f = (w.max(1)) as f32;
    let h_f = (h.max(1)) as f32;

    for y in 0..h {
        let ny = (y as f32) / h_f;
        for x in 0..w {
            let nx = (x as f32) / w_f;
            let idx = y * w + x;
            let l_raw = l_plane[idx];
            let l_stretched = ((l_raw - p01) / span * 96.0 + 2.0).clamp(0.0, 100.0);
            let l = l_raw * (1.0 - stretch_strength) + l_stretched * stretch_strength;
            l_plane[idx] = l;

            let tex = local_var[idx].sqrt(); // 0..~25
            let smooth_weight = (1.0 - (tex / 11.0)).clamp(0.0, 1.0);
            let tex_weight = ((tex - 2.5) / 12.0).clamp(0.0, 1.0);

            // Zone 1: Upper-frame atmospheric sky / daylight cool blue-cyan prior
            let sky_spatial = ((0.52 - ny) / 0.52).clamp(0.0, 1.0);
            let sky_luma = ((l - 48.0) / 38.0).clamp(0.0, 1.0) * ((97.0 - l) / 14.0).clamp(0.15, 1.0);
            let w_sky = sky_spatial * sky_luma * (0.45 + 0.55 * smooth_weight);

            // Zone 2: Central portrait / warm skin & indoor midtone prior (L in 38..84)
            let dx_c = (nx - 0.5) * 1.5;
            let dy_c = (ny - 0.48) * 1.4;
            let center_bell = (-(dx_c * dx_c + dy_c * dy_c)).exp();
            let mid_luma = (1.0 - ((l - 62.0).abs() / 26.0)).clamp(0.0, 1.0);
            let w_skin = center_bell * mid_luma * (0.5 + 0.5 * smooth_weight);

            // Zone 3: Lower/mid textured foliage & natural earth chrominance prior
            let ground_spatial = ((ny - 0.25) / 0.65).clamp(0.0, 1.0);
            let veg_luma = (1.0 - ((l - 42.0).abs() / 26.0)).clamp(0.0, 1.0);
            let w_foliage = ground_spatial * veg_luma * tex_weight * (1.0 - 0.55 * center_bell);

            // Zone 4: Warm ambient daylight / golden wood & fabric midtones
            let ambient_mid = (1.0 - ((l - 54.0).abs() / 38.0)).clamp(0.0, 1.0);

            // Combine CIE Lab (a*, b*) priors with highlight/shadow roll-off (pure black/white stay neutral!)
            let neutral_roll = ((l / 16.0).clamp(0.0, 1.0)) * (((100.0 - l) / 14.0).clamp(0.0, 1.0));

            let mut a = -3.8 * w_sky + 10.5 * w_skin - 6.8 * w_foliage + 2.4 * ambient_mid;
            let mut b = -15.5 * w_sky + 16.8 * w_skin + 12.2 * w_foliage + 7.5 * ambient_mid;

            // User warmth control (-1.0 cool daylight .. +1.0 nostalgic warm kodachrome)
            a += warmth_norm * 4.2 * ambient_mid;
            b += warmth_norm * 11.5 * ambient_mid;

            a *= neutral_roll;
            b *= neutral_roll;

            // If input already had rich color (not monochrome/sepia), blend gently instead of overwriting
            if avg_chroma > 18.0 {
                let keep = ((avg_chroma - 18.0) / 24.0).clamp(0.0, 0.78);
                a = orig_a[idx] * keep + a * (1.0 - keep) + warmth_norm * 3.0 * neutral_roll;
                b = orig_b[idx] * keep + b * (1.0 - keep) + warmth_norm * 7.5 * neutral_roll;
            }

            pred_a[idx] = a;
            pred_b[idx] = b;
        }
    }

    // Edge-guided chrominance regularization so color transitions smoothly lock onto luminance edges
    let guide_norm: Vec<f32> = l_plane.iter().map(|&v| v * 0.01).collect();
    let rad = (w.min(h) / 40).clamp(2, 8);
    let norm_a: Vec<f32> = pred_a.iter().map(|&v| (v + 128.0) / 256.0).collect();
    let norm_b: Vec<f32> = pred_b.iter().map(|&v| (v + 128.0) / 256.0).collect();
    let guided_a = guided_filter_alpha(&guide_norm, &norm_a, w, h, rad);
    let guided_b = guided_filter_alpha(&guide_norm, &norm_b, w, h, rad);

    let mut out = frame.rgba.clone();
    for idx in 0..n {
        let off = idx * 4;
        if out[off + 3] == 0 {
            continue;
        }
        let fa = guided_a[idx] * 256.0 - 128.0;
        let fb = guided_b[idx] * 256.0 - 128.0;
        let [r, g, b] = lab_to_rgb(l_plane[idx], fa, fb);
        out[off] = r;
        out[off + 1] = g;
        out[off + 2] = b;
    }

    RgbaFrame {
        width: frame.width,
        height: frame.height,
        rgba: out,
    }
}

/// Restores vintage / scanned old photos by healing bright creases & dark hairline scratches
/// and performing perceptual CIE Lab chrominance colorization (automatically accelerated by
/// `old_photo_colorize.onnx` when imported, with instant 0-MB built-in restoration out-of-the-box).
/// `warmth` accepts either normalized `-1.0..=1.0` or percentage `-100.0..=100.0`.
pub fn restore_and_colorize_old_photo_rgba(
    app_data_dir: &Path,
    frame: &RgbaFrame,
    remove_scratches: bool,
    colorize: bool,
    warmth: f32,
) -> PlatformResult<(RgbaFrame, bool)> {
    validate_rgba_frame(frame)?;
    let warmth_norm = if warmth.abs() > 1.5 {
        (warmth / 100.0).clamp(-1.0, 1.0)
    } else {
        warmth.clamp(-1.0, 1.0)
    };

    let mut working = if remove_scratches {
        detect_and_heal_scratches_rgba(frame)
    } else {
        frame.clone()
    };

    if !colorize {
        // Still apply subtle halo-free micro-detail recovery when only repairing scratches
        let crisp = edge_aware_unsharp_rgba(&working, 0.22);
        return Ok((crisp, false));
    }

    if let Some(onnx_colored) = try_old_photo_colorize_onnx(app_data_dir, &working) {
        if warmth_norm.abs() > 0.02 {
            let mut adjusted = onnx_colored.rgba.clone();
            for px in adjusted.as_chunks_mut::<4>().0 {
                if px[3] == 0 {
                    continue;
                }
                let lab = rgb_to_lab(px[0], px[1], px[2]);
                let roll = ((lab[0] / 16.0).clamp(0.0, 1.0))
                    * (((100.0 - lab[0]) / 14.0).clamp(0.0, 1.0));
                let [r, g, b] = lab_to_rgb(
                    lab[0],
                    lab[1] + warmth_norm * 3.5 * roll,
                    lab[2] + warmth_norm * 9.0 * roll,
                );
                px[0] = r;
                px[1] = g;
                px[2] = b;
            }
            working = RgbaFrame::new(onnx_colored.width, onnx_colored.height, adjusted)?;
        } else {
            working = onnx_colored;
        }
        return Ok((working, true));
    }

    let colorized = colorize_old_photo_perceptual_lab(&working, warmth_norm);
    let refined = edge_aware_unsharp_rgba(&colorized, 0.20);
    Ok((refined, false))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_test_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "pinshot_ai_vision_{tag}_{}",
            uuid::Uuid::new_v4().simple()
        ));
        let _ = fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn super_res_2x_upscales_dimensions_and_clamps_4096() {
        let dir = temp_test_dir("superres");
        let w = 24u32;
        let h = 16u32;
        let mut rgba = vec![255u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let off = ((y * w + x) * 4) as usize;
                rgba[off] = if x < 12 { 30 } else { 220 };
                rgba[off + 1] = 120;
                rgba[off + 2] = 180;
                rgba[off + 3] = 255;
            }
        }
        let frame = RgbaFrame::new(w, h, rgba).expect("valid frame");
        let (out, used_ai) =
            enhance_super_resolution_rgba(&dir, &frame, 2, 0.35).expect("2x upscale succeeds");
        assert!(!used_ai);
        assert_eq!(out.width, 48);
        assert_eq!(out.height, 32);

        let (cw, ch) = compute_clamped_upscale_dims(2000, 1500, 4);
        assert_eq!(cw, 4096);
        assert_eq!(ch, 3072);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn hair_level_alpha_matte_clears_background_and_preserves_subject() {
        let dir = temp_test_dir("matte");
        let w = 32u32;
        let h = 32u32;
        let mut rgba = vec![245u8; (w * h * 4) as usize];
        for y in 10..22 {
            for x in 10..22 {
                let off = ((y * w + x) * 4) as usize;
                rgba[off] = 28;
                rgba[off + 1] = 64;
                rgba[off + 2] = 185;
                rgba[off + 3] = 255;
            }
        }
        let frame = RgbaFrame::new(w, h, rgba).expect("valid frame");
        let (matted, used_ai) =
            compute_hair_level_alpha_matte_rgba(&dir, &frame, 2.0).expect("matte succeeds");
        assert!(!used_ai);
        // Outer white border should become fully transparent
        assert_eq!(matted.rgba[3], 0);
        assert_eq!(matted.rgba[((h - 1) * w * 4 + 3) as usize], 0);
        // Center subject must remain solidly opaque
        let center_a = matted.rgba[((16 * w + 16) * 4 + 3) as usize];
        assert_eq!(center_a, 255);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn exemplar_inpaint_cleanly_replaces_masked_watermark_pixels() {
        let dir = temp_test_dir("inpaint");
        let w = 40u32;
        let h = 40u32;
        let mut rgba = vec![255u8; (w * h * 4) as usize];
        // Textured blue-teal background
        for y in 0..h {
            for x in 0..w {
                let off = ((y * w + x) * 4) as usize;
                let stripe = if (x + y) % 4 < 2 { 10u8 } else { 0u8 };
                rgba[off] = 40 + stripe;
                rgba[off + 1] = 140 + stripe;
                rgba[off + 2] = 190 + stripe;
                rgba[off + 3] = 255;
            }
        }
        // Bright red stamp inside [15..25, 15..25]
        for y in 15..25 {
            for x in 15..25 {
                let off = ((y * w + x) * 4) as usize;
                rgba[off] = 250;
                rgba[off + 1] = 10;
                rgba[off + 2] = 10;
            }
        }
        let frame = RgbaFrame::new(w, h, rgba).expect("valid frame");
        let (healed, used_ai) = exemplar_inpaint_region_rgba(
            &dir,
            &frame,
            RectArea {
                x: 15,
                y: 15,
                width: 10,
                height: 10,
            },
        )
        .expect("inpaint succeeds");
        assert!(!used_ai);
        let center_off = ((20 * w + 20) * 4) as usize;
        // Bright red stamp should be completely replaced by cool background texture
        assert!(healed.rgba[center_off] < 95);
        assert!(healed.rgba[center_off + 2] > 140);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn vision_pack_install_inspect_and_uninstall_lifecycle_works() {
        let dir = temp_test_dir("packs");
        let initial = inspect_vision_packs(&dir);
        assert_eq!(initial.len(), 3);
        assert!(initial.iter().all(|p| !p.installed));

        let fake_file = dir.join("sample_model.bin");
        let payload = vec![0xABu8; 4096];
        fs::write(&fake_file, &payload).expect("write fake pack");

        let installed =
            install_vision_pack_from_file(&dir, VisionPackId::PortraitMatte, &fake_file)
                .expect("install pack");
        assert!(installed.installed);
        assert_eq!(installed.disk_bytes, 4096);
        assert_eq!(installed.sha256.len(), 64);

        let after_remove =
            uninstall_vision_pack(&dir, VisionPackId::PortraitMatte).expect("uninstall pack");
        assert!(!after_remove.installed);
        assert_eq!(after_remove.disk_bytes, 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn vision_manifest_deserializes_packs_and_runtimes() {
        let json = r#"{
            "version": "pinshot-vision-2026.1",
            "ortApiVersion": 20,
            "packs": {
                "super_res": {
                    "id": "super_res",
                    "fileName": "pinshot_superres_x2.onnx",
                    "url": "https://fwpt.cn/downloads/pinshot-models/pinshot_superres_x2.onnx",
                    "sizeBytes": 5500000,
                    "sizeLabel": "5.3 MB",
                    "sha256": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
                }
            },
            "runtimes": {
                "windows-x64": {
                    "fileName": "ort-runtime-windows-x64.zip",
                    "url": "https://fwpt.cn/downloads/pinshot-models/ort-runtime-windows-x64.zip",
                    "sizeBytes": 4500000,
                    "sha256": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
                    "runtimeLib": "onnxruntime.dll",
                    "runtimeLibSha256": "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc"
                }
            }
        }"#;
        let parsed: VisionPacksManifest =
            serde_json::from_str(json).expect("manifest parses cleanly");
        assert_eq!(parsed.version, "pinshot-vision-2026.1");
        assert_eq!(parsed.packs["super_res"].size_label, "5.3 MB");
        assert_eq!(
            parsed.runtimes["windows-x64"].runtime_lib,
            "onnxruntime.dll"
        );
    }

    #[test]
    fn runtime_lib_install_verifies_sha256_and_supports_zip_and_raw() {
        let dir = temp_test_dir("runtime");
        assert!(find_ort_runtime_lib(&dir).is_none());
        assert!(verify_ort_runtime_lib(&dir).is_none());

        let raw_lib: Vec<u8> = (0..4096usize)
            .map(|i| ((i.wrapping_mul(73).wrapping_add(19)) ^ (i >> 3)) as u8)
            .collect();
        let raw_sha = sha256_hex_bytes(&raw_lib);

        // Wrong expected SHA-256 must fail
        let bad_sha = "0".repeat(64);
        assert!(
            install_vision_runtime_from_bytes(&dir, &raw_lib, Some(&bad_sha), None).is_err()
        );

        // Build a valid ZIP archive containing ORT_RUNTIME_LIB_NAME
        let mut zip_buf = Vec::new();
        {
            use std::io::Write as _;
            let mut zw = zip::ZipWriter::new(Cursor::new(&mut zip_buf));
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            zw.start_file(ORT_RUNTIME_LIB_NAME, opts)
                .expect("start zip entry");
            zw.write_all(&raw_lib).expect("write zip entry");
            zw.finish().expect("finish zip");
        }
        let zip_sha = sha256_hex_bytes(&zip_buf);

        let installed_path = install_vision_runtime_from_bytes(
            &dir,
            &zip_buf,
            Some(&zip_sha),
            Some(&raw_sha),
        )
        .expect("zip runtime install succeeds");
        assert!(installed_path.is_file());
        assert!(find_ort_runtime_lib(&dir).is_some());
        assert!(verify_ort_runtime_lib(&dir).is_some());
        assert!(inspect_vision_pack(&dir, VisionPackId::SuperRes).runtime_ready);

        // Tampering with the on-disk runtime library must fail SHA-256 verification
        let mut tampered = raw_lib.clone();
        tampered[128] ^= 0xFF;
        fs::write(&installed_path, &tampered).expect("tamper runtime");
        assert!(verify_ort_runtime_lib(&dir).is_none());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn vision_pack_install_verified_rejects_bad_sha256_and_html_error() {
        let dir = temp_test_dir("verify_pack");
        let html_err = b"<html><body>404 Not Found</body></html>                                        ";
        assert!(install_vision_pack_from_bytes_verified(
            &dir,
            VisionPackId::SuperRes,
            html_err,
            None,
        )
        .is_err());

        let payload = vec![0x08u8; 2048];
        let good_sha = sha256_hex_bytes(&payload);
        let bad_sha = "f".repeat(64);
        assert!(install_vision_pack_from_bytes_verified(
            &dir,
            VisionPackId::SuperRes,
            &payload,
            Some(&bad_sha),
        )
        .is_err());

        let ok = install_vision_pack_from_bytes_verified(
            &dir,
            VisionPackId::SuperRes,
            &payload,
            Some(&good_sha),
        )
        .expect("verified install succeeds");
        assert!(ok.installed);
        assert_eq!(ok.sha256, good_sha);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn super_res_input_spec_detects_rgb3_and_luma_y1() {
        let rgb_dyn = parse_super_res_input_spec(&[1, 3, -1, -1]).expect("rgb dyn");
        assert_eq!(rgb_dyn.kind, SuperResInputKind::Rgb3);
        assert_eq!(rgb_dyn.fixed_height, None);
        assert_eq!(rgb_dyn.fixed_width, None);

        let espcn = parse_super_res_input_spec(&[1, 1, 224, 224]).expect("espcn y1");
        assert_eq!(espcn.kind, SuperResInputKind::LumaY1);
        assert_eq!(espcn.fixed_height, Some(224));
        assert_eq!(espcn.fixed_width, Some(224));

        assert!(parse_super_res_input_spec(&[1, 4, 256, 256]).is_none());
    }

    #[test]
    fn super_res_tiled_blending_covers_large_frame_seamlessly() {
        let spans = plan_1d_tiles(600, 256, 24);
        assert!(spans.len() >= 3);
        assert_eq!(spans.first().unwrap().0, 0);
        let last = spans.last().unwrap();
        assert_eq!(last.0 + last.1, 600);
        for pair in spans.windows(2) {
            let overlap = (pair[0].0 + pair[0].1).saturating_sub(pair[1].0);
            assert!(overlap >= 24, "expected >=24 overlap, got {overlap}");
        }

        let w_left_edge = compute_tile_feather_weights_1d(0, 64, 128, 16);
        assert!((w_left_edge[0] - 1.0).abs() < 1e-6);
        assert!(w_left_edge[63] > 0.0 && w_left_edge[63] < 0.2);

        // Synthetic 340x300 smooth gradient with semi-transparent alpha
        let w = 340u32;
        let h = 300u32;
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let off = ((y * w + x) * 4) as usize;
                rgba[off] = ((x * 200) / w) as u8;
                rgba[off + 1] = ((y * 200) / h) as u8;
                rgba[off + 2] = 140;
                rgba[off + 3] = 220;
            }
        }
        let frame = RgbaFrame::new(w, h, rgba).expect("valid frame");
        let stitched = blend_tiled_super_res(&frame, 160, 160, 24, |tile| {
            Some(resize_rgba_lanczos3(tile, tile.width * 2, tile.height * 2))
        })
        .expect("tiled blend succeeds");
        assert_eq!(stitched.width, 680);
        assert_eq!(stitched.height, 600);
        // Check seam column around x=310..330 has smooth blue=140 and alpha=220 with zero seam dip
        for y in [10usize, 300, 580] {
            for x in [0usize, 310, 320, 330, 679] {
                let off = (y * 680 + x) * 4;
                assert!(
                    (i32::from(stitched.rgba[off + 2]) - 140).abs() <= 2,
                    "seam artifact at ({x},{y}): B={}",
                    stitched.rgba[off + 2]
                );
                assert_eq!(stitched.rgba[off + 3], 220);
            }
        }
    }

    #[test]
    fn matte_and_inpaint_input_specs_adapt_dynamically() {
        let u2netp = parse_matte_input_spec(&[1, 3, 320, 320]).expect("u2netp");
        assert_eq!(u2netp.norm, MatteNormMode::ImageNet);
        assert_eq!(resolve_matte_working_dims(1920, 1080, u2netp), (320, 320));

        let modnet_dyn = parse_matte_input_spec(&[1, 3, -1, -1]).expect("modnet dyn");
        assert_eq!(modnet_dyn.norm, MatteNormMode::NegOneToOne);
        let (mw, mh) = resolve_matte_working_dims(1920, 1080, modnet_dyn);
        assert_eq!(mw, 512);
        assert!(mh.is_multiple_of(32));
        assert!((256..=512).contains(&mh));

        let migan = parse_inpaint_input_spec(&[
            ("image", TensorElementType::Uint8, &[1, 3, -1, -1]),
            ("mask", TensorElementType::Uint8, &[1, 1, -1, -1]),
        ])
        .expect("migan");
        assert_eq!(
            migan.mode,
            InpaintInputMode::TwoInputUint8 { mask_first: false }
        );
        assert_eq!(migan.fixed_width, None);

        let lama_rev = parse_inpaint_input_spec(&[
            ("mask", TensorElementType::Float32, &[1, 1, 512, 512]),
            ("image", TensorElementType::Float32, &[1, 3, 512, 512]),
        ])
        .expect("lama");
        assert_eq!(
            lama_rev.mode,
            InpaintInputMode::TwoInputFloat32 { mask_first: true }
        );
        assert_eq!(lama_rev.fixed_width, Some(512));

        let single4 = parse_inpaint_input_spec(&[
            ("input", TensorElementType::Float32, &[1, 4, 256, 256]),
        ])
        .expect("single4");
        assert_eq!(single4.mode, InpaintInputMode::SingleInput4ChFloat32);
        assert_eq!(single4.fixed_height, Some(256));
    }

    #[test]
    fn old_photo_scratch_restoration_and_perceptual_colorization_work() {
        let dir = temp_test_dir("old_photo");
        let w = 48u32;
        let h = 48u32;
        let mut rgba = vec![255u8; (w * h * 4) as usize];
        // Monochrome greyscale vintage gradient (L ~ 45..78)
        for y in 0..h {
            for x in 0..w {
                let g = (95 + (y * 80) / h + ((x * 7 + y * 3) % 9)) as u8;
                let off = ((y * w + x) * 4) as usize;
                rgba[off] = g;
                rgba[off + 1] = g;
                rgba[off + 2] = g;
                rgba[off + 3] = 255;
            }
        }
        // Inject a sharp bright white vertical crease at x = 20 and a dark scratch at y = 30
        for y in 6..42 {
            let off = ((y * w + 20) * 4) as usize;
            rgba[off] = 252;
            rgba[off + 1] = 252;
            rgba[off + 2] = 252;
        }
        for x in 8..40 {
            let off = ((30 * w + x) * 4) as usize;
            rgba[off] = 8;
            rgba[off + 1] = 8;
            rgba[off + 2] = 8;
        }

        let src = RgbaFrame::new(w, h, rgba).expect("old photo frame");
        let (restored, used_ai) =
            restore_and_colorize_old_photo_rgba(&dir, &src, true, true, 0.35)
                .expect("restore and colorize");
        assert!(!used_ai);
        assert_eq!((restored.width, restored.height), (w, h));

        // 1. White crease at (20, 18) must be healed down close to surrounding midtone (~130), not 252!
        let crease_off = ((18 * w + 20) * 4) as usize;
        let crease_luma = (u16::from(restored.rgba[crease_off])
            + u16::from(restored.rgba[crease_off + 1])
            + u16::from(restored.rgba[crease_off + 2]))
            / 3;
        assert!(
            crease_luma < 190,
            "expected bright white crease to be healed, got luma={crease_luma}"
        );

        // 2. Dark scratch at (14, 30) must be lifted close to surrounding midtone, not 8!
        let dark_off = ((30 * w + 14) * 4) as usize;
        let dark_luma = (u16::from(restored.rgba[dark_off])
            + u16::from(restored.rgba[dark_off + 1])
            + u16::from(restored.rgba[dark_off + 2]))
            / 3;
        assert!(
            dark_luma > 80,
            "expected dark scratch to be healed, got luma={dark_luma}"
        );

        // 3. Monochrome input must gain non-zero perceptual color chrominance (R != B)
        let mut colored_pixels = 0usize;
        for px in restored.rgba.as_chunks::<4>().0 {
            if px[0].abs_diff(px[2]) >= 6 {
                colored_pixels += 1;
            }
        }
        assert!(
            colored_pixels > (w * h / 4) as usize,
            "expected natural Lab colorization on monochrome photo, got {colored_pixels} colored pixels"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore = "Requires PINSHOT_E2E_MODELS_DIR with real ONNX models and ORT runtime zip"]
    fn real_onnx_end_to_end_all_three_vision_packs() {
        let Ok(src_dir_str) = std::env::var("PINSHOT_E2E_MODELS_DIR") else {
            return;
        };
        let src_dir = PathBuf::from(src_dir_str);
        let app_dir = temp_test_dir("real_e2e");

        let rt_bytes = fs::read(src_dir.join("ort-runtime-windows-x64.zip"))
            .expect("read real ort-runtime-windows-x64.zip");
        let rt_sha = sha256_hex_bytes(&rt_bytes);
        install_vision_runtime_from_bytes(&app_dir, &rt_bytes, Some(&rt_sha), None)
            .expect("install real ORT runtime zip");
        assert!(verify_ort_runtime_lib(&app_dir).is_some());
        for pack in VisionPackId::ALL {
            let p = src_dir.join(pack.file_name());
            let bytes = fs::read(&p).expect("read real onnx model");
            let sha = sha256_hex_bytes(&bytes);
            let st = install_vision_pack_from_file_verified(&app_dir, pack, &p, Some(&sha))
                .expect("install real onnx pack");
            assert!(st.installed && st.runtime_ready);
        }

        // 1. Tiled 2x Super-Res (> 256px to exercise multi-tile seam blending with real EDSR-2x!)
        let sr_w = 280u32;
        let sr_h = 270u32;
        let mut sr_rgba = vec![255u8; (sr_w * sr_h * 4) as usize];
        for (i, px) in sr_rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let x = (i as u32) % sr_w;
            px[0] = if x < sr_w / 2 { 190 } else { 60 };
            px[1] = 110;
            px[2] = 75;
            px[3] = 255;
        }
        let sr_frame = RgbaFrame::new(sr_w, sr_h, sr_rgba).expect("sr frame");
        let (sr_out, sr_used_ai) =
            enhance_super_resolution_rgba(&app_dir, &sr_frame, 2, 0.2).expect("real sr ok");
        assert!(sr_used_ai, "SuperRes must use real AI pack");
        assert_eq!((sr_out.width, sr_out.height), (sr_w * 2, sr_h * 2));

        // 2. Portrait / subject matting with real U2NetP
        let m_w = 128u32;
        let m_h = 128u32;
        let mut m_rgba = vec![245u8; (m_w * m_h * 4) as usize];
        for y in 28..100 {
            for x in 28..100 {
                let off = ((y * m_w + x) * 4) as usize;
                m_rgba[off] = 35;
                m_rgba[off + 1] = 65;
                m_rgba[off + 2] = 180;
                m_rgba[off + 3] = 255;
            }
        }
        let m_frame = RgbaFrame::new(m_w, m_h, m_rgba).expect("matte frame");
        let (m_out, m_used_ai) =
            compute_hair_level_alpha_matte_rgba(&app_dir, &m_frame, 2.0).expect("real matte ok");
        assert!(m_used_ai, "PortraitMatte must use real AI pack");
        assert_eq!((m_out.width, m_out.height), (m_w, m_h));

        // 3. Smart inpaint with real MI-GAN 512 uint8
        let i_w = 256u32;
        let i_h = 256u32;
        let mut i_rgba = vec![255u8; (i_w * i_h * 4) as usize];
        for px in i_rgba.as_chunks_mut::<4>().0.iter_mut() {
            px[0] = 50;
            px[1] = 145;
            px[2] = 205;
            px[3] = 255;
        }
        for y in 110..146 {
            for x in 110..146 {
                let off = ((y * i_w + x) * 4) as usize;
                i_rgba[off] = 250;
                i_rgba[off + 1] = 10;
                i_rgba[off + 2] = 10;
            }
        }
        let i_frame = RgbaFrame::new(i_w, i_h, i_rgba).expect("inpaint frame");
        let (i_out, i_used_ai) = exemplar_inpaint_region_rgba(
            &app_dir,
            &i_frame,
            RectArea {
                x: 110,
                y: 110,
                width: 36,
                height: 36,
            },
        )
        .expect("real inpaint ok");
        assert!(i_used_ai, "SmartInpaint must use real AI pack");
        let center_off = ((128 * i_w + 128) * 4) as usize;
        assert!(
            i_out.rgba[center_off] < 120,
            "red stamp should be erased, got R={}",
            i_out.rgba[center_off]
        );

        let _ = fs::remove_dir_all(&app_dir);
    }
}
