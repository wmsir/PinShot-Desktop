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
    BaiduNetdisk,
    QuarkDrive,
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
            name: "阿里云盘（开放平台 OpenAPI / WebDAV）".into(),
            kind: MediaSourceKind::AliyunDrive,
            category: "主流网盘".into(),
            endpoint_placeholder: "https://openapi.alipan.com 或本地/WebDAV 地址".into(),
            root_path_default: "/".into(),
            account_label: "Drive ID（留空自动获取默认网盘）".into(),
            secret_label: "Access Token / WebDAV 密码".into(),
            hint: "直连阿里云盘 OpenAPI（填写官方 Access Token），或填入本地/WebDAV 桥接地址，一键浏览文档、下载扫描与云端归档。".into(),
        },
        MediaSourcePreset {
            id: "baidu_netdisk".into(),
            name: "百度网盘（开放平台 OpenAPI）".into(),
            kind: MediaSourceKind::BaiduNetdisk,
            category: "主流网盘".into(),
            endpoint_placeholder: "https://pan.baidu.com".into(),
            root_path_default: "/apps/pinshot".into(),
            account_label: "应用目录或账号备注（可选）".into(),
            secret_label: "百度网盘 Access Token".into(),
            hint: "直连百度网盘 OpenAPI 浏览文档、下载 PDF/图片到本地扫描转换，并将导出文件直接上传至网盘目录。".into(),
        },
        MediaSourcePreset {
            id: "quark_drive".into(),
            name: "夸克网盘（WebDAV 网关 / 本地同步）".into(),
            kind: MediaSourceKind::QuarkDrive,
            category: "主流网盘".into(),
            endpoint_placeholder: "http://127.0.0.1:5244/dav/夸克网盘 或本地同步路径".into(),
            root_path_default: "/".into(),
            account_label: "WebDAV 用户名".into(),
            secret_label: "WebDAV 密码 / 应用密码".into(),
            hint: "通过 OpenList / AList WebDAV 网关或夸克网盘本地同步目录接入，支持文档浏览、下载与一键上传。".into(),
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

// =============================================================================
// Cloud Document Library & Aliyun Drive / Baidu Netdisk OpenAPI Pure Helpers
// =============================================================================

pub const ALIYUN_OPENAPI_BASE: &str = "https://openapi.alipan.com";
pub const BAIDU_XPAN_BASE: &str = "https://pan.baidu.com/rest/2.0/xpan";
pub const BAIDU_PCS_UPLOAD_BASE: &str = "https://d.pcs.baidu.com/rest/2.0/pcs/superfile2";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct DocCloudEntry {
    pub id: String,
    pub source_id: String,
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size_bytes: u64,
    pub modified_at: String,
    pub ext: String,
    pub category: String,
    pub download_url: String,
}

/// Classifies a cloud document filename into UI filter categories.
pub fn classify_doc_cloud_category(name: &str, is_dir: bool) -> String {
    if is_dir {
        return "dir".to_string();
    }
    match lowercase_extension(name).as_str() {
        "pdf" | "ofd" => "pdf".to_string(),
        "doc" | "docx" | "rtf" | "txt" | "md" => "word".to_string(),
        "xls" | "xlsx" | "csv" | "tsv" => "excel".to_string(),
        "ppt" | "pptx" => "ppt".to_string(),
        "jpg" | "jpeg" | "png" | "webp" | "bmp" | "gif" | "tif" | "tiff" | "heic" | "heif" => {
            "image".to_string()
        }
        _ => "other".to_string(),
    }
}

/// Normalizes a POSIX-style remote directory path, stripping traversal segments safely.
pub fn normalize_cloud_dir_path(raw: &str) -> String {
    let cleaned = raw.trim().replace('\\', "/");
    let mut stack: Vec<&str> = Vec::new();
    for seg in cleaned.split('/') {
        let s = seg.trim();
        if s.is_empty() || s == "." {
            continue;
        }
        if s == ".." {
            stack.pop();
        } else {
            stack.push(s);
        }
    }
    if stack.is_empty() {
        "/".to_string()
    } else {
        format!("/{}", stack.join("/"))
    }
}

/// Percent-encodes a query parameter component according to RFC 3986.
pub fn percent_encode_query_component(raw: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(raw.len() * 2);
    for &b in raw.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => {
                let _ = write!(out, "%{b:02X}");
            }
        }
    }
    out
}

/// Builds JSON body for Aliyun Drive OpenAPI `POST /adrive/v1.0/openFile/list`.
pub fn build_aliyun_list_payload(
    drive_id: &str,
    parent_file_id: &str,
    limit: u32,
    marker: Option<&str>,
) -> serde_json::Value {
    let parent = parent_file_id.trim();
    let parent_id = if parent.is_empty() || parent == "/" {
        "root"
    } else {
        parent
    };
    let mut obj = serde_json::json!({
        "drive_id": drive_id.trim(),
        "parent_file_id": parent_id,
        "limit": limit.clamp(1, 100),
        "order_by": "updated_at",
        "order_direction": "DESC",
        "fields": "*",
    });
    if let Some(m) = marker.map(str::trim).filter(|s| !s.is_empty()) {
        obj["marker"] = serde_json::Value::String(m.to_string());
    }
    obj
}

/// Builds JSON body for Aliyun Drive OpenAPI `POST /adrive/v1.0/openFile/getDownloadUrl`.
pub fn build_aliyun_download_url_payload(drive_id: &str, file_id: &str) -> serde_json::Value {
    serde_json::json!({
        "drive_id": drive_id.trim(),
        "file_id": file_id.trim(),
        "expire_sec": 900,
    })
}

