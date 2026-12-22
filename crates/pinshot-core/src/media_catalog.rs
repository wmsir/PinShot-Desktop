//! Universal video, audio, subtitle, and font format registry, hybrid playback strategy classifier,
//! smart movie/episode/course/music filename parser, and Kodi/Emby `.nfo` XML parser.

use serde::{Deserialize, Serialize};
use std::path::Path;

/// Video file extensions supported across direct playback and FFmpeg streaming fallback.
pub const ALL_VIDEO_EXTENSIONS: &[&str] = &[
    "mp4", "m4v", "mkv", "webm", "mov", "avi", "wmv", "flv", "f4v", "rm", "rmvb", "ts", "m2ts",
    "mts", "mpg", "mpeg", "mpe", "vob", "ogv", "3gp", "3g2", "asf", "divx", "xvid", "mxf", "dv",
    "y4m", "nut", "wtv", "dvr-ms", "mp2v", "m2v", "bik", "roq", "nsv", "trp", "tp",
];

/// Audio file extensions supported across direct playback and FFmpeg streaming fallback.
pub const ALL_AUDIO_EXTENSIONS: &[&str] = &[
    "mp3", "flac", "wav", "m4a", "aac", "ogg", "oga", "opus", "wma", "ape", "alac", "aiff", "aif",
    "aifc", "ac3", "eac3", "dts", "mka", "wv", "dsf", "dff", "amr", "awb", "caf", "spx", "mpc",
    "tta", "tak", "mp2", "mpa", "ra", "ram", "mid", "midi",
];

/// Subtitle file extensions supported for auto-matching and external loading.
pub const ALL_SUBTITLE_EXTENSIONS: &[&str] = &[
    "srt", "vtt", "ass", "ssa", "lrc", "sub", "sbv", "ttml",
];

