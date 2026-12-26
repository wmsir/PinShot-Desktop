pub mod ffmpeg_plugin;
pub mod karaoke_pgs_tags;
pub mod media_probe;
pub mod native_engine;
pub mod presets;
pub mod whisper_plugin;

use pinshot_core::types::{
    AudioInputDeviceInfo, FfmpegDetectedCandidate, FfmpegPluginStatus, GifRecordingConfig,
    RecordingConfig, RectArea, VideoTranscodeProfile,
};
use pinshot_core::{StudioExportProgress, StudioExportRequest};
use pinshot_platform::RgbaFrame;
use std::path::{Path, PathBuf};

pub use ffmpeg_plugin::{
    build_atempo_filter_chain, build_trim_speed_args, compute_file_sha256,
    current_official_ffmpeg_download_plan, detect_system_ffmpeg_candidates,
    is_ffmpeg_version_sufficient, parse_ffmpeg_semver, parse_ffmpeg_version_output,
    parse_sha256_text, FfmpegPluginManager, OfficialFfmpegDownloadPlan, FFMPEG_MIN_MAJOR_VERSION,
    FFMPEG_MIN_VERSION_LABEL, FFMPEG_OFFICIAL_SITE_URL, FFMPEG_RECOMMENDED_VERSION_LABEL,
};
pub use karaoke_pgs_tags::{
    composite_bitmap_cue_for_ocr, decode_base64_std, encode_base64_std,
    encode_bitmap_cues_to_payload, find_companion_lyrics, isolate_vocals_and_accompaniment,
    isolate_vocals_and_accompaniment_files, isolate_vocals_pcm16_wav,
    isolate_vocals_pcm16_wav_file, ogg_crc32, parse_pgs_sup_subtitles, parse_vobsub_subtitles,
    read_apev2_metadata_bytes, read_audio_metadata_and_lyrics, read_ogg_metadata_bytes,
    read_wav_metadata_bytes, write_apev2_metadata_bytes, write_audio_metadata_and_lyrics,
    write_ogg_metadata_bytes, write_wav_metadata_bytes, AudioMetadataAndLyrics,
    AudioMetadataUpdate, BitmapSubtitleCuePayload, CompanionLyricsMatch, DecodedBitmapSubtitleCue,
    VocalIsolationReport,
};
pub use media_probe::{
    build_live_stream_ffmpeg_args, extract_embedded_cover_jpeg_ffmpeg,
    extract_embedded_subtitle_ffmpeg, extract_frame_jpeg_ffmpeg, parse_ffprobe_json,
    probe_media_universal, resolve_sibling_ffprobe, ProbedAudioTrack, ProbedEmbeddedSubtitle,
    UniversalMediaProbe,
};
pub use whisper_plugin::{
    canonical_whisper_models, compute_whisper_audio_ctx, detect_system_whisper_candidates,
    official_whisper_binary_download_plan, optimal_whisper_threads, parse_whisper_json_output,
    parse_whisper_stdout_segment_line, WhisperBinaryDownloadPlan, WhisperDetectedCandidate,
    WhisperEngineStatus, WhisperModelSpec, WhisperPluginManager, WhisperTranscribeOptions,
};
pub use native_engine::{
    compute_effective_gif_fps, compute_pcm16_bytes_rms_level, compute_pcm16_rms_level,
    convert_video_segment_to_gif_native, convert_video_to_gif_native, export_studio_video_native,
    extract_cover_rgba_native, list_audio_input_devices_native, mix_pcm16_stereo_buffers,
    probe_video_native, resample_pcm16_stereo_bytes_speed, resample_pcm16_stereo_speed,
    start_native_video_recording, start_native_video_recording_on_display,
    start_region_gif_recording, studio_project_path, telemetry_sidecar_path, transcode_mp4_native,
    trim_and_speed_mp4_native, ActiveGifRecorder, ActiveVideoRecorder, MediaError, MediaResult,
    VideoProbeInfo,
};
pub use presets::{
    compute_gif_sample_timestamps_ms, compute_gif_segment_timestamps_ms, compute_transcode_spec,
    compute_transcode_spec_for_duration, format_file_size_label, resize_rgba_bilinear,
    resize_rgba_cow, resolve_recording_spec, ResolvedRecordingSpec, TranscodeSpec,
};

/// Unified facade dispatching seamlessly between the zero-FFmpeg OS-native hardware engine
/// (Windows Media Foundation / macOS AVFoundation) and the optional SHA-256 verified FFmpeg plugin.
#[derive(Debug, Clone)]
pub struct MediaEngineManager {
    ffmpeg: FfmpegPluginManager,
    whisper: WhisperPluginManager,
}

impl MediaEngineManager {
    pub fn new(app_data_dir: &Path) -> Self {
        Self {
            ffmpeg: FfmpegPluginManager::new(app_data_dir),
            whisper: WhisperPluginManager::new(app_data_dir),
        }
    }

    pub fn verified_ffmpeg_binary(&self) -> Option<PathBuf> {
        self.ffmpeg.verify_configured_binary().ok()
    }

    pub fn whisper_manager(&self) -> &WhisperPluginManager {
        &self.whisper
    }

    pub fn ffmpeg_status(&self) -> FfmpegPluginStatus {
        self.ffmpeg.get_status()
    }

    pub fn detect_system_ffmpeg(&self) -> Vec<FfmpegDetectedCandidate> {
        detect_system_ffmpeg_candidates()
    }

