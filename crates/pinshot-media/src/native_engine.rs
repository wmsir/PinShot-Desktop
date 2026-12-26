#[cfg(target_os = "windows")]
use crate::presets::BgraResizePlan;
#[cfg(any(target_os = "macos", target_os = "windows"))]
use crate::presets::resize_rgba_cow;
use crate::presets::{
    compute_gif_sample_timestamps_ms, compute_gif_segment_timestamps_ms,
    compute_transcode_spec_for_duration, resize_rgba_bilinear, resolve_recording_spec,
};
use pinshot_core::gif_encoder::encode_gif89a;
use pinshot_core::types::{
    AudioInputDeviceInfo, GifRecordingConfig, RecordingConfig, RectArea, VideoTranscodeProfile,
};
#[cfg(any(target_os = "macos", target_os = "windows"))]
use pinshot_core::{
    ClickEvent, CursorSample, RecordingTelemetrySidecar, TELEMETRY_SIDECAR_VERSION,
};
use pinshot_core::{
    RecordingMarker, RecordingTargetKind, StudioExportFormat, StudioExportProgress,
    StudioExportRequest, StudioExportResolution, StudioFrameCompositor, TimelineMapper,
};
#[cfg(any(target_os = "macos", target_os = "windows"))]
use pinshot_platform::is_primary_mouse_button_down;
use pinshot_platform::{
    capture_display, capture_display_region, capture_window_by_id, crop_rgba,
    get_cursor_position_physical, get_window_bounds_by_id, list_displays,
    select_display_for_cursor, RgbaFrame,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum MediaError {
    #[error("media recording error: {0}")]
    Recording(String),
    #[error("media transcode error: {0}")]
    Transcode(String),
    #[error("media probe error: {0}")]
    Probe(String),
    #[error("gif encoding error: {0}")]
    Gif(String),
    #[error("ffmpeg plugin error: {0}")]
    Plugin(String),
}

pub type MediaResult<T> = Result<T, MediaError>;

#[derive(Debug, Clone)]
pub struct VideoProbeInfo {
    pub path: PathBuf,
    pub duration_ms: u64,
    pub width: u32,
    pub height: u32,
    pub file_size_bytes: u64,
    pub has_audio: bool,
}

/// Computes normalized RMS amplitude (`0.0..=1.0`) for 16-bit signed PCM audio samples.
pub fn compute_pcm16_rms_level(samples: &[i16]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let mut sum_sq = 0.0_f64;
    for &sample in samples {
        let normalized = f64::from(sample) / 32_767.0;
        sum_sq += normalized * normalized;
    }
    ((sum_sq / (samples.len() as f64)).sqrt() as f32).clamp(0.0, 1.0)
}

/// Computes normalized RMS amplitude (`0.0..=1.0`) directly from little-endian 16-bit PCM bytes.
pub fn compute_pcm16_bytes_rms_level(pcm_bytes: &[u8]) -> f32 {
    let chunks = pcm_bytes.as_chunks::<2>().0;
    if chunks.is_empty() {
        return 0.0;
    }
    let mut sum_sq = 0.0_f64;
    for pair in chunks {
        let sample = i16::from_le_bytes(*pair);
        let normalized = f64::from(sample) / 32_767.0;
        sum_sq += normalized * normalized;
    }
    ((sum_sq / (chunks.len() as f64)).sqrt() as f32).clamp(0.0, 1.0)
}

/// Enumerates real OS audio input devices (Windows WASAPI / macOS AVFoundation / Linux PulseAudio/PipeWire).
pub fn list_audio_input_devices_native() -> Vec<AudioInputDeviceInfo> {
    #[cfg(target_os = "windows")]
    {
        windows_impl::list_audio_input_devices()
    }
    #[cfg(target_os = "macos")]
    {
        macos_impl::list_audio_input_devices()
    }
    #[cfg(target_os = "linux")]
    {
        linux_impl::list_audio_input_devices()
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        Vec::new()
    }
}

/// Mixes two 16-bit signed little-endian stereo PCM buffers with saturating addition.
pub fn mix_pcm16_stereo_buffers(primary: &[u8], secondary: &[u8]) -> Vec<u8> {
    if primary.is_empty() {
        return secondary.to_vec();
    }
    if secondary.is_empty() {
        return primary.to_vec();
    }
    let primary_samples = primary.as_chunks::<2>().0;
    let secondary_samples = secondary.as_chunks::<2>().0;
    let total_samples = primary_samples.len().max(secondary_samples.len());
    let mut out = Vec::with_capacity(total_samples * 2);
    for idx in 0..total_samples {
        let a = primary_samples
            .get(idx)
            .map(|b| i32::from(i16::from_le_bytes(*b)))
            .unwrap_or(0);
        let b = secondary_samples
            .get(idx)
            .map(|b| i32::from(i16::from_le_bytes(*b)))
            .unwrap_or(0);
        let mixed = (a + b).clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16;
        out.extend_from_slice(&mixed.to_le_bytes());
    }
    out
}

/// Returns the canonical telemetry sidecar JSON path (`<video>.pinshot-rec.json`).
pub fn telemetry_sidecar_path(video_path: &Path) -> PathBuf {
    let mut os = video_path.as_os_str().to_os_string();
    os.push(".pinshot-rec.json");
    PathBuf::from(os)
}

/// Returns the canonical Studio non-destructive project path (`<video>.pinshot-studio.json`).
pub fn studio_project_path(video_path: &Path) -> PathBuf {
    let mut os = video_path.as_os_str().to_os_string();
    os.push(".pinshot-studio.json");
    PathBuf::from(os)
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
struct TelemetryCollector {
    origin_x: i32,
    origin_y: i32,
    origin_w: u32,
    origin_h: u32,
    cursor_samples: Vec<CursorSample>,
    clicks: Vec<ClickEvent>,
    prev_pressed: bool,
    last_click_ms: u64,
    target_window_id: Option<u32>,
    tick_counter: u64,
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
impl TelemetryCollector {
    fn new(origin_rect: (i32, i32, u32, u32), target_window_id: Option<u32>) -> Self {
        Self {
            origin_x: origin_rect.0,
            origin_y: origin_rect.1,
            origin_w: origin_rect.2.max(16),
            origin_h: origin_rect.3.max(16),
            cursor_samples: Vec::with_capacity(2048),
            clicks: Vec::with_capacity(64),
            prev_pressed: false,
            last_click_ms: 0,
            target_window_id,
            tick_counter: 0,
        }
    }

    fn sample(&mut self, t_ms: u64) {
        self.tick_counter = self.tick_counter.saturating_add(1);
        if let Some(win_id) = self.target_window_id {
            if self.tick_counter % 15 == 1 {
                if let Some((wx, wy, ww, wh)) = get_window_bounds_by_id(win_id) {
                    self.origin_x = wx;
                    self.origin_y = wy;
                    self.origin_w = ww.max(16);
                    self.origin_h = wh.max(16);
                }
            }
        }
        let Some((px, py)) = get_cursor_position_physical() else {
            return;
        };
        let raw_nx = (px - self.origin_x) as f32 / (self.origin_w as f32);
        let raw_ny = (py - self.origin_y) as f32 / (self.origin_h as f32);
        let inside = (-0.02..=1.02).contains(&raw_nx) && (-0.02..=1.02).contains(&raw_ny);
        let nx = raw_nx.clamp(0.0, 1.0);
        let ny = raw_ny.clamp(0.0, 1.0);
        let pressed = is_primary_mouse_button_down();

        if self.cursor_samples.len() < 54_000 {
            self.cursor_samples.push(CursorSample {
                t_ms,
                x: nx,
                y: ny,
                pressed: pressed && inside,
            });
        }
        if pressed
            && !self.prev_pressed
            && inside
            && (self.clicks.is_empty() || t_ms.saturating_sub(self.last_click_ms) >= 120)
            && self.clicks.len() < 1024
        {
            self.last_click_ms = t_ms;
            self.clicks.push(ClickEvent {
                t_ms,
                x: nx,
                y: ny,
                button: "left".to_string(),
            });
        }
        self.prev_pressed = pressed;
    }

    fn flush_to_disk(
        self,
        video_path: &Path,
        video_width: u32,
        video_height: u32,
        duration_ms: u64,
        fps: u32,
        markers: &Mutex<Vec<RecordingMarker>>,
    ) {
        let recorded_markers = markers
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        let sidecar = RecordingTelemetrySidecar {
            version: TELEMETRY_SIDECAR_VERSION,
            video_width,
            video_height,
            duration_ms,
            fps,
            cursor_samples: self.cursor_samples,
            clicks: self.clicks,
            markers: recorded_markers,
            keystrokes: Vec::new(),
        };
        if let Ok(json) = serde_json::to_string(&sidecar) {
            let _ = fs::write(telemetry_sidecar_path(video_path), json);
        }
    }
}

pub struct ActiveVideoRecorder {
    stop_flag: Arc<AtomicBool>,
    paused_flag: Arc<AtomicBool>,
    mic_muted: Arc<AtomicBool>,
    recording_active: Arc<AtomicBool>,
    countdown_rem: Arc<AtomicU32>,
    elapsed_ms: Arc<AtomicU64>,
    mic_level_bits: Arc<AtomicU32>,
    system_level_bits: Arc<AtomicU32>,
    markers: Arc<Mutex<Vec<RecordingMarker>>>,
    marker_count: Arc<AtomicUsize>,
    output_path: PathBuf,
    width: u32,
    height: u32,
    handle: Option<JoinHandle<MediaResult<VideoProbeInfo>>>,
}

impl ActiveVideoRecorder {
    pub fn set_paused(&self, paused: bool) {
        self.paused_flag.store(paused, Ordering::SeqCst);
    }

    pub fn is_paused(&self) -> bool {
        self.paused_flag.load(Ordering::SeqCst)
    }

    pub fn is_recording_active(&self) -> bool {
        self.recording_active.load(Ordering::Relaxed)
    }

    pub fn countdown_remaining(&self) -> u32 {
        self.countdown_rem.load(Ordering::Relaxed)
    }

    pub fn set_mic_muted(&self, muted: bool) {
        self.mic_muted.store(muted, Ordering::SeqCst);
        if muted {
            self.mic_level_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);
        }
    }

    pub fn is_mic_muted(&self) -> bool {
        self.mic_muted.load(Ordering::SeqCst)
    }

    /// Returns lock-free `(mic_level, system_level)` each in `0.0..=1.0`.
    pub fn get_audio_levels(&self) -> (f32, f32) {
        let mic = f32::from_bits(self.mic_level_bits.load(Ordering::Relaxed)).clamp(0.0, 1.0);
        let sys = f32::from_bits(self.system_level_bits.load(Ordering::Relaxed)).clamp(0.0, 1.0);
        (mic, sys)
    }

    pub fn elapsed_ms(&self) -> u64 {
        self.elapsed_ms.load(Ordering::Relaxed)
    }

    /// Drops a live timeline chapter/highlight marker at the current recording timestamp.
    pub fn add_marker(&self, label: String) -> RecordingMarker {
        let t_ms = self.elapsed_ms();
        let next_idx = self.marker_count.fetch_add(1, Ordering::SeqCst) + 1;
        let clean = label.trim().to_string();
        let marker = RecordingMarker {
            id: format!("mk_{next_idx}"),
            t_ms,
            label: if clean.is_empty() {
                format!("重点标记 #{next_idx}")
            } else {
                clean
            },
        };
        if let Ok(mut guard) = self.markers.lock() {
            guard.push(marker.clone());
        }
        marker
    }

    pub fn marker_count(&self) -> usize {
        self.marker_count.load(Ordering::Relaxed)
    }

    pub fn output_path(&self) -> &Path {
        &self.output_path
    }

    pub fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub fn stop(mut self) -> MediaResult<VideoProbeInfo> {
        self.stop_flag.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            match handle.join() {
                Ok(res) => res,
                Err(_) => Err(MediaError::Recording(
                    "recording worker thread panicked".to_string(),
                )),
            }
        } else {
            Err(MediaError::Recording(
                "recording thread already finalized".to_string(),
            ))
        }
    }

    pub fn cancel(mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
        let _ = fs::remove_file(&self.output_path);
        let _ = fs::remove_file(telemetry_sidecar_path(&self.output_path));
    }
}

/// Upper bound on raw RGBA frames a region GIF recording keeps in memory before encoding.
/// 20 fps x 60 s at 1280 px wide used to buffer up to ~2.2 GB; once this budget is reached the
/// recording finishes early exactly like hitting the max duration (the encoded GIF would also
/// exceed the 32 MB output cap long before this point).
pub const MAX_GIF_RAW_FRAME_BUFFER_BYTES: usize = 512 * 1024 * 1024;

pub type GifWorkerOutput = (PathBuf, u32, u32, u32);
type GifWorkerHandle = JoinHandle<MediaResult<GifWorkerOutput>>;

pub struct ActiveGifRecorder {
    stop_flag: Arc<AtomicBool>,
    paused_flag: Arc<AtomicBool>,
    finished_flag: Arc<AtomicBool>,
    frame_count: Arc<AtomicU32>,
    elapsed_ms: Arc<AtomicU64>,
    output_path: PathBuf,
    handle: Option<GifWorkerHandle>,
}

impl ActiveGifRecorder {
    pub fn frame_count(&self) -> u32 {
        self.frame_count.load(Ordering::Relaxed)
    }

    pub fn elapsed_ms(&self) -> u64 {
        self.elapsed_ms.load(Ordering::Relaxed)
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused_flag.store(paused, Ordering::SeqCst);
    }

    pub fn is_paused(&self) -> bool {
        self.paused_flag.load(Ordering::SeqCst)
    }

    pub fn is_finished(&self) -> bool {
        self.finished_flag.load(Ordering::SeqCst)
    }

    pub fn output_path(&self) -> &Path {
        &self.output_path
    }

    pub fn stop(mut self) -> MediaResult<GifWorkerOutput> {
        self.paused_flag.store(false, Ordering::SeqCst);
        self.stop_flag.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            match handle.join() {
                Ok(res) => res,
                Err(_) => Err(MediaError::Gif("GIF recorder thread panicked".to_string())),
            }
        } else {
            Err(MediaError::Gif("GIF recorder already stopped".to_string()))
        }
    }

    pub fn cancel(mut self) {
        self.paused_flag.store(false, Ordering::SeqCst);
        self.stop_flag.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
        let _ = fs::remove_file(&self.output_path);
    }
}

/// Normalizes recording `display_id` so `0` maps to `None` (true OS primary monitor selection).
pub fn normalize_recording_display_id(display_id: u32) -> Option<u32> {
    if display_id == 0 {
        None
    } else {
        Some(display_id)
    }
}

/// Resolves source clip duration for MP4 -> GIF sampling without inflating short clips.
pub fn resolve_gif_source_duration_ms(probed_duration_ms: u64, max_seconds: u32) -> u64 {
    if probed_duration_ms > 0 {
        probed_duration_ms
    } else {
        u64::from(max_seconds) * 1000
    }
}

/// Resolves source dimensions for MP4 transcoding without upscaling valid small/portrait clips
/// (only substituting 1280x720 when video metadata probing returned 0).
pub(crate) fn resolve_transcode_source_dims(probed_width: u32, probed_height: u32) -> (u32, u32) {
    let w = if probed_width > 0 { probed_width } else { 1280 };
    let h = if probed_height > 0 { probed_height } else { 720 };
    (w, h)
}

/// Computes the true 1.0x playback FPS for a GIF given captured/sampled `frame_count` over
/// `span_ms`, preventing slow captures or 60-frame-capped long clips from fast-forwarding 2x-4x.
pub fn compute_effective_gif_fps(frame_count: usize, span_ms: u64, requested_fps: u32) -> u32 {
    let max_fps = requested_fps.clamp(1, 30);
    if frame_count <= 1 || span_ms == 0 {
        return max_fps;
    }
    let actual = ((frame_count as f64) * 1000.0 / (span_ms as f64)).round();
    if !actual.is_finite() {
        return max_fps;
    }
    (actual as u32).clamp(1, max_fps)
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn resolve_capture_rect_physical(
    display_opt: Option<u32>,
    is_region: bool,
    region: RectArea,
) -> Option<(i32, i32, u32, u32)> {
    let displays = list_displays().ok()?;
    let disp = display_opt
        .and_then(|id| displays.iter().find(|d| d.display_id == id))
        .or_else(|| {
            let cursor_id = select_display_for_cursor(&displays, get_cursor_position_physical());
            cursor_id.and_then(|id| displays.iter().find(|d| d.display_id == id))
        })
        .or_else(|| displays.iter().find(|d| d.is_default))
        .or_else(|| displays.first())?;
    if disp.width_px < 16 || disp.height_px < 16 {
        return None;
    }
    if is_region && region.width >= 16 && region.height >= 16 {
        let max_x = disp.width_px.saturating_sub(1) as i32;
        let max_y = disp.height_px.saturating_sub(1) as i32;
        let start_x = region.x.clamp(0, max_x) as u32;
        let start_y = region.y.clamp(0, max_y) as u32;
        let max_w = disp.width_px.saturating_sub(start_x);
        let max_h = disp.height_px.saturating_sub(start_y);
        let crop_w = region.width.clamp(1, max_w.max(1));
        let crop_h = region.height.clamp(1, max_h.max(1));
        return Some((
            disp.x.saturating_add(start_x as i32),
            disp.y.saturating_add(start_y as i32),
            crop_w,
            crop_h,
        ));
    }
    Some((disp.x, disp.y, disp.width_px, disp.height_px))
}

/// Resolves recording target display & source dimensions in <0.5ms using OS monitor metadata
/// (zero wasted BitBlt screen grab before recording starts) and locks the concrete `display_id`
/// so moving the cursor across monitors mid-recording never causes live monitor hopping.
fn resolve_recording_source_dimensions(
    display_opt: Option<u32>,
    is_region: bool,
    region: RectArea,
) -> MediaResult<(Option<u32>, u32, u32)> {
    if let Ok(displays) = list_displays() {
        let matched = display_opt
            .and_then(|id| displays.iter().find(|d| d.display_id == id))
            .or_else(|| {
                let cursor_id = select_display_for_cursor(&displays, get_cursor_position_physical());
                cursor_id.and_then(|id| displays.iter().find(|d| d.display_id == id))
            })
            .or_else(|| displays.iter().find(|d| d.is_default))
            .or_else(|| displays.first());

        if let Some(disp) = matched {
            if disp.width_px >= 16 && disp.height_px >= 16 {
                let locked_id = Some(disp.display_id);
                if is_region && region.width >= 16 && region.height >= 16 {
                    let max_x = disp.width_px.saturating_sub(1) as i32;
                    let max_y = disp.height_px.saturating_sub(1) as i32;
                    let start_x = region.x.clamp(0, max_x) as u32;
                    let start_y = region.y.clamp(0, max_y) as u32;
                    let max_w = disp.width_px.saturating_sub(start_x);
                    let max_h = disp.height_px.saturating_sub(start_y);
                    let crop_w = region.width.clamp(1, max_w.max(1));
                    let crop_h = region.height.clamp(1, max_h.max(1));
                    return Ok((locked_id, crop_w, crop_h));
                }
                return Ok((locked_id, disp.width_px, disp.height_px));
            }
        }
    }

    let probe_frame = if is_region && region.width >= 16 && region.height >= 16 {
        capture_display_region(display_opt, region)
            .map_err(|e| MediaError::Recording(e.to_string()))?
    } else {
        capture_display(display_opt)
            .map_err(|e| MediaError::Recording(e.to_string()))?
            .1
    };
    Ok((display_opt, probe_frame.width, probe_frame.height))
}

/// Starts a zero-FFmpeg OS-native hardware MP4 screen recording (fullscreen or cropped region).
/// When `explicit_display_id` is `Some(id)`, that exact monitor ID (including `0`) is locked for
/// the entire session; otherwise `config.display_id` is resolved once at start.
pub fn start_native_video_recording_on_display(
    config: RecordingConfig,
    explicit_display_id: Option<u32>,
    output_path: PathBuf,
) -> MediaResult<ActiveVideoRecorder> {
    if let Some(parent) = output_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| MediaError::Recording(format!("create recording dir failed: {e}")))?;
    }

    let display_opt = explicit_display_id.or_else(|| normalize_recording_display_id(config.display_id));
    let (locked_display, src_w, src_h) = if config.target_kind == RecordingTargetKind::Window {
        let win_id = config.target_window_id.ok_or_else(|| {
            MediaError::Recording("请先选择要录制的应用窗口".to_string())
        })?;
        if let Ok(frame) = capture_window_by_id(win_id) {
            (display_opt, frame.width.max(16), frame.height.max(16))
        } else if let Some((_, _, ww, wh)) = get_window_bounds_by_id(win_id) {
            (display_opt, ww.max(16), wh.max(16))
        } else {
            return Err(MediaError::Recording(
                "目标应用窗口已关闭或无法访问，请重新选择窗口".to_string(),
            ));
        }
    } else {
        resolve_recording_source_dimensions(display_opt, config.is_region, config.region)?
    };

    let spec = resolve_recording_spec(
        src_w,
        src_h,
        config.quality_preset,
        config.codec_preset,
        config.frame_rate,
    );

    let stop_flag = Arc::new(AtomicBool::new(false));
    let paused_flag = Arc::new(AtomicBool::new(false));
    let mic_muted = Arc::new(AtomicBool::new(!config.record_microphone));
    let recording_active = Arc::new(AtomicBool::new(false));
    let countdown_rem = Arc::new(AtomicU32::new(config.countdown_seconds.min(10)));
    let elapsed_ms = Arc::new(AtomicU64::new(0));
    let mic_level_bits = Arc::new(AtomicU32::new(0.0_f32.to_bits()));
    let system_level_bits = Arc::new(AtomicU32::new(0.0_f32.to_bits()));
    let markers = Arc::new(Mutex::new(Vec::<RecordingMarker>::new()));
    let marker_count = Arc::new(AtomicUsize::new(0));

    let stop_c = Arc::clone(&stop_flag);
    let paused_c = Arc::clone(&paused_flag);
    let muted_c = Arc::clone(&mic_muted);
    let active_c = Arc::clone(&recording_active);
    let countdown_c = Arc::clone(&countdown_rem);
    let elapsed_c = Arc::clone(&elapsed_ms);
    let mic_lvl_c = Arc::clone(&mic_level_bits);
    let sys_lvl_c = Arc::clone(&system_level_bits);
    let markers_c = Arc::clone(&markers);
    let out_c = output_path.clone();
    let (init_tx, init_rx) = mpsc::sync_channel::<()>(1);

    let handle = thread::spawn(move || {
        run_native_recording_loop(
            config,
            locked_display,
            spec.width,
            spec.height,
            spec.fps,
            spec.bitrate,
            spec.use_hevc,
            out_c,
            stop_c,
            paused_c,
            muted_c,
            active_c,
            countdown_c,
            elapsed_c,
            mic_lvl_c,
            sys_lvl_c,
            markers_c,
            init_tx,
        )
    });

    if init_rx.recv().is_err() {
        return match handle.join() {
            Ok(Err(err)) => Err(err),
            Ok(Ok(_)) => Err(MediaError::Recording(
                "录屏引擎初始化提前结束".to_string(),
            )),
            Err(_) => Err(MediaError::Recording(
                "录屏初始化线程异常终止".to_string(),
            )),
        };
    }

    Ok(ActiveVideoRecorder {
        stop_flag,
        paused_flag,
        mic_muted,
        recording_active,
        countdown_rem,
        elapsed_ms,
        mic_level_bits,
        system_level_bits,
        markers,
        marker_count,
        output_path,
        width: spec.width,
        height: spec.height,
        handle: Some(handle),
    })
}

/// Starts a zero-FFmpeg OS-native hardware MP4 screen recording (fullscreen or cropped region).
pub fn start_native_video_recording(
    config: RecordingConfig,
    output_path: PathBuf,
) -> MediaResult<ActiveVideoRecorder> {
    start_native_video_recording_on_display(config, None, output_path)
}

/// Starts a 100% cross-platform zero-dependency region GIF89a recorder.
pub fn start_region_gif_recording(
    display_id: Option<u32>,
    region: RectArea,
    config: GifRecordingConfig,
    output_path: PathBuf,
) -> MediaResult<ActiveGifRecorder> {
    if region.width < 16 || region.height < 16 {
        return Err(MediaError::Gif("GIF 录制选区过小（至少 16×16 像素）".to_string()));
    }
    if let Some(parent) = output_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| MediaError::Gif(format!("create gif dir failed: {e}")))?;
    }

    // Lock concrete display once at start so cursor movement never switches monitors mid-GIF.
    let locked_display = display_id.or_else(|| {
        list_displays().ok().and_then(|displays| {
            select_display_for_cursor(&displays, get_cursor_position_physical())
                .or_else(|| displays.iter().find(|d| d.is_default).map(|d| d.display_id))
                .or_else(|| displays.first().map(|d| d.display_id))
        })
    });

    let stop_flag = Arc::new(AtomicBool::new(false));
    let paused_flag = Arc::new(AtomicBool::new(false));
    let finished_flag = Arc::new(AtomicBool::new(false));
    let frame_count = Arc::new(AtomicU32::new(0));
    let elapsed_ms = Arc::new(AtomicU64::new(0));

    let stop_c = Arc::clone(&stop_flag);
    let paused_c = Arc::clone(&paused_flag);
    let finished_c = Arc::clone(&finished_flag);
    let count_c = Arc::clone(&frame_count);
    let elapsed_c = Arc::clone(&elapsed_ms);
    let out_c = output_path.clone();

    let handle = thread::spawn(move || {
        let safe_fps = config.fps.clamp(4, 20);
        let max_secs = config.max_duration_sec.clamp(2, 60);
        let interval = Duration::from_millis((1000 / u64::from(safe_fps)).max(40));
        let max_ms = u64::from(max_secs) * 1000;
        let max_frames = (usize::try_from(safe_fps).unwrap_or(10)
            * usize::try_from(max_secs).unwrap_or(20))
        .clamp(30, 600);
        let max_w = config.max_width_px.clamp(240, 1280);
        let started = Instant::now();
        let mut paused_accum = Duration::ZERO;
        let mut pause_started: Option<Instant> = None;

        let mut frames: Vec<RgbaFrame> = Vec::new();
        let mut buffered_bytes: usize = 0;
        let mut target_w: u32 = 0;
        let mut target_h: u32 = 0;

        #[cfg(target_os = "windows")]
        let mut fast_gif_capturer = resolve_capture_rect_physical(locked_display, true, region)
            .and_then(|(ax, ay, cw, ch)| {
                pinshot_platform::Win32FastScreenCapturer::new(ax, ay, cw, ch, true).ok()
            });

        while !stop_c.load(Ordering::SeqCst) {
            if paused_c.load(Ordering::SeqCst) {
                if pause_started.is_none() {
                    pause_started = Some(Instant::now());
                }
                thread::sleep(Duration::from_millis(40));
                continue;
            }
            if let Some(ps) = pause_started.take() {
                paused_accum = paused_accum.saturating_add(ps.elapsed());
            }

            let tick = Instant::now();
            let now_ms = started.elapsed().saturating_sub(paused_accum).as_millis() as u64;
            elapsed_c.store(now_ms, Ordering::Relaxed);
            if now_ms >= max_ms
                || frames.len() >= max_frames
                || buffered_bytes >= MAX_GIF_RAW_FRAME_BUFFER_BYTES
            {
                break;
            }

            #[cfg(target_os = "windows")]
            let captured_gif = match fast_gif_capturer.as_mut() {
                Some(cap) => cap
                    .capture_rgba()
                    .or_else(|_| capture_display_region(locked_display, region)),
                None => capture_display_region(locked_display, region),
            };
            #[cfg(not(target_os = "windows"))]
            let captured_gif = capture_display_region(locked_display, region);

            if let Ok(raw) = captured_gif {
                if target_w == 0 {
                    if raw.width > max_w {
                        let scale = f64::from(max_w) / f64::from(raw.width);
                        target_w = max_w;
                        target_h = ((f64::from(raw.height) * scale).round() as u32).max(16);
                    } else {
                        target_w = raw.width;
                        target_h = raw.height;
                    }
                }
                let scaled = resize_rgba_bilinear(&raw, target_w, target_h);
                buffered_bytes = buffered_bytes.saturating_add(scaled.rgba.len());
                frames.push(scaled);
                count_c.store(frames.len() as u32, Ordering::Relaxed);
            }

            let spent = tick.elapsed();
            if spent < interval {
                thread::sleep(interval - spent);
            }
        }

        if let Some(ps) = pause_started.take() {
            paused_accum = paused_accum.saturating_add(ps.elapsed());
        }

        if frames.is_empty() {
            finished_c.store(true, Ordering::SeqCst);
            return Err(MediaError::Gif("未能捕获到有效的 GIF 画面帧".to_string()));
        }

        let actual_elapsed_ms = started
            .elapsed()
            .saturating_sub(paused_accum)
            .as_millis()
            .max(1) as u64;
        let effective_fps = compute_effective_gif_fps(frames.len(), actual_elapsed_ms, safe_fps);
        let refs: Vec<&[u8]> = frames.iter().map(|f| f.rgba.as_slice()).collect();
        // Always raise the finished flag, also when encoding or writing fails, so callers that
        // poll `is_finished()` do not wait forever on a recorder that has already given up.
        let written = encode_gif89a(&refs, target_w as u16, target_h as u16, effective_fps)
            .map_err(MediaError::Gif)
            .and_then(|gif_bytes| {
                fs::write(&out_c, &gif_bytes)
                    .map_err(|e| MediaError::Gif(format!("write GIF failed: {e}")))
            });
        finished_c.store(true, Ordering::SeqCst);
        written?;
        Ok((out_c, target_w, target_h, frames.len() as u32))
    });

    Ok(ActiveGifRecorder {
        stop_flag,
        paused_flag,
        finished_flag,
        frame_count,
        elapsed_ms,
        output_path,
        handle: Some(handle),
    })
}

