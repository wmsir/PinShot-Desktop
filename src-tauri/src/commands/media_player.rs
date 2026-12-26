//! Tauri async commands for PinShot Universal Media Player, Offline AI Whisper Bilingual Subtitles
//! & Intensive Study, Cloud Drive / NAS Media Sources & Poster Wall Scraper, and External Fonts.

use crate::commands::translate::{
    call_translation_provider, translate_cues_with_zero_config_fallback,
};
use crate::media_stream_server::{build_safe_media_http_client, ArtAssetTarget, StreamTicketTarget};
use crate::state::AppState;
use crate::windows;
use base64::{engine::general_purpose::STANDARD as BASE64_STD, Engine as _};
use pinshot_core::{
    build_emby_image_url, build_emby_items_url, build_emby_stream_url,
    canonical_media_source_presets, classify_media_asset_kind, export_bilingual_ass,
    export_bilingual_lrc, export_bilingual_srt, export_vocab_anki_tsv, export_vocab_markdown, is_font_extension,
    is_playable_media_path, lookup_word_offline, lowercase_extension, match_sidecar_assets,
    normalize_chinese_script_for_target, normalize_smb_unc_path, parse_chinese_script_target,
    parse_emby_items_json, parse_media_filename, parse_nfo_xml, parse_subtitle_text,
    parse_webdav_propfind_xml, BilingualSubtitleCue, ChineseScriptTarget, MediaAssetKind,
    MediaPosterItem, MediaSidecarTrack, MediaSourceConfig, MediaSourceKind, MediaSourcePreset,
    ParsedSubtitleDocument, PlaybackStrategy, ProFeatureKey, RemoteDirEntry, ScrapedMediaType,
    VocabCardItem, WordLookupResult, APP_VERSION,
};
use pinshot_media::{
    canonical_whisper_models, compute_whisper_audio_ctx, extract_embedded_subtitle_ffmpeg,
    optimal_whisper_threads, probe_media_universal, ProbedAudioTrack, ProbedEmbeddedSubtitle,
    WhisperEngineStatus, WhisperPluginManager, WhisperTranscribeOptions,
};
use pinshot_platform::{keyring_delete_secret, keyring_get_secret, keyring_set_secret, now_epoch_ms};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, OnceLock};
use tauri::{AppHandle, Emitter, Manager, State};

const MAX_SUBTITLE_TEXT_BYTES: usize = 16 * 1024 * 1024;
const MAX_REMOTE_METADATA_BYTES: usize = 16 * 1024 * 1024;
const MAX_FONT_FILE_BYTES: u64 = 32 * 1024 * 1024;
const MAX_CUSTOM_BG_BYTES: u64 = 16 * 1024 * 1024;
const MAX_CUSTOM_BG_DIM: u32 = 2560;
const MAX_CUSTOM_BG_DECODE_DIM: u32 = 16_384;
const MAX_CUSTOM_BG_DECODE_PIXELS: u64 = 64_000_000;
const MAX_WHISPER_RUNTIME_ZIP_BYTES: u64 = 96 * 1024 * 1024;
const MAX_SUBTITLE_TRANSLATE_CUES: usize = 2_000;
const MAX_SUBTITLE_CUE_CHARS: usize = 1_000;

fn is_allowed_https_download_url(url: &reqwest::Url) -> bool {
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    let lower = host.to_ascii_lowercase();
    let unbracketed = lower.trim_matches(['[', ']']);
    !unbracketed.is_empty()
        && unbracketed != "localhost"
        && !unbracketed.ends_with(".localhost")
        && !unbracketed.ends_with(".local")
        && !unbracketed.ends_with(".internal")
        && unbracketed.parse::<std::net::IpAddr>().is_err()
}

fn shared_https_download_client() -> Result<&'static reqwest::Client, String> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            let redirect_policy = reqwest::redirect::Policy::custom(|attempt| {
                if attempt.previous().len() >= 5 {
                    return attempt.error("重定向次数过多");
                }
                if !is_allowed_https_download_url(attempt.url()) {
                    return attempt.error("重定向目标不是安全的 HTTPS 地址");
                }
                attempt.follow()
            });
            reqwest::Client::builder()
                .connect_timeout(std::time::Duration::from_secs(18))
                .read_timeout(std::time::Duration::from_secs(60))
                .redirect(redirect_policy)
                .user_agent(format!("PinShot-Desktop/{APP_VERSION} (https://fwpt.cn)"))
                .build()
                .map_err(|e| format!("初始化安全下载客户端失败: {e}"))
        })
        .as_ref()
        .map_err(|e| e.clone())
}

fn shared_media_http_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| build_safe_media_http_client(20))
}

fn is_unc_path_str(raw: &str) -> bool {
    let lower = raw.to_ascii_lowercase();
    raw.starts_with("\\\\")
        || raw.starts_with("//")
        || lower.starts_with("\\\\?\\unc\\")
        || lower.starts_with("//?/unc/")
}

fn detect_bg_image_format(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() >= 8 && &bytes[..8] == b"\x89PNG\r\n\x1a\n" {
        return Some("png");
    }
    if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        return Some("jpg");
    }
    if bytes.len() >= 6 && (&bytes[..6] == b"GIF87a" || &bytes[..6] == b"GIF89a") {
        return Some("gif");
    }
    if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("webp");
    }
    if bytes.len() >= 2 && &bytes[..2] == b"BM" {
        return Some("bmp");
    }
    if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
        let brand_window = &bytes[8..bytes.len().min(32)];
        if brand_window
            .windows(4)
            .any(|w| matches!(w, b"avif" | b"avis" | b"mif1" | b"miaf"))
        {
            return Some("avif");
        }
    }
    None
}

fn sanitize_bg_display_name(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_control())
        .take(120)
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "wallpaper".to_string()
    } else {
        trimmed.to_string()
    }
}

fn optimize_custom_bg_image(
    raw_bytes: Vec<u8>,
    detected_ext: &'static str,
) -> Result<(Vec<u8>, &'static str), String> {
    // Keep animated GIF and AVIF verbatim after magic-byte verification
    if detected_ext == "gif" || detected_ext == "avif" {
        return Ok((raw_bytes, detected_ext));
    }
    let fmt = match detected_ext {
        "png" => image::ImageFormat::Png,
        "jpg" => image::ImageFormat::Jpeg,
        "webp" => image::ImageFormat::WebP,
        "bmp" => image::ImageFormat::Bmp,
        _ => return Err("不支持的图片格式".to_string()),
    };
    let reader = image::ImageReader::with_format(std::io::Cursor::new(&raw_bytes), fmt);
    let (w, h) = reader
        .into_dimensions()
        .map_err(|_| "所选图片文件已损坏或内容无效，请重新选择有效图片".to_string())?;
    if w == 0
        || h == 0
        || w > MAX_CUSTOM_BG_DECODE_DIM
        || h > MAX_CUSTOM_BG_DECODE_DIM
        || (w as u64).saturating_mul(h as u64) > MAX_CUSTOM_BG_DECODE_PIXELS
    {
        return Err("图片分辨率超出安全上限（最大支持 16384×16384 / 6400 万像素）".to_string());
    }

    // Small, already-right-sized JPEG/PNG/WebP assets can be stored directly without re-encoding
    let needs_downscale = w.max(h) > MAX_CUSTOM_BG_DIM;
    let needs_recompress = detected_ext == "bmp" || raw_bytes.len() > 2 * 1024 * 1024;
    if !needs_downscale && !needs_recompress {
        return Ok((raw_bytes, detected_ext));
    }

    let img = image::load_from_memory_with_format(&raw_bytes, fmt)
        .map_err(|_| "解码背景图片失败，请更换其他图片".to_string())?;
    let resized = if needs_downscale {
        img.resize(
            MAX_CUSTOM_BG_DIM,
            MAX_CUSTOM_BG_DIM,
            image::imageops::FilterType::Triangle,
        )
    } else {
        img
    };

    if resized.color().has_alpha() {
        let mut out = Vec::new();
        resized
            .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
            .map_err(|e| format!("压缩背景图片失败: {e}"))?;
        if out.len() as u64 <= MAX_CUSTOM_BG_BYTES {
            return Ok((out, "png"));
        }
    }

    let rgb = resized.to_rgb8();
    let mut out = Vec::new();
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 88);
    enc.encode_image(&rgb)
        .map_err(|e| format!("编码优化背景图片失败: {e}"))?;
    Ok((out, "jpg"))
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct MediaCustomBgInfo {
    pub installed: bool,
    pub file_name: String,
    pub image_url: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct MediaCustomBgMeta {
    file_name: String,
    stored_name: String,
}

fn is_supported_bg_image_ext(ext: &str) -> bool {
    matches!(
        ext.trim().trim_start_matches('.').to_ascii_lowercase().as_str(),
        "png" | "jpg" | "jpeg" | "jpe" | "jfif" | "webp" | "gif" | "bmp" | "avif"
    )
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct RegisteredFontAsset {
    pub id: String,
    pub family_name: String,
    pub file_name: String,
    pub font_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct MediaPlayerSession {
    pub session_id: String,
    pub ticket_id: String,
    pub poster_item_id: String,
    pub title: String,
    pub file_name: String,
    pub extension: String,
    pub asset_kind: MediaAssetKind,
    pub source_kind: MediaSourceKind,
    pub source_id: String,
    pub file_path_or_uri: String,
    pub stream_url: String,
    pub transcode_base_url: String,
    pub frame_preview_base_url: String,
    pub cover_art_url: String,
    pub playback_strategy: PlaybackStrategy,
    pub requires_ffmpeg_plugin: bool,
    pub duration_ms: u64,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub video_codec: String,
    pub audio_codec: String,
    pub bitrate_bps: u64,
    pub title_tag: String,
    pub artist_tag: String,
    pub album_tag: String,
    pub resume_position_ms: u64,
    pub audio_tracks: Vec<ProbedAudioTrack>,
    pub embedded_subtitles: Vec<ProbedEmbeddedSubtitle>,
    pub sidecar_subtitles: Vec<MediaSidecarTrack>,
    pub registered_fonts: Vec<RegisteredFontAsset>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WhisperChunkEventPayload {
    pub session_id: String,
    pub chunk_index: u32,
    pub chunk_offset_ms: u64,
    pub progress_pct: u8,
    pub finished: bool,
    pub cues: Vec<BilingualSubtitleCue>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WhisperDownloadProgressPayload {
    pub model_id: String,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub percent: u8,
    pub status: String,
}

fn is_valid_source_id(id: &str) -> bool {
    let t = id.trim();
    !t.is_empty()
        && t.len() <= 64
        && t.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn sanitize_font_family_name(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(c, '"' | '\'' | ';' | '\\' | '{' | '}' | '(' | ')' | '<' | '>')
        })
        .take(64)
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "ExternalSubFont".to_string()
    } else {
        trimmed.to_string()
    }
}

fn has_header_injection_chars(s: &str) -> bool {
    s.chars().any(|c| c == '\r' || c == '\n' || c == '\0')
}

/// Returns `true` only when `target_url` and `source_endpoint` share the exact `(scheme, host, port)` origin.
fn urls_share_origin(target_url: &str, source_endpoint: &str) -> bool {
    let (Ok(a), Ok(b)) = (
        reqwest::Url::parse(target_url.trim()),
        reqwest::Url::parse(source_endpoint.trim()),
    ) else {
        return false;
    };
    a.scheme() == b.scheme()
        && a.host_str() == b.host_str()
        && a.port_or_known_default() == b.port_or_known_default()
}

async fn read_bounded_response_text(
    mut resp: reqwest::Response,
    max_bytes: usize,
) -> Result<String, String> {
    let mut buf = Vec::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("读取远程响应数据中断: {e}"))?
    {
        if buf.len().saturating_add(chunk.len()) > max_bytes {
            return Err(format!("远程响应体积超过安全上限（{} MB）", max_bytes / (1024 * 1024)));
        }
        buf.extend_from_slice(&chunk);
    }
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

fn keyring_key_for_media_source(source_id: &str) -> String {
    let clean: String = source_id
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .take(64)
        .collect();
    format!("media_source_secret_v1_{clean}")
}

fn load_media_source_secret(app_data_dir: &Path, source_id: &str) -> String {
    if !is_valid_source_id(source_id) {
        return String::new();
    }
    keyring_get_secret(&keyring_key_for_media_source(source_id), Some(app_data_dir))
        .unwrap_or_default()
}

fn build_basic_auth_header(username: &str, secret: &str) -> Option<(String, String)> {
    if (username.trim().is_empty() && secret.trim().is_empty())
        || has_header_injection_chars(username)
        || has_header_injection_chars(secret)
    {
        return None;
    }
    let creds = format!("{}:{}", username.trim(), secret);
    Some((
        "Authorization".to_string(),
        format!("Basic {}", BASE64_STD.encode(creds.as_bytes())),
    ))
}

fn build_emby_auth_header(secret: &str) -> Option<(String, String)> {
    let trimmed = secret.trim();
    if trimmed.is_empty() || has_header_injection_chars(trimmed) {
        None
    } else {
        Some(("X-Emby-Token".to_string(), trimmed.to_string()))
    }
}

struct TempPathGuard(Option<PathBuf>);
impl Drop for TempPathGuard {
    fn drop(&mut self) {
        if let Some(p) = self.0.take() {
            let _ = fs::remove_file(p);
        }
    }
}

fn in_flight_whisper_downloads() -> &'static Mutex<HashSet<String>> {
    static LOCK: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(HashSet::new()))
}

struct DownloadFlightGuard(String);
impl Drop for DownloadFlightGuard {
    fn drop(&mut self) {
        if let Ok(mut set) = in_flight_whisper_downloads().lock() {
            set.remove(&self.0);
        }
    }
}

fn is_valid_ggml_or_gguf_header(prefix: &[u8]) -> bool {
    if prefix.len() < 4 {
        return false;
    }
    matches!(
        &prefix[..4],
        b"lmgg" | b"ggml" | b"fmgg" | b"ggmf" | b"tjgg" | b"ggjt" | b"GGUF" | b"FUGG"
    )
}

async fn ensure_media_pro_or_paywall(
    app: &AppHandle,
    feature: ProFeatureKey,
    label: &str,
) -> Result<(), String> {
    let app_chk = app.clone();
    let unlocked = tauri::async_runtime::spawn_blocking(move || {
        app_chk.state::<AppState>().is_pro_feature_unlocked(feature)
    })
    .await
    .map_err(|e| format!("校验授权失败: {e}"))?;
    if unlocked {
        return Ok(());
    }
    let app_pw = app.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        let st = app_pw.state::<AppState>();
        st.track_paywall_view(Some(feature));
        if let Ok(mut trig) = st.active_paywall_trigger.lock() {
            *trig = Some(feature);
        };
    })
    .await;
    let _ = windows::open_paywall_window(app);
    Err(format!("「{label}」为 PinShot Pro 专业版功能"))
}

fn collect_local_sibling_paths(media_path: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let Some(parent) = media_path.parent() else {
        return out;
    };
    let Ok(canon_parent) = fs::canonicalize(parent) else {
        return out;
    };
    let push_if_safe = |p: PathBuf, dst: &mut Vec<String>| {
        if let Ok(sm) = fs::symlink_metadata(&p) {
            if sm.file_type().is_symlink() || !sm.is_file() {
                return;
            }
            if let Ok(canon) = fs::canonicalize(&p) {
                if canon.starts_with(&canon_parent) {
                    dst.push(canon.to_string_lossy().into_owned());
                }
            }
        }
    };
    if let Ok(entries) = fs::read_dir(&canon_parent) {
        for entry in entries.flatten() {
            let p = entry.path();
            if let Ok(sm) = fs::symlink_metadata(&p) {
                if sm.file_type().is_symlink() {
                    continue;
                }
                if sm.is_file() {
                    push_if_safe(p, &mut out);
                } else if sm.is_dir() {
                    let dname = entry.file_name().to_string_lossy().to_ascii_lowercase();
                    if dname == "fonts" || dname == "font" || dname == "subtitles" || dname == "subs" {
                        if let Ok(sub_entries) = fs::read_dir(&p) {
                            for se in sub_entries.flatten() {
                                push_if_safe(se.path(), &mut out);
                            }
                        }
                    }
                }
            }
        }
    }
    out
}

/// Internal helper invoked both by Tauri command and by OS file-open / CLI launch events.
pub async fn open_local_media_in_player_internal(
    app: &AppHandle,
    path_str: String,
    open_window: bool,
) -> Result<MediaPlayerSession, String> {
    open_local_media_with_meta(app, path_str, open_window, None, None).await
}

async fn open_local_media_with_meta(
    app: &AppHandle,
    path_str: String,
    open_window: bool,
    poster_item_id: Option<String>,
    resume_override_ms: Option<u64>,
) -> Result<MediaPlayerSession, String> {
    let path = PathBuf::from(path_str.trim());
    if !path.is_file() {
        return Err(format!("媒体文件不存在: {}", path.display()));
    }
    if !is_playable_media_path(&path_str) {
        return Err("不支持的文件类型，请选择视频或音频文件".to_string());
    }

    let state = app.state::<AppState>();
    let app_ff = app.clone();
    let ff_bin = tauri::async_runtime::spawn_blocking(move || {
        app_ff.state::<AppState>().media_manager.verified_ffmpeg_binary()
    })
    .await
    .unwrap_or(None);
    state.media_stream_server.update_ffmpeg_binary(ff_bin.clone());
    let _port = state.media_stream_server.ensure_started().await?;
    let base_url = state
        .media_stream_server
        .base_url()
        .ok_or_else(|| "本地媒体流服务尚未就绪".to_string())?;

    let path_for_probe = path.clone();
    let ff_for_probe = ff_bin.clone();
    let (probe, siblings, parsed_name) = tauri::async_runtime::spawn_blocking(move || {
        let path_s = path_for_probe.to_string_lossy().into_owned();
        let probe = probe_media_universal(ff_for_probe.as_deref(), &path_s, None);
        let siblings = collect_local_sibling_paths(&path_for_probe);
        let parsed = parse_media_filename(&path_s);
        (probe, siblings, parsed)
    })
    .await
    .map_err(|e| format!("探测媒体文件失败: {e}"))?;

    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("media")
        .to_string();
    let ext = lowercase_extension(&file_name);
    let is_audio_only = probe.asset_kind == MediaAssetKind::Audio;
    let sidecars = match_sidecar_assets(&file_name, &siblings, "local", false);

    let ticket_id = state.media_stream_server.register_ticket(
        StreamTicketTarget::LocalFile {
            path: path.clone(),
            extension: ext.clone(),
            is_audio_only,
            strategy: probe.playback_strategy,
        },
    );

    let stream_url = if probe.playback_strategy == PlaybackStrategy::DirectNative {
        format!("{base_url}/direct/{ticket_id}")
    } else {
        format!("{base_url}/transcode/{ticket_id}?t=0&audio=0")
    };
    let transcode_base_url = format!("{base_url}/transcode/{ticket_id}");
    let frame_preview_base_url = format!("{base_url}/frame/{ticket_id}");

    let cover_art_url = if let Some(poster) = sidecars.poster_path {
        let art_id = state
            .media_stream_server
            .register_art(ArtAssetTarget::LocalImage(PathBuf::from(poster)));
        format!("{base_url}/art/{art_id}")
    } else if probe.has_cover_art {
        let art_id = state
            .media_stream_server
            .register_art(ArtAssetTarget::EmbeddedAudioCover(path.clone()));
        format!("{base_url}/art/{art_id}")
    } else {
        String::new()
    };

    let mut registered_fonts = Vec::new();
    for fpath_s in &sidecars.fonts {
        let fp = PathBuf::from(fpath_s);
        let fname = fp
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("font.ttf")
            .to_string();
        let family = sanitize_font_family_name(
            fp.file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("CustomSubFont"),
        );
        let fid = state.media_stream_server.register_font(fp);
        registered_fonts.push(RegisteredFontAsset {
            id: fid.clone(),
            family_name: family,
            file_name: fname,
            font_url: format!("{base_url}/font/{fid}"),
        });
    }

    let resume_ms = resume_override_ms.unwrap_or_else(|| {
        state
            .poster_wall_items
            .lock()
            .ok()
            .and_then(|items| {
                items
                    .iter()
                    .find(|it| it.file_path_or_uri == path_str)
                    .map(|it| it.resume_position_ms)
            })
            .unwrap_or(0)
    });

    let title = if !probe.title_tag.is_empty() {
        probe.title_tag.clone()
    } else {
        parsed_name.clean_title
    };

    let session = MediaPlayerSession {
        session_id: format!("mps_{}", uuid::Uuid::new_v4().simple()),
        ticket_id,
        poster_item_id: poster_item_id.unwrap_or_default(),
        title,
        file_name,
        extension: ext,
        asset_kind: probe.asset_kind,
        source_kind: MediaSourceKind::LocalFolder,
        source_id: "local".to_string(),
        file_path_or_uri: path_str,
        stream_url,
        transcode_base_url,
        frame_preview_base_url,
        cover_art_url,
        playback_strategy: probe.playback_strategy,
        requires_ffmpeg_plugin: probe.requires_ffmpeg_plugin,
        duration_ms: probe.duration_ms,
        width: probe.width,
        height: probe.height,
        fps: probe.fps,
        video_codec: probe.video_codec,
        audio_codec: probe.audio_codec,
        bitrate_bps: probe.bitrate_bps,
        title_tag: probe.title_tag,
        artist_tag: probe.artist_tag,
        album_tag: probe.album_tag,
        resume_position_ms: resume_ms,
        audio_tracks: probe.audio_tracks,
        embedded_subtitles: probe.embedded_subtitles,
        sidecar_subtitles: sidecars.subtitles,
        registered_fonts,
    };

    if let Ok(mut guard) = state.active_media_player.lock() {
        *guard = Some(session.clone());
    }
    let _ = app.emit("media-player-session-updated", &session);

    if open_window {
        windows::open_media_player_window(app)?;
    }
    Ok(session)
}