/// Builds JSON body for Aliyun Drive OpenAPI `POST /adrive/v1.0/openFile/create`.
pub fn build_aliyun_create_upload_payload(
    drive_id: &str,
    parent_file_id: &str,
    file_name: &str,
    size_bytes: u64,
    content_hash_sha1: Option<&str>,
) -> serde_json::Value {
    let parent = parent_file_id.trim();
    let parent_id = if parent.is_empty() || parent == "/" {
        "root"
    } else {
        parent
    };
    let mut obj = serde_json::json!({
        "drive_id": drive_id.trim(),
        "parent_file_id": parent_id,
        "name": file_name.trim(),
        "type": "file",
        "check_name_mode": "auto_rename",
        "size": size_bytes,
        "part_info_list": [{ "part_number": 1 }],
    });
    if let Some(hash) = content_hash_sha1.map(str::trim).filter(|s| s.len() == 40) {
        obj["content_hash"] = serde_json::Value::String(hash.to_ascii_uppercase());
        obj["content_hash_name"] = serde_json::Value::String("sha1".to_string());
    }
    obj
}

/// Builds JSON body for Aliyun Drive OpenAPI `POST /adrive/v1.0/openFile/complete`.
pub fn build_aliyun_complete_upload_payload(
    drive_id: &str,
    file_id: &str,
    upload_id: &str,
) -> serde_json::Value {
    serde_json::json!({
        "drive_id": drive_id.trim(),
        "file_id": file_id.trim(),
        "upload_id": upload_id.trim(),
    })
}

/// Extracts `default_drive_id` / `resource_drive_id` / `backup_drive_id` from
/// Aliyun Drive OpenAPI `POST /adrive/v1.0/user/getDriveInfo` JSON.
pub fn parse_aliyun_drive_info_json(raw_json: &str) -> Result<String, String> {
    let val: serde_json::Value =
        serde_json::from_str(raw_json).map_err(|e| format!("解析阿里云盘 Drive 信息失败: {e}"))?;
    if let Some(code) = val.get("code").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
        let msg = val.get("message").and_then(|v| v.as_str()).unwrap_or(code);
        return Err(format!("阿里云盘接口返回错误（{code}）：{msg}"));
    }
    for key in ["default_drive_id", "resource_drive_id", "backup_drive_id"] {
        if let Some(id) = val.get(key).and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()) {
            return Ok(id.trim().to_string());
        }
    }
    Err("未能从阿里云盘响应中获取有效的 drive_id，请检查 Access Token 权限".to_string())
}

/// Parses Aliyun Drive OpenAPI `POST /adrive/v1.0/openFile/list` response JSON into `DocCloudEntry`.
pub fn parse_aliyun_file_list_json(
    source_id: &str,
    raw_json: &str,
) -> Result<Vec<DocCloudEntry>, String> {
    let val: serde_json::Value =
        serde_json::from_str(raw_json).map_err(|e| format!("解析阿里云盘目录列表 JSON 失败: {e}"))?;
    if let Some(code) = val.get("code").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
        let msg = val.get("message").and_then(|v| v.as_str()).unwrap_or(code);
        return Err(format!("阿里云盘目录接口返回错误（{code}）：{msg}"));
    }
    let Some(items) = val.get("items").and_then(|v| v.as_array()) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let file_id = item.get("file_id").and_then(|v| v.as_str()).unwrap_or("").trim();
        let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
        if file_id.is_empty() || name.is_empty() {
            continue;
        }
        let item_type = item.get("type").and_then(|v| v.as_str()).unwrap_or("file");
        let is_dir = item_type.eq_ignore_ascii_case("folder");
        let size_bytes = item.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
        let modified_at = item
            .get("updated_at")
            .or_else(|| item.get("created_at"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let ext = if is_dir {
            String::new()
        } else {
            item.get("file_extension")
                .and_then(|v| v.as_str())
                .map(|s| s.trim_start_matches('.').to_ascii_lowercase())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| lowercase_extension(name))
        };
        let download_url = item
            .get("url")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let category = classify_doc_cloud_category(name, is_dir);

        out.push(DocCloudEntry {
            id: file_id.to_string(),
            source_id: source_id.to_string(),
            name: name.to_string(),
            path: file_id.to_string(),
            is_dir,
            size_bytes,
            modified_at,
            ext,
            category,
            download_url,
        });
    }
    out.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.cmp(&b.name)));
    Ok(out)
}

/// Parses Aliyun Drive `getDownloadUrl` JSON and returns the signed download URL.
pub fn parse_aliyun_download_url_json(raw_json: &str) -> Result<String, String> {
    let val: serde_json::Value =
        serde_json::from_str(raw_json).map_err(|e| format!("解析阿里云盘下载链接失败: {e}"))?;
    if let Some(code) = val.get("code").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
        let msg = val.get("message").and_then(|v| v.as_str()).unwrap_or(code);
        return Err(format!("获取阿里云盘下载链接失败（{code}）：{msg}"));
    }
    val.get("url")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| s.starts_with("https://") || s.starts_with("http://"))
        .map(str::to_string)
        .ok_or_else(|| "阿里云盘未返回有效的下载直链".to_string())
}