#[allow(clippy::too_many_arguments)]
fn run_native_recording_loop(
    config: RecordingConfig,
    locked_display: Option<u32>,
    out_w: u32,
    out_h: u32,
    fps: u32,
    bitrate: u32,
    use_hevc: bool,
    output_path: PathBuf,
    stop_flag: Arc<AtomicBool>,
    paused_flag: Arc<AtomicBool>,
    mic_muted: Arc<AtomicBool>,
    recording_active: Arc<AtomicBool>,
    countdown_rem: Arc<AtomicU32>,
    elapsed_ms: Arc<AtomicU64>,
    mic_level_bits: Arc<AtomicU32>,
    system_level_bits: Arc<AtomicU32>,
    markers: Arc<Mutex<Vec<RecordingMarker>>>,
    init_tx: mpsc::SyncSender<()>,
) -> MediaResult<VideoProbeInfo> {
    #[cfg(target_os = "macos")]
    {
        macos_impl::record_loop(
            config,
            locked_display,
            out_w,
            out_h,
            fps,
            bitrate,
            use_hevc,
            output_path,
            stop_flag,
            paused_flag,
            mic_muted,
            recording_active,
            countdown_rem,
            elapsed_ms,
            mic_level_bits,
            system_level_bits,
            markers,
            init_tx,
        )
    }
    #[cfg(target_os = "windows")]
    {
        windows_impl::record_loop(
            config,
            locked_display,
            out_w,
            out_h,
            fps,
            bitrate,
            use_hevc,
            output_path,
            stop_flag,
            paused_flag,
            mic_muted,
            recording_active,
            countdown_rem,
            elapsed_ms,
            mic_level_bits,
            system_level_bits,
            markers,
            init_tx,
        )
    }
    #[cfg(target_os = "linux")]
    {
        linux_impl::record_loop(
            config,
            locked_display,
            out_w,
            out_h,
            fps,
            bitrate,
            use_hevc,
            output_path,
            stop_flag,
            paused_flag,
            mic_muted,
            recording_active,
            countdown_rem,
            elapsed_ms,
            mic_level_bits,
            system_level_bits,
            markers,
            init_tx,
        )
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        let _ = (
            config,
            locked_display,
            out_w,
            out_h,
            fps,
            bitrate,
            use_hevc,
            output_path,
            stop_flag,
            paused_flag,
            mic_muted,
            recording_active,
            countdown_rem,
            elapsed_ms,
            mic_level_bits,
            system_level_bits,
            markers,
            init_tx,
        );
        Err(MediaError::Recording(
            "当前系统暂不支持内置硬件录屏，请使用 Windows、macOS 或 Linux 客户端".to_string(),
        ))
    }
}

pub fn probe_video_native(input_path: &Path) -> MediaResult<VideoProbeInfo> {
    let file_size_bytes = fs::metadata(input_path)
        .map(|m| m.len())
        .map_err(|e| MediaError::Probe(format!("stat '{}' failed: {e}", input_path.display())))?;

    #[cfg(target_os = "macos")]
    {
        macos_impl::probe_video(input_path, file_size_bytes)
    }
    #[cfg(target_os = "windows")]
    {
        windows_impl::probe_video(input_path, file_size_bytes)
    }
    #[cfg(target_os = "linux")]
    {
        linux_impl::probe_video(input_path, file_size_bytes)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        Ok(VideoProbeInfo {
            path: input_path.to_path_buf(),
            duration_ms: 0,
            width: 0,
            height: 0,
            file_size_bytes,
            has_audio: false,
        })
    }
}

pub fn transcode_mp4_native(
    input_path: &Path,
    output_path: &Path,
    profile: VideoTranscodeProfile,
) -> MediaResult<VideoProbeInfo> {
    if let Some(parent) = output_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| MediaError::Transcode(format!("mkdir failed: {e}")))?;
    }
    let probe = probe_video_native(input_path)?;
    let (src_w, src_h) = resolve_transcode_source_dims(probe.width, probe.height);
    let spec = compute_transcode_spec_for_duration(src_w, src_h, profile, probe.duration_ms);

    #[cfg(target_os = "macos")]
    {
        macos_impl::transcode_mp4(input_path, output_path, spec.height, spec.use_hevc)?;
        probe_video_native(output_path)
    }
    #[cfg(target_os = "windows")]
    {
        windows_impl::transcode_mp4(
            input_path,
            output_path,
            spec.width,
            spec.height,
            spec.bitrate,
            spec.use_hevc,
        )?;
        probe_video_native(output_path)
    }
    #[cfg(target_os = "linux")]
    {
        linux_impl::transcode_mp4(
            input_path,
            output_path,
            spec.width,
            spec.height,
            spec.bitrate,
            spec.use_hevc,
        )?;
        probe_video_native(output_path)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        let _ = (spec, output_path);
        Err(MediaError::Transcode(
            "当前系统暂不支持本地视频转码".to_string(),
        ))
    }
}

#[cfg(target_os = "linux")]
mod linux_impl {
    use super::{MediaError, MediaResult, VideoProbeInfo};
    use pinshot_core::types::{AudioInputDeviceInfo, RecordingConfig};
    use pinshot_core::{RecordingMarker, RecordingTargetKind};
    use pinshot_platform::{get_window_bounds_by_id, list_displays};
    use std::fs;
    use std::io::Write;
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Stdio};
    use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
    use std::sync::{mpsc, Arc, Mutex};
    use std::thread;
    use std::time::{Duration, Instant};

    fn find_bin(name: &str) -> Option<PathBuf> {
        let path_var = std::env::var_os("PATH")?;
        for dir in std::env::split_paths(&path_var) {
            let p = dir.join(name);
            if p.is_file() {
                return Some(p);
            }
        }
        None
    }

    fn is_wayland_session() -> bool {
        std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
            || std::env::var("XDG_SESSION_TYPE")
                .is_ok_and(|v| v.eq_ignore_ascii_case("wayland"))
    }

    fn ensure_even_dim(v: u32) -> u32 {
        (v & !1).max(2)
    }

    fn query_default_pulse_monitor_source() -> Option<String> {
        let out = Command::new("pactl")
            .args(["get-default-sink"])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let sink = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if sink.is_empty() {
            None
        } else {
            Some(format!("{sink}.monitor"))
        }
    }

    pub fn list_audio_input_devices() -> Vec<AudioInputDeviceInfo> {
        let default_source = Command::new("pactl")
            .args(["get-default-source"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default();

        let Ok(out) = Command::new("pactl")
            .args(["list", "short", "sources"])
            .output()
        else {
            return Vec::new();
        };
        if !out.status.success() {
            return Vec::new();
        }
        let mut devices = Vec::new();
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() < 2 {
                continue;
            }
            let name = cols[1].trim();
            if name.is_empty() || name.ends_with(".monitor") {
                continue;
            }
            devices.push(AudioInputDeviceInfo {
                id: name.to_string(),
                name: name.to_string(),
                is_default: !default_source.is_empty() && name == default_source,
            });
        }
        devices
    }

    fn resolve_capture_rect(
        config: &RecordingConfig,
        locked_display: Option<u32>,
        out_w: u32,
        out_h: u32,
    ) -> (i32, i32, u32, u32) {
        if let Some((wx, wy, ww, wh)) = (config.target_kind == RecordingTargetKind::Window)
            .then_some(config.target_window_id)
            .flatten()
            .and_then(get_window_bounds_by_id)
        {
            return (wx.max(0), wy.max(0), ensure_even_dim(ww), ensure_even_dim(wh));
        }
        if let Ok(displays) = list_displays() {
            let disp = locked_display
                .and_then(|id| displays.iter().find(|d| d.display_id == id))
                .or_else(|| displays.iter().find(|d| d.is_default))
                .or_else(|| displays.first());
            if let Some(d) = disp {
                if config.is_region && config.region.width >= 16 && config.region.height >= 16 {
                    let rx = d.x.saturating_add(config.region.x).max(0);
                    let ry = d.y.saturating_add(config.region.y).max(0);
                    let rw = ensure_even_dim(config.region.width.min(d.width_px));
                    let rh = ensure_even_dim(config.region.height.min(d.height_px));
                    return (rx, ry, rw, rh);
                }
                return (
                    d.x.max(0),
                    d.y.max(0),
                    ensure_even_dim(d.width_px),
                    ensure_even_dim(d.height_px),
                );
            }
        }
        (0, 0, ensure_even_dim(out_w), ensure_even_dim(out_h))
    }

    enum RecorderBackend {
        FfmpegStdin(Child),
        SignalInt(Child),
    }

    impl RecorderBackend {
        fn pid(&self) -> u32 {
            match self {
                Self::FfmpegStdin(c) | Self::SignalInt(c) => c.id(),
            }
        }

        fn try_wait(&mut self) -> std::io::Result<Option<std::process::ExitStatus>> {
            match self {
                Self::FfmpegStdin(c) | Self::SignalInt(c) => c.try_wait(),
            }
        }

        fn stop_gracefully(self, was_paused: bool) {
            let pid = self.pid();
            if was_paused {
                let _ = Command::new("kill")
                    .args(["-CONT", &pid.to_string()])
                    .status();
            }
            let mut child = match self {
                Self::FfmpegStdin(mut c) => {
                    if let Some(mut stdin) = c.stdin.take() {
                        let _ = stdin.write_all(b"q\n");
                        let _ = stdin.flush();
                    }
                    c
                }
                Self::SignalInt(c) => {
                    let _ = Command::new("kill")
                        .args(["-INT", &pid.to_string()])
                        .status();
                    c
                }
            };
            let deadline = Instant::now() + Duration::from_secs(6);
            loop {
                if child.try_wait().ok().flatten().is_some() {
                    break;
                }
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    break;
                }
                thread::sleep(Duration::from_millis(50));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_ffmpeg_recorder(
        ffmpeg: &Path,
        input_kind: &str,
        x: i32,
        y: i32,
        cap_w: u32,
        cap_h: u32,
        out_w: u32,
        out_h: u32,
        fps: u32,
        bitrate: u32,
        use_hevc: bool,
        config: &RecordingConfig,
        output_path: &Path,
    ) -> MediaResult<RecorderBackend> {
        let mut args: Vec<String> = vec![
            "-y".to_string(),
            "-loglevel".to_string(),
            "error".to_string(),
        ];

        if input_kind == "pipewire" {
            args.extend([
                "-f".to_string(),
                "pipewire".to_string(),
                "-framerate".to_string(),
                fps.to_string(),
                "-i".to_string(),
                "default".to_string(),
            ]);
        } else {
            let display_env = std::env::var("DISPLAY").unwrap_or_else(|_| ":0.0".to_string());
            args.extend([
                "-f".to_string(),
                "x11grab".to_string(),
                "-framerate".to_string(),
                fps.to_string(),
                "-video_size".to_string(),
                format!("{cap_w}x{cap_h}"),
                "-i".to_string(),
                format!("{display_env}+{x},{y}"),
            ]);
        }

        let pulse_available = find_bin("pactl").is_some();
        let mut audio_inputs = 0u32;
        if pulse_available && config.record_microphone {
            let mic = config
                .microphone_device_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("default");
            args.extend([
                "-f".to_string(),
                "pulse".to_string(),
                "-i".to_string(),
                mic.to_string(),
            ]);
            audio_inputs += 1;
        }
        if let Some(mon) = (pulse_available && config.record_system_audio)
            .then(query_default_pulse_monitor_source)
            .flatten()
        {
            args.extend(["-f".to_string(), "pulse".to_string(), "-i".to_string(), mon]);
            audio_inputs += 1;
        }

        if audio_inputs == 2 {
            args.extend([
                "-filter_complex".to_string(),
                "[1:a][2:a]amix=inputs=2:duration=longest[aout]".to_string(),
                "-map".to_string(),
                "0:v".to_string(),
                "-map".to_string(),
                "[aout]".to_string(),
            ]);
        }

        let safe_w = ensure_even_dim(out_w);
        let safe_h = ensure_even_dim(out_h);
        args.extend([
            "-vf".to_string(),
            format!("scale={safe_w}:{safe_h}"),
            "-c:v".to_string(),
            if use_hevc { "libx265" } else { "libx264" }.to_string(),
            "-preset".to_string(),
            "veryfast".to_string(),
            "-pix_fmt".to_string(),
            "yuv420p".to_string(),
            "-b:v".to_string(),
            format!("{}", bitrate.max(800_000)),
        ]);

        if audio_inputs > 0 {
            args.extend([
                "-c:a".to_string(),
                "aac".to_string(),
                "-b:a".to_string(),
                "128k".to_string(),
            ]);
        }
        args.extend([
            "-movflags".to_string(),
            "+faststart".to_string(),
            output_path.to_string_lossy().into_owned(),
        ]);

        let child = Command::new(ffmpeg)
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| MediaError::Recording(format!("启动录屏编码进程失败: {e}")))?;
        Ok(RecorderBackend::FfmpegStdin(child))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_loop(
        config: RecordingConfig,
        locked_display: Option<u32>,
        out_w: u32,
        out_h: u32,
        fps: u32,
        bitrate: u32,
        use_hevc: bool,
        output_path: PathBuf,
        stop_flag: Arc<AtomicBool>,
        paused_flag: Arc<AtomicBool>,
        _mic_muted: Arc<AtomicBool>,
        recording_active: Arc<AtomicBool>,
        countdown_rem: Arc<AtomicU32>,
        elapsed_ms: Arc<AtomicU64>,
        _mic_level_bits: Arc<AtomicU32>,
        _system_level_bits: Arc<AtomicU32>,
        _markers: Arc<Mutex<Vec<RecordingMarker>>>,
        init_tx: mpsc::SyncSender<()>,
    ) -> MediaResult<VideoProbeInfo> {
        let (cap_x, cap_y, cap_w, cap_h) =
            resolve_capture_rect(&config, locked_display, out_w, out_h);

        let wayland = is_wayland_session();
        let ffmpeg_bin = find_bin("ffmpeg");
        let wl_screenrec = find_bin("wl-screenrec");
        let wf_recorder = find_bin("wf-recorder");

        if ffmpeg_bin.is_none() && wl_screenrec.is_none() && wf_recorder.is_none() {
            return Err(MediaError::Recording(
                "未检测到 Linux 系统录屏组件，请先安装 ffmpeg（X11/PipeWire）或 wl-screenrec（Wayland）后重试".to_string(),
            ));
        }

        // Countdown before recording begins
        let countdown = config.countdown_seconds.min(10);
        if countdown > 0 {
            for rem in (1..=countdown).rev() {
                countdown_rem.store(rem, Ordering::SeqCst);
                let step_start = Instant::now();
                while step_start.elapsed() < Duration::from_secs(1) {
                    if stop_flag.load(Ordering::SeqCst) {
                        countdown_rem.store(0, Ordering::SeqCst);
                        return Err(MediaError::Recording("录屏在倒计时阶段已取消".to_string()));
                    }
                    thread::sleep(Duration::from_millis(30));
                }
            }
            countdown_rem.store(0, Ordering::SeqCst);
        }

        let mut backend: RecorderBackend = if wayland {
            if let Some(wls) = wl_screenrec {
                let mut cmd = Command::new(wls);
                cmd.args([
                    "-g",
                    &format!("{cap_x},{cap_y} {cap_w}x{cap_h}"),
                    "-f",
                    &output_path.to_string_lossy(),
                ]);
                if config.record_microphone || config.record_system_audio {
                    cmd.arg("--audio");
                }
                let child = cmd
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .map_err(|e| MediaError::Recording(format!("启动 Wayland 录屏组件失败: {e}")))?;
                RecorderBackend::SignalInt(child)
            } else if let Some(ff) = ffmpeg_bin.as_deref() {
                let has_pipewire_input = Command::new(ff)
                    .args(["-hide_banner", "-devices"])
                    .output()
                    .ok()
                    .is_some_and(|o| {
                        String::from_utf8_lossy(&o.stdout)
                            .to_ascii_lowercase()
                            .contains("pipewire")
                    });
                let input_kind = if has_pipewire_input {
                    "pipewire"
                } else {
                    "x11grab"
                };
                spawn_ffmpeg_recorder(
                    ff,
                    input_kind,
                    cap_x,
                    cap_y,
                    cap_w,
                    cap_h,
                    out_w,
                    out_h,
                    fps,
                    bitrate,
                    use_hevc,
                    &config,
                    &output_path,
                )?
            } else if let Some(wfr) = wf_recorder {
                let mut cmd = Command::new(wfr);
                cmd.args([
                    "-g",
                    &format!("{cap_x},{cap_y} {cap_w}x{cap_h}"),
                    "-f",
                    &output_path.to_string_lossy(),
                ]);
                if config.record_microphone || config.record_system_audio {
                    cmd.arg("-a");
                }
                let child = cmd
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .map_err(|e| MediaError::Recording(format!("启动 Wayland 录屏组件失败: {e}")))?;
                RecorderBackend::SignalInt(child)
            } else {
                return Err(MediaError::Recording(
                    "Wayland 会话未检测到 wl-screenrec、wf-recorder 或 ffmpeg".to_string(),
                ));
            }
        } else if let Some(ff) = ffmpeg_bin.as_deref() {
            spawn_ffmpeg_recorder(
                ff,
                "x11grab",
                cap_x,
                cap_y,
                cap_w,
                cap_h,
                out_w,
                out_h,
                fps,
                bitrate,
                use_hevc,
                &config,
                &output_path,
            )?
        } else {
            return Err(MediaError::Recording(
                "X11 录屏需要安装系统 ffmpeg 组件".to_string(),
            ));
        };

        recording_active.store(true, Ordering::SeqCst);
        let _ = init_tx.send(());

        let started = Instant::now();
        let mut paused_accum = Duration::ZERO;
        let mut pause_started: Option<Instant> = None;
        let mut process_paused = false;

        while !stop_flag.load(Ordering::SeqCst) {
            let want_pause = paused_flag.load(Ordering::SeqCst);
            if want_pause && !process_paused {
                let _ = Command::new("kill")
                    .args(["-STOP", &backend.pid().to_string()])
                    .status();
                process_paused = true;
                pause_started = Some(Instant::now());
            } else if !want_pause && process_paused {
                let _ = Command::new("kill")
                    .args(["-CONT", &backend.pid().to_string()])
                    .status();
                process_paused = false;
                if let Some(ps) = pause_started.take() {
                    paused_accum = paused_accum.saturating_add(ps.elapsed());
                }
            }

            if !process_paused {
                let ms = started
                    .elapsed()
                    .saturating_sub(paused_accum)
                    .as_millis() as u64;
                elapsed_ms.store(ms, Ordering::Relaxed);
            }

            if backend.try_wait().ok().flatten().is_some() {
                break;
            }
            thread::sleep(Duration::from_millis(40));
        }

        if let Some(ps) = pause_started.take() {
            paused_accum = paused_accum.saturating_add(ps.elapsed());
        }
        recording_active.store(false, Ordering::SeqCst);
        backend.stop_gracefully(process_paused);

        let final_elapsed = started
            .elapsed()
            .saturating_sub(paused_accum)
            .as_millis() as u64;
        elapsed_ms.store(final_elapsed, Ordering::SeqCst);

        let file_size_bytes = fs::metadata(&output_path)
            .map(|m| m.len())
            .map_err(|e| MediaError::Recording(format!("录屏文件未生成或无法读取: {e}")))?;
        if file_size_bytes == 0 {
            return Err(MediaError::Recording("录屏输出文件为空".to_string()));
        }

        let mut probed = probe_video(&output_path, file_size_bytes)?;
        if probed.duration_ms == 0 {
            probed.duration_ms = final_elapsed;
        }
        if probed.width == 0 {
            probed.width = ensure_even_dim(out_w);
        }
        if probed.height == 0 {
            probed.height = ensure_even_dim(out_h);
        }
        Ok(probed)
    }

    pub fn probe_video(input_path: &Path, file_size_bytes: u64) -> MediaResult<VideoProbeInfo> {
        let mut info = VideoProbeInfo {
            path: input_path.to_path_buf(),
            duration_ms: 0,
            width: 0,
            height: 0,
            file_size_bytes,
            has_audio: false,
        };
        let Some(ffprobe) = find_bin("ffprobe") else {
            return Ok(info);
        };
        let Ok(out) = Command::new(ffprobe)
            .args([
                "-v",
                "quiet",
                "-print_format",
                "json",
                "-show_format",
                "-show_streams",
            ])
            .arg(input_path)
            .output()
        else {
            return Ok(info);
        };
        if !out.status.success() {
            return Ok(info);
        }
        if let Ok(val) = serde_json::from_slice::<serde_json::Value>(&out.stdout) {
            if let Some(sec) = val
                .pointer("/format/duration")
                .and_then(serde_json::Value::as_str)
                .and_then(|s| s.parse::<f64>().ok())
                .filter(|sec| sec.is_finite() && *sec > 0.0)
            {
                info.duration_ms = (sec * 1000.0).round() as u64;
            }
            if let Some(streams) = val.get("streams").and_then(serde_json::Value::as_array) {
                for s in streams {
                    let codec_type = s
                        .get("codec_type")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("");
                    if codec_type == "video" && info.width == 0 {
                        info.width = s
                            .get("width")
                            .and_then(serde_json::Value::as_u64)
                            .unwrap_or(0) as u32;
                        info.height = s
                            .get("height")
                            .and_then(serde_json::Value::as_u64)
                            .unwrap_or(0) as u32;
                    } else if codec_type == "audio" {
                        info.has_audio = true;
                    }
                }
            }
        }
        Ok(info)
    }

    pub fn transcode_mp4(
        input_path: &Path,
        output_path: &Path,
        width: u32,
        height: u32,
        bitrate: u32,
        use_hevc: bool,
    ) -> MediaResult<()> {
        let ffmpeg = find_bin("ffmpeg").ok_or_else(|| {
            MediaError::Transcode("未检测到系统 ffmpeg 组件，无法执行视频转码".to_string())
        })?;
        let safe_w = ensure_even_dim(width);
        let safe_h = ensure_even_dim(height);
        let status = Command::new(ffmpeg)
            .args([
                "-y",
                "-loglevel",
                "error",
                "-i",
                &input_path.to_string_lossy(),
                "-vf",
                &format!("scale={safe_w}:{safe_h}"),
                "-c:v",
                if use_hevc { "libx265" } else { "libx264" },
                "-preset",
                "medium",
                "-pix_fmt",
                "yuv420p",
                "-b:v",
                &format!("{}", bitrate.max(500_000)),
                "-c:a",
                "aac",
                "-b:a",
                "128k",
                "-movflags",
                "+faststart",
            ])
            .arg(output_path)
            .status()
            .map_err(|e| MediaError::Transcode(format!("启动视频转码进程失败: {e}")))?;
        if !status.success() {
            return Err(MediaError::Transcode("视频转码未能正常完成".to_string()));
        }
        Ok(())
    }
}

/// Linearly resamples interleaved stereo PCM16 frames so playback duration scales cleanly by `1 / speed_factor`.
pub fn resample_pcm16_stereo_speed(samples: &[i16], speed_factor: f64) -> Vec<i16> {
    let in_frames = samples.len() / 2;
    if in_frames == 0 {
        return Vec::new();
    }
    let speed = if speed_factor.is_finite() {
        speed_factor.clamp(0.5, 16.0)
    } else {
        1.0
    };
    if (speed - 1.0).abs() < 1e-3 {
        return samples[..in_frames * 2].to_vec();
    }
    let out_frames = ((in_frames as f64) / speed).round().max(1.0) as usize;
    let mut out = Vec::with_capacity(out_frames * 2);
    let last_frame = in_frames.saturating_sub(1);
    for i in 0..out_frames {
        let src_pos = (i as f64) * speed;
        let idx0 = (src_pos.floor() as usize).min(last_frame);
        let idx1 = (idx0 + 1).min(last_frame);
        let frac = (src_pos - (idx0 as f64)).clamp(0.0, 1.0);
        let l0 = f64::from(samples[idx0 * 2]);
        let r0 = f64::from(samples[idx0 * 2 + 1]);
        let l1 = f64::from(samples[idx1 * 2]);
        let r1 = f64::from(samples[idx1 * 2 + 1]);
        let l = (l0 + (l1 - l0) * frac)
            .round()
            .clamp(f64::from(i16::MIN), f64::from(i16::MAX)) as i16;
        let r = (r0 + (r1 - r0) * frac)
            .round()
            .clamp(f64::from(i16::MIN), f64::from(i16::MAX)) as i16;
        out.push(l);
        out.push(r);
    }
    out
}

/// Byte-slice wrapper around `resample_pcm16_stereo_speed` for little-endian 48kHz stereo PCM16 buffers.
pub fn resample_pcm16_stereo_bytes_speed(pcm_bytes: &[u8], speed_factor: f64) -> Vec<u8> {
    let usable = pcm_bytes.len() - (pcm_bytes.len() % 4);
    if usable == 0 {
        return Vec::new();
    }
    let speed = if speed_factor.is_finite() {
        speed_factor.clamp(0.5, 16.0)
    } else {
        1.0
    };
    if (speed - 1.0).abs() < 1e-3 {
        return pcm_bytes[..usable].to_vec();
    }
    let mut samples = Vec::with_capacity(usable / 2);
    let (chunks, _) = pcm_bytes[..usable].as_chunks::<2>();
    for &chunk in chunks {
        samples.push(i16::from_le_bytes(chunk));
    }
    let resampled = resample_pcm16_stereo_speed(&samples, speed);
    let mut out = Vec::with_capacity(resampled.len() * 2);
    for s in resampled {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

/// Zero-FFmpeg OS-native MP4 segment trimming (`[start_sec, end_sec]`) and playback speed scaling
/// (`1.0x`..`8.0x`) using Windows Media Foundation or macOS AVFoundation.
pub fn trim_and_speed_mp4_native(
    input_path: &Path,
    output_path: &Path,
    start_sec: f64,
    end_sec: Option<f64>,
    speed_factor: f64,
) -> MediaResult<PathBuf> {
    if !input_path.is_file() {
        return Err(MediaError::Transcode("源视频文件不存在".to_string()));
    }
    if let Some(parent) = output_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| MediaError::Transcode(format!("mkdir failed: {e}")))?;
    }
    let safe_start = if start_sec.is_finite() && start_sec > 0.0 {
        start_sec
    } else {
        0.0
    };
    let safe_end = end_sec.filter(|&v| v.is_finite() && v > safe_start + 0.05);
    let safe_speed = if speed_factor.is_finite() {
        speed_factor.clamp(0.5, 16.0)
    } else {
        1.0
    };

    #[cfg(target_os = "macos")]
    {
        macos_impl::trim_and_speed_mp4(
            input_path,
            output_path,
            safe_start,
            safe_end.unwrap_or(0.0),
            safe_speed,
        )?;
        Ok(output_path.to_path_buf())
    }
    #[cfg(target_os = "windows")]
    {
        windows_impl::trim_and_speed_mp4(
            input_path,
            output_path,
            safe_start,
            safe_end,
            safe_speed,
        )?;
        Ok(output_path.to_path_buf())
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = (safe_start, safe_end, safe_speed);
        Err(MediaError::Transcode(
            "当前系统请安装可选 FFmpeg 插件进行裁剪与变速导出".to_string(),
        ))
    }
}

/// Zero-FFmpeg Studio Video Export: applies multi-segment cuts & per-segment speeds, background
/// beautification + rounded card + drop shadow + window chrome, smooth click-clustered Auto-Zoom,
/// smooth vector cursor + click ripples, timed annotations/blur, crisp CJK caption/text overlay
/// stamps, and Voice EQ / broadcast audio limiting into native hardware MP4 (H.264/H.265) or GIF.
pub fn export_studio_video_native<F>(
    req: &StudioExportRequest,
    output_path: &Path,
    mut progress_cb: F,
) -> MediaResult<VideoProbeInfo>
where
    F: FnMut(StudioExportProgress),
{
    let input_path = Path::new(req.project.video_path.trim());
    if !input_path.is_file() {
        return Err(MediaError::Transcode("源录制视频文件不存在，无法导出".to_string()));
    }
    if let Some(parent) = output_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| MediaError::Transcode(format!("mkdir failed: {e}")))?;
    }

    let probe = probe_video_native(input_path)?;
    let source_duration_ms = probe
        .duration_ms
        .max(req.project.duration_ms)
        .max(500);
    let mapper = TimelineMapper::new(&req.project.segments, source_duration_ms);
    let total_out_ms = mapper.total_output_ms().max(200);

    if req.format == StudioExportFormat::Gif {
        let mut project = req.project.clone();
        if probe.width >= 16 && probe.height >= 16 {
            project.source_width = probe.width;
            project.source_height = probe.height;
        }
        let compositor = StudioFrameCompositor::new(
            project,
            StudioExportResolution::Hd720p,
            &req.overlay_stamps,
        );
        let gif_fps = req.fps.clamp(6, 20);
        let max_gif_ms = total_out_ms.min(20_000);
        let step_ms = (1000 / u64::from(gif_fps)).max(50);
        let mut out_times: Vec<u64> = Vec::new();
        let mut t = 0u64;
        while t < max_gif_ms && out_times.len() < 160 {
            out_times.push(t);
            t = t.saturating_add(step_ms);
        }
        if out_times.is_empty() {
            out_times.push(0);
        }

        let comp_w = compositor.output_width();
        let comp_h = compositor.output_height();
        let gif_max_w = 960u32;
        let (gif_w, gif_h) = if comp_w > gif_max_w {
            let s = f64::from(gif_max_w) / f64::from(comp_w);
            (gif_max_w, ((f64::from(comp_h) * s).round() as u32).max(16))
        } else {
            (comp_w, comp_h)
        };

        let mut composite_buf = vec![0u8; (comp_w as usize) * (comp_h as usize) * 4];
        let mut rendered_frames: Vec<Vec<u8>> = Vec::with_capacity(out_times.len());
        let total_frames = out_times.len() as u64;

        for (idx, &out_ms) in out_times.iter().enumerate() {
            let src_ms = mapper
                .output_to_source(out_ms)
                .map(|(s, _, _)| s)
                .unwrap_or(0);
            if let Ok(raw) = extract_cover_rgba_native(input_path, src_ms, 0) {
                compositor.composite_frame_rgba(
                    &raw.rgba,
                    raw.width,
                    raw.height,
                    src_ms,
                    &mut composite_buf,
                );
                if gif_w == comp_w && gif_h == comp_h {
                    rendered_frames.push(composite_buf.clone());
                } else if let Ok(cf) = RgbaFrame::new(comp_w, comp_h, composite_buf.clone()) {
                    rendered_frames.push(resize_rgba_bilinear(&cf, gif_w, gif_h).rgba);
                }
            }
            if idx.is_multiple_of(3) || idx + 1 == out_times.len() {
                progress_cb(StudioExportProgress {
                    percent: ((idx + 1) as f32 / (total_frames.max(1) as f32)) * 88.0,
                    stage: "渲染演播室 GIF 帧".to_string(),
                    current_frame: (idx + 1) as u64,
                    total_frames,
                });
            }
        }

        if rendered_frames.is_empty() {
            return Err(MediaError::Gif("未能渲染出有效的 GIF 帧".to_string()));
        }
        progress_cb(StudioExportProgress {
            percent: 92.0,
            stage: "正在封装优化调色板 GIF".to_string(),
            current_frame: total_frames,
            total_frames,
        });
        let eff_fps = compute_effective_gif_fps(rendered_frames.len(), max_gif_ms, gif_fps);
        let refs: Vec<&[u8]> = rendered_frames.iter().map(Vec::as_slice).collect();
        let gif_bytes =
            encode_gif89a(&refs, gif_w as u16, gif_h as u16, eff_fps).map_err(MediaError::Gif)?;
        fs::write(output_path, &gif_bytes)
            .map_err(|e| MediaError::Gif(format!("write studio GIF failed: {e}")))?;
        progress_cb(StudioExportProgress {
            percent: 100.0,
            stage: "导出完成".to_string(),
            current_frame: total_frames,
            total_frames,
        });
        return Ok(VideoProbeInfo {
            path: output_path.to_path_buf(),
            duration_ms: max_gif_ms,
            width: gif_w,
            height: gif_h,
            file_size_bytes: gif_bytes.len() as u64,
            has_audio: false,
        });
    }

    #[cfg(target_os = "windows")]
    {
        windows_impl::export_studio_mp4(
            input_path,
            output_path,
            req,
            &probe,
            &mapper,
            &mut progress_cb,
        )?;
        probe_video_native(output_path)
    }
    #[cfg(target_os = "macos")]
    {
        macos_impl::export_studio_mp4(
            input_path,
            output_path,
            req,
            &probe,
            &mapper,
            &mut progress_cb,
        )?;
        probe_video_native(output_path)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = (progress_cb, total_out_ms);
        Err(MediaError::Transcode(
            "演播室硬件 MP4 导出仅在 Windows 与 macOS 桌面端支持".to_string(),
        ))
    }
}