#[tauri::command]
pub async fn open_media_file_in_player(
    app: AppHandle,
    path: String,
    open_window: Option<bool>,
) -> Result<MediaPlayerSession, String> {
    open_local_media_in_player_internal(&app, path, open_window.unwrap_or(false)).await
}

#[tauri::command]
pub async fn open_poster_item_in_player(
    app: AppHandle,
    state: State<'_, AppState>,
    item_id: String,
    open_window: Option<bool>,
) -> Result<MediaPlayerSession, String> {
    let item = state
        .poster_wall_items
        .lock()
        .map_err(|_| "poster wall lock poisoned".to_string())?
        .iter()
        .find(|it| it.id == item_id)
        .cloned()
        .ok_or_else(|| "海报墙中未找到该片源条目".to_string())?;

    if matches!(item.source_kind, MediaSourceKind::LocalFolder | MediaSourceKind::Smb) {
        return open_local_media_with_meta(
            &app,
            item.file_path_or_uri.clone(),
            open_window.unwrap_or(false),
            Some(item.id.clone()),
            Some(item.resume_position_ms),
        )
        .await;
    }

    let source = state
        .media_sources
        .lock()
        .map_err(|_| "media sources lock poisoned".to_string())?
        .iter()
        .find(|s| s.id == item.source_id)
        .cloned()
        .ok_or_else(|| "找不到该片源所属的云盘 / NAS 连接配置".to_string())?;

    let app_prep = app.clone();
    let sid_prep = source.id.clone();
    let (secret, ff_bin) = tauri::async_runtime::spawn_blocking(move || {
        let st = app_prep.state::<AppState>();
        let sec = load_media_source_secret(&st.app_data_dir, &sid_prep);
        let ff = st.media_manager.verified_ffmpeg_binary();
        (sec, ff)
    })
    .await
    .map_err(|e| format!("读取媒体源配置线程异常: {e}"))?;
    state.media_stream_server.update_ffmpeg_binary(ff_bin.clone());
    let _port = state.media_stream_server.ensure_started().await?;
    let base_url = state
        .media_stream_server
        .base_url()
        .ok_or_else(|| "本地媒体流服务尚未就绪".to_string())?;

    let is_audio_only = item.asset_kind == MediaAssetKind::Audio;
    let (remote_url, auth_header) = match source.kind {
        MediaSourceKind::Emby | MediaSourceKind::Jellyfin => {
            let url = build_emby_stream_url(
                &source.endpoint,
                &item.emby_item_id,
                is_audio_only,
                &secret,
            );
            (url, build_emby_auth_header(&secret))
        }
        _ => {
            let url = item.file_path_or_uri.clone();
            let auth = if urls_share_origin(&url, &source.endpoint) {
                build_basic_auth_header(&source.username, &secret)
            } else {
                return Err("媒体条目地址与已配置媒体源域名不一致，已阻止发送认证凭据".to_string());
            };
            (url, auth)
        }
    };

    let ext = item.extension.clone();
    let strategy = pinshot_core::classify_playback_strategy(&ext, None, None, None);
    let requires_ff = strategy != PlaybackStrategy::DirectNative && ff_bin.is_none();

    let ticket_id = state.media_stream_server.register_ticket(
        StreamTicketTarget::RemoteHttp {
            url: remote_url,
            extension: ext.clone(),
            is_audio_only,
            strategy,
            auth_header: auth_header.clone(),
        },
    );

    let stream_url = if strategy == PlaybackStrategy::DirectNative {
        format!("{base_url}/remote/{ticket_id}")
    } else {
        format!("{base_url}/transcode/{ticket_id}?t=0&audio=0")
    };
    let allowed_local_roots: Vec<PathBuf> = state
        .media_sources
        .lock()
        .map(|list| {
            list.iter()
                .filter(|s| matches!(s.kind, MediaSourceKind::LocalFolder | MediaSourceKind::Smb))
                .map(|s| PathBuf::from(&s.endpoint))
                .collect()
        })
        .unwrap_or_default();
    let cover_art_url = if !item.poster_url.is_empty() {
        if item.poster_url.starts_with("http://") || item.poster_url.starts_with("https://") {
            let same_origin = urls_share_origin(&item.poster_url, &source.endpoint);
            if !same_origin && !is_safe_public_remote_url(&item.poster_url) {
                String::new()
            } else {
                // Only attach NAS/Emby credentials when the artwork URL shares the exact origin
                // of the configured media source (never send credentials to image.tmdb.org or 3rd parties).
                let art_auth = if same_origin { auth_header } else { None };
                let art_id = state.media_stream_server.register_art(ArtAssetTarget::RemoteImage {
                    url: item.poster_url.clone(),
                    auth_header: art_auth,
                });
                format!("{base_url}/art/{art_id}")
            }
        } else if let Some(safe_local) =
            validate_local_artwork_path(Path::new(&item.poster_url), &allowed_local_roots)
        {
            let art_id = state
                .media_stream_server
                .register_art(ArtAssetTarget::LocalImage(safe_local));
            format!("{base_url}/art/{art_id}")
        } else {
            String::new()
        }
    } else {
        String::new()
    };

    let session = MediaPlayerSession {
        session_id: format!("mps_{}", uuid::Uuid::new_v4().simple()),
        ticket_id: ticket_id.clone(),
        poster_item_id: item.id.clone(),
        title: item.title.clone(),
        file_name: item.file_name.clone(),
        extension: ext,
        asset_kind: item.asset_kind,
        source_kind: item.source_kind,
        source_id: item.source_id.clone(),
        file_path_or_uri: item.file_path_or_uri.clone(),
        stream_url,
        transcode_base_url: format!("{base_url}/transcode/{ticket_id}"),
        frame_preview_base_url: format!("{base_url}/frame/{ticket_id}"),
        cover_art_url,
        playback_strategy: strategy,
        requires_ffmpeg_plugin: requires_ff,
        duration_ms: item.duration_ms,
        width: 0,
        height: 0,
        fps: if is_audio_only { 0.0 } else { 24.0 },
        video_codec: item.video_codec_tag.clone(),
        audio_codec: item.audio_tag.clone(),
        bitrate_bps: 0,
        title_tag: item.title.clone(),
        artist_tag: String::new(),
        album_tag: String::new(),
        resume_position_ms: item.resume_position_ms,
        audio_tracks: Vec::new(),
        embedded_subtitles: Vec::new(),
        sidecar_subtitles: item.sidecar_subtitles.clone(),
        registered_fonts: Vec::new(),
    };

    if let Ok(mut guard) = state.active_media_player.lock() {
        *guard = Some(session.clone());
    }
    let _ = app.emit("media-player-session-updated", &session);
    if open_window.unwrap_or(false) {
        windows::open_media_player_window(&app)?;
    }
    Ok(session)
}

#[tauri::command]
pub fn get_active_media_player_session(
    state: State<'_, AppState>,
) -> Result<Option<MediaPlayerSession>, String> {
    state
        .active_media_player
        .lock()
        .map(|g| g.clone())
        .map_err(|_| "media player lock poisoned".to_string())
}

#[tauri::command]
pub async fn open_media_player_popout(app: AppHandle) -> Result<(), String> {
    windows::open_media_player_window(&app)
}

#[tauri::command]
pub async fn close_media_player_window(app: AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window(windows::WINDOW_MEDIA_PLAYER) {
        let _ = win.close();
    }
    Ok(())
}

#[tauri::command]
pub async fn load_subtitle_file(
    state: State<'_, AppState>,
    path_or_url: String,
    source_id: Option<String>,
    is_remote: Option<bool>,
) -> Result<ParsedSubtitleDocument, String> {
    let trimmed = path_or_url.trim().to_string();
    let ext = lowercase_extension(&trimmed);
    if !matches!(
        ext.as_str(),
        "srt" | "vtt" | "ass" | "ssa" | "lrc" | "sub"
    ) {
        return Err("仅支持加载标准字幕文件（.srt / .vtt / .ass / .ssa / .lrc / .sub）".to_string());
    }

    let raw_text = if is_remote.unwrap_or(false)
        || trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
    {
        let mut matched_source_origin = false;
        let client = build_safe_media_http_client(20);
        let mut req = client
            .get(&trimmed)
            .header(reqwest::header::USER_AGENT, format!("PinShot-Desktop/{APP_VERSION}"));
        if let Some(sid) = source_id.as_deref().filter(|s| !s.is_empty()) {
            let src = state
                .media_sources
                .lock()
                .ok()
                .and_then(|list| list.iter().find(|s| s.id == sid).cloned());
            if let Some(s) = src {
                // Only attach credentials when the subtitle URL shares the exact origin of the media source.
                if urls_share_origin(&trimmed, &s.endpoint) {
                    matched_source_origin = true;
                    let dir_kr = state.app_data_dir.clone();
                    let sid_kr = s.id.clone();
                    let sec = tauri::async_runtime::spawn_blocking(move || {
                        load_media_source_secret(&dir_kr, &sid_kr)
                    })
                    .await
                    .unwrap_or_default();
                    if matches!(s.kind, MediaSourceKind::Emby | MediaSourceKind::Jellyfin) {
                        if let Some((k, v)) = build_emby_auth_header(&sec) {
                            req = req.header(k, v);
                        }
                    } else if let Some((k, v)) = build_basic_auth_header(&s.username, &sec) {
                        req = req.header(k, v);
                    }
                }
            }
        }
        if !matched_source_origin && !is_safe_public_remote_url(&trimmed) {
            return Err("远程字幕地址不允许指向内网、环回或元数据服务地址".to_string());
        }
        let resp = req
            .send()
            .await
            .map_err(|e| format!("下载远程字幕失败: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("远程字幕返回 HTTP {}", resp.status()));
        }
        read_bounded_response_text(resp, MAX_SUBTITLE_TEXT_BYTES).await?
    } else {
        let p = PathBuf::from(&trimmed);
        let meta = tokio::fs::metadata(&p)
            .await
            .map_err(|e| format!("读取字幕文件失败: {e}"))?;
        if meta.len() > MAX_SUBTITLE_TEXT_BYTES as u64 {
            return Err("字幕文件体积超过 16 MB 上限".to_string());
        }
        let bytes = tokio::fs::read(&p)
            .await
            .map_err(|e| format!("读取字幕文件失败: {e}"))?;
        String::from_utf8_lossy(&bytes).into_owned()
    };

    Ok(parse_subtitle_text(&raw_text, &ext))
}

#[tauri::command]
pub async fn extract_embedded_media_subtitle(
    app: AppHandle,
    state: State<'_, AppState>,
    ticket_id: String,
    sub_ordinal: u32,
    preferred_format: Option<String>,
) -> Result<ParsedSubtitleDocument, String> {
    let ff = tauri::async_runtime::spawn_blocking(move || {
        app.state::<AppState>().media_manager.verified_ffmpeg_binary()
    })
    .await
    .unwrap_or(None)
    .ok_or_else(|| "提取内嵌字幕需要先在「扩展插件」启用全格式影音扩展包".to_string())?;
    let target = state
        .media_stream_server
        .get_ticket(&ticket_id)
        .ok_or_else(|| "当前媒体会话不存在或已过期".to_string())?;
    let fmt = preferred_format.unwrap_or_else(|| "srt".to_string());

    let (src, hdrs) = match target {
        StreamTicketTarget::LocalFile { path, .. } => (path.to_string_lossy().into_owned(), None),
        StreamTicketTarget::RemoteHttp {
            url, auth_header, ..
        } => {
            if let Some(proxy_url) = state.media_stream_server.internal_remote_proxy_url(&ticket_id) {
                (proxy_url, None)
            } else {
                (url, auth_header.map(|(k, v)| format!("{k}: {v}\r\n")))
            }
        }
    };

    let fmt_for_parse = fmt.clone();
    let raw = tauri::async_runtime::spawn_blocking(move || {
        extract_embedded_subtitle_ffmpeg(&ff, &src, sub_ordinal, &fmt, hdrs.as_deref())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("提取内嵌字幕线程异常: {e}"))??;

    Ok(parse_subtitle_text(&raw, &fmt_for_parse))
}

#[tauri::command]
pub async fn register_external_font_file(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> Result<RegisteredFontAsset, String> {
    ensure_media_pro_or_paywall(&app, ProFeatureKey::ProVideoEnhance, "外挂字体深度渲染").await?;
    let fp = PathBuf::from(path.trim());
    let meta = tokio::fs::metadata(&fp)
        .await
        .map_err(|_| format!("字体文件不存在: {}", fp.display()))?;
    if !meta.is_file() {
        return Err(format!("字体文件不存在: {}", fp.display()));
    }
    let ext = lowercase_extension(&fp.to_string_lossy());
    if !is_font_extension(&ext) {
        return Err("仅支持 .ttf / .otf / .ttc / .woff / .woff2 字体文件".to_string());
    }
    if meta.len() > MAX_FONT_FILE_BYTES {
        return Err("字体文件体积超过 32 MB 上限".to_string());
    }
    let _port = state.media_stream_server.ensure_started().await?;
    let base_url = state
        .media_stream_server
        .base_url()
        .ok_or_else(|| "媒体流服务未就绪".to_string())?;
    let fid = state.media_stream_server.register_font(fp.clone());
    let file_name = fp
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("font.ttf")
        .to_string();
    let family_name = sanitize_font_family_name(
        fp.file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("ExternalSubFont"),
    );
    Ok(RegisteredFontAsset {
        id: fid.clone(),
        family_name,
        file_name,
        font_url: format!("{base_url}/font/{fid}"),
    })
}

fn find_stored_media_bg_file(bg_dir: &Path) -> Option<(PathBuf, String, u64)> {
    let canon_dir = fs::canonicalize(bg_dir).ok()?;
    let validate_candidate = |candidate: PathBuf| -> Option<(PathBuf, u64)> {
        let sm = fs::symlink_metadata(&candidate).ok()?;
        if sm.file_type().is_symlink() || !sm.is_file() {
            return None;
        }
        let canon = fs::canonicalize(&candidate).ok()?;
        if !canon.starts_with(&canon_dir) {
            return None;
        }
        let len = sm.len();
        if len == 0 || len > MAX_CUSTOM_BG_BYTES {
            return None;
        }
        Some((canon, len))
    };

    let meta_path = canon_dir.join("meta.json");
    if let Ok(sm) = fs::symlink_metadata(&meta_path) {
        if !sm.file_type().is_symlink() && sm.is_file() && sm.len() <= 16 * 1024 {
            if let Ok(raw) = fs::read_to_string(&meta_path) {
                if let Ok(meta) = serde_json::from_str::<MediaCustomBgMeta>(&raw) {
                    if meta.stored_name.starts_with("custom_bg.")
                        && !meta.stored_name.contains(['/', '\\'])
                        && is_supported_bg_image_ext(&lowercase_extension(&meta.stored_name))
                    {
                        if let Some((canon, len)) =
                            validate_candidate(canon_dir.join(&meta.stored_name))
                        {
                            let display = if meta.file_name.trim().is_empty() {
                                meta.stored_name
                            } else {
                                sanitize_bg_display_name(&meta.file_name)
                            };
                            return Some((canon, display, len));
                        }
                    }
                }
            }
        }
    }
    if let Ok(entries) = fs::read_dir(&canon_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            let fname = p
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or_default()
                .to_string();
            if fname.starts_with("custom_bg.")
                && is_supported_bg_image_ext(&lowercase_extension(&fname))
            {
                if let Some((canon, len)) = validate_candidate(p) {
                    return Some((canon, fname, len));
                }
            }
        }
    }
    None
}

#[tauri::command]
pub async fn get_media_custom_background(
    state: State<'_, AppState>,
) -> Result<MediaCustomBgInfo, String> {
    let bg_dir = state.app_data_dir.join("media_bg");
    let found = tauri::async_runtime::spawn_blocking(move || find_stored_media_bg_file(&bg_dir))
        .await
        .map_err(|e| format!("读取背景配置失败: {e}"))?;
    let Some((img_path, file_name, size_bytes)) = found else {
        return Ok(MediaCustomBgInfo::default());
    };
    let _port = state.media_stream_server.ensure_started().await?;
    let base_url = state
        .media_stream_server
        .base_url()
        .ok_or_else(|| "媒体流服务未就绪".to_string())?;
    let art_id = state
        .media_stream_server
        .register_art(ArtAssetTarget::LocalImage(img_path));
    Ok(MediaCustomBgInfo {
        installed: true,
        file_name,
        image_url: format!("{base_url}/art/{art_id}"),
        size_bytes,
    })
}

#[tauri::command]
pub async fn set_media_custom_background(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> Result<MediaCustomBgInfo, String> {
    let trimmed = path.trim();
    if trimmed.is_empty() || is_unc_path_str(trimmed) {
        return Err("请选择本机磁盘上的有效图片文件（不支持网络共享路径）".to_string());
    }
    let src = PathBuf::from(trimmed);
    let sm = tokio::fs::symlink_metadata(&src)
        .await
        .map_err(|_| "所选图片文件不存在或无法读取".to_string())?;
    if sm.file_type().is_symlink() || !sm.is_file() {
        return Err("请选择有效的本地图片文件（不支持符号链接）".to_string());
    }
    if sm.len() == 0 || sm.len() > MAX_CUSTOM_BG_BYTES {
        return Err("背景图片大小需在 16 MB 以内".to_string());
    }

    // Open once and read strictly bounded bytes to eliminate TOCTOU swaps/growth
    use tokio::io::AsyncReadExt as _;
    let file = tokio::fs::File::open(&src)
        .await
        .map_err(|_| "无法读取所选图片文件".to_string())?;
    let mut raw_bytes = Vec::with_capacity((sm.len() as usize).min(2 * 1024 * 1024));
    file.take(MAX_CUSTOM_BG_BYTES + 1)
        .read_to_end(&mut raw_bytes)
        .await
        .map_err(|e| format!("读取图片内容失败: {e}"))?;
    if raw_bytes.is_empty() || raw_bytes.len() as u64 > MAX_CUSTOM_BG_BYTES {
        return Err("背景图片大小需在 16 MB 以内".to_string());
    }

    // Verify true raster image magic bytes rather than trusting the file extension
    let detected_ext = detect_bg_image_format(&raw_bytes)
        .ok_or_else(|| "所选文件内容并非有效的 PNG / JPG / WebP / GIF / BMP / AVIF 图片".to_string())?;

    let orig_name = sanitize_bg_display_name(
        src.file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("wallpaper"),
    );

    let bg_dir = state.app_data_dir.join("media_bg");
    let orig_name_bg = orig_name.clone();
    let (dst, final_size) = tauri::async_runtime::spawn_blocking(move || -> Result<(PathBuf, u64), String> {
        let (final_bytes, final_ext) = optimize_custom_bg_image(raw_bytes, detected_ext)?;
        fs::create_dir_all(&bg_dir).map_err(|e| format!("创建背景目录失败: {e}"))?;

        let stored_name = format!("custom_bg.{final_ext}");
        let dst = bg_dir.join(&stored_name);
        let tmp_img = bg_dir.join(format!("custom_bg.{}.tmp", uuid::Uuid::new_v4().simple()));
        let mut tmp_img_guard = TempPathGuard(Some(tmp_img.clone()));
        fs::write(&tmp_img, &final_bytes).map_err(|e| format!("写入背景图片失败: {e}"))?;
        if dst.exists() {
            let _ = fs::remove_file(&dst);
        }
        fs::rename(&tmp_img, &dst).map_err(|e| format!("保存背景图片失败: {e}"))?;
        tmp_img_guard.0 = None;

        let saved_meta = MediaCustomBgMeta {
            file_name: orig_name_bg,
            stored_name: stored_name.clone(),
        };
        let meta_json = serde_json::to_string_pretty(&saved_meta)
            .map_err(|e| format!("序列化背景元数据失败: {e}"))?;
        let tmp_meta = bg_dir.join(format!("meta.{}.tmp", uuid::Uuid::new_v4().simple()));
        let mut tmp_meta_guard = TempPathGuard(Some(tmp_meta.clone()));
        fs::write(&tmp_meta, meta_json).map_err(|e| format!("写入背景元数据失败: {e}"))?;
        let final_meta = bg_dir.join("meta.json");
        if final_meta.exists() {
            let _ = fs::remove_file(&final_meta);
        }
        fs::rename(&tmp_meta, &final_meta).map_err(|e| format!("保存背景元数据失败: {e}"))?;
        tmp_meta_guard.0 = None;

        // Clean up any stale `custom_bg.*` variants only AFTER the new wallpaper is atomically live
        if let Ok(entries) = fs::read_dir(&bg_dir) {
            for ent in entries.flatten() {
                let p = ent.path();
                if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
                    if name.starts_with("custom_bg.") && name != stored_name {
                        let _ = fs::remove_file(&p);
                    }
                }
            }
        }
        Ok((dst, final_bytes.len() as u64))
    })
    .await
    .map_err(|e| format!("处理背景图片任务异常: {e}"))??;

    let _port = state.media_stream_server.ensure_started().await?;
    let base_url = state
        .media_stream_server
        .base_url()
        .ok_or_else(|| "媒体流服务未就绪".to_string())?;
    let art_id = state
        .media_stream_server
        .register_art(ArtAssetTarget::LocalImage(dst));

    let info = MediaCustomBgInfo {
        installed: true,
        file_name: orig_name,
        image_url: format!("{base_url}/art/{art_id}"),
        size_bytes: final_size,
    };
    let _ = app.emit("media-custom-bg-updated", &info);
    Ok(info)
}

#[tauri::command]
pub async fn clear_media_custom_background(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<MediaCustomBgInfo, String> {
    let bg_dir = state.app_data_dir.join("media_bg");
    if let Ok(mut entries) = tokio::fs::read_dir(&bg_dir).await {
        while let Ok(Some(ent)) = entries.next_entry().await {
            let p = ent.path();
            if p.file_name()
                .and_then(|s| s.to_str())
                .is_some_and(|n| n.starts_with("custom_bg.") || n == "meta.json")
            {
                let _ = tokio::fs::remove_file(&p).await;
            }
        }
    }
    let info = MediaCustomBgInfo::default();
    let _ = app.emit("media-custom-bg-updated", &info);
    Ok(info)
}

#[tauri::command]
pub async fn save_media_playback_progress(
    app: AppHandle,
    item_id: String,
    position_ms: u64,
    duration_ms: u64,
) -> Result<(), String> {
    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let state = app_bg.state::<AppState>();
        let now = now_epoch_ms();
        let snapshot = if let Ok(mut items) = state.poster_wall_items.lock() {
            let mut changed = false;
            if let Some(it) = items
                .iter_mut()
                .find(|x| x.id == item_id || x.file_path_or_uri == item_id)
            {
                if it.resume_position_ms.abs_diff(position_ms) >= 1500
                    || (duration_ms > 0 && it.duration_ms == 0)
                {
                    it.resume_position_ms = position_ms;
                    if duration_ms > 0 && it.duration_ms == 0 {
                        it.duration_ms = duration_ms;
                    }
                    it.last_played_at = now;
                    changed = true;
                }
            }
            if changed {
                Some(items.clone())
            } else {
                None
            }
        } else {
            None
        };
        if let Some(items_to_save) = snapshot {
            state.persist_poster_wall(&items_to_save);
        }
    })
    .await
    .map_err(|e| format!("保存播放进度线程异常: {e}"))?;
    Ok(())
}

// ============================================================================
// Whisper Offline Engine, Real-Time Bilingual Subtitles & Vocabulary Study
// ============================================================================

#[tauri::command]
pub async fn get_whisper_engine_status(
    app: AppHandle,
) -> Result<WhisperEngineStatus, String> {
    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let state = app_bg.state::<AppState>();
        let wh = state.media_manager.whisper_manager();
        wh.auto_bind_detected_if_missing()
            .unwrap_or_else(|| wh.get_status())
    })
    .await
    .map_err(|e| format!("查询 Whisper 状态失败: {e}"))
}