/// Parses Aliyun Drive `openFile/create` JSON -> `(file_id, upload_id, upload_url, rapid_upload)`.
pub fn parse_aliyun_create_upload_json(
    raw_json: &str,
) -> Result<(String, String, String, bool), String> {
    let val: serde_json::Value =
        serde_json::from_str(raw_json).map_err(|e| format!("解析阿里云盘上传初始化响应失败: {e}"))?;
    if let Some(code) = val.get("code").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
        let msg = val.get("message").and_then(|v| v.as_str()).unwrap_or(code);
        return Err(format!("阿里云盘创建上传任务失败（{code}）：{msg}"));
    }
    let file_id = val
        .get("file_id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let upload_id = val
        .get("upload_id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let rapid_upload = val
        .get("rapid_upload")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let upload_url = val
        .pointer("/part_info_list/0/upload_url")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if file_id.is_empty() {
        return Err("阿里云盘上传初始化未返回 file_id".to_string());
    }
    Ok((file_id, upload_id, upload_url, rapid_upload))
}

/// Builds Baidu Netdisk OpenAPI directory listing URL (`xpan/file?method=list`).
pub fn build_baidu_list_url(access_token: &str, dir_path: &str, limit: u32) -> String {
    let norm_dir = normalize_cloud_dir_path(dir_path);
    format!(
        "{BAIDU_XPAN_BASE}/file?method=list&dir={}&order=time&desc=1&start=0&limit={}&web=web&access_token={}",
        percent_encode_query_component(&norm_dir),
        limit.clamp(1, 1000),
        percent_encode_query_component(access_token.trim()),
    )
}

/// Builds Baidu Netdisk OpenAPI file metadata & dlink URL (`xpan/multimedia?method=filemetas`).
pub fn build_baidu_filemetas_url(access_token: &str, fs_id: u64) -> String {
    format!(
        "{BAIDU_XPAN_BASE}/multimedia?method=filemetas&fsids=%5B{fs_id}%5D&dlink=1&access_token={}",
        percent_encode_query_component(access_token.trim()),
    )
}

/// Builds Baidu Netdisk OpenAPI `precreate` form fields.
pub fn build_baidu_precreate_form(
    remote_path: &str,
    size_bytes: u64,
    block_md5_list: &[String],
) -> Vec<(String, String)> {
    let norm_path = normalize_cloud_dir_path(remote_path);
    let block_json = serde_json::to_string(block_md5_list).unwrap_or_else(|_| "[]".to_string());
    vec![
        ("path".to_string(), norm_path),
        ("size".to_string(), size_bytes.to_string()),
        ("isdir".to_string(), "0".to_string()),
        ("autoinit".to_string(), "1".to_string()),
        ("rtype".to_string(), "1".to_string()),
        ("block_list".to_string(), block_json),
    ]
}

/// Builds Baidu Netdisk OpenAPI `create` (commit) form fields.
pub fn build_baidu_create_form(
    remote_path: &str,
    size_bytes: u64,
    upload_id: &str,
    block_md5_list: &[String],
) -> Vec<(String, String)> {
    let norm_path = normalize_cloud_dir_path(remote_path);
    let block_json = serde_json::to_string(block_md5_list).unwrap_or_else(|_| "[]".to_string());
    vec![
        ("path".to_string(), norm_path),
        ("size".to_string(), size_bytes.to_string()),
        ("isdir".to_string(), "0".to_string()),
        ("rtype".to_string(), "1".to_string()),
        ("uploadid".to_string(), upload_id.trim().to_string()),
        ("block_list".to_string(), block_json),
    ]
}

/// Builds Baidu PCS superfile2 chunk upload URL.
pub fn build_baidu_chunk_upload_url(
    access_token: &str,
    remote_path: &str,
    upload_id: &str,
    part_seq: usize,
) -> String {
    let norm_path = normalize_cloud_dir_path(remote_path);
    format!(
        "{BAIDU_PCS_UPLOAD_BASE}?method=upload&type=tmpfile&path={}&uploadid={}&partseq={part_seq}&access_token={}",
        percent_encode_query_component(&norm_path),
        percent_encode_query_component(upload_id.trim()),
        percent_encode_query_component(access_token.trim()),
    )
}

/// Parses Baidu Netdisk OpenAPI `xpan/file?method=list` JSON into normalized `DocCloudEntry` items.
pub fn parse_baidu_file_list_json(
    source_id: &str,
    raw_json: &str,
) -> Result<Vec<DocCloudEntry>, String> {
    let val: serde_json::Value =
        serde_json::from_str(raw_json).map_err(|e| format!("解析百度网盘目录 JSON 失败: {e}"))?;
    let errno = val.get("errno").and_then(|v| v.as_i64()).unwrap_or(0);
    if errno != 0 {
        let errmsg = val
            .get("errmsg")
            .and_then(|v| v.as_str())
            .unwrap_or("请检查百度网盘 Access Token 与目录权限");
        return Err(format!("百度网盘接口返回错误（errno={errno}）：{errmsg}"));
    }
    let Some(list) = val.get("list").and_then(|v| v.as_array()) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::with_capacity(list.len());
    for item in list {
        let fs_id = item
            .get("fs_id")
            .and_then(|v| v.as_u64())
            .map(|n| n.to_string())
            .or_else(|| item.get("fs_id").and_then(|v| v.as_str()).map(str::to_string))
            .unwrap_or_default();
        let path = item.get("path").and_then(|v| v.as_str()).unwrap_or("").trim();
        let name = item
            .get("server_filename")
            .and_then(|v| v.as_str())
            .unwrap_or_else(|| path.rsplit('/').next().unwrap_or(""))
            .trim();
        if name.is_empty() || path.is_empty() {
            continue;
        }
        let is_dir = item.get("isdir").and_then(|v| v.as_i64()).unwrap_or(0) != 0;
        let size_bytes = item.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
        let modified_at = item
            .get("server_mtime")
            .and_then(|v| v.as_i64())
            .map(|ts| ts.to_string())
            .unwrap_or_default();
        let ext = if is_dir {
            String::new()
        } else {
            lowercase_extension(name)
        };
        let category = classify_doc_cloud_category(name, is_dir);

        out.push(DocCloudEntry {
            id: if fs_id.is_empty() {
                path.to_string()
            } else {
                fs_id
            },
            source_id: source_id.to_string(),
            name: name.to_string(),
            path: path.to_string(),
            is_dir,
            size_bytes,
            modified_at,
            ext,
            category,
            download_url: String::new(),
        });
    }
    out.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.cmp(&b.name)));
    Ok(out)
}

/// Extracts `dlink` from Baidu Netdisk `multimedia?method=filemetas` JSON.
pub fn parse_baidu_dlink_json(raw_json: &str) -> Result<String, String> {
    let val: serde_json::Value =
        serde_json::from_str(raw_json).map_err(|e| format!("解析百度网盘文件元数据失败: {e}"))?;
    let errno = val.get("errno").and_then(|v| v.as_i64()).unwrap_or(0);
    if errno != 0 {
        return Err(format!("获取百度网盘下载链接失败（errno={errno}）"));
    }
    val.pointer("/list/0/dlink")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| s.starts_with("https://") || s.starts_with("http://"))
        .map(str::to_string)
        .ok_or_else(|| "百度网盘未返回有效的 dlink 下载地址".to_string())
}

