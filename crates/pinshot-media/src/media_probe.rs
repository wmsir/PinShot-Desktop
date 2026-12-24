//! Universal media probing (`ffprobe`), hybrid real-time FFmpeg streaming argv construction,
//! embedded subtitle extraction, frame-exact JPEG preview extraction, and album artwork extraction.

use crate::native_engine::{MediaError, MediaResult};
use pinshot_core::{
    classify_media_asset_kind, classify_playback_strategy, lowercase_extension, MediaAssetKind,
    PlaybackStrategy,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

struct BoundedCommandOutput {
    success: bool,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

/// Runs an external `ffmpeg`/`ffprobe` process with a hard wall-clock deadline and strict
/// stdout/stderr byte caps so stalled network streams or malformed containers never hang
/// worker threads or exhaust memory.
fn run_bounded_command_output(
    cmd: &mut Command,
    timeout: Duration,
    max_stdout: usize,
    max_stderr: usize,
) -> MediaResult<BoundedCommandOutput> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd
        .spawn()
        .map_err(|e| MediaError::Plugin(format!("启动影音解析进程失败: {e}")))?;

    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();

    let out_handle = std::thread::spawn(move || -> Vec<u8> {
        let mut buf = Vec::new();
        if let Some(pipe) = stdout_pipe {
            let _ = pipe.take((max_stdout as u64).saturating_add(1)).read_to_end(&mut buf);
        }
        buf
    });
    let err_handle = std::thread::spawn(move || -> Vec<u8> {
        let mut buf = Vec::new();
        if let Some(pipe) = stderr_pipe {
            let _ = pipe.take((max_stderr as u64).saturating_add(1)).read_to_end(&mut buf);
        }
        buf
    });

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = out_handle.join();
                    let _ = err_handle.join();
                    return Err(MediaError::Plugin("影音解析超时，已安全终止子进程".to_string()));
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = out_handle.join();
                let _ = err_handle.join();
                return Err(MediaError::Plugin(format!("等待影音解析进程失败: {e}")));
            }
        }
    };

    let stdout = out_handle.join().unwrap_or_default();
    let stderr = err_handle.join().unwrap_or_default();
    if stdout.len() > max_stdout {
        return Err(MediaError::Plugin("影音解析输出超出安全体积上限，已中止".to_string()));
    }
    Ok(BoundedCommandOutput {
        success: status.success(),
        stdout,
        stderr,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ProbedAudioTrack {
    pub stream_index: u32,
    pub audio_ordinal: u32,
    pub codec: String,
    pub language: String,
    pub title: String,
    pub channels: u32,
    pub sample_rate: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ProbedEmbeddedSubtitle {
    pub stream_index: u32,
    pub sub_ordinal: u32,
    pub codec: String,
    pub language: String,
    pub title: String,
    pub is_text_based: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct UniversalMediaProbe {
    pub asset_kind: MediaAssetKind,
    pub extension: String,
    pub container_format: String,
    pub duration_ms: u64,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub video_codec: String,
    pub audio_codec: String,
    pub pixel_format: String,
    pub bitrate_bps: u64,
    pub has_video: bool,
    pub has_audio: bool,
    pub has_cover_art: bool,
    pub title_tag: String,
    pub artist_tag: String,
    pub album_tag: String,
    pub embedded_lyrics: String,
    pub audio_tracks: Vec<ProbedAudioTrack>,
    pub embedded_subtitles: Vec<ProbedEmbeddedSubtitle>,
    pub playback_strategy: PlaybackStrategy,
    pub requires_ffmpeg_plugin: bool,
}

fn configure_hidden_command(cmd: &mut Command) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = cmd;
    }
}

/// Resolves sibling `ffprobe` binary alongside a verified `ffmpeg` binary if present,
/// ensuring it resolves canonically within the same local directory (no UNC or symlink escape).
pub fn resolve_sibling_ffprobe(ffmpeg_bin: &Path) -> Option<PathBuf> {
    let dir = ffmpeg_bin.parent()?;
    let canon_dir = fs::canonicalize(dir).ok()?;
    let probe_name = if cfg!(target_os = "windows") {
        "ffprobe.exe"
    } else {
        "ffprobe"
    };
    let candidate = dir.join(probe_name);
    let raw = candidate.to_string_lossy();
    if raw.starts_with("\\\\") || raw.starts_with("//") {
        return None;
    }
    if !candidate.is_file() {
        return None;
    }
    let canon_probe = fs::canonicalize(&candidate).ok()?;
    if canon_probe.parent() == Some(canon_dir.as_path()) {
        Some(canon_probe)
    } else {
        None
    }
}

fn parse_ffprobe_rate(raw: &str) -> f64 {
    if let Some((num_s, den_s)) = raw.split_once('/') {
        let num = num_s.trim().parse::<f64>().unwrap_or(0.0);
        let den = den_s.trim().parse::<f64>().unwrap_or(1.0);
        if num.is_finite() && den.is_finite() && den > 0.0 && num > 0.0 {
            let rate = num / den;
            if rate.is_finite() {
                return rate.clamp(1.0, 240.0);
            }
        }
        return 0.0;
    }
    let val = raw.trim().parse::<f64>().unwrap_or(0.0);
    if val.is_finite() && val > 0.0 {
        val.clamp(0.0, 240.0)
    } else {
        0.0
    }
}

fn protocol_whitelist_for_input(source_input: &str) -> &'static str {
    let lower = source_input.trim().to_ascii_lowercase();
    if lower.starts_with("http://127.0.0.1:") || lower.starts_with("http://localhost:") {
        // Loopback proxy streams are plain HTTP; forbid FFmpeg from opening outbound TLS/HTTPS sockets.
        "http,tcp,pipe"
    } else if lower.starts_with("http://") || lower.starts_with("https://") {
        "http,https,tcp,tls,pipe"
    } else {
        "file,pipe"
    }
}

fn sanitize_ffmpeg_headers(extra_headers: Option<&str>) -> Option<&str> {
    let h = extra_headers?.trim();
    if h.is_empty() || h.contains('\0') {
        return None;
    }
    // Only allow safe single-line header pairs (optional trailing CRLF); reject embedded line injection
    let stripped = h.trim_end_matches(['\r', '\n']);
    if stripped.contains('\r') || stripped.contains('\n') {
        return None;
    }
    Some(h)
}

/// Parses raw `ffprobe -print_format json -show_format -show_streams` output into a rich media descriptor.
pub fn parse_ffprobe_json(
    raw_json: &str,
    path_or_url: &str,
    ffmpeg_available: bool,
) -> Result<UniversalMediaProbe, String> {
    let parsed: serde_json::Value =
        serde_json::from_str(raw_json).map_err(|e| format!("解析 ffprobe JSON 失败: {e}"))?;
    let ext = lowercase_extension(path_or_url);
    let mut info = UniversalMediaProbe {
        asset_kind: classify_media_asset_kind(path_or_url),
        extension: ext.clone(),
        ..Default::default()
    };

    if let Some(fmt) = parsed.get("format") {
        info.container_format = fmt
            .get("format_name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if let Some(dur_s) = fmt.get("duration").and_then(|v| v.as_str()) {
            if let Ok(sec) = dur_s.parse::<f64>() {
                if sec.is_finite() && sec > 0.0 {
                    info.duration_ms = (sec * 1000.0).round() as u64;
                }
            }
        }
        if let Some(br_s) = fmt.get("bit_rate").and_then(|v| v.as_str()) {
            info.bitrate_bps = br_s.parse::<u64>().unwrap_or(0);
        }
        if let Some(tags) = fmt.get("tags") {
            let pick_tag = |k: &str| {
                tags.get(k)
                    .or_else(|| tags.get(k.to_ascii_uppercase()))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string()
            };
            info.title_tag = pick_tag("title");
            info.artist_tag = pick_tag("artist");
            info.album_tag = pick_tag("album");
            if let Some(obj) = tags.as_object() {
                for (k, v) in obj {
                    let kl = k.to_ascii_lowercase();
                    if kl == "lyrics"
                        || kl.starts_with("lyrics-")
                        || kl == "unsyncedlyrics"
                        || kl == "uslt"
                        || kl == "sylt"
                    {
                        if let Some(s) = v.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                            info.embedded_lyrics = s.to_string();
                            break;
                        }
                    }
                }
            }
        }
    }

    let mut audio_ord = 0u32;
    let mut sub_ord = 0u32;
    if let Some(streams) = parsed.get("streams").and_then(|v| v.as_array()) {
        for st in streams {
            let ctype = st.get("codec_type").and_then(|v| v.as_str()).unwrap_or("");
            let codec = st
                .get("codec_name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let stream_index = st.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            let attached_pic = st
                .pointer("/disposition/attached_pic")
                .and_then(|v| v.as_i64())
                .unwrap_or(0)
                == 1;

            match ctype {
                "video" if attached_pic => {
                    info.has_cover_art = true;
                }
                "video" => {
                    if !info.has_video {
                        info.has_video = true;
                        info.asset_kind = MediaAssetKind::Video;
                        info.video_codec = codec;
                        info.width = st.get("width").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                        info.height = st.get("height").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                        info.pixel_format = st
                            .get("pix_fmt")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        let avg_fps = st
                            .get("avg_frame_rate")
                            .and_then(|v| v.as_str())
                            .map(parse_ffprobe_rate)
                            .unwrap_or(0.0);
                        let fps = if avg_fps > 0.0 {
                            avg_fps
                        } else {
                            st.get("r_frame_rate")
                                .and_then(|v| v.as_str())
                                .map(parse_ffprobe_rate)
                                .unwrap_or(0.0)
                        };
                        if fps > 0.0 {
                            info.fps = fps;
                        }
                    }
                }
                "audio" => {
                    if !info.has_audio {
                        info.has_audio = true;
                        info.audio_codec = codec.clone();
                    }
                    let lang = st
                        .pointer("/tags/language")
                        .and_then(|v| v.as_str())
                        .unwrap_or("und")
                        .to_string();
                    let title = st
                        .pointer("/tags/title")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let channels = st.get("channels").and_then(|v| v.as_u64()).unwrap_or(2) as u32;
                    let sample_rate = st
                        .get("sample_rate")
                        .and_then(|v| v.as_str())
                        .and_then(|s| s.parse::<u32>().ok())
                        .unwrap_or(48000);
                    info.audio_tracks.push(ProbedAudioTrack {
                        stream_index,
                        audio_ordinal: audio_ord,
                        codec,
                        language: lang,
                        title,
                        channels,
                        sample_rate,
                    });
                    audio_ord += 1;
                }
                "subtitle" => {
                    let lang = st
                        .pointer("/tags/language")
                        .and_then(|v| v.as_str())
                        .unwrap_or("und")
                        .to_string();
                    let title = st
                        .pointer("/tags/title")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let is_text_based = matches!(
                        codec.as_str(),
                        "subrip" | "srt" | "ass" | "ssa" | "webvtt" | "mov_text" | "text"
                    );
                    info.embedded_subtitles.push(ProbedEmbeddedSubtitle {
                        stream_index,
                        sub_ordinal: sub_ord,
                        codec,
                        language: lang,
                        title,
                        is_text_based,
                    });
                    sub_ord += 1;
                }
                _ => {}
            }
        }
    }

    if !info.has_video && info.has_audio {
        info.asset_kind = MediaAssetKind::Audio;
    }
    if info.has_video && info.fps <= 0.0 {
        info.fps = 24.0;
    }

    let strat = classify_playback_strategy(
        &ext,
        if info.video_codec.is_empty() {
            None
        } else {
            Some(info.video_codec.as_str())
        },
        if info.audio_codec.is_empty() {
            None
        } else {
            Some(info.audio_codec.as_str())
        },
        if info.pixel_format.is_empty() {
            None
        } else {
            Some(info.pixel_format.as_str())
        },
    );
    info.playback_strategy = strat;
    info.requires_ffmpeg_plugin = strat != PlaybackStrategy::DirectNative && !ffmpeg_available;
    Ok(info)
}

/// Probes any local or remote video/audio file. Uses sibling `ffprobe` when available,
/// falling back cleanly to heuristic extension classification when FFmpeg is not installed yet.
pub fn probe_media_universal(
    ffmpeg_bin: Option<&Path>,
    path_or_url: &str,
    extra_headers: Option<&str>,
) -> UniversalMediaProbe {
    if let Some(ff) = ffmpeg_bin {
        if let Some(ffprobe) = resolve_sibling_ffprobe(ff) {
            let mut cmd = Command::new(ffprobe);
            configure_hidden_command(&mut cmd);
            cmd.args([
                "-v",
                "quiet",
                "-protocol_whitelist",
                protocol_whitelist_for_input(path_or_url),
                "-print_format",
                "json",
                "-show_format",
                "-show_streams",
            ]);
            if let Some(hdrs) = sanitize_ffmpeg_headers(extra_headers) {
                cmd.args(["-headers", hdrs]);
            }
            cmd.args(["-i", path_or_url]);
            if let Ok(out) = run_bounded_command_output(
                &mut cmd,
                Duration::from_secs(15),
                4 * 1024 * 1024,
                256 * 1024,
            ) {
                if out.success {
                    let stdout = String::from_utf8_lossy(&out.stdout);
                    if let Ok(probed) = parse_ffprobe_json(&stdout, path_or_url, true) {
                        return probed;
                    }
                }
            }
        }
    }

    let ext = lowercase_extension(path_or_url);
    let kind = classify_media_asset_kind(path_or_url);
    let strat = classify_playback_strategy(&ext, None, None, None);
    UniversalMediaProbe {
        asset_kind: kind,
        extension: ext,
        has_video: kind == MediaAssetKind::Video,
        has_audio: true,
        fps: if kind == MediaAssetKind::Video { 24.0 } else { 0.0 },
        playback_strategy: strat,
        requires_ffmpeg_plugin: strat != PlaybackStrategy::DirectNative && ffmpeg_bin.is_none(),
        ..Default::default()
    }
}

/// Builds zero-shell-injection FFmpeg argv for live fragmented-MP4 video or AAC/FLAC audio streaming.
pub fn build_live_stream_ffmpeg_args(
    source_input: &str,
    strategy: PlaybackStrategy,
    is_audio_only: bool,
    start_sec: f64,
    audio_track_ordinal: u32,
    extra_headers: Option<&str>,
) -> Vec<String> {
    let mut args = vec![
        "-loglevel".to_string(),
        "error".to_string(),
        "-protocol_whitelist".to_string(),
        protocol_whitelist_for_input(source_input).to_string(),
    ];
    if let Some(hdrs) = sanitize_ffmpeg_headers(extra_headers) {
        args.push("-headers".to_string());
        args.push(hdrs.to_string());
    }
    if start_sec.is_finite() && start_sec > 0.05 {
        args.push("-ss".to_string());
        args.push(format!("{start_sec:.3}"));
    }
    args.push("-i".to_string());
    args.push(source_input.to_string());

    if is_audio_only {
        args.extend([
            "-vn".to_string(),
            "-map".to_string(),
            format!("0:a:{audio_track_ordinal}?"),
            "-c:a".to_string(),
            "flac".to_string(),
            "-f".to_string(),
            "flac".to_string(),
            "pipe:1".to_string(),
        ]);
        return args;
    }

    args.extend([
        "-map".to_string(),
        "0:v:0".to_string(),
        "-map".to_string(),
        format!("0:a:{audio_track_ordinal}?"),
    ]);

    match strategy {
        PlaybackStrategy::FfmpegRemux => {
            args.extend(["-c:v".to_string(), "copy".to_string()]);
        }
        _ => {
            args.extend([
                "-c:v".to_string(),
                "libx264".to_string(),
                "-preset".to_string(),
                "ultrafast".to_string(),
                "-tune".to_string(),
                "zerolatency".to_string(),
                "-crf".to_string(),
                "22".to_string(),
                "-pix_fmt".to_string(),
                "yuv420p".to_string(),
            ]);
        }
    }

    args.extend([
        "-c:a".to_string(),
        "aac".to_string(),
        "-b:a".to_string(),
        "192k".to_string(),
        "-ac".to_string(),
        "2".to_string(),
        "-f".to_string(),
        "mp4".to_string(),
        "-movflags".to_string(),
        "frag_keyframe+empty_moov+default_base_moof".to_string(),
        "pipe:1".to_string(),
    ]);
    args
}

/// Extracts an embedded text subtitle track (SRT/ASS/MOV_TEXT) from MKV/MP4 directly as UTF-8 text.
pub fn extract_embedded_subtitle_ffmpeg(
    ffmpeg_bin: &Path,
    source_input: &str,
    sub_ordinal: u32,
    preferred_format: &str,
    extra_headers: Option<&str>,
) -> MediaResult<String> {
    let out_fmt = if preferred_format.eq_ignore_ascii_case("ass")
        || preferred_format.eq_ignore_ascii_case("ssa")
    {
        "ass"
    } else {
        "srt"
    };
    let mut cmd = Command::new(ffmpeg_bin);
    configure_hidden_command(&mut cmd);
    cmd.args([
        "-loglevel",
        "error",
        "-protocol_whitelist",
        protocol_whitelist_for_input(source_input),
    ]);
    if let Some(hdrs) = sanitize_ffmpeg_headers(extra_headers) {
        cmd.args(["-headers", hdrs]);
    }
    cmd.args([
        "-i",
        source_input,
        "-map",
        &format!("0:s:{sub_ordinal}"),
        "-f",
        out_fmt,
        "pipe:1",
    ]);
    let out = run_bounded_command_output(
        &mut cmd,
        Duration::from_secs(30),
        16 * 1024 * 1024,
        256 * 1024,
    )
    .map_err(|e| MediaError::Plugin(format!("提取内嵌字幕失败: {e}")))?;
    if !out.success {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(MediaError::Plugin(format!(
            "无法提取该内嵌字幕轨（可能为图片型 PGS/VobSub 字幕）: {}",
            stderr.lines().next_back().unwrap_or("unknown")
        )));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Extracts a single JPEG frame at `timestamp_ms` for timeline hover preview or exact frame stepping.
pub fn extract_frame_jpeg_ffmpeg(
    ffmpeg_bin: &Path,
    source_input: &str,
    timestamp_ms: u64,
    max_width: u32,
    extra_headers: Option<&str>,
) -> MediaResult<Vec<u8>> {
    let sec = (timestamp_ms as f64) / 1000.0;
    let clamped_w = max_width.clamp(160, 1280);
    let mut cmd = Command::new(ffmpeg_bin);
    configure_hidden_command(&mut cmd);
    cmd.args([
        "-loglevel",
        "error",
        "-protocol_whitelist",
        protocol_whitelist_for_input(source_input),
    ]);
    if let Some(hdrs) = sanitize_ffmpeg_headers(extra_headers) {
        cmd.args(["-headers", hdrs]);
    }
    cmd.args([
        "-ss",
        &format!("{sec:.3}"),
        "-i",
        source_input,
        "-frames:v",
        "1",
        "-vf",
        &format!("scale=min({clamped_w}\\,iw):-2"),
        "-q:v",
        "4",
        "-f",
        "image2pipe",
        "-vcodec",
        "mjpeg",
        "pipe:1",
    ]);
    let out = run_bounded_command_output(
        &mut cmd,
        Duration::from_secs(15),
        8 * 1024 * 1024,
        256 * 1024,
    )
    .map_err(|e| MediaError::Plugin(format!("抽帧预览失败: {e}")))?;
    if !out.success || out.stdout.len() < 128 {
        return Err(MediaError::Plugin("未能提取该时间点的视频帧".to_string()));
    }
    Ok(out.stdout)
}

/// Extracts embedded album cover JPEG from audio files (MP3 / FLAC / M4A / OGG).
pub fn extract_embedded_cover_jpeg_ffmpeg(
    ffmpeg_bin: &Path,
    local_audio_path: &Path,
) -> MediaResult<Vec<u8>> {
    let mut cmd = Command::new(ffmpeg_bin);
    configure_hidden_command(&mut cmd);
    cmd.args(["-loglevel", "error", "-protocol_whitelist", "file,pipe", "-i"])
        .arg(local_audio_path)
        .args(["-an", "-vcodec", "mjpeg", "-frames:v", "1", "-f", "image2pipe", "pipe:1"]);
    let out = run_bounded_command_output(
        &mut cmd,
        Duration::from_secs(15),
        8 * 1024 * 1024,
        256 * 1024,
    )
    .map_err(|e| MediaError::Plugin(format!("提取音频封面失败: {e}")))?;
    if !out.success || out.stdout.len() < 128 {
        return Err(MediaError::Plugin("该音频文件不含内嵌专辑封面".to_string()));
    }
    Ok(out.stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ffprobe_mkv_streams_and_builds_live_stream_args() {
        let json = r#"{
          "format": {
            "format_name": "matroska,webm",
            "duration": "7245.5",
            "bit_rate": "12500000",
            "tags": {"title": "Blade Runner 2049"}
          },
          "streams": [
            {"index": 0, "codec_type": "video", "codec_name": "hevc", "width": 3840, "height": 2160, "pix_fmt": "yuv420p10le", "avg_frame_rate": "24000/1001"},
            {"index": 1, "codec_type": "audio", "codec_name": "dts", "channels": 6, "sample_rate": "48000", "tags": {"language": "eng", "title": "English DTS-HD"}},
            {"index": 2, "codec_type": "subtitle", "codec_name": "ass", "tags": {"language": "chi", "title": "简体特效双语"}}
          ]
        }"#;
        let probed = parse_ffprobe_json(json, "movie.mkv", true).expect("parse");
        assert_eq!(probed.width, 3840);
        assert_eq!(probed.height, 2160);
        assert!((probed.fps - 23.976).abs() < 0.05);
        assert_eq!(probed.playback_strategy, PlaybackStrategy::FfmpegTranscode);
        assert_eq!(probed.audio_tracks.len(), 1);
        assert_eq!(probed.embedded_subtitles.len(), 1);
        assert!(probed.embedded_subtitles[0].is_text_based);

        let args = build_live_stream_ffmpeg_args(
            "movie.mkv",
            PlaybackStrategy::FfmpegRemux,
            false,
            125.5,
            0,
            None,
        );
        assert!(args.contains(&"-c:v".to_string()));
        assert!(args.contains(&"copy".to_string()));
        assert!(args.contains(&"frag_keyframe+empty_moov+default_base_moof".to_string()));

        let audio_args = build_live_stream_ffmpeg_args(
            "album.ape",
            PlaybackStrategy::FfmpegTranscode,
            true,
            10.0,
            0,
            None,
        );
        assert!(audio_args.contains(&"flac".to_string()));
    }
}