const WHISPER_ENGINE_FLIGHT_KEY: &str = "__whisper_engine__";

fn resolve_effective_whisper_binary_plan() -> pinshot_media::WhisperBinaryDownloadPlan {
    let plan = pinshot_media::official_whisper_binary_download_plan();
    if plan.auto_download_supported && !plan.primary_url.is_empty() {
        return plan;
    }
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        return pinshot_media::WhisperBinaryDownloadPlan {
            version_tag: "b5907-linux-x86_64".to_string(),
            primary_url: "https://fwpt.cn/downloads/runtime/whisper-cli-linux-x86_64.tar.xz"
                .to_string(),
            mirror_url: "https://www.fwpt.cn/downloads/runtime/whisper-cli-linux-x86_64.zip"
                .to_string(),
            expected_sha256: String::new(),
            estimated_size_bytes: 8_500_000,
            auto_download_supported: true,
            manual_hint: "Linux (x86_64) 支持自动下载离线语音静态组件，或可在高级选项中手动指定本地 whisper-cli 路径。".to_string(),
        };
    }
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    {
        return pinshot_media::WhisperBinaryDownloadPlan {
            version_tag: "b5907-linux-aarch64".to_string(),
            primary_url: "https://fwpt.cn/downloads/runtime/whisper-cli-linux-aarch64.tar.xz"
                .to_string(),
            mirror_url: "https://www.fwpt.cn/downloads/runtime/whisper-cli-linux-aarch64.zip"
                .to_string(),
            expected_sha256: String::new(),
            estimated_size_bytes: 8_000_000,
            auto_download_supported: true,
            manual_hint: "Linux (aarch64) 支持自动下载离线语音静态组件，或可在高级选项中手动指定本地 whisper-cli 路径。".to_string(),
        };
    }
    #[cfg(not(all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64")
    )))]
    {
        plan
    }
}

fn find_whisper_entries_recursive(
    root: &Path,
    depth: usize,
    exe_out: &mut Option<PathBuf>,
    libs_out: &mut Vec<PathBuf>,
) {
    if depth > 6 {
        return;
    }
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for ent in entries.flatten() {
        let p = ent.path();
        let Ok(sm) = fs::symlink_metadata(&p) else {
            continue;
        };
        if sm.file_type().is_symlink() {
            continue;
        }
        if sm.is_dir() {
            find_whisper_entries_recursive(&p, depth + 1, exe_out, libs_out);
        } else if sm.is_file() {
            let Some(fname) = p.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let lower = fname.to_ascii_lowercase();
            if matches!(lower.as_str(), "whisper-cli" | "whisper-cpp" | "main") && exe_out.is_none()
            {
                *exe_out = Some(p);
            } else if lower.ends_with(".so") || lower.contains(".so.") || lower.ends_with(".dylib")
            {
                libs_out.push(p);
            }
        }
    }
}

fn install_whisper_runtime_from_tar_archive(
    archive_path: &Path,
    wh_mgr: &WhisperPluginManager,
    is_xz: bool,
) -> Result<WhisperEngineStatus, String> {
    if !archive_path.is_file() {
        return Err("离线语音引擎压缩包不存在".to_string());
    }
    let list_flag = if is_xz { "-tJf" } else { "-tzf" };
    let extract_flag = if is_xz { "-xJf" } else { "-xzf" };

    let list_out = std::process::Command::new("tar")
        .arg(list_flag)
        .arg(archive_path)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("校验语音引擎 tar 压缩包失败: {e}"))?;
    if !list_out.status.success() {
        return Err("语音引擎 tar 压缩包格式无效或系统缺少解压工具".to_string());
    }
    let listing = String::from_utf8_lossy(&list_out.stdout);
    for line in listing.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with('/')
            || trimmed.starts_with('\\')
            || trimmed.split('/').any(|seg| seg == "..")
        {
            return Err("语音引擎压缩包包含不安全路径，已拒绝解压".to_string());
        }
    }

    let plugin_dir = wh_mgr.plugin_dir();
    fs::create_dir_all(plugin_dir).map_err(|e| format!("创建语音引擎目录失败: {e}"))?;
    let staging_dir = plugin_dir.join(format!("tar_stage_{}", uuid::Uuid::new_v4().simple()));
    fs::create_dir_all(&staging_dir).map_err(|e| format!("创建临时解压目录失败: {e}"))?;

    struct TarStageGuard(PathBuf);
    impl Drop for TarStageGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _stage_guard = TarStageGuard(staging_dir.clone());

    let extract_status = std::process::Command::new("tar")
        .arg(extract_flag)
        .arg(archive_path)
        .arg("-C")
        .arg(&staging_dir)
        .args(["--no-same-owner", "--no-same-permissions"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map_err(|e| format!("解压离线语音引擎失败: {e}"))?;
    if !extract_status.success() {
        return Err("解压离线语音引擎 tar 压缩包失败".to_string());
    }

    let mut found_exe: Option<PathBuf> = None;
    let mut found_libs: Vec<PathBuf> = Vec::new();
    find_whisper_entries_recursive(&staging_dir, 0, &mut found_exe, &mut found_libs);
    let src_exe = found_exe.ok_or_else(|| "压缩包中未找到 whisper-cli 可执行文件".to_string())?;

    let bin_dir = plugin_dir.join("bin");
    fs::create_dir_all(&bin_dir).map_err(|e| format!("创建语音引擎执行目录失败: {e}"))?;
    let dst_exe = bin_dir.join("whisper-cli");
    fs::copy(&src_exe, &dst_exe).map_err(|e| format!("安装 whisper-cli 失败: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(&dst_exe, fs::Permissions::from_mode(0o755))
            .map_err(|e| format!("设置 whisper-cli 可执行权限失败: {e}"))?;
    }
    for lib in found_libs {
        if let Some(fname) = lib.file_name() {
            let dst_lib = bin_dir.join(fname);
            if fs::copy(&lib, &dst_lib).is_ok() {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt as _;
                    let _ = fs::set_permissions(&dst_lib, fs::Permissions::from_mode(0o755));
                }
            }
        }
    }

    wh_mgr.enable_binary(&dst_exe).map_err(|e| e.to_string())
}

/// Ensures the local offline `whisper-cli` runtime binary (+ companion shared libraries) is
/// installed, verified, and configured in `manifest.json` with zero manual user steps.
pub(crate) async fn ensure_whisper_engine_ready_internal(
    app: &AppHandle,
    state: &AppState,
    use_mirror: bool,
) -> Result<WhisperEngineStatus, String> {
    let app_probe = app.clone();
    let existing = tauri::async_runtime::spawn_blocking(move || {
        let state = app_probe.state::<AppState>();
        let wh = state.media_manager.whisper_manager();
        wh.auto_bind_detected_if_missing()
            .unwrap_or_else(|| wh.get_status())
    })
    .await
    .map_err(|e| format!("检测离线语音引擎线程异常: {e}"))?;
    if existing.binary_installed {
        return Ok(existing);
    }

    // Coalesce concurrent auto-config requests (e.g., on-mount self-heal + model download)
    // so only one download executes while callers wait cleanly for completion.
    let acquired = {
        let mut flights = in_flight_whisper_downloads()
            .lock()
            .map_err(|_| "download lock poisoned".to_string())?;
        flights.insert(WHISPER_ENGINE_FLIGHT_KEY.to_string())
    };
    if !acquired {
        for _ in 0..180 {
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            let still_running = in_flight_whisper_downloads()
                .lock()
                .map(|f| f.contains(WHISPER_ENGINE_FLIGHT_KEY))
                .unwrap_or(false);
            if !still_running {
                break;
            }
        }
        let app_after = app.clone();
        let st_after = tauri::async_runtime::spawn_blocking(move || {
            app_after
                .state::<AppState>()
                .media_manager
                .whisper_manager()
                .get_status()
        })
        .await
        .map_err(|e| format!("查询离线语音引擎状态异常: {e}"))?;
        if st_after.binary_installed {
            return Ok(st_after);
        }
        return Err("离线语音引擎自动配置未能完成，请检查网络连接后重试".to_string());
    }
    let _engine_flight_guard = DownloadFlightGuard(WHISPER_ENGINE_FLIGHT_KEY.to_string());

    let plan = resolve_effective_whisper_binary_plan();
    if !plan.auto_download_supported || plan.primary_url.is_empty() {
        return Err(if plan.manual_hint.is_empty() {
            "当前系统暂不支持自动下载语音引擎，请手动指定本地 whisper-cli 路径".to_string()
        } else {
            plan.manual_hint
        });
    }

    let plugin_dir = state.media_manager.whisper_manager().plugin_dir().to_path_buf();
    tokio::fs::create_dir_all(&plugin_dir)
        .await
        .map_err(|e| format!("创建语音引擎目录失败: {e}"))?;

    let candidate_urls: Vec<String> = if use_mirror && !plan.mirror_url.is_empty() {
        vec![plan.mirror_url.clone(), plan.primary_url.clone()]
    } else if !plan.mirror_url.is_empty() {
        vec![plan.primary_url.clone(), plan.mirror_url.clone()]
    } else {
        vec![plan.primary_url.clone()]
    };

    let client = shared_https_download_client()?;

    let mut last_err = String::new();
    for url in candidate_urls {
        let Ok(parsed_url) = reqwest::Url::parse(&url) else {
            last_err = "下载地址格式无效".to_string();
            continue;
        };
        if !is_allowed_https_download_url(&parsed_url) {
            last_err = "下载地址未通过 HTTPS 安全校验".to_string();
            continue;
        }
        let tmp_zip = plugin_dir.join(format!(
            "whisper-runtime-{}.zip.downloading",
            uuid::Uuid::new_v4().simple()
        ));
        let _tmp_guard = TempPathGuard(Some(tmp_zip.clone()));

        let _ = app.emit(
            "whisper-download-progress",
            WhisperDownloadProgressPayload {
                model_id: "__engine__".to_string(),
                downloaded_bytes: 0,
                total_bytes: plan.estimated_size_bytes,
                percent: 2,
                status: "downloading_engine".to_string(),
            },
        );

        let resp_res = client.get(parsed_url).send().await;
        let mut resp = match resp_res {
            Ok(r) if r.status().is_success() => r,
            Ok(r) => {
                last_err = format!("语音引擎下载源返回 HTTP {}", r.status());
                continue;
            }
            Err(e) => {
                last_err = format!("连接语音引擎下载源失败: {e}");
                continue;
            }
        };

        let expected_len = resp.content_length();
        if expected_len.is_some_and(|cl| cl > MAX_WHISPER_RUNTIME_ZIP_BYTES) {
            last_err = "基础组件包体积超出安全上限，已切换备用线路".to_string();
            continue;
        }
        let total_bytes = expected_len.unwrap_or(plan.estimated_size_bytes).max(1);
        let mut file = match tokio::fs::File::create(&tmp_zip).await {
            Ok(f) => f,
            Err(e) => {
                last_err = format!("创建引擎临时文件失败: {e}");
                continue;
            }
        };

        let mut downloaded = 0u64;
        let mut last_pct = 255u8;
        let mut archive_header = Vec::with_capacity(6);
        let mut detected_kind = "zip"; // "zip" | "tar_xz" | "tar_gz"
        let mut stream_err: Option<String> = None;
        use tokio::io::AsyncWriteExt as _;
        while let Some(chunk_res) = resp.chunk().await.transpose() {
            match chunk_res {
                Ok(chunk) => {
                    if archive_header.len() < 6 {
                        let need = 6 - archive_header.len();
                        archive_header.extend_from_slice(&chunk[..chunk.len().min(need)]);
                        if archive_header.len() >= 4 {
                            let is_zip = &archive_header[0..4] == b"PK\x03\x04";
                            let is_xz = &archive_header[0..4] == b"\xFD7zX";
                            let is_gz = archive_header[0] == 0x1F && archive_header[1] == 0x8B;
                            if is_zip {
                                detected_kind = "zip";
                            } else if is_xz {
                                detected_kind = "tar_xz";
                            } else if is_gz {
                                detected_kind = "tar_gz";
                            } else {
                                stream_err = Some(
                                    "下载的引擎文件并非有效压缩包（支持 ZIP / tar.xz / tar.gz），尝试切换备用源"
                                        .to_string(),
                                );
                                break;
                            }
                        }
                    }
                    downloaded = downloaded.saturating_add(chunk.len() as u64);
                    if downloaded > MAX_WHISPER_RUNTIME_ZIP_BYTES {
                        stream_err = Some("基础组件包下载体积超出安全上限，已中止".to_string());
                        break;
                    }
                    if let Err(e) = file.write_all(&chunk).await {
                        stream_err = Some(format!("写入引擎临时文件失败: {e}"));
                        break;
                    }
                    let pct = downloaded
                        .saturating_mul(92)
                        .checked_div(total_bytes)
                        .map_or(2, |v| v.clamp(2, 94) as u8);
                    if pct != last_pct {
                        last_pct = pct;
                        let _ = app.emit(
                            "whisper-download-progress",
                            WhisperDownloadProgressPayload {
                                model_id: "__engine__".to_string(),
                                downloaded_bytes: downloaded,
                                total_bytes,
                                percent: pct,
                                status: "downloading_engine".to_string(),
                            },
                        );
                    }
                }
                Err(e) => {
                    stream_err = Some(format!("下载离线语音引擎中断: {e}"));
                    break;
                }
            }
        }

        if let Some(err) = stream_err {
            last_err = err;
            continue;
        }
        if let Err(e) = file.flush().await {
            last_err = format!("落盘离线语音引擎失败: {e}");
            continue;
        }
        drop(file);

        if let Some(exp) = expected_len {
            if downloaded != exp {
                last_err = format!("引擎包下载不完整（预期 {exp} 字节，实际 {downloaded} 字节）");
                continue;
            }
        }

        let _ = app.emit(
            "whisper-download-progress",
            WhisperDownloadProgressPayload {
                model_id: "__engine__".to_string(),
                downloaded_bytes: downloaded,
                total_bytes: downloaded,
                percent: 96,
                status: "installing_engine".to_string(),
            },
        );

        let app_install = app.clone();
        let archive_owned = tmp_zip.clone();
        let expected_sha = plan.expected_sha256.clone();
        let kind_owned = detected_kind.to_string();
        let install_res = tauri::async_runtime::spawn_blocking(move || {
            let st = app_install.state::<AppState>();
            let wh_mgr = st.media_manager.whisper_manager();
            let status = if kind_owned == "tar_xz" || kind_owned == "tar_gz" {
                install_whisper_runtime_from_tar_archive(
                    &archive_owned,
                    wh_mgr,
                    kind_owned == "tar_xz",
                )?
            } else {
                let sha_ref = (!expected_sha.trim().is_empty()).then_some(expected_sha.as_str());
                let installed = wh_mgr
                    .install_runtime_from_zip(&archive_owned, sha_ref)
                    .map_err(|e| e.to_string())?;
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt as _;
                    if !installed.binary_path.is_empty() {
                        let _ = fs::set_permissions(
                            &installed.binary_path,
                            fs::Permissions::from_mode(0o755),
                        );
                    }
                }
                installed
            };
            Ok::<WhisperEngineStatus, String>(status)
        })
        .await
        .map_err(|e| format!("解压配置离线语音引擎线程异常: {e}"))?;

        match install_res {
            Ok(status) => {
                let _ = app.emit(
                    "whisper-download-progress",
                    WhisperDownloadProgressPayload {
                        model_id: "__engine__".to_string(),
                        downloaded_bytes: downloaded,
                        total_bytes: downloaded,
                        percent: 100,
                        status: "completed".to_string(),
                    },
                );
                let _ = app.emit("whisper-status-updated", &status);
                return Ok(status);
            }
            Err(e) => {
                last_err = e;
            }
        }
    }

    Err(if last_err.is_empty() {
        "自动下载配置离线语音引擎失败，请检查网络连接后重试".to_string()
    } else {
        format!("自动配置离线语音引擎失败：{last_err}")
    })
}

#[tauri::command]
pub async fn ensure_whisper_engine_ready(
    app: AppHandle,
    state: State<'_, AppState>,
    use_mirror: Option<bool>,
) -> Result<WhisperEngineStatus, String> {
    ensure_whisper_engine_ready_internal(&app, &state, use_mirror.unwrap_or(true)).await
}

#[tauri::command]
pub async fn enable_whisper_binary(
    app: AppHandle,
    binary_path: String,
) -> Result<WhisperEngineStatus, String> {
    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        app_bg
            .state::<AppState>()
            .media_manager
            .whisper_manager()
            .enable_binary(Path::new(binary_path.trim()))
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("启用离线语音组件失败: {e}"))?
}