/// Extracts `uploadid` from Baidu Netdisk `file?method=precreate` JSON.
pub fn parse_baidu_precreate_upload_id_json(raw_json: &str) -> Result<String, String> {
    let val: serde_json::Value =
        serde_json::from_str(raw_json).map_err(|e| format!("解析百度网盘预上传响应失败: {e}"))?;
    let errno = val.get("errno").and_then(|v| v.as_i64()).unwrap_or(0);
    if errno != 0 {
        return Err(format!("百度网盘预上传失败（errno={errno}）"));
    }
    val.get("uploadid")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .ok_or_else(|| "百度网盘预上传未返回 uploadid".to_string())
}

/// Builds Aliyun Drive OpenAPI folder creation payload (`type: "folder"`).
pub fn build_aliyun_create_folder_payload(
    drive_id: &str,
    parent_file_id: &str,
    folder_name: &str,
) -> serde_json::Value {
    let parent = parent_file_id.trim();
    let parent_id = if parent.is_empty() || parent == "/" {
        "root"
    } else {
        parent
    };
    serde_json::json!({
        "drive_id": drive_id.trim(),
        "parent_file_id": parent_id,
        "name": folder_name.trim(),
        "type": "folder",
        "check_name_mode": "refuse",
    })
}

// =============================================================================
// Cloud OAuth 2.0 PKCE + Refresh Token + OneDrive Graph + /PinShot-DocVault/ Sync
// =============================================================================

pub const ONEDRIVE_GRAPH_BASE: &str = "https://graph.microsoft.com/v1.0/me/drive";
pub const DOC_VAULT_REMOTE_DIR: &str = "/PinShot-DocVault";
pub const DOC_VAULT_FOLDER_NAME: &str = "PinShot-DocVault";
pub const DOC_VAULT_MANIFEST_NAME: &str = "_pinshot_vault_manifest.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CloudOAuthProvider {
    AliyunDrive,
    BaiduNetdisk,
    OneDrive,
}

impl CloudOAuthProvider {
    pub fn from_str_or_kind(raw: &str, kind: MediaSourceKind) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "aliyun" | "aliyun_drive" | "alipan" => Some(Self::AliyunDrive),
            "baidu" | "baidu_netdisk" => Some(Self::BaiduNetdisk),
            "onedrive" | "onedrive_cloud" | "microsoft" => Some(Self::OneDrive),
            _ => match kind {
                MediaSourceKind::AliyunDrive => Some(Self::AliyunDrive),
                MediaSourceKind::BaiduNetdisk => Some(Self::BaiduNetdisk),
                MediaSourceKind::OneDrive => Some(Self::OneDrive),
                _ => None,
            },
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::AliyunDrive => "阿里云盘",
            Self::BaiduNetdisk => "百度网盘",
            Self::OneDrive => "OneDrive",
        }
    }

    pub fn token_endpoint(self) -> &'static str {
        match self {
            Self::AliyunDrive => "https://openapi.alipan.com/oauth/access_token",
            Self::BaiduNetdisk => "https://openapi.baidu.com/oauth/2.0/token",
            Self::OneDrive => "https://login.microsoftonline.com/common/oauth2/v2.0/token",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CloudOAuthTokenBundle {
    pub provider: String,
    pub access_token: String,
    pub refresh_token: String,
    pub token_type: String,
    pub expires_at_epoch_sec: u64,
    pub client_id: String,
    pub client_secret: String,
}

impl CloudOAuthTokenBundle {
    /// Returns true if the access token has expired (or will expire within 90 seconds).
    pub fn is_expired(&self, now_epoch_sec: u64) -> bool {
        if self.access_token.trim().is_empty() {
            return true;
        }
        if self.expires_at_epoch_sec == 0 {
            return false;
        }
        now_epoch_sec.saturating_add(90) >= self.expires_at_epoch_sec
    }
}

/// Generates an RFC 7636 OAuth 2.0 PKCE `(code_verifier, code_challenge_s256)` pair from seed entropy.
pub fn generate_pkce_verifier_and_challenge(seed_entropy: &[u8]) -> (String, String) {
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
    use sha2::{Digest, Sha256};

    let mut first = Sha256::new();
    first.update(b"PinShot-PKCE-v1:");
    first.update(seed_entropy);
    let d1 = first.finalize();

    let mut second = Sha256::new();
    second.update(d1);
    second.update(seed_entropy);
    let d2 = second.finalize();

    let mut raw_verifier = [0u8; 48];
    raw_verifier[..32].copy_from_slice(&d1);
    raw_verifier[32..48].copy_from_slice(&d2[..16]);
    let verifier = URL_SAFE_NO_PAD.encode(raw_verifier);

    let mut ch_hasher = Sha256::new();
    ch_hasher.update(verifier.as_bytes());
    let challenge = URL_SAFE_NO_PAD.encode(ch_hasher.finalize());
    (verifier, challenge)
}

/// Builds the browser authorization URL for Aliyun Drive / Baidu Netdisk / OneDrive OAuth 2.0 PKCE.
pub fn build_cloud_oauth_authorize_url(
    provider: CloudOAuthProvider,
    client_id: &str,
    redirect_uri: &str,
    state_nonce: &str,
    code_challenge: &str,
) -> Result<String, String> {
    let cid = client_id.trim();
    if cid.is_empty() {
        return Err(format!("请先填写{}开放平台应用 Client ID", provider.display_name()));
    }
    if cid.chars().any(char::is_control) {
        return Err("Client ID 包含非法字符".to_string());
    }
    let enc_cid = percent_encode_query_component(cid);
    let enc_redir = percent_encode_query_component(redirect_uri.trim());
    let enc_state = percent_encode_query_component(state_nonce.trim());
    let enc_chal = percent_encode_query_component(code_challenge.trim());

    let url = match provider {
        CloudOAuthProvider::AliyunDrive => format!(
            "https://openapi.alipan.com/oauth/authorize?client_id={enc_cid}&redirect_uri={enc_redir}&response_type=code&scope=user%3Abase%2Cfile%3Aall%3Aread%2Cfile%3Aall%3Awrite&state={enc_state}&code_challenge={enc_chal}&code_challenge_method=S256"
        ),
        CloudOAuthProvider::BaiduNetdisk => format!(
            "https://openapi.baidu.com/oauth/2.0/authorize?response_type=code&client_id={enc_cid}&redirect_uri={enc_redir}&scope=basic%2Cnetdisk&display=page&state={enc_state}&code_challenge={enc_chal}&code_challenge_method=S256"
        ),
        CloudOAuthProvider::OneDrive => format!(
            "https://login.microsoftonline.com/common/oauth2/v2.0/authorize?client_id={enc_cid}&response_type=code&redirect_uri={enc_redir}&response_mode=query&scope=Files.ReadWrite%20offline_access%20User.Read&state={enc_state}&code_challenge={enc_chal}&code_challenge_method=S256"
        ),
    };
    Ok(url)
}

/// Parses the HTTP request target line from the loopback OAuth callback (`GET /oauth/callback?code=...&state=... HTTP/1.1`).
pub fn parse_oauth_loopback_request_line(
    request_head: &str,
    expected_state: &str,
) -> Result<String, String> {
    let first_line = request_head.lines().next().unwrap_or("").trim();
    let target = first_line
        .split_whitespace()
        .nth(1)
        .ok_or_else(|| "无效的本地回调请求格式".to_string())?;
    let query = target.split_once('?').map(|(_, q)| q).unwrap_or("");
    let mut code_val = String::new();
    let mut state_val = String::new();
    let mut err_val = String::new();
    let mut err_desc = String::new();

    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        let decoded_v = percent_decode_utf8(&v.replace('+', " "));
        match k {
            "code" => code_val = decoded_v,
            "state" => state_val = decoded_v,
            "error" => err_val = decoded_v,
            "error_description" => err_desc = decoded_v,
            _ => {}
        }
    }

    if !err_val.is_empty() {
        let detail = if err_desc.is_empty() {
            err_val
        } else {
            format!("{err_val} ({err_desc})")
        };
        return Err(format!("网盘授权未获通过：{detail}"));
    }
    if state_val != expected_state {
        return Err("网盘授权回调状态校验不匹配，已拒绝本次会话".to_string());
    }
    if code_val.trim().is_empty() {
        return Err("网盘授权回调未返回有效的授权码".to_string());
    }
    Ok(code_val.trim().to_string())
}

