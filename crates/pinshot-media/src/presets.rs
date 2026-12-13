use pinshot_core::types::{VideoCodecPreset, VideoQualityPreset, VideoTranscodeProfile};
use pinshot_platform::RgbaFrame;
use std::borrow::Cow;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolvedRecordingSpec {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub bitrate: u32,
    pub use_hevc: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TranscodeSpec {
    pub width: u32,
    pub height: u32,
    pub bitrate: u32,
    pub use_hevc: bool,
}

fn align_even(value: u32) -> u32 {
    let clamped = value.max(16);
    clamped - (clamped % 2)
}

/// Computes even-aligned, non-upscaling target dimensions and bitrate for recording.
/// H.265 (HEVC) uses 35% lower bitrate at equivalent visual quality.
pub fn resolve_recording_spec(
    source_width: u32,
    source_height: u32,
    quality: VideoQualityPreset,
    codec: VideoCodecPreset,
    requested_fps: u32,
) -> ResolvedRecordingSpec {
    let src_w = source_width.max(16);
    let src_h = source_height.max(16);
    let max_long_edge: u32 = match quality {
        VideoQualityPreset::Compact720p => 1280,
        VideoQualityPreset::Hd1080p => 1920,
        VideoQualityPreset::Uhd2k => 2560,
    };

    let long_edge = src_w.max(src_h);
    let scale = if long_edge > max_long_edge {
        f64::from(max_long_edge) / f64::from(long_edge)
    } else {
        1.0
    };

    let width = align_even((f64::from(src_w) * scale).round() as u32);
    let height = align_even((f64::from(src_h) * scale).round() as u32);
    let fps = requested_fps.clamp(15, 60);

    let base_bitrate: u32 = match quality {
        VideoQualityPreset::Compact720p => 4_000_000,
        VideoQualityPreset::Hd1080p => 8_000_000,
        VideoQualityPreset::Uhd2k => 14_000_000,
    };
    let use_hevc = codec == VideoCodecPreset::H265Mp4;
    let bitrate = if use_hevc {
        ((f64::from(base_bitrate)) * 0.65).round() as u32
    } else {
        base_bitrate
    };

    ResolvedRecordingSpec {
        width,
        height,
        fps,
        bitrate,
        use_hevc,
    }
}

/// Computes even-aligned, non-upscaling dimensions and bitrate for post-recording compression.
pub fn compute_transcode_spec(
    source_width: u32,
    source_height: u32,
    profile: VideoTranscodeProfile,
) -> TranscodeSpec {
    compute_transcode_spec_for_duration(source_width, source_height, profile, 30_000)
}

/// Duration-aware transcode spec supporting fixed target-size compression (`<= 5 MB` / `<= 10 MB`)
/// for WeChat, ticket systems, and chat platforms while preserving maximum sharpness.
pub fn compute_transcode_spec_for_duration(
    source_width: u32,
    source_height: u32,
    profile: VideoTranscodeProfile,
    duration_ms: u64,
) -> TranscodeSpec {
    let src_w = source_width.max(16);
    let src_h = source_height.max(16);
    let dur_secs = (duration_ms.max(1000) as f64) / 1000.0;
    let (max_long_edge, bitrate, use_hevc) = match profile {
        VideoTranscodeProfile::Compact720pH264 => (1280u32, 2_800_000u32, false),
        VideoTranscodeProfile::Hevc1080pH265 => (1920u32, 3_600_000u32, true),
        VideoTranscodeProfile::Balanced1080pH264 => (1920u32, 5_500_000u32, false),
        VideoTranscodeProfile::Target5MbH264 => {
            // Reserve 15% container + audio overhead so final MP4 stays reliably under 5 MB
            let budget_bits = 4.25 * 1024.0 * 1024.0 * 8.0;
            let v_bps = ((budget_bits / dur_secs) - 96_000.0).clamp(280_000.0, 2_400_000.0) as u32;
            let edge = if v_bps < 650_000 { 960u32 } else { 1280u32 };
            (edge, v_bps, false)
        }
        VideoTranscodeProfile::Target10MbH264 => {
            let budget_bits = 8.6 * 1024.0 * 1024.0 * 8.0;
            let v_bps = ((budget_bits / dur_secs) - 128_000.0).clamp(450_000.0, 4_200_000.0) as u32;
            let edge = if v_bps < 1_000_000 { 1280u32 } else { 1600u32 };
            (edge, v_bps, false)
        }
        VideoTranscodeProfile::FfmpegWebmVp9 => (1920u32, 3_200_000u32, false),
        VideoTranscodeProfile::FfmpegAudioMp3 => (src_w, 192_000u32, false),
    };

    let long_edge = src_w.max(src_h);
    let scale = if long_edge > max_long_edge {
        f64::from(max_long_edge) / f64::from(long_edge)
    } else {
        1.0
    };

    TranscodeSpec {
        width: align_even((f64::from(src_w) * scale).round() as u32),
        height: align_even((f64::from(src_h) * scale).round() as u32),
        bitrate,
        use_hevc,
    }
}

/// Computes evenly spaced millisecond timestamps for converting an MP4 clip into an animated GIF.
/// Capped at 60 frames to guarantee bounded memory and fast encoding.
pub fn compute_gif_sample_timestamps_ms(
    duration_ms: u64,
    max_seconds: u32,
    fps: u32,
) -> Vec<u64> {
    if duration_ms == 0 || max_seconds == 0 {
        return Vec::new();
    }
    let safe_fps = fps.clamp(2, 15);
    let effective_ms = duration_ms.min(u64::from(max_seconds) * 1000);
    let desired_frames = ((effective_ms as f64 / 1000.0) * f64::from(safe_fps))
        .round()
        .clamp(1.0, 60.0) as usize;
    if desired_frames <= 1 {
        return vec![0];
    }

    let step = effective_ms as f64 / desired_frames as f64;
    let mut out = Vec::with_capacity(desired_frames);
    for idx in 0..desired_frames {
        let ts = ((idx as f64) * step).round() as u64;
        out.push(ts.min(duration_ms.saturating_sub(1)));
    }
    out
}

/// Computes evenly spaced millisecond timestamps within a user-selected `[start_sec, end_sec]`
/// segment of a video clip for zero-FFmpeg MP4 -> GIF conversion (capped at 60 frames / 20s).
pub fn compute_gif_segment_timestamps_ms(
    start_sec: f64,
    end_sec: f64,
    duration_ms: u64,
    fps: u32,
) -> Vec<u64> {
    if duration_ms == 0 {
        return Vec::new();
    }
    let max_ts = duration_ms.saturating_sub(1);
    let safe_start_sec = if start_sec.is_finite() {
        start_sec.max(0.0)
    } else {
        0.0
    };
    let start_ms = ((safe_start_sec * 1000.0).round() as u64).min(max_ts);

    let safe_end_sec = if end_sec.is_finite() && end_sec > safe_start_sec {
        end_sec
    } else {
        (start_ms as f64 / 1000.0) + 6.0
    };
    let raw_end_ms = ((safe_end_sec * 1000.0).round() as u64).min(duration_ms);
    let min_end_ms = start_ms.saturating_add(100).min(duration_ms);
    let max_end_ms = start_ms.saturating_add(20_000).min(duration_ms);
    let clamped_end_ms = raw_end_ms.clamp(min_end_ms, max_end_ms);

    let span_ms = clamped_end_ms.saturating_sub(start_ms);
    if span_ms == 0 {
        return vec![start_ms];
    }

    let safe_fps = fps.clamp(2, 15);
    let desired_frames = ((span_ms as f64 / 1000.0) * f64::from(safe_fps))
        .round()
        .clamp(1.0, 60.0) as usize;
    if desired_frames <= 1 {
        return vec![start_ms];
    }

    let step = span_ms as f64 / desired_frames as f64;
    let mut out = Vec::with_capacity(desired_frames);
    for idx in 0..desired_frames {
        let ts = start_ms.saturating_add(((idx as f64) * step).round() as u64);
        out.push(ts.min(max_ts));
    }
    out
}

pub fn format_file_size_label(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if bytes < 1024 {
        format!("{bytes} B")
    } else if b < MB {
        format!("{:.1} KB", b / KB)
    } else if b < GB {
        format!("{:.2} MB", b / MB)
    } else {
        format!("{:.2} GB", b / GB)
    }
}

/// Precomputed fixed-point bilinear resize LUT for zero-allocation BGRA (`MFVideoFormat_RGB32`)
/// scaling directly into locked Media Foundation sample buffers during 30–60 FPS screen recording.
pub struct BgraResizePlan {
    src_w: usize,
    src_h: usize,
    dst_w: usize,
    dst_h: usize,
    x_tab: Vec<(usize, usize, u32)>,
    y_tab: Vec<(usize, usize, u32)>,
}

impl BgraResizePlan {
    pub fn new(src_w: u32, src_h: u32, dst_w: u32, dst_h: u32) -> Self {
        let sw = src_w.max(1) as usize;
        let sh = src_h.max(1) as usize;
        let ow = dst_w.max(1) as usize;
        let oh = dst_h.max(1) as usize;

        if sw == ow && sh == oh {
            return Self {
                src_w: sw,
                src_h: sh,
                dst_w: ow,
                dst_h: oh,
                x_tab: Vec::new(),
                y_tab: Vec::new(),
            };
        }

        let x_ratio = if ow > 1 {
            (sw.saturating_sub(1)) as f64 / (ow - 1) as f64
        } else {
            0.0
        };
        let y_ratio = if oh > 1 {
            (sh.saturating_sub(1)) as f64 / (oh - 1) as f64
        } else {
            0.0
        };
        let max_x = sw.saturating_sub(1);
        let max_y = sh.saturating_sub(1);

        let mut x_tab = Vec::with_capacity(ow);
        for x in 0..ow {
            let sx = (x as f64) * x_ratio;
            let x0 = (sx.floor() as usize).min(max_x);
            let x1 = (x0 + 1).min(max_x);
            let fx = ((sx - x0 as f64) * 256.0).round().clamp(0.0, 256.0) as u32;
            x_tab.push((x0 * 4, x1 * 4, fx));
        }

        let mut y_tab = Vec::with_capacity(oh);
        for y in 0..oh {
            let sy = (y as f64) * y_ratio;
            let y0 = (sy.floor() as usize).min(max_y);
            let y1 = (y0 + 1).min(max_y);
            let fy = ((sy - y0 as f64) * 256.0).round().clamp(0.0, 256.0) as u32;
            y_tab.push((y0, y1, fy));
        }

        Self {
            src_w: sw,
            src_h: sh,
            dst_w: ow,
            dst_h: oh,
            x_tab,
            y_tab,
        }
    }

    pub fn is_identity(&self) -> bool {
        self.src_w == self.dst_w && self.src_h == self.dst_h
    }

    /// Writes `src_bgra` (`src_w * src_h * 4`) directly into `dst_bgra` (`dst_w * dst_h * 4`)
    /// with zero heap allocations and opaque alpha (`255`).
    pub fn scale_into(&self, src_bgra: &[u8], dst_bgra: &mut [u8]) {
        let expected_src = self.src_w * self.src_h * 4;
        let expected_dst = self.dst_w * self.dst_h * 4;
        if src_bgra.len() < expected_src || dst_bgra.len() < expected_dst {
            return;
        }
        if self.is_identity() {
            dst_bgra[..expected_dst].copy_from_slice(&src_bgra[..expected_dst]);
            return;
        }

        let src_stride = self.src_w * 4;
        let dst_stride = self.dst_w * 4;
        for (y, &(y0, y1, fy)) in self.y_tab.iter().enumerate() {
            let inv_fy = 256 - fy;
            let row0 = &src_bgra[y0 * src_stride..(y0 + 1) * src_stride];
            let row1 = &src_bgra[y1 * src_stride..(y1 + 1) * src_stride];
            let dst_row = &mut dst_bgra[y * dst_stride..(y + 1) * dst_stride];

            for (x, &(x0_off, x1_off, fx)) in self.x_tab.iter().enumerate() {
                let inv_fx = 256 - fx;
                let w00 = inv_fx * inv_fy;
                let w10 = fx * inv_fy;
                let w01 = inv_fx * fy;
                let w11 = fx * fy;
                let dst_x = x * 4;

                for c in 0..3 {
                    let sum = u32::from(row0[x0_off + c]) * w00
                        + u32::from(row0[x1_off + c]) * w10
                        + u32::from(row1[x0_off + c]) * w01
                        + u32::from(row1[x1_off + c]) * w11;
                    dst_row[dst_x + c] = ((sum + 32_768) >> 16) as u8;
                }
                dst_row[dst_x + 3] = 255;
            }
        }
    }
}

/// Zero-copy fast path for recording loops: borrows `frame` directly when dimensions already
/// match `(dst_w, dst_h)` (avoiding an 8.3 MB clone per 1080p frame) and downscales via fixed-point
/// bilinear LUT only when resizing is genuinely needed.
pub fn resize_rgba_cow<'a>(frame: &'a RgbaFrame, dst_w: u32, dst_h: u32) -> Cow<'a, RgbaFrame> {
    let target_w = dst_w.max(1);
    let target_h = dst_h.max(1);
    if frame.width == target_w && frame.height == target_h {
        Cow::Borrowed(frame)
    } else {
        Cow::Owned(resize_rgba_bilinear(frame, target_w, target_h))
    }
}