#[tauri::command]
pub async fn set_active_whisper_model(
    app: AppHandle,
    model_id: String,
) -> Result<WhisperEngineStatus, String> {
    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        app_bg
            .state::<AppState>()
            .media_manager
            .whisper_manager()
            .set_active_model(model_id.trim())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("切换离线语音包异常: {e}"))?
}

#[tauri::command]
pub async fn delete_whisper_model(
    app: AppHandle,
    model_id: String,
) -> Result<WhisperEngineStatus, String> {
    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        app_bg
            .state::<AppState>()
            .media_manager
            .whisper_manager()
            .delete_model(model_id.trim())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("删除离线语音包异常: {e}"))?
}

#[tauri::command]
pub async fn download_whisper_model(
    app: AppHandle,
    state: State<'_, AppState>,
    model_id: String,
    use_mirror: Option<bool>,
) -> Result<WhisperEngineStatus, String> {
    let spec = canonical_whisper_models()
        .into_iter()
        .find(|m| m.id == model_id.trim())
        .ok_or_else(|| format!("未找到对应的离线语音包: {model_id}"))?;

    let models_dir = state.media_manager.whisper_manager().models_dir().to_path_buf();
    tokio::fs::create_dir_all(&models_dir)
        .await
        .map_err(|e| format!("创建模型目录失败: {e}"))?;

    // Guard against concurrent downloads of the same model overwriting each other.
    {
        let mut flights = in_flight_whisper_downloads()
            .lock()
            .map_err(|_| "download lock poisoned".to_string())?;
        if !flights.insert(spec.id.clone()) {
            return Err("该语音包正在下载中，请等待当前任务完成".to_string());
        }
    }
    let _flight_guard = DownloadFlightGuard(spec.id.clone());

    let target_path = models_dir.join(&spec.filename);
    let already_downloaded = tokio::fs::metadata(&target_path)
        .await
        .map(|m| m.is_file() && m.len() >= 1024 * 1024)
        .unwrap_or(false);

    if !already_downloaded {
        let tmp_path = models_dir.join(format!(
            "{}.{}.downloading",
            spec.filename,
            uuid::Uuid::new_v4().simple()
        ));
        let mut tmp_guard = TempPathGuard(Some(tmp_path.clone()));
        let url = if use_mirror.unwrap_or(true) {
            spec.mirror_url.clone()
        } else {
            spec.download_url.clone()
        };

        let client = shared_https_download_client()?;
        let parsed_url =
            reqwest::Url::parse(&url).map_err(|_| "语音包下载地址格式无效".to_string())?;
        if !is_allowed_https_download_url(&parsed_url) {
            return Err("语音包下载地址未通过 HTTPS 安全校验".to_string());
        }

        let mut resp = client
            .get(parsed_url)
            .send()
            .await
            .map_err(|e| format!("连接下载服务器失败，请稍后重试或切换下载线路: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("下载服务器返回异常 (HTTP {})", resp.status()));
        }

        let max_model_bytes = (spec.size_mb as u64)
            .saturating_mul(1024 * 1024)
            .saturating_add(96 * 1024 * 1024)
            .max(128 * 1024 * 1024);
        let expected_len = resp.content_length();
        if expected_len.is_some_and(|cl| cl > max_model_bytes) {
            return Err("语音包响应体积超出安全上限，已中止下载".to_string());
        }
        // HuggingFace LFS returns the exact 64-hex SHA-256 digest in `X-Linked-Etag` or `ETag`
        let expected_lfs_sha256: Option<String> = resp
            .headers()
            .get("x-linked-etag")
            .or_else(|| resp.headers().get(reqwest::header::ETAG))
            .and_then(|v| v.to_str().ok())
            .map(|raw| raw.trim().trim_start_matches("W/").trim_matches('"').to_string())
            .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()));

        let total_bytes = expected_len.unwrap_or((spec.size_mb as u64) * 1024 * 1024);
        let mut file = tokio::fs::File::create(&tmp_path)
            .await
            .map_err(|e| format!("创建临时模型文件失败: {e}"))?;

        let mut downloaded = 0u64;
        let mut last_pct = 255u8;
        let mut header_prefix = Vec::with_capacity(8);
        let mut hasher = {
            use sha2::Digest as _;
            sha2::Sha256::new()
        };
        use tokio::io::AsyncWriteExt as _;
        while let Some(chunk) = resp
            .chunk()
            .await
            .map_err(|e| format!("下载模型数据中断: {e}"))?
        {
            if header_prefix.len() < 4 {
                let need = 4 - header_prefix.len();
                header_prefix.extend_from_slice(&chunk[..chunk.len().min(need)]);
                if header_prefix.len() == 4 && !is_valid_ggml_or_gguf_header(&header_prefix) {
                    return Err("下载的语音包校验未通过，请稍后重试".to_string());
                }
            }
            downloaded = downloaded.saturating_add(chunk.len() as u64);
            if downloaded > max_model_bytes {
                return Err("下载的语音包体积超出安全上限，已安全中止".to_string());
            }
            {
                use sha2::Digest as _;
                hasher.update(&chunk);
            }
            file.write_all(&chunk)
                .await
                .map_err(|e| format!("写入模型文件失败: {e}"))?;
            let pct = downloaded
                .saturating_mul(100)
                .checked_div(total_bytes)
                .map_or(0, |v| v.min(100) as u8);
            if pct != last_pct {
                last_pct = pct;
                let _ = app.emit(
                    "whisper-download-progress",
                    WhisperDownloadProgressPayload {
                        model_id: spec.id.clone(),
                        downloaded_bytes: downloaded,
                        total_bytes,
                        percent: pct,
                        status: "downloading".to_string(),
                    },
                );
            }
        }
        file.flush().await.map_err(|e| e.to_string())?;
        drop(file);

        if let Some(exp) = expected_len {
            if downloaded != exp {
                return Err(format!(
                    "模型下载不完整（预期 {exp} 字节，实际 {downloaded} 字节），已清理临时文件"
                ));
            }
        }
        if downloaded < 1024 * 1024 || !is_valid_ggml_or_gguf_header(&header_prefix) {
            return Err("下载的语音包体积异常或损坏，已自动清理".to_string());
        }
        if let Some(exp_sha) = expected_lfs_sha256 {
            use sha2::Digest as _;
            let digest = hasher.finalize();
            let actual_hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
            if !actual_hex.eq_ignore_ascii_case(&exp_sha) {
                return Err("下载的语音包完整性校验未通过，已自动清理，请重试".to_string());
            }
        }

        tokio::fs::rename(&tmp_path, &target_path)
            .await
            .map_err(|e| format!("保存模型文件失败: {e}"))?;
        tmp_guard.0 = None;
    }

    // Activate the downloaded model inside spawn_blocking so Tokio workers never stall on file I/O
    let app_activate = app.clone();
    let spec_id_owned = spec.id.clone();
    let mut status = tauri::async_runtime::spawn_blocking(move || {
        app_activate
            .state::<AppState>()
            .media_manager
            .whisper_manager()
            .set_active_model(&spec_id_owned)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("启用语音包线程异常: {e}"))??;

    if !status.binary_installed {
        status = ensure_whisper_engine_ready_internal(&app, &state, use_mirror.unwrap_or(true))
            .await?;
    }

    let _ = app.emit(
        "whisper-download-progress",
        WhisperDownloadProgressPayload {
            model_id: spec.id.clone(),
            downloaded_bytes: 1,
            total_bytes: 1,
            percent: 100,
            status: "completed".to_string(),
        },
    );
    let _ = app.emit("whisper-status-updated", &status);
    Ok(status)
}