    pub fn enable_system_ffmpeg(&self, binary_path: &Path) -> MediaResult<FfmpegPluginStatus> {
        self.ffmpeg.enable_system_binary(binary_path)
    }

    pub fn list_audio_input_devices(&self) -> Vec<AudioInputDeviceInfo> {
        list_audio_input_devices_native()
    }

    pub fn install_ffmpeg_plugin(
        &self,
        source_binary: &Path,
        expected_sha256: &str,
    ) -> MediaResult<FfmpegPluginStatus> {
        self.ffmpeg
            .install_from_local_path(source_binary, expected_sha256)
    }

    pub fn install_ffmpeg_from_archives(
        &self,
        primary_zip_path: &Path,
        expected_zip_sha256: Option<&str>,
        ffprobe_zip_path: Option<&Path>,
    ) -> MediaResult<FfmpegPluginStatus> {
        self.ffmpeg.install_from_archive_files(
            primary_zip_path,
            expected_zip_sha256,
            ffprobe_zip_path,
        )
    }

    pub fn uninstall_ffmpeg_plugin(&self) -> MediaResult<()> {
        self.ffmpeg.uninstall()
    }

    pub fn start_video_recording(
        &self,
        config: RecordingConfig,
        output_path: PathBuf,
    ) -> MediaResult<ActiveVideoRecorder> {
        start_native_video_recording(config, output_path)
    }

    pub fn start_video_recording_on_display(
        &self,
        config: RecordingConfig,
        explicit_display_id: Option<u32>,
        output_path: PathBuf,
    ) -> MediaResult<ActiveVideoRecorder> {
        start_native_video_recording_on_display(config, explicit_display_id, output_path)
    }

    pub fn start_gif_recording(
        &self,
        display_id: Option<u32>,
        region: RectArea,
        config: GifRecordingConfig,
        output_path: PathBuf,
    ) -> MediaResult<ActiveGifRecorder> {
        start_region_gif_recording(display_id, region, config, output_path)
    }

    pub fn probe_video(&self, input_path: &Path) -> MediaResult<VideoProbeInfo> {
        probe_video_native(input_path)
    }

    pub fn extract_cover_rgba(
        &self,
        input_path: &Path,
        timestamp_ms: u64,
        max_width: u32,
    ) -> MediaResult<RgbaFrame> {
        extract_cover_rgba_native(input_path, timestamp_ms, max_width)
    }

    pub fn convert_video_to_gif(
        &self,
        input_path: &Path,
        output_path: &Path,
        max_seconds: u32,
        fps: u32,
        max_width: u32,
    ) -> MediaResult<(PathBuf, u32, u32, usize)> {
        convert_video_to_gif_native(input_path, output_path, max_seconds, fps, max_width)
    }

    pub fn convert_video_segment_to_gif(
        &self,
        input_path: &Path,
        output_path: &Path,
        start_sec: f64,
        end_sec: f64,
        fps: u32,
        max_width: u32,
    ) -> MediaResult<(PathBuf, u32, u32, usize)> {
        convert_video_segment_to_gif_native(input_path, output_path, start_sec, end_sec, fps, max_width)
    }

    /// Dispatches standard MP4 compression (720p/H.264/H.265) to OS-native hardware engine
    /// and advanced formats (WebM VP9 / MP3 audio extract) to the optional FFmpeg plugin.
    pub fn transcode_video(
        &self,
        input_path: &Path,
        output_path: &Path,
        profile: VideoTranscodeProfile,
    ) -> MediaResult<PathBuf> {
        match profile {
            VideoTranscodeProfile::FfmpegWebmVp9 | VideoTranscodeProfile::FfmpegAudioMp3 => {
                self.ffmpeg.transcode_advanced(input_path, output_path, profile)
            }
            VideoTranscodeProfile::Compact720pH264
            | VideoTranscodeProfile::Hevc1080pH265
            | VideoTranscodeProfile::Balanced1080pH264
            | VideoTranscodeProfile::Target5MbH264
            | VideoTranscodeProfile::Target10MbH264 => {
                match transcode_mp4_native(input_path, output_path, profile) {
                    Ok(info) => Ok(info.path),
                    Err(native_err) => {
                        if self.ffmpeg.is_verified_fast() {
                            self.ffmpeg.transcode_advanced(input_path, output_path, profile)
                        } else {
                            Err(native_err)
                        }
                    }
                }
            }
        }
    }

    pub fn trim_and_speed_video(
        &self,
        input_path: &Path,
        output_path: &Path,
        start_sec: f64,
        end_sec: Option<f64>,
        speed_factor: f64,
        has_audio: bool,
    ) -> MediaResult<PathBuf> {
        if self.ffmpeg.is_verified_fast() {
            match self.ffmpeg.trim_and_speed_video(
                input_path,
                output_path,
                start_sec,
                end_sec,
                speed_factor,
                has_audio,
            ) {
                Ok(out) => return Ok(out),
                Err(_) => {
                    // Fall back seamlessly to OS-native hardware trim/speed when FFmpeg invocation fails
                }
            }
        }
        trim_and_speed_mp4_native(input_path, output_path, start_sec, end_sec, speed_factor)
    }

    pub fn export_studio_video<F>(
        &self,
        req: &StudioExportRequest,
        output_path: &Path,
        progress_cb: F,
    ) -> MediaResult<VideoProbeInfo>
    where
        F: FnMut(StudioExportProgress),
    {
        export_studio_video_native(req, output_path, progress_cb)
    }
}