/// External font file extensions supported for subtitle rendering (ASS/SSA/SRT).
pub const ALL_FONT_EXTENSIONS: &[&str] = &["ttf", "otf", "woff", "woff2", "ttc"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MediaAssetKind {
    #[default]
    Video,
    Audio,
    Subtitle,
    Font,
    Image,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PlaybackStrategy {
    /// Browser WebView `<video>` / `<audio>` plays natively via zero-copy HTTP 206 Range streaming.
    #[default]
    DirectNative,
    /// Container needs real-time FFmpeg remux into fragmented MP4 (`-c:v copy`, AAC audio) with minimal CPU.
    FfmpegRemux,
    /// Video or audio codec requires real-time FFmpeg decode/transcode into streamable fMP4 or AAC/WAV.
    FfmpegTranscode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ScrapedMediaType {
    Movie,
    TvEpisode,
    Course,
    Music,
    #[default]
    Video,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ParsedMediaFilename {
    pub raw_stem: String,
    pub clean_title: String,
    pub year: Option<u16>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub media_type: ScrapedMediaType,
    pub resolution: String,
    pub video_codec_tag: String,
    pub audio_tag: String,
    pub hdr_tag: String,
    pub source_tag: String,
    pub language_hint: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ParsedNfoMetadata {
    pub title: String,
    pub original_title: String,
    pub year: Option<u16>,
    pub plot: String,
    pub rating: Option<f32>,
    pub genres: Vec<String>,
    pub directors: Vec<String>,
    pub actors: Vec<String>,
    pub tmdb_id: String,
    pub imdb_id: String,
    pub poster_url: String,
    pub backdrop_url: String,
    pub season: Option<u32>,
    pub episode: Option<u32>,
}

/// Returns the lowercase extension without leading dot.
pub fn lowercase_extension(path_or_name: &str) -> String {
    Path::new(path_or_name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default()
}

pub fn is_video_extension(ext: &str) -> bool {
    let e = ext.trim().trim_start_matches('.').to_ascii_lowercase();
    ALL_VIDEO_EXTENSIONS.contains(&e.as_str())
}

pub fn is_audio_extension(ext: &str) -> bool {
    let e = ext.trim().trim_start_matches('.').to_ascii_lowercase();
    ALL_AUDIO_EXTENSIONS.contains(&e.as_str())
}

pub fn is_subtitle_extension(ext: &str) -> bool {
    let e = ext.trim().trim_start_matches('.').to_ascii_lowercase();
    ALL_SUBTITLE_EXTENSIONS.contains(&e.as_str())
}

pub fn is_font_extension(ext: &str) -> bool {
    let e = ext.trim().trim_start_matches('.').to_ascii_lowercase();
    ALL_FONT_EXTENSIONS.contains(&e.as_str())
}

pub fn is_playable_media_path(path_or_name: &str) -> bool {
    let ext = lowercase_extension(path_or_name);
    is_video_extension(&ext) || is_audio_extension(&ext)
}

pub fn classify_media_asset_kind(path_or_name: &str) -> MediaAssetKind {
    let ext = lowercase_extension(path_or_name);
    if is_video_extension(&ext) {
        MediaAssetKind::Video
    } else if is_audio_extension(&ext) {
        MediaAssetKind::Audio
    } else if is_subtitle_extension(&ext) {
        MediaAssetKind::Subtitle
    } else if is_font_extension(&ext) {
        MediaAssetKind::Font
    } else if matches!(
        ext.as_str(),
        "jpg" | "jpeg" | "png" | "webp" | "bmp" | "gif" | "avif" | "heic"
    ) {
        MediaAssetKind::Image
    } else {
        MediaAssetKind::Unknown
    }
}

/// Maps any supported media/font/subtitle extension to an RFC-compliant MIME type.
pub fn mime_type_for_media_extension(ext: &str) -> &'static str {
    match ext.trim().trim_start_matches('.').to_ascii_lowercase().as_str() {
        // Video
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "mkv" => "video/x-matroska",
        "avi" | "divx" | "xvid" => "video/x-msvideo",
        "wmv" | "asf" => "video/x-ms-wmv",
        "flv" | "f4v" => "video/x-flv",
        "rm" | "rmvb" => "application/vnd.rn-realmedia-vbr",
        "ts" | "m2ts" | "mts" | "trp" | "tp" => "video/mp2t",
        "mpg" | "mpeg" | "mpe" | "m2v" | "mp2v" => "video/mpeg",
        "vob" => "video/dvd",
        "ogv" => "video/ogg",
        "3gp" => "video/3gpp",
        "3g2" => "video/3gpp2",
        "mxf" => "application/mxf",
        // Audio
        "mp3" | "mp2" | "mpa" => "audio/mpeg",
        "flac" => "audio/flac",
        "wav" => "audio/wav",
        "m4a" | "alac" => "audio/mp4",
        "aac" => "audio/aac",
        "ogg" | "oga" | "spx" => "audio/ogg",
        "opus" => "audio/opus",
        "wma" => "audio/x-ms-wma",
        "ape" => "audio/x-ape",
        "aiff" | "aif" | "aifc" => "audio/aiff",
        "ac3" => "audio/ac3",
        "eac3" => "audio/eac3",
        "dts" => "audio/vnd.dts",
        "mka" => "audio/x-matroska",
        "wv" => "audio/x-wavpack",
        "dsf" | "dff" => "audio/x-dsd",
        "amr" | "awb" => "audio/amr",
        "caf" => "audio/x-caf",
        "mid" | "midi" => "audio/midi",
        // Subtitles
        "srt" => "application/x-subrip; charset=utf-8",
        "vtt" => "text/vtt; charset=utf-8",
        "ass" | "ssa" => "text/x-ssa; charset=utf-8",
        "lrc" => "text/plain; charset=utf-8",
        // Fonts
        "ttf" | "ttc" => "font/ttf",
        "otf" => "font/otf",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        // Artwork
        "jpg" | "jpeg" | "jpe" | "jfif" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "avif" => "image/avif",
        _ => "application/octet-stream",
    }
}

/// Classifies the optimal playback path for a media file given its container extension and optional
/// probed codecs (`ffprobe`). Keeps CPU near zero for browser-native containers while guaranteeing
/// universal playback of MKV, RMVB, AVI, FLV, WMV, TS, HEVC-10bit, DTS, AC3, APE, WMA, DSD, etc.
pub fn classify_playback_strategy(
    ext: &str,
    video_codec: Option<&str>,
    audio_codec: Option<&str>,
    pixel_format: Option<&str>,
) -> PlaybackStrategy {
    let e = ext.trim().trim_start_matches('.').to_ascii_lowercase();
    let v = video_codec.unwrap_or("").trim().to_ascii_lowercase();
    let a = audio_codec.unwrap_or("").trim().to_ascii_lowercase();
    let pix = pixel_format.unwrap_or("").trim().to_ascii_lowercase();

    let is_10bit_or_exotic_pix = pix.contains("10")
        || pix.contains("12")
        || pix.contains("422")
        || pix.contains("444")
        || pix.contains("p010");

    let audio_is_browser_native = a.is_empty()
        || matches!(
            a.as_str(),
            "aac" | "mp3" | "opus" | "vorbis" | "flac" | "pcm_s16le" | "pcm_s24le" | "pcm_u8"
        );

    let video_is_browser_h264 = v.is_empty() || v == "h264" || v == "avc1" || v == "avc";
    let video_is_browser_web = matches!(v.as_str(), "vp8" | "vp9" | "av1");

    // 1. Audio-only files
    if is_audio_extension(&e) {
        let native_audio_container = matches!(
            e.as_str(),
            "mp3" | "wav" | "flac" | "ogg" | "oga" | "opus" | "m4a" | "aac"
        );
        if native_audio_container && audio_is_browser_native && a != "alac" && a != "ac3" && a != "dts" {
            return PlaybackStrategy::DirectNative;
        }
        return PlaybackStrategy::FfmpegTranscode;
    }

    // 2. Directly playable WebView containers
    if matches!(e.as_str(), "mp4" | "m4v") {
        if !is_10bit_or_exotic_pix && (video_is_browser_h264 || video_is_browser_web) && audio_is_browser_native {
            return PlaybackStrategy::DirectNative;
        }
        if !is_10bit_or_exotic_pix && video_is_browser_h264 && !audio_is_browser_native {
            return PlaybackStrategy::FfmpegRemux;
        }
        return PlaybackStrategy::FfmpegTranscode;
    }

    if e == "webm" {
        if !is_10bit_or_exotic_pix && (v.is_empty() || video_is_browser_web) && audio_is_browser_native {
            return PlaybackStrategy::DirectNative;
        }
        return PlaybackStrategy::FfmpegTranscode;
    }

    // 3. Container remuxable to fMP4 when video stream is H.264 8-bit (MKV, MOV, TS, M2TS, FLV)
    if matches!(e.as_str(), "mkv" | "mov" | "ts" | "m2ts" | "mts" | "flv" | "f4v") {
        if !is_10bit_or_exotic_pix && (v == "h264" || v == "avc" || v == "avc1") {
            return PlaybackStrategy::FfmpegRemux;
        }
        return PlaybackStrategy::FfmpegTranscode;
    }

    // 4. All legacy / broadcast / proprietary formats (AVI, RMVB, WMV, VOB, MPG, OGV, 3GP, MXF, etc.)
    PlaybackStrategy::FfmpegTranscode
}

fn extract_season_episode(tokens: &[&str], full_stem: &str) -> (Option<u32>, Option<u32>, Option<usize>) {
    // 1. S01E02 / s1e12 / S02.E05
    for (idx, tok) in tokens.iter().enumerate() {
        let up = tok.to_ascii_uppercase();
        if let Some(rest) = up.strip_prefix('S') {
            if let Some(e_pos) = rest.find('E') {
                let s_str = &rest[..e_pos];
                let e_str: String = rest[(e_pos + 1)..]
                    .chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect();
                if !s_str.is_empty()
                    && s_str.chars().all(|c| c.is_ascii_digit())
                    && !e_str.is_empty()
                {
                    if let (Ok(s), Ok(e)) = (s_str.parse::<u32>(), e_str.parse::<u32>()) {
                        return (Some(s), Some(e), Some(idx));
                    }
                }
            }
        }
        // 1x04 style
        if let Some(x_pos) = up.find('X') {
            let left = &up[..x_pos];
            let right = &up[(x_pos + 1)..];
            if !left.is_empty()
                && left.len() <= 2
                && left.chars().all(|c| c.is_ascii_digit())
                && !right.is_empty()
                && right.len() <= 3
                && right.chars().all(|c| c.is_ascii_digit())
            {
                if let (Ok(s), Ok(e)) = (left.parse::<u32>(), right.parse::<u32>()) {
                    return (Some(s), Some(e), Some(idx));
                }
            }
        }
        // EP08 / E08 style
        if let Some(rest) = up.strip_prefix("EP").or_else(|| up.strip_prefix('E')) {
            if !rest.is_empty() && rest.len() <= 3 && rest.chars().all(|c| c.is_ascii_digit()) {
                if let Ok(e) = rest.parse::<u32>() {
                    return (Some(1), Some(e), Some(idx));
                }
            }
        }
    }

    // 2. Chinese "第03集" / "第12期" / "第5讲"
    if let Some(di_pos) = full_stem.find('第') {
        let after = &full_stem[(di_pos + '第'.len_utf8())..];
        let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
        if !digits.is_empty() {
            let tail = &after[digits.len()..];
            if tail.starts_with('集')
                || tail.starts_with('话')
                || tail.starts_with('話')
                || tail.starts_with('期')
                || tail.starts_with('讲')
                || tail.starts_with('課')
                || tail.starts_with('课')
            {
                if let Ok(ep) = digits.parse::<u32>() {
                    return (Some(1), Some(ep), None);
                }
            }
        }
    }

    (None, None, None)
}

fn is_release_noise_token(lower: &str) -> bool {
    matches!(
        lower,
        "2160p"
            | "4k"
            | "uhd"
            | "1080p"
            | "1080i"
            | "720p"
            | "480p"
            | "576p"
            | "8k"
            | "bluray"
            | "blu-ray"
            | "bdrip"
            | "brrip"
            | "remux"
            | "web-dl"
            | "webdl"
            | "webrip"
            | "hdtv"
            | "dvdrip"
            | "hdrip"
            | "x264"
            | "x265"
            | "h264"
            | "h265"
            | "hevc"
            | "avc"
            | "av1"
            | "vp9"
            | "10bit"
            | "8bit"
            | "hdr"
            | "hdr10"
            | "hdr10+"
            | "dv"
            | "dovi"
            | "dolby"
            | "vision"
            | "atmos"
            | "truehd"
            | "dts"
            | "dts-hd"
            | "dtshd"
            | "ac3"
            | "eac3"
            | "ddp5"
            | "dd5"
            | "aac"
            | "flac"
            | "proper"
            | "repack"
            | "extended"
            | "unrated"
            | "directors"
            | "cut"
            | "imax"
            | "dual"
            | "multi"
            | "chs"
            | "cht"
            | "eng"
            | "jpn"
            | "kor"
            | "sub"
            | "subs"
            | "raw"
    )
}

/// Parses messy local / NAS / cloud media filenames into clean title, year, season/episode,
/// media category, resolution, video/audio codecs, and HDR badges for automatic poster wall scraping.
pub fn parse_media_filename(path_or_name: &str) -> ParsedMediaFilename {
    let file_name = Path::new(path_or_name)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(path_or_name);
    let ext = lowercase_extension(file_name);
    let raw_stem = Path::new(file_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(file_name)
        .trim()
        .to_string();

    // Normalize separators outside brackets while preserving CJK and alphanumerics
    let normalized = raw_stem
        .replace(['.', '_', '【', '】', '[', ']', '(', ')', '（', '）'], " ");
    let tokens: Vec<&str> = normalized
        .split_whitespace()
        .filter(|s| !s.is_empty())
        .collect();

    let (season, episode, se_idx) = extract_season_episode(&tokens, &raw_stem);

    let mut year: Option<u16> = None;
    let mut year_idx: Option<usize> = None;
    let mut resolution = String::new();
    let mut video_codec_tag = String::new();
    let mut audio_tag = String::new();
    let mut hdr_tag = String::new();
    let mut source_tag = String::new();
    let mut language_hint = String::new();
    let mut first_noise_idx: Option<usize> = se_idx;

    for (idx, tok) in tokens.iter().enumerate() {
        let low = tok.to_ascii_lowercase();
        if tok.len() == 4 && tok.chars().all(|c| c.is_ascii_digit()) {
            if let Ok(y) = tok.parse::<u16>() {
                if (1920..=2035).contains(&y) && idx > 0 {
                    year = Some(y);
                    year_idx = Some(idx);
                    first_noise_idx = Some(first_noise_idx.map_or(idx, |m| m.min(idx)));
                    continue;
                }
            }
        }
        match low.as_str() {
            "4320p" | "8k" => resolution = "8K".to_string(),
            "2160p" | "4k" | "uhd" => resolution = "4K".to_string(),
            "1440p" | "2k" => resolution = "2K".to_string(),
            "1080p" | "1080i" => resolution = "1080P".to_string(),
            "720p" => resolution = "720P".to_string(),
            "x265" | "h265" | "hevc" => video_codec_tag = "HEVC".to_string(),
            "x264" | "h264" | "avc" => video_codec_tag = "H.264".to_string(),
            "av1" => video_codec_tag = "AV1".to_string(),
            "vp9" => video_codec_tag = "VP9".to_string(),
            "atmos" => audio_tag = "Atmos".to_string(),
            "truehd" => audio_tag = "TrueHD".to_string(),
            "dts" | "dts-hd" | "dtshd" => audio_tag = "DTS-HD".to_string(),
            "flac" => audio_tag = "FLAC".to_string(),
            "ac3" | "eac3" | "ddp5" => audio_tag = "Dolby".to_string(),
            "aac" if audio_tag.is_empty() => audio_tag = "AAC".to_string(),
            "dv" | "dovi" => hdr_tag = "Dolby Vision".to_string(),
            "hdr10+" => hdr_tag = "HDR10+".to_string(),
            "hdr10" | "hdr" if hdr_tag.is_empty() => hdr_tag = "HDR10".to_string(),
            "remux" => source_tag = "REMUX".to_string(),
            "bluray" | "blu-ray" | "bdrip" => {
                if source_tag.is_empty() {
                    source_tag = "BluRay".to_string();
                }
            }
            "web-dl" | "webdl" | "webrip" => {
                if source_tag.is_empty() {
                    source_tag = "WEB-DL".to_string();
                }
            }
            "eng" | "en" | "english" => language_hint = "en".to_string(),
            "jpn" | "jp" | "japanese" => language_hint = "ja".to_string(),
            "kor" | "kr" => language_hint = "ko".to_string(),
            "chs" | "cht" | "zh" | "chinese" => language_hint = "zh".to_string(),
            _ => {}
        }
        if is_release_noise_token(&low) && idx > 0 {
            first_noise_idx = Some(first_noise_idx.map_or(idx, |m| m.min(idx)));
        }
    }

    let cutoff = first_noise_idx
        .or(year_idx)
        .unwrap_or(tokens.len())
        .max(1)
        .min(tokens.len());

    let mut clean_title = tokens[..cutoff].join(" ").trim().to_string();
    // Strip trailing hyphen or Chinese episode marker if present
    if let Some(di_pos) = clean_title.find('第') {
        if di_pos > 0 && episode.is_some() {
            clean_title = clean_title[..di_pos].trim().to_string();
        }
    }
    clean_title = clean_title.trim_end_matches(['-', '–', ':', ' ']).to_string();
    if clean_title.is_empty() {
        clean_title = raw_stem.clone();
    }

    let lower_stem = raw_stem.to_ascii_lowercase();
    let is_course = lower_stem.contains("lecture")
        || lower_stem.contains("course")
        || lower_stem.contains("tutorial")
        || lower_stem.contains("lesson")
        || lower_stem.contains("cs50")
        || lower_stem.contains("mit")
        || lower_stem.contains("stanford")
        || lower_stem.contains("ted")
        || lower_stem.contains("ielts")
        || lower_stem.contains("toefl")
        || raw_stem.contains("网课")
        || raw_stem.contains("精听")
        || raw_stem.contains("课程")
        || raw_stem.contains("教程")
        || raw_stem.contains("第") && raw_stem.contains("讲");

    let media_type = if is_audio_extension(&ext) {
        ScrapedMediaType::Music
    } else if is_course {
        ScrapedMediaType::Course
    } else if season.is_some() || episode.is_some() {
        ScrapedMediaType::TvEpisode
    } else if year.is_some() || !source_tag.is_empty() || !resolution.is_empty() {
        ScrapedMediaType::Movie
    } else {
        ScrapedMediaType::Video
    };

    ParsedMediaFilename {
        raw_stem,
        clean_title,
        year,
        season,
        episode,
        media_type,
        resolution,
        video_codec_tag,
        audio_tag,
        hdr_tag,
        source_tag,
        language_hint,
    }
}

fn decode_xml_entities(raw: &str) -> String {
    raw.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#39;", "'")
}

fn find_xml_open_tag(lower: &str, open: &str, from: usize) -> Option<usize> {
    let mut cursor = from;
    while let Some(rel) = lower[cursor..].find(open) {
        let pos = cursor + rel;
        let next_idx = pos + open.len();
        if let Some(&b) = lower.as_bytes().get(next_idx) {
            if b == b'>' || b == b'/' || b.is_ascii_whitespace() {
                return Some(pos);
            }
        }
        cursor = next_idx;
    }
    None
}

fn extract_xml_tag_text(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{}", tag.to_ascii_lowercase());
    let close = format!("</{}>", tag.to_ascii_lowercase());
    let lower = xml.to_ascii_lowercase();
    let start_pos = find_xml_open_tag(&lower, &open, 0)?;
    let after_open = &xml[start_pos + open.len()..];
    let gt_rel = after_open.find('>')?;
    let content_start = start_pos + open.len() + gt_rel + 1;
    let end_rel = lower[content_start..].find(&close)?;
    let inner = xml[content_start..content_start + end_rel].trim();
    let unwrapped = inner
        .strip_prefix("<![CDATA[")
        .and_then(|s| s.strip_suffix("]]>"))
        .unwrap_or(inner);
    let decoded = decode_xml_entities(unwrapped).trim().to_string();
    if decoded.is_empty() {
        None
    } else {
        Some(decoded)
    }
}

fn extract_all_xml_tag_texts(xml: &str, tag: &str) -> Vec<String> {
    let open = format!("<{}", tag.to_ascii_lowercase());
    let close = format!("</{}>", tag.to_ascii_lowercase());
    let lower = xml.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut cursor = 0usize;
    while let Some(start_pos) = find_xml_open_tag(&lower, &open, cursor) {
        let after_open = &xml[start_pos + open.len()..];
        let Some(gt_rel) = after_open.find('>') else {
            break;
        };
        let content_start = start_pos + open.len() + gt_rel + 1;
        let Some(end_rel) = lower[content_start..].find(&close) else {
            break;
        };
        let inner = xml[content_start..content_start + end_rel].trim();
        let unwrapped = inner
            .strip_prefix("<![CDATA[")
            .and_then(|s| s.strip_suffix("]]>"))
            .unwrap_or(inner);
        let decoded = decode_xml_entities(unwrapped).trim().to_string();
        if !decoded.is_empty() && !out.contains(&decoded) {
            out.push(decoded);
        }
        cursor = content_start + end_rel + close.len();
    }
    out
}

/// Parses Kodi / Emby / Jellyfin standard `.nfo` XML sidecar files for zero-network poster wall metadata.
pub fn parse_nfo_xml(xml: &str) -> ParsedNfoMetadata {
    let title = extract_xml_tag_text(xml, "title").unwrap_or_default();
    let original_title = extract_xml_tag_text(xml, "originaltitle").unwrap_or_default();
    let year = extract_xml_tag_text(xml, "year")
        .and_then(|s| s.trim().parse::<u16>().ok())
        .filter(|y| (1900..=2099).contains(y));
    let plot = extract_xml_tag_text(xml, "plot")
        .or_else(|| extract_xml_tag_text(xml, "outline"))
        .unwrap_or_default();
    let rating = extract_xml_tag_text(xml, "rating")
        .or_else(|| extract_xml_tag_text(xml, "value"))
        .and_then(|s| s.trim().parse::<f32>().ok())
        .filter(|r| r.is_finite() && *r > 0.0 && *r <= 10.0);
    let genres = extract_all_xml_tag_texts(xml, "genre");
    let directors = extract_all_xml_tag_texts(xml, "director");

    // Extract actor <name> inside <actor> blocks
    let mut actors = Vec::new();
    for actor_block in extract_all_xml_tag_texts(xml, "actor") {
        if let Some(name) = extract_xml_tag_text(&actor_block, "name") {
            if !actors.contains(&name) {
                actors.push(name);
            }
        }
    }

    let tmdb_id = extract_xml_tag_text(xml, "tmdbid").unwrap_or_default();
    let imdb_id = extract_xml_tag_text(xml, "imdbid")
        .or_else(|| extract_xml_tag_text(xml, "id").filter(|s| s.starts_with("tt")))
        .unwrap_or_default();
    let poster_url = extract_xml_tag_text(xml, "thumb")
        .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
        .unwrap_or_default();
    let backdrop_url = extract_xml_tag_text(xml, "fanart")
        .and_then(|f| extract_xml_tag_text(&f, "thumb"))
        .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
        .unwrap_or_default();
    let season = extract_xml_tag_text(xml, "season").and_then(|s| s.parse::<u32>().ok());
    let episode = extract_xml_tag_text(xml, "episode").and_then(|s| s.parse::<u32>().ok());

    ParsedNfoMetadata {
        title,
        original_title,
        year,
        plot,
        rating,
        genres,
        directors,
        actors,
        tmdb_id,
        imdb_id,
        poster_url,
        backdrop_url,
        season,
        episode,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_all_video_audio_subtitle_and_font_formats() {
        for v in ["movie.mkv", "clip.rmvb", "clip.avi", "clip.m2ts", "clip.flv", "clip.mp4", "clip.webm"] {
            assert_eq!(classify_media_asset_kind(v), MediaAssetKind::Video, "{v}");
            assert!(is_playable_media_path(v));
        }
        for a in ["song.flac", "lossless.ape", "hires.dsf", "old.wma", "track.mp3", "voice.opus", "audio.ac3", "cinema.dts"] {
            assert_eq!(classify_media_asset_kind(a), MediaAssetKind::Audio, "{a}");
            assert!(is_playable_media_path(a));
        }
        for s in ["sub.srt", "sub.ass", "sub.vtt", "lyrics.lrc"] {
            assert_eq!(classify_media_asset_kind(s), MediaAssetKind::Subtitle, "{s}");
            assert!(!is_playable_media_path(s));
        }
        for f in ["SourceHanSans.otf", "Roboto.ttf", "Inter.woff2"] {
            assert_eq!(classify_media_asset_kind(f), MediaAssetKind::Font, "{f}");
        }
    }

    #[test]
    fn selects_hybrid_playback_strategy_accurately() {
        assert_eq!(
            classify_playback_strategy("mp4", Some("h264"), Some("aac"), Some("yuv420p")),
            PlaybackStrategy::DirectNative
        );
        assert_eq!(
            classify_playback_strategy("flac", None, Some("flac"), None),
            PlaybackStrategy::DirectNative
        );
        assert_eq!(
            classify_playback_strategy("mkv", Some("h264"), Some("dts"), Some("yuv420p")),
            PlaybackStrategy::FfmpegRemux
        );
        assert_eq!(
            classify_playback_strategy("mkv", Some("hevc"), Some("truehd"), Some("yuv420p10le")),
            PlaybackStrategy::FfmpegTranscode
        );
        assert_eq!(
            classify_playback_strategy("rmvb", Some("rv40"), Some("cook"), None),
            PlaybackStrategy::FfmpegTranscode
        );
        assert_eq!(
            classify_playback_strategy("ape", None, Some("ape"), None),
            PlaybackStrategy::FfmpegTranscode
        );
    }

    #[test]
    fn parses_movie_tv_course_and_music_filenames() {
        let movie = parse_media_filename("Interstellar.2014.2160p.UHD.BluRay.REMUX.HEVC.DV.Atmos.mkv");
        assert_eq!(movie.clean_title, "Interstellar");
        assert_eq!(movie.year, Some(2014));
        assert_eq!(movie.media_type, ScrapedMediaType::Movie);
        assert_eq!(movie.resolution, "4K");
        assert_eq!(movie.video_codec_tag, "HEVC");
        assert_eq!(movie.hdr_tag, "Dolby Vision");
        assert_eq!(movie.audio_tag, "Atmos");
        assert_eq!(movie.source_tag, "REMUX");

        let tv = parse_media_filename("Severance.S02E04.1080p.WEB-DL.x264.AAC.mkv");
        assert_eq!(tv.clean_title, "Severance");
        assert_eq!(tv.season, Some(2));
        assert_eq!(tv.episode, Some(4));
        assert_eq!(tv.media_type, ScrapedMediaType::TvEpisode);

        let cn_tv = parse_media_filename("三体 第03集 4K HDR.mp4");
        assert_eq!(cn_tv.clean_title, "三体");
        assert_eq!(cn_tv.episode, Some(3));
        assert_eq!(cn_tv.media_type, ScrapedMediaType::TvEpisode);

        let course = parse_media_filename("MIT_CS50_Lecture_04_Memory.mp4");
        assert_eq!(course.media_type, ScrapedMediaType::Course);

        let music = parse_media_filename("01. Hotel California.flac");
        assert_eq!(music.media_type, ScrapedMediaType::Music);
    }

    #[test]
    fn parses_kodi_emby_nfo_xml() {
        let nfo = r#"<?xml version="1.0" encoding="UTF-8"?>
        <movie>
          <title>星际穿越</title>
          <originaltitle>Interstellar</originaltitle>
          <year>2014</year>
          <rating>9.4</rating>
          <plot><![CDATA[穿越虫洞寻找人类新家园 & 跨越时空的爱。]]></plot>
          <genre>科幻</genre>
          <genre>冒险</genre>
          <director>Christopher Nolan</director>
          <actor><name>Matthew McConaughey</name></actor>
          <actor><name>Anne Hathaway</name></actor>
          <tmdbid>157336</tmdbid>
          <imdbid>tt0816692</imdbid>
          <thumb>https://image.tmdb.org/t/p/w500/poster.jpg</thumb>
          <fanart><thumb>https://image.tmdb.org/t/p/w1280/backdrop.jpg</thumb></fanart>
        </movie>"#;

        let parsed = parse_nfo_xml(nfo);
        assert_eq!(parsed.title, "星际穿越");
        assert_eq!(parsed.original_title, "Interstellar");
        assert_eq!(parsed.year, Some(2014));
        assert_eq!(parsed.rating, Some(9.4));
        assert!(parsed.plot.contains("跨越时空的爱"));
        assert_eq!(parsed.genres, vec!["科幻", "冒险"]);
        assert_eq!(parsed.directors, vec!["Christopher Nolan"]);
        assert_eq!(parsed.actors, vec!["Matthew McConaughey", "Anne Hathaway"]);
        assert_eq!(parsed.tmdb_id, "157336");
        assert_eq!(parsed.imdb_id, "tt0816692");
        assert!(parsed.poster_url.ends_with("poster.jpg"));
        assert!(parsed.backdrop_url.ends_with("backdrop.jpg"));
    }
}
