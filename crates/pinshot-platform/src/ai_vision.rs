use crate::common::{now_epoch_ms, PlatformError, PlatformResult, RgbaFrame};
use crate::ocr_preprocess::resize_rgba_bicubic;
use crate::ppocr_engine::{ppocr_model_dir, sha256_hex_bytes, ORT_RUNTIME_LIB_NAME};
use image::{imageops::FilterType, RgbaImage};
use ort::{
    environment::Environment,
    session::{builder::GraphOptimizationLevel, Session},
    value::Tensor,
};
use pinshot_core::types::RectArea;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

pub const DEFAULT_VISION_PACK_BASE_URL: &str = "https://fwpt.cn/downloads/pinshot-models";
pub const MAX_VISION_PACK_BYTES: u64 = 160 * 1024 * 1024;
pub const MAX_SUPER_RES_EDGE: u32 = 4096;

const PACK_META_FILE: &str = "vision_packs_meta.json";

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
            Self::SuperRes => "~17 MB",
            Self::PortraitMatte => "~4.7 MB",
            Self::SmartInpaint => "~24 MB",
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
}

struct CachedVisionSession {
    model_path: PathBuf,
    session: Session,
}

static VISION_ORT_ENV: OnceLock<Mutex<Option<&'static Environment>>> = OnceLock::new();
static VISION_SESSIONS: OnceLock<Mutex<HashMap<VisionPackId, CachedVisionSession>>> =
    OnceLock::new();

fn session_map() -> &'static Mutex<HashMap<VisionPackId, CachedVisionSession>> {
    VISION_SESSIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn vision_models_dir(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join("vision_models")
}

fn find_ort_runtime_lib(app_data_dir: &Path) -> Option<PathBuf> {
    let candidates = [
        vision_models_dir(app_data_dir).join(ORT_RUNTIME_LIB_NAME),
        ppocr_model_dir(app_data_dir).join(ORT_RUNTIME_LIB_NAME),
    ];
    for candidate in candidates {
        if let Ok(meta) = fs::metadata(&candidate) {
            if meta.is_file() && meta.len() > 1024 {
                return Some(candidate);
            }
        }
    }
    None
}

fn ensure_vision_ort_env(runtime_lib_path: &Path) -> PlatformResult<&'static Environment> {
    let slot = VISION_ORT_ENV.get_or_init(|| Mutex::new(None));
    let mut guard = slot
        .lock()
        .map_err(|_| PlatformError::Image("视觉增强运行环境锁异常".to_string()))?;
    if let Some(env) = *guard {
        return Ok(env);
    }
    let env = ort::init_from(runtime_lib_path)
        .map_err(|e| PlatformError::Image(format!("加载视觉增强运行库失败: {e}")))?
        .with_name("pinshot-vision")
        .build()
        .map_err(|e| PlatformError::Image(format!("初始化视觉增强环境失败: {e}")))?;
    let leaked: &'static Environment = Box::leak(Box::new(env));
    *guard = Some(leaked);
    Ok(leaked)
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

    VisionPackStatus {
        id: pack_id,
        display_name: pack_id.display_name().to_string(),
        description: pack_id.description().to_string(),
        size_label: pack_id.size_label().to_string(),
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
    install_vision_pack_from_bytes(app_data_dir, pack_id, &bytes)
}