/// Queries the open LRCLIB synced-lyrics index for tagged music tracks so popular songs obtain
/// studio-accurate timestamped lyrics in < 1 second before falling back to local Whisper audio ASR.
async fn fetch_synced_song_lyrics_lrclib(
    artist: &str,
    title: &str,
    duration_sec: f64,
) -> Option<Vec<BilingualSubtitleCue>> {
    let clean_title = title.trim();
    if clean_title.is_empty() {
        return None;
    }
    let clean_artist = artist.trim();
    let client = shared_https_download_client().ok()?;

    let extract_lrc_cues = |synced_lrc: &str| -> Option<Vec<BilingualSubtitleCue>> {
        let trimmed = synced_lrc.trim();
        if trimmed.is_empty() {
            return None;
        }
        let mut parsed = parse_subtitle_text(trimmed, "lrc").cues;
        parsed.retain(|c| !c.primary_text.trim().is_empty());
        if parsed.len() < 3 {
            return None;
        }
        for (idx, c) in parsed.iter_mut().enumerate() {
            c.id = format!("lrc_{}_{}", c.start_ms, idx);
        }
        Some(parsed)
    };

    // 1. Exact metadata match via /api/get
    if !clean_artist.is_empty() {
        let mut params: Vec<(&str, String)> = vec![
            ("artist_name", clean_artist.to_string()),
            ("track_name", clean_title.to_string()),
        ];
        if duration_sec.is_finite() && duration_sec > 15.0 {
            params.push(("duration", duration_sec.round().to_string()));
        }
        if let Ok(Ok(resp)) = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            client.get("https://lrclib.net/api/get").query(&params).send(),
        )
        .await
        {
            if resp.status().is_success() {
                if let Ok(raw) = read_bounded_response_text(resp, 2 * 1024 * 1024).await {
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                        if let Some(lrc) = val.get("syncedLyrics").and_then(|v| v.as_str()) {
                            if let Some(cues) = extract_lrc_cues(lrc) {
                                return Some(cues);
                            }
                        }
                    }
                }
            }
        }
    }

    // 2. Fallback search via /api/search picking the closest duration synced match
    let query = if clean_artist.is_empty() {
        clean_title.to_string()
    } else {
        format!("{clean_artist} {clean_title}")
    };
    let resp = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        client
            .get("https://lrclib.net/api/search")
            .query(&[("q", query.as_str())])
            .send(),
    )
    .await
    .ok()?
    .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let raw_list = read_bounded_response_text(resp, 2 * 1024 * 1024).await.ok()?;
    let list: Vec<serde_json::Value> = serde_json::from_str(&raw_list).ok()?;
    let mut best: Option<(f64, Vec<BilingualSubtitleCue>)> = None;
    for item in list.iter().take(12) {
        let Some(lrc) = item.get("syncedLyrics").and_then(|v| v.as_str()) else {
            continue;
        };
        let Some(cues) = extract_lrc_cues(lrc) else {
            continue;
        };
        let item_dur = item.get("duration").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let diff = if duration_sec > 15.0 && item_dur > 15.0 {
            (item_dur - duration_sec).abs()
        } else {
            0.0
        };
        if duration_sec > 20.0 && item_dur > 15.0 && diff > 14.0 {
            continue;
        }
        if best.as_ref().is_none_or(|(best_diff, _)| diff < *best_diff) {
            best = Some((diff, cues));
        }
    }
    best.map(|(_, cues)| cues)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn start_whisper_realtime_transcribe(
    app: AppHandle,
    state: State<'_, AppState>,
    ticket_id: String,
    session_id: String,
    language: Option<String>,
    start_sec: Option<f64>,
    duration_total_sec: Option<f64>,
    chunk_sec: Option<f64>,
    auto_translate: Option<bool>,
    target_lang: Option<String>,
    chinese_script: Option<String>,
) -> Result<(), String> {
    ensure_media_pro_or_paywall(&app, ProFeatureKey::AiSubtitleStudy, "离线语音双语字幕")
        .await?;

    let target = state
        .media_stream_server
        .get_ticket(&ticket_id)
        .ok_or_else(|| "当前媒体会话不存在".to_string())?;

    let active_meta = state
        .active_media_player
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .filter(|s| s.session_id == session_id || s.ticket_id == ticket_id);

    let is_audio_track = active_meta
        .as_ref()
        .map(|s| s.asset_kind == MediaAssetKind::Audio)
        .unwrap_or(false);
    let song_title = active_meta
        .as_ref()
        .map(|s| {
            if !s.title_tag.trim().is_empty() {
                s.title_tag.trim().to_string()
            } else {
                s.title.trim().to_string()
            }
        })
        .unwrap_or_default();
    let song_artist = active_meta
        .as_ref()
        .map(|s| s.artist_tag.trim().to_string())
        .unwrap_or_default();

    // Cancel any previous running Whisper / lyrics job cleanly
    if let Ok(mut cancel_guard) = state.whisper_cancel.lock() {
        if let Some(prev) = cancel_guard.take() {
            prev.store(true, Ordering::SeqCst);
        }
    }
    let cancel_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
    if let Ok(mut cancel_guard) = state.whisper_cancel.lock() {
        *cancel_guard = Some(Arc::clone(&cancel_flag));
    }

    let (source_input, extra_headers) = match target {
        StreamTicketTarget::LocalFile { path, .. } => (path.to_string_lossy().into_owned(), None),
        StreamTicketTarget::RemoteHttp {
            url, auth_header, ..
        } => {
            if let Some(proxy_url) = state.media_stream_server.internal_remote_proxy_url(&ticket_id)
            {
                (proxy_url, None)
            } else {
                (url, auth_header.map(|(k, v)| format!("{k}: {v}\r\n")))
            }
        }
    };

    let lang = language.unwrap_or_else(|| "auto".to_string());
    let start_s = start_sec.unwrap_or(0.0).max(0.0);
    let first_win_s = chunk_sec.unwrap_or(14.0).clamp(8.0, 24.0);
    let total_s = duration_total_sec
        .filter(|v| v.is_finite() && *v > 1.0)
        .or_else(|| {
            active_meta
                .as_ref()
                .filter(|s| s.duration_ms > 1000)
                .map(|s| (s.duration_ms as f64) / 1000.0)
        })
        .unwrap_or(1800.0);
    let do_translate = auto_translate.unwrap_or(true);
    let tgt_lang = target_lang
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "zh-CN".to_string());
    let script_mode = chinese_script
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            if parse_chinese_script_target(&tgt_lang) == ChineseScriptTarget::Traditional {
                "zh-TW".to_string()
            } else {
                "zh-CN".to_string()
            }
        });
    let app_bg = app.clone();

    tauri::async_runtime::spawn(async move {
        fn read_translation_ctx(app_ref: &AppHandle) -> (pinshot_core::TranslationConfig, String) {
            let st = app_ref.state::<AppState>();
            let cfg = st
                .settings
                .lock()
                .map(|s| s.translation_config.clone())
                .unwrap_or_default();
            let sec = st.load_translation_secret().unwrap_or_default();
            (cfg, sec)
        }

        // ----------------------------------------------------------------
        // Tier 0 & Tier 1 Fast-Path for Music/Songs (< 1s synced lyrics + live translation)
        // ----------------------------------------------------------------
        if is_audio_track && !cancel_flag.load(Ordering::SeqCst) {
            let mut instant_cues: Option<(Vec<BilingualSubtitleCue>, &'static str)> = None;

            // Tier 0: Check embedded lyrics tags inside local audio file (0 ms offline)
            let ff_opt = app_bg
                .state::<AppState>()
                .media_manager
                .verified_ffmpeg_binary();
            if ff_opt.is_some() && !source_input.starts_with("http://") && !source_input.starts_with("https://") {
                let src_for_probe = source_input.clone();
                let ff_for_probe = ff_opt.clone();
                if let Ok(probed) = tauri::async_runtime::spawn_blocking(move || {
                    probe_media_universal(ff_for_probe.as_deref(), &src_for_probe, None)
                })
                .await
                {
                    if !probed.embedded_lyrics.is_empty() && probed.embedded_lyrics.contains('[') {
                        let mut parsed = parse_subtitle_text(&probed.embedded_lyrics, "lrc").cues;
                        parsed.retain(|c| !c.primary_text.trim().is_empty());
                        if parsed.len() >= 3 {
                            for (idx, c) in parsed.iter_mut().enumerate() {
                                c.id = format!("emb_{}_{}", c.start_ms, idx);
                            }
                            instant_cues = Some((parsed, "已秒速读取音频内嵌同步歌词"));
                        }
                    }
                }
            }

            // Tier 1: Synced LRC fast-path via LRCLIB when artist/title metadata is available
            // and the user has accepted online privacy consent.
            let online_allowed = app_bg.state::<AppState>().is_privacy_consent_accepted();
            if instant_cues.is_none()
                && online_allowed
                && !song_title.is_empty()
                && !cancel_flag.load(Ordering::SeqCst)
            {
                let _ = app_bg.emit(
                    "media-whisper-chunk",
                    WhisperChunkEventPayload {
                        session_id: session_id.clone(),
                        chunk_index: 0,
                        chunk_offset_ms: 0,
                        progress_pct: 12,
                        finished: false,
                        cues: Vec::new(),
                        message: "正在极速匹配同步歌词…".to_string(),
                    },
                );
                if let Some(synced) =
                    fetch_synced_song_lyrics_lrclib(&song_artist, &song_title, total_s).await
                {
                    instant_cues = Some((synced, "已秒速同步匹配全曲歌词"));
                }
            }

            if let Some((mut all_cues, source_label)) = instant_cues {
                if cancel_flag.load(Ordering::SeqCst) {
                    return;
                }
                for c in &mut all_cues {
                    c.primary_text =
                        normalize_chinese_script_for_target(&c.primary_text, &script_mode);
                }
                let total_lines = all_cues.len();
                let _ = app_bg.emit(
                    "media-whisper-chunk",
                    WhisperChunkEventPayload {
                        session_id: session_id.clone(),
                        chunk_index: 0,
                        chunk_offset_ms: 0,
                        progress_pct: if do_translate { 45 } else { 100 },
                        finished: !do_translate,
                        cues: all_cues.clone(),
                        message: if do_translate {
                            format!("{source_label}（共 {total_lines} 句），正在实时生成中文译文…")
                        } else {
                            format!("{source_label}（共 {total_lines} 句）")
                        },
                    },
                );

                if !do_translate {
                    return;
                }

                // Prioritize translating the batch containing the user's current playback timestamp FIRST
                // so the active lyric line gets its Chinese translation in < 1 second.
                let start_ms_now = (start_s * 1000.0).round() as u64;
                const BATCH: usize = 16;
                let mut batches: Vec<Vec<BilingualSubtitleCue>> =
                    all_cues.chunks(BATCH).map(|c| c.to_vec()).collect();
                if let Some(cur_b) = batches.iter().position(|b| {
                    b.first().is_some_and(|f| f.start_ms <= start_ms_now)
                        && b.last().is_some_and(|l| l.end_ms + 8000 >= start_ms_now)
                }) {
                    if cur_b > 0 {
                        let priority = batches.remove(cur_b);
                        batches.insert(0, priority);
                    }
                }

                let (t_cfg, t_sec) = read_translation_ctx(&app_bg);
                let total_batches = batches.len().max(1);
                let mut translated_batches = 0usize;
                for (bi, mut batch) in batches.into_iter().enumerate() {
                    if cancel_flag.load(Ordering::SeqCst) {
                        return;
                    }
                    let inputs: Vec<(String, String)> = batch
                        .iter()
                        .map(|c| (c.id.clone(), c.primary_text.clone()))
                        .collect();
                    if let Ok((tr_items, _lbl)) =
                        translate_cues_with_zero_config_fallback(&t_cfg, &t_sec, &inputs, &tgt_lang)
                            .await
                    {
                        for tr in tr_items {
                            if let Some(c) = batch.iter_mut().find(|x| x.id == tr.id) {
                                c.secondary_text = tr.translated_text;
                            }
                        }
                        translated_batches += 1;
                    }
                    if cancel_flag.load(Ordering::SeqCst) {
                        return;
                    }
                    let done_b = bi + 1;
                    let is_last = done_b >= total_batches;
                    let pct = (45 + ((done_b * 55) / total_batches)) as u8;
                    let _ = app_bg.emit(
                        "media-whisper-chunk",
                        WhisperChunkEventPayload {
                            session_id: session_id.clone(),
                            chunk_index: done_b as u32,
                            chunk_offset_ms: 0,
                            progress_pct: if is_last { 100 } else { pct.min(99) },
                            finished: is_last,
                            cues: batch,
                            message: if is_last {
                                if translated_batches > 0 {
                                    format!("全曲双语歌词已同步就绪（共 {total_lines} 句）")
                                } else {
                                    format!("{source_label}（共 {total_lines} 句，翻译网络暂不可用）")
                                }
                            } else {
                                format!("正在实时翻译双语歌词（{done_b}/{total_batches}）…")
                            },
                        },
                    );
                }
                return;
            }
        }

        // ----------------------------------------------------------------
        // Tier 2: Supercharged Single-Process Live Streaming Offline Whisper
        // ----------------------------------------------------------------
        let app_probe = app_bg.clone();
        let probe_res = tauri::async_runtime::spawn_blocking(move || {
            let st = app_probe.state::<AppState>();
            let mut ff = st.media_manager.verified_ffmpeg_binary();
            if ff.is_none() {
                if let Some(cand) = st.media_manager.detect_system_ffmpeg().into_iter().next() {
                    let _ = st.media_manager.enable_system_ffmpeg(Path::new(&cand.path));
                    ff = st.media_manager.verified_ffmpeg_binary();
                }
            }
            let wh_mgr = st.media_manager.whisper_manager();
            let wh = wh_mgr
                .auto_bind_detected_if_missing()
                .unwrap_or_else(|| wh_mgr.get_status());
            (ff, wh)
        })
        .await;

        let (mut ff, mut wh_status) = match probe_res {
            Ok(pair) => pair,
            Err(e) => {
                let _ = app_bg.emit(
                    "media-whisper-chunk",
                    WhisperChunkEventPayload {
                        session_id,
                        chunk_index: 0,
                        chunk_offset_ms: 0,
                        progress_pct: 100,
                        finished: true,
                        cues: Vec::new(),
                        message: format!("检测离线语音插件异常: {e}"),
                    },
                );
                return;
            }
        };

        if wh_status.active_model_path.is_empty() {
            let _ = app_bg.emit(
                "media-whisper-chunk",
                WhisperChunkEventPayload {
                    session_id,
                    chunk_index: 0,
                    chunk_offset_ms: 0,
                    progress_pct: 100,
                    finished: true,
                    cues: Vec::new(),
                    message: "请先在「扩展插件」任选一个离线语音包下载，安装后自动可用".to_string(),
                },
            );
            return;
        }
        if !wh_status.binary_installed {
            let st_ref = app_bg.state::<AppState>();
            match ensure_whisper_engine_ready_internal(&app_bg, &st_ref, true).await {
                Ok(ready) => wh_status = ready,
                Err(e) => {
                    let _ = app_bg.emit(
                        "media-whisper-chunk",
                        WhisperChunkEventPayload {
                            session_id,
                            chunk_index: 0,
                            chunk_offset_ms: 0,
                            progress_pct: 100,
                            finished: true,
                            cues: Vec::new(),
                            message: e,
                        },
                    );
                    return;
                }
            }
        }
        if !wh_status.binary_installed {
            let _ = app_bg.emit(
                "media-whisper-chunk",
                WhisperChunkEventPayload {
                    session_id,
                    chunk_index: 0,
                    chunk_offset_ms: 0,
                    progress_pct: 100,
                    finished: true,
                    cues: Vec::new(),
                    message: "离线语音插件尚未准备就绪，请前往「扩展插件」重试".to_string(),
                },
            );
            return;
        }
        if ff.is_none() {
            let _ = crate::commands::media::download_official_ffmpeg(
                app_bg.clone(),
                app_bg.state::<AppState>(),
            )
            .await;
            let app_reprobe = app_bg.clone();
            ff = tauri::async_runtime::spawn_blocking(move || {
                app_reprobe
                    .state::<AppState>()
                    .media_manager
                    .verified_ffmpeg_binary()
            })
            .await
            .unwrap_or(None);
        }
        let Some(ff) = ff else {
            let _ = app_bg.emit(
                "media-whisper-chunk",
                WhisperChunkEventPayload {
                    session_id,
                    chunk_index: 0,
                    chunk_offset_ms: 0,
                    progress_pct: 100,
                    finished: true,
                    cues: Vec::new(),
                    message: "实时识别需要先在「扩展插件」一键安装「全格式影音扩展包」".to_string(),
                },
            );
            return;
        };

        let tmp_dir = app_bg
            .state::<AppState>()
            .app_data_dir
            .join("transcode_tmp");
        let _ = fs::create_dir_all(&tmp_dir);

        // Plan streaming segments:
        // 1) Fast priority opener [start_s, start_s + first_win_s] with tight `--audio-ctx`
        //    so the user sees live lyrics at their current timestamp within a few seconds;
        // 2) Continuous 180s single-process streaming segments for the rest (zero model reloads!);
        // 3) Backfill [0, start_s] if started mid-track so the entire file has full lyrics.
        let mut plan: Vec<(f64, f64)> = Vec::new();
        let rem_from_start = (total_s - start_s).max(0.0);
        if rem_from_start > 0.5 {
            if rem_from_start <= first_win_s + 4.0 {
                plan.push((start_s, rem_from_start));
            } else {
                plan.push((start_s, first_win_s));
                let mut cur = start_s + first_win_s;
                while cur < total_s - 0.5 {
                    let dur = (total_s - cur).min(180.0);
                    plan.push((cur, dur));
                    cur += dur;
                }
            }
        }
        if start_s > 3.0 {
            let mut cur = 0.0;
            while cur < start_s - 0.5 {
                let dur = (start_s - cur).min(180.0);
                plan.push((cur, dur));
                cur += dur;
            }
        }
        if plan.is_empty() {
            plan.push((0.0, total_s.min(180.0)));
        }

        // Spawn decoupled bounded async translation worker so Whisper NEVER stalls or OOMs
        let (tr_tx, mut tr_rx) = tokio::sync::mpsc::channel::<BilingualSubtitleCue>(256);
        let tr_handle = if do_translate {
            let app_tr = app_bg.clone();
            let sess_tr = session_id.clone();
            let tgt_tr = tgt_lang.clone();
            let cancel_tr = Arc::clone(&cancel_flag);
            Some(tauri::async_runtime::spawn(async move {
                let (t_cfg, t_sec) = read_translation_ctx(&app_tr);
                let mut batch: Vec<BilingualSubtitleCue> = Vec::new();
                let mut seq_num = 10_000u32;

                loop {
                    if cancel_tr.load(Ordering::SeqCst) {
                        break;
                    }
                    let next_item = if batch.is_empty() {
                        tr_rx.recv().await
                    } else {
                        match tokio::time::timeout(
                            std::time::Duration::from_millis(320),
                            tr_rx.recv(),
                        )
                        .await
                        {
                            Ok(v) => v,
                            Err(_) => {
                                // Flush accumulated batch immediately for crisp real-time translation
                                let mut to_send = std::mem::take(&mut batch);
                                let inputs: Vec<(String, String)> = to_send
                                    .iter()
                                    .map(|c| (c.id.clone(), c.primary_text.clone()))
                                    .collect();
                                if let Ok((trs, _)) = translate_cues_with_zero_config_fallback(
                                    &t_cfg, &t_sec, &inputs, &tgt_tr,
                                )
                                .await
                                {
                                    for tr in trs {
                                        if let Some(c) = to_send.iter_mut().find(|x| x.id == tr.id)
                                        {
                                            c.secondary_text = tr.translated_text;
                                        }
                                    }
                                    if !cancel_tr.load(Ordering::SeqCst) {
                                        seq_num = seq_num.wrapping_add(1);
                                        let _ = app_tr.emit(
                                            "media-whisper-chunk",
                                            WhisperChunkEventPayload {
                                                session_id: sess_tr.clone(),
                                                chunk_index: seq_num,
                                                chunk_offset_ms: 0,
                                                progress_pct: 0, // 0 = translation patch (UI keeps current progress)
                                                finished: false,
                                                cues: to_send,
                                                message: String::new(),
                                            },
                                        );
                                    }
                                }
                                continue;
                            }
                        }
                    };

                    match next_item {
                        Some(cue) => {
                            batch.push(cue);
                            if batch.len() >= 4 {
                                let mut to_send = std::mem::take(&mut batch);
                                let inputs: Vec<(String, String)> = to_send
                                    .iter()
                                    .map(|c| (c.id.clone(), c.primary_text.clone()))
                                    .collect();
                                if let Ok((trs, _)) = translate_cues_with_zero_config_fallback(
                                    &t_cfg, &t_sec, &inputs, &tgt_tr,
                                )
                                .await
                                {
                                    for tr in trs {
                                        if let Some(c) = to_send.iter_mut().find(|x| x.id == tr.id)
                                        {
                                            c.secondary_text = tr.translated_text;
                                        }
                                    }
                                    if !cancel_tr.load(Ordering::SeqCst) {
                                        seq_num = seq_num.wrapping_add(1);
                                        let _ = app_tr.emit(
                                            "media-whisper-chunk",
                                            WhisperChunkEventPayload {
                                                session_id: sess_tr.clone(),
                                                chunk_index: seq_num,
                                                chunk_offset_ms: 0,
                                                progress_pct: 0,
                                                finished: false,
                                                cues: to_send,
                                                message: String::new(),
                                            },
                                        );
                                    }
                                }
                            }
                        }
                        None => {
                            if !batch.is_empty() && !cancel_tr.load(Ordering::SeqCst) {
                                let mut to_send = std::mem::take(&mut batch);
                                let inputs: Vec<(String, String)> = to_send
                                    .iter()
                                    .map(|c| (c.id.clone(), c.primary_text.clone()))
                                    .collect();
                                if let Ok((trs, _)) = translate_cues_with_zero_config_fallback(
                                    &t_cfg, &t_sec, &inputs, &tgt_tr,
                                )
                                .await
                                {
                                    for tr in trs {
                                        if let Some(c) = to_send.iter_mut().find(|x| x.id == tr.id)
                                        {
                                            c.secondary_text = tr.translated_text;
                                        }
                                    }
                                    if !cancel_tr.load(Ordering::SeqCst) {
                                        seq_num = seq_num.wrapping_add(1);
                                        let _ = app_tr.emit(
                                            "media-whisper-chunk",
                                            WhisperChunkEventPayload {
                                                session_id: sess_tr.clone(),
                                                chunk_index: seq_num,
                                                chunk_offset_ms: 0,
                                                progress_pct: 0,
                                                finished: false,
                                                cues: to_send,
                                                message: String::new(),
                                            },
                                        );
                                    }
                                }
                            }
                            break;
                        }
                    }
                }
            }))
        } else {
            None
        };

        let threads = optimal_whisper_threads();
        let total_planned_s: f64 = plan.iter().map(|(_, d)| *d).sum::<f64>().max(1.0);
        let mut completed_s = 0.0f64;
        let mut emitted_lines = 0usize;
        let mut fatal_err: Option<String> = None;

        for (seg_idx, (seg_start, seg_dur)) in plan.iter().copied().enumerate() {
            if cancel_flag.load(Ordering::SeqCst) {
                break;
            }
            let _ = app_bg.emit(
                "media-whisper-chunk",
                WhisperChunkEventPayload {
                    session_id: session_id.clone(),
                    chunk_index: seg_idx as u32,
                    chunk_offset_ms: 0,
                    progress_pct: ((completed_s / total_planned_s) * 96.0).clamp(3.0, 96.0).round() as u8,
                    finished: false,
                    cues: Vec::new(),
                    message: if seg_idx == 0 {
                        "正在准备离线语音包并优先识别当前进度…".to_string()
                    } else {
                        format!("正在连续识别后续片段（已提取 {emitted_lines} 句）…")
                    },
                },
            );

            let wav_path = tmp_dir.join(format!(
                "wh_{}_{}.wav",
                session_id.replace(|c: char| !c.is_ascii_alphanumeric(), ""),
                seg_idx
            ));
            let ff_clone = ff.clone();
            let src_clone = source_input.clone();
            let hdr_clone = extra_headers.clone();
            let wav_clone = wav_path.clone();
            let lang_clone = lang.clone();
            let wh_mgr = app_bg
                .state::<AppState>()
                .media_manager
                .whisper_manager()
                .clone();
            let cancel_for_seg = Arc::clone(&cancel_flag);
            let app_stream = app_bg.clone();
            let sess_stream = session_id.clone();
            let tr_tx_seg = if do_translate {
                Some(tr_tx.clone())
            } else {
                None
            };
            let seg_offset_ms = (seg_start * 1000.0).round() as u64;
            let script_mode_seg = script_mode.clone();
            let whisper_prompt = if lang_clone == "auto" || lang_clone == "zh" {
                match parse_chinese_script_target(&script_mode_seg) {
                    ChineseScriptTarget::Simplified => {
                        Some("以下是普通话简体中文字幕。".to_string())
                    }
                    ChineseScriptTarget::Traditional => {
                        Some("以下是繁體中文字幕。".to_string())
                    }
                    ChineseScriptTarget::Preserve => None,
                }
            } else {
                None
            };
            let opts = WhisperTranscribeOptions {
                is_music: is_audio_track,
                audio_ctx_override: compute_whisper_audio_ctx(seg_dur),
                threads,
                max_line_chars: 72,
                initial_prompt: whisper_prompt,
            };

            let seg_res = tauri::async_runtime::spawn_blocking(move || {
                let _wav_guard = TempPathGuard(Some(wav_clone.clone()));
                let has_audio = WhisperPluginManager::extract_pcm16k_wav_chunk_ex(
                    &ff_clone,
                    &src_clone,
                    seg_start,
                    seg_dur,
                    &wav_clone,
                    hdr_clone.as_deref(),
                    is_audio_track,
                    Some(cancel_for_seg.as_ref()),
                )
                .map_err(|e| e.to_string())?;
                if !has_audio {
                    return Ok::<usize, String>(0);
                }
                let mut local_count = 0usize;
                let mut emit_buf: Vec<BilingualSubtitleCue> = Vec::with_capacity(4);
                let mut last_emit_at = std::time::Instant::now();
                let mut last_live_pct: u8 = 4;
                wh_mgr
                    .transcribe_wav_streaming_cancelable(
                        &wav_clone,
                        &lang_clone,
                        None,
                        &opts,
                        Some(cancel_for_seg.as_ref()),
                        |mut cue| {
                            if cancel_for_seg.load(Ordering::SeqCst) {
                                return;
                            }
                            let rel_end_s = (cue.end_ms as f64) / 1000.0;
                            cue.start_ms = cue.start_ms.saturating_add(seg_offset_ms);
                            cue.end_ms = cue.end_ms.saturating_add(seg_offset_ms);
                            cue.id = format!("wh_{}", cue.start_ms);
                            cue.primary_text = normalize_chinese_script_for_target(
                                &cue.primary_text,
                                &script_mode_seg,
                            );
                            local_count += 1;
                            last_live_pct = (((completed_s + rel_end_s.min(seg_dur))
                                / total_planned_s)
                                * 96.0)
                                .clamp(4.0, 98.0)
                                .round() as u8;
                            if let Some(tx) = &tr_tx_seg {
                                let _ = tx.try_send(cue.clone());
                            }
                            emit_buf.push(cue);
                            // Emit immediately on first cue for instant responsiveness, then micro-batch
                            if local_count == 1
                                || emit_buf.len() >= 4
                                || last_emit_at.elapsed() >= std::time::Duration::from_millis(220)
                            {
                                let batch_cues = std::mem::take(&mut emit_buf);
                                last_emit_at = std::time::Instant::now();
                                let _ = app_stream.emit(
                                    "media-whisper-chunk",
                                    WhisperChunkEventPayload {
                                        session_id: sess_stream.clone(),
                                        chunk_index: seg_idx as u32,
                                        chunk_offset_ms: 0,
                                        progress_pct: last_live_pct,
                                        finished: false,
                                        cues: batch_cues,
                                        message: format!(
                                            "正在实时识别并生成字幕（已提取 {} 句）…",
                                            emitted_lines + local_count
                                        ),
                                    },
                                );
                            }
                        },
                    )
                    .map_err(|e| e.to_string())?;
                if !emit_buf.is_empty() && !cancel_for_seg.load(Ordering::SeqCst) {
                    let _ = app_stream.emit(
                        "media-whisper-chunk",
                        WhisperChunkEventPayload {
                            session_id: sess_stream.clone(),
                            chunk_index: seg_idx as u32,
                            chunk_offset_ms: 0,
                            progress_pct: last_live_pct,
                            finished: false,
                            cues: emit_buf,
                            message: format!(
                                "正在实时识别并生成字幕（已提取 {} 句）…",
                                emitted_lines + local_count
                            ),
                        },
                    );
                }
                Ok(local_count)
            })
            .await;

            if cancel_flag.load(Ordering::SeqCst) {
                break;
            }
            match seg_res {
                Ok(Ok(cnt)) => {
                    emitted_lines += cnt;
                    completed_s += seg_dur;
                }
                Ok(Err(err)) => {
                    fatal_err = Some(err);
                    break;
                }
                Err(_) => break,
            }
        }

        // Wait for any remaining async translations to flush before marking finished
        drop(tr_tx);
        if let Some(h) = tr_handle {
            let _ = h.await;
        }
        if !cancel_flag.load(Ordering::SeqCst) {
            let _ = app_bg.emit(
                "media-whisper-chunk",
                WhisperChunkEventPayload {
                    session_id,
                    chunk_index: 99_999,
                    chunk_offset_ms: 0,
                    progress_pct: 100,
                    finished: true,
                    cues: Vec::new(),
                    message: fatal_err.unwrap_or_else(|| {
                        if emitted_lines > 0 {
                            format!("实时识别与双语翻译已完成（共 {emitted_lines} 句）")
                        } else {
                            "离线语音识别已完成（当前片段未检测到清晰人声）".to_string()
                        }
                    }),
                },
            );
        }
    });

    Ok(())
}

#[tauri::command]
pub fn cancel_whisper_transcribe(state: State<'_, AppState>) -> Result<(), String> {
    if let Ok(mut guard) = state.whisper_cancel.lock() {
        if let Some(flag) = guard.take() {
            flag.store(true, Ordering::SeqCst);
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn translate_subtitle_cues(
    app: AppHandle,
    cues: Vec<BilingualSubtitleCue>,
    target_lang: Option<String>,
    chinese_script: Option<String>,
) -> Result<Vec<BilingualSubtitleCue>, String> {
    ensure_media_pro_or_paywall(&app, ProFeatureKey::AiSubtitleStudy, "双语字幕批量翻译").await?;
    if cues.is_empty() {
        return Ok(Vec::new());
    }
    if cues.len() > MAX_SUBTITLE_TRANSLATE_CUES {
        return Err(format!(
            "单次批量翻译最多支持 {MAX_SUBTITLE_TRANSLATE_CUES} 条字幕（当前 {} 条）",
            cues.len()
        ));
    }

    let app_ctx = app.clone();
    let (cfg, secret) = tauri::async_runtime::spawn_blocking(move || {
        let st = app_ctx.state::<AppState>();
        let cfg = st
            .settings
            .lock()
            .map(|s| s.translation_config.clone())
            .unwrap_or_default();
        let sec = st.load_translation_secret().unwrap_or_default();
        (cfg, sec)
    })
    .await
    .map_err(|e| format!("读取翻译配置异常: {e}"))?;

    let lang = target_lang
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            if cfg.target_lang.trim().is_empty() {
                "zh-CN".to_string()
            } else {
                cfg.target_lang.clone()
            }
        });

    let script_mode = chinese_script
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            if parse_chinese_script_target(&lang) == ChineseScriptTarget::Traditional {
                "zh-TW".to_string()
            } else {
                "zh-CN".to_string()
            }
        });

    let mut result = cues;
    for cue in &mut result {
        if cue.primary_text.chars().count() > MAX_SUBTITLE_CUE_CHARS {
            cue.primary_text = cue.primary_text.chars().take(MAX_SUBTITLE_CUE_CHARS).collect();
        }
        cue.primary_text = normalize_chinese_script_for_target(&cue.primary_text, &script_mode);
    }

    const BATCH_SIZE: usize = 32;
    let sem = Arc::new(tokio::sync::Semaphore::new(3));
    let mut join_set = tokio::task::JoinSet::new();
    for chunk in result.chunks(BATCH_SIZE) {
        let inputs: Vec<(String, String)> = chunk
            .iter()
            .filter(|c| !c.primary_text.trim().is_empty())
            .map(|c| (c.id.clone(), c.primary_text.clone()))
            .collect();
        if inputs.is_empty() {
            continue;
        }
        let sem_c = Arc::clone(&sem);
        let cfg_c = cfg.clone();
        let sec_c = secret.clone();
        let lang_c = lang.clone();
        join_set.spawn(async move {
            let _permit = sem_c
                .acquire_owned()
                .await
                .map_err(|_| "翻译并发控制异常".to_string())?;
            let (items, _lbl) =
                translate_cues_with_zero_config_fallback(&cfg_c, &sec_c, &inputs, &lang_c).await?;
            Ok::<Vec<pinshot_core::TranslatedBlockItem>, String>(items)
        });
    }

    let mut translated_by_id: std::collections::HashMap<String, String> =
        std::collections::HashMap::with_capacity(result.len());
    while let Some(joined) = join_set.join_next().await {
        let items = joined.map_err(|e| format!("批量翻译任务异常: {e}"))??;
        for tr in items {
            translated_by_id.insert(tr.id, tr.translated_text);
        }
    }
    for cue in &mut result {
        if let Some(tr) = translated_by_id.remove(&cue.id) {
            cue.secondary_text = tr;
        }
    }
    Ok(result)
}

