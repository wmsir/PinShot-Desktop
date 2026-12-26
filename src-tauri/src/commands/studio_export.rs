//! Studio Post-Production Dual-Stream Camera PiP + Dual-Audio Mix Export (Item 7)
//! & Live/Studio Keystroke HUD Recording & Sidecar Persistence Commands (Item 6).

use crate::commands::media::{
    camera_pip_meta_sidecar_path, camera_pip_webm_sidecar_path, ensure_pro_or_paywall_async,
    CameraPipTrackInfo,
};
use crate::state::AppState;
use crate::windows;
use base64::{engine::general_purpose::STANDARD as BASE64_STANDARD, Engine as _};
use pinshot_core::{
    compute_studio_canvas_layout, format_export_file_name, format_recorded_keystroke,
    KeystrokeHudConfig, ProFeatureKey, RecordedKeystrokeEvent, StudioExportFormat,
    StudioExportProgress, StudioExportRequest, StudioOverlayStamp, TimelineMapper,
};
use pinshot_media::studio_project_path;
use pinshot_platform::input_hud::read_cursor_track_sidecar;
use pinshot_platform::{copy_file_to_dir, encode_rgba_png_fast, RgbaFrame};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use tauri::{AppHandle, Emitter, Manager, State};

// ============================================================================
// Item 6: Live Recording Keystroke HUD Buffer & Studio Keystroke Track Sidecar
// ============================================================================

const MAX_RECORDED_KEYSTROKES: usize = 2_000;

static KEYSTROKE_RECORDING_BUFFER: OnceLock<Mutex<Vec<RecordedKeystrokeEvent>>> = OnceLock::new();
static KEYSTROKE_HUD_LIVE_CONFIG: OnceLock<Mutex<KeystrokeHudConfig>> = OnceLock::new();

fn keystroke_buffer_slot() -> &'static Mutex<Vec<RecordedKeystrokeEvent>> {
    KEYSTROKE_RECORDING_BUFFER.get_or_init(|| Mutex::new(Vec::new()))
}

fn keystroke_live_config_slot() -> &'static Mutex<KeystrokeHudConfig> {
    KEYSTROKE_HUD_LIVE_CONFIG.get_or_init(|| Mutex::new(KeystrokeHudConfig::default()))
}

fn keystroke_sidecar_path(video_path: &Path) -> PathBuf {
    let mut os = video_path.as_os_str().to_os_string();
    os.push(".keys.json");
    PathBuf::from(os)
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct StudioKeystrokeTrackSidecar {
    pub version: u32,
    pub video_path: String,
    pub config: KeystrokeHudConfig,
    pub events: Vec<RecordedKeystrokeEvent>,
}

/// Records a keystroke event during active screen recording using the privacy-safe filter
/// (plain single-char typing is strictly suppressed unless `show_all_keys == true`).
#[tauri::command]
pub fn record_live_keystroke_event(
    app: AppHandle,
    timestamp_ms: u64,
    key: String,
    modifiers: Vec<String>,
    show_all_keys: Option<bool>,
) -> Result<Option<RecordedKeystrokeEvent>, String> {
    let allow_all = show_all_keys.unwrap_or_else(|| {
        keystroke_live_config_slot()
            .lock()
            .map(|c| c.show_all_keys)
            .unwrap_or(false)
    });
    let Some(ev) = format_recorded_keystroke(
        timestamp_ms,
        &modifiers,
        &key,
        allow_all,
        cfg!(target_os = "macos"),
    ) else {
        return Ok(None);
    };
    if let Ok(mut buf) = keystroke_buffer_slot().lock() {
        if buf.len() >= MAX_RECORDED_KEYSTROKES {
            buf.remove(0);
        }
        buf.push(ev.clone());
    }
    let _ = app.emit_to(windows::WINDOW_RECORDER_BAR, "live-keystroke-event", &ev);
    let _ = app.emit_to("live-assist", "live-keystroke-event", &ev);
    Ok(Some(ev))
}

/// Updates live recording Keystroke HUD configuration (enabled, privacy mode, position, theme)
/// and optionally clears the current session keystroke buffer.
#[tauri::command]
pub fn set_recording_keystroke_hud_config(
    app: AppHandle,
    config: KeystrokeHudConfig,
    clear_buffer: Option<bool>,
) -> Result<KeystrokeHudConfig, String> {
    if clear_buffer.unwrap_or(false) {
        if let Ok(mut buf) = keystroke_buffer_slot().lock() {
            buf.clear();
        }
    }
    if let Ok(mut slot) = keystroke_live_config_slot().lock() {
        *slot = config.clone();
    }
    let _ = app.emit("keystroke-hud-config-updated", &config);
    Ok(config)
}

/// Returns the current live recording Keystroke HUD config and recorded keystroke events.
#[tauri::command]
pub fn get_recording_keystroke_events() -> Result<StudioKeystrokeTrackSidecar, String> {
    let config = keystroke_live_config_slot()
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    let events = keystroke_buffer_slot()
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    Ok(StudioKeystrokeTrackSidecar {
        version: 1,
        video_path: String::new(),
        config,
        events,
    })
}

/// Saves the edited Studio Keystroke HUD track (`<video>.keys.json`) alongside the recording.
#[tauri::command]
pub async fn save_studio_keystroke_track(
    state: State<'_, AppState>,
    video_path: Option<String>,
    config: KeystrokeHudConfig,
    events: Vec<RecordedKeystrokeEvent>,
) -> Result<StudioKeystrokeTrackSidecar, String> {
    let resolved = resolve_studio_target_video_path(&state, video_path.as_deref())?;
    let app_data_dir = state.app_data_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let sidecar_path = keystroke_sidecar_path(Path::new(&resolved));
        let safe_path = crate::state::validate_export_target_path(
            &sidecar_path.to_string_lossy(),
            &["json"],
            &app_data_dir,
        )?;
        let mut sorted = events;
        sorted.sort_by_key(|e| e.timestamp_ms);
        sorted.truncate(MAX_RECORDED_KEYSTROKES);
        let doc = StudioKeystrokeTrackSidecar {
            version: 1,
            video_path: resolved,
            config,
            events: sorted,
        };
        let json = serde_json::to_string_pretty(&doc)
            .map_err(|e| format!("序列化按键轨迹失败: {e}"))?;
        fs::write(&safe_path, json).map_err(|e| format!("写入按键轨迹文件失败: {e}"))?;
        Ok(doc)
    })
    .await
    .map_err(|e| format!("保存按键轨迹线程异常: {e}"))?
}