pub fn extract_cover_rgba_native(
    input_path: &Path,
    timestamp_ms: u64,
    max_width: u32,
) -> MediaResult<RgbaFrame> {
    #[cfg(target_os = "macos")]
    {
        macos_impl::extract_frame_rgba(input_path, timestamp_ms, max_width)
    }
    #[cfg(target_os = "windows")]
    {
        windows_impl::extract_frame_rgba(input_path, timestamp_ms, max_width)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = (input_path, timestamp_ms, max_width);
        Err(MediaError::Probe(
            "Linux 平台请安装可选 FFmpeg 插件提取视频封面帧".to_string(),
        ))
    }
}

/// Converts an MP4 segment into an animated GIF using OS-native frame extraction + `pinshot-core` LZW encoder.
pub fn convert_video_to_gif_native(
    input_path: &Path,
    output_path: &Path,
    max_seconds: u32,
    fps: u32,
    max_width: u32,
) -> MediaResult<(PathBuf, u32, u32, usize)> {
    let probe = probe_video_native(input_path)?;
    let duration_ms = resolve_gif_source_duration_ms(probe.duration_ms, max_seconds);
    let timestamps = compute_gif_sample_timestamps_ms(duration_ms, max_seconds, fps);
    encode_video_timestamps_to_gif(input_path, output_path, &timestamps, fps, max_width)
}

/// Converts a custom `[start_sec, end_sec]` slice of an MP4 into a looping GIF89a without FFmpeg.
pub fn convert_video_segment_to_gif_native(
    input_path: &Path,
    output_path: &Path,
    start_sec: f64,
    end_sec: f64,
    fps: u32,
    max_width: u32,
) -> MediaResult<(PathBuf, u32, u32, usize)> {
    let probe = probe_video_native(input_path)?;
    let fallback_secs = (end_sec - start_sec).ceil().clamp(1.0, 20.0) as u32;
    let duration_ms = resolve_gif_source_duration_ms(probe.duration_ms, fallback_secs);
    let timestamps = compute_gif_segment_timestamps_ms(start_sec, end_sec, duration_ms, fps);
    encode_video_timestamps_to_gif(input_path, output_path, &timestamps, fps, max_width)
}

fn encode_video_timestamps_to_gif(
    input_path: &Path,
    output_path: &Path,
    timestamps: &[u64],
    fps: u32,
    max_width: u32,
) -> MediaResult<(PathBuf, u32, u32, usize)> {
    if timestamps.is_empty() {
        return Err(MediaError::Gif("视频时长为 0，无法转换为 GIF".to_string()));
    }

    #[cfg(target_os = "windows")]
    let raw_frames = windows_impl::extract_frames_rgba_batch(input_path, timestamps, max_width)?;

    #[cfg(not(target_os = "windows"))]
    let raw_frames: Vec<RgbaFrame> = {
        let mut collected = Vec::with_capacity(timestamps.len());
        let mut last_err: Option<MediaError> = None;
        for &ts in timestamps {
            match extract_cover_rgba_native(input_path, ts, max_width) {
                Ok(frame) => collected.push(frame),
                Err(err) => last_err = Some(err),
            }
        }
        if collected.is_empty() {
            if let Some(err) = last_err {
                return Err(MediaError::Gif(format!(
                    "未能从视频中抽取有效画面帧: {err}"
                )));
            }
        }
        collected
    };

    let mut frames: Vec<RgbaFrame> = Vec::with_capacity(raw_frames.len());
    let mut target_w: u32 = 0;
    let mut target_h: u32 = 0;

    for frame in raw_frames {
        if target_w == 0 {
            target_w = frame.width;
            target_h = frame.height;
        }
        let normalized = resize_rgba_bilinear(&frame, target_w, target_h);
        frames.push(normalized);
    }

    if frames.is_empty() {
        return Err(MediaError::Gif("未能从视频中抽取有效画面帧".to_string()));
    }

    let total_span_ms = if timestamps.len() >= 2 {
        let raw_span = timestamps
            .last()
            .copied()
            .unwrap_or(0)
            .saturating_sub(timestamps[0]);
        let step_ms = (raw_span as f64) / ((timestamps.len() - 1) as f64);
        (step_ms * (timestamps.len() as f64)).round() as u64
    } else {
        0
    };
    let effective_fps = compute_effective_gif_fps(frames.len(), total_span_ms, fps.clamp(4, 15));

    let refs: Vec<&[u8]> = frames.iter().map(|f| f.rgba.as_slice()).collect();
    let gif_bytes = encode_gif89a(&refs, target_w as u16, target_h as u16, effective_fps)
        .map_err(MediaError::Gif)?;
    if let Some(parent) = output_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| MediaError::Gif(format!("mkdir gif dir failed: {e}")))?;
    }
    fs::write(output_path, &gif_bytes)
        .map_err(|e| MediaError::Gif(format!("write GIF failed: {e}")))?;

    Ok((output_path.to_path_buf(), target_w, target_h, frames.len()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) enum DecodedPixelKind {
    Rgb32,
    Nv12,
    Yuy2,
    Iyuv,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) struct DecodedVideoFormat {
    pub coded_width: u32,
    pub coded_height: u32,
    pub offset_x: u32,
    pub offset_y: u32,
    pub width: u32,
    pub height: u32,
    pub stride_bytes: usize,
    pub bottom_up: bool,
    pub kind: DecodedPixelKind,
}

/// Parses a 16-byte Win32 `MFVideoArea` blob (`MF_MT_MINIMUM_DISPLAY_APERTURE` /
/// `MF_MT_GEOMETRIC_APERTURE`) into `(offset_x, offset_y, visible_w, visible_h)` clamped
/// strictly inside `(coded_w, coded_h)`.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn parse_mf_video_area_blob(
    blob: &[u8],
    coded_w: u32,
    coded_h: u32,
) -> Option<(u32, u32, u32, u32)> {
    if blob.len() < 16 || coded_w < 2 || coded_h < 2 {
        return None;
    }
    let offset_x = i16::from_le_bytes([blob[2], blob[3]]);
    let offset_y = i16::from_le_bytes([blob[6], blob[7]]);
    let area_cx = i32::from_le_bytes([blob[8], blob[9], blob[10], blob[11]]);
    let area_cy = i32::from_le_bytes([blob[12], blob[13], blob[14], blob[15]]);
    if offset_x < 0 || offset_y < 0 || area_cx < 2 || area_cy < 2 {
        return None;
    }
    let ox = offset_x as u32;
    let oy = offset_y as u32;
    let vw = area_cx as u32;
    let vh = area_cy as u32;
    if ox.saturating_add(vw) > coded_w || oy.saturating_add(vh) > coded_h {
        return None;
    }
    Some((ox, oy, vw, vh))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) enum WasapiSampleEncoding {
    IeeeFloat32,
    PcmInt16,
    PcmInt24,
    PcmInt32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) struct WasapiCaptureFormat {
    pub channels: u16,
    pub sample_rate: u32,
    pub block_align: u16,
    pub encoding: WasapiSampleEncoding,
}

#[inline]
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn read_wasapi_sample_f32(frame: &[u8], ch_idx: usize, encoding: WasapiSampleEncoding) -> f32 {
    match encoding {
        WasapiSampleEncoding::IeeeFloat32 => {
            let off = ch_idx * 4;
            if off + 4 > frame.len() {
                return 0.0;
            }
            let v = f32::from_le_bytes([
                frame[off],
                frame[off + 1],
                frame[off + 2],
                frame[off + 3],
            ]);
            if v.is_finite() {
                v.clamp(-1.0, 1.0)
            } else {
                0.0
            }
        }
        WasapiSampleEncoding::PcmInt16 => {
            let off = ch_idx * 2;
            if off + 2 > frame.len() {
                return 0.0;
            }
            let s = i16::from_le_bytes([frame[off], frame[off + 1]]);
            (f32::from(s) / 32_768.0).clamp(-1.0, 1.0)
        }
        WasapiSampleEncoding::PcmInt24 => {
            let off = ch_idx * 3;
            if off + 3 > frame.len() {
                return 0.0;
            }
            let raw = (i32::from(frame[off]))
                | (i32::from(frame[off + 1]) << 8)
                | (i32::from(frame[off + 2]) << 16);
            let signed = (raw << 8) >> 8;
            ((signed as f32) / 8_388_608.0).clamp(-1.0, 1.0)
        }
        WasapiSampleEncoding::PcmInt32 => {
            let off = ch_idx * 4;
            if off + 4 > frame.len() {
                return 0.0;
            }
            let s = i32::from_le_bytes([
                frame[off],
                frame[off + 1],
                frame[off + 2],
                frame[off + 3],
            ]);
            ((s as f32) / 2_147_483_648.0).clamp(-1.0, 1.0)
        }
    }
}

/// Converts arbitrary WASAPI mix-format PCM / IEEE-float audio (mono, stereo, 5.1/7.1 surround,
/// 44.1kHz / 48kHz / 96kHz) into 48 kHz 16-bit signed little-endian stereo PCM for MF AAC encoding.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn convert_audio_to_pcm16_stereo_48k(raw: &[u8], fmt: WasapiCaptureFormat) -> Vec<u8> {
    let channels = usize::from(fmt.channels);
    let block_align = usize::from(fmt.block_align);
    if raw.is_empty() || channels == 0 || fmt.sample_rate == 0 || block_align == 0 {
        return Vec::new();
    }
    if fmt.encoding == WasapiSampleEncoding::PcmInt16
        && fmt.channels == 2
        && fmt.sample_rate == 48_000
        && fmt.block_align == 4
    {
        let aligned_len = (raw.len() / 4) * 4;
        return raw[..aligned_len].to_vec();
    }

    let in_frames = raw.len() / block_align;
    if in_frames == 0 {
        return Vec::new();
    }

    let mut stereo = Vec::with_capacity(in_frames);
    for frame_idx in 0..in_frames {
        let base = frame_idx * block_align;
        let frame = &raw[base..base + block_align];
        let (l, r) = match channels {
            1 => {
                let c0 = read_wasapi_sample_f32(frame, 0, fmt.encoding);
                (c0, c0)
            }
            2 => (
                read_wasapi_sample_f32(frame, 0, fmt.encoding),
                read_wasapi_sample_f32(frame, 1, fmt.encoding),
            ),
            6.. => {
                let fl = read_wasapi_sample_f32(frame, 0, fmt.encoding);
                let fr = read_wasapi_sample_f32(frame, 1, fmt.encoding);
                let fc = read_wasapi_sample_f32(frame, 2, fmt.encoding);
                let bl = read_wasapi_sample_f32(frame, 4, fmt.encoding);
                let br = read_wasapi_sample_f32(frame, 5, fmt.encoding);
                let mut left = fl + 0.707_106_77 * fc + 0.5 * bl;
                let mut right = fr + 0.707_106_77 * fc + 0.5 * br;
                if channels >= 8 {
                    left += 0.5 * read_wasapi_sample_f32(frame, 6, fmt.encoding);
                    right += 0.5 * read_wasapi_sample_f32(frame, 7, fmt.encoding);
                }
                (left.clamp(-1.0, 1.0), right.clamp(-1.0, 1.0))
            }
            _ => {
                let mut left = read_wasapi_sample_f32(frame, 0, fmt.encoding);
                let mut right = read_wasapi_sample_f32(frame, 1, fmt.encoding);
                for ch in 2..channels {
                    let s = read_wasapi_sample_f32(frame, ch, fmt.encoding) * 0.5;
                    if ch.is_multiple_of(2) {
                        left += s;
                    } else {
                        right += s;
                    }
                }
                (left.clamp(-1.0, 1.0), right.clamp(-1.0, 1.0))
            }
        };
        stereo.push((l, r));
    }

    let push_sample = |out: &mut Vec<u8>, l: f32, r: f32| {
        let li = (l.clamp(-1.0, 1.0) * 32_767.0).round() as i16;
        let ri = (r.clamp(-1.0, 1.0) * 32_767.0).round() as i16;
        out.extend_from_slice(&li.to_le_bytes());
        out.extend_from_slice(&ri.to_le_bytes());
    };

    if fmt.sample_rate == 48_000 {
        let mut out = Vec::with_capacity(stereo.len() * 4);
        for (l, r) in stereo {
            push_sample(&mut out, l, r);
        }
        return out;
    }

    let out_frames = ((in_frames as f64) * 48_000.0 / f64::from(fmt.sample_rate))
        .round()
        .max(1.0) as usize;
    let mut out = Vec::with_capacity(out_frames * 4);
    let ratio = f64::from(fmt.sample_rate) / 48_000.0;
    let last_idx = stereo.len() - 1;
    for i in 0..out_frames {
        let pos = (i as f64) * ratio;
        let idx0 = (pos.floor() as usize).min(last_idx);
        let idx1 = (idx0 + 1).min(last_idx);
        let frac = (pos - idx0 as f64) as f32;
        let (l0, r0) = stereo[idx0];
        let (l1, r1) = stereo[idx1];
        let l = l0 + (l1 - l0) * frac;
        let r = r0 + (r1 - r0) * frac;
        push_sample(&mut out, l, r);
    }
    out
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn compute_default_stride(width: u32, kind: DecodedPixelKind) -> usize {
    let w = width.max(1) as usize;
    match kind {
        DecodedPixelKind::Rgb32 => w.saturating_mul(4),
        DecodedPixelKind::Nv12 | DecodedPixelKind::Iyuv => w,
        DecodedPixelKind::Yuy2 => w.saturating_mul(2),
    }
}

/// Resolves the actual row stride of a contiguous Media Foundation sample buffer.
/// `ConvertToContiguousBuffer()` may either keep `MF_MT_DEFAULT_STRIDE` row padding or compact
/// rows down to tight width-based stride; checking buffer byte length avoids diagonal shear.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn resolve_contiguous_stride(
    cur_len: usize,
    width: u32,
    height: u32,
    reported_stride: usize,
    kind: DecodedPixelKind,
) -> usize {
    let min_stride = compute_default_stride(width, kind);
    let h = height.max(1) as usize;
    let candidate = reported_stride.max(min_stride);
    if candidate == min_stride {
        return min_stride;
    }
    let needed_for_candidate = match kind {
        DecodedPixelKind::Rgb32 | DecodedPixelKind::Yuy2 => candidate.saturating_mul(h),
        DecodedPixelKind::Nv12 => {
            let uv_rows = h.div_ceil(2);
            candidate.saturating_mul(h.saturating_add(uv_rows))
        }
        DecodedPixelKind::Iyuv => {
            let uv_rows = h.div_ceil(2);
            let uv_stride = candidate.div_ceil(2);
            candidate
                .saturating_mul(h)
                .saturating_add(uv_stride.saturating_mul(uv_rows).saturating_mul(2))
        }
    };
    if cur_len >= needed_for_candidate {
        candidate
    } else {
        min_stride
    }
}

#[inline]
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn yuv_bt709_to_rgb(y: u8, u: u8, v: u8) -> (u8, u8, u8) {
    let c = i32::from(y) - 16;
    let d = i32::from(u) - 128;
    let e = i32::from(v) - 128;
    let y_term = 76_309 * c + 32_768;
    let r = ((y_term + 117_489 * e) >> 16).clamp(0, 255) as u8;
    let g = ((y_term - 13_975 * d - 34_925 * e) >> 16).clamp(0, 255) as u8;
    let b = ((y_term + 138_438 * d) >> 16).clamp(0, 255) as u8;
    (r, g, b)
}

/// Converts a Windows MF RGB32/ARGB32 (BGRA) sample buffer into an `RgbaFrame`,
/// supporting arbitrary padded row strides (`>= width * 4`) and bottom-up orientation.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn decode_rgb32_buffer_to_rgba(
    src: &[u8],
    width: u32,
    height: u32,
    stride_bytes: usize,
    bottom_up: bool,
) -> MediaResult<RgbaFrame> {
    if width == 0 || height == 0 {
        return Err(MediaError::Probe("invalid RGB32 video frame dimensions".to_string()));
    }
    let w = width as usize;
    let h = height as usize;
    let row_bytes = w
        .checked_mul(4)
        .ok_or_else(|| MediaError::Probe("RGB32 row byte length overflow".to_string()))?;
    let total_bytes = row_bytes
        .checked_mul(h)
        .ok_or_else(|| MediaError::Probe("RGB32 frame byte length overflow".to_string()))?;
    let stride = resolve_contiguous_stride(
        src.len(),
        width,
        height,
        stride_bytes,
        DecodedPixelKind::Rgb32,
    );
    if src.len() < row_bytes {
        return Err(MediaError::Probe("RGB32 sample buffer shorter than one row".to_string()));
    }

    let mut rgba = vec![0u8; total_bytes];
    for y in 0..h {
        let src_start = y.saturating_mul(stride);
        let Some(src_end) = src_start.checked_add(row_bytes) else {
            break;
        };
        if src_end > src.len() {
            break;
        }
        let dst_y = if bottom_up { h - 1 - y } else { y };
        let src_row = &src[src_start..src_end];
        let dst_row = &mut rgba[dst_y * row_bytes..(dst_y + 1) * row_bytes];
        for (src_px, dst_px) in src_row
            .as_chunks::<4>()
            .0
            .iter()
            .zip(dst_row.as_chunks_mut::<4>().0.iter_mut())
        {
            dst_px[0] = src_px[2];
            dst_px[1] = src_px[1];
            dst_px[2] = src_px[0];
            dst_px[3] = 255;
        }
    }
    RgbaFrame::new(width, height, rgba).map_err(|e| MediaError::Probe(e.to_string()))
}

/// Converts a contiguous NV12 (YUV 4:2:0 semi-planar) buffer into an `RgbaFrame` using BT.709
/// limited-range conversion, honoring coded surface dimensions + display aperture crop cleanly.
#[allow(clippy::too_many_arguments)]
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn decode_nv12_with_aperture(
    src: &[u8],
    coded_width: u32,
    coded_height: u32,
    offset_x: u32,
    offset_y: u32,
    visible_width: u32,
    visible_height: u32,
    stride_bytes: usize,
) -> MediaResult<RgbaFrame> {
    if visible_width == 0 || visible_height == 0 {
        return Err(MediaError::Probe("invalid NV12 video frame dimensions".to_string()));
    }
    let w = visible_width as usize;
    let h = visible_height as usize;
    let ox = offset_x as usize;
    let oy = offset_y as usize;
    let coded_w = coded_width.max(offset_x.saturating_add(visible_width));
    let coded_h = coded_height.max(offset_y.saturating_add(visible_height)) as usize;
    let total_bytes = w
        .checked_mul(h)
        .and_then(|px| px.checked_mul(4))
        .ok_or_else(|| MediaError::Probe("NV12 output byte length overflow".to_string()))?;
    let stride = resolve_contiguous_stride(
        src.len(),
        coded_w,
        visible_height,
        stride_bytes,
        DecodedPixelKind::Nv12,
    );
    let min_rows = oy.saturating_add(h);
    let y_plane_min = stride.saturating_mul(min_rows);
    if src.len() < y_plane_min {
        return Err(MediaError::Probe("NV12 sample buffer smaller than Y plane".to_string()));
    }

    let coded_total = stride.saturating_mul(coded_h.saturating_add(coded_h.div_ceil(2)));
    let aligned_h = min_rows.div_ceil(16).saturating_mul(16);
    let aligned_total = stride.saturating_mul(aligned_h.saturating_add(aligned_h / 2));
    let uv_plane_offset = if coded_h > min_rows && src.len() >= coded_total {
        stride.saturating_mul(coded_h)
    } else if aligned_h > min_rows && src.len() >= aligned_total {
        stride.saturating_mul(aligned_h)
    } else {
        y_plane_min
    };

    let mut rgba = vec![0u8; total_bytes];
    for y in 0..h {
        let src_y = oy + y;
        let y_row_off = src_y.saturating_mul(stride);
        let uv_row_off = uv_plane_offset.saturating_add((src_y / 2).saturating_mul(stride));
        let dst_row_off = y.saturating_mul(w).saturating_mul(4);
        for x in 0..w {
            let src_x = ox + x;
            let y_val = src.get(y_row_off + src_x).copied().unwrap_or(16);
            let uv_idx = uv_row_off + (src_x & !1);
            let u_val = src.get(uv_idx).copied().unwrap_or(128);
            let v_val = src.get(uv_idx + 1).copied().unwrap_or(128);
            let (r, g, b) = yuv_bt709_to_rgb(y_val, u_val, v_val);
            let dst = dst_row_off + x * 4;
            rgba[dst] = r;
            rgba[dst + 1] = g;
            rgba[dst + 2] = b;
            rgba[dst + 3] = 255;
        }
    }
    RgbaFrame::new(visible_width, visible_height, rgba).map_err(|e| MediaError::Probe(e.to_string()))
}

/// Converts a contiguous NV12 (YUV 4:2:0 semi-planar: Y plane + interleaved UV plane) buffer into
/// an `RgbaFrame` using BT.709 limited-range conversion. Handles both padded/compacted strides
/// and 16-row hardware macroblock surface alignment (e.g., 1080p stored in 1088-row surfaces).
#[cfg(test)]
pub(crate) fn decode_nv12_buffer_to_rgba(
    src: &[u8],
    width: u32,
    height: u32,
    stride_bytes: usize,
) -> MediaResult<RgbaFrame> {
    decode_nv12_with_aperture(src, width, height, 0, 0, width, height, stride_bytes)
}

