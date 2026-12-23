//! Cloud Drive / NAS Media Sources & Poster Wall Scraper Pure Core:
//! - WebDAV PROPFIND XML parser (Synology / fnOS / QNAP / Nextcloud / Nutstore / AList / OpenList)
//! - SMB UNC / share path validator & builder
//! - Emby & Jellyfin REST API URL builders and item mappers
//! - Mainstream cloud drive connector presets (Quark / Aliyun / Baidu / 115 / OneDrive via AList/OpenList or native API)
//! - Sidecar subtitle, local poster/fanart, NFO, and external font folder matcher

use crate::media_catalog::{
    classify_media_asset_kind, lowercase_extension, parse_media_filename, MediaAssetKind,
    ScrapedMediaType,
};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MediaSourceKind {
    #[default]
    LocalFolder,
    WebDav,
    Smb,
    Emby,
    Jellyfin,
    CloudAlist,
    AliyunDrive,
    OneDrive,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct MediaSourceConfig {
    pub id: String,
    pub name: String,
    pub kind: MediaSourceKind,
    pub preset_id: String,
    /// Local dir, WebDAV URL, Emby/Jellyfin server URL, SMB `\\host\share` or `smb://host/share`, or Cloud root URL.
    pub endpoint: String,
    pub root_path: String,
    pub username: String,
    pub has_secret: bool,
    pub tmdb_api_key_configured: bool,
    pub auto_scrape: bool,
    pub enabled: bool,
    pub last_scanned_at: u64,
    pub item_count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaSourcePreset {
    pub id: String,
    pub name: String,
    pub kind: MediaSourceKind,
    pub category: String,
    pub endpoint_placeholder: String,
    pub root_path_default: String,
    pub account_label: String,
    pub secret_label: String,
    pub hint: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct RemoteDirEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size_bytes: u64,
    pub content_type: String,
    pub asset_kind: MediaAssetKind,
    pub last_modified: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct MediaSidecarTrack {
    pub id: String,
    pub label: String,
    pub language: String,
    pub format: String,
    pub path_or_url: String,
    pub is_remote: bool,
    pub source_id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct MediaPosterItem {
    pub id: String,
    pub source_id: String,
    pub source_kind: MediaSourceKind,
    pub title: String,
    pub original_title: String,
    pub media_type: ScrapedMediaType,
    pub asset_kind: MediaAssetKind,
    pub year: Option<u16>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub rating: Option<f32>,
    pub overview: String,
    pub genres: Vec<String>,
    pub file_path_or_uri: String,
    pub file_name: String,
    pub extension: String,
    pub size_bytes: u64,
    pub duration_ms: u64,
    pub resolution: String,
    pub video_codec_tag: String,
    pub audio_tag: String,
    pub hdr_tag: String,
    pub poster_url: String,
    pub backdrop_url: String,
    pub tmdb_id: String,
    pub emby_item_id: String,
    pub sidecar_subtitles: Vec<MediaSidecarTrack>,
    pub sidecar_fonts: Vec<String>,
    pub resume_position_ms: u64,
    pub last_played_at: u64,
    pub added_at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SidecarMatchResult {
    pub subtitles: Vec<MediaSidecarTrack>,
    pub fonts: Vec<String>,
    pub poster_path: Option<String>,
    pub backdrop_path: Option<String>,
    pub nfo_path: Option<String>,
}

/// Canonical Cloud Drive / NAS / Media Server presets for PinShot Poster Wall.
pub fn canonical_media_source_presets() -> Vec<MediaSourcePreset> {
    vec![
        MediaSourcePreset {
            id: "local_folder".into(),
            name: "本地影音文件夹 / 移动硬盘".into(),
            kind: MediaSourceKind::LocalFolder,
            category: "本地片库".into(),
            endpoint_placeholder: "D:\\Movies 或 /Users/me/Videos".into(),
            root_path_default: "".into(),
            account_label: "".into(),
            secret_label: "".into(),
            hint: "自动扫描本地视频、无损音乐、同目录外挂字幕与 Fonts 字体文件夹，并生成海报墙。".into(),
        },
        MediaSourcePreset {
            id: "webdav_nas".into(),
            name: "WebDAV（群晖 / 飞牛 / 威联通 / 极空间 / 坚果云）".into(),
            kind: MediaSourceKind::WebDav,
            category: "NAS / 私有云".into(),
            endpoint_placeholder: "http://192.168.1.100:5005 或 https://nas.example.com:5006".into(),
            root_path_default: "/Movies".into(),
            account_label: "WebDAV 用户名".into(),
            secret_label: "WebDAV 密码 / 应用密码".into(),
            hint: "兼容群晖 DSM、飞牛 fnOS、威联通、绿联、极空间、Nextcloud 与坚果云，支持 HTTP Range 秒播与字幕自动匹配。".into(),
        },
        MediaSourcePreset {
            id: "smb_lan".into(),
            name: "SMB 局域网共享（NAS / Windows / 路由器硬盘）".into(),
            kind: MediaSourceKind::Smb,
            category: "NAS / 局域网".into(),
            endpoint_placeholder: "\\\\192.168.1.100\\Media 或 smb://192.168.1.100/Media".into(),
            root_path_default: "".into(),
            account_label: "SMB 用户名（可留空访客）".into(),
            secret_label: "SMB 密码".into(),
            hint: "直连局域网 SMB2/SMB3 共享目录，4K 原盘 / REMUX / FLAC 无损音频直接流式读取。".into(),
        },
        MediaSourcePreset {
            id: "emby_server".into(),
            name: "Emby 媒体服务器".into(),
            kind: MediaSourceKind::Emby,
            category: "媒体服务器".into(),
            endpoint_placeholder: "http://192.168.1.100:8096 或 https://emby.example.com".into(),
            root_path_default: "".into(),
            account_label: "Emby 用户名（或留空用 API Key）".into(),
            secret_label: "密码 或 API Key".into(),
            hint: "直接同步 Emby 海报墙、剧集分季、评分简介、原画直链流与服务器外挂字幕轨。".into(),
        },
        MediaSourcePreset {
            id: "jellyfin_server".into(),
            name: "Jellyfin 媒体服务器".into(),
            kind: MediaSourceKind::Jellyfin,
            category: "媒体服务器".into(),
            endpoint_placeholder: "http://192.168.1.100:8096 或 https://jellyfin.example.com".into(),
            root_path_default: "".into(),
            account_label: "Jellyfin 用户名（或留空用 API Key）".into(),
            secret_label: "密码 或 API Key".into(),
            hint: "直连开源 Jellyfin 媒体库，自动拉取封面海报、背景图、演职员信息与内嵌/外挂字幕。".into(),
        },
        MediaSourcePreset {
            id: "cloud_alist".into(),
            name: "主流网盘聚合（夸克 / 阿里云盘 / 百度 / 115 / 天翼 · OpenList / AList）".into(),
            kind: MediaSourceKind::CloudAlist,
            category: "主流网盘".into(),
            endpoint_placeholder: "http://127.0.0.1:5244/dav 或 https://drive.example.com/dav".into(),
            root_path_default: "/".into(),
            account_label: "OpenList / AList 用户名".into(),
            secret_label: "OpenList / AList 密码".into(),
            hint: "通过 OpenList / AList 的标准 WebDAV 网关一站式挂载夸克网盘、阿里云盘、百度网盘、115、迅雷与天翼云盘并自动刮削海报墙。".into(),
        },
        MediaSourcePreset {
            id: "aliyun_drive".into(),
            name: "阿里云盘（WebDAV / 本地挂载 / OpenAPI）".into(),
            kind: MediaSourceKind::AliyunDrive,
            category: "主流网盘".into(),
            endpoint_placeholder: "http://127.0.0.1:8080 或 阿里云盘同步目录路径".into(),
            root_path_default: "/".into(),
            account_label: "账号 / Client ID".into(),
            secret_label: "Refresh Token / WebDAV 密码".into(),
            hint: "支持阿里云盘 WebDAV 桥接或授权 Token 挂载，自动刮削影视封面与匹配双语字幕。".into(),
        },
        MediaSourcePreset {
            id: "onedrive_cloud".into(),
            name: "OneDrive / Microsoft 365 网盘".into(),
            kind: MediaSourceKind::OneDrive,
            category: "主流网盘".into(),
            endpoint_placeholder: "https://graph.microsoft.com/v1.0/me/drive 或本地 OneDrive 目录".into(),
            root_path_default: "/Videos".into(),
            account_label: "Microsoft 账号".into(),
            secret_label: "Access Token / WebDAV 密码".into(),
            hint: "支持 OneDrive 云端网课、英文原声与本地同步目录自动建库与离线 AI 字幕精听。".into(),
        },
    ]
}

/// Validates and normalizes SMB share endpoint (`\\host\share\sub` or `smb://host/share/sub`).
/// Rejects shell metacharacters and path traversal sequences.
pub fn normalize_smb_unc_path(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("SMB 共享地址不能为空".to_string());
    }
    if trimmed
        .chars()
        .any(|c| matches!(c, '\0' | '\r' | '\n' | '|' | '&' | ';' | '$' | '`' | '<' | '>'))
    {
        return Err("SMB 地址包含非法控制或命令字符".to_string());
    }
    let normalized = if let Some(rest) = trimmed
        .strip_prefix("smb://")
        .or_else(|| trimmed.strip_prefix("SMB://"))
    {
        format!("\\\\{}", rest.replace('/', "\\"))
    } else if trimmed.starts_with("\\\\") {
        trimmed.replace('/', "\\")
    } else if trimmed.starts_with("//") {
        format!("\\\\{}", trimmed.trim_start_matches('/').replace('/', "\\"))
    } else {
        return Err("SMB 地址请使用 \\\\主机\\共享名 或 smb://主机/共享名 格式".to_string());
    };

    let parts: Vec<&str> = normalized
        .trim_start_matches('\\')
        .split('\\')
        .filter(|s| !s.is_empty())
        .collect();
    if parts.len() < 2 {
        return Err("SMB 地址至少需要包含主机与共享名（例如 \\\\192.168.1.100\\Media）".to_string());
    }
    if parts.iter().any(|p| *p == "." || *p == "..") {
        return Err("SMB 路径不允许包含相对穿越段（..）".to_string());
    }
    Ok(format!("\\\\{}", parts.join("\\")))
}

/// Simple percent-decoding for WebDAV `<D:href>` values (UTF-8 safe).
pub fn percent_decode_utf8(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(val) = u8::from_str_radix(
                std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or(""),
                16,
            ) {
                out.push(val);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn find_tag_value_ns(block: &str, local_name: &str) -> Option<String> {
    let lower = block.to_ascii_lowercase();
    let target = local_name.to_ascii_lowercase();
    let mut pos = 0usize;
    while let Some(lt) = lower[pos..].find('<') {
        let abs_lt = pos + lt;
        let rest = &lower[abs_lt + 1..];
        let Some(gt) = rest.find('>') else {
            break;
        };
        let header = rest[..gt].trim();
        if !header.starts_with('/') && !header.ends_with('/') {
            let tag_token = header.split_whitespace().next().unwrap_or("");
            let local = tag_token.rsplit(':').next().unwrap_or(tag_token);
            if local == target {
                let content_start = abs_lt + 1 + gt + 1;
                // Find matching closing tag </...:local> or </local>
                let mut search_from = content_start;
                while let Some(clt) = lower[search_from..].find("</") {
                    let abs_clt = search_from + clt;
                    let crest = &lower[abs_clt + 2..];
                    if let Some(cgt) = crest.find('>') {
                        let ctag = crest[..cgt].trim();
                        let clocal = ctag.rsplit(':').next().unwrap_or(ctag);
                        if clocal == target {
                            let val = block[content_start..abs_clt]
                                .replace("&amp;", "&")
                                .replace("&lt;", "<")
                                .replace("&gt;", ">")
                                .replace("&quot;", "\"")
                                .trim()
                                .to_string();
                            return Some(val);
                        }
                        search_from = abs_clt + 2 + cgt + 1;
                    } else {
                        break;
                    }
                }
            }
        }
        pos = abs_lt + 1 + gt + 1;
    }
    None
}

/// Parses a standard RFC 4918 WebDAV `PROPFIND` `207 Multi-Status` XML response into entries,
/// skipping the self directory entry cleanly across Synology/Nextcloud/AList/Apache/Nginx DAV servers.
pub fn parse_webdav_propfind_xml(xml: &str, request_path: &str) -> Vec<RemoteDirEntry> {
    let lower = xml.to_ascii_lowercase();
    let norm_req = percent_decode_utf8(request_path)
        .trim_end_matches('/')
        .to_string();
    let mut entries = Vec::new();
    let mut cursor = 0usize;

    while let Some(rel) = lower[cursor..].find("<d:response")
        .or_else(|| lower[cursor..].find("<response"))
        .or_else(|| lower[cursor..].find("<dav:response"))
    {
        let start = cursor + rel;
        let end = lower[start..]
            .find("</d:response>")
            .map(|e| start + e + "</d:response>".len())
            .or_else(|| lower[start..].find("</response>").map(|e| start + e + "</response>".len()))
            .or_else(|| lower[start..].find("</dav:response>").map(|e| start + e + "</dav:response>".len()))
            .unwrap_or(xml.len());
        let block = &xml[start..end];
        cursor = end;

        let Some(raw_href) = find_tag_value_ns(block, "href") else {
            continue;
        };
        if raw_href.bytes().any(|b| b < 0x20 || b == 0x7f) || raw_href.contains('\\') {
            continue;
        }
        let href_path = if let Some(after_scheme) = raw_href
            .strip_prefix("http://")
            .or_else(|| raw_href.strip_prefix("https://"))
        {
            match after_scheme.find('/') {
                Some(idx) => &after_scheme[idx..],
                None => "/",
            }
        } else {
            // Relative WebDAV href MUST start with '/' and must never inject authority syntax (`@`, `//host`).
            let trimmed = raw_href.trim();
            if !trimmed.starts_with('/') || trimmed.starts_with("//") || trimmed.contains('@') {
                continue;
            }
            trimmed
        };
        let decoded_path = percent_decode_utf8(href_path);
        if !decoded_path.starts_with('/') || decoded_path.starts_with("//") {
            continue;
        }
        let trimmed_path = decoded_path.trim_end_matches('/');
        if trimmed_path == norm_req || trimmed_path.is_empty() {
            continue;
        }
        let name = trimmed_path
            .rsplit('/')
            .next()
            .unwrap_or("")
            .trim()
            .to_string();
        if name.is_empty() || name.starts_with('.') {
            continue;
        }

        let block_lower = block.to_ascii_lowercase();
        let is_dir = decoded_path.ends_with('/')
            || block_lower.contains(":collection")
            || block_lower.contains("<collection");
        let size_bytes = find_tag_value_ns(block, "getcontentlength")
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
        let content_type = find_tag_value_ns(block, "getcontenttype").unwrap_or_default();
        let last_modified = find_tag_value_ns(block, "getlastmodified").unwrap_or_default();
        let asset_kind = if is_dir {
            MediaAssetKind::Unknown
        } else {
            classify_media_asset_kind(&name)
        };

        entries.push(RemoteDirEntry {
            name,
            path: decoded_path,
            is_dir,
            size_bytes,
            content_type,
            asset_kind,
            last_modified,
        });
    }

    entries.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.cmp(&b.name)));
    entries
}

fn sanitize_emby_path_segment(seg: &str) -> String {
    seg.trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect()
}

/// Builds Emby / Jellyfin items query URL (both servers share the same core REST schema).
pub fn build_emby_items_url(base_url: &str, user_id: &str, parent_id: Option<&str>, limit: u32) -> String {
    let base = base_url.trim().trim_end_matches('/');
    let safe_uid = sanitize_emby_path_segment(user_id);
    let mut url = format!(
        "{base}/Users/{safe_uid}/Items?Recursive=true&IncludeItemTypes=Movie,Episode,Audio,MusicVideo,Video&Fields=Overview,Genres,MediaSources,Path,ProviderIds,RunTimeTicks,ProductionYear,CommunityRating&Limit={limit}"
    );
    if let Some(pid) = parent_id.filter(|s| !s.trim().is_empty()) {
        let safe_pid = sanitize_emby_path_segment(pid);
        if !safe_pid.is_empty() {
            url.push_str(&format!("&ParentId={safe_pid}"));
        }
    }
    url
}

/// Builds Emby / Jellyfin static stream URL WITHOUT embedding `api_key` in the query string
/// (authentication is supplied strictly via the `X-Emby-Token` HTTP header to avoid URL/log leaks).
pub fn build_emby_stream_url(
    base_url: &str,
    item_id: &str,
    is_audio: bool,
    _api_key: &str,
) -> String {
    let base = base_url.trim().trim_end_matches('/');
    let kind_seg = if is_audio { "Audio" } else { "Videos" };
    let safe_id = sanitize_emby_path_segment(item_id);
    format!("{base}/{kind_seg}/{safe_id}/stream?static=true")
}

pub fn build_emby_image_url(base_url: &str, item_id: &str, image_type: &str, max_width: u32) -> String {
    let base = base_url.trim().trim_end_matches('/');
    let safe_id = sanitize_emby_path_segment(item_id);
    let safe_type = sanitize_emby_path_segment(image_type);
    format!("{base}/Items/{safe_id}/Images/{safe_type}?maxWidth={max_width}&quality=90")
}

/// Maps an Emby / Jellyfin `/Users/{id}/Items` JSON payload into normalized `MediaPosterItem` cards.
pub fn parse_emby_items_json(
    source_id: &str,
    source_kind: MediaSourceKind,
    base_url: &str,
    raw_json: &str,
) -> Result<Vec<MediaPosterItem>, String> {
    let parsed: serde_json::Value =
        serde_json::from_str(raw_json).map_err(|e| format!("解析媒体服务器 JSON 失败: {e}"))?;
    let Some(items) = parsed.get("Items").and_then(|v| v.as_array()) else {
        return Ok(Vec::new());
    };

    let mut out = Vec::with_capacity(items.len());
    for it in items {
        let item_id = it.get("Id").and_then(|v| v.as_str()).unwrap_or("").trim();
        if item_id.is_empty() {
            continue;
        }
        let name = it.get("Name").and_then(|v| v.as_str()).unwrap_or("").trim();
        let series_name = it.get("SeriesName").and_then(|v| v.as_str()).unwrap_or("").trim();
        let item_type = it.get("Type").and_then(|v| v.as_str()).unwrap_or("");
        let is_audio = item_type.eq_ignore_ascii_case("Audio");
        let media_type = match item_type {
            "Movie" => ScrapedMediaType::Movie,
            "Episode" => ScrapedMediaType::TvEpisode,
            "Audio" => ScrapedMediaType::Music,
            _ => ScrapedMediaType::Video,
        };
        let title = if !series_name.is_empty() && media_type == ScrapedMediaType::TvEpisode {
            format!("{series_name} · {name}")
        } else {
            name.to_string()
        };
        let year = it
            .get("ProductionYear")
            .and_then(|v| v.as_u64())
            .map(|y| y as u16);
        let season = it
            .get("ParentIndexNumber")
            .and_then(|v| v.as_u64())
            .map(|n| n as u32);
        let episode = it
            .get("IndexNumber")
            .and_then(|v| v.as_u64())
            .map(|n| n as u32);
        let rating = it
            .get("CommunityRating")
            .and_then(|v| v.as_f64())
            .map(|r| r as f32);
        let overview = it
            .get("Overview")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let genres = it
            .get("Genres")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|g| g.as_str().map(str::to_string))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let duration_ms = it
            .get("RunTimeTicks")
            .and_then(|v| v.as_u64())
            .map(|ticks| ticks / 10_000)
            .unwrap_or(0);
        let path_str = it
            .get("Path")
            .and_then(|v| v.as_str())
            .unwrap_or(name)
            .to_string();
        let ext = lowercase_extension(&path_str);
        let parsed_name = parse_media_filename(&path_str);

        let tmdb_id = it
            .pointer("/ProviderIds/Tmdb")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        // Collect remote subtitle streams from MediaSources[0].MediaStreams
        let mut subtitles = Vec::new();
        if let Some(sources) = it.get("MediaSources").and_then(|v| v.as_array()) {
            if let Some(ms) = sources.first() {
                let media_source_id = ms.get("Id").and_then(|v| v.as_str()).unwrap_or(item_id);
                if let Some(streams) = ms.get("MediaStreams").and_then(|v| v.as_array()) {
                    for st in streams {
                        if st.get("Type").and_then(|v| v.as_str()) == Some("Subtitle") {
                            let st_idx = st.get("Index").and_then(|v| v.as_u64()).unwrap_or(0);
                            let lang = st
                                .get("Language")
                                .and_then(|v| v.as_str())
                                .unwrap_or("und")
                                .to_string();
                            let label = st
                                .get("DisplayTitle")
                                .and_then(|v| v.as_str())
                                .unwrap_or(&lang)
                                .to_string();
                            let base = base_url.trim().trim_end_matches('/');
                            let safe_item_id = sanitize_emby_path_segment(item_id);
                            let safe_source_id = sanitize_emby_path_segment(media_source_id);
                            if safe_item_id.is_empty() || safe_source_id.is_empty() {
                                continue;
                            }
                            subtitles.push(MediaSidecarTrack {
                                id: format!("emby_sub_{safe_item_id}_{st_idx}"),
                                label,
                                language: lang,
                                format: "vtt".to_string(),
                                path_or_url: format!(
                                    "{base}/Videos/{safe_item_id}/{safe_source_id}/Subtitles/{st_idx}/Stream.vtt"
                                ),
                                is_remote: true,
                                source_id: source_id.to_string(),
                            });
                        }
                    }
                }
            }
        }

        let poster_target_id = if media_type == ScrapedMediaType::TvEpisode {
            it.get("SeriesId")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or(item_id)
        } else {
            item_id
        };

        out.push(MediaPosterItem {
            id: format!("{source_id}_{item_id}"),
            source_id: source_id.to_string(),
            source_kind,
            title,
            original_title: it
                .get("OriginalTitle")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            media_type,
            asset_kind: if is_audio {
                MediaAssetKind::Audio
            } else {
                MediaAssetKind::Video
            },
            year,
            season,
            episode,
            rating,
            overview,
            genres,
            file_path_or_uri: format!("emby://{source_id}/{item_id}"),
            file_name: Path::new(&path_str)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(name)
                .to_string(),
            extension: if ext.is_empty() {
                if is_audio { "mp3".to_string() } else { "mp4".to_string() }
            } else {
                ext
            },
            size_bytes: it
                .pointer("/MediaSources/0/Size")
                .and_then(|v| v.as_u64())
                .unwrap_or(0),
            duration_ms,
            resolution: parsed_name.resolution,
            video_codec_tag: parsed_name.video_codec_tag,
            audio_tag: parsed_name.audio_tag,
            hdr_tag: parsed_name.hdr_tag,
            poster_url: build_emby_image_url(base_url, poster_target_id, "Primary", 500),
            backdrop_url: build_emby_image_url(base_url, poster_target_id, "Backdrop", 1280),
            tmdb_id,
            emby_item_id: item_id.to_string(),
            sidecar_subtitles: subtitles,
            sidecar_fonts: Vec::new(),
            resume_position_ms: 0,
            last_played_at: 0,
            added_at: 0,
        });
    }

    Ok(out)
}

fn detect_subtitle_language_from_name(file_name: &str) -> String {
    let low = file_name.to_ascii_lowercase();
    if low.contains("chs&eng") || low.contains("zh-en") || low.contains("bilingual") || low.contains("双语") {
        "bilingual".to_string()
    } else if low.contains(".zh") || low.contains(".chs") || low.contains(".cht") || low.contains("中文") || low.contains("简体") {
        "zh".to_string()
    } else if low.contains(".en") || low.contains(".eng") || low.contains("english") {
        "en".to_string()
    } else if low.contains(".ja") || low.contains(".jp") || low.contains(".jpn") {
        "ja".to_string()
    } else if low.contains(".ko") || low.contains(".kr") {
        "ko".to_string()
    } else {
        "auto".to_string()
    }
}

/// Automatically matches sibling subtitles (`.srt/.ass/.vtt/.lrc`), external fonts (`.ttf/.otf/.woff2`),
/// local poster/fanart images, and `.nfo` metadata files in the same directory.
pub fn match_sidecar_assets(
    media_file_name: &str,
    sibling_paths: &[String],
    source_id: &str,
    is_remote: bool,
) -> SidecarMatchResult {
    let media_stem = Path::new(media_file_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(media_file_name)
        .to_ascii_lowercase();

    let mut result = SidecarMatchResult::default();
    let mut sub_idx = 0usize;

    for full in sibling_paths {
        let name = Path::new(full)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(full);
        let low = name.to_ascii_lowercase();
        let ext = lowercase_extension(name);

        match classify_media_asset_kind(name) {
            MediaAssetKind::Subtitle => {
                let stem = Path::new(name)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if stem == media_stem
                    || stem.starts_with(&format!("{media_stem}."))
                    || stem.starts_with(&format!("{media_stem}_"))
                    || stem.starts_with(&format!("{media_stem}-"))
                {
                    sub_idx += 1;
                    result.subtitles.push(MediaSidecarTrack {
                        id: format!("sidecar_{sub_idx}"),
                        label: name.to_string(),
                        language: detect_subtitle_language_from_name(name),
                        format: ext,
                        path_or_url: full.clone(),
                        is_remote,
                        source_id: source_id.to_string(),
                    });
                }
            }
            MediaAssetKind::Font => {
                result.fonts.push(full.clone());
            }
            MediaAssetKind::Image => {
                let stem = Path::new(name)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if result.poster_path.is_none()
                    && (stem == media_stem
                        || stem == format!("{media_stem}-poster")
                        || stem == "poster"
                        || stem == "folder"
                        || stem == "cover")
                {
                    result.poster_path = Some(full.clone());
                } else if result.backdrop_path.is_none()
                    && (stem == format!("{media_stem}-fanart")
                        || stem == "fanart"
                        || stem == "backdrop")
                {
                    result.backdrop_path = Some(full.clone());
                }
            }
            _ => {
                if ext == "nfo" {
                    let stem = Path::new(name)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    if stem == media_stem || stem == "movie" || stem == "tvshow" {
                        result.nfo_path = Some(full.clone());
                    }
                } else if low == "cover.jpg" && result.poster_path.is_none() {
                    result.poster_path = Some(full.clone());
                }
            }
        }
    }

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_and_normalizes_smb_unc_paths() {
        assert_eq!(
            normalize_smb_unc_path("smb://192.168.1.10/Media/Movies").unwrap(),
            "\\\\192.168.1.10\\Media\\Movies"
        );
        assert_eq!(
            normalize_smb_unc_path("\\\\nas.local\\share").unwrap(),
            "\\\\nas.local\\share"
        );
        assert!(normalize_smb_unc_path("smb://host/share/../../etc").is_err());
        assert!(normalize_smb_unc_path("smb://host/share;rm -rf /").is_err());
        assert!(normalize_smb_unc_path("invalid-path").is_err());
    }

    #[test]
    fn parses_webdav_propfind_xml_across_directories_and_media_files() {
        let xml = r#"<?xml version="1.0" encoding="utf-8"?>
        <D:multistatus xmlns:D="DAV:">
          <D:response>
            <D:href>/Movies/</D:href>
            <D:propstat><D:prop><D:resourcetype><D:collection/></D:resourcetype></D:prop></D:propstat>
          </D:response>
          <D:response>
            <D:href>/Movies/Sci-Fi/</D:href>
            <D:propstat><D:prop><D:resourcetype><D:collection/></D:resourcetype></D:prop></D:propstat>
          </D:response>
          <D:response>
            <D:href>/Movies/%E6%98%9F%E9%99%85%E7%A9%BF%E8%B6%8A.2014.mkv</D:href>
            <D:propstat><D:prop>
              <D:getcontentlength>4294967296</D:getcontentlength>
              <D:getcontenttype>video/x-matroska</D:getcontenttype>
            </D:prop></D:propstat>
          </D:response>
        </D:multistatus>"#;

        let items = parse_webdav_propfind_xml(xml, "/Movies/");
        assert_eq!(items.len(), 2);
        assert!(items[0].is_dir);
        assert_eq!(items[0].name, "Sci-Fi");
        assert!(!items[1].is_dir);
        assert_eq!(items[1].name, "星际穿越.2014.mkv");
        assert_eq!(items[1].size_bytes, 4_294_967_296);
        assert_eq!(items[1].asset_kind, MediaAssetKind::Video);
    }

    #[test]
    fn webdav_propfind_rejects_authority_injection_and_malformed_hrefs() {
        let xml = r#"<?xml version="1.0" encoding="utf-8"?>
        <D:multistatus xmlns:D="DAV:">
          <D:response>
            <D:href>@evil.example/steal.mkv</D:href>
            <D:propstat><D:prop><D:getcontentlength>1024</D:getcontentlength></D:prop></D:propstat>
          </D:response>
          <D:response>
            <D:href>relative/no-leading-slash.mkv</D:href>
            <D:propstat><D:prop><D:getcontentlength>1024</D:getcontentlength></D:prop></D:propstat>
          </D:response>
          <D:response>
            <D:href>/Movies/bad\path.mkv</D:href>
            <D:propstat><D:prop><D:getcontentlength>1024</D:getcontentlength></D:prop></D:propstat>
          </D:response>
          <D:response>
            <D:href>/Movies/safe.mkv</D:href>
            <D:propstat><D:prop><D:getcontentlength>2048</D:getcontentlength></D:prop></D:propstat>
          </D:response>
        </D:multistatus>"#;

        let items = parse_webdav_propfind_xml(xml, "/Movies/");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "safe.mkv");
    }

    #[test]
    fn parses_emby_jellyfin_items_and_matches_sidecar_subtitles_and_fonts() {
        let json = r#"{
          "Items": [{
            "Id": "item42",
            "Name": "Oppenheimer",
            "Type": "Movie",
            "ProductionYear": 2023,
            "CommunityRating": 8.8,
            "Overview": "Biographical thriller.",
            "Genres": ["Drama", "History"],
            "RunTimeTicks": 108000000000,
            "Path": "/media/Oppenheimer.2023.2160p.HEVC.mkv",
            "ProviderIds": {"Tmdb": "872585"},
            "MediaSources": [{
              "Id": "ms42",
              "Size": 18000000000,
              "MediaStreams": [
                {"Type": "Subtitle", "Index": 3, "Language": "chi", "DisplayTitle": "简体中英双语"}
              ]
            }]
          }]
        }"#;
        let posters = parse_emby_items_json("src_1", MediaSourceKind::Jellyfin, "http://nas:8096", json).unwrap();
        assert_eq!(posters.len(), 1);
        assert_eq!(posters[0].title, "Oppenheimer");
        assert_eq!(posters[0].year, Some(2023));
        assert_eq!(posters[0].duration_ms, 10_800_000);
        assert_eq!(posters[0].sidecar_subtitles.len(), 1);
        assert!(posters[0].sidecar_subtitles[0].path_or_url.contains("/Subtitles/3/Stream.vtt"));

        let siblings = vec![
            "/media/Oppenheimer.2023.chs&eng.ass".into(),
            "/media/Oppenheimer.2023.en.srt".into(),
            "/media/poster.jpg".into(),
            "/media/fanart.jpg".into(),
            "/media/Oppenheimer.2023.nfo".into(),
            "/media/Fonts/LXGWWenKai.ttf".into(),
        ];
        let matched = match_sidecar_assets("Oppenheimer.2023.mkv", &siblings, "local_1", false);
        assert_eq!(matched.subtitles.len(), 2);
        assert_eq!(matched.subtitles[0].language, "bilingual");
        assert_eq!(matched.fonts.len(), 1);
        assert_eq!(matched.poster_path.as_deref(), Some("/media/poster.jpg"));
        assert_eq!(matched.backdrop_path.as_deref(), Some("/media/fanart.jpg"));
        assert_eq!(matched.nfo_path.as_deref(), Some("/media/Oppenheimer.2023.nfo"));
    }
}