#[tauri::command]
pub async fn lookup_study_word(
    app: AppHandle,
    word: String,
    context_sentence: Option<String>,
    use_ai_context: Option<bool>,
) -> Result<WordLookupResult, String> {
    let mut res = lookup_word_offline(&word, None);
    if !use_ai_context.unwrap_or(false) {
        return Ok(res);
    }
    ensure_media_pro_or_paywall(&app, ProFeatureKey::AiSubtitleStudy, "AI 语境划词精讲").await?;

    let app_ctx = app.clone();
    let (cfg, secret) = tauri::async_runtime::spawn_blocking(move || {
        let st = app_ctx.state::<AppState>();
        let cfg = st
            .settings
            .lock()
            .map(|s| s.translation_config.clone())
            .unwrap_or_default();
        let sec = st.load_translation_secret().unwrap_or_default();
        (cfg, sec)
    })
    .await
    .map_err(|e| format!("读取翻译配置失败: {e}"))?;

    let ctx = context_sentence.unwrap_or_default();
    let prompt_text = if ctx.trim().is_empty() {
        format!("Explain the word \"{}\" concisely in Chinese (phonetic, POS, core meaning).", res.query)
    } else {
        format!(
            "Explain \"{}\" in the context of \"{}\" concisely in Chinese (meaning in context + nuance).",
            res.query,
            ctx.trim()
        )
    };
    let inputs = vec![("word_ctx".to_string(), prompt_text)];
    let (items, label) = call_translation_provider(&cfg, &secret, &inputs, "zh-CN").await?;
    if let Some(first) = items.first() {
        res.meaning_zh = first.translated_text.clone();
        res.source = format!("语境精讲 · {label}");
        res.found = true;
    }
    Ok(res)
}

#[tauri::command]
pub fn list_vocab_cards(state: State<'_, AppState>) -> Result<Vec<VocabCardItem>, String> {
    state
        .vocab_cards
        .lock()
        .map(|v| v.clone())
        .map_err(|_| "vocab lock poisoned".to_string())
}

#[tauri::command]
pub async fn save_vocab_card(
    app: AppHandle,
    state: State<'_, AppState>,
    mut card: VocabCardItem,
) -> Result<Vec<VocabCardItem>, String> {
    ensure_media_pro_or_paywall(&app, ProFeatureKey::AiSubtitleStudy, "精听生词本").await?;
    if card.word.trim().is_empty() {
        return Err("生词不能为空".to_string());
    }
    if card.id.trim().is_empty() {
        card.id = format!("vc_{}", uuid::Uuid::new_v4().simple());
    }
    if card.created_at == 0 {
        card.created_at = now_epoch_ms();
    }
    let snapshot = {
        let mut list = state
            .vocab_cards
            .lock()
            .map_err(|_| "vocab lock poisoned".to_string())?;
        if let Some(existing) = list
            .iter_mut()
            .find(|x| x.id == card.id || x.lemma.eq_ignore_ascii_case(&card.lemma))
        {
            existing.meaning_zh = card.meaning_zh;
            existing.context_sentence = card.context_sentence;
            existing.context_translation = card.context_translation;
            existing.timestamp_ms = card.timestamp_ms;
            existing.review_count = existing.review_count.saturating_add(1);
        } else {
            list.insert(0, card);
        }
        list.clone()
    };
    let to_persist = snapshot.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        app.state::<AppState>().persist_vocab_cards(&to_persist);
    })
    .await;
    Ok(snapshot)
}

#[tauri::command]
pub async fn delete_vocab_card(
    app: AppHandle,
    state: State<'_, AppState>,
    card_id: String,
) -> Result<Vec<VocabCardItem>, String> {
    let snapshot = {
        let mut list = state
            .vocab_cards
            .lock()
            .map_err(|_| "vocab lock poisoned".to_string())?;
        list.retain(|x| x.id != card_id);
        list.clone()
    };
    let to_persist = snapshot.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        app.state::<AppState>().persist_vocab_cards(&to_persist);
    })
    .await;
    Ok(snapshot)
}

#[tauri::command]
pub async fn toggle_vocab_mastered(
    app: AppHandle,
    state: State<'_, AppState>,
    card_id: String,
) -> Result<Vec<VocabCardItem>, String> {
    let snapshot = {
        let mut list = state
            .vocab_cards
            .lock()
            .map_err(|_| "vocab lock poisoned".to_string())?;
        if let Some(item) = list.iter_mut().find(|x| x.id == card_id) {
            item.mastered = !item.mastered;
            item.review_count = item.review_count.saturating_add(1);
        }
        list.clone()
    };
    let to_persist = snapshot.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        app.state::<AppState>().persist_vocab_cards(&to_persist);
    })
    .await;
    Ok(snapshot)
}

#[tauri::command]
pub async fn export_vocab_cards(
    app: AppHandle,
    state: State<'_, AppState>,
    format: String,
    target_path: String,
) -> Result<String, String> {
    ensure_media_pro_or_paywall(&app, ProFeatureKey::AiSubtitleStudy, "导出 Anki / Markdown 生词本")
        .await?;
    let cards = state
        .vocab_cards
        .lock()
        .map_err(|_| "vocab lock poisoned".to_string())?
        .clone();
    let content = if format.eq_ignore_ascii_case("anki") || format.eq_ignore_ascii_case("tsv") {
        export_vocab_anki_tsv(&cards)
    } else {
        export_vocab_markdown(&cards)
    };
    let out_path = crate::state::validate_export_target_path(
        &target_path,
        &["md", "txt", "tsv", "csv"],
        &state.app_data_dir,
    )?;
    tokio::fs::write(&out_path, content.as_bytes())
        .await
        .map_err(|e| format!("写入生词本文件失败: {e}"))?;
    Ok(out_path.to_string_lossy().into_owned())
}

#[tauri::command]
pub async fn export_bilingual_subtitle_file(
    state: State<'_, AppState>,
    cues: Vec<BilingualSubtitleCue>,
    format: String,
    font_name: Option<String>,
    target_path: String,
) -> Result<String, String> {
    let out_path = crate::state::validate_export_target_path(
        &target_path,
        &["srt", "ass", "vtt", "lrc"],
        &state.app_data_dir,
    )?;
    let content = if format.eq_ignore_ascii_case("ass") {
        export_bilingual_ass(&cues, font_name.as_deref().unwrap_or("Noto Sans SC"))
    } else if format.eq_ignore_ascii_case("lrc") {
        export_bilingual_lrc(&cues)
    } else {
        export_bilingual_srt(&cues)
    };
    tokio::fs::write(&out_path, content.as_bytes())
        .await
        .map_err(|e| format!("保存双语字幕文件失败: {e}"))?;
    Ok(out_path.to_string_lossy().into_owned())
}

// ============================================================================
// Cloud Drive / NAS Media Sources & Poster Wall Scraper
// ============================================================================

#[tauri::command]
pub fn get_media_source_presets() -> Vec<MediaSourcePreset> {
    canonical_media_source_presets()
}

#[tauri::command]
pub fn list_media_sources(state: State<'_, AppState>) -> Result<Vec<MediaSourceConfig>, String> {
    state
        .media_sources
        .lock()
        .map(|g| g.clone())
        .map_err(|_| "media sources lock poisoned".to_string())
}

#[tauri::command]
pub async fn save_media_source(
    app: AppHandle,
    state: State<'_, AppState>,
    mut config: MediaSourceConfig,
    secret: Option<String>,
    clear_secret: Option<bool>,
) -> Result<Vec<MediaSourceConfig>, String> {
    if !state.is_privacy_consent_accepted() {
        return Err("请先同意隐私声明后再配置媒体源".to_string());
    }
    if config.kind != MediaSourceKind::LocalFolder {
        ensure_media_pro_or_paywall(&app, ProFeatureKey::MediaPosterWall, "云盘 / NAS 媒体源接入")
            .await?;
    }
    config.name = config.name.trim().to_string();
    config.endpoint = config.endpoint.trim().to_string();
    config.root_path = config.root_path.trim().to_string();
    config.username = config.username.trim().to_string();
    if config.name.is_empty() {
        return Err("请填写媒体源名称".to_string());
    }
    if config.endpoint.is_empty() {
        return Err("请填写媒体源地址或本地目录路径".to_string());
    }
    if has_header_injection_chars(&config.endpoint) || has_header_injection_chars(&config.username) {
        return Err("媒体源地址或用户名包含非法控制字符".to_string());
    }
    if let Some(ref sec) = secret {
        if has_header_injection_chars(sec) {
            return Err("密码或 API Key 包含非法换行/控制字符".to_string());
        }
    }
    match config.kind {
        MediaSourceKind::Smb => {
            config.endpoint = normalize_smb_unc_path(&config.endpoint)?;
        }
        MediaSourceKind::LocalFolder => {
            let p = Path::new(&config.endpoint);
            if p.parent().is_none() || config.endpoint == "/" || config.endpoint.len() <= 3 {
                return Err("请勿直接将系统根目录添加为本地媒体源，请选择具体媒体文件夹".to_string());
            }
        }
        _ => {
            let parsed = reqwest::Url::parse(&config.endpoint)
                .map_err(|_| "媒体源地址格式无效，请输入完整的 http:// 或 https:// 地址".to_string())?;
            if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
                return Err("媒体源地址仅支持 http:// 或 https:// 协议".to_string());
            }
        }
    }
    if config.id.trim().is_empty() {
        config.id = format!("msrc_{}", uuid::Uuid::new_v4().simple());
    } else if !is_valid_source_id(&config.id) {
        return Err("媒体源 ID 格式不合法".to_string());
    }

    let key = keyring_key_for_media_source(&config.id);
    let app_dir_kr = state.app_data_dir.clone();
    let cfg_id_kr = config.id.clone();
    let clear_sec = clear_secret.unwrap_or(false);
    config.has_secret = tauri::async_runtime::spawn_blocking(move || -> Result<bool, String> {
        if clear_sec {
            keyring_delete_secret(&key, Some(&app_dir_kr));
            Ok(false)
        } else if let Some(sec) = secret.filter(|s| !s.trim().is_empty()) {
            keyring_set_secret(&key, &sec, Some(&app_dir_kr))
                .map_err(|e| format!("保存媒体源凭据至系统钥匙串失败: {e}"))?;
            Ok(true)
        } else {
            Ok(!load_media_source_secret(&app_dir_kr, &cfg_id_kr).is_empty())
        }
    })
    .await
    .map_err(|e| format!("存取系统钥匙串线程异常: {e}"))??;

    let snapshot = {
        let mut list = state
            .media_sources
            .lock()
            .map_err(|_| "media sources lock poisoned".to_string())?;
        if let Some(pos) = list.iter().position(|s| s.id == config.id) {
            list[pos] = config;
        } else {
            list.push(config);
        }
        list.clone()
    };
    let to_persist = snapshot.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        app.state::<AppState>().persist_media_sources(&to_persist);
    })
    .await;
    Ok(snapshot)
}

#[tauri::command]
pub async fn delete_media_source(
    app: AppHandle,
    state: State<'_, AppState>,
    source_id: String,
) -> Result<Vec<MediaSourceConfig>, String> {
    let sources_snapshot = {
        let mut list = state
            .media_sources
            .lock()
            .map_err(|_| "media sources lock poisoned".to_string())?;
        list.retain(|s| s.id != source_id);
        list.clone()
    };
    let posters_snapshot = state.poster_wall_items.lock().ok().map(|mut items| {
        items.retain(|it| it.source_id != source_id);
        items.clone()
    });

    let src_persist = sources_snapshot.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        let st = app.state::<AppState>();
        keyring_delete_secret(
            &keyring_key_for_media_source(&source_id),
            Some(&st.app_data_dir),
        );
        st.persist_media_sources(&src_persist);
        if let Some(posters) = posters_snapshot {
            st.persist_poster_wall(&posters);
        }
    })
    .await;
    Ok(sources_snapshot)
}

#[tauri::command]
pub async fn test_media_source_connection(
    state: State<'_, AppState>,
    config: MediaSourceConfig,
    secret_override: Option<String>,
) -> Result<String, String> {
    // Only reuse the stored keyring secret when `config.id` matches a persisted source AND
    // `config.endpoint` shares the exact same (scheme, host, port) origin, preventing exfiltration
    // of saved NAS/Emby credentials to a modified or untrusted endpoint.
    let saved_same_origin = if config.id.is_empty() {
        false
    } else {
        state
            .media_sources
            .lock()
            .ok()
            .and_then(|list| list.iter().find(|s| s.id == config.id).cloned())
            .is_some_and(|saved| urls_share_origin(&config.endpoint, &saved.endpoint))
    };
    let stored_secret = if saved_same_origin {
        let app_dir = state.app_data_dir.clone();
        let src_id = config.id.clone();
        tauri::async_runtime::spawn_blocking(move || load_media_source_secret(&app_dir, &src_id))
            .await
            .unwrap_or_default()
    } else {
        String::new()
    };
    let secret = secret_override
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(stored_secret);

    match config.kind {
        MediaSourceKind::LocalFolder => {
            let p = PathBuf::from(config.endpoint.trim());
            let p_disp = p.display().to_string();
            let count = tauri::async_runtime::spawn_blocking(move || {
                if !p.is_dir() {
                    return Err(format!("本地文件夹不存在或不可访问: {}", p.display()));
                }
                Ok(fs::read_dir(&p).map(|it| it.count()).unwrap_or(0))
            })
            .await
            .map_err(|e| format!("检测目录失败 ({p_disp}): {e}"))??;
            Ok(format!("本地目录可用（共检测到 {count} 个子项）"))
        }
        MediaSourceKind::Smb => {
            let unc = normalize_smb_unc_path(&config.endpoint)?;
            let unc_clone = unc.clone();
            let count_opt = tauri::async_runtime::spawn_blocking(move || {
                let p = PathBuf::from(&unc_clone);
                if p.is_dir() {
                    Some(fs::read_dir(&p).map(|it| it.count()).unwrap_or(0))
                } else {
                    None
                }
            })
            .await
            .map_err(|e| e.to_string())?;
            if let Some(count) = count_opt {
                Ok(format!("SMB 共享连通成功（{unc} · {count} 项）"))
            } else {
                Ok(format!(
                    "SMB 路径格式校验通过（{unc}）；若尚未挂载，请先在系统文件管理器映射网络驱动器后扫描"
                ))
            }
        }
        MediaSourceKind::Emby | MediaSourceKind::Jellyfin => {
            let base = config.endpoint.trim().trim_end_matches('/');
            let parsed = reqwest::Url::parse(base)
                .map_err(|_| "请填写有效的 http:// 或 https:// 媒体服务器地址".to_string())?;
            if !matches!(parsed.scheme(), "http" | "https") {
                return Err("媒体服务器地址仅支持 http:// 或 https://".to_string());
            }
            let client = shared_media_http_client();
            let mut req = client.get(format!("{base}/System/Info/Public"));
            if let Some((k, v)) = build_emby_auth_header(&secret) {
                req = req.header(k, v);
            }
            let resp = req
                .send()
                .await
                .map_err(|e| format!("连接媒体服务器失败: {e}"))?;
            if !resp.status().is_success() {
                return Err(format!("服务器返回 HTTP {}", resp.status()));
            }
            let raw = read_bounded_response_text(resp, 1024 * 1024).await?;
            let body: serde_json::Value = serde_json::from_str(&raw).unwrap_or_default();
            let srv_name = body
                .get("ServerName")
                .and_then(|v| v.as_str())
                .unwrap_or("Media Server");
            let ver = body
                .get("Version")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            Ok(format!("连接成功：{srv_name} {ver}"))
        }
        MediaSourceKind::WebDav
        | MediaSourceKind::CloudAlist
        | MediaSourceKind::AliyunDrive
        | MediaSourceKind::BaiduNetdisk
        | MediaSourceKind::QuarkDrive
        | MediaSourceKind::OneDrive => {
            // Direct OpenAPI connectivity check for Aliyun Drive & Baidu Netdisk
            let ep = config.endpoint.trim();
            let ep_lower = ep.to_ascii_lowercase();
            if config.kind == MediaSourceKind::AliyunDrive
                && (ep_lower.is_empty() || ep_lower.contains("openapi.alipan.com"))
            {
                if secret.trim().is_empty() {
                    return Err("请填写阿里云盘 OpenAPI Access Token（或改填 WebDAV 地址 / 本地同步目录）".to_string());
                }
                let client = shared_media_http_client();
                let resp = client
                    .post("https://openapi.alipan.com/adrive/v1.0/user/getDriveInfo")
                    .header("Authorization", format!("Bearer {}", secret.trim()))
                    .header("Content-Type", "application/json")
                    .body("{}")
                    .send()
                    .await
                    .map_err(|e| format!("连接阿里云盘 OpenAPI 失败: {e}"))?;
                if !resp.status().is_success() {
                    return Err(format!("阿里云盘 OpenAPI 返回 HTTP {}（请核对 Access Token）", resp.status()));
                }
                return Ok("阿里云盘 OpenAPI 连通成功".to_string());
            }
            if config.kind == MediaSourceKind::BaiduNetdisk
                && (ep_lower.is_empty() || ep_lower.contains("pan.baidu.com"))
            {
                if secret.trim().is_empty() || secret.contains('\r') || secret.contains('\n') {
                    return Err("请填写有效的百度网盘 OpenAPI Access Token（或改填 WebDAV 地址 / 本地同步目录）".to_string());
                }
                let client = shared_media_http_client();
                let resp = client
                    .get("https://pan.baidu.com/rest/2.0/xpan/nas")
                    .query(&[("method", "uinfo"), ("access_token", secret.trim())])
                    .header("User-Agent", "pan.baidu.com")
                    .send()
                    .await
                    .map_err(|e| format!("连接百度网盘 OpenAPI 失败: {e}"))?;
                if !resp.status().is_success() {
                    return Err(format!("百度网盘 OpenAPI 返回 HTTP {}（请核对 Access Token）", resp.status()));
                }
                let raw = read_bounded_response_text(resp, 256 * 1024).await?;
                let body: serde_json::Value = serde_json::from_str(&raw).unwrap_or_default();
                let errno = body.get("errno").and_then(|v| v.as_i64()).unwrap_or(0);
                if errno != 0 {
                    return Err(format!("百度网盘授权校验失败（errno={errno}，请检查 Access Token 是否过期）"));
                }
                let uname = body.get("baidu_name").and_then(|v| v.as_str()).unwrap_or("已授权账号");
                return Ok(format!("百度网盘 OpenAPI 连通成功（{uname}）"));
            }
            // Allow local synced folder path for Cloud Drives as well
            if !ep.starts_with("http://") && !ep.starts_with("https://") {
                let p = PathBuf::from(ep);
                let is_dir = tauri::async_runtime::spawn_blocking(move || p.is_dir())
                    .await
                    .unwrap_or(false);
                if is_dir {
                    return Ok(format!("本地网盘挂载目录可用: {ep}"));
                }
                return Err("请填写 http(s):// WebDAV 网关地址或有效的本地网盘同步目录".to_string());
            }
            let url = join_webdav_url(ep, &config.root_path);
            let client = shared_media_http_client();
            let method = reqwest::Method::from_bytes(b"PROPFIND").map_err(|e| e.to_string())?;
            let mut req = client.request(method, &url).header("Depth", "1");
            if let Some((k, v)) = build_basic_auth_header(&config.username, &secret) {
                req = req.header(k, v);
            }
            let resp = req
                .send()
                .await
                .map_err(|e| format!("连接 WebDAV / 网盘网关失败: {e}"))?;
            let status = resp.status();
            if !status.is_success() && status.as_u16() != 207 {
                return Err(format!("WebDAV 返回 HTTP {status}（请核对账号、应用密码与路径）"));
            }
            let xml = read_bounded_response_text(resp, MAX_REMOTE_METADATA_BYTES).await?;
            let entries = parse_webdav_propfind_xml(&xml, &config.root_path);
            Ok(format!("WebDAV 连通成功（当前目录检测到 {} 项）", entries.len()))
        }
    }
}

fn sanitize_webdav_subpath(raw: &str) -> String {
    let trimmed = raw.trim();
    let without_query = trimmed
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .replace('\\', "/");
    let mut parts: Vec<&str> = Vec::new();
    for seg in without_query.split('/') {
        let s = seg.trim();
        if s.is_empty() || s == "." || s == ".." || s.chars().any(char::is_control) {
            continue;
        }
        parts.push(s);
    }
    if parts.is_empty() {
        "/".to_string()
    } else {
        format!("/{}", parts.join("/"))
    }
}