/// Converts a packed YUY2 (YUV 4:2:2: `Y0 U Y1 V`) buffer into an `RgbaFrame` using BT.709 conversion.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn decode_yuy2_buffer_to_rgba(
    src: &[u8],
    width: u32,
    height: u32,
    stride_bytes: usize,
) -> MediaResult<RgbaFrame> {
    if width == 0 || height == 0 {
        return Err(MediaError::Probe("invalid YUY2 video frame dimensions".to_string()));
    }
    let w = width as usize;
    let h = height as usize;
    let total_bytes = w
        .checked_mul(h)
        .and_then(|px| px.checked_mul(4))
        .ok_or_else(|| MediaError::Probe("YUY2 output byte length overflow".to_string()))?;
    let stride = resolve_contiguous_stride(
        src.len(),
        width,
        height,
        stride_bytes,
        DecodedPixelKind::Yuy2,
    );
    let min_row = w.saturating_mul(2);
    if src.len() < min_row {
        return Err(MediaError::Probe("YUY2 sample buffer shorter than one row".to_string()));
    }

    let mut rgba = vec![0u8; total_bytes];
    for y in 0..h {
        let src_row_off = y.saturating_mul(stride);
        if src_row_off >= src.len() {
            break;
        }
        let dst_row_off = y.saturating_mul(w).saturating_mul(4);
        for x in (0..w).step_by(2) {
            let pair_off = src_row_off + x * 2;
            let y0 = src.get(pair_off).copied().unwrap_or(16);
            let u = src.get(pair_off + 1).copied().unwrap_or(128);
            let y1 = src.get(pair_off + 2).copied().unwrap_or(y0);
            let v = src.get(pair_off + 3).copied().unwrap_or(128);

            let (r0, g0, b0) = yuv_bt709_to_rgb(y0, u, v);
            let dst0 = dst_row_off + x * 4;
            rgba[dst0] = r0;
            rgba[dst0 + 1] = g0;
            rgba[dst0 + 2] = b0;
            rgba[dst0 + 3] = 255;

            if x + 1 < w {
                let (r1, g1, b1) = yuv_bt709_to_rgb(y1, u, v);
                let dst1 = dst0 + 4;
                rgba[dst1] = r1;
                rgba[dst1 + 1] = g1;
                rgba[dst1 + 2] = b1;
                rgba[dst1 + 3] = 255;
            }
        }
    }
    RgbaFrame::new(width, height, rgba).map_err(|e| MediaError::Probe(e.to_string()))
}

/// Converts a planar IYUV / I420 buffer into an `RgbaFrame`, honoring coded surface dimensions
/// and display aperture cropping.
#[allow(clippy::too_many_arguments)]
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn decode_iyuv_with_aperture(
    src: &[u8],
    coded_width: u32,
    coded_height: u32,
    offset_x: u32,
    offset_y: u32,
    visible_width: u32,
    visible_height: u32,
    stride_bytes: usize,
) -> MediaResult<RgbaFrame> {
    if visible_width == 0 || visible_height == 0 {
        return Err(MediaError::Probe("invalid IYUV video frame dimensions".to_string()));
    }
    let w = visible_width as usize;
    let h = visible_height as usize;
    let ox = offset_x as usize;
    let oy = offset_y as usize;
    let coded_w = coded_width.max(offset_x.saturating_add(visible_width));
    let coded_h = coded_height.max(offset_y.saturating_add(visible_height)) as usize;
    let total_bytes = w
        .checked_mul(h)
        .and_then(|px| px.checked_mul(4))
        .ok_or_else(|| MediaError::Probe("IYUV output byte length overflow".to_string()))?;
    let stride = resolve_contiguous_stride(
        src.len(),
        coded_w,
        visible_height,
        stride_bytes,
        DecodedPixelKind::Iyuv,
    );
    let uv_stride = stride.div_ceil(2);
    let min_rows = oy.saturating_add(h);
    let y_plane_min = stride.saturating_mul(min_rows);
    if src.len() < y_plane_min {
        return Err(MediaError::Probe("IYUV sample buffer smaller than Y plane".to_string()));
    }

    let coded_uv_h = coded_h.div_ceil(2);
    let coded_total = stride
        .saturating_mul(coded_h)
        .saturating_add(uv_stride.saturating_mul(coded_uv_h).saturating_mul(2));
    let aligned_h = min_rows.div_ceil(16).saturating_mul(16);
    let aligned_uv_h = aligned_h / 2;
    let aligned_total = stride
        .saturating_mul(aligned_h)
        .saturating_add(uv_stride.saturating_mul(aligned_uv_h).saturating_mul(2));
    let (u_plane_offset, uv_plane_len) = if coded_h > min_rows && src.len() >= coded_total {
        (
            stride.saturating_mul(coded_h),
            uv_stride.saturating_mul(coded_uv_h),
        )
    } else if aligned_h > min_rows && src.len() >= aligned_total {
        (
            stride.saturating_mul(aligned_h),
            uv_stride.saturating_mul(aligned_uv_h),
        )
    } else {
        (y_plane_min, uv_stride.saturating_mul(min_rows.div_ceil(2)))
    };
    let v_plane_offset = u_plane_offset.saturating_add(uv_plane_len);

    let mut rgba = vec![0u8; total_bytes];
    for y in 0..h {
        let src_y = oy + y;
        let y_row_off = src_y.saturating_mul(stride);
        let uv_row = src_y / 2;
        let u_row_off = u_plane_offset.saturating_add(uv_row.saturating_mul(uv_stride));
        let v_row_off = v_plane_offset.saturating_add(uv_row.saturating_mul(uv_stride));
        let dst_row_off = y.saturating_mul(w).saturating_mul(4);
        for x in 0..w {
            let src_x = ox + x;
            let y_val = src.get(y_row_off + src_x).copied().unwrap_or(16);
            let uv_col = src_x / 2;
            let u_val = src.get(u_row_off + uv_col).copied().unwrap_or(128);
            let v_val = src.get(v_row_off + uv_col).copied().unwrap_or(128);
            let (r, g, b) = yuv_bt709_to_rgb(y_val, u_val, v_val);
            let dst = dst_row_off + x * 4;
            rgba[dst] = r;
            rgba[dst + 1] = g;
            rgba[dst + 2] = b;
            rgba[dst + 3] = 255;
        }
    }
    RgbaFrame::new(visible_width, visible_height, rgba).map_err(|e| MediaError::Probe(e.to_string()))
}

/// Converts a planar IYUV / I420 (YUV 4:2:0: Y plane + U plane + V plane) buffer into an `RgbaFrame`.
#[cfg(test)]
pub(crate) fn decode_iyuv_buffer_to_rgba(
    src: &[u8],
    width: u32,
    height: u32,
    stride_bytes: usize,
) -> MediaResult<RgbaFrame> {
    decode_iyuv_with_aperture(src, width, height, 0, 0, width, height, stride_bytes)
}

/// Decodes a Media Foundation sample buffer according to `DecodedVideoFormat`, applying display
/// aperture cropping when `MF_MT_MINIMUM_DISPLAY_APERTURE` is smaller than `MF_MT_FRAME_SIZE`.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn decode_video_buffer_to_rgba(
    src: &[u8],
    fmt: DecodedVideoFormat,
) -> MediaResult<RgbaFrame> {
    let needs_crop = fmt.offset_x > 0
        || fmt.offset_y > 0
        || fmt.coded_width > fmt.width
        || fmt.coded_height > fmt.height;
    match fmt.kind {
        DecodedPixelKind::Nv12 => decode_nv12_with_aperture(
            src,
            fmt.coded_width,
            fmt.coded_height,
            fmt.offset_x,
            fmt.offset_y,
            fmt.width,
            fmt.height,
            fmt.stride_bytes,
        ),
        DecodedPixelKind::Iyuv => decode_iyuv_with_aperture(
            src,
            fmt.coded_width,
            fmt.coded_height,
            fmt.offset_x,
            fmt.offset_y,
            fmt.width,
            fmt.height,
            fmt.stride_bytes,
        ),
        DecodedPixelKind::Rgb32 => {
            if needs_crop {
                let coded_min = compute_default_stride(fmt.coded_width, DecodedPixelKind::Rgb32)
                    .saturating_mul(fmt.coded_height as usize);
                if src.len() >= coded_min {
                    let full = decode_rgb32_buffer_to_rgba(
                        src,
                        fmt.coded_width,
                        fmt.coded_height,
                        fmt.stride_bytes,
                        fmt.bottom_up,
                    )?;
                    return crop_rgba(
                        &full,
                        RectArea {
                            x: fmt.offset_x as i32,
                            y: fmt.offset_y as i32,
                            width: fmt.width,
                            height: fmt.height,
                        },
                    )
                    .map_err(|e| MediaError::Probe(e.to_string()));
                }
            }
            decode_rgb32_buffer_to_rgba(src, fmt.width, fmt.height, fmt.stride_bytes, fmt.bottom_up)
        }
        DecodedPixelKind::Yuy2 => {
            if needs_crop {
                let coded_min = compute_default_stride(fmt.coded_width, DecodedPixelKind::Yuy2)
                    .saturating_mul(fmt.coded_height as usize);
                if src.len() >= coded_min {
                    let full = decode_yuy2_buffer_to_rgba(
                        src,
                        fmt.coded_width,
                        fmt.coded_height,
                        fmt.stride_bytes,
                    )?;
                    return crop_rgba(
                        &full,
                        RectArea {
                            x: fmt.offset_x as i32,
                            y: fmt.offset_y as i32,
                            width: fmt.width,
                            height: fmt.height,
                        },
                    )
                    .map_err(|e| MediaError::Probe(e.to_string()));
                }
            }
            decode_yuy2_buffer_to_rgba(src, fmt.width, fmt.height, fmt.stride_bytes)
        }
    }
}

#[cfg(target_os = "macos")]
mod macos_impl {
    use super::*;
    use std::ffi::{c_char, c_int, c_void, CStr, CString};

    extern "C" {
        fn pinshot_macos_list_audio_inputs_json() -> *mut c_char;
        fn pinshot_macos_free_cstr(ptr: *mut c_char);
        fn pinshot_macos_recorder_create(
            output_path: *const c_char,
            width: u32,
            height: u32,
            fps: u32,
            bitrate: u32,
            use_hevc: bool,
            record_microphone: bool,
            microphone_device_id: *const c_char,
            out_has_audio: *mut bool,
            err_buf: *mut c_char,
            err_len: usize,
        ) -> *mut c_void;
        fn pinshot_macos_recorder_set_paused(handle: *mut c_void, paused: bool);
        fn pinshot_macos_recorder_get_mic_level(handle: *mut c_void) -> f32;
        fn pinshot_macos_recorder_append_rgba(
            handle: *mut c_void,
            rgba_bytes: *const u8,
            width: u32,
            height: u32,
            pts_ms: i64,
            err_buf: *mut c_char,
            err_len: usize,
        ) -> c_int;
        fn pinshot_macos_recorder_finish(
            handle: *mut c_void,
            out_has_audio: *mut bool,
            err_buf: *mut c_char,
            err_len: usize,
        ) -> c_int;
        fn pinshot_macos_recorder_cancel(handle: *mut c_void);
        fn pinshot_macos_probe_video(
            input_path: *const c_char,
            out_duration_ms: *mut u64,
            out_width: *mut u32,
            out_height: *mut u32,
            out_has_audio: *mut bool,
        ) -> c_int;
        fn pinshot_macos_transcode_mp4(
            input_path: *const c_char,
            output_path: *const c_char,
            target_height: u32,
            use_hevc: bool,
            err_buf: *mut c_char,
            err_len: usize,
        ) -> c_int;
        fn pinshot_macos_trim_speed_mp4(
            input_path: *const c_char,
            output_path: *const c_char,
            start_sec: f64,
            end_sec: f64,
            speed_factor: f64,
            err_buf: *mut c_char,
            err_len: usize,
        ) -> c_int;
        fn pinshot_macos_extract_frame_rgba(
            input_path: *const c_char,
            timestamp_ms: u64,
            max_width: u32,
            out_width: *mut u32,
            out_height: *mut u32,
            out_len: *mut usize,
            err_buf: *mut c_char,
            err_len: usize,
        ) -> *mut u8;
        fn pinshot_macos_free_bytes(ptr: *mut u8);
        fn pinshot_macos_mux_studio_audio(
            video_only_path: *const c_char,
            audio_source_path: *const c_char,
            output_path: *const c_char,
            seg_start_ms: *const u64,
            seg_end_ms: *const u64,
            seg_speed: *const f64,
            seg_muted: *const u8,
            seg_count: usize,
            master_gain: f32,
            err_buf: *mut c_char,
            err_len: usize,
        ) -> c_int;
    }

    fn read_err_buf(buf: &[c_char], fallback: &str) -> String {
        let msg = unsafe { CStr::from_ptr(buf.as_ptr()) }
            .to_string_lossy()
            .into_owned();
        if msg.is_empty() {
            fallback.to_string()
        } else {
            msg
        }
    }

    pub fn list_audio_input_devices() -> Vec<AudioInputDeviceInfo> {
        let raw_ptr = unsafe { pinshot_macos_list_audio_inputs_json() };
        if raw_ptr.is_null() {
            return Vec::new();
        }
        let json_str = unsafe {
            let s = CStr::from_ptr(raw_ptr).to_string_lossy().into_owned();
            pinshot_macos_free_cstr(raw_ptr);
            s
        };
        serde_json::from_str::<Vec<AudioInputDeviceInfo>>(&json_str).unwrap_or_default()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_loop(
        config: RecordingConfig,
        locked_display: Option<u32>,
        out_w: u32,
        out_h: u32,
        fps: u32,
        bitrate: u32,
        use_hevc: bool,
        output_path: PathBuf,
        stop_flag: Arc<AtomicBool>,
        paused_flag: Arc<AtomicBool>,
        mic_muted: Arc<AtomicBool>,
        recording_active: Arc<AtomicBool>,
        countdown_rem: Arc<AtomicU32>,
        elapsed_ms: Arc<AtomicU64>,
        mic_level_bits: Arc<AtomicU32>,
        system_level_bits: Arc<AtomicU32>,
        markers: Arc<Mutex<Vec<RecordingMarker>>>,
        init_tx: mpsc::SyncSender<()>,
    ) -> MediaResult<VideoProbeInfo> {
        let launch_instant = Instant::now();
        let c_out = CString::new(output_path.to_string_lossy().as_ref())
            .map_err(|_| MediaError::Recording("invalid output path".to_string()))?;
        let c_mic_id = config
            .microphone_device_id
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .and_then(|s| CString::new(s.trim()).ok());
        let mic_id_ptr = c_mic_id
            .as_ref()
            .map_or(std::ptr::null(), |cs| cs.as_ptr());
        let mut err_buf = vec![0 as c_char; 512];
        let mut has_audio_init = false;
        let handle = unsafe {
            pinshot_macos_recorder_create(
                c_out.as_ptr(),
                out_w,
                out_h,
                fps,
                bitrate,
                use_hevc,
                config.record_microphone,
                mic_id_ptr,
                &mut has_audio_init,
                err_buf.as_mut_ptr(),
                err_buf.len(),
            )
        };
        if handle.is_null() {
            return Err(MediaError::Recording(read_err_buf(
                &err_buf,
                "AVAssetWriter initialization failed",
            )));
        }

        let countdown_secs = config.countdown_seconds.min(10);
        if countdown_secs > 0 {
            unsafe { pinshot_macos_recorder_set_paused(handle, true) };
        }
        let _ = init_tx.send(());

        if countdown_secs > 0 {
            let total_cd = Duration::from_secs(u64::from(countdown_secs));
            while !stop_flag.load(Ordering::SeqCst) {
                let elapsed_cd = launch_instant.elapsed();
                if elapsed_cd >= total_cd {
                    break;
                }
                let rem_ms = total_cd.saturating_sub(elapsed_cd).as_millis() as u64;
                countdown_rem.store(rem_ms.div_ceil(1000).max(1) as u32, Ordering::Relaxed);
                thread::sleep(Duration::from_millis(40));
            }
            if stop_flag.load(Ordering::SeqCst) {
                unsafe { pinshot_macos_recorder_cancel(handle) };
                let _ = fs::remove_file(&output_path);
                return Err(MediaError::Recording("已取消录屏".to_string()));
            }
        }

        countdown_rem.store(0, Ordering::Relaxed);
        recording_active.store(true, Ordering::SeqCst);
        let initial_audio_paused = paused_flag.load(Ordering::SeqCst) || mic_muted.load(Ordering::SeqCst);
        unsafe { pinshot_macos_recorder_set_paused(handle, initial_audio_paused) };

        let interval = Duration::from_millis((1000 / u64::from(fps.max(1))).max(16));
        let record_started = Instant::now();
        let mut paused_accum = Duration::ZERO;
        let mut pause_started: Option<Instant> = None;
        let mut active_pts_ms: i64 = 0;
        let mut last_pts_ms: i64 = -1;
        let mut frames_written: u64 = 0;
        let mut last_paused = initial_audio_paused;
        let display_opt = locked_display.or_else(|| normalize_recording_display_id(config.display_id));
        system_level_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);
        let initial_rect = if config.target_kind == RecordingTargetKind::Window {
            config
                .target_window_id
                .and_then(get_window_bounds_by_id)
                .unwrap_or((0, 0, out_w, out_h))
        } else {
            resolve_capture_rect_physical(display_opt, config.is_region, config.region)
                .unwrap_or((0, 0, out_w, out_h))
        };
        let mut telemetry = TelemetryCollector::new(
            initial_rect,
            if config.target_kind == RecordingTargetKind::Window {
                config.target_window_id
            } else {
                None
            },
        );

        while !stop_flag.load(Ordering::SeqCst) {
            let frame_start = Instant::now();
            let now_paused = paused_flag.load(Ordering::SeqCst);
            let now_muted = mic_muted.load(Ordering::SeqCst);
            let audio_paused = now_paused || now_muted;
            if audio_paused != last_paused {
                unsafe { pinshot_macos_recorder_set_paused(handle, audio_paused) };
                last_paused = audio_paused;
            }
            if now_paused {
                if pause_started.is_none() {
                    pause_started = Some(Instant::now());
                }
                mic_level_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);
                thread::sleep(Duration::from_millis(40));
                continue;
            }
            if let Some(ps) = pause_started.take() {
                paused_accum = paused_accum.saturating_add(ps.elapsed());
            }

            let level = if now_muted {
                0.0_f32
            } else {
                unsafe { pinshot_macos_recorder_get_mic_level(handle) }.clamp(0.0, 1.0)
            };
            mic_level_bits.store(level.to_bits(), Ordering::Relaxed);

            active_pts_ms = if frames_written == 0 {
                0
            } else {
                let raw_ms = record_started
                    .elapsed()
                    .saturating_sub(paused_accum)
                    .as_millis() as i64;
                raw_ms.max(last_pts_ms + 1)
            };
            last_pts_ms = active_pts_ms;
            elapsed_ms.store(active_pts_ms as u64, Ordering::Relaxed);
            telemetry.sample(active_pts_ms.max(0) as u64);

            let captured = if config.target_kind == RecordingTargetKind::Window {
                if let Some(win_id) = config.target_window_id {
                    capture_window_by_id(win_id)
                } else {
                    capture_display(display_opt).map(|(_, f)| f)
                }
            } else if config.is_region && config.region.width >= 16 && config.region.height >= 16 {
                capture_display_region(display_opt, config.region)
            } else {
                capture_display(display_opt).map(|(_, f)| f)
            };

            if let Ok(raw) = captured {
                let scaled = resize_rgba_cow(&raw, out_w, out_h);
                let frame_ref = scaled.as_ref();
                let rc = unsafe {
                    pinshot_macos_recorder_append_rgba(
                        handle,
                        frame_ref.rgba.as_ptr(),
                        frame_ref.width,
                        frame_ref.height,
                        active_pts_ms,
                        err_buf.as_mut_ptr(),
                        err_buf.len(),
                    )
                };
                if rc < 0 {
                    unsafe { pinshot_macos_recorder_cancel(handle) };
                    return Err(MediaError::Recording(read_err_buf(
                        &err_buf,
                        "AVAssetWriter append frame failed",
                    )));
                }
                frames_written = frames_written.saturating_add(1);
            }

            let spent = frame_start.elapsed();
            if spent < interval {
                thread::sleep(interval - spent);
            }
        }

        let mut has_audio_final = false;
        let fin = unsafe {
            pinshot_macos_recorder_finish(
                handle,
                &mut has_audio_final,
                err_buf.as_mut_ptr(),
                err_buf.len(),
            )
        };
        if fin != 0 {
            return Err(MediaError::Recording(read_err_buf(
                &err_buf,
                "AVAssetWriter finish failed",
            )));
        }

        let duration_ms = active_pts_ms.max(0) as u64;
        telemetry.flush_to_disk(&output_path, out_w, out_h, duration_ms, fps, &markers);

        let size = fs::metadata(&output_path).map(|m| m.len()).unwrap_or(0);
        Ok(VideoProbeInfo {
            path: output_path,
            duration_ms,
            width: out_w,
            height: out_h,
            file_size_bytes: size,
            has_audio: has_audio_init && has_audio_final,
        })
    }

    pub fn probe_video(input_path: &Path, file_size_bytes: u64) -> MediaResult<VideoProbeInfo> {
        let c_in = CString::new(input_path.to_string_lossy().as_ref())
            .map_err(|_| MediaError::Probe("invalid input path".to_string()))?;
        let mut dur_ms = 0u64;
        let mut w = 0u32;
        let mut h = 0u32;
        let mut has_audio = false;
        let rc = unsafe {
            pinshot_macos_probe_video(c_in.as_ptr(), &mut dur_ms, &mut w, &mut h, &mut has_audio)
        };
        if rc != 0 {
            return Err(MediaError::Probe("AVURLAsset probe failed".to_string()));
        }
        Ok(VideoProbeInfo {
            path: input_path.to_path_buf(),
            duration_ms: dur_ms,
            width: w,
            height: h,
            file_size_bytes,
            has_audio,
        })
    }

    pub fn transcode_mp4(
        input_path: &Path,
        output_path: &Path,
        target_height: u32,
        use_hevc: bool,
    ) -> MediaResult<()> {
        let c_in = CString::new(input_path.to_string_lossy().as_ref())
            .map_err(|_| MediaError::Transcode("invalid input path".to_string()))?;
        let c_out = CString::new(output_path.to_string_lossy().as_ref())
            .map_err(|_| MediaError::Transcode("invalid output path".to_string()))?;
        let mut err_buf = vec![0 as c_char; 512];
        let rc = unsafe {
            pinshot_macos_transcode_mp4(
                c_in.as_ptr(),
                c_out.as_ptr(),
                target_height,
                use_hevc,
                err_buf.as_mut_ptr(),
                err_buf.len(),
            )
        };
        if rc != 0 {
            return Err(MediaError::Transcode(read_err_buf(
                &err_buf,
                "AVAssetExportSession failed",
            )));
        }
        Ok(())
    }

    pub fn trim_and_speed_mp4(
        input_path: &Path,
        output_path: &Path,
        start_sec: f64,
        end_sec: f64,
        speed_factor: f64,
    ) -> MediaResult<()> {
        let c_in = CString::new(input_path.to_string_lossy().as_ref())
            .map_err(|_| MediaError::Transcode("invalid input path".to_string()))?;
        let c_out = CString::new(output_path.to_string_lossy().as_ref())
            .map_err(|_| MediaError::Transcode("invalid output path".to_string()))?;
        let mut err_buf = vec![0 as c_char; 512];
        let rc = unsafe {
            pinshot_macos_trim_speed_mp4(
                c_in.as_ptr(),
                c_out.as_ptr(),
                start_sec,
                end_sec,
                speed_factor,
                err_buf.as_mut_ptr(),
                err_buf.len(),
            )
        };
        if rc != 0 {
            return Err(MediaError::Transcode(read_err_buf(
                &err_buf,
                "AVAssetExportSession trim/speed failed",
            )));
        }
        Ok(())
    }

    pub fn extract_frame_rgba(
        input_path: &Path,
        timestamp_ms: u64,
        max_width: u32,
    ) -> MediaResult<RgbaFrame> {
        let c_in = CString::new(input_path.to_string_lossy().as_ref())
            .map_err(|_| MediaError::Probe("invalid input path".to_string()))?;
        let mut out_w = 0u32;
        let mut out_h = 0u32;
        let mut out_len = 0usize;
        let mut err_buf = vec![0 as c_char; 512];
        let ptr = unsafe {
            pinshot_macos_extract_frame_rgba(
                c_in.as_ptr(),
                timestamp_ms,
                max_width,
                &mut out_w,
                &mut out_h,
                &mut out_len,
                err_buf.as_mut_ptr(),
                err_buf.len(),
            )
        };
        if ptr.is_null() || out_w == 0 || out_h == 0 || out_len == 0 {
            if !ptr.is_null() {
                unsafe {
                    pinshot_macos_free_bytes(ptr);
                }
            }
            return Err(MediaError::Probe(read_err_buf(
                &err_buf,
                "AVAssetImageGenerator frame extraction failed",
            )));
        }
        let bytes = unsafe {
            let slice = std::slice::from_raw_parts(ptr, out_len);
            let vec = slice.to_vec();
            pinshot_macos_free_bytes(ptr);
            vec
        };
        RgbaFrame::new(out_w, out_h, bytes).map_err(|e| MediaError::Probe(e.to_string()))
    }

    pub fn export_studio_mp4<F>(
        input_path: &Path,
        output_path: &Path,
        req: &StudioExportRequest,
        probe: &VideoProbeInfo,
        mapper: &TimelineMapper,
        progress_cb: &mut F,
    ) -> MediaResult<()>
    where
        F: FnMut(StudioExportProgress),
    {
        let mut project = req.project.clone();
        if probe.width >= 16 && probe.height >= 16 {
            project.source_width = probe.width;
            project.source_height = probe.height;
        }
        let compositor = StudioFrameCompositor::new(project, req.resolution, &req.overlay_stamps);
        let out_w = compositor.output_width();
        let out_h = compositor.output_height();
        let out_fps = req.fps.clamp(15, 60);
        let bitrate = match req.resolution {
            StudioExportResolution::Hd720p => 6_000_000,
            StudioExportResolution::Uhd4k => 26_000_000,
            _ => 12_000_000,
        };
        let use_hevc = req.format == StudioExportFormat::Mp4H265;
        let total_out_ms = mapper.total_output_ms().max(200);
        let step_ms = (1000.0 / f64::from(out_fps)).max(16.0);
        let total_frames = ((total_out_ms as f64) / step_ms).ceil().max(1.0) as u64;

        let wants_audio_mux = probe.has_audio && !req.project.audio.muted && req.project.audio.gain > 0.001;
        let video_dest = if wants_audio_mux {
            let mut os = output_path.as_os_str().to_os_string();
            os.push(".studio-vid.mp4");
            PathBuf::from(os)
        } else {
            output_path.to_path_buf()
        };

        let c_vid = CString::new(video_dest.to_string_lossy().as_ref())
            .map_err(|_| MediaError::Transcode("invalid output path".to_string()))?;
        let mut err_buf = vec![0 as c_char; 512];
        let mut has_audio_dummy = false;
        let handle = unsafe {
            pinshot_macos_recorder_create(
                c_vid.as_ptr(),
                out_w,
                out_h,
                out_fps,
                bitrate,
                use_hevc,
                false,
                std::ptr::null(),
                &mut has_audio_dummy,
                err_buf.as_mut_ptr(),
                err_buf.len(),
            )
        };
        if handle.is_null() {
            return Err(MediaError::Transcode(read_err_buf(
                &err_buf,
                "AVAssetWriter studio export init failed",
            )));
        }

        let mut composite_buf = vec![0u8; (out_w as usize) * (out_h as usize) * 4];
        let mut last_src_frame: Option<(u64, RgbaFrame)> = None;
        let mut frames_written = 0u64;

        for idx in 0..total_frames {
            let out_ms = ((idx as f64) * step_ms).round() as u64;
            if out_ms > total_out_ms {
                break;
            }
            let src_ms = mapper
                .output_to_source(out_ms)
                .map(|(s, _, _)| s)
                .unwrap_or(0);
            let need_decode = last_src_frame
                .as_ref()
                .is_none_or(|(prev_t, _)| prev_t.abs_diff(src_ms) >= 16);
            if need_decode {
                if let Ok(raw) = extract_frame_rgba(input_path, src_ms, 0) {
                    last_src_frame = Some((src_ms, raw));
                }
            }
            if let Some((_, ref raw)) = last_src_frame {
                compositor.composite_frame_rgba(
                    &raw.rgba,
                    raw.width,
                    raw.height,
                    src_ms,
                    &mut composite_buf,
                );
                // Retry briefly when AVAssetWriter's video input signals temporary backpressure (`rc == 1`)
                // during faster-than-realtime offline Studio export so no composited frames are dropped.
                let mut rc = 1i32;
                let append_deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
                while rc == 1 {
                    rc = unsafe {
                        pinshot_macos_recorder_append_rgba(
                            handle,
                            composite_buf.as_ptr(),
                            out_w,
                            out_h,
                            out_ms as i64,
                            err_buf.as_mut_ptr(),
                            err_buf.len(),
                        )
                    };
                    if rc == 1 {
                        if std::time::Instant::now() >= append_deadline {
                            rc = -1;
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(5));
                    }
                }
                if rc < 0 {
                    unsafe { pinshot_macos_recorder_cancel(handle) };
                    let _ = fs::remove_file(&video_dest);
                    return Err(MediaError::Transcode(read_err_buf(
                        &err_buf,
                        "AVAssetWriter studio frame append failed",
                    )));
                }
                frames_written = frames_written.saturating_add(1);
            }
            if idx.is_multiple_of(6) || idx + 1 == total_frames {
                progress_cb(StudioExportProgress {
                    percent: ((idx + 1) as f32 / (total_frames.max(1) as f32)) * 90.0,
                    stage: "渲染演播室高清视频".to_string(),
                    current_frame: idx + 1,
                    total_frames,
                });
            }
        }

        if frames_written == 0 {
            unsafe { pinshot_macos_recorder_cancel(handle) };
            let _ = fs::remove_file(&video_dest);
            return Err(MediaError::Transcode("未能渲染出有效的演播室视频帧".to_string()));
        }

        let mut fin_audio = false;
        let fin = unsafe {
            pinshot_macos_recorder_finish(
                handle,
                &mut fin_audio,
                err_buf.as_mut_ptr(),
                err_buf.len(),
            )
        };
        if fin != 0 {
            let _ = fs::remove_file(&video_dest);
            return Err(MediaError::Transcode(read_err_buf(
                &err_buf,
                "AVAssetWriter studio finish failed",
            )));
        }

        if wants_audio_mux {
            progress_cb(StudioExportProgress {
                percent: 94.0,
                stage: "合并演播室音轨".to_string(),
                current_frame: total_frames,
                total_frames,
            });
            let mut active_segs: Vec<_> = req
                .project
                .segments
                .iter()
                .filter(|s| !s.deleted && s.end_ms > s.start_ms.saturating_add(20))
                .cloned()
                .collect();
            if active_segs.is_empty() {
                active_segs.push(pinshot_core::StudioClipSegment {
                    id: "full".to_string(),
                    start_ms: 0,
                    end_ms: probe.duration_ms.max(req.project.duration_ms).max(500),
                    speed: 1.0,
                    muted: false,
                    deleted: false,
                });
            }
            active_segs.sort_by_key(|s| s.start_ms);
            let starts: Vec<u64> = active_segs.iter().map(|s| s.start_ms).collect();
            let ends: Vec<u64> = active_segs.iter().map(|s| s.end_ms).collect();
            let speeds: Vec<f64> = active_segs
                .iter()
                .map(|s| f64::from(s.speed).clamp(0.25, 8.0))
                .collect();
            let muted: Vec<u8> = active_segs
                .iter()
                .map(|s| u8::from(s.muted))
                .collect();

            let c_in = CString::new(input_path.to_string_lossy().as_ref())
                .map_err(|_| MediaError::Transcode("invalid input path".to_string()))?;
            let c_out = CString::new(output_path.to_string_lossy().as_ref())
                .map_err(|_| MediaError::Transcode("invalid output path".to_string()))?;
            let rc = unsafe {
                pinshot_macos_mux_studio_audio(
                    c_vid.as_ptr(),
                    c_in.as_ptr(),
                    c_out.as_ptr(),
                    starts.as_ptr(),
                    ends.as_ptr(),
                    speeds.as_ptr(),
                    muted.as_ptr(),
                    starts.len(),
                    req.project.audio.gain,
                    err_buf.as_mut_ptr(),
                    err_buf.len(),
                )
            };
            let _ = fs::remove_file(&video_dest);
            if rc != 0 {
                return Err(MediaError::Transcode(read_err_buf(
                    &err_buf,
                    "AVMutableComposition audio mux failed",
                )));
            }
        }

        progress_cb(StudioExportProgress {
            percent: 100.0,
            stage: "导出完成".to_string(),
            current_frame: total_frames,
            total_frames,
        });
        Ok(())
    }
}