/// Loads `<video>.keys.json` if present, or falls back to the latest live recording session buffer.
#[tauri::command]
pub async fn load_studio_keystroke_track(
    state: State<'_, AppState>,
    video_path: Option<String>,
) -> Result<StudioKeystrokeTrackSidecar, String> {
    let resolved = resolve_studio_target_video_path(&state, video_path.as_deref()).unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || {
        if !resolved.is_empty() {
            let p = keystroke_sidecar_path(Path::new(&resolved));
            if p.is_file() {
                if let Ok(raw) = fs::read_to_string(&p) {
                    if let Ok(mut parsed) = serde_json::from_str::<StudioKeystrokeTrackSidecar>(&raw)
                    {
                        parsed.video_path = resolved;
                        return Ok(parsed);
                    }
                }
            }
        }
        let config = keystroke_live_config_slot()
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        let events = keystroke_buffer_slot()
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        Ok(StudioKeystrokeTrackSidecar {
            version: 1,
            video_path: resolved,
            config,
            events,
        })
    })
    .await
    .map_err(|e| format!("加载按键轨迹线程异常: {e}"))?
}

// ============================================================================
// Item 7: Frame-Accurate Dual-Stream Camera PiP Video & Dual-Audio Mix Export
// ============================================================================

fn default_one_f32() -> f32 {
    1.0
}

fn default_true() -> bool {
    true
}

fn default_ducking_reduction_db() -> f32 {
    -10.0
}