pub fn install_vision_pack_from_bytes(
    app_data_dir: &Path,
    pack_id: VisionPackId,
    bytes: &[u8],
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
            sha256: sha256_hex_bytes(bytes),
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
    let runtime_lib = find_ort_runtime_lib(app_data_dir)?;
    let model_path = vision_models_dir(app_data_dir).join(pack_id.file_name());
    if !model_path.is_file() || fs::metadata(&model_path).map(|m| m.len()).unwrap_or(0) <= 64 {
        return None;
    }

    let env = ensure_vision_ort_env(&runtime_lib).ok()?;
    let mut map = session_map().lock().ok()?;
    let needs_load = match map.get(&pack_id) {
        Some(cached) => cached.model_path != model_path,
        None => true,
    };
    if needs_load {
        let threads = std::thread::available_parallelism()
            .map(|n| n.get().clamp(2, 6))
            .unwrap_or(4);
        let mut builder = Session::builder(env)
            .ok()?
            .with_optimization_level(GraphOptimizationLevel::Level3)
            .ok()?
            .with_intra_threads(threads)
            .ok()?;
        let session = builder.commit_from_file(&model_path).ok()?;
        map.insert(
            pack_id,
            CachedVisionSession {
                model_path,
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

fn run_super_res_session_single(session: &mut Session, tile: &RgbaFrame) -> Option<RgbaFrame> {
    let w = tile.width as usize;
    let h = tile.height as usize;
    let plane = w * h;
    let mut input_data = vec![0.0f32; 3 * plane];
    let inv255 = 1.0f32 / 255.0f32;
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let si = (row + x) * 4;
            let di = row + x;
            input_data[di] = f32::from(tile.rgba[si]) * inv255;
            input_data[plane + di] = f32::from(tile.rgba[si + 1]) * inv255;
            input_data[2 * plane + di] = f32::from(tile.rgba[si + 2]) * inv255;
        }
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
    if ow == 0 || oh == 0 || ow > MAX_SUPER_RES_EDGE as usize || oh > MAX_SUPER_RES_EDGE as usize {
        return None;
    }
    let out_plane = ow * oh;
    if out_slice.len() < 3 * out_plane {
        return None;
    }

    let alpha_resized = resize_rgba_lanczos3(tile, ow as u32, oh as u32);
    let mut out_rgba = vec![255u8; out_plane * 4];
    for i in 0..out_plane {
        let r = (out_slice[i].clamp(0.0, 1.0) * 255.0).round() as u8;
        let g = (out_slice[out_plane + i].clamp(0.0, 1.0) * 255.0).round() as u8;
        let b = (out_slice[2 * out_plane + i].clamp(0.0, 1.0) * 255.0).round() as u8;
        let off = i * 4;
        out_rgba[off] = r;
        out_rgba[off + 1] = g;
        out_rgba[off + 2] = b;
        out_rgba[off + 3] = alpha_resized.rgba[off + 3];
    }
    RgbaFrame::new(ow as u32, oh as u32, out_rgba).ok()
}

fn try_super_res_ai_pack(
    app_data_dir: &Path,
    frame: &RgbaFrame,
    target_w: u32,
    target_h: u32,
) -> Option<RgbaFrame> {
    if frame.width > 1024 || frame.height > 1024 {
        return None;
    }
    let upscaled = with_vision_session(app_data_dir, VisionPackId::SuperRes, |session| {
        run_super_res_session_single(session, frame)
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

fn try_portrait_matte_ai_pack(
    app_data_dir: &Path,
    frame: &RgbaFrame,
    feather_px: f32,
) -> Option<RgbaFrame> {
    let model_side = 320u32;
    let resized = resize_rgba_bicubic(frame, model_side, model_side);
    let side = model_side as usize;
    let plane = side * side;
    let mut input = vec![0.0f32; 3 * plane];
    let inv255 = 1.0f32 / 255.0f32;
    for i in 0..plane {
        let off = i * 4;
        input[i] = (f32::from(resized.rgba[off]) * inv255 - 0.485) / 0.229;
        input[plane + i] = (f32::from(resized.rgba[off + 1]) * inv255 - 0.456) / 0.224;
        input[2 * plane + i] = (f32::from(resized.rgba[off + 2]) * inv255 - 0.406) / 0.225;
    }

    let mask_small: (usize, usize, Vec<f32>) =
        with_vision_session(app_data_dir, VisionPackId::PortraitMatte, |session| {
            let tensor = Tensor::from_array((vec![1usize, 3, side, side], input)).ok()?;
            let outputs = session.run(ort::inputs![tensor]).ok()?;
            let (out_shape, out_slice) = outputs[0].try_extract_tensor::<f32>().ok()?;
            let dims: &[i64] = out_shape;
            let (mh, mw) = if dims.len() >= 4 {
                (
                    usize::try_from(dims[2]).ok()?,
                    usize::try_from(dims[3]).ok()?,
                )
            } else if dims.len() == 3 {
                (
                    usize::try_from(dims[1]).ok()?,
                    usize::try_from(dims[2]).ok()?,
                )
            } else {
                return None;
            };
            if mw == 0 || mh == 0 || out_slice.len() < mw * mh {
                return None;
            }
            let mut min_v = f32::MAX;
            let mut max_v = f32::MIN;
            for &v in &out_slice[..mw * mh] {
                min_v = min_v.min(v);
                max_v = max_v.max(v);
            }
            let needs_sigmoid = min_v < -0.05 || max_v > 1.05;
            let mut probs = Vec::with_capacity(mw * mh);
            for &v in &out_slice[..mw * mh] {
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
    for (i, slot) in guide.iter_mut().enumerate() {
        let off = i * 4;
        *slot = (0.299 * f32::from(frame.rgba[off])
            + 0.587 * f32::from(frame.rgba[off + 1])
            + 0.114 * f32::from(frame.rgba[off + 2]))
            / 255.0;
    }
    let refined = guided_filter_alpha(&guide, &alpha, w, h, radius);

    let mut out = frame.rgba.clone();
    for (i, &ref_alpha) in refined.iter().enumerate() {
        let off = i * 4;
        let orig_a = f32::from(out[off + 3]) / 255.0;
        out[off + 3] = (orig_a * ref_alpha * 255.0).round().clamp(0.0, 255.0) as u8;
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
    let pad = mw.max(mh).clamp(48, 192);
    let cx0 = x0.saturating_sub(pad);
    let cy0 = y0.saturating_sub(pad);
    let cx1 = (x1 + pad).min(w);
    let cy1 = (y1 + pad).min(h);
    let cw = cx1 - cx0;
    let ch = cy1 - cy0;
    if cw < 8 || ch < 8 {
        return None;
    }

    let model_side = 256usize;
    let mut crop_rgba = vec![0u8; cw * ch * 4];
    for row in 0..ch {
        let src_start = ((cy0 + row) * w + cx0) * 4;
        let dst_start = row * cw * 4;
        crop_rgba[dst_start..dst_start + cw * 4]
            .copy_from_slice(&frame.rgba[src_start..src_start + cw * 4]);
    }
    let crop_frame = RgbaFrame::new(cw as u32, ch as u32, crop_rgba).ok()?;
    let resized = resize_rgba_bicubic(&crop_frame, model_side as u32, model_side as u32);

    let plane = model_side * model_side;
    let mut img_chw = vec![0.0f32; 3 * plane];
    let mut mask_chw = vec![0.0f32; plane];
    let inv255 = 1.0f32 / 255.0f32;

    for y in 0..model_side {
        let sy = cy0 + (y * ch) / model_side;
        for x in 0..model_side {
            let sx = cx0 + (x * cw) / model_side;
            let idx = y * model_side + x;
            let off = idx * 4;
            let in_mask = sx >= x0 && sx < x1 && sy >= y0 && sy < y1;
            mask_chw[idx] = if in_mask { 1.0 } else { 0.0 };
            if in_mask {
                img_chw[idx] = 0.0;
                img_chw[plane + idx] = 0.0;
                img_chw[2 * plane + idx] = 0.0;
            } else {
                img_chw[idx] = f32::from(resized.rgba[off]) * inv255;
                img_chw[plane + idx] = f32::from(resized.rgba[off + 1]) * inv255;
                img_chw[2 * plane + idx] = f32::from(resized.rgba[off + 2]) * inv255;
            }
        }
    }

    let pred_frame: RgbaFrame =
        with_vision_session(app_data_dir, VisionPackId::SmartInpaint, |session| {
            let extract_frame = |outputs: ort::session::SessionOutputs<'_>| -> Option<RgbaFrame> {
                let (out_shape, out_slice) = outputs[0].try_extract_tensor::<f32>().ok()?;
                let dims: &[i64] = out_shape;
                if dims.len() < 4 || dims[1] < 3 {
                    return None;
                }
                let oh = usize::try_from(dims[2]).ok()?;
                let ow = usize::try_from(dims[3]).ok()?;
                let oplane = ow * oh;
                if oplane == 0 || out_slice.len() < 3 * oplane {
                    return None;
                }
                let max_val = out_slice
                    .iter()
                    .take(3 * oplane)
                    .copied()
                    .fold(0.0f32, f32::max);
                let scale_out = if max_val > 2.0 { 1.0 } else { 255.0 };
                let mut rgba = vec![255u8; oplane * 4];
                for i in 0..oplane {
                    rgba[i * 4] = (out_slice[i] * scale_out).round().clamp(0.0, 255.0) as u8;
                    rgba[i * 4 + 1] =
                        (out_slice[oplane + i] * scale_out).round().clamp(0.0, 255.0) as u8;
                    rgba[i * 4 + 2] =
                        (out_slice[2 * oplane + i] * scale_out).round().clamp(0.0, 255.0) as u8;
                }
                RgbaFrame::new(ow as u32, oh as u32, rgba).ok()
            };

            let img_t = Tensor::from_array((vec![1usize, 3, model_side, model_side], img_chw.clone())).ok()?;
            let mask_t = Tensor::from_array((vec![1usize, 1, model_side, model_side], mask_chw.clone())).ok()?;

            let two_input_res = {
                match session.run(ort::inputs![img_t, mask_t]) {
                    Ok(out) => extract_frame(out),
                    Err(_) => None,
                }
            };
            if let Some(frame) = two_input_res {
                return Some(frame);
            }

            let mut combined = Vec::with_capacity(4 * plane);
            combined.extend_from_slice(&img_chw);
            combined.extend_from_slice(&mask_chw);
            let t4 = Tensor::from_array((vec![1usize, 4, model_side, model_side], combined)).ok()?;
            let out4 = session.run(ort::inputs![t4]).ok()?;
            extract_frame(out4)
        })?;

    let back = resize_rgba_bicubic(&pred_frame, cw as u32, ch as u32);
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
}