/// Builds form/JSON parameters for exchanging an OAuth authorization `code` for tokens.
pub fn build_oauth_code_exchange_params(
    provider: CloudOAuthProvider,
    client_id: &str,
    client_secret: &str,
    code: &str,
    redirect_uri: &str,
    code_verifier: &str,
) -> Vec<(String, String)> {
    let mut params = vec![
        ("grant_type".to_string(), "authorization_code".to_string()),
        ("client_id".to_string(), client_id.trim().to_string()),
        ("code".to_string(), code.trim().to_string()),
        ("redirect_uri".to_string(), redirect_uri.trim().to_string()),
        ("code_verifier".to_string(), code_verifier.trim().to_string()),
    ];
    if !client_secret.trim().is_empty() {
        params.push(("client_secret".to_string(), client_secret.trim().to_string()));
    } else if provider == CloudOAuthProvider::BaiduNetdisk {
        params.push(("client_secret".to_string(), String::new()));
    }
    params
}

/// Builds form/JSON parameters for refreshing an expired OAuth access token via `refresh_token`.
pub fn build_oauth_refresh_token_params(
    client_id: &str,
    client_secret: &str,
    refresh_token: &str,
) -> Vec<(String, String)> {
    let mut params = vec![
        ("grant_type".to_string(), "refresh_token".to_string()),
        ("refresh_token".to_string(), refresh_token.trim().to_string()),
    ];
    if !client_id.trim().is_empty() {
        params.push(("client_id".to_string(), client_id.trim().to_string()));
    }
    if !client_secret.trim().is_empty() {
        params.push(("client_secret".to_string(), client_secret.trim().to_string()));
    }
    params
}

/// Parses token endpoint JSON from Aliyun Drive / Baidu Netdisk / OneDrive into `CloudOAuthTokenBundle`.
pub fn parse_oauth_token_response_json(
    provider: CloudOAuthProvider,
    raw_json: &str,
    now_epoch_sec: u64,
    fallback_refresh_token: &str,
    client_id: &str,
    client_secret: &str,
) -> Result<CloudOAuthTokenBundle, String> {
    let val: serde_json::Value = serde_json::from_str(raw_json)
        .map_err(|e| format!("解析{}令牌响应失败: {e}", provider.display_name()))?;
    if let Some(err) = val
        .get("error")
        .or_else(|| val.get("code"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
    {
        let desc = val
            .get("error_description")
            .or_else(|| val.get("message"))
            .and_then(|v| v.as_str())
            .unwrap_or(err);
        return Err(format!("{}令牌换取失败（{err}）：{desc}", provider.display_name()));
    }

    let access_token = val
        .get("access_token")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("{}未返回有效的 access_token", provider.display_name()))?
        .to_string();

    let refresh_token = val
        .get("refresh_token")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| fallback_refresh_token.trim())
        .to_string();

    let expires_in = val
        .get("expires_in")
        .and_then(|v| {
            v.as_u64()
                .or_else(|| v.as_str().and_then(|s| s.parse::<u64>().ok()))
        })
        .unwrap_or(7200)
        .clamp(60, 86_400 * 90);

    let token_type = val
        .get("token_type")
        .and_then(|v| v.as_str())
        .unwrap_or("Bearer")
        .to_string();

    let provider_tag = match provider {
        CloudOAuthProvider::AliyunDrive => "aliyun_drive",
        CloudOAuthProvider::BaiduNetdisk => "baidu_netdisk",
        CloudOAuthProvider::OneDrive => "onedrive",
    };

    Ok(CloudOAuthTokenBundle {
        provider: provider_tag.to_string(),
        access_token,
        refresh_token,
        token_type,
        expires_at_epoch_sec: now_epoch_sec.saturating_add(expires_in),
        client_id: client_id.trim().to_string(),
        client_secret: client_secret.trim().to_string(),
    })
}