#[cfg(target_os = "windows")]
mod windows_impl {
    use super::*;
    use std::os::windows::ffi::OsStrExt;
    use windows::{
        core::{GUID, PCWSTR, PROPVARIANT},
        Win32::{
            Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
            Foundation::BOOL,
            Media::{
                Audio::{
                    eCapture, eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDevice,
                    IMMDeviceEnumerator, MMDeviceEnumerator, AUDCLNT_SHAREMODE_SHARED,
                    AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_LOOPBACK,
                    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, DEVICE_STATE_ACTIVE, WAVEFORMATEX,
                    WAVEFORMATEXTENSIBLE,
                },
                MediaFoundation::{
                    IMFAttributes, IMFMediaBuffer, IMFMediaType, IMFSample, IMFSinkWriter,
                    IMFSourceReader, MFAudioFormat_AAC, MFAudioFormat_Float, MFAudioFormat_PCM,
                    MFCreateAttributes,
                    MFCreateMediaType, MFCreateMemoryBuffer, MFCreateSample,
                    MFCreateSinkWriterFromURL, MFCreateSourceReaderFromURL, MFMediaType_Audio,
                    MFMediaType_Video, MFShutdown, MFStartup, MFVideoFormat_ARGB32,
                    MFVideoFormat_H264, MFVideoFormat_HEVC, MFVideoFormat_IYUV,
                    MFVideoFormat_NV12, MFVideoFormat_RGB32, MFVideoFormat_YUY2,
                    MF_MT_AAC_PAYLOAD_TYPE, MF_MT_AUDIO_AVG_BYTES_PER_SECOND,
                    MF_MT_AUDIO_BITS_PER_SAMPLE, MF_MT_AUDIO_BLOCK_ALIGNMENT,
                    MF_MT_AUDIO_NUM_CHANNELS, MF_MT_AUDIO_SAMPLES_PER_SECOND, MF_MT_AVG_BITRATE,
                    MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE,
                    MF_MT_GEOMETRIC_APERTURE, MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE,
                    MF_MT_MINIMUM_DISPLAY_APERTURE, MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE,
                    MF_PD_DURATION, MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS,
                    MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING,
                },
            },
            System::Com::{
                CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize,
                StructuredStorage::PropVariantToUInt64, CLSCTX_ALL, COINIT_MULTITHREADED,
                STGM_READ,
            },
        },
    };

    const MF_API_VERSION: u32 = 0x0002_0070;
    const MF_STARTUP_FULL_FLAG: u32 = 0;
    const MF_FIRST_VIDEO_STREAM: u32 = 0xFFFF_FFFC;
    const MF_FIRST_AUDIO_STREAM: u32 = 0xFFFF_FFFD;
    const MF_ANY_STREAM: u32 = 0xFFFF_FFFE;
    const MF_ALL_STREAMS: u32 = 0xFFFF_FFFE;
    const MF_MEDIASOURCE_STREAM: u32 = 0xFFFF_FFFF;
    const MF_READERF_ENDOFSTREAM_FLAG: u32 = 0x0000_0002;
    const MF_READERF_CURRENTMEDIATYPECHANGED_FLAG: u32 = 0x0000_0020;
    const MF_INTERLACE_PROGRESSIVE: u32 = 2;
    const AUDIO_SAMPLE_RATE: u32 = 48_000;
    const AUDIO_CHANNELS: u32 = 2;
    const AUDIO_BITS_PER_SAMPLE: u32 = 16;
    const AUDIO_BLOCK_ALIGN: u32 = 4;
    const WAVE_FORMAT_PCM_TAG: u16 = 1;
    const WAVE_FORMAT_IEEE_FLOAT_TAG: u16 = 3;
    const WAVE_FORMAT_EXTENSIBLE_TAG: u16 = 0xFFFE;
    const KSDATAFORMAT_SUBTYPE_PCM_GUID: GUID =
        GUID::from_u128(0x0000_0001_0000_0010_8000_00aa_0038_9b71);
    const KSDATAFORMAT_SUBTYPE_IEEE_FLOAT_GUID: GUID =
        GUID::from_u128(0x0000_0003_0000_0010_8000_00aa_0038_9b71);
    const AUDCLNT_BUFFERFLAGS_SILENT_MASK: u32 = 0x2;

    fn read_endpoint_id(device: &IMMDevice) -> Option<String> {
        unsafe {
            let pwstr = device.GetId().ok()?;
            let id = pwstr.to_string().ok();
            CoTaskMemFree(Some(pwstr.0 as *const std::ffi::c_void));
            id.filter(|s| !s.is_empty())
        }
    }

