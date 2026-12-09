use crate::presets::{
    compute_gif_sample_timestamps_ms, compute_gif_segment_timestamps_ms, compute_transcode_spec,
    resize_rgba_bilinear, resolve_recording_spec,
};
use pinshot_core::gif_encoder::encode_gif89a;
use pinshot_core::types::{
    AudioInputDeviceInfo, GifRecordingConfig, RecordingConfig, RectArea, VideoTranscodeProfile,
};
use pinshot_platform::{capture_display, capture_display_region, RgbaFrame};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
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

/// Enumerates real OS audio input devices (Windows WASAPI / macOS AVFoundation / Linux empty fallback).
pub fn list_audio_input_devices_native() -> Vec<AudioInputDeviceInfo> {
    #[cfg(target_os = "windows")]
    {
        windows_impl::list_audio_input_devices()
    }
    #[cfg(target_os = "macos")]
    {
        macos_impl::list_audio_input_devices()
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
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

pub struct ActiveVideoRecorder {
    stop_flag: Arc<AtomicBool>,
    paused_flag: Arc<AtomicBool>,
    mic_muted: Arc<AtomicBool>,
    elapsed_ms: Arc<AtomicU64>,
    mic_level_bits: Arc<AtomicU32>,
    system_level_bits: Arc<AtomicU32>,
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
    }
}

pub type GifWorkerOutput = (PathBuf, u32, u32, u32);
type GifWorkerHandle = JoinHandle<MediaResult<GifWorkerOutput>>;

pub struct ActiveGifRecorder {
    stop_flag: Arc<AtomicBool>,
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

    pub fn stop(mut self) -> MediaResult<GifWorkerOutput> {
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

/// Starts a zero-FFmpeg OS-native hardware MP4 screen recording (fullscreen or cropped region).
pub fn start_native_video_recording(
    config: RecordingConfig,
    output_path: PathBuf,
) -> MediaResult<ActiveVideoRecorder> {
    if let Some(parent) = output_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| MediaError::Recording(format!("create recording dir failed: {e}")))?;
    }

    let display_opt = normalize_recording_display_id(config.display_id);
    let probe_frame = if config.is_region && config.region.width >= 16 && config.region.height >= 16 {
        capture_display_region(display_opt, config.region)
            .map_err(|e| MediaError::Recording(e.to_string()))?
    } else {
        capture_display(display_opt)
            .map_err(|e| MediaError::Recording(e.to_string()))?
            .1
    };

    let spec = resolve_recording_spec(
        probe_frame.width,
        probe_frame.height,
        config.quality_preset,
        config.codec_preset,
        config.frame_rate,
    );

    let stop_flag = Arc::new(AtomicBool::new(false));
    let paused_flag = Arc::new(AtomicBool::new(false));
    let mic_muted = Arc::new(AtomicBool::new(!config.record_microphone));
    let elapsed_ms = Arc::new(AtomicU64::new(0));
    let mic_level_bits = Arc::new(AtomicU32::new(0.0_f32.to_bits()));
    let system_level_bits = Arc::new(AtomicU32::new(0.0_f32.to_bits()));

    let stop_c = Arc::clone(&stop_flag);
    let paused_c = Arc::clone(&paused_flag);
    let muted_c = Arc::clone(&mic_muted);
    let elapsed_c = Arc::clone(&elapsed_ms);
    let mic_lvl_c = Arc::clone(&mic_level_bits);
    let sys_lvl_c = Arc::clone(&system_level_bits);
    let out_c = output_path.clone();

    let handle = thread::spawn(move || {
        run_native_recording_loop(
            config,
            spec.width,
            spec.height,
            spec.fps,
            spec.bitrate,
            spec.use_hevc,
            out_c,
            stop_c,
            paused_c,
            muted_c,
            elapsed_c,
            mic_lvl_c,
            sys_lvl_c,
        )
    });

    Ok(ActiveVideoRecorder {
        stop_flag,
        paused_flag,
        mic_muted,
        elapsed_ms,
        mic_level_bits,
        system_level_bits,
        output_path,
        width: spec.width,
        height: spec.height,
        handle: Some(handle),
    })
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

    let stop_flag = Arc::new(AtomicBool::new(false));
    let frame_count = Arc::new(AtomicU32::new(0));
    let elapsed_ms = Arc::new(AtomicU64::new(0));

    let stop_c = Arc::clone(&stop_flag);
    let count_c = Arc::clone(&frame_count);
    let elapsed_c = Arc::clone(&elapsed_ms);
    let out_c = output_path.clone();

    let handle = thread::spawn(move || {
        let safe_fps = config.fps.clamp(4, 20);
        let interval = Duration::from_millis((1000 / u64::from(safe_fps)).max(40));
        let max_ms = u64::from(config.max_duration_sec.clamp(2, 60)) * 1000;
        let max_w = config.max_width_px.clamp(240, 1280);
        let started = Instant::now();

        let mut frames: Vec<RgbaFrame> = Vec::new();
        let mut target_w: u32 = 0;
        let mut target_h: u32 = 0;

        while !stop_c.load(Ordering::SeqCst) {
            let tick = Instant::now();
            let now_ms = started.elapsed().as_millis() as u64;
            elapsed_c.store(now_ms, Ordering::Relaxed);
            if now_ms >= max_ms || frames.len() >= 180 {
                break;
            }

            if let Ok(raw) = capture_display_region(display_id, region) {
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
                frames.push(scaled);
                count_c.store(frames.len() as u32, Ordering::Relaxed);
            }

            let spent = tick.elapsed();
            if spent < interval {
                thread::sleep(interval - spent);
            }
        }

        if frames.is_empty() {
            return Err(MediaError::Gif("未能捕获到有效的 GIF 画面帧".to_string()));
        }

        let refs: Vec<&[u8]> = frames.iter().map(|f| f.rgba.as_slice()).collect();
        let gif_bytes = encode_gif89a(&refs, target_w as u16, target_h as u16, safe_fps)
            .map_err(MediaError::Gif)?;
        fs::write(&out_c, &gif_bytes)
            .map_err(|e| MediaError::Gif(format!("write GIF failed: {e}")))?;

        Ok((out_c, target_w, target_h, frames.len() as u32))
    });

    Ok(ActiveGifRecorder {
        stop_flag,
        frame_count,
        elapsed_ms,
        output_path,
        handle: Some(handle),
    })
}

#[allow(clippy::too_many_arguments)]
fn run_native_recording_loop(
    config: RecordingConfig,
    out_w: u32,
    out_h: u32,
    fps: u32,
    bitrate: u32,
    use_hevc: bool,
    output_path: PathBuf,
    stop_flag: Arc<AtomicBool>,
    paused_flag: Arc<AtomicBool>,
    mic_muted: Arc<AtomicBool>,
    elapsed_ms: Arc<AtomicU64>,
    mic_level_bits: Arc<AtomicU32>,
    system_level_bits: Arc<AtomicU32>,
) -> MediaResult<VideoProbeInfo> {
    #[cfg(target_os = "macos")]
    {
        macos_impl::record_loop(
            config,
            out_w,
            out_h,
            fps,
            bitrate,
            use_hevc,
            output_path,
            stop_flag,
            paused_flag,
            mic_muted,
            elapsed_ms,
            mic_level_bits,
            system_level_bits,
        )
    }
    #[cfg(target_os = "windows")]
    {
        windows_impl::record_loop(
            config,
            out_w,
            out_h,
            fps,
            bitrate,
            use_hevc,
            output_path,
            stop_flag,
            paused_flag,
            mic_muted,
            elapsed_ms,
            mic_level_bits,
            system_level_bits,
        )
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = (
            config,
            out_w,
            out_h,
            fps,
            bitrate,
            use_hevc,
            output_path,
            stop_flag,
            paused_flag,
            mic_muted,
            elapsed_ms,
            mic_level_bits,
            system_level_bits,
        );
        Err(MediaError::Recording(
            "Linux 原生录屏需安装可选 FFmpeg 插件，当前 Windows (Media Foundation) 与 macOS (AVFoundation) 已原生开箱支持".to_string(),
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
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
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
    let spec = compute_transcode_spec(probe.width.max(1280), probe.height.max(720), profile);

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
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = (spec, output_path);
        Err(MediaError::Transcode(
            "Linux 平台请安装可选 FFmpeg 插件进行硬件转码".to_string(),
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
        for &ts in timestamps {
            if let Ok(frame) = extract_cover_rgba_native(input_path, ts, max_width) {
                collected.push(frame);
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

    let refs: Vec<&[u8]> = frames.iter().map(|f| f.rgba.as_slice()).collect();
    let gif_bytes = encode_gif89a(&refs, target_w as u16, target_h as u16, fps.clamp(4, 15))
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
    pub width: u32,
    pub height: u32,
    pub stride_bytes: usize,
    pub bottom_up: bool,
    pub kind: DecodedPixelKind,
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

/// Converts a contiguous NV12 (YUV 4:2:0 semi-planar: Y plane + interleaved UV plane) buffer into
/// an `RgbaFrame` using BT.709 limited-range conversion. Handles both padded/compacted strides
/// and 16-row hardware macroblock surface alignment (e.g., 1080p stored in 1088-row surfaces).
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn decode_nv12_buffer_to_rgba(
    src: &[u8],
    width: u32,
    height: u32,
    stride_bytes: usize,
) -> MediaResult<RgbaFrame> {
    if width == 0 || height == 0 {
        return Err(MediaError::Probe("invalid NV12 video frame dimensions".to_string()));
    }
    let w = width as usize;
    let h = height as usize;
    let total_bytes = w
        .checked_mul(h)
        .and_then(|px| px.checked_mul(4))
        .ok_or_else(|| MediaError::Probe("NV12 output byte length overflow".to_string()))?;
    let stride = resolve_contiguous_stride(
        src.len(),
        width,
        height,
        stride_bytes,
        DecodedPixelKind::Nv12,
    );
    let y_plane_min = stride.saturating_mul(h);
    if src.len() < y_plane_min {
        return Err(MediaError::Probe("NV12 sample buffer smaller than Y plane".to_string()));
    }

    let aligned_h = h.div_ceil(16).saturating_mul(16);
    let aligned_total = stride.saturating_mul(aligned_h.saturating_add(aligned_h / 2));
    let uv_plane_offset = if aligned_h > h && src.len() >= aligned_total {
        stride.saturating_mul(aligned_h)
    } else {
        y_plane_min
    };

    let mut rgba = vec![0u8; total_bytes];
    for y in 0..h {
        let y_row_off = y.saturating_mul(stride);
        let uv_row_off = uv_plane_offset.saturating_add((y / 2).saturating_mul(stride));
        let dst_row_off = y.saturating_mul(w).saturating_mul(4);
        for x in 0..w {
            let y_val = src.get(y_row_off + x).copied().unwrap_or(16);
            let uv_idx = uv_row_off + (x & !1);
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
    RgbaFrame::new(width, height, rgba).map_err(|e| MediaError::Probe(e.to_string()))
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

/// Converts a planar IYUV / I420 (YUV 4:2:0: Y plane + U plane + V plane) buffer into an `RgbaFrame`.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn decode_iyuv_buffer_to_rgba(
    src: &[u8],
    width: u32,
    height: u32,
    stride_bytes: usize,
) -> MediaResult<RgbaFrame> {
    if width == 0 || height == 0 {
        return Err(MediaError::Probe("invalid IYUV video frame dimensions".to_string()));
    }
    let w = width as usize;
    let h = height as usize;
    let total_bytes = w
        .checked_mul(h)
        .and_then(|px| px.checked_mul(4))
        .ok_or_else(|| MediaError::Probe("IYUV output byte length overflow".to_string()))?;
    let stride = resolve_contiguous_stride(
        src.len(),
        width,
        height,
        stride_bytes,
        DecodedPixelKind::Iyuv,
    );
    let uv_stride = stride.div_ceil(2);
    let y_plane_min = stride.saturating_mul(h);
    if src.len() < y_plane_min {
        return Err(MediaError::Probe("IYUV sample buffer smaller than Y plane".to_string()));
    }

    let aligned_h = h.div_ceil(16).saturating_mul(16);
    let aligned_uv_h = aligned_h / 2;
    let aligned_total = stride
        .saturating_mul(aligned_h)
        .saturating_add(uv_stride.saturating_mul(aligned_uv_h).saturating_mul(2));
    let (u_plane_offset, uv_plane_len) = if aligned_h > h && src.len() >= aligned_total {
        (
            stride.saturating_mul(aligned_h),
            uv_stride.saturating_mul(aligned_uv_h),
        )
    } else {
        (y_plane_min, uv_stride.saturating_mul(h.div_ceil(2)))
    };
    let v_plane_offset = u_plane_offset.saturating_add(uv_plane_len);

    let mut rgba = vec![0u8; total_bytes];
    for y in 0..h {
        let y_row_off = y.saturating_mul(stride);
        let uv_row = y / 2;
        let u_row_off = u_plane_offset.saturating_add(uv_row.saturating_mul(uv_stride));
        let v_row_off = v_plane_offset.saturating_add(uv_row.saturating_mul(uv_stride));
        let dst_row_off = y.saturating_mul(w).saturating_mul(4);
        for x in 0..w {
            let y_val = src.get(y_row_off + x).copied().unwrap_or(16);
            let uv_col = x / 2;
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
    RgbaFrame::new(width, height, rgba).map_err(|e| MediaError::Probe(e.to_string()))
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
        out_w: u32,
        out_h: u32,
        fps: u32,
        bitrate: u32,
        use_hevc: bool,
        output_path: PathBuf,
        stop_flag: Arc<AtomicBool>,
        paused_flag: Arc<AtomicBool>,
        mic_muted: Arc<AtomicBool>,
        elapsed_ms: Arc<AtomicU64>,
        mic_level_bits: Arc<AtomicU32>,
        system_level_bits: Arc<AtomicU32>,
    ) -> MediaResult<VideoProbeInfo> {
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

        let interval = Duration::from_millis((1000 / u64::from(fps.max(1))).max(16));
        let mut active_pts_ms: i64 = 0;
        let mut last_tick = Instant::now();
        let mut last_paused = false;
        let display_opt = normalize_recording_display_id(config.display_id);
        system_level_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);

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
                mic_level_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);
                last_tick = Instant::now();
                thread::sleep(Duration::from_millis(50));
                continue;
            }

            let level = if now_muted {
                0.0_f32
            } else {
                unsafe { pinshot_macos_recorder_get_mic_level(handle) }.clamp(0.0, 1.0)
            };
            mic_level_bits.store(level.to_bits(), Ordering::Relaxed);

            let delta_ms = last_tick.elapsed().as_millis() as i64;
            last_tick = Instant::now();
            active_pts_ms += delta_ms.max(1);
            elapsed_ms.store(active_pts_ms as u64, Ordering::Relaxed);

            let captured = if config.is_region && config.region.width >= 16 && config.region.height >= 16 {
                capture_display_region(display_opt, config.region)
            } else {
                capture_display(display_opt).map(|(_, f)| f)
            };

            if let Ok(raw) = captured {
                let scaled = resize_rgba_bilinear(&raw, out_w, out_h);
                let rc = unsafe {
                    pinshot_macos_recorder_append_rgba(
                        handle,
                        scaled.rgba.as_ptr(),
                        scaled.width,
                        scaled.height,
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

        let size = fs::metadata(&output_path).map(|m| m.len()).unwrap_or(0);
        Ok(VideoProbeInfo {
            path: output_path,
            duration_ms: active_pts_ms.max(0) as u64,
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
}

#[cfg(target_os = "windows")]
mod windows_impl {
    use super::*;
    use std::os::windows::ffi::OsStrExt;
    use windows::{
        core::{GUID, PCWSTR},
        Win32::{
            Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
            Media::{
                Audio::{
                    eCapture, eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDevice,
                    IMMDeviceEnumerator, MMDeviceEnumerator, AUDCLNT_SHAREMODE_SHARED,
                    AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_LOOPBACK,
                    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, DEVICE_STATE_ACTIVE, WAVEFORMATEX,
                },
                MediaFoundation::{
                    IMFAttributes, IMFMediaBuffer, IMFMediaType, IMFSample, IMFSinkWriter,
                    IMFSourceReader, MFAudioFormat_AAC, MFAudioFormat_PCM, MFCreateAttributes,
                    MFCreateMediaType, MFCreateMemoryBuffer, MFCreateSample,
                    MFCreateSinkWriterFromURL, MFCreateSourceReaderFromURL, MFMediaType_Audio,
                    MFMediaType_Video, MFShutdown, MFStartup, MFVideoFormat_ARGB32,
                    MFVideoFormat_H264, MFVideoFormat_HEVC, MFVideoFormat_IYUV,
                    MFVideoFormat_NV12, MFVideoFormat_RGB32, MFVideoFormat_YUY2,
                    MF_MT_AAC_PAYLOAD_TYPE, MF_MT_AUDIO_AVG_BYTES_PER_SECOND,
                    MF_MT_AUDIO_BITS_PER_SAMPLE, MF_MT_AUDIO_BLOCK_ALIGNMENT,
                    MF_MT_AUDIO_NUM_CHANNELS, MF_MT_AUDIO_SAMPLES_PER_SECOND, MF_MT_AVG_BITRATE,
                    MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE,
                    MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE, MF_MT_PIXEL_ASPECT_RATIO,
                    MF_MT_SUBTYPE, MF_PD_DURATION, MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS,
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
    const MF_MEDIASOURCE_STREAM: u32 = 0xFFFF_FFFF;
    const MF_READERF_ENDOFSTREAM_FLAG: u32 = 0x0000_0002;
    const MF_READERF_CURRENTMEDIATYPECHANGED_FLAG: u32 = 0x0000_0020;
    const MF_INTERLACE_PROGRESSIVE: u32 = 2;
    const AUDIO_SAMPLE_RATE: u32 = 48_000;
    const AUDIO_CHANNELS: u32 = 2;
    const AUDIO_BITS_PER_SAMPLE: u32 = 16;
    const AUDIO_BLOCK_ALIGN: u32 = 4;
    const WAVE_FORMAT_PCM_TAG: u16 = 1;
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

    /// Lightweight WASAPI shared-mode PCM capture client (supports both loopback and microphone).
    struct WasapiPcmCapture {
        client: IAudioClient,
        capture: IAudioCaptureClient,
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
            Some(Self { client, capture })
        }

        unsafe fn drain_pcm_bytes(&self) -> Vec<u8> {
            let mut out = Vec::new();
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
                let byte_len = (num_frames as usize) * (AUDIO_BLOCK_ALIGN as usize);
                if byte_len > 0 {
                    if (flags & AUDCLNT_BUFFERFLAGS_SILENT_MASK) != 0 || data_ptr.is_null() {
                        out.resize(out.len() + byte_len, 0u8);
                    } else {
                        let slice = std::slice::from_raw_parts(data_ptr, byte_len);
                        out.extend_from_slice(slice);
                    }
                }
                let _ = self.capture.ReleaseBuffer(num_frames);
            }
            out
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

    unsafe fn create_sink_writer_with_codec(
        output_path: &Path,
        width: u32,
        height: u32,
        fps: u32,
        bitrate: u32,
        use_hevc: bool,
        enable_audio: bool,
    ) -> MediaResult<(IMFSinkWriter, u32, Option<u32>)> {
        let mut attrs_opt: Option<IMFAttributes> = None;
        MFCreateAttributes(&mut attrs_opt, 1)
            .map_err(|e| MediaError::Recording(format!("MFCreateAttributes failed: {e}")))?;
        let attrs = attrs_opt
            .ok_or_else(|| MediaError::Recording("MFCreateAttributes returned None".to_string()))?;
        let _ = attrs.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1);

        let wide = path_to_wide_null(output_path);
        let writer: IMFSinkWriter =
            MFCreateSinkWriterFromURL(PCWSTR(wide.as_ptr()), None, &attrs)
                .map_err(|e| MediaError::Recording(format!("MFCreateSinkWriterFromURL failed: {e}")))?;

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

    /// Creates a hardware-accelerated SinkWriter with clean fallback across both HEVC -> H.264
    /// and AAC audio -> video-only (avoiding half-configured audio streams on headless/driver-limited hosts).
    unsafe fn create_sink_writer(
        output_path: &Path,
        width: u32,
        height: u32,
        fps: u32,
        bitrate: u32,
        use_hevc: bool,
        enable_audio: bool,
    ) -> MediaResult<(IMFSinkWriter, u32, Option<u32>)> {
        let mut attempts: Vec<(bool, bool)> = vec![(use_hevc, enable_audio)];
        if use_hevc {
            attempts.push((false, enable_audio));
        }
        if enable_audio {
            attempts.push((use_hevc, false));
            if use_hevc {
                attempts.push((false, false));
            }
        }

        let mut last_err: Option<MediaError> = None;
        for (idx, (hevc_flag, audio_flag)) in attempts.into_iter().enumerate() {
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
            ) {
                Ok(triple) => return Ok(triple),
                Err(err) => last_err = Some(err),
            }
        }
        Err(last_err
            .unwrap_or_else(|| MediaError::Recording("IMFSinkWriter initialization failed".to_string())))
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
        let frames = (valid_len / (AUDIO_BLOCK_ALIGN as usize)) as i64;
        let duration_hns = (frames * 10_000_000) / i64::from(AUDIO_SAMPLE_RATE);

        let buffer: IMFMediaBuffer = MFCreateMemoryBuffer(valid_len as u32)
            .map_err(|e| MediaError::Recording(format!("audio MFCreateMemoryBuffer failed: {e}")))?;
        let mut dst_ptr: *mut u8 = std::ptr::null_mut();
        buffer
            .Lock(&mut dst_ptr, None, None)
            .map_err(|e| MediaError::Recording(format!("audio buffer Lock failed: {e}")))?;
        let dst_slice = std::slice::from_raw_parts_mut(dst_ptr, valid_len);
        dst_slice.copy_from_slice(&pcm_bytes[..valid_len]);
        let _ = buffer.Unlock();
        buffer
            .SetCurrentLength(valid_len as u32)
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

    /// Writes an RGBA frame into an `IMFSample` formatted as top-down RGB32 (BGRA, positive stride).
    unsafe fn write_rgba_sample(
        writer: &IMFSinkWriter,
        stream_index: u32,
        frame: &RgbaFrame,
        pts_hns: i64,
        duration_hns: i64,
    ) -> MediaResult<()> {
        let byte_len = (frame.width as usize) * (frame.height as usize) * 4;
        let buffer: IMFMediaBuffer = MFCreateMemoryBuffer(byte_len as u32)
            .map_err(|e| MediaError::Recording(format!("MFCreateMemoryBuffer failed: {e}")))?;

        let mut dst_ptr: *mut u8 = std::ptr::null_mut();
        buffer
            .Lock(&mut dst_ptr, None, None)
            .map_err(|e| MediaError::Recording(format!("IMFMediaBuffer::Lock failed: {e}")))?;

        let dst_slice = std::slice::from_raw_parts_mut(dst_ptr, byte_len);
        for (src_px, dst_px) in frame
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .zip(dst_slice.as_chunks_mut::<4>().0.iter_mut())
        {
            dst_px[0] = src_px[2];
            dst_px[1] = src_px[1];
            dst_px[2] = src_px[0];
            dst_px[3] = 255;
        }

        let _ = buffer.Unlock();
        buffer
            .SetCurrentLength(byte_len as u32)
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

    #[allow(clippy::too_many_arguments)]
    pub fn record_loop(
        config: RecordingConfig,
        out_w: u32,
        out_h: u32,
        fps: u32,
        bitrate: u32,
        use_hevc: bool,
        output_path: PathBuf,
        stop_flag: Arc<AtomicBool>,
        paused_flag: Arc<AtomicBool>,
        mic_muted: Arc<AtomicBool>,
        elapsed_ms: Arc<AtomicU64>,
        mic_level_bits: Arc<AtomicU32>,
        system_level_bits: Arc<AtomicU32>,
    ) -> MediaResult<VideoProbeInfo> {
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

        let interval = Duration::from_millis((1000 / u64::from(fps.max(1))).max(16));
        let frame_dur_hns: i64 = 10_000_000 / i64::from(fps.max(1));
        let mut active_ms: i64 = 0;
        let mut frames_written: u64 = 0;
        let mut audio_samples_written: u64 = 0;
        let mut audio_pts_hns: i64 = 0;
        let mut smooth_mic: f32 = 0.0;
        let mut smooth_sys: f32 = 0.0;
        let mut last_tick = Instant::now();
        let display_opt = normalize_recording_display_id(config.display_id);

        while !stop_flag.load(Ordering::SeqCst) {
            let tick = Instant::now();
            if paused_flag.load(Ordering::SeqCst) {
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
                last_tick = Instant::now();
                thread::sleep(Duration::from_millis(50));
                continue;
            }

            let delta_ms = last_tick.elapsed().as_millis() as i64;
            last_tick = Instant::now();
            active_ms += delta_ms.max(1);
            elapsed_ms.store(active_ms as u64, Ordering::Relaxed);

            let captured = if config.is_region && config.region.width >= 16 && config.region.height >= 16 {
                capture_display_region(display_opt, config.region)
            } else {
                capture_display(display_opt).map(|(_, f)| f)
            };

            if let Ok(raw) = captured {
                let scaled = resize_rgba_bilinear(&raw, out_w, out_h);
                let pts_hns = active_ms * 10_000;
                unsafe {
                    write_rgba_sample(&writer, stream_index, &scaled, pts_hns, frame_dur_hns)?;
                }
                frames_written = frames_written.saturating_add(1);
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

        let size = fs::metadata(&output_path).map(|m| m.len()).unwrap_or(0);
        Ok(VideoProbeInfo {
            path: output_path,
            duration_ms: active_ms.max(0) as u64,
            width: out_w,
            height: out_h,
            file_size_bytes: size,
            has_audio: audio_stream_idx.is_some() && audio_samples_written > 0,
        })
    }

    unsafe fn extract_video_format_from_media_type(
        media_type: &IMFMediaType,
        fallback_kind: DecodedPixelKind,
    ) -> MediaResult<DecodedVideoFormat> {
        let packed = media_type
            .GetUINT64(&MF_MT_FRAME_SIZE)
            .map_err(|e| MediaError::Probe(format!("GetUINT64 MF_MT_FRAME_SIZE failed: {e}")))?;
        let (raw_w, raw_h) = unpack_u32_pair(packed);
        let width = raw_w.max(2);
        let height = raw_h.max(2);

        let kind = match media_type.GetGUID(&MF_MT_SUBTYPE).ok() {
            Some(g) if g == MFVideoFormat_RGB32 || g == MFVideoFormat_ARGB32 => {
                DecodedPixelKind::Rgb32
            }
            Some(g) if g == MFVideoFormat_NV12 => DecodedPixelKind::Nv12,
            Some(g) if g == MFVideoFormat_YUY2 => DecodedPixelKind::Yuy2,
            Some(g) if g == MFVideoFormat_IYUV => DecodedPixelKind::Iyuv,
            _ => fallback_kind,
        };

        let min_stride = compute_default_stride(width, kind);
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
            match fmt.kind {
                DecodedPixelKind::Rgb32 => decode_rgb32_buffer_to_rgba(
                    src_slice,
                    fmt.width,
                    fmt.height,
                    fmt.stride_bytes,
                    fmt.bottom_up,
                ),
                DecodedPixelKind::Nv12 => {
                    decode_nv12_buffer_to_rgba(src_slice, fmt.width, fmt.height, fmt.stride_bytes)
                }
                DecodedPixelKind::Yuy2 => {
                    decode_yuy2_buffer_to_rgba(src_slice, fmt.width, fmt.height, fmt.stride_bytes)
                }
                DecodedPixelKind::Iyuv => {
                    decode_iyuv_buffer_to_rgba(src_slice, fmt.width, fmt.height, fmt.stride_bytes)
                }
            }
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
            (raw_w.max(2), raw_h.max(2), dur_ms, has_audio_stream)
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

    pub fn transcode_mp4(
        input_path: &Path,
        output_path: &Path,
        target_w: u32,
        target_h: u32,
        bitrate: u32,
        use_hevc: bool,
    ) -> MediaResult<()> {
        let _mf = MfSessionGuard::start()?;
        let (reader, mut fmt) = unsafe { create_video_reader(input_path)? };
        let (writer, stream_index, _audio_idx) =
            unsafe { create_sink_writer(output_path, target_w, target_h, 30, bitrate, use_hevc, false)? };
        let frame_dur_hns: i64 = 10_000_000 / 30;

        unsafe {
            loop {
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
                    .map_err(|e| MediaError::Transcode(format!("ReadSample failed: {e}")))?;

                refresh_video_format_if_changed(&reader, flags, &mut fmt);

                if let Some(smp) = sample {
                    let frame = sample_to_rgba_frame(&smp, fmt)?;
                    let scaled = resize_rgba_bilinear(&frame, target_w, target_h);
                    write_rgba_sample(&writer, stream_index, &scaled, ts.max(0), frame_dur_hns)?;
                }
                if (flags & MF_READERF_ENDOFSTREAM_FLAG) != 0 {
                    break;
                }
            }

            writer
                .Finalize()
                .map_err(|e| MediaError::Transcode(format!("Finalize failed: {e}")))?;
        }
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
}