/// Builds Microsoft Graph OneDrive directory children URL for a normalized POSIX path (`/` or `/Docs`).
pub fn build_onedrive_children_url(dir_path: &str) -> String {
    let norm = normalize_cloud_dir_path(dir_path);
    if norm == "/" {
        format!("{ONEDRIVE_GRAPH_BASE}/root/children?$top=200")
    } else {
        let encoded = norm
            .split('/')
            .filter(|s| !s.is_empty())
            .map(percent_encode_query_component)
            .collect::<Vec<_>>()
            .join("/");
        format!("{ONEDRIVE_GRAPH_BASE}/root:/{encoded}:/children?$top=200")
    }
}

/// Builds Microsoft Graph OneDrive direct content PUT upload URL for `(remote_dir, file_name)`.
pub fn build_onedrive_upload_url(remote_dir: &str, file_name: &str) -> String {
    let norm = normalize_cloud_dir_path(remote_dir);
    let combined = if norm == "/" {
        format!("/{}", file_name.trim_matches('/'))
    } else {
        format!("{norm}/{}", file_name.trim_matches('/'))
    };
    let encoded = combined
        .split('/')
        .filter(|s| !s.is_empty())
        .map(percent_encode_query_component)
        .collect::<Vec<_>>()
        .join("/");
    format!("{ONEDRIVE_GRAPH_BASE}/root:/{encoded}:/content")
}

/// Builds Microsoft Graph OneDrive download URL for an item ID or path.
pub fn build_onedrive_download_url(item_id_or_path: &str) -> String {
    let trimmed = item_id_or_path.trim();
    if trimmed.starts_with('/') {
        let encoded = normalize_cloud_dir_path(trimmed)
            .split('/')
            .filter(|s| !s.is_empty())
            .map(percent_encode_query_component)
            .collect::<Vec<_>>()
            .join("/");
        format!("{ONEDRIVE_GRAPH_BASE}/root:/{encoded}:/content")
    } else {
        format!(
            "{ONEDRIVE_GRAPH_BASE}/items/{}/content",
            percent_encode_query_component(trimmed)
        )
    }
}