fn default_ducking_threshold_db() -> f32 {
    -32.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DualStreamAudioMixConfig {
    #[serde(default = "default_one_f32")]
    pub system_audio_gain: f32,
    #[serde(default = "default_one_f32")]
    pub camera_mic_gain: f32,
    pub mute_system_audio: bool,
    pub mute_camera_mic: bool,
    pub voice_ducking_enabled: bool,
    #[serde(default = "default_ducking_reduction_db")]
    pub ducking_reduction_db: f32,
    #[serde(default = "default_ducking_threshold_db")]
    pub ducking_threshold_db: f32,
}

impl Default for DualStreamAudioMixConfig {
    fn default() -> Self {
        Self {
            system_audio_gain: 1.0,
            camera_mic_gain: 1.0,
            mute_system_audio: false,
            mute_camera_mic: false,
            voice_ducking_enabled: false,
            ducking_reduction_db: -10.0,
            ducking_threshold_db: -32.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct DualStreamHiddenRange {
    pub start_ms: u64,
    pub end_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DualStreamPipExportConfig {
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pip_video_path: Option<String>,
    pub corner: String,
    pub shape: String,
    #[serde(default = "default_one_f32")]
    pub scale: f32,
    #[serde(default = "default_true")]
    pub mirrored: bool,
    pub shadow_strength: f32,
    #[serde(default = "default_true")]
    pub speaker_pulse_enabled: bool,
    #[serde(default)]
    pub hidden_segment_ids: Vec<String>,
    #[serde(default)]
    pub hidden_ranges: Vec<DualStreamHiddenRange>,
}

impl Default for DualStreamPipExportConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            pip_video_path: None,
            corner: "bottom_right".to_string(),
            shape: "circle".to_string(),
            scale: 1.0,
            mirrored: true,
            shadow_strength: 0.55,
            speaker_pulse_enabled: true,
            hidden_segment_ids: Vec::new(),
            hidden_ranges: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DualStreamStudioExportRequest {
    pub studio_request: StudioExportRequest,
    #[serde(default)]
    pub pip_config: DualStreamPipExportConfig,
    #[serde(default)]
    pub audio_mix: DualStreamAudioMixConfig,
    #[serde(default)]
    pub keystroke_hud: Option<KeystrokeHudConfig>,
    #[serde(default)]
    pub keystrokes: Vec<RecordedKeystrokeEvent>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct DualStreamStudioExportResult {
    pub output_path: String,
    pub width: u32,
    pub height: u32,
    pub duration_ms: u64,
    pub file_size_bytes: u64,
    pub uploaded_url: String,
    pub pipeline_used: String,
    pub pip_composited: bool,
    pub dual_audio_mixed: bool,
    pub ducking_applied: bool,
    pub keystroke_events_rendered: usize,
}

struct StudioTempGuard(Option<PathBuf>);

impl StudioTempGuard {
    fn new(path: PathBuf) -> Self {
        Self(Some(path))
    }
}

impl Drop for StudioTempGuard {
    fn drop(&mut self) {
        if let Some(p) = self.0.take() {
            let _ = fs::remove_file(p);
        }
    }
}

fn resolve_studio_target_video_path(
    state: &AppState,
    explicit_path: Option<&str>,
) -> Result<String, String> {
    if let Some(p) = explicit_path {
        let trimmed = p.trim();
        if !trimmed.is_empty() && Path::new(trimmed).is_file() {
            return Ok(trimmed.to_string());
        }
    }
    let session = state
        .active_video_export
        .lock()
        .map_err(|_| "active_video_export lock poisoned".to_string())?
        .clone()
        .ok_or_else(|| "当前没有打开的视频导出会话".to_string())?;
    Ok(session.video_path)
}

fn export_studio_media_file_with_policy(
    src_path: &Path,
    type_tag: &str,
    ext: &str,
    settings: &pinshot_core::AppSettings,
    explicit_target: Option<&str>,
    default_dir: &Path,
) -> Result<String, String> {
    if let Some(path_str) = explicit_target {
        let trimmed = path_str.trim();
        if !trimmed.is_empty() {
            let app_data_dir = crate::state::registered_app_data_dir()
                .unwrap_or_else(|| default_dir.to_path_buf());
            let allowed_exts: &[&str] = match ext.to_ascii_lowercase().as_str() {
                "gif" => &["gif"],
                "webm" => &["webm", "mp4"],
                _ => &["mp4", "mov", "mkv", "webm"],
            };
            let safe_target =
                crate::state::validate_export_target_path(trimmed, allowed_exts, &app_data_dir)?;
            fs::copy(src_path, &safe_target).map_err(|e| format!("导出文件失败: {e}"))?;
            return Ok(safe_target.to_string_lossy().into_owned());
        }
    }
    let base = format_export_file_name(&settings.filename_template, type_tag, None, None);
    let file_name = format!("{base}.{ext}");
    let dst = copy_file_to_dir(default_dir, src_path, &file_name)
        .map_err(|e| format!("保存到存储目录失败: {e}"))?;
    Ok(dst.to_string_lossy().into_owned())
}

/// Computes pixel-aligned Camera PiP rectangle `(x, y, width, height)` inside the output canvas.
pub fn compute_dual_stream_pip_rect(
    canvas_w: u32,
    canvas_h: u32,
    corner: &str,
    shape: &str,
    scale: f32,
) -> (i32, i32, u32, u32) {
    let safe_scale = scale.clamp(0.7, 1.6);
    let min_side = canvas_w.min(canvas_h).max(64) as f32;
    let base = (min_side * 0.215 * safe_scale).round().max(48.0);
    let (raw_w, raw_h) = match shape.trim().to_ascii_lowercase().as_str() {
        "superellipse" | "rounded" | "squircle" => ((base * 1.06).round(), (base * 1.06).round()),
        "portrait" | "wide" => ((base * 0.86).round(), (base * 1.12).round()),
        _ => (base, base),
    };
    let w = ((raw_w as u32).clamp(48, canvas_w.saturating_sub(16).max(48))) & !1;
    let h = ((raw_h as u32).clamp(48, canvas_h.saturating_sub(16).max(48))) & !1;
    let margin = ((min_side * 0.032).round() as i32).max(14);
    let c = corner.trim().to_ascii_lowercase();
    let x = if c == "bottom_right" || c == "top_right" {
        (canvas_w as i32 - w as i32 - margin).max(4)
    } else {
        margin
    };
    let y = if c == "top_left" || c == "top_right" {
        margin
    } else {
        (canvas_h as i32 - h as i32 - margin).max(4)
    };
    (x, y, w.max(2), h.max(2))
}

/// Builds an anti-aliased alpha mask (`width * height`) for circular, superellipse/squircle, or portrait PiP shapes.
pub fn build_pip_shape_alpha_mask(width: u32, height: u32, shape: &str) -> Vec<u8> {
    let w = width as usize;
    let h = height as usize;
    let mut mask = vec![0u8; w * h];
    let hw = (w as f32) * 0.5;
    let hh = (h as f32) * 0.5;
    let kind = shape.trim().to_ascii_lowercase();

    match kind.as_str() {
        "superellipse" | "squircle" | "rounded" => {
            // Smooth Lamé superellipse (n = 4 squircle)
            let a = (hw - 1.0).max(1.0);
            let b = (hh - 1.0).max(1.0);
            for y in 0..h {
                let ny = ((y as f32 + 0.5 - hh) / b).abs();
                let ny4 = ny * ny * ny * ny;
                for x in 0..w {
                    let nx = ((x as f32 + 0.5 - hw) / a).abs();
                    let val = (nx * nx * nx * nx + ny4).powf(0.25);
                    let edge_px = (1.0 - val) * a.min(b);
                    let cov = (edge_px + 0.5).clamp(0.0, 1.0);
                    mask[y * w + x] = (cov * 255.0).round() as u8;
                }
            }
        }
        "portrait" | "wide" => {
            let rad = (w.min(h) as f32 * 0.16).clamp(8.0, 48.0);
            let ihx = (hw - rad).max(0.0);
            let ihy = (hh - rad).max(0.0);
            for y in 0..h {
                let dy = (y as f32 + 0.5 - hh).abs() - ihy;
                for x in 0..w {
                    let dx = (x as f32 + 0.5 - hw).abs() - ihx;
                    let sdf =
                        (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt() + dx.max(dy).min(0.0)
                            - rad;
                    let cov = (0.5 - sdf).clamp(0.0, 1.0);
                    mask[y * w + x] = (cov * 255.0).round() as u8;
                }
            }
        }
        _ => {
            // Circular mask
            let r = hw.min(hh) - 0.5;
            for y in 0..h {
                let dy = y as f32 + 0.5 - hh;
                for x in 0..w {
                    let dx = x as f32 + 0.5 - hw;
                    let dist = (dx * dx + dy * dy).sqrt();
                    let cov = (r - dist + 0.5).clamp(0.0, 1.0);
                    mask[y * w + x] = (cov * 255.0).round() as u8;
                }
            }
        }
    }
    mask
}

/// Renders a standalone transparent RGBA PiP stamp (`box_w x box_h`) containing the circular/squircle
/// masked camera frame, soft elevation drop shadow, specular rim, and dynamic speaker-energy pulse ring.
#[allow(clippy::too_many_arguments)]
pub fn render_shaped_pip_stamp_rgba(
    src_frame: &RgbaFrame,
    pip_w: u32,
    pip_h: u32,
    shape: &str,
    mirrored: bool,
    shadow_strength: f32,
    speaker_energy: f32,
) -> Result<(RgbaFrame, u32), String> {
    let pw = pip_w.max(24) as usize;
    let ph = pip_h.max(24) as usize;
    let pad = ((pw.min(ph) as f32 * 0.14).round() as usize).clamp(8, 36);
    let box_w = pw + pad * 2;
    let box_h = ph + pad * 2;
    let mut out = vec![0u8; box_w * box_h * 4];

    let mask = build_pip_shape_alpha_mask(pw as u32, ph as u32, shape);
    let shadow = shadow_strength.clamp(0.0, 1.0);
    let pulse = speaker_energy.clamp(0.0, 1.0);

    // 1. Soft drop shadow + dynamic speaker-energy glowing pulse ring around the PiP silhouette
    let cx = (box_w as f32) * 0.5;
    let cy = (box_h as f32) * 0.5;
    let base_r = (pw.min(ph) as f32) * 0.5;
    let spread = (pad as f32).max(8.0);
    let y_drop = (spread * 0.3).max(3.0);
    let pulse_outer = base_r + 2.5 + pulse * (spread * 0.65);

    for y in 0..box_h {
        let fy = y as f32 + 0.5;
        for x in 0..box_w {
            let fx = x as f32 + 0.5;
            let idx = (y * box_w + x) * 4;

            // Shadow falloff
            if shadow > 0.01 {
                let sdist = ((fx - cx).powi(2) + (fy - (cy + y_drop)).powi(2)).sqrt() - base_r;
                if sdist > -2.0 && sdist < spread {
                    let norm = (1.0 - (sdist.max(0.0) / spread)).powi(2);
                    let sa = (shadow * 0.56 * norm * 255.0).round().clamp(0.0, 220.0) as u8;
                    if sa > 0 {
                        out[idx] = 2;
                        out[idx + 1] = 6;
                        out[idx + 2] = 23;
                        out[idx + 3] = sa;
                    }
                }
            }

            // Speaker-energy pulse ring (bright sky-cyan halo modulated by voice RMS)
            if pulse > 0.06 {
                let d_center = ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt();
                if d_center >= base_r - 1.0 && d_center <= pulse_outer {
                    let t = 1.0 - ((d_center - base_r).max(0.0) / (pulse_outer - base_r).max(1.0));
                    let pa = (t * t * pulse * 210.0).round().clamp(0.0, 235.0) as u8;
                    if pa > out[idx + 3] {
                        out[idx] = 56;
                        out[idx + 1] = 189;
                        out[idx + 2] = 248;
                        out[idx + 3] = pa;
                    }
                }
            }
        }
    }

    // 2. Center-cover bilinear sample source camera pixels inside alpha mask
    let sw = src_frame.width.max(1) as f32;
    let sh = src_frame.height.max(1) as f32;
    let fit = (pw as f32 / sw).max(ph as f32 / sh);
    let crop_w = (pw as f32) / fit;
    let crop_h = (ph as f32) / fit;
    let crop_x0 = (sw - crop_w) * 0.5;
    let crop_y0 = (sh - crop_h) * 0.5;
    let src_w_usize = src_frame.width as usize;
    let src_h_usize = src_frame.height as usize;

    for ly in 0..ph {
        let v = (ly as f32 + 0.5) / (ph as f32);
        let sy = (crop_y0 + v * crop_h).clamp(0.0, sh - 1.0);
        let y0 = (sy.floor() as usize).min(src_h_usize - 1);
        for lx in 0..pw {
            let ma = mask[ly * pw + lx];
            if ma == 0 {
                continue;
            }
            let u_raw = (lx as f32 + 0.5) / (pw as f32);
            let u = if mirrored { 1.0 - u_raw } else { u_raw };
            let sx = (crop_x0 + u * crop_w).clamp(0.0, sw - 1.0);
            let x0 = (sx.floor() as usize).min(src_w_usize - 1);
            let so = (y0 * src_w_usize + x0) * 4;
            let mut r = src_frame.rgba[so];
            let mut g = src_frame.rgba[so + 1];
            let mut b = src_frame.rgba[so + 2];

            // Subtle white specular rim on boundary pixels
            if ma < 235 && ma > 30 {
                r = r.saturating_add(40);
                g = g.saturating_add(40);
                b = b.saturating_add(48);
            }

            let dst_off = ((pad + ly) * box_w + (pad + lx)) * 4;
            if ma == 255 {
                out[dst_off] = r;
                out[dst_off + 1] = g;
                out[dst_off + 2] = b;
                out[dst_off + 3] = 255;
            } else {
                let sa = f32::from(ma) / 255.0;
                let da = f32::from(out[dst_off + 3]) / 255.0;
                let oa = sa + da * (1.0 - sa);
                if oa > 0.001 {
                    out[dst_off] = ((f32::from(r) * sa + f32::from(out[dst_off]) * da * (1.0 - sa))
                        / oa)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                    out[dst_off + 1] = ((f32::from(g) * sa
                        + f32::from(out[dst_off + 1]) * da * (1.0 - sa))
                        / oa)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                    out[dst_off + 2] = ((f32::from(b) * sa
                        + f32::from(out[dst_off + 2]) * da * (1.0 - sa))
                        / oa)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                    out[dst_off + 3] = (oa * 255.0).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    }

    let frame = RgbaFrame::new(box_w as u32, box_h as u32, out).map_err(|e| e.to_string())?;
    Ok((frame, pad as u32))
}

/// Deterministic dual-stream PCM16 audio mixer combining `system_audio` and `camera/mic_audio`
/// with independent gain (`0.0..=2.0`), envelope-following sidechain voice ducking, and soft limiting.
pub fn mix_dual_pcm16_with_ducking(
    sys_pcm: &[i16],
    mic_pcm: &[i16],
    cfg: &DualStreamAudioMixConfig,
    sample_rate_hz: u32,
) -> Vec<i16> {
    let out_len = sys_pcm.len().max(mic_pcm.len());
    if out_len == 0 {
        return Vec::new();
    }
    let sys_gain = if cfg.mute_system_audio {
        0.0
    } else {
        f64::from(cfg.system_audio_gain.clamp(0.0, 2.0))
    };
    let mic_gain = if cfg.mute_camera_mic {
        0.0
    } else {
        f64::from(cfg.camera_mic_gain.clamp(0.0, 2.0))
    };

    let fs = f64::from(sample_rate_hz.max(8_000));
    let attack_coeff = (-1.0 / (0.015 * fs)).exp();
    let release_coeff = (-1.0 / (0.220 * fs)).exp();
    let thresh_lin = 10.0_f64.powf(f64::from(cfg.ducking_threshold_db.clamp(-55.0, -12.0)) / 20.0);
    let duck_floor = 10.0_f64.powf(f64::from(cfg.ducking_reduction_db.clamp(-24.0, -3.0)) / 20.0);

    let mut out = Vec::with_capacity(out_len);
    let mut env = 0.0_f64;
    let mut duck_gain = 1.0_f64;

    for i in 0..out_len {
        let s_raw = sys_pcm.get(i).copied().unwrap_or(0);
        let m_raw = mic_pcm.get(i).copied().unwrap_or(0);
        let s_f = f64::from(s_raw) / 32_768.0;
        let m_f = (f64::from(m_raw) / 32_768.0) * mic_gain;

        let target_duck = if cfg.voice_ducking_enabled && mic_gain > 0.001 {
            let level = m_f.abs();
            if level > env {
                env = attack_coeff * env + (1.0 - attack_coeff) * level;
            } else {
                env = release_coeff * env + (1.0 - release_coeff) * level;
            }
            if env >= thresh_lin {
                duck_floor
            } else {
                1.0
            }
        } else {
            1.0
        };

        let smooth_c = if target_duck < duck_gain {
            attack_coeff
        } else {
            release_coeff
        };
        duck_gain = smooth_c * duck_gain + (1.0 - smooth_c) * target_duck;

        let mut mixed = s_f * sys_gain * duck_gain + m_f;
        if mixed.abs() > 0.92 {
            mixed = mixed.signum() * (0.92 + 0.08 * ((mixed.abs() - 0.92) / 0.08).tanh());
        }
        out.push((mixed.clamp(-1.0, 1.0) * 32_767.0).round() as i16);
    }
    out
}

/// Builds an FFmpeg `filter_complex` string for frame-accurate dual-stream `[0:v][1:v]` PiP
/// compositing (circular/squircle mask + mirror + shadow + timed enable) and optional dual-audio
/// mixing (`[0:a][1:a]`) with sidechain voice ducking.
#[allow(clippy::too_many_arguments)]
pub fn build_ffmpeg_dual_stream_filtergraph(
    canvas_w: u32,
    canvas_h: u32,
    fps: u32,
    pip_cfg: &DualStreamPipExportConfig,
    audio_cfg: &DualStreamAudioMixConfig,
    include_pip_video: bool,
    main_has_audio: bool,
    pip_has_audio: bool,
    hidden_out_ranges_sec: &[(f64, f64)],
) -> (String, String, Option<String>) {
    let mut parts: Vec<String> = Vec::new();
    let video_out_label = if include_pip_video {
        let (px, py, pw, ph) = compute_dual_stream_pip_rect(
            canvas_w,
            canvas_h,
            &pip_cfg.corner,
            &pip_cfg.shape,
            pip_cfg.scale,
        );
        let mirror_filter = if pip_cfg.mirrored { "hflip," } else { "" };
        let alpha_expr = match pip_cfg.shape.trim().to_ascii_lowercase().as_str() {
            "superellipse" | "squircle" | "rounded" => {
                "if(lte(pow(abs((X-W/2)/(W/2)),4)+pow(abs((Y-H/2)/(H/2)),4),1),255,0)"
            }
            "portrait" | "wide" => {
                "if(lte(hypot(max(abs(X-W/2)-(W/2-18),0),max(abs(Y-H/2)-(H/2-18),0)),18),255,0)"
            }
            _ => "if(lte(hypot(X-W/2,Y-H/2),min(W,H)/2-1),255,0)",
        };
        parts.push(format!(
            "[1:v]fps={fps},scale={pw}:{ph}:force_original_aspect_ratio=increase,crop={pw}:{ph},{mirror_filter}format=rgba,geq=r='r(X,Y)':g='g(X,Y)':b='b(X,Y)':a='{alpha_expr}'[pipv]"
        ));

        let enable_clause = if hidden_out_ranges_sec.is_empty() {
            String::new()
        } else {
            let conds: Vec<String> = hidden_out_ranges_sec
                .iter()
                .map(|(s, e)| format!("between(t,{s:.3},{e:.3})"))
                .collect();
            format!(":enable='not({})'", conds.join("+"))
        };
        parts.push(format!(
            "[0:v][pipv]overlay=x={px}:y={py}:shortest=0:eof_action=pass{enable_clause}[vout]"
        ));
        "[vout]".to_string()
    } else {
        "[0:v]".to_string()
    };

    let sys_vol = if audio_cfg.mute_system_audio {
        0.0
    } else {
        audio_cfg.system_audio_gain.clamp(0.0, 2.0)
    };
    let mic_vol = if audio_cfg.mute_camera_mic {
        0.0
    } else {
        audio_cfg.camera_mic_gain.clamp(0.0, 2.0)
    };

    let audio_out_label = if main_has_audio && pip_has_audio && (sys_vol > 0.001 || mic_vol > 0.001)
    {
        if audio_cfg.voice_ducking_enabled && sys_vol > 0.001 && mic_vol > 0.001 {
            let thresh_lin =
                10.0_f64.powf(f64::from(audio_cfg.ducking_threshold_db.clamp(-55.0, -12.0)) / 20.0);
            let ratio = ((audio_cfg.ducking_reduction_db.abs() / 3.0).clamp(2.0, 10.0) * 10.0).round()
                / 10.0;
            parts.push(format!("[0:a]volume={sys_vol:.3}[sys_a]"));
            parts.push(format!("[1:a]volume={mic_vol:.3},asplit=2[mic_sc][mic_mix]"));
            parts.push(format!(
                "[sys_a][mic_sc]sidechaincompress=threshold={thresh_lin:.4}:ratio={ratio:.1}:attack=15:release=220[sys_duck]"
            ));
            parts.push(
                "[sys_duck][mic_mix]amix=inputs=2:duration=first:dropout_transition=2:normalize=0,alimiter=limit=0.95[aout]"
                    .to_string(),
            );
        } else {
            parts.push(format!("[0:a]volume={sys_vol:.3}[sys_a]"));
            parts.push(format!("[1:a]volume={mic_vol:.3}[mic_mix]"));
            parts.push(
                "[sys_a][mic_mix]amix=inputs=2:duration=first:dropout_transition=2:normalize=0,alimiter=limit=0.95[aout]"
                    .to_string(),
            );
        }
        Some("[aout]".to_string())
    } else if main_has_audio && sys_vol > 0.001 {
        parts.push(format!(
            "[0:a]volume={sys_vol:.3},alimiter=limit=0.95[aout]"
        ));
        Some("[aout]".to_string())
    } else if pip_has_audio && mic_vol > 0.001 {
        parts.push(format!(
            "[1:a]volume={mic_vol:.3},alimiter=limit=0.95[aout]"
        ));
        Some("[aout]".to_string())
    } else {
        None
    };

    (parts.join(";"), video_out_label, audio_out_label)
}

#[allow(clippy::too_many_arguments)]
fn run_ffmpeg_dual_stream_composite(
    ffmpeg_bin: &Path,
    base_studio_video: &Path,
    pip_video_opt: Option<&Path>,
    output_path: &Path,
    canvas_w: u32,
    canvas_h: u32,
    fps: u32,
    use_hevc: bool,
    pip_cfg: &DualStreamPipExportConfig,
    audio_cfg: &DualStreamAudioMixConfig,
    main_has_audio: bool,
    pip_has_audio: bool,
    hidden_out_ranges_sec: &[(f64, f64)],
) -> Result<(), String> {
    let include_pip = pip_video_opt.is_some();
    let (filter_complex, v_map, a_map) = build_ffmpeg_dual_stream_filtergraph(
        canvas_w,
        canvas_h,
        fps,
        pip_cfg,
        audio_cfg,
        include_pip,
        main_has_audio,
        pip_has_audio,
        hidden_out_ranges_sec,
    );
    if filter_complex.is_empty() {
        fs::copy(base_studio_video, output_path).map_err(|e| format!("复制合成视频失败: {e}"))?;
        return Ok(());
    }

    let mut cmd = Command::new(ffmpeg_bin);
    cmd.arg("-y")
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-nostdin")
        .arg("-i")
        .arg(base_studio_video);
    if let Some(pip_path) = pip_video_opt {
        cmd.arg("-i").arg(pip_path);
    }
    cmd.arg("-filter_complex").arg(&filter_complex);
    cmd.arg("-map").arg(&v_map);
    if let Some(ref am) = a_map {
        cmd.arg("-map").arg(am);
    } else {
        cmd.arg("-an");
    }
    let vcodec = if use_hevc { "libx265" } else { "libx264" };
    cmd.arg("-c:v")
        .arg(vcodec)
        .arg("-pix_fmt")
        .arg("yuv420p")
        .arg("-r")
        .arg(fps.to_string())
        .arg("-preset")
        .arg("veryfast")
        .arg("-crf")
        .arg("19");
    if a_map.is_some() {
        cmd.arg("-c:a").arg("aac").arg("-b:a").arg("160k");
    }
    cmd.arg("-movflags").arg("+faststart").arg(output_path);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt as _;
        cmd.creation_flags(0x0800_0000);
    }

    let out = cmd
        .output()
        .map_err(|e| format!("启动双流合成引擎失败: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            "双流音视频合成返回非零状态".to_string()
        } else {
            format!("双流音视频合成失败: {stderr}")
        });
    }
    Ok(())
}

/// Studio Post-Production Frame-Accurate Dual-Stream Camera PiP Video & Dual-Audio Mix Export.
///
/// - When a synchronized camera PiP sidecar video exists, composites camera frames at full output FPS
///   (30/60 fps) with circular/squircle rounded alpha mask, drop shadow, and speaker-energy pulse.
/// - Mixes `system_audio` + `camera/mic_audio` with independent gains (`0.0..=2.0`) and optional
///   sidechain voice ducking.
/// - Automatically uses full-FPS dual-stream filtergraph when the media extension binary is installed,
///   and deterministically falls back to the frame-synchronized offline compositor when absent.
#[tauri::command]
pub async fn export_studio_dual_stream_video(
    app: AppHandle,
    state: State<'_, AppState>,
    request: DualStreamStudioExportRequest,
) -> Result<DualStreamStudioExportResult, String> {
    ensure_pro_or_paywall_async(
        &app,
        &state,
        ProFeatureKey::ScreenRecord,
        "演播室双流画中画与双音轨成片导出",
    )
    .await?;
    if request.studio_request.project.video_path.trim().is_empty() {
        return Err("缺少源录屏文件路径，无法导出".to_string());
    }

    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
    let ext = match request.studio_request.format {
        StudioExportFormat::Gif => "gif",
        StudioExportFormat::Mp4H264 | StudioExportFormat::Mp4H265 => "mp4",
    };
    let mime = if ext == "gif" { "image/gif" } else { "video/mp4" };
    let tmp_dir = state.app_data_dir.join("transcode_tmp");
    let _ = fs::create_dir_all(&tmp_dir);

    let app_bg = app.clone();
    let req_bg = request.clone();
    let settings_bg = settings.clone();
    let tmp_dir_bg = tmp_dir.clone();

    let (final_path, probe, pipeline_used, pip_composited, dual_audio_mixed, ducking_applied) =
        tauri::async_runtime::spawn_blocking(move || {
            let st = app_bg.state::<AppState>();
            let mut studio_req = req_bg.studio_request.clone();

            // Inject edited Keystroke HUD config & events into project so compositor bakes pills into frames
            if let Some(ks_cfg) = req_bg.keystroke_hud.clone() {
                studio_req.project.keystroke_hud = ks_cfg;
            }
            if !req_bg.keystrokes.is_empty() {
                studio_req.project.keystrokes = req_bg.keystrokes.clone();
            }

            // Persist latest project sidecar cleanly
            let src_video_path = Path::new(studio_req.project.video_path.trim());
            if src_video_path.is_file() {
                let sidecar_target = studio_project_path(src_video_path);
                if let Ok(safe_sidecar) = crate::state::validate_export_target_path(
                    &sidecar_target.to_string_lossy(),
                    &["json"],
                    &st.app_data_dir,
                ) {
                    if let Ok(json) = serde_json::to_string_pretty(&studio_req.project) {
                        let _ = fs::write(safe_sidecar, json);
                    }
                }
            }

            // Resolve Camera PiP sidecar video path & metadata
            let mut pip_cfg = req_bg.pip_config.clone();
            let resolved_pip_path: Option<PathBuf> = if pip_cfg.enabled {
                pip_cfg
                    .pip_video_path
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(PathBuf::from)
                    .filter(|p| p.is_file())
                    .or_else(|| {
                        let auto = camera_pip_webm_sidecar_path(src_video_path);
                        auto.is_file().then_some(auto)
                    })
            } else {
                None
            };
            if resolved_pip_path.is_some() {
                let meta_p = camera_pip_meta_sidecar_path(src_video_path);
                if meta_p.is_file() {
                    if let Ok(raw) = fs::read_to_string(&meta_p) {
                        if let Ok(meta) = serde_json::from_str::<CameraPipTrackInfo>(&raw) {
                            if pip_cfg.hidden_segment_ids.is_empty() {
                                pip_cfg.hidden_segment_ids = meta.hidden_segment_ids;
                            }
                            if pip_cfg.hidden_ranges.is_empty() {
                                pip_cfg.hidden_ranges = meta
                                    .hidden_ranges
                                    .into_iter()
                                    .map(|r| DualStreamHiddenRange {
                                        start_ms: r.start_ms,
                                        end_ms: r.end_ms,
                                    })
                                    .collect();
                            }
                        }
                    }
                }
            }

            let out_fps = studio_req.fps.clamp(15, 60);
            let layout = compute_studio_canvas_layout(
                studio_req.project.source_width,
                studio_req.project.source_height,
                &studio_req.project.background,
                studio_req.resolution,
            );
            let mapper = TimelineMapper::new(
                &studio_req.project.segments,
                studio_req.project.duration_ms.max(500),
            );

            // Compute hidden output time ranges (in seconds) for PiP overlay enable expressions
            let mut hidden_out_ranges_sec: Vec<(f64, f64)> = Vec::new();
            for seg in &studio_req.project.segments {
                if !seg.deleted && pip_cfg.hidden_segment_ids.contains(&seg.id) {
                    if let (Some((os, _, _)), Some((oe, _, _))) = (
                        mapper.source_to_output(seg.start_ms),
                        mapper.source_to_output(seg.end_ms),
                    ) {
                        if oe > os {
                            hidden_out_ranges_sec.push((os as f64 / 1000.0, oe as f64 / 1000.0));
                        }
                    }
                }
            }
            for hr in &pip_cfg.hidden_ranges {
                if let (Some((os, _, _)), Some((oe, _, _))) = (
                    mapper.source_to_output(hr.start_ms),
                    mapper.source_to_output(hr.end_ms),
                ) {
                    if oe > os {
                        hidden_out_ranges_sec.push((os as f64 / 1000.0, oe as f64 / 1000.0));
                    }
                }
            }

            let audio_cfg = req_bg.audio_mix.clone();
            let ffmpeg_bin_opt = if ext == "mp4" {
                st.media_manager.verified_ffmpeg_binary().or_else(|| {
                    st.media_manager
                        .detect_system_ffmpeg()
                        .into_iter()
                        .next()
                        .map(|c| PathBuf::from(c.path))
                })
            } else {
                None
            };

            let needs_dual_mix = audio_cfg.voice_ducking_enabled
                || (audio_cfg.system_audio_gain - 1.0).abs() > 0.02
                || (audio_cfg.camera_mic_gain - 1.0).abs() > 0.02
                || audio_cfg.mute_system_audio
                || audio_cfg.mute_camera_mic;

            let tmp_final = tmp_dir_bg.join(format!(
                "studio_dual_{}.{ext}",
                uuid::Uuid::new_v4().simple()
            ));
            let _final_guard = StudioTempGuard::new(tmp_final.clone());

            // PATH A: Full-FPS Dual-Stream FFmpeg Filtergraph Pipeline (30/60 FPS synchronized PiP + Dual Audio Mix)
            if let Some(ref ffbin) = ffmpeg_bin_opt {
                if resolved_pip_path.is_some() || needs_dual_mix {
                    let tmp_base = tmp_dir_bg.join(format!(
                        "studio_base_{}.mp4",
                        uuid::Uuid::new_v4().simple()
                    ));
                    let _base_guard = StudioTempGuard::new(tmp_base.clone());

                    let app_emit_a = app_bg.clone();
                    let base_probe = st
                        .media_manager
                        .export_studio_video(&studio_req, &tmp_base, move |mut prog| {
                            prog.percent = (prog.percent * 0.58).clamp(1.0, 58.0);
                            let _ = app_emit_a.emit_to(
                                windows::WINDOW_VIDEO_PREVIEW,
                                "studio-export-progress",
                                &prog,
                            );
                        })
                        .map_err(|e| e.to_string())?;

                    let _ = app_bg.emit_to(
                        windows::WINDOW_VIDEO_PREVIEW,
                        "studio-export-progress",
                        &StudioExportProgress {
                            percent: 64.0,
                            stage: "正在以满帧率合成双流画中画与双音轨混音…".to_string(),
                            current_frame: 0,
                            total_frames: 1,
                        },
                    );

                    let pip_has_audio = resolved_pip_path
                        .as_deref()
                        .and_then(|p| st.media_manager.probe_video(p).ok())
                        .map(|p| p.has_audio)
                        .unwrap_or(false);
                    let use_hevc = studio_req.format == StudioExportFormat::Mp4H265;

                    let dual_res = run_ffmpeg_dual_stream_composite(
                        ffbin,
                        &tmp_base,
                        resolved_pip_path.as_deref(),
                        &tmp_final,
                        layout.canvas_width,
                        layout.canvas_height,
                        out_fps,
                        use_hevc,
                        &pip_cfg,
                        &audio_cfg,
                        base_probe.has_audio,
                        pip_has_audio,
                        &hidden_out_ranges_sec,
                    );

                    let ff_ok = if dual_res.is_ok() {
                        true
                    } else if pip_has_audio {
                        // Retry cleanly without secondary audio stream if sidecar audio codec is unsupported
                        run_ffmpeg_dual_stream_composite(
                            ffbin,
                            &tmp_base,
                            resolved_pip_path.as_deref(),
                            &tmp_final,
                            layout.canvas_width,
                            layout.canvas_height,
                            out_fps,
                            use_hevc,
                            &pip_cfg,
                            &audio_cfg,
                            base_probe.has_audio,
                            false,
                            &hidden_out_ranges_sec,
                        )
                        .is_ok()
                    } else {
                        false
                    };

                    if ff_ok && tmp_final.is_file() {
                        let _ = app_bg.emit_to(
                            windows::WINDOW_VIDEO_PREVIEW,
                            "studio-export-progress",
                            &StudioExportProgress {
                                percent: 96.0,
                                stage: "正在写入最终成片文件…".to_string(),
                                current_frame: 1,
                                total_frames: 1,
                            },
                        );
                        let final_probe = st
                            .media_manager
                            .probe_video(&tmp_final)
                            .unwrap_or(base_probe);
                        let default_dir = st.effective_videos_dir();
                        let saved = export_studio_media_file_with_policy(
                            &tmp_final,
                            "StudioDual",
                            ext,
                            &settings_bg,
                            studio_req.target_path.as_deref(),
                            &default_dir,
                        )?;
                        return Ok::<_, String>((
                            saved,
                            final_probe,
                            "ffmpeg_dual_stream".to_string(),
                            resolved_pip_path.is_some(),
                            pip_has_audio || needs_dual_mix,
                            audio_cfg.voice_ducking_enabled && pip_has_audio,
                        ));
                    }
                }
            }

            // PATH B: Deterministic Offline Frame-Synchronized Compositor Fallback
            let mut pip_composited = false;
            if let Some(ref pip_path) = resolved_pip_path {
                let (px, py, pw, ph) = compute_dual_stream_pip_rect(
                    layout.canvas_width,
                    layout.canvas_height,
                    &pip_cfg.corner,
                    &pip_cfg.shape,
                    pip_cfg.scale,
                );
                let track_env = read_cursor_track_sidecar(src_video_path);
                let active_segs: Vec<&pinshot_core::StudioClipSegment> = studio_req
                    .project
                    .segments
                    .iter()
                    .filter(|s| {
                        !s.deleted
                            && !pip_cfg.hidden_segment_ids.contains(&s.id)
                            && s.end_ms > s.start_ms
                    })
                    .collect();

                let total_span_ms: u64 = active_segs
                    .iter()
                    .map(|s| s.end_ms.saturating_sub(s.start_ms))
                    .sum();
                // Sample synchronized PiP keyframes smoothly (capped at 120 offline stamps to stay fast)
                let step_ms = ((total_span_ms / 120).max(1000 / u64::from(out_fps))).clamp(66, 333);
                let mut stamp_idx = 0usize;
                for seg in active_segs {
                    let mut t = seg.start_ms;
                    while t < seg.end_ms {
                        let next_t = (t + step_ms).min(seg.end_ms);
                        let mid_ms = (t + next_t) / 2;
                        let is_hidden = pip_cfg
                            .hidden_ranges
                            .iter()
                            .any(|r| mid_ms >= r.start_ms && mid_ms <= r.end_ms);
                        if !is_hidden {
                            if let Ok(pip_frame) =
                                st.media_manager
                                    .extract_cover_rgba(pip_path, mid_ms, pw.max(ph).max(160))
                            {
                                let speaker_energy = if pip_cfg.speaker_pulse_enabled {
                                    track_env
                                        .as_ref()
                                        .and_then(|sc| {
                                            let fms = sc.audio_frame_ms.max(10);
                                            let bi = (mid_ms / fms) as usize;
                                            sc.audio_rms_db.get(bi).copied().map(|db| {
                                                ((db + 48.0) / 36.0).clamp(0.0, 1.0)
                                            })
                                        })
                                        .unwrap_or(0.35)
                                } else {
                                    0.0
                                };
                                if let Ok((stamp_rgba, pad)) = render_shaped_pip_stamp_rgba(
                                    &pip_frame,
                                    pw,
                                    ph,
                                    &pip_cfg.shape,
                                    pip_cfg.mirrored,
                                    pip_cfg.shadow_strength,
                                    speaker_energy,
                                ) {
                                    if let Ok(png) = encode_rgba_png_fast(&stamp_rgba) {
                                        studio_req.overlay_stamps.push(StudioOverlayStamp {
                                            id: format!("dual_pip_{stamp_idx}"),
                                            start_ms: t,
                                            end_ms: next_t,
                                            x: px - pad as i32,
                                            y: py - pad as i32,
                                            width: stamp_rgba.width,
                                            height: stamp_rgba.height,
                                            png_base64: BASE64_STANDARD.encode(&png),
                                        });
                                        stamp_idx += 1;
                                        pip_composited = true;
                                    }
                                }
                            }
                        }
                        t = next_t;
                    }
                }
            }

            // Apply effective audio mix parameters onto StudioAudioConfig for offline native export
            if audio_cfg.mute_system_audio && audio_cfg.mute_camera_mic {
                studio_req.project.audio.muted = true;
            } else if needs_dual_mix {
                let eff_sys = if audio_cfg.mute_system_audio {
                    0.0
                } else {
                    audio_cfg.system_audio_gain.clamp(0.0, 2.0)
                };
                let eff_mic = if audio_cfg.mute_camera_mic {
                    0.0
                } else {
                    audio_cfg.camera_mic_gain.clamp(0.0, 2.0)
                };
                studio_req.project.audio.gain =
                    (studio_req.project.audio.gain * eff_sys.max(eff_mic)).clamp(0.0, 2.5);
                if audio_cfg.voice_ducking_enabled {
                    studio_req.project.audio.normalize = true;
                }
            }

            let app_emit_b = app_bg.clone();
            let probe = st
                .media_manager
                .export_studio_video(&studio_req, &tmp_final, move |prog| {
                    let _ = app_emit_b.emit_to(
                        windows::WINDOW_VIDEO_PREVIEW,
                        "studio-export-progress",
                        &prog,
                    );
                })
                .map_err(|e| e.to_string())?;

            let default_dir = if ext == "gif" {
                st.effective_images_dir()
            } else {
                st.effective_videos_dir()
            };
            let saved = export_studio_media_file_with_policy(
                &tmp_final,
                "StudioDual",
                ext,
                &settings_bg,
                studio_req.target_path.as_deref(),
                &default_dir,
            )?;
            Ok::<_, String>((
                saved,
                probe,
                "offline_compositor_sync".to_string(),
                pip_composited,
                needs_dual_mix,
                audio_cfg.voice_ducking_enabled,
            ))
        })
        .await
        .map_err(|e| format!("演播室双流导出线程异常: {e}"))??;

    let mut uploaded_url = String::new();
    if request.studio_request.upload_after {
        uploaded_url = crate::commands::upload::upload_media_file_for_share(
            &app,
            Path::new(&final_path),
            mime,
        )
        .await?;
    }

    let toast_title = if !uploaded_url.is_empty() {
        "演播室双流成片已导出并复制链接"
    } else {
        "演播室双流成片导出成功"
    };
    let toast_sub = if !uploaded_url.is_empty() {
        uploaded_url.as_str()
    } else {
        final_path.as_str()
    };
    windows::show_action_result_toast(&app, &state, toast_title, toast_sub, "success");

    let keystroke_events_rendered = if request
        .keystroke_hud
        .as_ref()
        .map(|c| c.enabled)
        .unwrap_or(request.studio_request.project.keystroke_hud.enabled)
    {
        if !request.keystrokes.is_empty() {
            request.keystrokes.len()
        } else {
            request.studio_request.project.keystrokes.len()
        }
    } else {
        0
    };

    Ok(DualStreamStudioExportResult {
        output_path: final_path,
        width: probe.width,
        height: probe.height,
        duration_ms: probe.duration_ms,
        file_size_bytes: probe.file_size_bytes,
        uploaded_url,
        pipeline_used,
        pip_composited,
        dual_audio_mixed,
        ducking_applied,
        keystroke_events_rendered,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dual_audio_mixer_applies_independent_gains_and_voice_ducking() {
        // 1 second @ 8kHz: constant system audio amplitude 10000, mic speaks during second half (amplitude 18000)
        let sr = 8_000_u32;
        let sys = vec![10_000_i16; sr as usize];
        let mut mic = vec![0_i16; sr as usize];
        for sample in mic.iter_mut().skip((sr / 2) as usize) {
            *sample = 18_000;
        }
        let cfg = DualStreamAudioMixConfig {
            system_audio_gain: 1.0,
            camera_mic_gain: 1.0,
            mute_system_audio: false,
            mute_camera_mic: false,
            voice_ducking_enabled: true,
            ducking_reduction_db: -12.0,
            ducking_threshold_db: -30.0,
        };
        let mixed = mix_dual_pcm16_with_ducking(&sys, &mic, &cfg, sr);
        assert_eq!(mixed.len(), sr as usize);
        // Before mic speaks: system stays near 10000
        assert!(mixed[1000] > 9_000 && mixed[1000] < 11_000);
        // After ducking settles (around sample 6000): system (10000 -> ~2500) + mic (18000) < un-ducked 28000
        assert!(mixed[6000] < 23_500, "expected ducked mix < 23500, got {}", mixed[6000]);
    }

    #[test]
    fn pip_shape_masks_and_ffmpeg_filtergraph_build_valid_expressions() {
        let circle = build_pip_shape_alpha_mask(64, 64, "circle");
        assert_eq!(circle[0], 0); // outer corner transparent
        assert_eq!(circle[32 * 64 + 32], 255); // center opaque

        let squircle = build_pip_shape_alpha_mask(64, 64, "superellipse");
        assert_eq!(squircle[0], 0);
        assert_eq!(squircle[32 * 64 + 32], 255);

        let pip_cfg = DualStreamPipExportConfig {
            enabled: true,
            corner: "bottom_left".to_string(),
            shape: "superellipse".to_string(),
            scale: 1.15,
            mirrored: true,
            ..Default::default()
        };
        let audio_cfg = DualStreamAudioMixConfig {
            system_audio_gain: 0.8,
            camera_mic_gain: 1.35,
            voice_ducking_enabled: true,
            ..Default::default()
        };
        let (fg, v_map, a_map) = build_ffmpeg_dual_stream_filtergraph(
            1920,
            1080,
            60,
            &pip_cfg,
            &audio_cfg,
            true,
            true,
            true,
            &[(2.0, 4.5)],
        );
        assert!(fg.contains("[1:v]fps=60"));
        assert!(fg.contains("sidechaincompress="));
        assert!(fg.contains("between(t,2.000,4.500)"));
        assert_eq!(v_map, "[vout]");
        assert_eq!(a_map.as_deref(), Some("[aout]"));
    }
}