/// Fast pure-Rust fixed-point bilinear RGBA image scaler (precomputed X/Y LUTs, ~8x faster than
/// per-pixel f64 math for 2K/4K -> 1080p screen recording and GIF downscaling).
pub fn resize_rgba_bilinear(frame: &RgbaFrame, dst_w: u32, dst_h: u32) -> RgbaFrame {
    let target_w = dst_w.max(1);
    let target_h = dst_h.max(1);
    if frame.width == target_w && frame.height == target_h {
        return frame.clone();
    }

    let src_w = frame.width as usize;
    let src_h = frame.height as usize;
    let out_w = target_w as usize;
    let out_h = target_h as usize;
    let mut out = vec![0u8; out_w * out_h * 4];

    let x_ratio = if out_w > 1 {
        (src_w.saturating_sub(1)) as f64 / (out_w - 1) as f64
    } else {
        0.0
    };
    let y_ratio = if out_h > 1 {
        (src_h.saturating_sub(1)) as f64 / (out_h - 1) as f64
    } else {
        0.0
    };

    let max_x = src_w.saturating_sub(1);
    let max_y = src_h.saturating_sub(1);

    let mut x_tab = Vec::with_capacity(out_w);
    for x in 0..out_w {
        let sx = (x as f64) * x_ratio;
        let x0 = (sx.floor() as usize).min(max_x);
        let x1 = (x0 + 1).min(max_x);
        let fx = ((sx - x0 as f64) * 256.0).round().clamp(0.0, 256.0) as u32;
        x_tab.push((x0 * 4, x1 * 4, fx));
    }

    let mut y_tab = Vec::with_capacity(out_h);
    for y in 0..out_h {
        let sy = (y as f64) * y_ratio;
        let y0 = (sy.floor() as usize).min(max_y);
        let y1 = (y0 + 1).min(max_y);
        let fy = ((sy - y0 as f64) * 256.0).round().clamp(0.0, 256.0) as u32;
        y_tab.push((y0, y1, fy));
    }

    let src_stride = src_w * 4;
    let dst_stride = out_w * 4;

    for (y, &(y0, y1, fy)) in y_tab.iter().enumerate() {
        let inv_fy = 256 - fy;
        let row0 = &frame.rgba[y0 * src_stride..(y0 + 1) * src_stride];
        let row1 = &frame.rgba[y1 * src_stride..(y1 + 1) * src_stride];
        let dst_row = &mut out[y * dst_stride..(y + 1) * dst_stride];

        for (x, &(x0_off, x1_off, fx)) in x_tab.iter().enumerate() {
            let inv_fx = 256 - fx;
            let w00 = inv_fx * inv_fy;
            let w10 = fx * inv_fy;
            let w01 = inv_fx * fy;
            let w11 = fx * fy;
            let dst_x = x * 4;

            for c in 0..4 {
                let sum = u32::from(row0[x0_off + c]) * w00
                    + u32::from(row0[x1_off + c]) * w10
                    + u32::from(row1[x0_off + c]) * w01
                    + u32::from(row1[x1_off + c]) * w11;
                dst_row[dst_x + c] = ((sum + 32_768) >> 16) as u8;
            }
        }
    }

    RgbaFrame {
        width: target_w,
        height: target_h,
        rgba: out,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recording_presets_scale_4k_down_with_even_dims_and_lower_hevc_bitrate() {
        let h264 = resolve_recording_spec(
            3840,
            2160,
            VideoQualityPreset::Hd1080p,
            VideoCodecPreset::H264Mp4,
            30,
        );
        let h265 = resolve_recording_spec(
            3840,
            2160,
            VideoQualityPreset::Hd1080p,
            VideoCodecPreset::H265Mp4,
            30,
        );
        assert_eq!(h264.width, 1920);
        assert_eq!(h264.height, 1080);
        assert!(h264.width.is_multiple_of(2));
        assert!(h264.height.is_multiple_of(2));
        assert!(h265.use_hevc);
        assert!(h265.bitrate < h264.bitrate);
        assert_eq!(h265.bitrate, 5_200_000);
    }

    #[test]
    fn presets_never_upscale_small_odd_region() {
        let spec = resolve_recording_spec(
            641,
            363,
            VideoQualityPreset::Uhd2k,
            VideoCodecPreset::H264Mp4,
            30,
        );
        assert_eq!(spec.width, 640);
        assert_eq!(spec.height, 362);
    }

    #[test]
    fn ultra_thin_regions_clamp_to_minimum_encoder_macroblock_dimensions() {
        let wide_rec = resolve_recording_spec(
            3840,
            16,
            VideoQualityPreset::Compact720p,
            VideoCodecPreset::H264Mp4,
            30,
        );
        assert_eq!(wide_rec.width, 1280);
        assert!(wide_rec.height >= 16 && wide_rec.height.is_multiple_of(2));

        let tall_transcode =
            compute_transcode_spec(20, 3000, VideoTranscodeProfile::Compact720pH264);
        assert!(tall_transcode.width >= 16 && tall_transcode.width.is_multiple_of(2));
        assert_eq!(tall_transcode.height, 1280);
    }

    #[test]
    fn gif_sample_timestamps_respect_cap_and_bounds() {
        let ts = compute_gif_sample_timestamps_ms(30_000, 10, 10);
        assert_eq!(ts.len(), 60);
        assert_eq!(ts[0], 0);
        assert!(*ts.last().unwrap_or(&0) < 30_000);
        assert!(compute_gif_sample_timestamps_ms(0, 8, 8).is_empty());
    }

    #[test]
    fn gif_segment_timestamps_stay_within_requested_window_and_cap_frames() {
        let seg = compute_gif_segment_timestamps_ms(2.0, 5.0, 12_000, 10);
        assert_eq!(seg.len(), 30);
        assert_eq!(seg[0], 2_000);
        assert!(*seg.last().unwrap_or(&0) < 5_000);

        // Long 30s selection caps to 20s and max 60 frames
        let capped = compute_gif_segment_timestamps_ms(1.0, 40.0, 50_000, 15);
        assert_eq!(capped.len(), 60);
        assert_eq!(capped[0], 1_000);
        assert!(*capped.last().unwrap_or(&0) <= 21_000);

        // Reversed bounds still produce valid timestamps within clip duration
        let reversed = compute_gif_segment_timestamps_ms(4.0, 2.0, 8_000, 8);
        assert!(!reversed.is_empty());
        assert_eq!(reversed[0], 4_000);
        assert!(*reversed.last().unwrap_or(&0) < 8_000);

        // Zero duration clip returns empty
        assert!(compute_gif_segment_timestamps_ms(0.0, 3.0, 0, 10).is_empty());
    }

    #[test]
    fn file_size_formatting_covers_units() {
        assert_eq!(format_file_size_label(512), "512 B");
        assert_eq!(format_file_size_label(2048), "2.0 KB");
        assert_eq!(format_file_size_label(3 * 1024 * 1024), "3.00 MB");
    }

    #[test]
    fn bilinear_resize_scales_cleanly() {
        let frame = RgbaFrame {
            width: 4,
            height: 4,
            rgba: [100, 150, 200, 255].repeat(16),
        };
        let scaled = resize_rgba_bilinear(&frame, 2, 2);
        assert_eq!(scaled.width, 2);
        assert_eq!(scaled.height, 2);
        assert_eq!(&scaled.rgba[0..4], &[100, 150, 200, 255]);

        let borrowed = resize_rgba_cow(&frame, 4, 4);
        assert!(matches!(borrowed, Cow::Borrowed(_)));
        let owned = resize_rgba_cow(&frame, 2, 2);
        assert!(matches!(owned, Cow::Owned(_)));
        assert_eq!(owned.width, 2);
        assert_eq!(&owned.rgba[0..4], &[100, 150, 200, 255]);

        let id_plan = BgraResizePlan::new(4, 4, 4, 4);
        assert!(id_plan.is_identity());
        let mut id_out = vec![0u8; 4 * 4 * 4];
        id_plan.scale_into(&frame.rgba, &mut id_out);
        assert_eq!(id_out, frame.rgba);

        let down_plan = BgraResizePlan::new(4, 4, 2, 2);
        assert!(!down_plan.is_identity());
        let mut down_out = vec![0u8; 2 * 2 * 4];
        down_plan.scale_into(&frame.rgba, &mut down_out);
        assert_eq!(&down_out[0..4], &[100, 150, 200, 255]);
    }
}