/// Parses Microsoft Graph OneDrive `/children` JSON into normalized `DocCloudEntry` items.
pub fn parse_onedrive_file_list_json(
    source_id: &str,
    parent_dir: &str,
    raw_json: &str,
) -> Result<Vec<DocCloudEntry>, String> {
    let val: serde_json::Value = serde_json::from_str(raw_json)
        .map_err(|e| format!("解析 OneDrive 目录列表 JSON 失败: {e}"))?;
    if let Some(err_obj) = val.get("error") {
        let msg = err_obj
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("OneDrive 接口访问失败");
        return Err(format!("OneDrive 接口返回错误：{msg}"));
    }
    let Some(items) = val.get("value").and_then(|v| v.as_array()) else {
        return Ok(Vec::new());
    };
    let norm_parent = normalize_cloud_dir_path(parent_dir);
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let id = item.get("id").and_then(|v| v.as_str()).unwrap_or("").trim();
        let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
        if id.is_empty() || name.is_empty() {
            continue;
        }
        let is_dir = item.get("folder").is_some();
        let size_bytes = item.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
        let modified_at = item
            .get("lastModifiedDateTime")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let full_path = if norm_parent == "/" {
            format!("/{name}")
        } else {
            format!("{norm_parent}/{name}")
        };
        let ext = if is_dir {
            String::new()
        } else {
            lowercase_extension(name)
        };
        let download_url = item
            .get("@microsoft.graph.downloadUrl")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let category = classify_doc_cloud_category(name, is_dir);
        out.push(DocCloudEntry {
            id: id.to_string(),
            source_id: source_id.to_string(),
            name: name.to_string(),
            path: if is_dir { full_path } else { id.to_string() },
            is_dir,
            size_bytes,
            modified_at,
            ext,
            category,
            download_url,
        });
    }
    out.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.cmp(&b.name)));
    Ok(out)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct DocVaultSyncFileMeta {
    pub name: String,
    pub remote_id_or_path: String,
    pub size_bytes: u64,
    pub modified_epoch_sec: u64,
    pub sha1: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct DocVaultManifest {
    pub version: u32,
    pub updated_at_epoch_sec: u64,
    pub entries: std::collections::BTreeMap<String, DocVaultSyncFileMeta>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DocVaultSyncOp {
    UploadLocalToRemote {
        name: String,
        is_conflict_lww: bool,
    },
    DownloadRemoteToLocal {
        name: String,
        remote_id_or_path: String,
        is_conflict_lww: bool,
    },
    SkipAlreadySynced {
        name: String,
    },
}

/// Parses common timestamp strings (Unix epoch seconds, ISO-8601 `2026-08-01T10:20:30Z`,
/// or Basic HTTP date components) into approximate epoch seconds for Last-Write-Wins comparison.
pub fn parse_cloud_modified_epoch_sec(raw: &str) -> u64 {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return 0;
    }
    if let Ok(sec) = trimmed.parse::<u64>() {
        return if sec > 10_000_000_000 { sec / 1000 } else { sec };
    }
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(trimmed) {
        return dt.timestamp().max(0) as u64;
    }
    if let Ok(dt) = chrono::DateTime::parse_from_rfc2822(trimmed) {
        return dt.timestamp().max(0) as u64;
    }
    0
}

/// Computes a deterministic Last-Write-Wins (LWW) bidirectional sync plan between a local
/// scanned/converted document folder and `/PinShot-DocVault/` on a remote cloud drive.
pub fn plan_doc_vault_bidirectional_sync(
    local_files: &[DocVaultSyncFileMeta],
    remote_files: &[DocVaultSyncFileMeta],
    prev_manifest: Option<&DocVaultManifest>,
) -> Vec<DocVaultSyncOp> {
    let mut local_map: std::collections::BTreeMap<String, &DocVaultSyncFileMeta> =
        std::collections::BTreeMap::new();
    for lf in local_files {
        let name = lf.name.trim();
        if name.is_empty() || name == DOC_VAULT_MANIFEST_NAME || name.starts_with('.') {
            continue;
        }
        local_map.insert(name.to_string(), lf);
    }

    let mut remote_map: std::collections::BTreeMap<String, &DocVaultSyncFileMeta> =
        std::collections::BTreeMap::new();
    for rf in remote_files {
        let name = rf.name.trim();
        if name.is_empty() || name == DOC_VAULT_MANIFEST_NAME || name.starts_with('.') {
            continue;
        }
        remote_map.insert(name.to_string(), rf);
    }

    let mut all_names: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    all_names.extend(local_map.keys().cloned());
    all_names.extend(remote_map.keys().cloned());

    let mut ops = Vec::with_capacity(all_names.len());

    for name in all_names {
        match (local_map.get(&name).copied(), remote_map.get(&name).copied()) {
            (Some(_lf), None) => {
                ops.push(DocVaultSyncOp::UploadLocalToRemote {
                    name,
                    is_conflict_lww: false,
                });
            }
            (None, Some(rf)) => {
                ops.push(DocVaultSyncOp::DownloadRemoteToLocal {
                    name,
                    remote_id_or_path: rf.remote_id_or_path.clone(),
                    is_conflict_lww: false,
                });
            }
            (Some(lf), Some(rf)) => {
                let same_sha = !lf.sha1.is_empty() && !rf.sha1.is_empty() && lf.sha1 == rf.sha1;
                let prev_rec = prev_manifest.and_then(|m| m.entries.get(&name));
                let unchanged_since_manifest = prev_rec.is_some_and(|pr| {
                    pr.size_bytes == lf.size_bytes
                        && pr.size_bytes == rf.size_bytes
                        && (pr.sha1.is_empty() || lf.sha1.is_empty() || pr.sha1 == lf.sha1)
                        && lf.modified_epoch_sec.abs_diff(rf.modified_epoch_sec) <= 3
                });
                let close_time_same_size = lf.size_bytes == rf.size_bytes
                    && (rf.modified_epoch_sec == 0
                        || lf.modified_epoch_sec.abs_diff(rf.modified_epoch_sec) <= 3);

                if same_sha || unchanged_since_manifest || close_time_same_size {
                    ops.push(DocVaultSyncOp::SkipAlreadySynced { name });
                } else if lf.modified_epoch_sec >= rf.modified_epoch_sec {
                    ops.push(DocVaultSyncOp::UploadLocalToRemote {
                        name,
                        is_conflict_lww: true,
                    });
                } else {
                    ops.push(DocVaultSyncOp::DownloadRemoteToLocal {
                        name,
                        remote_id_or_path: rf.remote_id_or_path.clone(),
                        is_conflict_lww: true,
                    });
                }
            }
            (None, None) => {}
        }
    }

    ops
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

    #[test]
    fn canonical_presets_and_serde_include_baidu_and_quark_drives() {
        let presets = canonical_media_source_presets();
        assert!(presets.iter().any(|p| p.kind == MediaSourceKind::BaiduNetdisk));
        assert!(presets.iter().any(|p| p.kind == MediaSourceKind::QuarkDrive));
        assert_eq!(
            serde_json::to_string(&MediaSourceKind::BaiduNetdisk).unwrap(),
            "\"baidu_netdisk\""
        );
        assert_eq!(
            serde_json::to_string(&MediaSourceKind::QuarkDrive).unwrap(),
            "\"quark_drive\""
        );
    }

    #[test]
    fn aliyun_and_baidu_openapi_payload_builders_and_parsers_work() {
        let ali_list_req = build_aliyun_list_payload("drv_123", "/", 50, None);
        assert_eq!(ali_list_req["drive_id"], "drv_123");
        assert_eq!(ali_list_req["parent_file_id"], "root");

        let ali_drive_json = r#"{"default_drive_id":"drv_9988"}"#;
        assert_eq!(parse_aliyun_drive_info_json(ali_drive_json).unwrap(), "drv_9988");

        let ali_list_json = r#"{
          "items": [
            {"file_id":"f2","name":"2026合同.pdf","type":"file","size":40960,"updated_at":"2026-08-01T10:00:00Z","file_extension":"pdf"},
            {"file_id":"d1","name":"发票归档","type":"folder","size":0,"updated_at":"2026-08-02T12:00:00Z"}
          ]
        }"#;
        let ali_entries = parse_aliyun_file_list_json("src_ali", ali_list_json).unwrap();
        assert_eq!(ali_entries.len(), 2);
        assert!(ali_entries[0].is_dir);
        assert_eq!(ali_entries[0].name, "发票归档");
        assert_eq!(ali_entries[1].category, "pdf");
        assert_eq!(ali_entries[1].size_bytes, 40960);

        let ali_dl = parse_aliyun_download_url_json(r#"{"url":"https://cdn.alipan.com/dl/file.pdf"}"#).unwrap();
        assert_eq!(ali_dl, "https://cdn.alipan.com/dl/file.pdf");

        let ali_up = build_aliyun_create_upload_payload("drv_1", "root", "scan.pdf", 1234, None);
        assert_eq!(ali_up["name"], "scan.pdf");
        let (fid, uid, uurl, rapid) = parse_aliyun_create_upload_json(
            r#"{"file_id":"f99","upload_id":"u88","rapid_upload":false,"part_info_list":[{"part_number":1,"upload_url":"https://oss.alipan.com/put"}]}"#,
        )
        .unwrap();
        assert_eq!(fid, "f99");
        assert_eq!(uid, "u88");
        assert_eq!(uurl, "https://oss.alipan.com/put");
        assert!(!rapid);

        let bd_url = build_baidu_list_url("tok_abc", "/apps/pinshot/合同", 100);
        assert!(bd_url.contains("method=list"));
        assert!(bd_url.contains("access_token=tok_abc"));

        let bd_list_json = r#"{
          "errno": 0,
          "list": [
            {"fs_id": 1001, "path": "/apps/pinshot/报销表.xlsx", "server_filename": "报销表.xlsx", "isdir": 0, "size": 8192, "server_mtime": 1700000000},
            {"fs_id": 1002, "path": "/apps/pinshot/扫描件", "server_filename": "扫描件", "isdir": 1, "size": 0, "server_mtime": 1700000001}
          ]
        }"#;
        let bd_entries = parse_baidu_file_list_json("src_bd", bd_list_json).unwrap();
        assert_eq!(bd_entries.len(), 2);
        assert!(bd_entries[0].is_dir);
        assert_eq!(bd_entries[0].name, "扫描件");
        assert_eq!(bd_entries[1].id, "1001");
        assert_eq!(bd_entries[1].category, "excel");

        assert!(parse_baidu_file_list_json("src_bd", r#"{"errno":-6,"errmsg":"invalid token"}"#).is_err());
        let dlink = parse_baidu_dlink_json(r#"{"errno":0,"list":[{"dlink":"https://d.pcs.baidu.com/file/abc"}]}"#).unwrap();
        assert_eq!(dlink, "https://d.pcs.baidu.com/file/abc");

        let pre_form = build_baidu_precreate_form("/apps/pinshot/a.pdf", 2048, &["abcdef".into()]);
        assert!(pre_form.iter().any(|(k, v)| k == "autoinit" && v == "1"));
        assert_eq!(
            parse_baidu_precreate_upload_id_json(r#"{"errno":0,"uploadid":"P1-xyz"}"#).unwrap(),
            "P1-xyz"
        );
    }

    #[test]
    fn cloud_oauth_pkce_token_refresh_onedrive_and_doc_vault_sync_plan_work() {
        let (verifier, challenge) = generate_pkce_verifier_and_challenge(b"entropy-seed-2026");
        assert!(verifier.len() >= 43 && verifier.len() <= 128);
        assert!(!challenge.is_empty() && verifier != challenge);

        let auth_url = build_cloud_oauth_authorize_url(
            CloudOAuthProvider::AliyunDrive,
            "cli_9988",
            "http://127.0.0.1:54321/oauth/callback",
            "st_nonce_1",
            &challenge,
        )
        .unwrap();
        assert!(auth_url.starts_with("https://openapi.alipan.com/oauth/authorize?"));
        assert!(auth_url.contains("code_challenge_method=S256"));

        let req_head = "GET /oauth/callback?code=auth_code_777&state=st_nonce_1 HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n";
        assert_eq!(
            parse_oauth_loopback_request_line(req_head, "st_nonce_1").unwrap(),
            "auth_code_777"
        );
        assert!(parse_oauth_loopback_request_line(req_head, "wrong_state").is_err());

        let bundle = parse_oauth_token_response_json(
            CloudOAuthProvider::OneDrive,
            r#"{"access_token":"acc_1","refresh_token":"ref_1","expires_in":3600,"token_type":"Bearer"}"#,
            1_700_000_000,
            "",
            "cid_od",
            "",
        )
        .unwrap();
        assert_eq!(bundle.access_token, "acc_1");
        assert_eq!(bundle.refresh_token, "ref_1");
        assert!(!bundle.is_expired(1_700_003_000));
        assert!(bundle.is_expired(1_700_003_550));

        let od_entries = parse_onedrive_file_list_json(
            "src_od",
            "/PinShot-DocVault",
            r#"{"value":[
                {"id":"od_d1","name":"归档","folder":{"childCount":2},"size":0,"lastModifiedDateTime":"2026-08-01T10:00:00Z"},
                {"id":"od_f1","name":"合同.pdf","size":12345,"lastModifiedDateTime":"2026-08-01T11:00:00Z"}
            ]}"#,
        )
        .unwrap();
        assert_eq!(od_entries.len(), 2);
        assert!(od_entries[0].is_dir);
        assert_eq!(od_entries[1].id, "od_f1");
        assert_eq!(od_entries[1].category, "pdf");

        let local = vec![
            DocVaultSyncFileMeta {
                name: "local_only.pdf".into(),
                remote_id_or_path: String::new(),
                size_bytes: 1024,
                modified_epoch_sec: 1000,
                sha1: "aaa".into(),
            },
            DocVaultSyncFileMeta {
                name: "same.docx".into(),
                remote_id_or_path: String::new(),
                size_bytes: 2048,
                modified_epoch_sec: 2000,
                sha1: "bbb".into(),
            },
            DocVaultSyncFileMeta {
                name: "conflict.xlsx".into(),
                remote_id_or_path: String::new(),
                size_bytes: 4096,
                modified_epoch_sec: 5000,
                sha1: "ccc_new".into(),
            },
        ];
        let remote = vec![
            DocVaultSyncFileMeta {
                name: "remote_only.pptx".into(),
                remote_id_or_path: "rem_1".into(),
                size_bytes: 3000,
                modified_epoch_sec: 1500,
                sha1: "ddd".into(),
            },
            DocVaultSyncFileMeta {
                name: "same.docx".into(),
                remote_id_or_path: "rem_2".into(),
                size_bytes: 2048,
                modified_epoch_sec: 2001,
                sha1: "bbb".into(),
            },
            DocVaultSyncFileMeta {
                name: "conflict.xlsx".into(),
                remote_id_or_path: "rem_3".into(),
                size_bytes: 3500,
                modified_epoch_sec: 4000,
                sha1: "ccc_old".into(),
            },
        ];
        let plan = plan_doc_vault_bidirectional_sync(&local, &remote, None);
        assert_eq!(plan.len(), 4);
        assert!(plan.contains(&DocVaultSyncOp::UploadLocalToRemote {
            name: "local_only.pdf".into(),
            is_conflict_lww: false,
        }));
        assert!(plan.contains(&DocVaultSyncOp::DownloadRemoteToLocal {
            name: "remote_only.pptx".into(),
            remote_id_or_path: "rem_1".into(),
            is_conflict_lww: false,
        }));
        assert!(plan.contains(&DocVaultSyncOp::SkipAlreadySynced {
            name: "same.docx".into(),
        }));
        assert!(plan.contains(&DocVaultSyncOp::UploadLocalToRemote {
            name: "conflict.xlsx".into(),
            is_conflict_lww: true,
        }));
    }
}