fn join_webdav_url(endpoint: &str, sub_path: &str) -> String {
    let base = endpoint.trim().trim_end_matches('/');
    let clean_sub = sanitize_webdav_subpath(sub_path);
    if clean_sub == "/" {
        return format!("{base}/");
    }
    // If `sub_path` came from an absolute WebDAV `<D:href>` that already starts with
    // the endpoint's path prefix (e.g. endpoint=`http://host:5244/dav`, sub=`/dav/Movies`),
    // resolve against the origin so we never double-prefix `/dav/dav/Movies`.
    if let Ok(parsed) = reqwest::Url::parse(base) {
        let ep_path = parsed.path().trim_end_matches('/');
        if !ep_path.is_empty()
            && (clean_sub == ep_path || clean_sub.starts_with(&format!("{ep_path}/")))
        {
            let origin = extract_origin(base);
            return format!("{origin}{clean_sub}");
        }
    }
    let sub = clean_sub.trim_start_matches('/');
    format!("{base}/{sub}")
}

fn resolve_safe_local_subpath(base: &Path, rel_sub: &str) -> Result<PathBuf, String> {
    let canon_base = fs::canonicalize(base)
        .map_err(|_| format!("媒体源根目录不存在或不可访问: {}", base.display()))?;
    let trimmed = rel_sub.trim();
    if trimmed.is_empty() || trimmed == "/" {
        return Ok(canon_base);
    }
    // Allow re-passing an already-canonical subpath within base (legacy UI calls) or a clean relative subpath.
    let raw_path = Path::new(trimmed);
    let candidate = if raw_path.is_absolute() {
        raw_path.to_path_buf()
    } else {
        let mut clean_rel = PathBuf::new();
        for comp in raw_path.components() {
            match comp {
                Component::Normal(seg) => clean_rel.push(seg),
                Component::CurDir => {}
                Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                    return Err("不允许越权访问媒体源根目录以外的路径".to_string());
                }
            }
        }
        canon_base.join(clean_rel)
    };
    let canon_target = fs::canonicalize(&candidate)
        .map_err(|_| format!("目标目录不存在或不可访问: {}", candidate.display()))?;
    if !canon_target.starts_with(&canon_base) {
        return Err("不允许越权访问媒体源根目录以外的路径".to_string());
    }
    Ok(canon_target)
}

#[tauri::command]
pub async fn browse_media_source_dir(
    state: State<'_, AppState>,
    source_id: String,
    sub_path: Option<String>,
) -> Result<Vec<RemoteDirEntry>, String> {
    let source = state
        .media_sources
        .lock()
        .map_err(|_| "media sources lock poisoned".to_string())?
        .iter()
        .find(|s| s.id == source_id)
        .cloned()
        .ok_or_else(|| "找不到指定的媒体源".to_string())?;
    let dir_kr = state.app_data_dir.clone();
    let sid_kr = source.id.clone();
    let secret = tauri::async_runtime::spawn_blocking(move || {
        load_media_source_secret(&dir_kr, &sid_kr)
    })
    .await
    .unwrap_or_default();
    let rel_sub = sub_path.unwrap_or_else(|| source.root_path.clone());

    match source.kind {
        MediaSourceKind::LocalFolder | MediaSourceKind::Smb => {
            let base = PathBuf::from(&source.endpoint);
            let entries = tauri::async_runtime::spawn_blocking(move || {
                let target = resolve_safe_local_subpath(&base, &rel_sub)?;
                let mut out = Vec::new();
                let rd = fs::read_dir(&target)
                    .map_err(|e| format!("读取目录失败: {e}"))?;
                for entry in rd.flatten() {
                    let p = entry.path();
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if name.starts_with('.') {
                        continue;
                    }
                    let is_dir = p.is_dir();
                    let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
                    let asset_kind = if is_dir {
                        MediaAssetKind::Unknown
                    } else {
                        classify_media_asset_kind(&name)
                    };
                    out.push(RemoteDirEntry {
                        name,
                        path: p.to_string_lossy().into_owned(),
                        is_dir,
                        size_bytes,
                        content_type: String::new(),
                        asset_kind,
                        last_modified: String::new(),
                    });
                }
                out.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.cmp(&b.name)));
                Ok::<Vec<RemoteDirEntry>, String>(out)
            })
            .await
            .map_err(|e| e.to_string())??;
            Ok(entries)
        }
        MediaSourceKind::WebDav
        | MediaSourceKind::CloudAlist
        | MediaSourceKind::AliyunDrive
        | MediaSourceKind::BaiduNetdisk
        | MediaSourceKind::QuarkDrive
        | MediaSourceKind::OneDrive => {
            let url = join_webdav_url(&source.endpoint, &rel_sub);
            let client = shared_media_http_client();
            let method = reqwest::Method::from_bytes(b"PROPFIND").map_err(|e| e.to_string())?;
            let mut req = client.request(method, &url).header("Depth", "1");
            if let Some((k, v)) = build_basic_auth_header(&source.username, &secret) {
                req = req.header(k, v);
            }
            let resp = req
                .send()
                .await
                .map_err(|e| format!("浏览远程目录失败: {e}"))?;
            let status = resp.status();
            if !status.is_success() && status.as_u16() != 207 {
                return Err(format!("远程目录返回 HTTP {status}"));
            }
            let xml = read_bounded_response_text(resp, MAX_REMOTE_METADATA_BYTES).await?;
            Ok(parse_webdav_propfind_xml(&xml, &rel_sub))
        }
        MediaSourceKind::Emby | MediaSourceKind::Jellyfin => {
            // Return scraped items for this Emby/Jellyfin source as directory entries
            let items = state
                .poster_wall_items
                .lock()
                .map(|g| g.clone())
                .unwrap_or_default();
            Ok(items
                .into_iter()
                .filter(|it| it.source_id == source_id)
                .map(|it| RemoteDirEntry {
                    name: it.title,
                    path: it.id,
                    is_dir: false,
                    size_bytes: it.size_bytes,
                    content_type: it.extension,
                    asset_kind: it.asset_kind,
                    last_modified: String::new(),
                })
                .collect())
        }
    }
}

const MAX_NFO_FILE_BYTES: u64 = 512 * 1024;

fn is_allowed_artwork_extension(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    matches!(
        ext.as_str(),
        "jpg" | "jpeg" | "png" | "webp" | "gif" | "avif" | "bmp"
    )
}

fn validate_local_artwork_path_with_canon_roots(
    candidate: &Path,
    canon_roots: &[PathBuf],
) -> Option<PathBuf> {
    if !is_allowed_artwork_extension(candidate) {
        return None;
    }
    let canon = fs::canonicalize(candidate).ok()?;
    if !canon.is_file() {
        return None;
    }
    if canon_roots.iter().any(|root| canon.starts_with(root)) {
        return Some(canon);
    }
    None
}

fn validate_local_artwork_path(candidate: &Path, allowed_roots: &[PathBuf]) -> Option<PathBuf> {
    let canon_roots: Vec<PathBuf> = allowed_roots
        .iter()
        .filter_map(|r| fs::canonicalize(r).ok())
        .collect();
    validate_local_artwork_path_with_canon_roots(candidate, &canon_roots)
}

fn is_public_ipv4(v4: std::net::Ipv4Addr) -> bool {
    let oct = v4.octets();
    let is_cgnat = oct[0] == 100 && (oct[1] & 0b1100_0000) == 64;
    !v4.is_loopback()
        && !v4.is_private()
        && !v4.is_link_local()
        && !v4.is_unspecified()
        && !v4.is_broadcast()
        && !v4.is_multicast()
        && !is_cgnat
}

fn is_safe_public_remote_url(raw: &str) -> bool {
    let Ok(parsed) = reqwest::Url::parse(raw.trim()) else {
        return false;
    };
    if !matches!(parsed.scheme(), "http" | "https")
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return false;
    }
    let Some(host_raw) = parsed.host_str() else {
        return false;
    };
    let s = host_raw.to_ascii_lowercase();
    let unbracketed = s.trim_matches(['[', ']']);
    if unbracketed.is_empty()
        || unbracketed == "localhost"
        || unbracketed.ends_with(".localhost")
        || unbracketed.ends_with(".local")
        || unbracketed.ends_with(".internal")
    {
        return false;
    }
    if let Ok(ip) = unbracketed.parse::<std::net::IpAddr>() {
        return match ip {
            std::net::IpAddr::V4(v4) => is_public_ipv4(v4),
            std::net::IpAddr::V6(v6) => {
                if let Some(mapped_v4) = v6.to_ipv4_mapped() {
                    return is_public_ipv4(mapped_v4);
                }
                !v6.is_loopback()
                    && !v6.is_unspecified()
                    && !v6.is_multicast()
                    && (v6.segments()[0] & 0xfe00) != 0xfc00
                    && (v6.segments()[0] & 0xffc0) != 0xfe80
            }
        };
    }
    true
}

fn is_safe_tmdb_image_path(raw: &str) -> bool {
    raw.starts_with('/')
        && !raw.starts_with("//")
        && !raw.contains("..")
        && !raw.contains('@')
        && !raw.contains('\\')
        && !raw.bytes().any(|b| b <= 0x20 || b == 0x7f)
}

/// Projects canonical persisted `poster_url` values (local paths, Emby/Jellyfin/WebDAV URLs)
/// into live loopback `/art/<art_id>` URLs for WebView rendering without persisting ephemeral tokens.
/// Pre-canonicalizes local roots once and executes filesystem/keyring lookups inside `spawn_blocking`.
async fn project_poster_items_for_ui(
    state: &AppState,
    raw_items: &[MediaPosterItem],
) -> Vec<MediaPosterItem> {
    let _ = state.media_stream_server.ensure_started().await;
    let Some(base_stream) = state.media_stream_server.base_url() else {
        return raw_items.to_vec();
    };
    let sources_map: std::collections::HashMap<String, MediaSourceConfig> = state
        .media_sources
        .lock()
        .map(|g| g.iter().map(|s| (s.id.clone(), s.clone())).collect())
        .unwrap_or_default();
    let app_data_dir = state.app_data_dir.clone();
    let stream_server = Arc::clone(&state.media_stream_server);
    let owned_items = raw_items.to_vec();

    tauri::async_runtime::spawn_blocking(move || {
        // Canonicalize local roots ONCE instead of O(items * roots)
        let canon_local_roots: Vec<PathBuf> = sources_map
            .values()
            .filter(|s| matches!(s.kind, MediaSourceKind::LocalFolder | MediaSourceKind::Smb))
            .filter_map(|s| fs::canonicalize(Path::new(&s.endpoint)).ok())
            .collect();
        let mut secret_cache: std::collections::HashMap<String, String> =
            std::collections::HashMap::new();

        owned_items
            .into_iter()
            .map(|mut item| {
                if item.poster_url.is_empty() {
                    return item;
                }
                if item.poster_url.starts_with("https://image.tmdb.org/") {
                    return item;
                }
                if item.poster_url.starts_with("http://127.0.0.1:") {
                    item.poster_url.clear();
                    return item;
                }
                if item.poster_url.starts_with("http://") || item.poster_url.starts_with("https://") {
                    let mut same_origin = false;
                    let auth_header = sources_map.get(&item.source_id).and_then(|src| {
                        if !urls_share_origin(&item.poster_url, &src.endpoint) {
                            return None;
                        }
                        same_origin = true;
                        let sec = secret_cache
                            .entry(src.id.clone())
                            .or_insert_with(|| load_media_source_secret(&app_data_dir, &src.id));
                        if matches!(src.kind, MediaSourceKind::Emby | MediaSourceKind::Jellyfin) {
                            build_emby_auth_header(sec)
                        } else {
                            build_basic_auth_header(&src.username, sec)
                        }
                    });
                    if !same_origin && !is_safe_public_remote_url(&item.poster_url) {
                        item.poster_url.clear();
                        return item;
                    }
                    let art_id = stream_server.register_art(ArtAssetTarget::RemoteImage {
                        url: item.poster_url.clone(),
                        auth_header,
                    });
                    item.poster_url = format!("{base_stream}/art/{art_id}");
                } else if let Some(safe_local) = validate_local_artwork_path_with_canon_roots(
                    Path::new(&item.poster_url),
                    &canon_local_roots,
                ) {
                    let art_id = stream_server.register_art(ArtAssetTarget::LocalImage(safe_local));
                    item.poster_url = format!("{base_stream}/art/{art_id}");
                } else {
                    item.poster_url.clear();
                }
                item
            })
            .collect()
    })
    .await
    .unwrap_or_else(|_| raw_items.to_vec())
}

#[tauri::command]
pub async fn list_poster_wall_items(
    state: State<'_, AppState>,
) -> Result<Vec<MediaPosterItem>, String> {
    let raw = state
        .poster_wall_items
        .lock()
        .map(|g| g.clone())
        .map_err(|_| "poster wall lock poisoned".to_string())?;
    Ok(project_poster_items_for_ui(&state, &raw).await)
}