    pub fn list_audio_input_devices() -> Vec<AudioInputDeviceInfo> {
        unsafe {
            let com_ok = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
            let result = (|| -> Option<Vec<AudioInputDeviceInfo>> {
                let enumerator: IMMDeviceEnumerator =
                    CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
                let default_id = enumerator
                    .GetDefaultAudioEndpoint(eCapture, eConsole)
                    .ok()
                    .and_then(|dev| read_endpoint_id(&dev))
                    .unwrap_or_default();

                let collection = enumerator
                    .EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)
                    .ok()?;
                let count = collection.GetCount().ok()?;
                let mut list = Vec::with_capacity(count as usize);
                for idx in 0..count {
                    let Ok(device) = collection.Item(idx) else {
                        continue;
                    };
                    let Some(id) = read_endpoint_id(&device) else {
                        continue;
                    };
                    let name = device
                        .OpenPropertyStore(STGM_READ)
                        .ok()
                        .and_then(|store| store.GetValue(&PKEY_Device_FriendlyName).ok())
                        .map(|pv| pv.to_string())
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or_else(|| format!("Microphone #{}", idx + 1));
                    let is_default = !default_id.is_empty() && id == default_id;
                    list.push(AudioInputDeviceInfo {
                        id,
                        name,
                        is_default,
                    });
                }
                Some(list)
            })();
            if com_ok {
                CoUninitialize();
            }
            result.unwrap_or_default()
        }
    }

    unsafe fn parse_waveformat_ex(mix_ptr: *const WAVEFORMATEX) -> Option<WasapiCaptureFormat> {
        if mix_ptr.is_null() {
            return None;
        }
        let wfx = std::ptr::read_unaligned(mix_ptr);
        let tag = wfx.wFormatTag;
        let channels = wfx.nChannels;
        let sample_rate = wfx.nSamplesPerSec;
        let bits = wfx.wBitsPerSample;
        let block_align = wfx.nBlockAlign;
        let cb_size = wfx.cbSize;
        if channels == 0 || sample_rate == 0 || block_align == 0 {
            return None;
        }
        let encoding = if tag == WAVE_FORMAT_EXTENSIBLE_TAG && cb_size >= 22 {
            let ext = std::ptr::read_unaligned(mix_ptr.cast::<WAVEFORMATEXTENSIBLE>());
            let sub = ext.SubFormat;
            if sub == KSDATAFORMAT_SUBTYPE_IEEE_FLOAT_GUID && bits == 32 {
                WasapiSampleEncoding::IeeeFloat32
            } else if sub == KSDATAFORMAT_SUBTYPE_PCM_GUID {
                match bits {
                    16 => WasapiSampleEncoding::PcmInt16,
                    24 => WasapiSampleEncoding::PcmInt24,
                    32 => WasapiSampleEncoding::PcmInt32,
                    _ => return None,
                }
            } else {
                return None;
            }
        } else if tag == WAVE_FORMAT_IEEE_FLOAT_TAG && bits == 32 {
            WasapiSampleEncoding::IeeeFloat32
        } else if tag == WAVE_FORMAT_PCM_TAG {
            match bits {
                16 => WasapiSampleEncoding::PcmInt16,
                24 => WasapiSampleEncoding::PcmInt24,
                32 => WasapiSampleEncoding::PcmInt32,
                _ => return None,
            }
        } else {
            return None;
        };
        Some(WasapiCaptureFormat {
            channels,
            sample_rate,
            block_align,
            encoding,
        })
    }

    /// Lightweight WASAPI shared-mode PCM capture client (supports both loopback and microphone).
    struct WasapiPcmCapture {
        client: IAudioClient,
        capture: IAudioCaptureClient,
        format: WasapiCaptureFormat,
    }

    impl WasapiPcmCapture {
        unsafe fn try_open(loopback: bool, preferred_device_id: Option<&str>) -> Option<Self> {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
            let device = if !loopback {
                let custom = preferred_device_id
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .and_then(|id| {
                        let wide: Vec<u16> = id.encode_utf16().chain(std::iter::once(0)).collect();
                        enumerator.GetDevice(PCWSTR(wide.as_ptr())).ok()
                    });
                match custom {
                    Some(dev) => dev,
                    None => enumerator.GetDefaultAudioEndpoint(eCapture, eConsole).ok()?,
                }
            } else {
                enumerator.GetDefaultAudioEndpoint(eRender, eConsole).ok()?
            };

            // For loopback capture, initialize with the render endpoint's native `GetMixFormat()`
            // and ONLY `AUDCLNT_STREAMFLAGS_LOOPBACK` (combining `LOOPBACK | AUTOCONVERTPCM` fails
            // on many 44.1kHz, Bluetooth, USB DAC, and surround endpoints).
            if loopback {
                if let Ok(client) = device.Activate::<IAudioClient>(CLSCTX_ALL, None) {
                    if let Ok(mix_ptr) = client.GetMixFormat() {
                        let parsed = parse_waveformat_ex(mix_ptr);
                        let init_ok = parsed.is_some()
                            && client
                                .Initialize(
                                    AUDCLNT_SHAREMODE_SHARED,
                                    AUDCLNT_STREAMFLAGS_LOOPBACK,
                                    1_000_000,
                                    0,
                                    mix_ptr,
                                    None,
                                )
                                .is_ok();
                        CoTaskMemFree(Some(mix_ptr.cast()));
                        if init_ok {
                            if let Some(format) = parsed {
                                if let Ok(capture) = client.GetService::<IAudioCaptureClient>() {
                                    if client.Start().is_ok() {
                                        return Some(Self {
                                            client,
                                            capture,
                                            format,
                                        });
                                    }
                                }
                            }
                        }
                    }
                }
            }

            let client: IAudioClient = device.Activate(CLSCTX_ALL, None).ok()?;
            let wfx = WAVEFORMATEX {
                wFormatTag: WAVE_FORMAT_PCM_TAG,
                nChannels: AUDIO_CHANNELS as u16,
                nSamplesPerSec: AUDIO_SAMPLE_RATE,
                nAvgBytesPerSec: AUDIO_SAMPLE_RATE * AUDIO_BLOCK_ALIGN,
                nBlockAlign: AUDIO_BLOCK_ALIGN as u16,
                wBitsPerSample: AUDIO_BITS_PER_SAMPLE as u16,
                cbSize: 0,
            };

            let mut stream_flags =
                AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
            if loopback {
                stream_flags |= AUDCLNT_STREAMFLAGS_LOOPBACK;
            }

            // 100ms shared-mode ring buffer (1_000_000 in 100ns units)
            client
                .Initialize(AUDCLNT_SHAREMODE_SHARED, stream_flags, 1_000_000, 0, &wfx, None)
                .ok()?;
            let capture: IAudioCaptureClient = client.GetService().ok()?;
            client.Start().ok()?;
            Some(Self {
                client,
                capture,
                format: WasapiCaptureFormat {
                    channels: AUDIO_CHANNELS as u16,
                    sample_rate: AUDIO_SAMPLE_RATE,
                    block_align: AUDIO_BLOCK_ALIGN as u16,
                    encoding: WasapiSampleEncoding::PcmInt16,
                },
            })
        }

        unsafe fn drain_pcm_bytes(&self) -> Vec<u8> {
            let mut raw = Vec::new();
            let block_align = usize::from(self.format.block_align).max(1);
            while let Ok(packet_frames) = self.capture.GetNextPacketSize() {
                if packet_frames == 0 {
                    break;
                }
                let mut data_ptr: *mut u8 = std::ptr::null_mut();
                let mut num_frames: u32 = 0;
                let mut flags: u32 = 0;
                if self
                    .capture
                    .GetBuffer(&mut data_ptr, &mut num_frames, &mut flags, None, None)
                    .is_err()
                {
                    break;
                }
                let byte_len = (num_frames as usize).saturating_mul(block_align);
                if byte_len > 0 {
                    if (flags & AUDCLNT_BUFFERFLAGS_SILENT_MASK) != 0 || data_ptr.is_null() {
                        raw.resize(raw.len() + byte_len, 0u8);
                    } else {
                        let slice = std::slice::from_raw_parts(data_ptr, byte_len);
                        raw.extend_from_slice(slice);
                    }
                }
                let _ = self.capture.ReleaseBuffer(num_frames);
            }
            convert_audio_to_pcm16_stereo_48k(&raw, self.format)
        }
    }

    impl Drop for WasapiPcmCapture {
        fn drop(&mut self) {
            unsafe {
                let _ = self.client.Stop();
            }
        }
    }

    struct MfSessionGuard {
        com_initialized: bool,
    }

    impl MfSessionGuard {
        fn start() -> MediaResult<Self> {
            unsafe {
                let com_initialized = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
                if let Err(e) = MFStartup(MF_API_VERSION, MF_STARTUP_FULL_FLAG) {
                    if com_initialized {
                        CoUninitialize();
                    }
                    return Err(MediaError::Recording(format!("MFStartup failed: {e}")));
                }
                Ok(Self { com_initialized })
            }
        }
    }

    impl Drop for MfSessionGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = MFShutdown();
                if self.com_initialized {
                    CoUninitialize();
                }
            }
        }
    }

    fn path_to_wide_null(path: &Path) -> Vec<u16> {
        path.as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    fn pack_u32_pair(hi: u32, lo: u32) -> u64 {
        (u64::from(hi) << 32) | u64::from(lo)
    }

    fn unpack_u32_pair(val: u64) -> (u32, u32) {
        ((val >> 32) as u32, (val & 0xFFFF_FFFF) as u32)
    }

    unsafe fn try_add_aac_audio_stream(writer: &IMFSinkWriter) -> MediaResult<u32> {
        let aac_out: IMFMediaType = MFCreateMediaType()
            .map_err(|e| MediaError::Recording(format!("audio out MFCreateMediaType failed: {e}")))?;
        aac_out
            .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)
            .map_err(|e| MediaError::Recording(e.to_string()))?;
        aac_out
            .SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_AAC)
            .map_err(|e| MediaError::Recording(e.to_string()))?;
        aac_out
            .SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, AUDIO_BITS_PER_SAMPLE)
            .map_err(|e| MediaError::Recording(e.to_string()))?;
        aac_out
            .SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, AUDIO_SAMPLE_RATE)
            .map_err(|e| MediaError::Recording(e.to_string()))?;
        aac_out
            .SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, AUDIO_CHANNELS)
            .map_err(|e| MediaError::Recording(e.to_string()))?;
        aac_out
            .SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 16_000)
            .map_err(|e| MediaError::Recording(e.to_string()))?;
        aac_out
            .SetUINT32(&MF_MT_AAC_PAYLOAD_TYPE, 0)
            .map_err(|e| MediaError::Recording(e.to_string()))?;

        let audio_stream_idx = writer
            .AddStream(&aac_out)
            .map_err(|e| MediaError::Recording(format!("audio AddStream failed: {e}")))?;

        let pcm_in: IMFMediaType = MFCreateMediaType()
            .map_err(|e| MediaError::Recording(format!("audio in MFCreateMediaType failed: {e}")))?;
        pcm_in
            .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)
            .map_err(|e| MediaError::Recording(e.to_string()))?;
        pcm_in
            .SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)
            .map_err(|e| MediaError::Recording(e.to_string()))?;
        pcm_in
            .SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, AUDIO_BITS_PER_SAMPLE)
            .map_err(|e| MediaError::Recording(e.to_string()))?;
        pcm_in
            .SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, AUDIO_SAMPLE_RATE)
            .map_err(|e| MediaError::Recording(e.to_string()))?;
        pcm_in
            .SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, AUDIO_CHANNELS)
            .map_err(|e| MediaError::Recording(e.to_string()))?;
        pcm_in
            .SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, AUDIO_BLOCK_ALIGN)
            .map_err(|e| MediaError::Recording(e.to_string()))?;
        pcm_in
            .SetUINT32(
                &MF_MT_AUDIO_AVG_BYTES_PER_SECOND,
                AUDIO_SAMPLE_RATE * AUDIO_BLOCK_ALIGN,
            )
            .map_err(|e| MediaError::Recording(e.to_string()))?;

        writer
            .SetInputMediaType(audio_stream_idx, &pcm_in, None)
            .map_err(|e| MediaError::Recording(format!("audio SetInputMediaType failed: {e}")))?;
        Ok(audio_stream_idx)
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn create_sink_writer_with_codec(
        output_path: &Path,
        width: u32,
        height: u32,
        fps: u32,
        bitrate: u32,
        use_hevc: bool,
        enable_audio: bool,
        enable_hw: bool,
    ) -> MediaResult<(IMFSinkWriter, u32, Option<u32>)> {
        let wide = path_to_wide_null(output_path);
        let writer: IMFSinkWriter = if enable_hw {
            let mut attrs_opt: Option<IMFAttributes> = None;
            MFCreateAttributes(&mut attrs_opt, 1)
                .map_err(|e| MediaError::Recording(format!("MFCreateAttributes failed: {e}")))?;
            let attrs = attrs_opt.ok_or_else(|| {
                MediaError::Recording("MFCreateAttributes returned None".to_string())
            })?;
            let _ = attrs.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1);
            MFCreateSinkWriterFromURL(PCWSTR(wide.as_ptr()), None, &attrs).map_err(|e| {
                MediaError::Recording(format!("MFCreateSinkWriterFromURL(hw) failed: {e}"))
            })?
        } else {
            MFCreateSinkWriterFromURL(PCWSTR(wide.as_ptr()), None, None).map_err(|e| {
                MediaError::Recording(format!("MFCreateSinkWriterFromURL(sw) failed: {e}"))
            })?
        };

        let out_type: IMFMediaType = MFCreateMediaType()
            .map_err(|e| MediaError::Recording(format!("MFCreateMediaType out failed: {e}")))?;
        out_type
            .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
            .map_err(|e| MediaError::Recording(e.to_string()))?;
        let subtype = if use_hevc {
            &MFVideoFormat_HEVC
        } else {
            &MFVideoFormat_H264
        };
        out_type
            .SetGUID(&MF_MT_SUBTYPE, subtype)
            .map_err(|e| MediaError::Recording(e.to_string()))?;
        out_type
            .SetUINT32(&MF_MT_AVG_BITRATE, bitrate)
            .map_err(|e| MediaError::Recording(e.to_string()))?;
        out_type
            .SetUINT32(&MF_MT_INTERLACE_MODE, MF_INTERLACE_PROGRESSIVE)
            .map_err(|e| MediaError::Recording(e.to_string()))?;
        out_type
            .SetUINT64(&MF_MT_FRAME_SIZE, pack_u32_pair(width, height))
            .map_err(|e| MediaError::Recording(e.to_string()))?;
        out_type
            .SetUINT64(&MF_MT_FRAME_RATE, pack_u32_pair(fps.max(1), 1))
            .map_err(|e| MediaError::Recording(e.to_string()))?;
        out_type
            .SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack_u32_pair(1, 1))
            .map_err(|e| MediaError::Recording(e.to_string()))?;

        let stream_index = writer
            .AddStream(&out_type)
            .map_err(|e| MediaError::Recording(format!("IMFSinkWriter::AddStream failed: {e}")))?;

        let in_type: IMFMediaType = MFCreateMediaType()
            .map_err(|e| MediaError::Recording(format!("MFCreateMediaType in failed: {e}")))?;
        in_type
            .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
            .map_err(|e| MediaError::Recording(e.to_string()))?;
        in_type
            .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)
            .map_err(|e| MediaError::Recording(e.to_string()))?;
        in_type
            .SetUINT32(&MF_MT_INTERLACE_MODE, MF_INTERLACE_PROGRESSIVE)
            .map_err(|e| MediaError::Recording(e.to_string()))?;
        in_type
            .SetUINT64(&MF_MT_FRAME_SIZE, pack_u32_pair(width, height))
            .map_err(|e| MediaError::Recording(e.to_string()))?;
        in_type
            .SetUINT64(&MF_MT_FRAME_RATE, pack_u32_pair(fps.max(1), 1))
            .map_err(|e| MediaError::Recording(e.to_string()))?;
        in_type
            .SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack_u32_pair(1, 1))
            .map_err(|e| MediaError::Recording(e.to_string()))?;
        // Positive stride explicitly declares top-down BGRA rows matching write_rgba_sample.
        in_type
            .SetUINT32(&MF_MT_DEFAULT_STRIDE, width.saturating_mul(4))
            .map_err(|e| MediaError::Recording(e.to_string()))?;

        writer
            .SetInputMediaType(stream_index, &in_type, None)
            .map_err(|e| {
                MediaError::Recording(format!("IMFSinkWriter::SetInputMediaType failed: {e}"))
            })?;

        let audio_stream_idx = if enable_audio {
            Some(try_add_aac_audio_stream(&writer)?)
        } else {
            None
        };

        writer
            .BeginWriting()
            .map_err(|e| MediaError::Recording(format!("IMFSinkWriter::BeginWriting failed: {e}")))?;

        Ok((writer, stream_index, audio_stream_idx))
    }

    /// Creates a hardware-accelerated SinkWriter with clean fallback across HEVC -> H.264,
    /// hardware -> inbox software H.264 encoder, and AAC audio -> video-only.
    unsafe fn create_sink_writer(
        output_path: &Path,
        width: u32,
        height: u32,
        fps: u32,
        bitrate: u32,
        use_hevc: bool,
        enable_audio: bool,
    ) -> MediaResult<(IMFSinkWriter, u32, Option<u32>)> {
        let mut attempts: Vec<(bool, bool, bool)> = Vec::new();
        let mut push_unique = |hevc_flag: bool, audio_flag: bool, hw_flag: bool| {
            let entry = (hevc_flag, audio_flag, hw_flag);
            if !attempts.contains(&entry) {
                attempts.push(entry);
            }
        };

        push_unique(use_hevc, enable_audio, true);
        if use_hevc {
            push_unique(false, enable_audio, true);
        }
        push_unique(false, enable_audio, false);

        if enable_audio {
            if use_hevc {
                push_unique(true, false, true);
            }
            push_unique(false, false, true);
            push_unique(false, false, false);
        }

        let mut last_err: Option<MediaError> = None;
        for (idx, (hevc_flag, audio_flag, hw_flag)) in attempts.into_iter().enumerate() {
            if idx > 0 {
                let _ = fs::remove_file(output_path);
            }
            match create_sink_writer_with_codec(
                output_path,
                width,
                height,
                fps,
                bitrate,
                hevc_flag,
                audio_flag,
                hw_flag,
            ) {
                Ok(triple) => return Ok(triple),
                Err(err) => last_err = Some(err),
            }
        }
        let _ = fs::remove_file(output_path);
        Err(last_err
            .unwrap_or_else(|| MediaError::Recording("IMFSinkWriter initialization failed".to_string())))
    }

    struct MfBufferLockGuard<'a>(&'a IMFMediaBuffer);

    impl Drop for MfBufferLockGuard<'_> {
        fn drop(&mut self) {
            unsafe {
                let _ = self.0.Unlock();
            }
        }
    }

    unsafe fn lock_mf_buffer<'a>(
        buffer: &'a IMFMediaBuffer,
        required_bytes: usize,
        context: &str,
    ) -> MediaResult<(*mut u8, MfBufferLockGuard<'a>)> {
        let mut dst_ptr: *mut u8 = std::ptr::null_mut();
        let mut max_len: u32 = 0;
        buffer
            .Lock(&mut dst_ptr, Some(&mut max_len), None)
            .map_err(|e| MediaError::Recording(format!("{context} Lock failed: {e}")))?;
        let guard = MfBufferLockGuard(buffer);
        if dst_ptr.is_null() || (max_len as usize) < required_bytes {
            return Err(MediaError::Recording(format!(
                "{context} locked buffer too small (max={max_len}, required={required_bytes})"
            )));
        }
        Ok((dst_ptr, guard))
    }

    unsafe fn checked_frame_byte_len(width: u32, height: u32) -> MediaResult<(usize, u32)> {
        let byte_len = (width as usize)
            .checked_mul(height as usize)
            .and_then(|px| px.checked_mul(4))
            .ok_or_else(|| MediaError::Recording("frame dimensions overflow byte size".to_string()))?;
        let byte_len_u32 = u32::try_from(byte_len)
            .map_err(|_| MediaError::Recording("frame byte size exceeds u32::MAX".to_string()))?;
        Ok((byte_len, byte_len_u32))
    }

    unsafe fn write_pcm_audio_sample(
        writer: &IMFSinkWriter,
        audio_stream_index: u32,
        pcm_bytes: &[u8],
        pts_hns: i64,
    ) -> MediaResult<i64> {
        let valid_len = (pcm_bytes.len() / (AUDIO_BLOCK_ALIGN as usize)) * (AUDIO_BLOCK_ALIGN as usize);
        if valid_len == 0 {
            return Ok(0);
        }
        let valid_len_u32 = u32::try_from(valid_len)
            .map_err(|_| MediaError::Recording("audio buffer exceeds u32::MAX".to_string()))?;
        let frames = (valid_len / (AUDIO_BLOCK_ALIGN as usize)) as i64;
        let duration_hns = (frames * 10_000_000) / i64::from(AUDIO_SAMPLE_RATE);

        let buffer: IMFMediaBuffer = MFCreateMemoryBuffer(valid_len_u32)
            .map_err(|e| MediaError::Recording(format!("audio MFCreateMemoryBuffer failed: {e}")))?;
        {
            let (dst_ptr, _lock) = lock_mf_buffer(&buffer, valid_len, "audio buffer")?;
            std::ptr::copy_nonoverlapping(pcm_bytes.as_ptr(), dst_ptr, valid_len);
        }
        buffer
            .SetCurrentLength(valid_len_u32)
            .map_err(|e| MediaError::Recording(format!("audio SetCurrentLength failed: {e}")))?;

        let sample: IMFSample = MFCreateSample()
            .map_err(|e| MediaError::Recording(format!("audio MFCreateSample failed: {e}")))?;
        sample
            .AddBuffer(&buffer)
            .map_err(|e| MediaError::Recording(e.to_string()))?;
        sample
            .SetSampleTime(pts_hns)
            .map_err(|e| MediaError::Recording(e.to_string()))?;
        sample
            .SetSampleDuration(duration_hns.max(1))
            .map_err(|e| MediaError::Recording(e.to_string()))?;
        writer
            .WriteSample(audio_stream_index, &sample)
            .map_err(|e| MediaError::Recording(format!("audio WriteSample failed: {e}")))?;
        Ok(duration_hns)
    }

    /// Zero-swizzle direct path: writes top-down BGRA bytes from `Win32FastScreenCapturer`
    /// straight into a locked `IMFSample` (`MFVideoFormat_RGB32`) using `BgraResizePlan` with
    /// zero intermediate `Vec<u8>` allocations and zero BGRA↔RGBA channel swaps.
    #[allow(clippy::too_many_arguments)]
    unsafe fn write_bgra_sample(
        writer: &IMFSinkWriter,
        stream_index: u32,
        src_bgra: &[u8],
        out_w: u32,
        out_h: u32,
        resize_plan: &BgraResizePlan,
        pts_hns: i64,
        duration_hns: i64,
    ) -> MediaResult<()> {
        let (byte_len, byte_len_u32) = checked_frame_byte_len(out_w, out_h)?;
        let buffer: IMFMediaBuffer = MFCreateMemoryBuffer(byte_len_u32)
            .map_err(|e| MediaError::Recording(format!("MFCreateMemoryBuffer failed: {e}")))?;

        {
            let (dst_ptr, _lock) = lock_mf_buffer(&buffer, byte_len, "IMFMediaBuffer")?;
            std::ptr::write_bytes(dst_ptr, 0, byte_len);
            let dst_slice = std::slice::from_raw_parts_mut(dst_ptr, byte_len);
            resize_plan.scale_into(src_bgra, dst_slice);
        }
        buffer
            .SetCurrentLength(byte_len_u32)
            .map_err(|e| MediaError::Recording(format!("SetCurrentLength failed: {e}")))?;

        let sample: IMFSample = MFCreateSample()
            .map_err(|e| MediaError::Recording(format!("MFCreateSample failed: {e}")))?;
        sample
            .AddBuffer(&buffer)
            .map_err(|e| MediaError::Recording(e.to_string()))?;
        sample
            .SetSampleTime(pts_hns)
            .map_err(|e| MediaError::Recording(e.to_string()))?;
        sample
            .SetSampleDuration(duration_hns)
            .map_err(|e| MediaError::Recording(e.to_string()))?;

        writer
            .WriteSample(stream_index, &sample)
            .map_err(|e| MediaError::Recording(format!("WriteSample failed: {e}")))?;
        Ok(())
    }

    /// Writes an RGBA frame into an `IMFSample` formatted as top-down RGB32 (BGRA, positive stride).
    unsafe fn write_rgba_sample(
        writer: &IMFSinkWriter,
        stream_index: u32,
        frame: &RgbaFrame,
        pts_hns: i64,
        duration_hns: i64,
    ) -> MediaResult<()> {
        let (byte_len, byte_len_u32) = checked_frame_byte_len(frame.width, frame.height)?;
        if frame.rgba.len() < byte_len {
            return Err(MediaError::Recording("RGBA frame buffer shorter than dimensions".to_string()));
        }
        let buffer: IMFMediaBuffer = MFCreateMemoryBuffer(byte_len_u32)
            .map_err(|e| MediaError::Recording(format!("MFCreateMemoryBuffer failed: {e}")))?;

        {
            let (dst_ptr, _lock) = lock_mf_buffer(&buffer, byte_len, "IMFMediaBuffer")?;
            for (idx, src_px) in frame.rgba[..byte_len].as_chunks::<4>().0.iter().enumerate() {
                let off = idx * 4;
                *dst_ptr.add(off) = src_px[2];
                *dst_ptr.add(off + 1) = src_px[1];
                *dst_ptr.add(off + 2) = src_px[0];
                *dst_ptr.add(off + 3) = 255;
            }
        }
        buffer
            .SetCurrentLength(byte_len_u32)
            .map_err(|e| MediaError::Recording(format!("SetCurrentLength failed: {e}")))?;

        let sample: IMFSample = MFCreateSample()
            .map_err(|e| MediaError::Recording(format!("MFCreateSample failed: {e}")))?;
        sample
            .AddBuffer(&buffer)
            .map_err(|e| MediaError::Recording(e.to_string()))?;
        sample
            .SetSampleTime(pts_hns)
            .map_err(|e| MediaError::Recording(e.to_string()))?;
        sample
            .SetSampleDuration(duration_hns)
            .map_err(|e| MediaError::Recording(e.to_string()))?;

        writer
            .WriteSample(stream_index, &sample)
            .map_err(|e| MediaError::Recording(format!("WriteSample failed: {e}")))?;
        Ok(())
    }

    /// Writes a raw RGBA byte slice directly into an `IMFSample` formatted as top-down RGB32.
    unsafe fn write_rgba_slice_sample(
        writer: &IMFSinkWriter,
        stream_index: u32,
        rgba: &[u8],
        width: u32,
        height: u32,
        pts_hns: i64,
        duration_hns: i64,
    ) -> MediaResult<()> {
        let (byte_len, byte_len_u32) = checked_frame_byte_len(width, height)?;
        if rgba.len() < byte_len {
            return Err(MediaError::Transcode("RGBA slice shorter than target frame".to_string()));
        }
        let buffer: IMFMediaBuffer = MFCreateMemoryBuffer(byte_len_u32)
            .map_err(|e| MediaError::Transcode(format!("MFCreateMemoryBuffer failed: {e}")))?;

        {
            let (dst_ptr, _lock) = lock_mf_buffer(&buffer, byte_len, "IMFMediaBuffer")?;
            for (idx, src_px) in rgba[..byte_len].as_chunks::<4>().0.iter().enumerate() {
                let off = idx * 4;
                *dst_ptr.add(off) = src_px[2];
                *dst_ptr.add(off + 1) = src_px[1];
                *dst_ptr.add(off + 2) = src_px[0];
                *dst_ptr.add(off + 3) = 255;
            }
        }
        buffer
            .SetCurrentLength(byte_len_u32)
            .map_err(|e| MediaError::Transcode(format!("SetCurrentLength failed: {e}")))?;

        let sample: IMFSample = MFCreateSample()
            .map_err(|e| MediaError::Transcode(format!("MFCreateSample failed: {e}")))?;
        sample
            .AddBuffer(&buffer)
            .map_err(|e| MediaError::Transcode(e.to_string()))?;
        sample
            .SetSampleTime(pts_hns)
            .map_err(|e| MediaError::Transcode(e.to_string()))?;
        sample
            .SetSampleDuration(duration_hns)
            .map_err(|e| MediaError::Transcode(e.to_string()))?;

        writer
            .WriteSample(stream_index, &sample)
            .map_err(|e| MediaError::Transcode(format!("WriteSample failed: {e}")))?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_loop(
        config: RecordingConfig,
        locked_display: Option<u32>,
        out_w: u32,
        out_h: u32,
        fps: u32,
        bitrate: u32,
        use_hevc: bool,
        output_path: PathBuf,
        stop_flag: Arc<AtomicBool>,
        paused_flag: Arc<AtomicBool>,
        mic_muted: Arc<AtomicBool>,
        recording_active: Arc<AtomicBool>,
        countdown_rem: Arc<AtomicU32>,
        elapsed_ms: Arc<AtomicU64>,
        mic_level_bits: Arc<AtomicU32>,
        system_level_bits: Arc<AtomicU32>,
        markers: Arc<Mutex<Vec<RecordingMarker>>>,
        init_tx: mpsc::SyncSender<()>,
    ) -> MediaResult<VideoProbeInfo> {
        let launch_instant = Instant::now();
        let _mf = MfSessionGuard::start()?;
        let loopback_cap = if config.record_system_audio {
            unsafe { WasapiPcmCapture::try_open(true, None) }
        } else {
            None
        };
        let mic_cap = if config.record_microphone {
            unsafe { WasapiPcmCapture::try_open(false, config.microphone_device_id.as_deref()) }
        } else {
            None
        };
        let wants_audio = loopback_cap.is_some() || mic_cap.is_some();

        let (writer, stream_index, audio_stream_idx) = unsafe {
            create_sink_writer(
                &output_path,
                out_w,
                out_h,
                fps,
                bitrate,
                use_hevc,
                wants_audio,
            )?
        };

        let _ = init_tx.send(());

        let countdown_secs = config.countdown_seconds.min(10);
        if countdown_secs > 0 {
            let total_cd = Duration::from_secs(u64::from(countdown_secs));
            while !stop_flag.load(Ordering::SeqCst) {
                let elapsed_cd = launch_instant.elapsed();
                if elapsed_cd >= total_cd {
                    break;
                }
                let rem_ms = total_cd.saturating_sub(elapsed_cd).as_millis() as u64;
                countdown_rem.store(rem_ms.div_ceil(1000).max(1) as u32, Ordering::Relaxed);
                if let Some(cap) = loopback_cap.as_ref() {
                    let _ = unsafe { cap.drain_pcm_bytes() };
                }
                if let Some(cap) = mic_cap.as_ref() {
                    let _ = unsafe { cap.drain_pcm_bytes() };
                }
                thread::sleep(Duration::from_millis(40));
            }
            if stop_flag.load(Ordering::SeqCst) {
                drop(loopback_cap);
                drop(mic_cap);
                drop(writer);
                let _ = fs::remove_file(&output_path);
                return Err(MediaError::Recording("已取消录屏".to_string()));
            }
        }

        // Discard any pre-recording audio packets buffered while SinkWriter / countdown ran.
        if let Some(cap) = loopback_cap.as_ref() {
            let _ = unsafe { cap.drain_pcm_bytes() };
        }
        if let Some(cap) = mic_cap.as_ref() {
            let _ = unsafe { cap.drain_pcm_bytes() };
        }

        countdown_rem.store(0, Ordering::Relaxed);
        recording_active.store(true, Ordering::SeqCst);

        let interval = Duration::from_millis((1000 / u64::from(fps.max(1))).max(16));
        let frame_dur_hns: i64 = 10_000_000 / i64::from(fps.max(1));
        let record_started = Instant::now();
        let mut paused_accum = Duration::ZERO;
        let mut pause_started: Option<Instant> = None;
        let mut active_ms: i64 = 0;
        let mut last_pts_ms: i64 = -1;
        let mut frames_written: u64 = 0;
        let mut audio_samples_written: u64 = 0;
        let mut audio_pts_hns: i64 = 0;
        let mut smooth_mic: f32 = 0.0;
        let mut smooth_sys: f32 = 0.0;
        let display_opt = locked_display.or_else(|| normalize_recording_display_id(config.display_id));
        let is_window_target = config.target_kind == RecordingTargetKind::Window
            && config.target_window_id.is_some();
        let draw_os_cursor = !config.hide_os_cursor_for_studio;
        let initial_rect = if is_window_target {
            config
                .target_window_id
                .and_then(get_window_bounds_by_id)
                .unwrap_or((0, 0, out_w, out_h))
        } else {
            resolve_capture_rect_physical(display_opt, config.is_region, config.region)
                .unwrap_or((0, 0, out_w, out_h))
        };
        let mut telemetry = TelemetryCollector::new(
            initial_rect,
            if is_window_target {
                config.target_window_id
            } else {
                None
            },
        );
        let mut fast_capturer = if is_window_target {
            None
        } else {
            resolve_capture_rect_physical(display_opt, config.is_region, config.region).and_then(
                |(ax, ay, cw, ch)| {
                    pinshot_platform::Win32FastScreenCapturer::new(
                        ax,
                        ay,
                        cw,
                        ch,
                        draw_os_cursor,
                    )
                    .ok()
                    .map(|cap| {
                        let plan = BgraResizePlan::new(cap.width(), cap.height(), out_w, out_h);
                        (cap, plan)
                    })
                },
            )
        };

        while !stop_flag.load(Ordering::SeqCst) {
            let tick = Instant::now();
            if paused_flag.load(Ordering::SeqCst) {
                if pause_started.is_none() {
                    pause_started = Some(Instant::now());
                }
                // Drain and discard WASAPI buffers during pause so audio stays synced on resume
                if let Some(cap) = loopback_cap.as_ref() {
                    let _ = unsafe { cap.drain_pcm_bytes() };
                }
                if let Some(cap) = mic_cap.as_ref() {
                    let _ = unsafe { cap.drain_pcm_bytes() };
                }
                smooth_mic = 0.0;
                smooth_sys = 0.0;
                mic_level_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);
                system_level_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);
                thread::sleep(Duration::from_millis(40));
                continue;
            }
            if let Some(ps) = pause_started.take() {
                paused_accum = paused_accum.saturating_add(ps.elapsed());
            }

            active_ms = if frames_written == 0 {
                0
            } else {
                let raw_ms = record_started
                    .elapsed()
                    .saturating_sub(paused_accum)
                    .as_millis() as i64;
                raw_ms.max(last_pts_ms + 1)
            };
            last_pts_ms = active_ms;
            elapsed_ms.store(active_ms as u64, Ordering::Relaxed);
            telemetry.sample(active_ms.max(0) as u64);

            let pts_hns = active_ms * 10_000;
            let mut wrote_fast = false;
            if let Some((cap, plan)) = fast_capturer.as_mut() {
                if let Ok(bgra) = cap.capture_bgra() {
                    unsafe {
                        write_bgra_sample(
                            &writer,
                            stream_index,
                            bgra,
                            out_w,
                            out_h,
                            plan,
                            pts_hns,
                            frame_dur_hns,
                        )?;
                    }
                    frames_written = frames_written.saturating_add(1);
                    wrote_fast = true;
                }
            }

            if !wrote_fast {
                let captured = if is_window_target {
                    if let Some(win_id) = config.target_window_id {
                        capture_window_by_id(win_id)
                    } else {
                        capture_display(display_opt).map(|(_, f)| f)
                    }
                } else if config.is_region
                    && config.region.width >= 16
                    && config.region.height >= 16
                {
                    capture_display_region(display_opt, config.region)
                } else {
                    capture_display(display_opt).map(|(_, f)| f)
                };

                if let Ok(raw) = captured {
                    let scaled = resize_rgba_cow(&raw, out_w, out_h);
                    unsafe {
                        write_rgba_sample(&writer, stream_index, scaled.as_ref(), pts_hns, frame_dur_hns)?;
                    }
                    frames_written = frames_written.saturating_add(1);
                }
            }

            if let Some(a_idx) = audio_stream_idx {
                let sys_pcm = loopback_cap
                    .as_ref()
                    .map(|c| unsafe { c.drain_pcm_bytes() })
                    .unwrap_or_default();
                let raw_mic_pcm = mic_cap
                    .as_ref()
                    .map(|c| unsafe { c.drain_pcm_bytes() })
                    .unwrap_or_default();
                let is_muted = mic_muted.load(Ordering::Relaxed);
                let mic_pcm = if is_muted { Vec::new() } else { raw_mic_pcm };

                let sys_rms = compute_pcm16_bytes_rms_level(&sys_pcm);
                let mic_rms = if is_muted {
                    0.0
                } else {
                    compute_pcm16_bytes_rms_level(&mic_pcm)
                };
                smooth_sys = smooth_sys * 0.35 + sys_rms * 0.65;
                smooth_mic = if is_muted {
                    0.0
                } else {
                    smooth_mic * 0.35 + mic_rms * 0.65
                };
                system_level_bits.store(smooth_sys.to_bits(), Ordering::Relaxed);
                mic_level_bits.store(smooth_mic.to_bits(), Ordering::Relaxed);

                let mixed = mix_pcm16_stereo_buffers(&sys_pcm, &mic_pcm);
                if !mixed.is_empty() {
                    let target_pts = audio_pts_hns.max((active_ms.saturating_sub(40)) * 10_000);
                    if let Ok(dur_hns) =
                        unsafe { write_pcm_audio_sample(&writer, a_idx, &mixed, target_pts) }
                    {
                        if dur_hns > 0 {
                            audio_pts_hns = target_pts + dur_hns;
                            audio_samples_written = audio_samples_written.saturating_add(1);
                        }
                    }
                }
            }

            let spent = tick.elapsed();
            if spent < interval {
                thread::sleep(interval - spent);
            }
        }

        drop(loopback_cap);
        drop(mic_cap);

        if frames_written == 0 {
            drop(writer);
            let _ = fs::remove_file(&output_path);
            return Err(MediaError::Recording("未录制到有效画面帧".to_string()));
        }

        // Prevent MF_E_SINK_NO_SAMPLES_PROCESSED (0xC00D4A44) on silent Windows desktops
        // where WASAPI loopback delivered 0 packets before Finalize().
        if let Some(a_idx) = audio_stream_idx {
            if audio_samples_written == 0 {
                let silent_pcm = vec![0u8; 1024 * (AUDIO_BLOCK_ALIGN as usize)];
                if unsafe { write_pcm_audio_sample(&writer, a_idx, &silent_pcm, 0) }.is_ok() {
                    audio_samples_written = 1;
                }
            }
        }

        unsafe {
            writer
                .Finalize()
                .map_err(|e| MediaError::Recording(format!("IMFSinkWriter::Finalize failed: {e}")))?;
        }

        let duration_ms = active_ms.max(0) as u64;
        telemetry.flush_to_disk(&output_path, out_w, out_h, duration_ms, fps, &markers);

        let size = fs::metadata(&output_path).map(|m| m.len()).unwrap_or(0);
        Ok(VideoProbeInfo {
            path: output_path,
            duration_ms,
            width: out_w,
            height: out_h,
            file_size_bytes: size,
            has_audio: audio_stream_idx.is_some() && audio_samples_written > 0,
        })
    }

    unsafe fn read_media_type_display_aperture(
        media_type: &IMFMediaType,
        coded_w: u32,
        coded_h: u32,
    ) -> (u32, u32, u32, u32) {
        let mut blob = [0u8; 32];
        for key in [&MF_MT_MINIMUM_DISPLAY_APERTURE, &MF_MT_GEOMETRIC_APERTURE] {
            let mut size = 0u32;
            if media_type
                .GetBlob(key, &mut blob, Some(std::ptr::from_mut(&mut size)))
                .is_ok()
            {
                let len = (size as usize).min(blob.len());
                if let Some(area) = parse_mf_video_area_blob(&blob[..len], coded_w, coded_h) {
                    return area;
                }
            }
        }
        (0, 0, coded_w, coded_h)
    }

    unsafe fn extract_video_format_from_media_type(
        media_type: &IMFMediaType,
        fallback_kind: DecodedPixelKind,
    ) -> MediaResult<DecodedVideoFormat> {
        let packed = media_type
            .GetUINT64(&MF_MT_FRAME_SIZE)
            .map_err(|e| MediaError::Probe(format!("GetUINT64 MF_MT_FRAME_SIZE failed: {e}")))?;
        let (raw_w, raw_h) = unpack_u32_pair(packed);
        let coded_width = raw_w.max(2);
        let coded_height = raw_h.max(2);
        let (offset_x, offset_y, width, height) =
            read_media_type_display_aperture(media_type, coded_width, coded_height);

        let kind = match media_type.GetGUID(&MF_MT_SUBTYPE).ok() {
            Some(g) if g == MFVideoFormat_RGB32 || g == MFVideoFormat_ARGB32 => {
                DecodedPixelKind::Rgb32
            }
            Some(g) if g == MFVideoFormat_NV12 => DecodedPixelKind::Nv12,
            Some(g) if g == MFVideoFormat_YUY2 => DecodedPixelKind::Yuy2,
            Some(g) if g == MFVideoFormat_IYUV => DecodedPixelKind::Iyuv,
            _ => fallback_kind,
        };

        let min_stride = compute_default_stride(coded_width, kind);
        let (stride_bytes, bottom_up) = match media_type.GetUINT32(&MF_MT_DEFAULT_STRIDE) {
            Ok(raw) => {
                let signed = raw as i32;
                let abs_stride = signed.unsigned_abs() as usize;
                let resolved = abs_stride.max(min_stride);
                (resolved, signed < 0 && kind == DecodedPixelKind::Rgb32)
            }
            Err(_) => (min_stride, false),
        };

        Ok(DecodedVideoFormat {
            coded_width,
            coded_height,
            offset_x,
            offset_y,
            width,
            height,
            stride_bytes,
            bottom_up,
            kind,
        })
    }

    unsafe fn try_negotiate_reader_subtypes(
        reader: &IMFSourceReader,
        candidates: &[(GUID, DecodedPixelKind)],
    ) -> Result<DecodedVideoFormat, String> {
        let mut last_err = String::from("no supported output subtype matched");
        for &(subtype, kind) in candidates {
            let media_type: IMFMediaType = match MFCreateMediaType() {
                Ok(mt) => mt,
                Err(e) => {
                    last_err = format!("MFCreateMediaType failed: {e}");
                    continue;
                }
            };
            if let Err(e) = media_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video) {
                last_err = e.to_string();
                continue;
            }
            if let Err(e) = media_type.SetGUID(&MF_MT_SUBTYPE, &subtype) {
                last_err = e.to_string();
                continue;
            }
            if let Err(e) = reader.SetCurrentMediaType(MF_FIRST_VIDEO_STREAM, None, &media_type) {
                last_err = format!("SetCurrentMediaType({kind:?}) failed: {e}");
                continue;
            }
            match reader
                .GetCurrentMediaType(MF_FIRST_VIDEO_STREAM)
                .map_err(|e| format!("GetCurrentMediaType({kind:?}) failed: {e}"))
                .and_then(|cur| {
                    extract_video_format_from_media_type(&cur, kind).map_err(|e| e.to_string())
                }) {
                Ok(fmt) => return Ok(fmt),
                Err(e) => last_err = e,
            }
        }
        Err(last_err)
    }

    unsafe fn create_reader_with_uint32_attr(
        wide_path: &[u16],
        attr_key: Option<&GUID>,
    ) -> Result<IMFSourceReader, String> {
        if let Some(key) = attr_key {
            let mut attrs_opt: Option<IMFAttributes> = None;
            MFCreateAttributes(&mut attrs_opt, 1)
                .map_err(|e| format!("MFCreateAttributes failed: {e}"))?;
            let attrs =
                attrs_opt.ok_or_else(|| "MFCreateAttributes returned None".to_string())?;
            let _ = attrs.SetUINT32(key, 1);
            MFCreateSourceReaderFromURL(PCWSTR(wide_path.as_ptr()), &attrs)
                .map_err(|e| format!("MFCreateSourceReaderFromURL failed: {e}"))
        } else {
            MFCreateSourceReaderFromURL(PCWSTR(wide_path.as_ptr()), None)
                .map_err(|e| format!("MFCreateSourceReaderFromURL(none) failed: {e}"))
        }
    }

    /// Creates a Windows Media Foundation `IMFSourceReader` with multi-tier format negotiation:
    /// - Tier 1: `MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING = 1` -> `RGB32` / `ARGB32`
    /// - Tier 2: `MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS = 1` (and pure software fallback `None`)
    ///   -> `NV12` / `YUY2` / `IYUV` / `RGB32`, decoded cleanly in pure Rust.
    unsafe fn create_video_reader(input_path: &Path) -> MediaResult<(IMFSourceReader, DecodedVideoFormat)> {
        let wide = path_to_wide_null(input_path);
        let mut errors: Vec<String> = Vec::new();

        // Tier 1: Enable MF Video Processing (Color Converter DSP) for RGB32 / ARGB32 without mixing flags.
        match create_reader_with_uint32_attr(&wide, Some(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING)) {
            Ok(reader) => {
                match try_negotiate_reader_subtypes(
                    &reader,
                    &[
                        (MFVideoFormat_RGB32, DecodedPixelKind::Rgb32),
                        (MFVideoFormat_ARGB32, DecodedPixelKind::Rgb32),
                    ],
                ) {
                    Ok(fmt) => return Ok((reader, fmt)),
                    Err(e) => errors.push(format!("tier1(video-processing): {e}")),
                }
            }
            Err(e) => errors.push(format!("tier1-open: {e}")),
        }

        // Tier 2: Native decoder output (NV12 / YUY2 / IYUV / RGB32) with hardware transforms, then software.
        let tier2_candidates = [
            (MFVideoFormat_NV12, DecodedPixelKind::Nv12),
            (MFVideoFormat_YUY2, DecodedPixelKind::Yuy2),
            (MFVideoFormat_IYUV, DecodedPixelKind::Iyuv),
            (MFVideoFormat_RGB32, DecodedPixelKind::Rgb32),
        ];
        for (label, attr) in [
            ("tier2(hw)", Some(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS)),
            ("tier2(sw)", None),
        ] {
            match create_reader_with_uint32_attr(&wide, attr) {
                Ok(reader) => match try_negotiate_reader_subtypes(&reader, &tier2_candidates) {
                    Ok(fmt) => return Ok((reader, fmt)),
                    Err(e) => errors.push(format!("{label}: {e}")),
                },
                Err(e) => errors.push(format!("{label}-open: {e}")),
            }
        }

        Err(MediaError::Probe(format!(
            "IMFSourceReader failed to negotiate any video format ({})",
            errors.join("; ")
        )))
    }

    unsafe fn refresh_video_format_if_changed(
        reader: &IMFSourceReader,
        flags: u32,
        fmt: &mut DecodedVideoFormat,
    ) {
        if (flags & MF_READERF_CURRENTMEDIATYPECHANGED_FLAG) == 0 {
            return;
        }
        let updated = reader
            .GetCurrentMediaType(MF_FIRST_VIDEO_STREAM)
            .ok()
            .and_then(|mt| extract_video_format_from_media_type(&mt, fmt.kind).ok());
        if let Some(next_fmt) = updated {
            *fmt = next_fmt;
        }
    }

    unsafe fn sample_to_rgba_frame(
        sample: &IMFSample,
        fmt: DecodedVideoFormat,
    ) -> MediaResult<RgbaFrame> {
        let buffer: IMFMediaBuffer = sample
            .ConvertToContiguousBuffer()
            .map_err(|e| MediaError::Probe(format!("ConvertToContiguousBuffer failed: {e}")))?;
        let mut ptr: *mut u8 = std::ptr::null_mut();
        let mut cur_len: u32 = 0;
        buffer
            .Lock(&mut ptr, None, Some(std::ptr::from_mut(&mut cur_len)))
            .map_err(|e| MediaError::Probe(format!("Lock failed: {e}")))?;

        let decoded = if ptr.is_null() || cur_len == 0 {
            Err(MediaError::Probe("empty locked video sample buffer".to_string()))
        } else {
            let src_slice = std::slice::from_raw_parts(ptr, cur_len as usize);
            decode_video_buffer_to_rgba(src_slice, fmt)
        };
        let _ = buffer.Unlock();
        decoded
    }

    /// O(1) MP4 metadata probe reading native stream dimensions & `MF_PD_DURATION` directly,
    /// falling back to a lightweight compressed-sample timestamp scan (zero RGB32 frame decoding).
    pub fn probe_video(input_path: &Path, file_size_bytes: u64) -> MediaResult<VideoProbeInfo> {
        let _mf = MfSessionGuard::start()?;
        let (w, h, duration_ms, has_audio) = unsafe {
            let wide = path_to_wide_null(input_path);
            let reader: IMFSourceReader =
                MFCreateSourceReaderFromURL(PCWSTR(wide.as_ptr()), None).map_err(|e| {
                    MediaError::Probe(format!("MFCreateSourceReaderFromURL failed: {e}"))
                })?;

            let native_type = reader
                .GetNativeMediaType(MF_FIRST_VIDEO_STREAM, 0)
                .map_err(|e| MediaError::Probe(format!("GetNativeMediaType failed: {e}")))?;
            let packed = native_type
                .GetUINT64(&MF_MT_FRAME_SIZE)
                .map_err(|e| MediaError::Probe(format!("GetUINT64 MF_MT_FRAME_SIZE failed: {e}")))?;
            let (raw_w, raw_h) = unpack_u32_pair(packed);
            let (_, _, vis_w, vis_h) =
                read_media_type_display_aperture(&native_type, raw_w.max(2), raw_h.max(2));
            let has_audio_stream = reader.GetNativeMediaType(MF_FIRST_AUDIO_STREAM, 0).is_ok();

            let mut dur_ms: u64 = reader
                .GetPresentationAttribute(MF_MEDIASOURCE_STREAM, &MF_PD_DURATION)
                .ok()
                .and_then(|pv| PropVariantToUInt64(&pv).ok())
                .map(|hns| hns / 10_000)
                .unwrap_or(0);

            if dur_ms == 0 {
                // Lightweight compressed-sample fallback (no RGB32 software decode)
                let mut last_ts_hns: i64 = 0;
                loop {
                    let mut flags: u32 = 0;
                    let mut ts: i64 = 0;
                    let mut sample: Option<IMFSample> = None;
                    if reader
                        .ReadSample(
                            MF_FIRST_VIDEO_STREAM,
                            0,
                            None,
                            Some(std::ptr::from_mut(&mut flags)),
                            Some(std::ptr::from_mut(&mut ts)),
                            Some(std::ptr::from_mut(&mut sample)),
                        )
                        .is_err()
                    {
                        break;
                    }
                    if ts > last_ts_hns {
                        last_ts_hns = ts;
                    }
                    if (flags & MF_READERF_ENDOFSTREAM_FLAG) != 0 {
                        break;
                    }
                }
                dur_ms = (last_ts_hns.max(0) / 10_000) as u64;
            }
            (vis_w.max(2), vis_h.max(2), dur_ms, has_audio_stream)
        };

        Ok(VideoProbeInfo {
            path: input_path.to_path_buf(),
            duration_ms,
            width: w,
            height: h,
            file_size_bytes,
            has_audio,
        })
    }

    fn scale_frame_to_max_width(frame: RgbaFrame, max_width: u32) -> RgbaFrame {
        if max_width > 0 && frame.width > max_width {
            let scale = f64::from(max_width) / f64::from(frame.width);
            let dst_h = ((f64::from(frame.height) * scale).round() as u32).max(2);
            resize_rgba_bilinear(&frame, max_width, dst_h)
        } else {
            frame
        }
    }

    /// Single-pass O(N) batch frame extractor for Windows MP4 -> GIF conversion.
    /// Opens `IMFSourceReader` ONCE instead of reopening for each timestamp.
    pub fn extract_frames_rgba_batch(
        input_path: &Path,
        timestamps_ms: &[u64],
        max_width: u32,
    ) -> MediaResult<Vec<RgbaFrame>> {
        if timestamps_ms.is_empty() {
            return Ok(Vec::new());
        }
        let _mf = MfSessionGuard::start()?;
        let (reader, mut fmt) = unsafe { create_video_reader(input_path)? };

        let mut sorted_targets: Vec<i64> = timestamps_ms
            .iter()
            .map(|&ms| (ms as i64) * 10_000)
            .collect();
        sorted_targets.sort_unstable();

        let mut out: Vec<RgbaFrame> = Vec::with_capacity(sorted_targets.len());
        let mut target_idx = 0usize;
        let mut last_sample: Option<(IMFSample, DecodedVideoFormat)> = None;

        unsafe {
            if let Some(&first_target) = sorted_targets.first() {
                if first_target > 2_000_000 {
                    let seek_hns = first_target.saturating_sub(20_000_000).max(0);
                    let seek_pos = PROPVARIANT::from(seek_hns);
                    let guid_null = GUID::zeroed();
                    let _ = reader.SetCurrentPosition(&guid_null, &seek_pos);
                }
            }

            while target_idx < sorted_targets.len() {
                let mut flags: u32 = 0;
                let mut ts: i64 = 0;
                let mut sample: Option<IMFSample> = None;
                reader
                    .ReadSample(
                        MF_FIRST_VIDEO_STREAM,
                        0,
                        None,
                        Some(std::ptr::from_mut(&mut flags)),
                        Some(std::ptr::from_mut(&mut ts)),
                        Some(std::ptr::from_mut(&mut sample)),
                    )
                    .map_err(|e| MediaError::Probe(format!("ReadSample batch failed: {e}")))?;

                refresh_video_format_if_changed(&reader, flags, &mut fmt);

                if let Some(smp) = sample {
                    if ts >= sorted_targets[target_idx] {
                        let decoded = sample_to_rgba_frame(&smp, fmt)?;
                        let resized = scale_frame_to_max_width(decoded, max_width);
                        while target_idx < sorted_targets.len() && ts >= sorted_targets[target_idx]
                        {
                            out.push(resized.clone());
                            target_idx += 1;
                        }
                    }
                    last_sample = Some((smp, fmt));
                }

                if (flags & MF_READERF_ENDOFSTREAM_FLAG) != 0 {
                    break;
                }
            }

            if target_idx < sorted_targets.len() {
                if let Some((smp, last_fmt)) = last_sample {
                    let decoded = sample_to_rgba_frame(&smp, last_fmt)?;
                    let resized = scale_frame_to_max_width(decoded, max_width);
                    while target_idx < sorted_targets.len() {
                        out.push(resized.clone());
                        target_idx += 1;
                    }
                }
            }
        }

        Ok(out)
    }

    pub fn extract_frame_rgba(
        input_path: &Path,
        timestamp_ms: u64,
        max_width: u32,
    ) -> MediaResult<RgbaFrame> {
        let mut batch = extract_frames_rgba_batch(input_path, &[timestamp_ms], max_width)?;
        batch
            .pop()
            .ok_or_else(|| MediaError::Probe("no video frames decoded from MP4".to_string()))
    }

    unsafe fn read_audio_pcm_format(media_type: &IMFMediaType) -> WasapiCaptureFormat {
        let is_float = media_type
            .GetGUID(&MF_MT_SUBTYPE)
            .ok()
            .is_some_and(|g| g == MFAudioFormat_Float);
        let channels = media_type
            .GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)
            .unwrap_or(AUDIO_CHANNELS)
            .clamp(1, 8) as u16;
        let sample_rate = media_type
            .GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)
            .unwrap_or(AUDIO_SAMPLE_RATE)
            .max(8_000);
        let default_bits = if is_float { 32 } else { AUDIO_BITS_PER_SAMPLE };
        let bits = media_type
            .GetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE)
            .unwrap_or(default_bits);
        let block_align = media_type
            .GetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT)
            .unwrap_or(u32::from(channels) * (bits / 8).max(1))
            .max(1) as u16;
        let encoding = if is_float && bits == 32 {
            WasapiSampleEncoding::IeeeFloat32
        } else {
            match bits {
                24 => WasapiSampleEncoding::PcmInt24,
                32 => WasapiSampleEncoding::PcmInt32,
                _ => WasapiSampleEncoding::PcmInt16,
            }
        };
        WasapiCaptureFormat {
            channels,
            sample_rate,
            block_align,
            encoding,
        }
    }

    unsafe fn configure_reader_audio_pcm(
        reader: &IMFSourceReader,
        audio_stream_idx: u32,
    ) -> Option<WasapiCaptureFormat> {
        // Request only MajorType + SubType so MF's inbox AAC/audio decoder outputs at the stream's
        // native sample rate and channel layout (resampled/downmixed to 48kHz PCM16 stereo in Rust).
        for subtype in [MFAudioFormat_PCM, MFAudioFormat_Float] {
            let Ok(out_type) = MFCreateMediaType() else {
                continue;
            };
            if out_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio).is_err() {
                continue;
            }
            if out_type.SetGUID(&MF_MT_SUBTYPE, &subtype).is_err() {
                continue;
            }
            if reader
                .SetCurrentMediaType(audio_stream_idx, None, &out_type)
                .is_ok()
            {
                if let Ok(cur) = reader.GetCurrentMediaType(audio_stream_idx) {
                    return Some(read_audio_pcm_format(&cur));
                }
            }
        }
        None
    }

    unsafe fn discover_reader_stream_indices(reader: &IMFSourceReader) -> (Option<u32>, Option<u32>) {
        let mut video_idx: Option<u32> = None;
        let mut audio_idx: Option<u32> = None;
        for idx in 0..16u32 {
            let Ok(mt) = reader.GetNativeMediaType(idx, 0) else {
                break;
            };
            if let Ok(major) = mt.GetGUID(&MF_MT_MAJOR_TYPE) {
                if major == MFMediaType_Video && video_idx.is_none() {
                    video_idx = Some(idx);
                } else if major == MFMediaType_Audio && audio_idx.is_none() {
                    audio_idx = Some(idx);
                }
            }
        }
        (video_idx, audio_idx)
    }

    unsafe fn sample_to_pcm16_stereo_48k(
        sample: &IMFSample,
        audio_fmt: WasapiCaptureFormat,
    ) -> Option<Vec<u8>> {
        let buffer: IMFMediaBuffer = sample.ConvertToContiguousBuffer().ok()?;
        let mut ptr: *mut u8 = std::ptr::null_mut();
        let mut cur_len: u32 = 0;
        buffer
            .Lock(&mut ptr, None, Some(std::ptr::from_mut(&mut cur_len)))
            .ok()?;
        let out = if ptr.is_null() || cur_len == 0 {
            None
        } else {
            let slice = std::slice::from_raw_parts(ptr, cur_len as usize);
            Some(convert_audio_to_pcm16_stereo_48k(slice, audio_fmt))
        };
        let _ = buffer.Unlock();
        out
    }

    unsafe fn read_video_stream_fps(reader: &IMFSourceReader, video_idx: u32) -> u32 {
        for mt in [
            reader.GetNativeMediaType(video_idx, 0).ok(),
            reader.GetCurrentMediaType(video_idx).ok(),
        ]
        .into_iter()
        .flatten()
        {
            if let Ok(packed) = mt.GetUINT64(&MF_MT_FRAME_RATE) {
                let num = (packed >> 32) as u32;
                let den = (packed & 0xFFFF_FFFF) as u32;
                if num > 0 && den > 0 {
                    let rounded = ((f64::from(num)) / (f64::from(den))).round() as u32;
                    if (1..=120).contains(&rounded) {
                        return rounded;
                    }
                }
            }
        }
        30
    }

    struct PartialMp4Cleanup<'a> {
        path: &'a Path,
        armed: bool,
    }

    impl Drop for PartialMp4Cleanup<'_> {
        fn drop(&mut self) {
            if self.armed {
                let _ = fs::remove_file(self.path);
            }
        }
    }

    /// Writes zeroed 48kHz stereo PCM silence chunks when an input audio sample's mapped
    /// presentation timestamp jumps ahead of `audio_cursor_hns` (e.g. silent desktop spans or
    /// initial muted-mic gaps), preserving exact A/V sync across trim and studio exports.
    unsafe fn pad_pcm_silence_gap(
        writer: &IMFSinkWriter,
        stream_index: u32,
        mut cursor_hns: i64,
        target_pts_hns: i64,
    ) -> i64 {
        const SILENCE_GAP_THRESHOLD_HNS: i64 = 250_000; // 25 ms
        const CHUNK_FRAMES: usize = (AUDIO_SAMPLE_RATE as usize) / 5; // 200 ms
        let gap_hns = target_pts_hns.saturating_sub(cursor_hns);
        if gap_hns <= SILENCE_GAP_THRESHOLD_HNS {
            return cursor_hns;
        }
        // Cap single-gap padding to 2 hours to prevent malformed timestamps from hanging export.
        let capped_target = cursor_hns.saturating_add(gap_hns.min(2 * 3600 * 10_000_000));
        let silent_chunk = vec![0u8; CHUNK_FRAMES * (AUDIO_BLOCK_ALIGN as usize)];
        while cursor_hns + SILENCE_GAP_THRESHOLD_HNS < capped_target {
            let rem_hns = capped_target.saturating_sub(cursor_hns);
            let rem_frames = ((rem_hns as u128 * u128::from(AUDIO_SAMPLE_RATE)) / 10_000_000)
                .clamp(1, CHUNK_FRAMES as u128) as usize;
            let byte_len = rem_frames * (AUDIO_BLOCK_ALIGN as usize);
            match write_pcm_audio_sample(
                writer,
                stream_index,
                &silent_chunk[..byte_len],
                cursor_hns,
            ) {
                Ok(dur) if dur > 0 => cursor_hns = cursor_hns.saturating_add(dur),
                _ => break,
            }
        }
        cursor_hns
    }

    pub fn transcode_mp4(
        input_path: &Path,
        output_path: &Path,
        target_w: u32,
        target_h: u32,
        bitrate: u32,
        use_hevc: bool,
    ) -> MediaResult<()> {
        let mut partial_guard = PartialMp4Cleanup {
            path: output_path,
            armed: true,
        };
        let _mf = MfSessionGuard::start()?;
        let (reader, mut fmt) = unsafe { create_video_reader(input_path)? };
        let (video_reader_idx_opt, audio_reader_idx_opt) =
            unsafe { discover_reader_stream_indices(&reader) };
        let video_reader_idx = video_reader_idx_opt.unwrap_or(0);
        let source_fps = unsafe { read_video_stream_fps(&reader, video_reader_idx) };

        let mut audio_reader_fmt = audio_reader_idx_opt
            .and_then(|a_idx| unsafe { configure_reader_audio_pcm(&reader, a_idx) });
        let audio_reader_idx = if audio_reader_fmt.is_some() {
            audio_reader_idx_opt
        } else {
            None
        };

        unsafe {
            let _ = reader.SetStreamSelection(MF_ALL_STREAMS, BOOL(0));
            let _ = reader.SetStreamSelection(video_reader_idx, BOOL(1));
            if let Some(a_idx) = audio_reader_idx {
                if reader.SetStreamSelection(a_idx, BOOL(1)).is_err() {
                    audio_reader_fmt = None;
                }
            }
        }
        let active_audio_reader_idx = if audio_reader_fmt.is_some() {
            audio_reader_idx
        } else {
            None
        };

        let (writer, stream_index, writer_audio_idx) = unsafe {
            create_sink_writer(
                output_path,
                target_w,
                target_h,
                source_fps,
                bitrate,
                use_hevc,
                active_audio_reader_idx.is_some(),
            )?
        };
        let frame_dur_hns: i64 = (10_000_000 / i64::from(source_fps.max(1))).max(1);
        let mut frames_written: u64 = 0;
        let mut audio_samples_written: u64 = 0;
        let mut last_video_pts: Option<i64> = None;
        let mut last_audio_pts: Option<i64> = None;
        let mut video_eos = false;
        let mut audio_eos = active_audio_reader_idx.is_none() || writer_audio_idx.is_none();

        unsafe {
            while !(video_eos && audio_eos) {
                let read_stream = match (video_eos, audio_eos, active_audio_reader_idx) {
                    (false, false, Some(_)) => MF_ANY_STREAM,
                    (false, true, _) => video_reader_idx,
                    (true, false, Some(a_idx)) => a_idx,
                    _ => break,
                };
                let mut actual_stream: u32 = if read_stream == MF_ANY_STREAM {
                    video_reader_idx
                } else {
                    read_stream
                };
                let mut flags: u32 = 0;
                let mut ts: i64 = 0;
                let mut sample: Option<IMFSample> = None;
                reader
                    .ReadSample(
                        read_stream,
                        0,
                        Some(std::ptr::from_mut(&mut actual_stream)),
                        Some(std::ptr::from_mut(&mut flags)),
                        Some(std::ptr::from_mut(&mut ts)),
                        Some(std::ptr::from_mut(&mut sample)),
                    )
                    .map_err(|e| MediaError::Transcode(format!("ReadSample failed: {e}")))?;

                if actual_stream == video_reader_idx || read_stream == video_reader_idx {
                    refresh_video_format_if_changed(&reader, flags, &mut fmt);
                    if let Some(smp) = sample {
                        let frame = sample_to_rgba_frame(&smp, fmt)?;
                        let scaled = resize_rgba_bilinear(&frame, target_w, target_h);
                        let next_pts = match last_video_pts {
                            Some(prev) => ts.max(prev.saturating_add(1)),
                            None => ts.max(0),
                        };
                        write_rgba_sample(&writer, stream_index, &scaled, next_pts, frame_dur_hns)?;
                        last_video_pts = Some(next_pts);
                        frames_written = frames_written.saturating_add(1);
                    }
                    if (flags & MF_READERF_ENDOFSTREAM_FLAG) != 0 {
                        video_eos = true;
                    }
                } else if Some(actual_stream) == active_audio_reader_idx {
                    if (flags & MF_READERF_CURRENTMEDIATYPECHANGED_FLAG) != 0 {
                        if let Ok(mt) = reader.GetCurrentMediaType(actual_stream) {
                            audio_reader_fmt = Some(read_audio_pcm_format(&mt));
                        }
                    }
                    if let (Some(smp), Some(a_out_idx), Some(a_fmt)) =
                        (sample, writer_audio_idx, audio_reader_fmt)
                    {
                        if let Some(pcm) = sample_to_pcm16_stereo_48k(&smp, a_fmt) {
                            if !pcm.is_empty() {
                                let next_pts = match last_audio_pts {
                                    Some(prev) => ts.max(prev.saturating_add(1)),
                                    None => ts.max(0),
                                };
                                if let Ok(dur_hns) =
                                    write_pcm_audio_sample(&writer, a_out_idx, &pcm, next_pts)
                                {
                                    if dur_hns > 0 {
                                        last_audio_pts = Some(next_pts.saturating_add(dur_hns));
                                        audio_samples_written =
                                            audio_samples_written.saturating_add(1);
                                    }
                                }
                            }
                        }
                    }
                    if (flags & MF_READERF_ENDOFSTREAM_FLAG) != 0 {
                        audio_eos = true;
                    }
                } else if (flags & MF_READERF_ENDOFSTREAM_FLAG) != 0 {
                    video_eos = true;
                    audio_eos = true;
                }
            }

            if frames_written == 0 {
                drop(writer);
                let _ = fs::remove_file(output_path);
                return Err(MediaError::Transcode(
                    "未能从源视频中解码有效画面帧".to_string(),
                ));
            }

            if let Some(a_out_idx) = writer_audio_idx {
                if audio_samples_written == 0 {
                    let silent_pcm = vec![0u8; 1024 * (AUDIO_BLOCK_ALIGN as usize)];
                    let _ = write_pcm_audio_sample(&writer, a_out_idx, &silent_pcm, 0);
                }
            }

            writer
                .Finalize()
                .map_err(|e| MediaError::Transcode(format!("Finalize failed: {e}")))?;
        }
        partial_guard.armed = false;
        Ok(())
    }

    pub fn trim_and_speed_mp4(
        input_path: &Path,
        output_path: &Path,
        start_sec: f64,
        end_sec: Option<f64>,
        speed_factor: f64,
    ) -> MediaResult<()> {
        let mut partial_guard = PartialMp4Cleanup {
            path: output_path,
            armed: true,
        };
        let _mf = MfSessionGuard::start()?;
        let (reader, mut fmt) = unsafe { create_video_reader(input_path)? };
        let (video_reader_idx_opt, audio_reader_idx_opt) =
            unsafe { discover_reader_stream_indices(&reader) };
        let video_reader_idx = video_reader_idx_opt.unwrap_or(0);
        let source_fps = unsafe { read_video_stream_fps(&reader, video_reader_idx) };

        let target_w = fmt.width.max(16) & !1;
        let target_h = fmt.height.max(16) & !1;
        let out_fps = ((f64::from(source_fps) * speed_factor).round() as u32).clamp(15, 60);
        let bitrate = if target_w >= 1920 || target_h >= 1080 {
            8_000_000
        } else {
            4_500_000
        };

        let mut audio_reader_fmt = audio_reader_idx_opt
            .and_then(|a_idx| unsafe { configure_reader_audio_pcm(&reader, a_idx) });
        let audio_reader_idx = if audio_reader_fmt.is_some() {
            audio_reader_idx_opt
        } else {
            None
        };

        unsafe {
            let _ = reader.SetStreamSelection(MF_ALL_STREAMS, BOOL(0));
            let _ = reader.SetStreamSelection(video_reader_idx, BOOL(1));
            if let Some(a_idx) = audio_reader_idx {
                if reader.SetStreamSelection(a_idx, BOOL(1)).is_err() {
                    audio_reader_fmt = None;
                }
            }
        }
        let active_audio_reader_idx = if audio_reader_fmt.is_some() {
            audio_reader_idx
        } else {
            None
        };

        let start_hns = (start_sec * 10_000_000.0).round() as i64;
        let end_hns = end_sec.map(|e| (e * 10_000_000.0).round() as i64);
        if start_hns > 5_000_000 {
            let seek_hns = start_hns.saturating_sub(5_000_000);
            unsafe {
                let seek_pos = PROPVARIANT::from(seek_hns);
                let guid_null = GUID::zeroed();
                let _ = reader.SetCurrentPosition(&guid_null, &seek_pos);
            }
        }

        let (writer, stream_index, writer_audio_idx) = unsafe {
            create_sink_writer(
                output_path,
                target_w,
                target_h,
                out_fps,
                bitrate,
                false,
                active_audio_reader_idx.is_some(),
            )?
        };
        let frame_dur_hns: i64 = (10_000_000 / i64::from(out_fps.max(1))).max(1);
        let min_step_hns: i64 = (frame_dur_hns / 2).max(1);
        let mut frames_written: u64 = 0;
        let mut audio_samples_written: u64 = 0;
        let mut last_video_pts: Option<i64> = None;
        let mut audio_cursor_hns: i64 = 0;
        let mut video_eos = false;
        let mut audio_eos = active_audio_reader_idx.is_none() || writer_audio_idx.is_none();

        unsafe {
            while !(video_eos && audio_eos) {
                let read_stream = match (video_eos, audio_eos, active_audio_reader_idx) {
                    (false, false, Some(_)) => MF_ANY_STREAM,
                    (false, true, _) => video_reader_idx,
                    (true, false, Some(a_idx)) => a_idx,
                    _ => break,
                };
                let mut actual_stream: u32 = if read_stream == MF_ANY_STREAM {
                    video_reader_idx
                } else {
                    read_stream
                };
                let mut flags: u32 = 0;
                let mut ts: i64 = 0;
                let mut sample: Option<IMFSample> = None;
                reader
                    .ReadSample(
                        read_stream,
                        0,
                        Some(std::ptr::from_mut(&mut actual_stream)),
                        Some(std::ptr::from_mut(&mut flags)),
                        Some(std::ptr::from_mut(&mut ts)),
                        Some(std::ptr::from_mut(&mut sample)),
                    )
                    .map_err(|e| MediaError::Transcode(format!("ReadSample failed: {e}")))?;

                if actual_stream == video_reader_idx || read_stream == video_reader_idx {
                    refresh_video_format_if_changed(&reader, flags, &mut fmt);
                    if let Some(smp) = sample {
                        if let Some(limit) = end_hns {
                            if ts > limit {
                                video_eos = true;
                                continue;
                            }
                        }
                        if ts >= start_hns {
                            let rel_hns = ts.saturating_sub(start_hns);
                            let scaled_pts = ((rel_hns as f64) / speed_factor).round() as i64;
                            let skip_dup = last_video_pts
                                .is_some_and(|prev| scaled_pts < prev.saturating_add(min_step_hns));
                            if !skip_dup {
                                let frame = sample_to_rgba_frame(&smp, fmt)?;
                                let scaled = resize_rgba_cow(&frame, target_w, target_h);
                                let next_pts = match last_video_pts {
                                    Some(prev) => scaled_pts.max(prev.saturating_add(1)),
                                    None => 0,
                                };
                                write_rgba_sample(
                                    &writer,
                                    stream_index,
                                    scaled.as_ref(),
                                    next_pts,
                                    frame_dur_hns,
                                )?;
                                last_video_pts = Some(next_pts);
                                frames_written = frames_written.saturating_add(1);
                            }
                        }
                    }
                    if (flags & MF_READERF_ENDOFSTREAM_FLAG) != 0 {
                        video_eos = true;
                    }
                } else if Some(actual_stream) == active_audio_reader_idx {
                    if (flags & MF_READERF_CURRENTMEDIATYPECHANGED_FLAG) != 0 {
                        if let Ok(mt) = reader.GetCurrentMediaType(actual_stream) {
                            audio_reader_fmt = Some(read_audio_pcm_format(&mt));
                        }
                    }
                    if let (Some(smp), Some(a_out_idx), Some(a_fmt)) =
                        (sample, writer_audio_idx, audio_reader_fmt)
                    {
                        if let Some(limit) = end_hns {
                            if ts > limit {
                                audio_eos = true;
                                continue;
                            }
                        }
                        if ts >= start_hns {
                            if let Some(pcm) = sample_to_pcm16_stereo_48k(&smp, a_fmt) {
                                let scaled_pcm =
                                    resample_pcm16_stereo_bytes_speed(&pcm, speed_factor);
                                if !scaled_pcm.is_empty() {
                                    let mapped_pts_hns =
                                        (((ts.saturating_sub(start_hns).max(0)) as f64)
                                            / speed_factor)
                                            .round() as i64;
                                    audio_cursor_hns = pad_pcm_silence_gap(
                                        &writer,
                                        a_out_idx,
                                        audio_cursor_hns,
                                        mapped_pts_hns,
                                    );
                                    if let Ok(dur_hns) = write_pcm_audio_sample(
                                        &writer,
                                        a_out_idx,
                                        &scaled_pcm,
                                        audio_cursor_hns,
                                    ) {
                                        if dur_hns > 0 {
                                            audio_cursor_hns =
                                                audio_cursor_hns.saturating_add(dur_hns);
                                            audio_samples_written =
                                                audio_samples_written.saturating_add(1);
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if (flags & MF_READERF_ENDOFSTREAM_FLAG) != 0 {
                        audio_eos = true;
                    }
                } else if (flags & MF_READERF_ENDOFSTREAM_FLAG) != 0 {
                    video_eos = true;
                    audio_eos = true;
                }
            }

            if frames_written == 0 {
                drop(writer);
                let _ = fs::remove_file(output_path);
                return Err(MediaError::Transcode(
                    "选定裁剪区间内没有可导出的视频帧，请调整起止时间后重试".to_string(),
                ));
            }

            if let Some(a_out_idx) = writer_audio_idx {
                if audio_samples_written == 0 {
                    let silent_pcm = vec![0u8; 1024 * (AUDIO_BLOCK_ALIGN as usize)];
                    let _ = write_pcm_audio_sample(&writer, a_out_idx, &silent_pcm, 0);
                }
            }

            writer
                .Finalize()
                .map_err(|e| MediaError::Transcode(format!("Finalize failed: {e}")))?;
        }
        partial_guard.armed = false;
        Ok(())
    }

    pub fn export_studio_mp4<F>(
        input_path: &Path,
        output_path: &Path,
        req: &StudioExportRequest,
        probe: &VideoProbeInfo,
        mapper: &TimelineMapper,
        progress_cb: &mut F,
    ) -> MediaResult<()>
    where
        F: FnMut(StudioExportProgress),
    {
        use pinshot_core::StudioAudioProcessor;

        let mut partial_guard = PartialMp4Cleanup {
            path: output_path,
            armed: true,
        };
        let _mf = MfSessionGuard::start()?;
        let (reader, mut fmt) = unsafe { create_video_reader(input_path)? };
        let (video_reader_idx_opt, audio_reader_idx_opt) =
            unsafe { discover_reader_stream_indices(&reader) };
        let video_reader_idx = video_reader_idx_opt.unwrap_or(0);

        let mut project = req.project.clone();
        if fmt.width >= 16 && fmt.height >= 16 {
            project.source_width = fmt.width;
            project.source_height = fmt.height;
        } else if probe.width >= 16 && probe.height >= 16 {
            project.source_width = probe.width;
            project.source_height = probe.height;
        }

        let compositor = StudioFrameCompositor::new(project, req.resolution, &req.overlay_stamps);
        let out_w = compositor.output_width();
        let out_h = compositor.output_height();
        let out_fps = req.fps.clamp(15, 60);
        let bitrate = match req.resolution {
            StudioExportResolution::Hd720p => 6_000_000,
            StudioExportResolution::Uhd4k => 28_000_000,
            _ => 12_000_000,
        };
        let use_hevc = req.format == StudioExportFormat::Mp4H265;
        let total_out_ms = mapper.total_output_ms().max(200);
        let est_total_frames = ((total_out_ms as f64) * f64::from(out_fps) / 1000.0)
            .ceil()
            .max(1.0) as u64;

        let wants_audio = !req.project.audio.muted && req.project.audio.gain > 0.001;
        let mut audio_reader_fmt = if wants_audio {
            audio_reader_idx_opt
                .and_then(|a_idx| unsafe { configure_reader_audio_pcm(&reader, a_idx) })
        } else {
            None
        };
        let audio_reader_idx = if audio_reader_fmt.is_some() {
            audio_reader_idx_opt
        } else {
            None
        };

        unsafe {
            let _ = reader.SetStreamSelection(MF_ALL_STREAMS, BOOL(0));
            let _ = reader.SetStreamSelection(video_reader_idx, BOOL(1));
            if let Some(a_idx) = audio_reader_idx {
                if reader.SetStreamSelection(a_idx, BOOL(1)).is_err() {
                    audio_reader_fmt = None;
                }
            }
        }
        let active_audio_reader_idx = if audio_reader_fmt.is_some() {
            audio_reader_idx
        } else {
            None
        };

        let (writer, stream_index, writer_audio_idx) = unsafe {
            create_sink_writer(
                output_path,
                out_w,
                out_h,
                out_fps,
                bitrate,
                use_hevc,
                active_audio_reader_idx.is_some(),
            )?
        };

        let mut audio_proc = StudioAudioProcessor::new(&req.project.audio, AUDIO_SAMPLE_RATE);
        let mut composite_buf = vec![0u8; (out_w as usize) * (out_h as usize) * 4];
        let frame_dur_hns: i64 = (10_000_000 / i64::from(out_fps.max(1))).max(1);
        let min_step_hns: i64 = (frame_dur_hns * 4 / 5).max(1);
        let mut frames_written: u64 = 0;
        let mut audio_samples_written: u64 = 0;
        let mut last_video_pts: Option<i64> = None;
        let mut audio_cursor_hns: i64 = 0;
        let mut video_eos = false;
        let mut audio_eos = active_audio_reader_idx.is_none() || writer_audio_idx.is_none();

        unsafe {
            while !(video_eos && audio_eos) {
                let read_stream = match (video_eos, audio_eos, active_audio_reader_idx) {
                    (false, false, Some(_)) => MF_ANY_STREAM,
                    (false, true, _) => video_reader_idx,
                    (true, false, Some(a_idx)) => a_idx,
                    _ => break,
                };
                let mut actual_stream: u32 = if read_stream == MF_ANY_STREAM {
                    video_reader_idx
                } else {
                    read_stream
                };
                let mut flags: u32 = 0;
                let mut ts: i64 = 0;
                let mut sample: Option<IMFSample> = None;
                reader
                    .ReadSample(
                        read_stream,
                        0,
                        Some(std::ptr::from_mut(&mut actual_stream)),
                        Some(std::ptr::from_mut(&mut flags)),
                        Some(std::ptr::from_mut(&mut ts)),
                        Some(std::ptr::from_mut(&mut sample)),
                    )
                    .map_err(|e| MediaError::Transcode(format!("ReadSample failed: {e}")))?;

                if actual_stream == video_reader_idx || read_stream == video_reader_idx {
                    refresh_video_format_if_changed(&reader, flags, &mut fmt);
                    if let Some(smp) = sample {
                        let src_ms = (ts.max(0) / 10_000) as u64;
                        if let Some((out_ms, _speed, _muted)) = mapper.source_to_output(src_ms) {
                            let target_pts = (out_ms as i64).saturating_mul(10_000);
                            let skip_dup = last_video_pts
                                .is_some_and(|prev| target_pts < prev.saturating_add(min_step_hns));
                            if !skip_dup {
                                let frame = sample_to_rgba_frame(&smp, fmt)?;
                                compositor.composite_frame_rgba(
                                    &frame.rgba,
                                    frame.width,
                                    frame.height,
                                    src_ms,
                                    &mut composite_buf,
                                );
                                let next_pts = match last_video_pts {
                                    Some(prev) => target_pts.max(prev.saturating_add(1)),
                                    None => 0,
                                };
                                write_rgba_slice_sample(
                                    &writer,
                                    stream_index,
                                    &composite_buf,
                                    out_w,
                                    out_h,
                                    next_pts,
                                    frame_dur_hns,
                                )?;
                                last_video_pts = Some(next_pts);
                                frames_written = frames_written.saturating_add(1);
                                if frames_written.is_multiple_of(5) {
                                    let pct = ((out_ms as f32 / (total_out_ms as f32)) * 96.0)
                                        .clamp(0.0, 96.0);
                                    progress_cb(StudioExportProgress {
                                        percent: pct,
                                        stage: "正在硬件渲染演播室视频".to_string(),
                                        current_frame: frames_written,
                                        total_frames: est_total_frames.max(frames_written),
                                    });
                                }
                            }
                        }
                    }
                    if (flags & MF_READERF_ENDOFSTREAM_FLAG) != 0 {
                        video_eos = true;
                    }
                } else if Some(actual_stream) == active_audio_reader_idx {
                    if (flags & MF_READERF_CURRENTMEDIATYPECHANGED_FLAG) != 0 {
                        if let Ok(mt) = reader.GetCurrentMediaType(actual_stream) {
                            audio_reader_fmt = Some(read_audio_pcm_format(&mt));
                        }
                    }
                    if let (Some(smp), Some(a_out_idx), Some(a_fmt)) =
                        (sample, writer_audio_idx, audio_reader_fmt)
                    {
                        let src_ms = (ts.max(0) / 10_000) as u64;
                        if let Some((out_ms, seg_speed, seg_muted)) =
                            mapper.source_to_output(src_ms)
                        {
                            if let Some(pcm) = sample_to_pcm16_stereo_48k(&smp, a_fmt) {
                                let mut scaled_pcm =
                                    resample_pcm16_stereo_bytes_speed(&pcm, seg_speed);
                                if !scaled_pcm.is_empty() {
                                    let mapped_pts_hns = (out_ms as i64).saturating_mul(10_000);
                                    audio_cursor_hns = pad_pcm_silence_gap(
                                        &writer,
                                        a_out_idx,
                                        audio_cursor_hns,
                                        mapped_pts_hns,
                                    );
                                    audio_proc.process_pcm16_stereo_bytes(
                                        &mut scaled_pcm,
                                        seg_muted,
                                    );
                                    if let Ok(dur_hns) = write_pcm_audio_sample(
                                        &writer,
                                        a_out_idx,
                                        &scaled_pcm,
                                        audio_cursor_hns,
                                    ) {
                                        if dur_hns > 0 {
                                            audio_cursor_hns =
                                                audio_cursor_hns.saturating_add(dur_hns);
                                            audio_samples_written =
                                                audio_samples_written.saturating_add(1);
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if (flags & MF_READERF_ENDOFSTREAM_FLAG) != 0 {
                        audio_eos = true;
                    }
                } else if (flags & MF_READERF_ENDOFSTREAM_FLAG) != 0 {
                    video_eos = true;
                    audio_eos = true;
                }
            }

            if frames_written == 0 {
                drop(writer);
                let _ = fs::remove_file(output_path);
                return Err(MediaError::Transcode(
                    "选定演播室时间轴内没有可导出的视频帧，请检查片段是否全部删除".to_string(),
                ));
            }

            if let Some(a_out_idx) = writer_audio_idx {
                if audio_samples_written == 0 {
                    let silent_pcm = vec![0u8; 1024 * (AUDIO_BLOCK_ALIGN as usize)];
                    let _ = write_pcm_audio_sample(&writer, a_out_idx, &silent_pcm, 0);
                }
            }

            progress_cb(StudioExportProgress {
                percent: 98.0,
                stage: "正在封装 MP4 文件".to_string(),
                current_frame: frames_written,
                total_frames: frames_written,
            });
            writer
                .Finalize()
                .map_err(|e| MediaError::Transcode(format!("Finalize failed: {e}")))?;
        }
        partial_guard.armed = false;

        progress_cb(StudioExportProgress {
            percent: 100.0,
            stage: "导出完成".to_string(),
            current_frame: frames_written,
            total_frames: frames_written,
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gif_source_duration_does_not_pad_short_clips() {
        assert_eq!(resolve_gif_source_duration_ms(2_000, 8), 2_000);
        assert_eq!(resolve_gif_source_duration_ms(15_000, 8), 15_000);
        assert_eq!(resolve_gif_source_duration_ms(0, 8), 8_000);
    }

    #[test]
    fn recording_display_id_zero_maps_to_none_for_true_primary_monitor() {
        assert_eq!(normalize_recording_display_id(0), None);
        assert_eq!(normalize_recording_display_id(2), Some(2));
    }

    #[test]
    fn pcm16_stereo_speed_resampler_scales_duration_and_preserves_channels() {
        // 100 stereo frames: L = +10000, R = -10000
        let mut src = Vec::with_capacity(200);
        for _ in 0..100 {
            src.push(10_000i16);
            src.push(-10_000i16);
        }
        let same = resample_pcm16_stereo_speed(&src, 1.0);
        assert_eq!(same.len(), 200);
        assert_eq!(same[0], 10_000);
        assert_eq!(same[1], -10_000);

        let fast2x = resample_pcm16_stereo_speed(&src, 2.0);
        assert_eq!(fast2x.len(), 100); // 50 stereo frames
        assert_eq!(fast2x[0], 10_000);
        assert_eq!(fast2x[1], -10_000);

        let fast4x = resample_pcm16_stereo_speed(&src, 4.0);
        assert_eq!(fast4x.len(), 50); // 25 stereo frames
        assert_eq!(fast4x[48], 10_000);
        assert_eq!(fast4x[49], -10_000);

        let bytes: Vec<u8> = src.iter().flat_map(|s| s.to_le_bytes()).collect();
        let bytes2x = resample_pcm16_stereo_bytes_speed(&bytes, 2.0);
        assert_eq!(bytes2x.len(), 200); // 50 stereo frames * 4 bytes
    }

    #[test]
    fn pcm16_stereo_mixer_sums_and_clamps_without_overflow() {
        let a = [20_000i16.to_le_bytes(), (-20_000i16).to_le_bytes()].concat();
        let b = [20_000i16.to_le_bytes(), (-20_000i16).to_le_bytes()].concat();
        let mixed = mix_pcm16_stereo_buffers(&a, &b);
        let chunks = mixed.as_chunks::<2>().0;
        assert_eq!(chunks.len(), 2);
        assert_eq!(i16::from_le_bytes(chunks[0]), i16::MAX);
        assert_eq!(i16::from_le_bytes(chunks[1]), i16::MIN);
    }

    #[test]
    fn pcm16_rms_level_handles_silence_midscale_and_fullscale() {
        assert_eq!(compute_pcm16_rms_level(&[]), 0.0);
        assert_eq!(compute_pcm16_rms_level(&[0i16; 32]), 0.0);
        let full = compute_pcm16_rms_level(&[i16::MAX; 16]);
        assert!((full - 1.0).abs() < 1e-4, "expected 1.0, got {full}");
        let mid = compute_pcm16_rms_level(&[16_384, -16_384, 16_384, -16_384]);
        assert!(mid > 0.45 && mid < 0.55, "expected ~0.5, got {mid}");

        let bytes = [16_384i16.to_le_bytes(), (-16_384i16).to_le_bytes()].concat();
        let byte_rms = compute_pcm16_bytes_rms_level(&bytes);
        assert!((byte_rms - mid).abs() < 1e-4);
    }

    #[test]
    fn decode_rgb32_handles_padded_stride_and_bottom_up_rows() {
        // 2x2 BGRA image with 12-byte padded stride (row_bytes = 8, 4 trailing pad bytes per row)
        // Stored bottom-up: row 0 in src = bottom (green, blue), row 1 in src = top (red, white)
        let mut src = vec![0u8; 12 * 2];
        // src row 0 (bottom): (0,1)=green BGRA [0,255,0,0], (1,1)=blue BGRA [255,0,0,0]
        src[0..8].copy_from_slice(&[0, 255, 0, 0, 255, 0, 0, 0]);
        // src row 1 (top): (0,0)=red BGRA [0,0,255,0], (1,0)=white BGRA [255,255,255,0]
        src[12..20].copy_from_slice(&[0, 0, 255, 0, 255, 255, 255, 0]);

        let frame = decode_rgb32_buffer_to_rgba(&src, 2, 2, 12, true).expect("decode RGB32");
        assert_eq!(frame.width, 2);
        assert_eq!(frame.height, 2);
        assert_eq!(&frame.rgba[0..4], &[255, 0, 0, 255]); // top-left red
        assert_eq!(&frame.rgba[4..8], &[255, 255, 255, 255]); // top-right white
        assert_eq!(&frame.rgba[8..12], &[0, 255, 0, 255]); // bottom-left green
        assert_eq!(&frame.rgba[12..16], &[0, 0, 255, 255]); // bottom-right blue

        // Compacted contiguous buffer falls back cleanly from reported padded stride 12 to 8
        let compact = [0, 0, 255, 0, 255, 255, 255, 0, 0, 255, 0, 0, 255, 0, 0, 0];
        let f_compact =
            decode_rgb32_buffer_to_rgba(&compact, 2, 2, 12, false).expect("compact RGB32");
        assert_eq!(&f_compact.rgba[0..4], &[255, 0, 0, 255]);
        assert_eq!(&f_compact.rgba[12..16], &[0, 0, 255, 255]);
    }

    #[test]
    fn decode_nv12_decodes_bt709_primaries_padded_stride_and_16row_alignment() {
        // Test pure black, white, red, green, blue via BT.709 limited-range NV12 with padded stride 8 for 2x2
        let cases: &[(u8, u8, u8, [u8; 3])] = &[
            (16, 128, 128, [0, 0, 0]),       // black
            (235, 128, 128, [255, 255, 255]), // white
            (63, 102, 240, [255, 0, 0]),     // red
            (173, 42, 26, [0, 255, 0]),      // green
            (32, 240, 118, [0, 0, 255]),     // blue
        ];
        for &(y_v, u_v, v_v, [er, eg, eb]) in cases {
            let stride = 8usize;
            let mut buf = vec![0u8; stride * 3]; // 2 Y rows + 1 UV row
            for row in 0..2 {
                buf[row * stride] = y_v;
                buf[row * stride + 1] = y_v;
            }
            buf[2 * stride] = u_v;
            buf[2 * stride + 1] = v_v;

            let frame = decode_nv12_buffer_to_rgba(&buf, 2, 2, stride).expect("decode NV12");
            let px = &frame.rgba[0..4];
            assert!((i32::from(px[0]) - i32::from(er)).abs() <= 3, "R mismatch: {px:?}");
            assert!((i32::from(px[1]) - i32::from(eg)).abs() <= 3, "G mismatch: {px:?}");
            assert!((i32::from(px[2]) - i32::from(eb)).abs() <= 3, "B mismatch: {px:?}");
            assert_eq!(px[3], 255);
        }

        // Verify 16-row macroblock surface alignment (e.g. 2x4 frame inside 2x16 NV12 surface)
        let stride = 4usize;
        let mut aligned_buf = vec![16u8; stride * 24]; // 16 Y rows + 8 UV rows
        for row in 0..4 {
            aligned_buf[row * stride] = 63;
            aligned_buf[row * stride + 1] = 63;
        }
        // Put red UV starting at row 16 (not row 4)
        for uv_row in 0..2 {
            let off = (16 + uv_row) * stride;
            aligned_buf[off] = 102;
            aligned_buf[off + 1] = 240;
        }
        let aligned_frame =
            decode_nv12_buffer_to_rgba(&aligned_buf, 2, 4, stride).expect("16-row aligned NV12");
        assert!(aligned_frame.rgba[0] >= 250 && aligned_frame.rgba[1] <= 5 && aligned_frame.rgba[2] <= 5);
    }

    #[test]
    fn decode_yuy2_and_iyuv_buffers_convert_to_accurate_rgba() {
        // YUY2 2x2: pixel 0 = white (Y=235,U=128,V=128), pixel 1 = black (Y=16,U=128,V=128), padded stride=8
        let mut yuy2 = vec![0u8; 8 * 2];
        for row in 0..2 {
            yuy2[row * 8..row * 8 + 4].copy_from_slice(&[235, 128, 16, 128]);
        }
        let f_yuy2 = decode_yuy2_buffer_to_rgba(&yuy2, 2, 2, 8).expect("decode YUY2");
        assert_eq!(&f_yuy2.rgba[0..4], &[255, 255, 255, 255]);
        assert_eq!(&f_yuy2.rgba[4..8], &[0, 0, 0, 255]);
        assert_eq!(&f_yuy2.rgba[8..12], &[255, 255, 255, 255]);
        assert_eq!(&f_yuy2.rgba[12..16], &[0, 0, 0, 255]);

        // IYUV 2x2 planar blue (Y=32, U=240, V=118) with padded stride=4 (uv_stride=2)
        let mut iyuv = vec![0u8; 4 * 2 + 2 + 2];
        iyuv[0] = 32;
        iyuv[1] = 32;
        iyuv[4] = 32;
        iyuv[5] = 32;
        iyuv[8] = 240; // U plane
        iyuv[10] = 118; // V plane
        let f_iyuv = decode_iyuv_buffer_to_rgba(&iyuv, 2, 2, 4).expect("decode IYUV");
        assert!(f_iyuv.rgba[0] <= 5 && f_iyuv.rgba[1] <= 5 && f_iyuv.rgba[2] >= 250);
        assert_eq!(f_iyuv.rgba[3], 255);
    }

    #[test]
    fn transcode_source_dims_preserve_small_and_portrait_regions() {
        assert_eq!(resolve_transcode_source_dims(400, 800), (400, 800));
        assert_eq!(resolve_transcode_source_dims(600, 400), (600, 400));
        assert_eq!(resolve_transcode_source_dims(0, 0), (1280, 720));

        let portrait_spec =
            crate::presets::compute_transcode_spec(400, 800, VideoTranscodeProfile::Compact720pH264);
        assert_eq!(portrait_spec.width, 400);
        assert_eq!(portrait_spec.height, 800);

        let region_spec =
            crate::presets::compute_transcode_spec(600, 400, VideoTranscodeProfile::Balanced1080pH264);
        assert_eq!(region_spec.width, 600);
        assert_eq!(region_spec.height, 400);
    }

    #[test]
    fn effective_gif_fps_tracks_real_elapsed_and_60frame_cap() {
        // 15s clip capped to 60 frames at requested 10fps -> effective 4fps (true 1.0x speed)
        assert_eq!(compute_effective_gif_fps(60, 15_000, 10), 4);
        // 3s clip with 30 frames at requested 10fps -> stays 10fps
        assert_eq!(compute_effective_gif_fps(30, 3_000, 10), 10);
        // Slow 4K region capture: 24 frames over 6 seconds at requested 15fps -> 4fps
        assert_eq!(compute_effective_gif_fps(24, 6_000, 15), 4);
        // Single-frame edge case returns requested fps
        assert_eq!(compute_effective_gif_fps(1, 500, 12), 12);
    }

    #[test]
    fn mf_video_area_blob_and_1088p_nv12_crop_to_clean_1080p() {
        // Build a 16-byte MFVideoArea blob for Offset=(0, 0), Area=(1920, 1080) inside 1920x1088
        let mut blob = [0u8; 16];
        blob[8..12].copy_from_slice(&1920i32.to_le_bytes());
        blob[12..16].copy_from_slice(&1080i32.to_le_bytes());
        assert_eq!(
            parse_mf_video_area_blob(&blob, 1920, 1088),
            Some((0, 0, 1920, 1080))
        );
        // Out-of-bounds aperture is rejected cleanly
        assert_eq!(parse_mf_video_area_blob(&blob, 1280, 720), None);

        // Simulate 4x1088 coded NV12 surface with 4x1080 visible aperture:
        // rows 0..1080 = pure white (Y=235, UV=128,128); rows 1080..1088 = garbage green (Y=0, UV=0,0)
        let coded_w = 4u32;
        let coded_h = 1088u32;
        let vis_h = 1080u32;
        let stride = 4usize;
        let mut nv12 = vec![0u8; stride * (coded_h as usize + (coded_h as usize) / 2)];
        // Fill visible Y rows 0..1080 with white (235), bottom padding rows 1080..1088 stay 0 (green)
        for y in 0..(vis_h as usize) {
            nv12[y * stride..y * stride + stride].fill(235);
        }
        // Fill UV plane (starts at row 1088): visible UV rows 0..540 = neutral 128, pad UV rows 540..544 = 0
        let uv_off = stride * (coded_h as usize);
        for uv_y in 0..(vis_h as usize / 2) {
            nv12[uv_off + uv_y * stride..uv_off + (uv_y + 1) * stride].fill(128);
        }

        let fmt = DecodedVideoFormat {
            coded_width: coded_w,
            coded_height: coded_h,
            offset_x: 0,
            offset_y: 0,
            width: coded_w,
            height: vis_h,
            stride_bytes: stride,
            bottom_up: false,
            kind: DecodedPixelKind::Nv12,
        };
        let frame = decode_video_buffer_to_rgba(&nv12, fmt).expect("cropped 1080p NV12");
        assert_eq!(frame.width, 4);
        assert_eq!(frame.height, 1080);
        let last_row_off = (1079 * 4) * 4;
        assert_eq!(&frame.rgba[last_row_off..last_row_off + 4], &[255, 255, 255, 255]);
    }

    #[test]
    fn wasapi_audio_converter_handles_44k_float_stereo_51_surround_and_48k_pcm16() {
        // 1) 48kHz PCM16 stereo identity fast-path
        let pcm48 = [12_000i16.to_le_bytes(), (-12_000i16).to_le_bytes()].concat();
        let out_id = convert_audio_to_pcm16_stereo_48k(
            &pcm48,
            WasapiCaptureFormat {
                channels: 2,
                sample_rate: 48_000,
                block_align: 4,
                encoding: WasapiSampleEncoding::PcmInt16,
            },
        );
        assert_eq!(out_id, pcm48);

        // 2) 44.1kHz IEEE float32 stereo (441 frames = 10ms -> resamples to 480 frames at 48kHz)
        let mut f44 = Vec::with_capacity(441 * 8);
        for _ in 0..441 {
            f44.extend_from_slice(&0.5_f32.to_le_bytes());
            f44.extend_from_slice(&(-0.5_f32).to_le_bytes());
        }
        let out48 = convert_audio_to_pcm16_stereo_48k(
            &f44,
            WasapiCaptureFormat {
                channels: 2,
                sample_rate: 44_100,
                block_align: 8,
                encoding: WasapiSampleEncoding::IeeeFloat32,
            },
        );
        assert_eq!(out48.len(), 480 * 4);
        let first_l = i16::from_le_bytes([out48[0], out48[1]]);
        let first_r = i16::from_le_bytes([out48[2], out48[3]]);
        assert!((first_l - 16_384).abs() <= 4, "L={first_l}");
        assert!((first_r + 16_384).abs() <= 4, "R={first_r}");

        // 3) 48kHz IEEE float32 5.1 surround (FL=0.25, FR=0.0, FC=0.5, LFE=0.0, BL=0.2, BR=0.4)
        let mut f51 = Vec::with_capacity(24);
        for sample in [0.25_f32, 0.0, 0.5, 0.0, 0.2, 0.4] {
            f51.extend_from_slice(&sample.to_le_bytes());
        }
        let out51 = convert_audio_to_pcm16_stereo_48k(
            &f51,
            WasapiCaptureFormat {
                channels: 6,
                sample_rate: 48_000,
                block_align: 24,
                encoding: WasapiSampleEncoding::IeeeFloat32,
            },
        );
        assert_eq!(out51.len(), 4);
        let l51 = i16::from_le_bytes([out51[0], out51[1]]);
        let r51 = i16::from_le_bytes([out51[2], out51[3]]);
        // Expected L ≈ 0.25 + 0.7071*0.5 + 0.5*0.2 = 0.70355 -> ~23053
        // Expected R ≈ 0.0  + 0.7071*0.5 + 0.5*0.4 = 0.55355 -> ~18138
        assert!((l51 - 23_053).abs() <= 30, "L51={l51}");
        assert!((r51 - 18_138).abs() <= 30, "R51={r51}");
    }
}