async fn enrich_item_with_tmdb(
    client: &reqwest::Client,
    tmdb_api_key: &str,
    item: &mut MediaPosterItem,
) {
    if tmdb_api_key.trim().is_empty()
        || !item.poster_url.is_empty()
        || matches!(item.media_type, ScrapedMediaType::Music | ScrapedMediaType::Course)
    {
        return;
    }
    let search_type = if item.media_type == ScrapedMediaType::TvEpisode {
        "tv"
    } else {
        "movie"
    };
    let mut url = format!(
        "https://api.themoviedb.org/3/search/{search_type}?api_key={}&language=zh-CN&query={}",
        url_encode_query(tmdb_api_key.trim()),
        url_encode_query(&item.title)
    );
    if let Some(y) = item.year {
        url.push_str(&format!("&year={y}"));
    }
    let Ok(resp) = client.get(url).send().await else {
        return;
    };
    let Ok(raw) = read_bounded_response_text(resp, 2 * 1024 * 1024).await else {
        return;
    };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return;
    };
    let Some(first) = json.pointer("/results/0") else {
        return;
    };
    if let Some(t) = first
        .get("title")
        .or_else(|| first.get("name"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
    {
        item.title = t.to_string();
    }
    if let Some(ov) = first
        .get("overview")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
    {
        item.overview = ov.to_string();
    }
    if let Some(vote) = first.get("vote_average").and_then(|v| v.as_f64()) {
        if vote > 0.0 {
            item.rating = Some((vote * 10.0).round() as f32 / 10.0);
        }
    }
    if let Some(id_num) = first.get("id").and_then(|v| v.as_u64()) {
        item.tmdb_id = id_num.to_string();
    }
    if let Some(pp) = first
        .get("poster_path")
        .and_then(|v| v.as_str())
        .filter(|s| is_safe_tmdb_image_path(s))
    {
        item.poster_url = format!("https://image.tmdb.org/t/p/w500{pp}");
    }
    if let Some(bp) = first
        .get("backdrop_path")
        .and_then(|v| v.as_str())
        .filter(|s| is_safe_tmdb_image_path(s))
    {
        item.backdrop_url = format!("https://image.tmdb.org/t/p/w1280{bp}");
    }
}

fn url_encode_query(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() * 2);
    for b in raw.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn scan_local_media_recursive(
    root: &Path,
    source_id: &str,
    source_kind: MediaSourceKind,
    depth: u32,
    max_items: usize,
    out: &mut Vec<MediaPosterItem>,
) {
    if depth > 4 || out.len() >= max_items {
        return;
    }
    let Ok(rd) = fs::read_dir(root) else {
        return;
    };
    let mut files = Vec::new();
    let mut subdirs = Vec::new();
    for entry in rd.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_symlink() {
            continue;
        }
        let p = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        if ft.is_dir() {
            let low = name.to_ascii_lowercase();
            if !matches!(low.as_str(), "fonts" | "font" | "subtitles" | "subs" | "@eadir") {
                subdirs.push(p);
            }
        } else if ft.is_file() {
            files.push((p, entry.metadata().map(|m| m.len()).unwrap_or(0)));
        }
    }

    let sibling_strings: Vec<String> = files
        .iter()
        .map(|(p, _)| p.to_string_lossy().into_owned())
        .collect();
    let now = now_epoch_ms();

    for (p, size_bytes) in files {
        if out.len() >= max_items {
            break;
        }
        let path_s = p.to_string_lossy().into_owned();
        if !is_playable_media_path(&path_s) {
            continue;
        }
        let fname = p
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("media")
            .to_string();
        let ext = lowercase_extension(&fname);
        let parsed = parse_media_filename(&fname);
        let sidecars = match_sidecar_assets(&fname, &sibling_strings, source_id, false);

        let mut item = MediaPosterItem {
            id: format!("{source_id}_{:x}", fnv1a_64(path_s.as_bytes())),
            source_id: source_id.to_string(),
            source_kind,
            title: parsed.clean_title,
            original_title: String::new(),
            media_type: parsed.media_type,
            asset_kind: classify_media_asset_kind(&fname),
            year: parsed.year,
            season: parsed.season,
            episode: parsed.episode,
            rating: None,
            overview: String::new(),
            genres: Vec::new(),
            file_path_or_uri: path_s,
            file_name: fname,
            extension: ext,
            size_bytes,
            duration_ms: 0,
            resolution: parsed.resolution,
            video_codec_tag: parsed.video_codec_tag,
            audio_tag: parsed.audio_tag,
            hdr_tag: parsed.hdr_tag,
            poster_url: sidecars.poster_path.unwrap_or_default(),
            backdrop_url: sidecars.backdrop_path.unwrap_or_default(),
            tmdb_id: String::new(),
            emby_item_id: String::new(),
            sidecar_subtitles: sidecars.subtitles,
            sidecar_fonts: sidecars.fonts,
            resume_position_ms: 0,
            last_played_at: 0,
            added_at: now,
        };

        if let Some(nfo_p) = sidecars.nfo_path {
            let nfo_ok = fs::metadata(&nfo_p)
                .map(|m| m.is_file() && m.len() <= MAX_NFO_FILE_BYTES)
                .unwrap_or(false);
            if nfo_ok {
                if let Ok(xml) = fs::read_to_string(&nfo_p) {
                    let nfo = parse_nfo_xml(&xml);
                    if !nfo.title.is_empty() {
                        item.title = nfo.title;
                    }
                    if !nfo.original_title.is_empty() {
                        item.original_title = nfo.original_title;
                    }
                    if nfo.year.is_some() {
                        item.year = nfo.year;
                    }
                    if nfo.rating.is_some() {
                        item.rating = nfo.rating;
                    }
                    if !nfo.plot.is_empty() {
                        item.overview = nfo.plot;
                    }
                    if !nfo.genres.is_empty() {
                        item.genres = nfo.genres;
                    }
                    if !nfo.tmdb_id.is_empty() {
                        item.tmdb_id = nfo.tmdb_id;
                    }
                    let root_slice = [root.to_path_buf()];
                    if item.poster_url.is_empty() && !nfo.poster_url.is_empty() {
                        if nfo.poster_url.starts_with("http://")
                            || nfo.poster_url.starts_with("https://")
                        {
                            if is_safe_public_remote_url(&nfo.poster_url) {
                                item.poster_url = nfo.poster_url;
                            }
                        } else if let Some(safe) = validate_local_artwork_path(
                            &root.join(&nfo.poster_url),
                            &root_slice,
                        ) {
                            item.poster_url = safe.to_string_lossy().into_owned();
                        }
                    }
                    if item.backdrop_url.is_empty() && !nfo.backdrop_url.is_empty() {
                        if nfo.backdrop_url.starts_with("http://")
                            || nfo.backdrop_url.starts_with("https://")
                        {
                            if is_safe_public_remote_url(&nfo.backdrop_url) {
                                item.backdrop_url = nfo.backdrop_url;
                            }
                        } else if let Some(safe) = validate_local_artwork_path(
                            &root.join(&nfo.backdrop_url),
                            &root_slice,
                        ) {
                            item.backdrop_url = safe.to_string_lossy().into_owned();
                        }
                    }
                }
            }
        }
        out.push(item);
    }

    for sub in subdirs {
        scan_local_media_recursive(&sub, source_id, source_kind, depth + 1, max_items, out);
    }
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in bytes {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

#[tauri::command]
pub async fn scrape_media_source_library(
    app: AppHandle,
    state: State<'_, AppState>,
    source_id: String,
    tmdb_api_key: Option<String>,
) -> Result<Vec<MediaPosterItem>, String> {
    ensure_media_pro_or_paywall(&app, ProFeatureKey::MediaPosterWall, "云盘 / NAS 刮削海报墙")
        .await?;

    let source = state
        .media_sources
        .lock()
        .map_err(|_| "media sources lock poisoned".to_string())?
        .iter()
        .find(|s| s.id == source_id)
        .cloned()
        .ok_or_else(|| "找不到指定的媒体源".to_string())?;
    let app_dir_kr = state.app_data_dir.clone();
    let sid_kr = source.id.clone();
    let secret = tauri::async_runtime::spawn_blocking(move || {
        load_media_source_secret(&app_dir_kr, &sid_kr)
    })
    .await
    .unwrap_or_default();
    let client = shared_media_http_client();

    let mut scraped: Vec<MediaPosterItem> = match source.kind {
        MediaSourceKind::LocalFolder | MediaSourceKind::Smb => {
            let root = PathBuf::from(&source.endpoint);
            let sid = source.id.clone();
            let skind = source.kind;
            tauri::async_runtime::spawn_blocking(move || {
                if !root.is_dir() {
                    return Err(format!(
                        "媒体目录当前不可访问或未挂载，已保留原有海报墙记录: {}",
                        root.display()
                    ));
                }
                let mut found = Vec::new();
                scan_local_media_recursive(&root, &sid, skind, 0, 500, &mut found);
                Ok(found)
            })
            .await
            .map_err(|e| format!("扫描目录失败: {e}"))??
        }
        MediaSourceKind::Emby | MediaSourceKind::Jellyfin => {
            let base = source.endpoint.trim().trim_end_matches('/');
            let mut uid = String::new();
            let mut users_req = client.get(format!("{base}/Users"));
            if let Some((k, v)) = build_emby_auth_header(&secret) {
                users_req = users_req.header(k, v);
            }
            if let Ok(resp) = users_req.send().await {
                if resp.status().is_success() {
                    if let Ok(raw_users) = read_bounded_response_text(resp, 2 * 1024 * 1024).await {
                        if let Ok(arr) = serde_json::from_str::<Vec<serde_json::Value>>(&raw_users) {
                            if let Some(u) = arr.iter().find(|u| {
                                source.username.is_empty()
                                    || u.get("Name")
                                        .and_then(|v| v.as_str())
                                        .is_some_and(|n| n.eq_ignore_ascii_case(&source.username))
                            }) {
                                uid = u.get("Id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                            } else if let Some(first) = arr.first() {
                                uid = first
                                    .get("Id")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .to_string();
                            }
                        }
                    }
                }
            }
            if uid.is_empty() {
                return Err("无法从 Emby / Jellyfin 获取用户 ID，请填写有效的 API Key".to_string());
            }
            let url = build_emby_items_url(base, &uid, None, 240);
            let mut items_req = client.get(url);
            if let Some((k, v)) = build_emby_auth_header(&secret) {
                items_req = items_req.header(k, v);
            }
            let resp = items_req
                .send()
                .await
                .map_err(|e| format!("拉取媒体服务器片库失败: {e}"))?;
            if !resp.status().is_success() {
                return Err(format!("拉取媒体库失败（HTTP {}）", resp.status()));
            }
            let raw = read_bounded_response_text(resp, MAX_REMOTE_METADATA_BYTES).await?;
            parse_emby_items_json(&source.id, source.kind, base, &raw)?
        }
        MediaSourceKind::WebDav
        | MediaSourceKind::CloudAlist
        | MediaSourceKind::AliyunDrive
        | MediaSourceKind::BaiduNetdisk
        | MediaSourceKind::QuarkDrive
        | MediaSourceKind::OneDrive => {
            let ep = source.endpoint.trim();
            if !ep.starts_with("http://") && !ep.starts_with("https://") {
                let root = PathBuf::from(ep);
                let sid = source.id.clone();
                let skind = source.kind;
                tauri::async_runtime::spawn_blocking(move || {
                    if !root.is_dir() {
                        return Err(format!(
                            "网盘本地挂载目录不可访问，已保留原有海报墙记录: {}",
                            root.display()
                        ));
                    }
                    let mut found = Vec::new();
                    scan_local_media_recursive(&root, &sid, skind, 0, 500, &mut found);
                    Ok(found)
                })
                .await
                .map_err(|e| e.to_string())??
            } else {
                let url = join_webdav_url(ep, &source.root_path);
                let method =
                    reqwest::Method::from_bytes(b"PROPFIND").map_err(|e| e.to_string())?;
                let mut req = client.request(method, &url).header("Depth", "1");
                if let Some((k, v)) = build_basic_auth_header(&source.username, &secret) {
                    req = req.header(k, v);
                }
                let resp = req
                    .send()
                    .await
                    .map_err(|e| format!("刮削 WebDAV 目录失败: {e}"))?;
                let status = resp.status();
                if !status.is_success() && status.as_u16() != 207 {
                    return Err(format!(
                        "WebDAV 目录返回 HTTP {status}，已保留原有海报墙记录"
                    ));
                }
                let xml = read_bounded_response_text(resp, MAX_REMOTE_METADATA_BYTES).await?;
                let entries = parse_webdav_propfind_xml(&xml, &source.root_path);
                let origin = extract_origin(ep);
                let sibling_urls: Vec<String> = entries
                    .iter()
                    .filter(|e| !e.is_dir)
                    .map(|e| format!("{origin}{}", e.path))
                    .collect();
                let now = now_epoch_ms();
                entries
                    .into_iter()
                    .filter(|e| !e.is_dir && is_playable_media_path(&e.name))
                    .map(|e| {
                        let parsed = parse_media_filename(&e.name);
                        let full_url = format!("{origin}{}", e.path);
                        let sidecars =
                            match_sidecar_assets(&e.name, &sibling_urls, &source.id, true);
                        MediaPosterItem {
                            id: format!("{}_{:x}", source.id, fnv1a_64(full_url.as_bytes())),
                            source_id: source.id.clone(),
                            source_kind: source.kind,
                            title: parsed.clean_title,
                            original_title: String::new(),
                            media_type: parsed.media_type,
                            asset_kind: e.asset_kind,
                            year: parsed.year,
                            season: parsed.season,
                            episode: parsed.episode,
                            rating: None,
                            overview: String::new(),
                            genres: Vec::new(),
                            file_path_or_uri: full_url,
                            file_name: e.name.clone(),
                            extension: lowercase_extension(&e.name),
                            size_bytes: e.size_bytes,
                            duration_ms: 0,
                            resolution: parsed.resolution,
                            video_codec_tag: parsed.video_codec_tag,
                            audio_tag: parsed.audio_tag,
                            hdr_tag: parsed.hdr_tag,
                            poster_url: sidecars.poster_path.unwrap_or_default(),
                            backdrop_url: sidecars.backdrop_path.unwrap_or_default(),
                            tmdb_id: String::new(),
                            emby_item_id: String::new(),
                            sidecar_subtitles: sidecars.subtitles,
                            sidecar_fonts: sidecars.fonts,
                            resume_position_ms: 0,
                            last_played_at: 0,
                            added_at: now,
                        }
                    })
                    .collect()
            }
        }
    };

    // Enrich up to 40 newly discovered items with TMDB metadata concurrently (max 4 in-flight)
    if let Some(tmdb_key) = tmdb_api_key.as_deref().filter(|k| !k.trim().is_empty()) {
        let sem = Arc::new(tokio::sync::Semaphore::new(4));
        let mut join_set = tokio::task::JoinSet::new();
        for (idx, item) in scraped.iter().enumerate().take(40) {
            if !item.poster_url.is_empty()
                || matches!(item.media_type, ScrapedMediaType::Music | ScrapedMediaType::Course)
            {
                continue;
            }
            let mut item_clone = item.clone();
            let key_owned = tmdb_key.to_string();
            let sem_c = Arc::clone(&sem);
            join_set.spawn(async move {
                let _permit = sem_c.acquire_owned().await.ok()?;
                enrich_item_with_tmdb(shared_media_http_client(), &key_owned, &mut item_clone).await;
                Some((idx, item_clone))
            });
        }
        while let Some(res) = join_set.join_next().await {
            if let Ok(Some((idx, updated))) = res {
                if let Some(slot) = scraped.get_mut(idx) {
                    *slot = updated;
                }
            }
        }
    }

    // Keep canonical local paths / remote URLs persisted on disk (never persist ephemeral
    // `http://127.0.0.1:<port>/s/<token>/art/...` URLs which break across restarts), and fill
    // fallback Emby image URL only when `parse_emby_items_json` did not already set a Series poster.
    for item in &mut scraped {
        if matches!(source.kind, MediaSourceKind::Emby | MediaSourceKind::Jellyfin)
            && item.poster_url.is_empty()
            && !item.emby_item_id.is_empty()
        {
            item.poster_url =
                build_emby_image_url(&source.endpoint, &item.emby_item_id, "Primary", 500);
        }
    }

    let scraped_count = scraped.len() as u32;
    let now = now_epoch_ms();
    let merged = {
        let mut all = state
            .poster_wall_items
            .lock()
            .map_err(|_| "poster wall lock poisoned".to_string())?;
        // Preserve resume positions from previous scan
        let prev_resume: std::collections::HashMap<String, u64> = all
            .iter()
            .map(|x| (x.id.clone(), x.resume_position_ms))
            .collect();
        for item in &mut scraped {
            if let Some(pos) = prev_resume.get(&item.id) {
                item.resume_position_ms = *pos;
            }
        }
        all.retain(|x| x.source_id != source_id);
        all.extend(scraped);
        all.clone()
    };

    let sources_snapshot = state.media_sources.lock().ok().map(|mut sources| {
        if let Some(s) = sources.iter_mut().find(|x| x.id == source_id) {
            s.last_scanned_at = now;
            s.item_count = scraped_count;
        }
        sources.clone()
    });
    let posters_persist = merged.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        let st = app.state::<AppState>();
        st.persist_poster_wall(&posters_persist);
        if let Some(srcs) = sources_snapshot {
            st.persist_media_sources(&srcs);
        }
    })
    .await;

    Ok(project_poster_items_for_ui(&state, &merged).await)
}

fn extract_origin(url: &str) -> String {
    let trimmed = url.trim();
    if let Some(scheme_end) = trimmed.find("://") {
        let after = &trimmed[scheme_end + 3..];
        if let Some(slash) = after.find('/') {
            return trimmed[..scheme_end + 3 + slash].to_string();
        }
    }
    trimmed.trim_end_matches('/').to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalMediaQueueEntry {
    pub id: String,
    pub file_path: String,
    pub file_name: String,
    pub title: String,
    pub folder_name: String,
    pub extension: String,
    pub asset_kind: MediaAssetKind,
    pub size_bytes: u64,
}

fn should_skip_media_scan_dir(name: &str) -> bool {
    let trimmed = name.trim();
    trimmed.is_empty()
        || trimmed.starts_with('.')
        || matches!(
            trimmed.to_ascii_lowercase().as_str(),
            "node_modules" | "$recycle.bin" | "system volume information"
        )
}

fn fnv1a64_local_media_id(path_str: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in path_str.as_bytes() {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("local_{hash:016x}")
}

fn compare_natural_alphanumeric(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let mut ia = a.chars().peekable();
    let mut ib = b.chars().peekable();
    loop {
        match (ia.peek().copied(), ib.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(ca), Some(cb)) if ca.is_ascii_digit() && cb.is_ascii_digit() => {
                let mut run_a = String::new();
                while let Some(&c) = ia.peek() {
                    if c.is_ascii_digit() {
                        run_a.push(c);
                        ia.next();
                    } else {
                        break;
                    }
                }
                let mut run_b = String::new();
                while let Some(&c) = ib.peek() {
                    if c.is_ascii_digit() {
                        run_b.push(c);
                        ib.next();
                    } else {
                        break;
                    }
                }
                let sig_a = run_a.trim_start_matches('0');
                let sig_b = run_b.trim_start_matches('0');
                let cmp = sig_a
                    .len()
                    .cmp(&sig_b.len())
                    .then_with(|| sig_a.cmp(sig_b))
                    .then_with(|| run_a.len().cmp(&run_b.len()));
                if cmp != Ordering::Equal {
                    return cmp;
                }
            }
            (Some(_), Some(_)) => {
                let ca = ia.next().unwrap_or_default();
                let cb = ib.next().unwrap_or_default();
                let cmp = ca.to_lowercase().cmp(cb.to_lowercase());
                if cmp != Ordering::Equal {
                    return cmp;
                }
            }
        }
    }
}

fn scan_local_media_folder_sync(
    root: &Path,
    recursive: bool,
    max_depth: usize,
    max_items: usize,
) -> Result<Vec<LocalMediaQueueEntry>, String> {
    if !root.exists() || !root.is_dir() {
        return Err("所选文件夹不存在或不是有效目录".to_string());
    }
    let root_folder_label = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| root.to_string_lossy().into_owned());

    let mut visited_dirs: HashSet<PathBuf> = HashSet::new();
    let mut stack: Vec<(PathBuf, String, usize)> = vec![(root.to_path_buf(), String::new(), 0)];
    let mut discovered: Vec<(String, String, LocalMediaQueueEntry)> = Vec::new();

    while let Some((dir_path, rel_dir, depth)) = stack.pop() {
        if discovered.len() >= max_items {
            break;
        }
        let canon = fs::canonicalize(&dir_path).unwrap_or_else(|_| dir_path.clone());
        if !visited_dirs.insert(canon) {
            continue;
        }
        let read_dir = match fs::read_dir(&dir_path) {
            Ok(rd) => rd,
            Err(e) => {
                if depth == 0 {
                    return Err(format!("读取文件夹失败: {e}"));
                }
                continue;
            }
        };

        let mut child_dirs: Vec<(String, PathBuf)> = Vec::new();
        let mut child_files: Vec<(String, PathBuf, u64)> = Vec::new();

        for entry_res in read_dir {
            let Ok(entry) = entry_res else {
                continue;
            };
            let entry_path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(meta) = fs::metadata(&entry_path) else {
                continue;
            };
            if meta.is_dir() {
                if recursive && depth < max_depth && !should_skip_media_scan_dir(&name) {
                    child_dirs.push((name, entry_path));
                }
            } else if meta.is_file() && is_playable_media_path(&name) {
                child_files.push((name, entry_path, meta.len()));
            }
        }

        child_files.sort_by(|a, b| compare_natural_alphanumeric(&a.0, &b.0));
        let folder_name = if rel_dir.is_empty() {
            root_folder_label.clone()
        } else {
            dir_path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| rel_dir.clone())
        };

        for (file_name, file_path_buf, size_bytes) in child_files {
            if discovered.len() >= max_items {
                break;
            }
            let ext = lowercase_extension(&file_name);
            let asset_kind = classify_media_asset_kind(&ext);
            let title = file_path_buf
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| file_name.clone());
            let full_path_str = file_path_buf.to_string_lossy().into_owned();
            let id = fnv1a64_local_media_id(&full_path_str);
            discovered.push((
                rel_dir.clone(),
                file_name.clone(),
                LocalMediaQueueEntry {
                    id,
                    file_path: full_path_str,
                    file_name,
                    title,
                    folder_name: folder_name.clone(),
                    extension: ext,
                    asset_kind,
                    size_bytes,
                },
            ));
        }

        // Push child directories in reverse natural order so `stack.pop()` visits them in natural order
        child_dirs.sort_by(|a, b| compare_natural_alphanumeric(&b.0, &a.0));
        for (sub_name, sub_path) in child_dirs {
            let next_rel = if rel_dir.is_empty() {
                sub_name
            } else {
                format!("{rel_dir}/{sub_name}")
            };
            stack.push((sub_path, next_rel, depth + 1));
        }
    }

    discovered.sort_by(|a, b| {
        compare_natural_alphanumeric(&a.0, &b.0)
            .then_with(|| compare_natural_alphanumeric(&a.1, &b.1))
    });
    discovered.truncate(max_items);
    Ok(discovered.into_iter().map(|(_, _, item)| item).collect())
}

#[tauri::command]
pub async fn scan_local_media_folder(
    folder_path: String,
    recursive: Option<bool>,
) -> Result<Vec<LocalMediaQueueEntry>, String> {
    let trimmed = folder_path.trim().trim_matches('"').to_string();
    if trimmed.is_empty() {
        return Err("请选择有效的本地音视频文件夹".to_string());
    }
    let allow_recursive = recursive.unwrap_or(true);
    tokio::task::spawn_blocking(move || {
        scan_local_media_folder_sync(Path::new(&trimmed), allow_recursive, 12, 5_000)
    })
    .await
    .map_err(|e| format!("扫描本地媒体文件夹任务异常: {e}"))?
}

#[tauri::command]
pub async fn broadcast_media_queue_updated(app: AppHandle) -> Result<(), String> {
    let _ = app.emit("media-queue-updated", true);
    Ok(())
}

#[tauri::command]
pub async fn check_media_pro_feature(
    app: AppHandle,
    feature: ProFeatureKey,
    label: Option<String>,
) -> Result<bool, String> {
    let lbl = label.unwrap_or_else(|| "专业影音增强功能".to_string());
    ensure_media_pro_or_paywall(&app, feature, &lbl).await?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_bg_magic_byte_validation_rejects_polyglots_and_non_images() {
        assert_eq!(detect_bg_image_format(b"\x89PNG\r\n\x1a\n0000"), Some("png"));
        assert_eq!(detect_bg_image_format(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("jpg"));
        assert_eq!(detect_bg_image_format(b"GIF89a......"), Some("gif"));
        assert_eq!(detect_bg_image_format(b"RIFF1234WEBP...."), Some("webp"));
        assert_eq!(detect_bg_image_format(b"BM\x00\x01"), Some("bmp"));
        assert_eq!(detect_bg_image_format(b"\x00\x00\x00\x1cftypavif\x00\x00"), Some("avif"));
        assert_eq!(detect_bg_image_format(b"<svg onload=alert(1)></svg>"), None);
        assert_eq!(detect_bg_image_format(b"<!DOCTYPE html><script>x</script>"), None);
        assert!(is_unc_path_str(r"\\192.168.1.5\share\a.png"));
        assert!(is_unc_path_str(r"\\?\UNC\server\share\a.png"));
        assert!(!is_unc_path_str(r"C:\Users\demo\wallpaper.png"));
    }

    #[test]
    fn ssrf_and_webdav_path_guards_block_bypass_vectors() {
        assert!(is_safe_public_remote_url("https://image.tmdb.org/t/p/w500/a.jpg"));
        assert!(!is_safe_public_remote_url("http://[::ffff:127.0.0.1]:8080/x"));
        assert!(!is_safe_public_remote_url("http://[::ffff:169.254.169.254]/latest"));
        assert!(!is_safe_public_remote_url("http://sub.localhost/a.jpg"));
        assert!(!is_safe_public_remote_url("http://100.64.0.1/a.jpg"));
        assert!(!is_safe_public_remote_url("https://user:pass@example.com/a.jpg"));

        assert_eq!(
            join_webdav_url("https://nas.example/dav", "/Movies/../secret?x=1#top"),
            "https://nas.example/dav/Movies/secret"
        );
        assert_eq!(
            join_webdav_url("https://nas.example/dav", "/dav/Movies/A"),
            "https://nas.example/dav/Movies/A"
        );
    }

    #[test]
    fn natural_sort_and_recursive_media_folder_scan_work() {
        assert_eq!(
            compare_natural_alphanumeric("02_song.flac", "10_song.flac"),
            std::cmp::Ordering::Less
        );
        assert_eq!(
            compare_natural_alphanumeric("第2集.mkv", "第10集.mkv"),
            std::cmp::Ordering::Less
        );

        let tmp = std::env::temp_dir().join(format!(
            "pinshot_media_scan_test_{}",
            uuid::Uuid::new_v4().simple()
        ));
        let sub_a = tmp.join("CD2");
        let sub_b = tmp.join("CD1");
        let hidden = tmp.join(".git");
        let _ = fs::create_dir_all(&sub_a);
        let _ = fs::create_dir_all(&sub_b);
        let _ = fs::create_dir_all(&hidden);
        let _ = fs::write(tmp.join("10_finale.mp4"), b"video");
        let _ = fs::write(tmp.join("2_intro.flac"), b"audio");
        let _ = fs::write(tmp.join("readme.txt"), b"skip");
        let _ = fs::write(sub_b.join("01_track.mp3"), b"audio1");
        let _ = fs::write(sub_a.join("01_bonus.mkv"), b"video2");
        let _ = fs::write(hidden.join("secret.mp3"), b"hidden");

        let rec = scan_local_media_folder_sync(&tmp, true, 12, 5000).expect("recursive scan");
        let names: Vec<&str> = rec.iter().map(|e| e.file_name.as_str()).collect();
        assert_eq!(
            names,
            vec!["2_intro.flac", "10_finale.mp4", "01_track.mp3", "01_bonus.mkv"]
        );

        let flat = scan_local_media_folder_sync(&tmp, false, 12, 5000).expect("flat scan");
        let flat_names: Vec<&str> = flat.iter().map(|e| e.file_name.as_str()).collect();
        assert_eq!(flat_names, vec!["2_intro.flac", "10_finale.mp4"]);

        let _ = fs::remove_dir_all(&tmp);
    }
}
