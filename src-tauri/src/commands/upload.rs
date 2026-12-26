use crate::commands::capture::{
    clamp_rect_to_bounds, decode_binary_image_payload, extract_raw_ipc_bytes,
    parse_framed_binary_payload, spawn_post_capture_housekeeping,
};
use crate::state::AppState;
use crate::windows;
use base64::Engine as _;
use pinshot_core::share_page::{
    sanitize_share_folder_slug, sanitize_share_short_id, OfficialCloudShareResult,
    OfficialCloudShareStats, OfficialCloudShareUploadOptions,
};
use pinshot_core::{
    build_public_asset_url, build_webdav_mkcol_urls, build_webdav_put_url,
    clamp_clipboard_max_items, extract_json_dot_path, format_export_file_name,
    format_uploaded_link, is_safe_http_url, normalize_object_key, render_beautified_rgba,
    render_branded_share_html, sha256_hex, sign_s3_put_request, upsert_clipboard_entry,
    BeautifyConfig, CaptureHistoryKind, ClipboardEntry, ClipboardItemKind, CloudNasSyncReport,
    ImageExportFormat, ImageUploadConfig, ImageUploadProvider, ImageUploadResult, ProFeatureKey,
    RectArea, S3SigV4Input, SharePageOptions, UploadLinkFormat, APP_VERSION,
};
use pinshot_platform::{
    copy_text_to_clipboard, crop_rgba, decode_image_file, encode_rgba_image, now_epoch_ms,
    RgbaFrame,
};
use reqwest::header::{HeaderName, HeaderValue};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

const MAX_CLOUD_VIDEO_UPLOAD_BYTES: u64 = 512 * 1024 * 1024;
const MAX_OFFICIAL_SHARE_UPLOAD_BYTES: usize = 20 * 1024 * 1024;
const MAX_STORED_SHARE_TOKENS: usize = 500;
const MAX_MANIFEST_KEYS: usize = 5000;
const SYNC_BATCH_MAX_IMAGES: usize = 30;
const SYNC_BATCH_MAX_VIDEOS: usize = 10;

static CLIPBOARD_SYNC_IN_FLIGHT: AtomicBool = AtomicBool::new(false);

struct AtomicFlagResetGuard(&'static AtomicBool);

impl Drop for AtomicFlagResetGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct BinaryUploadMeta {
    pixel_format: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    beautify: Option<BeautifyConfig>,
}

fn link_format_str(format: UploadLinkFormat) -> &'static str {
    match format {
        UploadLinkFormat::Markdown => "markdown",
        UploadLinkFormat::Html => "html",
        UploadLinkFormat::Url => "url",
    }
}

fn format_ext_and_mime(format: ImageExportFormat) -> (&'static str, &'static str) {
    match format {
        ImageExportFormat::Png => ("png", "image/png"),
        ImageExportFormat::Jpeg => ("jpg", "image/jpeg"),
        ImageExportFormat::Webp => ("webp", "image/webp"),
    }
}

fn join_remote_prefix(base_prefix: &str, sub_prefix: &str) -> String {
    let base = base_prefix.trim().trim_matches(['/', '\\']);
    let sub = sub_prefix.trim().trim_matches(['/', '\\']);
    match (base.is_empty(), sub.is_empty()) {
        (true, true) => String::new(),
        (false, true) => base.to_string(),
        (true, false) => sub.to_string(),
        (false, false) => format!("{base}/{sub}"),
    }
}

const MAX_REMOTE_SYNC_PAYLOAD_BYTES: usize = 32 * 1024 * 1024;

async fn read_bounded_bytes(
    mut resp: reqwest::Response,
    max_bytes: usize,
) -> Result<Vec<u8>, String> {
    if let Some(cl) = resp.content_length() {
        if cl > max_bytes as u64 {
            return Err("远端响应体积超过 32 MB 安全上限".to_string());
        }
    }
    let mut out = Vec::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("读取远端响应体失败: {e}"))?
    {
        if out.len().saturating_add(chunk.len()) > max_bytes {
            return Err("远端响应体积超过 32 MB 安全上限".to_string());
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

fn sanitize_sync_entry_id(raw: &str) -> String {
    let clean: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        .take(64)
        .collect();
    if clean.is_empty() {
        format!("cb_{}", uuid::Uuid::new_v4().simple())
    } else {
        clean
    }
}

fn build_upload_client(timeout_secs: u64) -> Result<reqwest::Client, String> {
    let same_origin_policy = reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 5 {
            return attempt.stop();
        }
        let next = attempt.url();
        if !matches!(next.scheme(), "http" | "https") {
            return attempt.stop();
        }
        if let Some(prev) = attempt.previous().last() {
            let same_origin = prev.scheme() == next.scheme()
                && prev.host_str() == next.host_str()
                && prev.port_or_known_default() == next.port_or_known_default();
            if !same_origin {
                return attempt.stop();
            }
        }
        attempt.follow()
    });
    reqwest::Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .redirect(same_origin_policy)
        .user_agent(format!("PinShot-Desktop/{APP_VERSION}"))
        .build()
        .map_err(|e| format!("初始化上传网络客户端失败: {e}"))
}

fn validate_custom_header_name(raw: &str) -> Result<HeaderName, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(reqwest::header::AUTHORIZATION);
    }
    HeaderName::from_bytes(trimmed.as_bytes()).map_err(|_| {
        "自定义鉴权请求头名称格式无效，请仅使用英文字母、数字和连字符（如 Authorization 或 X-API-Key）"
            .to_string()
    })
}

fn validate_custom_header_value(raw: &str) -> Result<HeaderValue, String> {
    HeaderValue::from_str(raw.trim())
        .map_err(|_| "云存储/图床鉴权密钥包含无效控制字符或换行，请重新输入".to_string())
}

async fn ensure_webdav_collections(
    client: &reqwest::Client,
    endpoint: &str,
    effective_prefix: &str,
    file_name: &str,
    user: &str,
    secret: &str,
) {
    let Ok(mkcol_method) = reqwest::Method::from_bytes(b"MKCOL") else {
        return;
    };
    let Ok(urls) = build_webdav_mkcol_urls(endpoint, effective_prefix, file_name) else {
        return;
    };
    for url in urls {
        let mut req = client.request(mkcol_method.clone(), url);
        if !user.is_empty() {
            let pass = if secret.is_empty() {
                None
            } else {
                Some(secret)
            };
            req = req.basic_auth(user, pass);
        }
        // Ignore 201 Created / 204 / 301 / 405 Method Not Allowed (already exists)
        let _ = req.send().await;
    }
}

async fn put_bytes_to_remote(
    client: &reqwest::Client,
    cfg: &ImageUploadConfig,
    secret: &str,
    sub_prefix: &str,
    file_name: &str,
    mime: &str,
    bytes: Vec<u8>,
) -> Result<String, String> {
    const LARGE_WEBDAV_THRESHOLD_BYTES: usize = 8 * 1024 * 1024;
    const MAX_CUSTOM_HTTP_RESP_BYTES: usize = 1024 * 1024;

    let endpoint = cfg.endpoint.trim();
    if !is_safe_http_url(endpoint) {
        return Err("云盘 / NAS 服务地址必须以 https:// 或 http:// 开头".to_string());
    }
    let effective_prefix = join_remote_prefix(&cfg.path_prefix, sub_prefix);

    match cfg.provider {
        ImageUploadProvider::Webdav => {
            let object_key = normalize_object_key(&effective_prefix, file_name);
            let put_url = build_webdav_put_url(endpoint, &effective_prefix, file_name)?;
            let user = cfg.access_key_or_user.trim();
            let pass = if secret.is_empty() {
                None
            } else {
                Some(secret)
            };

            let send_put = |target_url: String, payload: Vec<u8>| {
                let mut req = client
                    .put(target_url)
                    .header(reqwest::header::CONTENT_TYPE, mime)
                    .body(payload);
                if !user.is_empty() {
                    req = req.basic_auth(user, pass);
                }
                req.send()
            };

            let final_status = if bytes.len() > LARGE_WEBDAV_THRESHOLD_BYTES {
                // Ensure parent WebDAV collections before sending large (>8 MB) payloads so we move
                // `bytes` once into the HTTP body without doubling up to 512 MB in RAM.
                ensure_webdav_collections(
                    client,
                    endpoint,
                    &effective_prefix,
                    file_name,
                    user,
                    secret,
                )
                .await;
                let resp = send_put(put_url.clone(), bytes)
                    .await
                    .map_err(|e| format!("连接 WebDAV 服务失败，请检查网络与地址 ({e})"))?;
                resp.status()
            } else {
                let resp = send_put(put_url.clone(), bytes.clone())
                    .await
                    .map_err(|e| format!("连接 WebDAV 服务失败，请检查网络与地址 ({e})"))?;
                let status = resp.status();
                if status == reqwest::StatusCode::CONFLICT
                    || status == reqwest::StatusCode::NOT_FOUND
                {
                    ensure_webdav_collections(
                        client,
                        endpoint,
                        &effective_prefix,
                        file_name,
                        user,
                        secret,
                    )
                    .await;
                    let retry_resp = send_put(put_url.clone(), bytes)
                        .await
                        .map_err(|e| format!("自动建目录后重试 WebDAV 上传失败 ({e})"))?;
                    retry_resp.status()
                } else {
                    status
                }
            };

            if !final_status.is_success() {
                return Err(format!(
                    "WebDAV 上传失败（HTTP {final_status}），请检查目录权限与账号密码"
                ));
            }
            Ok(build_public_asset_url(
                &cfg.public_base_url,
                &put_url,
                &object_key,
            ))
        }
        ImageUploadProvider::S3Compatible => {
            let object_key = normalize_object_key(&effective_prefix, file_name);
            let payload_hash = sha256_hex(&bytes);
            let amz_date = chrono::Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
            let signed = sign_s3_put_request(&S3SigV4Input {
                method: "PUT",
                endpoint,
                bucket: &cfg.bucket,
                object_key: &object_key,
                region: &cfg.region,
                access_key: &cfg.access_key_or_user,
                secret_key: secret,
                content_type: mime,
                payload_sha256_hex: &payload_hash,
                amz_date: &amz_date,
                path_style: cfg.path_style,
            })?;
            let resp = client
                .put(signed.url.clone())
                .header(
                    reqwest::header::AUTHORIZATION,
                    signed.authorization.as_str(),
                )
                .header("x-amz-date", signed.amz_date.as_str())
                .header("x-amz-content-sha256", signed.payload_hash.as_str())
                .header(reqwest::header::CONTENT_TYPE, mime)
                .body(bytes)
                .send()
                .await
                .map_err(|e| format!("连接对象存储服务失败，请检查网络与服务地址 ({e})"))?;
            let status = resp.status();
            if !status.is_success() {
                return Err(format!(
                    "对象存储上传失败（HTTP {status}），请检查存储桶、区域与访问密钥"
                ));
            }
            Ok(build_public_asset_url(
                &cfg.public_base_url,
                &signed.url,
                &object_key,
            ))
        }
        ImageUploadProvider::CustomHttp => {
            let form_field = if cfg.custom_form_field.trim().is_empty() {
                "file".to_string()
            } else {
                cfg.custom_form_field.trim().to_string()
            };
            let part = reqwest::multipart::Part::bytes(bytes)
                .file_name(file_name.to_string())
                .mime_str(mime)
                .map_err(|e| format!("构建上传表单失败: {e}"))?;
            let form = reqwest::multipart::Form::new().part(form_field, part);
            let mut req = client.post(endpoint).multipart(form);
            if !secret.is_empty() {
                let header_name = validate_custom_header_name(&cfg.custom_header_name)?;
                let header_val = validate_custom_header_value(secret)?;
                req = req.header(header_name, header_val);
            }
            let mut resp = req
                .send()
                .await
                .map_err(|e| format!("连接自定义图床服务失败，请检查网络与接口地址 ({e})"))?;
            let status = resp.status();
            let mut resp_buf = Vec::new();
            while let Ok(Some(chunk)) = resp.chunk().await {
                if resp_buf.len().saturating_add(chunk.len()) > MAX_CUSTOM_HTTP_RESP_BYTES {
                    let remain = MAX_CUSTOM_HTTP_RESP_BYTES.saturating_sub(resp_buf.len());
                    resp_buf.extend_from_slice(&chunk[..remain]);
                    break;
                }
                resp_buf.extend_from_slice(&chunk);
            }
            let resp_text = String::from_utf8_lossy(&resp_buf);
            if !status.is_success() {
                return Err(format!(
                    "自定义图床上传失败（HTTP {status}），请检查接口参数与鉴权密钥"
                ));
            }
            serde_json::from_str::<serde_json::Value>(&resp_text)
                .ok()
                .and_then(|json| extract_json_dot_path(&json, &cfg.custom_response_path))
                .or_else(|| {
                    let trimmed = resp_text.trim();
                    if is_safe_http_url(trimmed) && !trimmed.chars().any(char::is_whitespace) {
                        Some(trimmed.to_string())
                    } else {
                        None
                    }
                })
                .filter(|u| is_safe_http_url(u))
                .ok_or_else(|| {
                    "图床已接收文件，但未能从返回内容中提取有效地址，请检查返回字段路径配置"
                        .to_string()
                })
        }
        ImageUploadProvider::None => {
            Err("请先在「设置 → 云盘账号与 NAS」中选择存储协议".to_string())
        }
    }
}

async fn get_bytes_from_remote(
    client: &reqwest::Client,
    cfg: &ImageUploadConfig,
    secret: &str,
    sub_prefix: &str,
    file_name: &str,
) -> Result<Option<Vec<u8>>, String> {
    let endpoint = cfg.endpoint.trim();
    if !is_safe_http_url(endpoint) {
        return Err("云盘 / NAS 服务地址必须以 https:// 或 http:// 开头".to_string());
    }
    let effective_prefix = join_remote_prefix(&cfg.path_prefix, sub_prefix);

    match cfg.provider {
        ImageUploadProvider::Webdav => {
            let get_url = build_webdav_put_url(endpoint, &effective_prefix, file_name)?;
            let mut req = client.get(get_url);
            let user = cfg.access_key_or_user.trim();
            if !user.is_empty() {
                let pass = if secret.is_empty() {
                    None
                } else {
                    Some(secret)
                };
                req = req.basic_auth(user, pass);
            }
            let resp = req
                .send()
                .await
                .map_err(|e| format!("连接 WebDAV 读取数据失败 ({e})"))?;
            let status = resp.status();
            if status == reqwest::StatusCode::NOT_FOUND {
                return Ok(None);
            }
            if !status.is_success() {
                return Err(format!("WebDAV 拉取失败（HTTP {status}），请检查账号权限"));
            }
            let data = read_bounded_bytes(resp, MAX_REMOTE_SYNC_PAYLOAD_BYTES).await?;
            Ok(Some(data))
        }
        ImageUploadProvider::S3Compatible => {
            let object_key = normalize_object_key(&effective_prefix, file_name);
            let empty_hash = sha256_hex(b"");
            let amz_date = chrono::Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
            let signed = sign_s3_put_request(&S3SigV4Input {
                method: "GET",
                endpoint,
                bucket: &cfg.bucket,
                object_key: &object_key,
                region: &cfg.region,
                access_key: &cfg.access_key_or_user,
                secret_key: secret,
                content_type: "",
                payload_sha256_hex: &empty_hash,
                amz_date: &amz_date,
                path_style: cfg.path_style,
            })?;
            let resp = client
                .get(signed.url)
                .header(reqwest::header::AUTHORIZATION, signed.authorization.as_str())
                .header("x-amz-date", signed.amz_date.as_str())
                .header("x-amz-content-sha256", signed.payload_hash.as_str())
                .send()
                .await
                .map_err(|e| format!("连接对象存储读取数据失败 ({e})"))?;
            let status = resp.status();
            if status == reqwest::StatusCode::NOT_FOUND {
                return Ok(None);
            }
            if !status.is_success() {
                return Err(format!("对象存储拉取失败（HTTP {status}），请检查存储桶与密钥"));
            }
            let data = read_bounded_bytes(resp, MAX_REMOTE_SYNC_PAYLOAD_BYTES).await?;
            Ok(Some(data))
        }
        ImageUploadProvider::CustomHttp => {
            Err("自定义 HTTP 图床仅支持单向图片上传，请使用 WebDAV 或 S3 兼容协议（云盘/NAS）同步剪贴板".to_string())
        }
        ImageUploadProvider::None => {
            Err("请先在「设置 → 云盘账号与 NAS」中选择存储协议".to_string())
        }
    }
}

fn load_sync_manifest(root: &Path) -> HashSet<String> {
    let path = root.join("cloud_sync_manifest.json");
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<Vec<String>>(&raw).ok())
        .map(|list| list.into_iter().collect())
        .unwrap_or_default()
}

fn save_sync_manifest(root: &Path, keys: &HashSet<String>) {
    let mut list: Vec<&String> = keys.iter().collect();
    list.sort();
    if list.len() > MAX_MANIFEST_KEYS {
        let drop_n = list.len() - MAX_MANIFEST_KEYS;
        list.drain(0..drop_n);
    }
    let path = root.join("cloud_sync_manifest.json");
    if let Ok(bytes) = serde_json::to_vec(&list) {
        let _ = fs::create_dir_all(root);
        let tmp = root.join(format!(
            ".cloud_sync_manifest_{}.tmp",
            uuid::Uuid::new_v4().simple()
        ));
        if fs::write(&tmp, &bytes).is_ok() && fs::rename(&tmp, &path).is_err() {
            let _ = fs::remove_file(&path);
            let _ = fs::rename(&tmp, &path);
        }
    }
}

pub(crate) async fn ensure_cloud_upload_pro(app: &AppHandle, preserve_capture: bool) -> Result<(), String> {
    let app_chk = app.clone();
    let unlocked = tauri::async_runtime::spawn_blocking(move || {
        app_chk
            .state::<AppState>()
            .is_pro_feature_unlocked(ProFeatureKey::CloudUpload)
    })
    .await
    .map_err(|e| format!("校验图床上传授权失败: {e}"))?;

    if unlocked {
        return Ok(());
    }

    let app_pw = app.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        let st = app_pw.state::<AppState>();
        st.track_paywall_view(Some(ProFeatureKey::CloudUpload));
        if let Ok(mut trig) = st.active_paywall_trigger.lock() {
            *trig = Some(ProFeatureKey::CloudUpload);
        }
        if preserve_capture {
            let _ = st
                .active_capture_preserved
                .lock()
                .map(|mut preserved| *preserved = true);
        }
    })
    .await;
    let _ = windows::open_paywall_window(app);
    Err("云端图床自动上传为专业版功能，请先升级专业版".to_string())
}

pub(crate) fn ensure_upload_configured_fast(state: &AppState) -> Result<(), String> {
    let cfg = state
        .settings
        .lock()
        .map(|s| s.image_upload.clone())
        .unwrap_or_default();
    if !cfg.enabled {
        return Err(
            "尚未开启云盘/NAS 直连或图床上传，请先在「设置 → 云盘账号与 NAS」中开启并保存配置"
                .to_string(),
        );
    }
    if cfg.provider == ImageUploadProvider::None {
        return Err("请先在「设置 → 云盘账号与 NAS」中选择存储服务类型".to_string());
    }
    if !is_safe_http_url(cfg.endpoint.trim()) {
        return Err("云盘 / NAS 服务地址必须以 https:// 或 http:// 开头".to_string());
    }
    Ok(())
}

async fn upload_rgba_internal(
    app: &AppHandle,
    frame: &RgbaFrame,
    file_name_hint: &str,
    copy_to_clipboard: bool,
    require_enabled: bool,
) -> Result<ImageUploadResult, String> {
    let app_ctx = app.clone();
    let (settings, secret) = tauri::async_runtime::spawn_blocking(move || {
        let st = app_ctx.state::<AppState>();
        let settings = st.settings.lock().map(|s| s.clone()).unwrap_or_default();
        let secret = st.load_upload_secret().unwrap_or_default();
        (settings, secret)
    })
    .await
    .map_err(|e| format!("读取云存储配置异常: {e}"))?;

    let cfg = settings.image_upload;
    if require_enabled && !cfg.enabled {
        return Err(
            "尚未开启云盘/NAS 直连或图床上传，请先在「设置 → 云盘账号与 NAS」中开启并保存配置"
                .to_string(),
        );
    }
    if cfg.provider == ImageUploadProvider::None {
        return Err("请先在「设置 → 云盘账号与 NAS」中选择存储服务类型".to_string());
    }
    if !is_safe_http_url(cfg.endpoint.trim()) {
        return Err("云盘 / NAS 服务地址必须以 https:// 或 http:// 开头".to_string());
    }

    let export_fmt = settings.export_format;
    let jpeg_quality = settings.jpeg_quality;
    let (ext, mime) = format_ext_and_mime(export_fmt);
    let frame_owned = frame.clone();
    let image_bytes = tauri::async_runtime::spawn_blocking(move || {
        encode_rgba_image(&frame_owned, export_fmt, jpeg_quality)
            .map_err(|e| format!("编码待上传图片失败: {e}"))
    })
    .await
    .map_err(|e| format!("编码待上传图片线程异常: {e}"))??;

    let base_stem =
        format_export_file_name(&settings.filename_template, file_name_hint, None, None);
    let uid = uuid::Uuid::new_v4().simple().to_string();
    let file_name = format!("{base_stem}_{}.{ext}", &uid[..6]);
    let byte_size = image_bytes.len() as u64;

    let client = build_upload_client(30)?;
    let uploaded_url =
        put_bytes_to_remote(&client, &cfg, &secret, "", &file_name, mime, image_bytes).await?;

    let alt_text = if file_name_hint.trim().is_empty() {
        "PinShot"
    } else {
        file_name_hint.trim()
    };
    let formatted_link =
        format_uploaded_link(&uploaded_url, link_format_str(cfg.link_format), alt_text);

    let copied_to_clipboard = if copy_to_clipboard {
        let link_copy = formatted_link.clone();
        tauri::async_runtime::spawn_blocking(move || copy_text_to_clipboard(&link_copy).is_ok())
            .await
            .unwrap_or(false)
    } else {
        false
    };

    Ok(ImageUploadResult {
        url: uploaded_url,
        formatted_link,
        format: cfg.link_format,
        copied_to_clipboard,
        provider: cfg.provider,
        file_name,
        byte_size,
    })
}

/// Uploads an RGBA frame using the active cloud image upload configuration and copies the
/// formatted Markdown / HTML / URL link to the system clipboard.
pub async fn upload_rgba_with_active_config(
    app: &AppHandle,
    frame: &RgbaFrame,
    file_name_hint: &str,
) -> Result<ImageUploadResult, String> {
    upload_rgba_internal(app, frame, file_name_hint, true, true).await
}

/// Uploads an RGBA frame for an operation guide step without overwriting the clipboard.
pub async fn upload_rgba_for_guide(
    app: &AppHandle,
    frame: &RgbaFrame,
    file_name_hint: &str,
) -> Result<ImageUploadResult, String> {
    upload_rgba_internal(app, frame, file_name_hint, false, true).await
}

/// Silent background auto-upload after screenshot copy/save when `auto_upload_on_capture` is active.
pub async fn upload_rgba_silently(app: &AppHandle, frame: Arc<RgbaFrame>) {
    match upload_rgba_with_active_config(app, &frame, "Shot").await {
        Ok(res) => {
            let st = app.state::<AppState>();
            windows::maybe_show_tray_toast(
                app,
                &st,
                "已上传云端并复制链接",
                &res.formatted_link,
                "success",
            );
        }
        Err(err) => {
            let st = app.state::<AppState>();
            windows::maybe_show_tray_toast(app, &st, "自动上传未完成", &err, "warning");
        }
    }
}

/// Silent background auto-sync for a newly recorded screen video when `auto_sync_videos` is enabled.
pub async fn sync_video_to_cloud_nas_silently(app: AppHandle, history_id: String) {
    let app_ctx = app.clone();
    let prep = tauri::async_runtime::spawn_blocking(move || {
        let st = app_ctx.state::<AppState>();
        let cfg = st
            .settings
            .lock()
            .map(|s| s.image_upload.clone())
            .unwrap_or_default();
        if !cfg.enabled
            || !cfg.auto_sync_videos
            || !matches!(
                cfg.provider,
                ImageUploadProvider::Webdav | ImageUploadProvider::S3Compatible
            )
            || !is_safe_http_url(cfg.endpoint.trim())
        {
            return None;
        }
        let secret = st.load_upload_secret().unwrap_or_default();
        let item = st
            .history
            .lock()
            .ok()?
            .iter()
            .find(|h| h.id == history_id)
            .cloned()?;
        let path = st.resolve_existing_media_path(&item.file_path, item.kind)?;
        let root = st.default_storage_root.clone();
        Some((cfg, secret, item.id, path, root))
    })
    .await
    .ok()
    .flatten();

    let Some((cfg, secret, id, path, root)) = prep else {
        return;
    };
    let id_for_name = id.clone();
    let read_res = tauri::async_runtime::spawn_blocking(move || -> Option<(String, Vec<u8>)> {
        let meta = fs::metadata(&path).ok()?;
        if meta.len() == 0 || meta.len() > MAX_CLOUD_VIDEO_UPLOAD_BYTES {
            return None;
        }
        let bytes = fs::read(&path).ok()?;
        let fname = path
            .file_name()
            .and_then(|s| s.to_str())
            .map(ToString::to_string)
            .unwrap_or_else(|| format!("{id_for_name}.mp4"));
        Some((fname, bytes))
    })
    .await
    .ok()
    .flatten();

    let Some((file_name, bytes)) = read_res else {
        return;
    };
    let Ok(client) = build_upload_client(180) else {
        return;
    };
    match put_bytes_to_remote(
        &client,
        &cfg,
        &secret,
        "videos",
        &file_name,
        "video/mp4",
        bytes,
    )
    .await
    {
        Ok(_) => {
            let key = format!("vid:{id}");
            let _ = tauri::async_runtime::spawn_blocking(move || {
                let mut manifest = load_sync_manifest(&root);
                manifest.insert(key);
                save_sync_manifest(&root, &manifest);
            })
            .await;
            let st = app.state::<AppState>();
            windows::maybe_show_tray_toast(
                &app,
                &st,
                "录屏已自动同步到云盘 / NAS",
                &file_name,
                "success",
            );
        }
        Err(err) => {
            let st = app.state::<AppState>();
            windows::maybe_show_tray_toast(&app, &st, "录屏自动同步未完成", &err, "warning");
        }
    }
}

/// Uploads an exported MP4/GIF recording file using the active cloud upload/NAS configuration
/// and copies the resulting shareable URL to the system clipboard.
pub async fn upload_media_file_for_share(
    app: &AppHandle,
    file_path: &Path,
    mime: &str,
) -> Result<String, String> {
    let path_owned = file_path.to_path_buf();
    let app_ctx = app.clone();
    let (cfg, secret, file_name, bytes) = tauri::async_runtime::spawn_blocking(move || {
        let st = app_ctx.state::<AppState>();
        let cfg = st
            .settings
            .lock()
            .map(|s| s.image_upload.clone())
            .unwrap_or_default();
        if !cfg.enabled
            || cfg.provider == ImageUploadProvider::None
            || !is_safe_http_url(cfg.endpoint.trim())
        {
            return Err("未配置可用的云盘/图床，请先在设置中启用图床或对象存储".to_string());
        }
        let secret = st.load_upload_secret().unwrap_or_default();
        let meta = fs::metadata(&path_owned)
            .map_err(|e| format!("读取待上传视频文件失败: {e}"))?;
        if meta.len() == 0 {
            return Err("视频文件为空，无法上传".to_string());
        }
        if meta.len() > MAX_CLOUD_VIDEO_UPLOAD_BYTES {
            return Err("视频文件超过 512MB 单次上传限制，请先压缩后再分享".to_string());
        }
        let bytes = fs::read(&path_owned).map_err(|e| format!("读取视频内容失败: {e}"))?;
        let fname = path_owned
            .file_name()
            .and_then(|s| s.to_str())
            .map(ToString::to_string)
            .unwrap_or_else(|| format!("pinshot_{}.mp4", now_epoch_ms()));
        Ok::<_, String>((cfg, secret, fname, bytes))
    })
    .await
    .map_err(|e| format!("准备上传视频线程异常: {e}"))??;

    let client = build_upload_client(180)?;
    let url = put_bytes_to_remote(&client, &cfg, &secret, "videos", &file_name, mime, bytes).await?;
    let url_copy = url.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        let _ = copy_text_to_clipboard(&url_copy);
    })
    .await;
    Ok(url)
}

/// Coalesced background auto-sync for non-ephemeral clipboard history when `auto_sync_clipboard` is enabled.
pub async fn sync_clipboard_to_cloud_nas_silently(app: AppHandle) {
    if CLIPBOARD_SYNC_IN_FLIGHT
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    let _reset = AtomicFlagResetGuard(&CLIPBOARD_SYNC_IN_FLIGHT);
    // Short debounce to coalesce burst copies
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let _ = sync_storage_to_cloud_nas(app, Some("clipboard".to_string())).await;
}

/// Saves non-secret cloud / NAS configuration to `settings.json` and stores/clears
/// the optional upload credential exclusively inside the OS Keyring.
#[tauri::command]
pub async fn save_image_upload_config(
    app: AppHandle,
    mut config: ImageUploadConfig,
    secret: Option<String>,
    clear_secret: Option<bool>,
) -> Result<ImageUploadConfig, String> {
    config.preset_id = config.preset_id.trim().to_string();
    config.endpoint = config.endpoint.trim().to_string();
    config.bucket = config.bucket.trim().to_string();
    config.region = {
        let r = config.region.trim();
        if r.is_empty() {
            "auto".to_string()
        } else {
            r.to_string()
        }
    };
    config.path_prefix = config.path_prefix.trim().to_string();
    config.access_key_or_user = config.access_key_or_user.trim().to_string();
    config.public_base_url = config.public_base_url.trim().to_string();
    config.custom_form_field = {
        let f = config.custom_form_field.trim();
        if f.is_empty() {
            "file".to_string()
        } else {
            f.to_string()
        }
    };
    config.custom_response_path = config.custom_response_path.trim().to_string();
    config.custom_header_name = config.custom_header_name.trim().to_string();

    if config.enabled && !config.endpoint.is_empty() && !is_safe_http_url(&config.endpoint) {
        return Err("云盘 / NAS 服务地址必须以 https:// 或 http:// 开头".to_string());
    }
    if !config.public_base_url.is_empty() && !is_safe_http_url(&config.public_base_url) {
        return Err("自定义访问域名必须以 https:// 或 http:// 开头".to_string());
    }
    if !config.custom_header_name.is_empty() {
        let _ = validate_custom_header_name(&config.custom_header_name)?;
    }
    if !clear_secret.unwrap_or(false) && config.provider == ImageUploadProvider::CustomHttp {
        if let Some(raw) = secret.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let _ = validate_custom_header_value(raw)?;
        }
    }

    let app_bg = app.clone();
    let clear_flag = clear_secret.unwrap_or(false);
    let (saved_cfg, updated_settings) =
        tauri::async_runtime::spawn_blocking(move || -> Result<_, String> {
            let st = app_bg.state::<AppState>();
            if clear_flag {
                st.clear_upload_secret();
            } else if let Some(raw) = secret.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                st.save_upload_secret(raw)?;
            }
            config.has_secret = st.has_upload_secret();
            let mut guard = st
                .settings
                .lock()
                .map_err(|_| "settings lock poisoned".to_string())?;
            guard.image_upload = config.clone();
            st.persist_settings(&guard);
            Ok((config, guard.clone()))
        })
        .await
        .map_err(|e| format!("保存云存储配置线程异常: {e}"))??;

    let _ = app.emit("settings-updated", &updated_settings);
    Ok(saved_cfg)
}

/// Verifies the configured Cloud Drive / NAS / Image Host by uploading a tiny 16×16 probe image.
#[tauri::command]
pub async fn test_image_upload_config(app: AppHandle) -> Result<ImageUploadResult, String> {
    let mut rgba = Vec::with_capacity(16 * 16 * 4);
    for _ in 0..(16 * 16) {
        rgba.extend_from_slice(&[8u8, 80u8, 224u8, 255u8]);
    }
    let sample = RgbaFrame::new(16, 16, rgba).map_err(|e| e.to_string())?;
    upload_rgba_internal(&app, &sample, "Test", false, false).await
}

/// Uploads an existing image, GIF, or screen recording history item to the configured Cloud Drive / NAS / Image Host.
#[tauri::command]
pub async fn upload_history_item(
    app: AppHandle,
    history_id: String,
) -> Result<ImageUploadResult, String> {
    ensure_cloud_upload_pro(&app, false).await?;

    enum HistoryUploadSource {
        Image {
            frame: RgbaFrame,
            title: String,
        },
        RawFile {
            kind: CaptureHistoryKind,
            path: PathBuf,
            title: String,
        },
    }

    let app_load = app.clone();
    let (source, cfg, secret, filename_template) =
        tauri::async_runtime::spawn_blocking(move || -> Result<_, String> {
            let st = app_load.state::<AppState>();
            let settings = st.settings.lock().map(|s| s.clone()).unwrap_or_default();
            let secret = st.load_upload_secret().unwrap_or_default();
            let item = st
                .history
                .lock()
                .map_err(|_| "history lock poisoned".to_string())?
                .iter()
                .find(|h| h.id == history_id)
                .cloned()
                .ok_or_else(|| "未找到目标历史记录".to_string())?;
            let resolved = st
                .resolve_existing_media_path(&item.file_path, item.kind)
                .ok_or_else(|| "目标媒体文件已移动或超出受管目录".to_string())?;

            let src = match item.kind {
                CaptureHistoryKind::Recording | CaptureHistoryKind::Gif => {
                    if !resolved.is_file() {
                        return Err("目标媒体文件不存在或已被移动".to_string());
                    }
                    HistoryUploadSource::RawFile {
                        kind: item.kind,
                        path: resolved,
                        title: item.title,
                    }
                }
                _ => {
                    let decoded = decode_image_file(&resolved)
                        .map_err(|e| format!("读取历史图片失败: {e}"))?;
                    HistoryUploadSource::Image {
                        frame: decoded,
                        title: item.title,
                    }
                }
            };
            Ok((
                src,
                settings.image_upload,
                secret,
                settings.filename_template,
            ))
        })
        .await
        .map_err(|e| format!("读取历史记录线程异常: {e}"))??;

    let result = match source {
        HistoryUploadSource::Image { frame, title } => {
            upload_rgba_with_active_config(&app, &frame, &title).await?
        }
        HistoryUploadSource::RawFile { kind, path, title } => {
            if !cfg.enabled {
                return Err(
                    "尚未开启云盘/NAS 直连，请先在「设置 → 云盘账号与 NAS」中开启并保存配置"
                        .to_string(),
                );
            }
            if cfg.provider == ImageUploadProvider::None {
                return Err("请先在「设置 → 云盘账号与 NAS」中选择存储协议".to_string());
            }
            if kind == CaptureHistoryKind::Recording
                && cfg.provider == ImageUploadProvider::CustomHttp
            {
                return Err("自定义 HTTP 图床不支持录屏视频上传，请切换为 WebDAV 或 S3 兼容协议（云盘/NAS）".to_string());
            }

            let is_video = kind == CaptureHistoryKind::Recording;
            let (sub_prefix, ext, mime, timeout_secs) = if is_video {
                ("videos", "mp4", "video/mp4", 180)
            } else {
                ("gifs", "gif", "image/gif", 60)
            };

            let raw_bytes =
                tauri::async_runtime::spawn_blocking(move || -> Result<Vec<u8>, String> {
                    let meta =
                        fs::metadata(&path).map_err(|e| format!("读取媒体文件信息失败: {e}"))?;
                    if meta.len() > MAX_CLOUD_VIDEO_UPLOAD_BYTES {
                        return Err(
                            "单个视频文件超过 512 MB 同步上限，请先压缩后再上传".to_string()
                        );
                    }
                    fs::read(&path).map_err(|e| format!("读取媒体文件失败: {e}"))
                })
                .await
                .map_err(|e| format!("读取媒体文件线程异常: {e}"))??;

            let base_stem = format_export_file_name(
                &filename_template,
                if is_video { "Video" } else { "Gif" },
                None,
                None,
            );
            let uid = uuid::Uuid::new_v4().simple().to_string();
            let file_name = format!("{base_stem}_{}.{ext}", &uid[..6]);
            let byte_size = raw_bytes.len() as u64;

            let client = build_upload_client(timeout_secs)?;
            let uploaded_url = put_bytes_to_remote(
                &client, &cfg, &secret, sub_prefix, &file_name, mime, raw_bytes,
            )
            .await?;

            let alt = if title.trim().is_empty() {
                "PinShot"
            } else {
                title.trim()
            };
            let formatted_link = if is_video && cfg.link_format == UploadLinkFormat::Markdown {
                format!("[{alt}]({uploaded_url})")
            } else {
                format_uploaded_link(&uploaded_url, link_format_str(cfg.link_format), alt)
            };
            let link_copy = formatted_link.clone();
            let copied_to_clipboard = tauri::async_runtime::spawn_blocking(move || {
                copy_text_to_clipboard(&link_copy).is_ok()
            })
            .await
            .unwrap_or(false);

            ImageUploadResult {
                url: uploaded_url,
                formatted_link,
                format: cfg.link_format,
                copied_to_clipboard,
                provider: cfg.provider,
                file_name,
                byte_size,
            }
        }
    };

    let st = app.state::<AppState>();
    windows::maybe_show_tray_toast(
        &app,
        &st,
        "已上传至云盘 / NAS 并复制链接",
        &result.formatted_link,
        "success",
    );
    Ok(result)
}

/// Incrementally backs up local Images/GIFs, Screen Recordings, and non-ephemeral Clipboard history
/// to the user's configured Cloud Drive or NAS (WebDAV / S3-Compatible / Custom HTTP for images).
#[tauri::command]
pub async fn sync_storage_to_cloud_nas(
    app: AppHandle,
    scope: Option<String>,
) -> Result<CloudNasSyncReport, String> {
    let app_prep = app.clone();
    let (cfg, secret, root, history_snapshot, clipboard_snapshot, mut manifest) =
        tauri::async_runtime::spawn_blocking(move || -> Result<_, String> {
            let st = app_prep.state::<AppState>();
            let cfg = st
                .settings
                .lock()
                .map(|s| s.image_upload.clone())
                .unwrap_or_default();
            let secret = st.load_upload_secret().unwrap_or_default();
            let root = st.default_storage_root.clone();
            let manifest = load_sync_manifest(&root);
            let history_items: Vec<(String, CaptureHistoryKind, PathBuf)> = st
                .history
                .lock()
                .map_err(|_| "history lock poisoned".to_string())?
                .iter()
                .filter_map(|item| {
                    let p = st.resolve_existing_media_path(&item.file_path, item.kind)?;
                    Some((item.id.clone(), item.kind, p))
                })
                .collect();
            let clipboard_items: Vec<(ClipboardEntry, Option<PathBuf>)> = st
                .clipboard_entries
                .lock()
                .map_err(|_| "clipboard lock poisoned".to_string())?
                .iter()
                // Never upload sensitive clipboard secrets (passwords/API keys/cards) to Cloud/NAS even if pinned.
                .filter(|e| !e.is_sensitive)
                .map(|e| {
                    let img = e
                        .image_path
                        .as_deref()
                        .and_then(|p| st.resolve_existing_clipboard_image_path(p));
                    (e.clone(), img)
                })
                .collect();
            Ok((cfg, secret, root, history_items, clipboard_items, manifest))
        })
        .await
        .map_err(|e| format!("准备云盘/NAS 同步任务异常: {e}"))??;

    if cfg.provider == ImageUploadProvider::None {
        return Err("请先在「设置 → 云盘账号与 NAS」中选择云盘或 NAS 协议并保存配置".to_string());
    }
    if !is_safe_http_url(cfg.endpoint.trim()) {
        return Err("云盘 / NAS 服务地址必须以 https:// 或 http:// 开头".to_string());
    }

    let scope_norm = scope
        .as_deref()
        .map(str::trim)
        .unwrap_or("all")
        .to_ascii_lowercase();
    let (do_images, do_videos, do_clipboard) = match scope_norm.as_str() {
        "images" | "image" => (true, false, false),
        "videos" | "video" => (false, true, false),
        "clipboard" => (false, false, true),
        _ => (cfg.sync_images, cfg.sync_videos, cfg.sync_clipboard),
    };

    if !do_images && !do_videos && !do_clipboard {
        return Err("请至少勾选一项要同步的数据类型（图片 / 视频 / 剪贴板）".to_string());
    }
    if cfg.provider == ImageUploadProvider::CustomHttp && !do_images {
        return Err(
            "自定义 HTTP 图床仅支持图片同步，请使用 WebDAV 或 S3 兼容协议同步视频与剪贴板"
                .to_string(),
        );
    }

    let client = build_upload_client(180)?;
    let mut images_uploaded = 0u32;
    let mut videos_uploaded = 0u32;
    let mut clipboard_entries_synced = 0u32;
    let mut clipboard_images_uploaded = 0u32;
    let mut bytes_transferred = 0u64;
    // A failed upload stops the batch, but the manifest is still saved below so the files that
    // did reach the remote are not uploaded again on the next attempt.
    let mut sync_err: Option<String> = None;

    if do_images {
        for (id, kind, path) in &history_snapshot {
            if *kind == CaptureHistoryKind::Recording {
                continue;
            }
            if images_uploaded as usize >= SYNC_BATCH_MAX_IMAGES {
                break;
            }
            let key = format!("img:{id}");
            if manifest.contains(&key) {
                continue;
            }
            let path_clone = path.clone();
            let Ok(bytes) = tauri::async_runtime::spawn_blocking(move || fs::read(&path_clone))
                .await
                .unwrap_or(Err(std::io::Error::other("join")))
            else {
                continue;
            };
            if bytes.is_empty() {
                continue;
            }
            let (sub_prefix, default_ext, mime) = if *kind == CaptureHistoryKind::Gif {
                ("gifs", "gif", "image/gif")
            } else {
                ("images", "png", "image/png")
            };
            let fname = path
                .file_name()
                .and_then(|s| s.to_str())
                .map(ToString::to_string)
                .unwrap_or_else(|| format!("{id}.{default_ext}"));
            let byte_len = bytes.len() as u64;
            if let Err(e) =
                put_bytes_to_remote(&client, &cfg, &secret, sub_prefix, &fname, mime, bytes).await
            {
                sync_err = Some(e);
                break;
            }
            manifest.insert(key);
            images_uploaded = images_uploaded.saturating_add(1);
            bytes_transferred = bytes_transferred.saturating_add(byte_len);
        }
    }

    if sync_err.is_none() && do_videos && cfg.provider != ImageUploadProvider::CustomHttp {
        for (id, kind, path) in &history_snapshot {
            if *kind != CaptureHistoryKind::Recording {
                continue;
            }
            if videos_uploaded as usize >= SYNC_BATCH_MAX_VIDEOS {
                break;
            }
            let key = format!("vid:{id}");
            if manifest.contains(&key) {
                continue;
            }
            let path_clone = path.clone();
            let read_opt = tauri::async_runtime::spawn_blocking(move || {
                let meta = fs::metadata(&path_clone).ok()?;
                if meta.len() == 0 || meta.len() > MAX_CLOUD_VIDEO_UPLOAD_BYTES {
                    return None;
                }
                fs::read(&path_clone).ok()
            })
            .await
            .ok()
            .flatten();
            let Some(bytes) = read_opt else {
                continue;
            };
            let fname = path
                .file_name()
                .and_then(|s| s.to_str())
                .map(ToString::to_string)
                .unwrap_or_else(|| format!("{id}.mp4"));
            let byte_len = bytes.len() as u64;
            if let Err(e) = put_bytes_to_remote(
                &client,
                &cfg,
                &secret,
                "videos",
                &fname,
                "video/mp4",
                bytes,
            )
            .await
            {
                sync_err = Some(e);
                break;
            }
            manifest.insert(key);
            videos_uploaded = videos_uploaded.saturating_add(1);
            bytes_transferred = bytes_transferred.saturating_add(byte_len);
        }
    }

    if sync_err.is_none() && do_clipboard && cfg.provider != ImageUploadProvider::CustomHttp {
        let mut portable_entries: Vec<ClipboardEntry> =
            Vec::with_capacity(clipboard_snapshot.len());
        for (mut entry, resolved_img) in clipboard_snapshot {
            if entry.kind == ClipboardItemKind::Image {
                if let Some(img_path) = resolved_img {
                    let fname = img_path
                        .file_name()
                        .and_then(|s| s.to_str())
                        .map(ToString::to_string)
                        .unwrap_or_else(|| format!("{}.png", entry.id));
                    let key = format!("cbimg:{}", entry.id);
                    if !manifest.contains(&key) {
                        let p_clone = img_path.clone();
                        if let Ok(Ok(bytes)) =
                            tauri::async_runtime::spawn_blocking(move || fs::read(&p_clone)).await
                        {
                            if !bytes.is_empty() {
                                let byte_len = bytes.len() as u64;
                                if let Err(e) = put_bytes_to_remote(
                                    &client,
                                    &cfg,
                                    &secret,
                                    "clipboard/images",
                                    &fname,
                                    "image/png",
                                    bytes,
                                )
                                .await
                                {
                                    sync_err = Some(e);
                                    break;
                                }
                                manifest.insert(key);
                                clipboard_images_uploaded =
                                    clipboard_images_uploaded.saturating_add(1);
                                bytes_transferred =
                                    bytes_transferred.saturating_add(byte_len);
                            }
                        }
                    }
                    // Store only portable filename in cloud JSON so Windows/macOS machines never leak local paths
                    entry.image_path = Some(fname);
                }
            }
            portable_entries.push(entry);
        }

        if sync_err.is_none() {
            match serde_json::to_vec_pretty(&portable_entries) {
                Err(e) => sync_err = Some(format!("序列化剪贴板数据失败: {e}")),
                Ok(json_bytes) => {
                    let json_len = json_bytes.len() as u64;
                    match put_bytes_to_remote(
                        &client,
                        &cfg,
                        &secret,
                        "clipboard",
                        "clipboard.json",
                        "application/json",
                        json_bytes,
                    )
                    .await
                    {
                        Err(e) => sync_err = Some(e),
                        Ok(_) => {
                            clipboard_entries_synced = portable_entries.len() as u32;
                            bytes_transferred =
                                bytes_transferred.saturating_add(json_len);
                        }
                    }
                }
            }
        }
    }

    let root_save = root.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        save_sync_manifest(&root_save, &manifest);
    })
    .await;

    if let Some(err) = sync_err {
        let done = images_uploaded + videos_uploaded + clipboard_images_uploaded;
        return Err(if done > 0 {
            format!("{err}（本次已传完的 {done} 个文件已记录，下次同步会从中断处继续）")
        } else {
            err
        });
    }

    let message = format!(
        "同步完成：图片/GIF {images_uploaded} 个，视频 {videos_uploaded} 个，剪贴板 {clipboard_entries_synced} 条（含图片 {clipboard_images_uploaded} 张）"
    );
    Ok(CloudNasSyncReport {
        images_uploaded,
        videos_uploaded,
        clipboard_entries_synced,
        clipboard_images_uploaded,
        bytes_transferred,
        synced_at: now_epoch_ms(),
        message,
    })
}

/// Pulls and merges clipboard history + missing clipboard images from the configured WebDAV / S3 Cloud Drive or NAS.
#[tauri::command]
pub async fn pull_clipboard_from_cloud_nas(app: AppHandle) -> Result<CloudNasSyncReport, String> {
    let app_prep = app.clone();
    let (cfg, secret, cb_images_dir, max_items) = tauri::async_runtime::spawn_blocking(move || {
        let st = app_prep.state::<AppState>();
        let settings = st.settings.lock().map(|s| s.clone()).unwrap_or_default();
        let secret = st.load_upload_secret().unwrap_or_default();
        let cb_images_dir = st.effective_clipboard_images_dir();
        let max_items = clamp_clipboard_max_items(settings.clipboard_max_items as usize);
        (settings.image_upload, secret, cb_images_dir, max_items)
    })
    .await
    .map_err(|e| format!("读取剪贴板同步配置异常: {e}"))?;

    if cfg.provider == ImageUploadProvider::None {
        return Err("请先在「设置 → 云盘账号与 NAS」中选择 WebDAV 或 S3 存储协议".to_string());
    }
    if !is_safe_http_url(cfg.endpoint.trim()) {
        return Err("云盘 / NAS 服务地址必须以 https:// 或 http:// 开头".to_string());
    }

    let client = build_upload_client(60)?;
    let Some(raw_json) =
        get_bytes_from_remote(&client, &cfg, &secret, "clipboard", "clipboard.json").await?
    else {
        return Ok(CloudNasSyncReport {
            synced_at: now_epoch_ms(),
            message: "云盘 / NAS 暂无已同步的剪贴板记录".to_string(),
            ..CloudNasSyncReport::default()
        });
    };

    let mut bytes_transferred = raw_json.len() as u64;
    let mut remote_entries: Vec<ClipboardEntry> =
        serde_json::from_slice(&raw_json).map_err(|e| format!("解析云端剪贴板记录失败: {e}"))?;
    remote_entries.sort_by_key(|e| e.updated_at);

    let mut images_downloaded = 0u32;
    for entry in &mut remote_entries {
        if entry.kind == ClipboardItemKind::Image {
            let safe_id = sanitize_sync_entry_id(&entry.id);
            let raw_fname = entry
                .image_path
                .as_deref()
                .and_then(crate::state::extract_cross_platform_file_name)
                .map(ToString::to_string)
                .unwrap_or_else(|| format!("{safe_id}.png"));
            let fname = crate::state::extract_cross_platform_file_name(&raw_fname)
                .filter(|s| !s.contains("..") && !s.contains('/') && !s.contains('\\'))
                .map(ToString::to_string)
                .unwrap_or_else(|| format!("{safe_id}.png"));
            let local_path = cb_images_dir.join(&fname);
            if local_path.parent() != Some(cb_images_dir.as_path()) {
                entry.image_path = None;
                continue;
            }
            if !local_path.is_file() {
                if let Ok(Some(img_bytes)) =
                    get_bytes_from_remote(&client, &cfg, &secret, "clipboard/images", &fname).await
                {
                    if !img_bytes.is_empty() {
                        let lp = local_path.clone();
                        let sz = img_bytes.len() as u64;
                        let wrote = tauri::async_runtime::spawn_blocking(move || {
                            let _ =
                                fs::create_dir_all(lp.parent().unwrap_or_else(|| Path::new(".")));
                            fs::write(&lp, &img_bytes).is_ok()
                        })
                        .await
                        .unwrap_or(false);
                        if wrote {
                            images_downloaded = images_downloaded.saturating_add(1);
                            bytes_transferred = bytes_transferred.saturating_add(sz);
                        }
                    }
                }
            }
            entry.image_path = Some(local_path.to_string_lossy().into_owned());
        }
    }

    let pulled_count = remote_entries.len() as u32;
    let app_merge = app.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        let st = app_merge.state::<AppState>();
        let evicted_all = if let Ok(mut guard) = st.clipboard_entries.lock() {
            let mut all_evicted = Vec::new();
            for entry in remote_entries {
                all_evicted.extend(upsert_clipboard_entry(&mut guard, entry, max_items));
            }
            st.persist_clipboard_entries();
            all_evicted
        } else {
            Vec::new()
        };
        st.cleanup_evicted_clipboard_entries(evicted_all);
        st.flush_pending_persistence();
    })
    .await;

    let _ = app.emit("clipboard-updated", true);
    let message = format!(
        "已从云盘 / NAS 合并 {pulled_count} 条剪贴板记录（下载图片 {images_downloaded} 张）"
    );
    Ok(CloudNasSyncReport {
        images_uploaded: 0,
        videos_uploaded: 0,
        clipboard_entries_synced: pulled_count,
        clipboard_images_uploaded: images_downloaded,
        bytes_transferred,
        synced_at: now_epoch_ms(),
        message,
    })
}

async fn finish_overlay_upload(
    app: AppHandle,
    frame: RgbaFrame,
    history_title: &str,
) -> Result<ImageUploadResult, String> {
    let _ = app
        .state::<AppState>()
        .active_capture
        .lock()
        .map(|mut active| *active = None);
    windows::hide_overlay_window(&app);

    let frame_arc = Arc::new(frame);
    let (saves_history, success_toast) = app
        .state::<AppState>()
        .settings
        .lock()
        .map(|s| (s.auto_save_to_history, s.show_corner_toast))
        .unwrap_or((true, true));
    match upload_rgba_with_active_config(&app, &frame_arc, "Shot").await {
        Ok(result) => {
            // The overlay that started the upload is already gone, so report the result here
            // even while the main window is open (failures below are always shown).
            if success_toast {
                let st = app.state::<AppState>();
                windows::show_action_result_toast(
                    &app,
                    &st,
                    "已上传云端并复制链接",
                    &result.formatted_link,
                    "success",
                );
            }
            spawn_post_capture_housekeeping(
                app,
                frame_arc,
                history_title.to_string(),
                CaptureHistoryKind::Screenshot,
                String::new(),
                None,
                None,
                false,
            );
            Ok(result)
        }
        Err(err) => {
            {
                let st = app.state::<AppState>();
                let title = if saves_history {
                    "云端上传失败（截图已保存到历史记录）"
                } else {
                    "云端上传失败（截图未保存，可重新截图）"
                };
                windows::show_action_result_toast(&app, &st, title, &err, "warning");
            }
            spawn_post_capture_housekeeping(
                app,
                frame_arc,
                format!("{history_title}（本地备份）"),
                CaptureHistoryKind::Screenshot,
                String::new(),
                None,
                None,
                false,
            );
            Err(err)
        }
    }
}

/// Zero-IPC fast path for uploading an unannotated capture region directly from RAM.
#[tauri::command]
pub async fn upload_capture_region(
    app: AppHandle,
    frame_id: String,
    crop_rect: RectArea,
) -> Result<ImageUploadResult, String> {
    ensure_cloud_upload_pro(&app, true).await?;
    ensure_upload_configured_fast(&app.state::<AppState>())?;

    let app_crop = app.clone();
    let cropped = tauri::async_runtime::spawn_blocking(move || -> Result<RgbaFrame, String> {
        let st = app_crop.state::<AppState>();
        let source = st
            .frames
            .lock()
            .map_err(|_| "frame store lock poisoned".to_string())?
            .get(&frame_id)
            .ok_or_else(|| "源截屏图像帧不存在或已释放".to_string())?;
        let safe_rect = clamp_rect_to_bounds(crop_rect, source.width, source.height)
            .ok_or_else(|| "截图选区超出画面边界，请重新框选".to_string())?;
        crop_rgba(&source, safe_rect).map_err(|e| format!("裁剪选区图像失败: {e}"))
    })
    .await
    .map_err(|e| format!("裁剪截图线程异常: {e}"))??;

    finish_overlay_upload(app, cropped, "截图并上传云端").await
}

/// Raw binary IPC fast path for uploading an annotated/beautified capture directly to the cloud host.
#[tauri::command]
pub async fn upload_capture_binary(
    app: AppHandle,
    request: tauri::ipc::Request<'_>,
) -> Result<ImageUploadResult, String> {
    let raw_bytes = extract_raw_ipc_bytes(request)?;
    ensure_cloud_upload_pro(&app, true).await?;
    ensure_upload_configured_fast(&app.state::<AppState>())?;

    let frame = tauri::async_runtime::spawn_blocking(move || -> Result<RgbaFrame, String> {
        let (meta_bytes, payload_bytes) = parse_framed_binary_payload(&raw_bytes)?;
        let meta: BinaryUploadMeta = if meta_bytes.is_empty() {
            BinaryUploadMeta::default()
        } else {
            serde_json::from_slice(meta_bytes)
                .map_err(|e| format!("解析二进制截图元数据失败: {e}"))?
        };
        let mut decoded = decode_binary_image_payload(
            payload_bytes,
            meta.pixel_format.as_deref(),
            meta.width,
            meta.height,
        )?;
        if let Some(cfg) = meta.beautify.filter(|c| c.enabled) {
            let (rgba, w, h) =
                render_beautified_rgba(&decoded.rgba, decoded.width, decoded.height, &cfg)?;
            decoded = RgbaFrame::new(w, h, rgba).map_err(|e| e.to_string())?;
        }
        Ok(decoded)
    })
    .await
    .map_err(|e| format!("解码待上传图像线程异常: {e}"))??;

    finish_overlay_upload(app, frame, "标注截图并上传云端").await
}

/// Generates a branded, optionally password-encrypted and expiring static HTML share page
/// and uploads it to the user's configured cloud storage / WebDAV / S3 endpoint.
#[tauri::command]
pub async fn upload_share_page_binary(
    app: AppHandle,
    state: State<'_, AppState>,
    options: SharePageOptions,
) -> Result<ImageUploadResult, String> {
    ensure_cloud_upload_pro(&app, false).await?;
    ensure_upload_configured_fast(&state)?;

    let app_ctx = app.clone();
    let (settings, secret) = tauri::async_runtime::spawn_blocking(move || {
        let st = app_ctx.state::<AppState>();
        let settings = st.settings.lock().map(|s| s.clone()).unwrap_or_default();
        let secret = st.load_upload_secret().unwrap_or_default();
        (settings, secret)
    })
    .await
    .map_err(|e| format!("读取云存储配置异常: {e}"))?;

    let cfg = settings.image_upload;
    if !cfg.enabled || cfg.provider == ImageUploadProvider::None {
        return Err("请先在「设置 → 云盘账号与 NAS」中开启并保存云存储配置".to_string());
    }
    if !is_safe_http_url(cfg.endpoint.trim()) {
        return Err("云盘 / NAS 服务地址必须以 https:// 或 http:// 开头".to_string());
    }

    let html_bytes = render_branded_share_html(&options).into_bytes();
    let byte_size = html_bytes.len() as u64;
    let uid = uuid::Uuid::new_v4().simple().to_string();
    let file_name = format!("share_{}.html", &uid[..10]);
    let client = build_upload_client(30)?;
    let uploaded_url = put_bytes_to_remote(
        &client,
        &cfg,
        &secret,
        "",
        &file_name,
        "text/html; charset=utf-8",
        html_bytes,
    )
    .await?;

    let link_copy = uploaded_url.clone();
    let copied_to_clipboard =
        tauri::async_runtime::spawn_blocking(move || copy_text_to_clipboard(&link_copy).is_ok())
            .await
            .unwrap_or(false);

    Ok(ImageUploadResult {
        url: uploaded_url.clone(),
        formatted_link: uploaded_url,
        format: UploadLinkFormat::Url,
        copied_to_clipboard,
        provider: cfg.provider,
        file_name,
        byte_size,
    })
}

// --- Official Zero-Config Hosted Cloud Share Hub (`fwpt.cn/pinshot-api`) ---

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct OfficialShareBinaryMeta {
    options: Option<OfficialCloudShareUploadOptions>,
    title: Option<String>,
    mime_type: Option<String>,
    password: Option<String>,
    expires_hours: Option<u32>,
    allow_download: Option<bool>,
    folder_slug: Option<String>,
    copy_to_clipboard: Option<bool>,
    file_path: Option<String>,
    pixel_format: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    beautify: Option<BeautifyConfig>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct OfficialShareApiUploadResp {
    ok: bool,
    short_id: String,
    share_url: String,
    raw_url: String,
    folder_url: Option<String>,
    folder_slug: Option<String>,
    manage_token: String,
    expires_at: u64,
    size_bytes: u64,
    mime_type: String,
    error: Option<String>,
}

fn normalize_official_share_mime(raw_mime: &str, file_path: Option<&Path>) -> Result<&'static str, String> {
    let lower = raw_mime
        .trim()
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    match lower.as_str() {
        // Archives
        "application/zip" | "application/x-zip-compressed" | "zip" => return Ok("application/zip"),
        "application/x-7z-compressed" | "7z" => return Ok("application/x-7z-compressed"),
        "application/vnd.rar" | "application/x-rar-compressed" | "rar" => {
            return Ok("application/vnd.rar")
        }
        "application/x-tar" | "tar" => return Ok("application/x-tar"),
        "application/gzip" | "application/x-gzip" | "gz" | "tgz" => return Ok("application/gzip"),
        // Design / CAD / RAW / Photo
        "image/png" | "png" => return Ok("image/png"),
        "image/jpeg" | "image/jpg" | "jpg" | "jpeg" => return Ok("image/jpeg"),
        "image/webp" | "webp" => return Ok("image/webp"),
        "image/gif" | "gif" => return Ok("image/gif"),
        "image/vnd.adobe.photoshop" | "image/x-photoshop" | "psd" => {
            return Ok("image/vnd.adobe.photoshop")
        }
        "application/x-photoshop-large" | "psb" => return Ok("application/x-photoshop-large"),
        "image/vnd.dwg" | "application/acad" | "dwg" => return Ok("image/vnd.dwg"),
        "image/vnd.dxf" | "application/dxf" | "dxf" => return Ok("image/vnd.dxf"),
        "image/heic" | "heic" => return Ok("image/heic"),
        "image/heif" | "heif" => return Ok("image/heif"),
        "image/avif" | "avif" => return Ok("image/avif"),
        "image/jxl" | "jxl" => return Ok("image/jxl"),
        "image/svg+xml" | "svg" => return Ok("image/svg+xml"),
        "image/x-icon" | "image/vnd.microsoft.icon" | "ico" => return Ok("image/x-icon"),
        "image/tiff" | "tiff" | "tif" => return Ok("image/tiff"),
        "image/bmp" | "bmp" => return Ok("image/bmp"),
        "image/x-exr" | "exr" => return Ok("image/x-exr"),
        "image/vnd.radiance" | "hdr" => return Ok("image/vnd.radiance"),
        "image/x-adobe-dng" | "dng" => return Ok("image/x-adobe-dng"),
        "image/x-canon-cr2" | "cr2" => return Ok("image/x-canon-cr2"),
        "image/x-canon-cr3" | "cr3" => return Ok("image/x-canon-cr3"),
        "image/x-nikon-nef" | "nef" => return Ok("image/x-nikon-nef"),
        "image/x-sony-arw" | "arw" => return Ok("image/x-sony-arw"),
        "image/x-olympus-orf" | "orf" => return Ok("image/x-olympus-orf"),
        "image/x-panasonic-rw2" | "rw2" => return Ok("image/x-panasonic-rw2"),
        "image/x-fuji-raf" | "raf" => return Ok("image/x-fuji-raf"),
        // Docs / Books
        "application/pdf" | "pdf" => return Ok("application/pdf"),
        "application/ofd" | "ofd" => return Ok("application/ofd"),
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document" | "docx" => {
            return Ok("application/vnd.openxmlformats-officedocument.wordprocessingml.document")
        }
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" | "xlsx" => {
            return Ok("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet")
        }
        "application/vnd.openxmlformats-officedocument.presentationml.presentation" | "pptx" => {
            return Ok("application/vnd.openxmlformats-officedocument.presentationml.presentation")
        }
        "application/msword" | "doc" => return Ok("application/msword"),
        "application/vnd.ms-excel" | "xls" => return Ok("application/vnd.ms-excel"),
        "application/vnd.ms-powerpoint" | "ppt" => return Ok("application/vnd.ms-powerpoint"),
        "application/vnd.ms-works" | "application/vnd.wps-office.wps" | "application/kswps" | "wps" => {
            return Ok("application/vnd.ms-works")
        }
        "application/vnd.ms-excel.et" | "application/vnd.wps-office.et" | "application/kset" | "et" => {
            return Ok("application/vnd.ms-excel.et")
        }
        "application/vnd.ms-powerpoint.dps" | "application/vnd.wps-office.dps" | "application/ksdps" | "dps" => {
            return Ok("application/vnd.ms-powerpoint.dps")
        }
        "application/rtf" | "text/rtf" | "rtf" => return Ok("application/rtf"),
        "application/epub+zip" | "epub" => return Ok("application/epub+zip"),
        "text/html" | "html" => return Ok("text/html; charset=utf-8"),
        "text/plain" | "txt" => return Ok("text/plain; charset=utf-8"),
        "text/markdown" | "md" => return Ok("text/markdown; charset=utf-8"),
        "text/csv" | "csv" => return Ok("text/csv; charset=utf-8"),
        "text/vcard" | "vcf" => return Ok("text/vcard; charset=utf-8"),
        // Audio / Video
        "audio/mpeg" | "mp3" => return Ok("audio/mpeg"),
        "audio/flac" | "audio/x-flac" | "flac" => return Ok("audio/flac"),
        "audio/mp4" | "audio/x-m4a" | "m4a" => return Ok("audio/mp4"),
        "audio/wav" | "audio/x-wav" | "wav" => return Ok("audio/wav"),
        "audio/ogg" | "ogg" => return Ok("audio/ogg"),
        "audio/opus" | "opus" => return Ok("audio/opus"),
        "video/mp4" | "mp4" => return Ok("video/mp4"),
        "video/webm" | "webm" => return Ok("video/webm"),
        "video/quicktime" | "mov" => return Ok("video/quicktime"),
        "video/x-matroska" | "mkv" => return Ok("video/x-matroska"),
        _ => {}
    }
    if let Some(ext) = file_path
        .and_then(|p| p.extension())
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
    {
        return match ext.as_str() {
            "zip" => Ok("application/zip"),
            "7z" => Ok("application/x-7z-compressed"),
            "rar" => Ok("application/vnd.rar"),
            "tar" => Ok("application/x-tar"),
            "gz" | "tgz" => Ok("application/gzip"),
            "png" => Ok("image/png"),
            "jpg" | "jpeg" => Ok("image/jpeg"),
            "webp" => Ok("image/webp"),
            "gif" => Ok("image/gif"),
            "psd" => Ok("image/vnd.adobe.photoshop"),
            "psb" => Ok("application/x-photoshop-large"),
            "dwg" => Ok("image/vnd.dwg"),
            "dxf" => Ok("image/vnd.dxf"),
            "heic" => Ok("image/heic"),
            "heif" => Ok("image/heif"),
            "avif" => Ok("image/avif"),
            "jxl" => Ok("image/jxl"),
            "svg" => Ok("image/svg+xml"),
            "ico" => Ok("image/x-icon"),
            "tiff" | "tif" => Ok("image/tiff"),
            "bmp" => Ok("image/bmp"),
            "exr" => Ok("image/x-exr"),
            "hdr" => Ok("image/vnd.radiance"),
            "dng" => Ok("image/x-adobe-dng"),
            "cr2" => Ok("image/x-canon-cr2"),
            "cr3" => Ok("image/x-canon-cr3"),
            "nef" => Ok("image/x-nikon-nef"),
            "arw" => Ok("image/x-sony-arw"),
            "orf" => Ok("image/x-olympus-orf"),
            "rw2" => Ok("image/x-panasonic-rw2"),
            "raf" => Ok("image/x-fuji-raf"),
            "pdf" => Ok("application/pdf"),
            "ofd" => Ok("application/ofd"),
            "docx" => Ok("application/vnd.openxmlformats-officedocument.wordprocessingml.document"),
            "xlsx" => Ok("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"),
            "pptx" => Ok("application/vnd.openxmlformats-officedocument.presentationml.presentation"),
            "doc" => Ok("application/msword"),
            "xls" => Ok("application/vnd.ms-excel"),
            "ppt" => Ok("application/vnd.ms-powerpoint"),
            "wps" => Ok("application/vnd.ms-works"),
            "et" => Ok("application/vnd.ms-excel.et"),
            "dps" => Ok("application/vnd.ms-powerpoint.dps"),
            "rtf" => Ok("application/rtf"),
            "epub" => Ok("application/epub+zip"),
            "html" => Ok("text/html; charset=utf-8"),
            "txt" => Ok("text/plain; charset=utf-8"),
            "md" => Ok("text/markdown; charset=utf-8"),
            "csv" => Ok("text/csv; charset=utf-8"),
            "vcf" => Ok("text/vcard; charset=utf-8"),
            "mp3" => Ok("audio/mpeg"),
            "flac" => Ok("audio/flac"),
            "m4a" => Ok("audio/mp4"),
            "wav" => Ok("audio/wav"),
            "ogg" => Ok("audio/ogg"),
            "opus" => Ok("audio/opus"),
            "mp4" => Ok("video/mp4"),
            "webm" => Ok("video/webm"),
            "mov" => Ok("video/quicktime"),
            "mkv" => Ok("video/x-matroska"),
            _ => Err("不支持的分享文件格式，已禁止可执行程序或脚本，请使用常见图片、设计/CAD/RAW、文档、音视频或压缩包".to_string()),
        };
    }
    if lower.is_empty() {
        Ok("image/png")
    } else {
        Err("不支持的分享文件格式，已禁止可执行程序或脚本，请使用常见图片、设计/CAD/RAW、文档、音视频或压缩包".to_string())
    }
}

fn official_share_tokens_path(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join("official_cloud_shares.json")
}

fn load_official_share_tokens(app_data_dir: &Path) -> HashMap<String, String> {
    let path = official_share_tokens_path(app_data_dir);
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<HashMap<String, String>>(&raw).ok())
        .unwrap_or_default()
}

fn save_official_share_token(app_data_dir: &Path, short_id: &str, manage_token: &str) {
    if short_id.trim().is_empty() || manage_token.trim().is_empty() {
        return;
    }
    let mut map = load_official_share_tokens(app_data_dir);
    if map.len() >= MAX_STORED_SHARE_TOKENS && !map.contains_key(short_id) {
        if let Some(first_key) = map.keys().next().cloned() {
            map.remove(&first_key);
        }
    }
    map.insert(short_id.trim().to_string(), manage_token.trim().to_string());
    if let Ok(bytes) = serde_json::to_vec(&map) {
        let _ = fs::create_dir_all(app_data_dir);
        let target = official_share_tokens_path(app_data_dir);
        let tmp = app_data_dir.join(format!(
            ".official_cloud_shares_{}.tmp",
            uuid::Uuid::new_v4().simple()
        ));
        if fs::write(&tmp, &bytes).is_ok() && fs::rename(&tmp, &target).is_err() {
            let _ = fs::remove_file(&target);
            let _ = fs::rename(&tmp, &target);
        }
    }
}

fn remove_official_share_token(app_data_dir: &Path, short_id: &str) {
    let mut map = load_official_share_tokens(app_data_dir);
    if map.remove(short_id.trim()).is_some() {
        if let Ok(bytes) = serde_json::to_vec(&map) {
            let _ = fs::write(official_share_tokens_path(app_data_dir), &bytes);
        }
    }
}

fn parse_official_share_error_text(status: reqwest::StatusCode, raw_text: &str) -> String {
    let trimmed = raw_text.trim();
    if let Ok(json) = serde_json::from_str::<serde_json::Value>(trimmed) {
        if let Some(msg) = json
            .get("error")
            .or_else(|| json.get("message"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return msg.to_string();
        }
    }
    if status == reqwest::StatusCode::PAYLOAD_TOO_LARGE {
        "单次官方云分享文件大小不能超过 20 MB".to_string()
    } else if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
        "操作过于频繁，请稍候几秒再试".to_string()
    } else if status == reqwest::StatusCode::FORBIDDEN {
        "无权执行该分享操作，请确认访问凭证或登录状态".to_string()
    } else if status == reqwest::StatusCode::NOT_FOUND || status == reqwest::StatusCode::GONE {
        "该云端短链不存在或已过期失效".to_string()
    } else {
        format!("云端分享服务暂时不可用（状态码 {status}），请稍后重试")
    }
}

struct PreparedOfficialShareUpload {
    server_base_url: String,
    bearer_token: Option<String>,
    app_data_dir: PathBuf,
    title: String,
    mime_type: &'static str,
    password: String,
    expires_hours: u32,
    allow_download: bool,
    folder_slug_opt: Option<String>,
    copy_after: bool,
    width: u32,
    height: u32,
    media_bytes: Vec<u8>,
}

/// 1-click zero-config upload to PinShot's official hosted cloud share hub (`fwpt.cn/pinshot-api`).
/// Accepts either a framed binary payload (`[u32_le meta_len][json_meta][rgba_or_file_bytes]`)
/// or a JSON invoke body referencing a local `filePath` (e.g. MP4 / GIF / PDF / image up to 20 MB).
#[tauri::command]
pub async fn upload_official_cloud_share_binary(
    app: AppHandle,
    request: tauri::ipc::Request<'_>,
) -> Result<OfficialCloudShareResult, String> {
    enum IncomingShareBody {
        Raw(Vec<u8>),
        Json(Box<OfficialShareBinaryMeta>),
    }

    let incoming = match request.body() {
        tauri::ipc::InvokeBody::Raw(bytes) => IncomingShareBody::Raw(bytes.clone()),
        tauri::ipc::InvokeBody::Json(val) => {
            let parsed: OfficialShareBinaryMeta = serde_json::from_value(val.clone())
                .map_err(|e| format!("解析官方云分享参数失败: {e}"))?;
            IncomingShareBody::Json(Box::new(parsed))
        }
    };

    let app_prep = app.clone();
    let PreparedOfficialShareUpload {
        server_base_url,
        bearer_token,
        app_data_dir,
        title,
        mime_type,
        password,
        expires_hours,
        allow_download,
        folder_slug_opt,
        copy_after,
        width,
        height,
        media_bytes,
    } = tauri::async_runtime::spawn_blocking(move || -> Result<PreparedOfficialShareUpload, String> {
        let st = app_prep.state::<AppState>();
        let server_base_url = st
            .effective_license_server_url()
            .trim_end_matches('/')
            .to_string();
        let bearer_token = st
            .load_fwpt_account_session()
            .map(|s| s.access_token)
            .filter(|t| !t.trim().is_empty());
        let app_data_dir = st.app_data_dir.clone();

        let (meta, raw_payload): (OfficialShareBinaryMeta, Vec<u8>) = match incoming {
            IncomingShareBody::Raw(raw_bytes) => {
                let (meta_slice, payload_slice) = parse_framed_binary_payload(&raw_bytes)?;
                let parsed_meta = if meta_slice.is_empty() {
                    OfficialShareBinaryMeta::default()
                } else {
                    serde_json::from_slice(meta_slice)
                        .map_err(|e| format!("解析云分享元数据头失败: {e}"))?
                };
                (parsed_meta, payload_slice.to_vec())
            }
            IncomingShareBody::Json(m) => (*m, Vec::new()),
        };

        let opts = meta.options.clone().unwrap_or_default();
        let eff_title = meta
            .title
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(opts.title.as_str())
            .trim();
        let clean_title = if eff_title.is_empty() {
            "瞬贴云端分享".to_string()
        } else {
            eff_title.chars().take(120).collect()
        };
        let raw_mime = meta
            .mime_type
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(opts.mime_type.as_str());
        let clean_password = meta
            .password
            .as_deref()
            .unwrap_or(opts.password.as_str())
            .trim()
            .to_string();
        let raw_expires = meta.expires_hours.unwrap_or(if opts.expires_hours > 0 {
            opts.expires_hours
        } else {
            168
        });
        let clamped_expires = raw_expires.clamp(1, 720);
        let eff_allow_download = meta.allow_download.unwrap_or(if meta.options.is_some() {
            opts.allow_download
        } else {
            true
        });
        let raw_folder = meta
            .folder_slug
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(opts.folder_slug.as_str());
        let folder_slug_opt = sanitize_share_folder_slug(raw_folder)?;
        let copy_after = meta.copy_to_clipboard.unwrap_or(if meta.options.is_some() {
            opts.copy_to_clipboard
        } else {
            true
        });

        let mut final_w = meta.width.unwrap_or(opts.width);
        let mut final_h = meta.height.unwrap_or(opts.height);

        let (resolved_mime, bytes): (&'static str, Vec<u8>) = if let Some(fp) = meta
            .file_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let candidate = st
                .resolve_existing_media_path(fp, CaptureHistoryKind::Recording)
                .or_else(|| st.resolve_existing_media_path(fp, CaptureHistoryKind::Screenshot))
                .or_else(|| st.resolve_existing_media_path(fp, CaptureHistoryKind::Gif))
                .unwrap_or_else(|| PathBuf::from(fp));
            if !candidate.is_file() {
                return Err("待分享的本地文件不存在或已被移除".to_string());
            }
            let file_meta =
                fs::metadata(&candidate).map_err(|e| format!("读取待分享文件信息失败: {e}"))?;
            if file_meta.len() == 0 {
                return Err("待分享的文件内容为空".to_string());
            }
            if file_meta.len() > MAX_OFFICIAL_SHARE_UPLOAD_BYTES as u64 {
                return Err("官方云闪传单文件上限为 20 MB，请先压缩或裁剪后再分享".to_string());
            }
            let mime = normalize_official_share_mime(raw_mime, Some(&candidate))?;
            let file_bytes =
                fs::read(&candidate).map_err(|e| format!("读取待分享文件内容失败: {e}"))?;
            if (final_w == 0 || final_h == 0) && mime.starts_with("image/") {
                if let Ok(decoded) = decode_image_file(&candidate) {
                    final_w = decoded.width;
                    final_h = decoded.height;
                }
            }
            (mime, file_bytes)
        } else {
            if raw_payload.is_empty() {
                return Err("缺少待分享的媒体数据".to_string());
            }
            let mime = normalize_official_share_mime(raw_mime, None)?;
            let pix_fmt = meta
                .pixel_format
                .as_deref()
                .map(str::trim)
                .unwrap_or("")
                .to_ascii_lowercase();
            let is_passthrough_file = !matches!(mime, "image/png" | "image/jpeg" | "image/webp")
                || pix_fmt == "raw_file"
                || (matches!(pix_fmt.as_str(), "png" | "jpeg" | "jpg" | "webp")
                    && meta.beautify.as_ref().is_none_or(|b| !b.enabled));

            if is_passthrough_file {
                if raw_payload.len() > MAX_OFFICIAL_SHARE_UPLOAD_BYTES {
                    return Err("官方云闪传单文件上限为 20 MB，请先压缩后再分享".to_string());
                }
                (mime, raw_payload)
            } else {
                let mut decoded = decode_binary_image_payload(
                    &raw_payload,
                    meta.pixel_format.as_deref(),
                    meta.width,
                    meta.height,
                )?;
                if let Some(bcfg) = meta.beautify.filter(|b| b.enabled) {
                    let (rgba, bw, bh) = render_beautified_rgba(
                        &decoded.rgba,
                        decoded.width,
                        decoded.height,
                        &bcfg,
                    )?;
                    decoded = RgbaFrame::new(bw, bh, rgba).map_err(|e| e.to_string())?;
                }
                final_w = decoded.width;
                final_h = decoded.height;
                let (enc_fmt, out_mime) = match mime {
                    "image/jpeg" => (ImageExportFormat::Jpeg, "image/jpeg"),
                    "image/webp" => (ImageExportFormat::Webp, "image/webp"),
                    _ => (ImageExportFormat::Png, "image/png"),
                };
                let encoded = encode_rgba_image(&decoded, enc_fmt, 92)
                    .map_err(|e| format!("编码分享图像失败: {e}"))?;
                if encoded.len() > MAX_OFFICIAL_SHARE_UPLOAD_BYTES {
                    return Err("编码后的分享图片超过 20 MB 上限，请适当缩小尺寸".to_string());
                }
                (out_mime, encoded)
            }
        };

        Ok(PreparedOfficialShareUpload {
            server_base_url,
            bearer_token,
            app_data_dir,
            title: clean_title,
            mime_type: resolved_mime,
            password: clean_password,
            expires_hours: clamped_expires,
            allow_download: eff_allow_download,
            folder_slug_opt,
            copy_after,
            width: final_w,
            height: final_h,
            media_bytes: bytes,
        })
    })
    .await
    .map_err(|e| format!("准备云端分享任务异常: {e}"))??;

    let b64_data = base64::engine::general_purpose::STANDARD.encode(&media_bytes);
    let body_json = serde_json::json!({
        "title": title,
        "mimeType": mime_type,
        "dataBase64": b64_data,
        "password": password,
        "expiresHours": expires_hours,
        "allowDownload": allow_download,
        "folderSlug": folder_slug_opt.clone().unwrap_or_default(),
        "width": width,
        "height": height,
    });

    let client = build_upload_client(90)?;
    let upload_url = format!("{server_base_url}/api/v1/shares/upload");
    let mut req = client.post(&upload_url).json(&body_json);
    if let Some(tok) = bearer_token.as_deref() {
        if let Ok(hv) = validate_custom_header_value(&format!("Bearer {tok}")) {
            req = req.header(reqwest::header::AUTHORIZATION, hv);
        }
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("连接官方云分享服务失败，请检查网络连接 ({e})"))?;
    let status = resp.status();
    let resp_bytes = read_bounded_bytes(resp, 512 * 1024).await?;
    let resp_text = String::from_utf8_lossy(&resp_bytes);
    if !status.is_success() {
        return Err(parse_official_share_error_text(status, &resp_text));
    }

    let parsed: OfficialShareApiUploadResp = serde_json::from_str(&resp_text)
        .map_err(|_| "解析官方云分享响应数据失败".to_string())?;
    if !parsed.ok || parsed.short_id.trim().is_empty() || parsed.share_url.trim().is_empty() {
        return Err(parsed
            .error
            .unwrap_or_else(|| "云端分享创建未成功，请稍后重试".to_string()));
    }

    let short_id_save = parsed.short_id.clone();
    let manage_tok_save = parsed.manage_token.clone();
    let share_url_copy = parsed.share_url.clone();
    let copied_to_clipboard = tauri::async_runtime::spawn_blocking(move || {
        save_official_share_token(&app_data_dir, &short_id_save, &manage_tok_save);
        if copy_after {
            copy_text_to_clipboard(&share_url_copy).is_ok()
        } else {
            false
        }
    })
    .await
    .unwrap_or(false);

    Ok(OfficialCloudShareResult {
        short_id: parsed.short_id,
        share_url: parsed.share_url,
        raw_url: parsed.raw_url,
        folder_url: parsed.folder_url,
        folder_slug: parsed.folder_slug.or(folder_slug_opt),
        manage_token: parsed.manage_token,
        expires_at: parsed.expires_at,
        size_bytes: if parsed.size_bytes > 0 {
            parsed.size_bytes
        } else {
            media_bytes.len() as u64
        },
        mime_type: if parsed.mime_type.is_empty() {
            mime_type.to_string()
        } else {
            parsed.mime_type
        },
        copied_to_clipboard,
    })
}

/// Queries live view count and numbered spatial pin comments (`#1`, `#2`...) for an official share link.
#[tauri::command]
pub async fn get_official_cloud_share_stats(
    app: AppHandle,
    short_id: String,
    manage_token: Option<String>,
) -> Result<OfficialCloudShareStats, String> {
    let clean_id = sanitize_share_short_id(&short_id)?;
    let app_prep = app.clone();
    let id_lookup = clean_id.clone();
    let (server_base_url, bearer_token, resolved_manage_token) =
        tauri::async_runtime::spawn_blocking(move || {
            let st = app_prep.state::<AppState>();
            let base = st
                .effective_license_server_url()
                .trim_end_matches('/')
                .to_string();
            let bearer = st
                .load_fwpt_account_session()
                .map(|s| s.access_token)
                .filter(|t| !t.trim().is_empty());
            let tok = manage_token
                .map(|t| t.trim().to_string())
                .filter(|t| !t.is_empty())
                .or_else(|| {
                    load_official_share_tokens(&st.app_data_dir)
                        .get(&id_lookup)
                        .cloned()
                });
            (base, bearer, tok)
        })
        .await
        .map_err(|e| format!("读取分享凭证异常: {e}"))?;

    let client = build_upload_client(20)?;
    let url = format!("{server_base_url}/api/v1/shares/{clean_id}/stats");
    let mut req = client.get(&url);
    if let Some(tok) = resolved_manage_token.as_deref() {
        if let Ok(hv) = validate_custom_header_value(tok) {
            req = req.header("X-Manage-Token", hv);
        }
    }
    if let Some(bearer) = bearer_token.as_deref() {
        if let Ok(hv) = validate_custom_header_value(&format!("Bearer {bearer}")) {
            req = req.header(reqwest::header::AUTHORIZATION, hv);
        }
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("获取分享浏览统计与批注失败 ({e})"))?;
    let status = resp.status();
    let resp_bytes = read_bounded_bytes(resp, 512 * 1024).await?;
    let resp_text = String::from_utf8_lossy(&resp_bytes);
    if !status.is_success() {
        return Err(parse_official_share_error_text(status, &resp_text));
    }

    serde_json::from_str::<OfficialCloudShareStats>(&resp_text)
        .map_err(|e| format!("解析分享统计与空间锚点批注失败: {e}"))
}

/// Permanently deletes an official hosted cloud share using its local `manageToken` or OneID owner session.
#[tauri::command]
pub async fn delete_official_cloud_share(
    app: AppHandle,
    short_id: String,
    manage_token: Option<String>,
) -> Result<bool, String> {
    let clean_id = sanitize_share_short_id(&short_id)?;
    let app_prep = app.clone();
    let id_lookup = clean_id.clone();
    let (server_base_url, bearer_token, resolved_manage_token, app_data_dir) =
        tauri::async_runtime::spawn_blocking(move || {
            let st = app_prep.state::<AppState>();
            let base = st
                .effective_license_server_url()
                .trim_end_matches('/')
                .to_string();
            let bearer = st
                .load_fwpt_account_session()
                .map(|s| s.access_token)
                .filter(|t| !t.trim().is_empty());
            let tok = manage_token
                .map(|t| t.trim().to_string())
                .filter(|t| !t.is_empty())
                .or_else(|| {
                    load_official_share_tokens(&st.app_data_dir)
                        .get(&id_lookup)
                        .cloned()
                });
            (base, bearer, tok, st.app_data_dir.clone())
        })
        .await
        .map_err(|e| format!("读取分享删除凭证异常: {e}"))?;

    let client = build_upload_client(20)?;
    let url = format!("{server_base_url}/api/v1/shares/{clean_id}");
    let mut req = client.delete(&url);
    if let Some(tok) = resolved_manage_token.as_deref() {
        if let Ok(hv) = validate_custom_header_value(tok) {
            req = req.header("X-Manage-Token", hv);
        }
    }
    if let Some(bearer) = bearer_token.as_deref() {
        if let Ok(hv) = validate_custom_header_value(&format!("Bearer {bearer}")) {
            req = req.header(reqwest::header::AUTHORIZATION, hv);
        }
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("请求销毁云端分享短链失败 ({e})"))?;
    let status = resp.status();
    let resp_bytes = read_bounded_bytes(resp, 128 * 1024).await?;
    let resp_text = String::from_utf8_lossy(&resp_bytes);
    if !status.is_success() {
        return Err(parse_official_share_error_text(status, &resp_text));
    }

    let id_cleanup = clean_id.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        remove_official_share_token(&app_data_dir, &id_cleanup);
    })
    .await;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_custom_http_header_names_and_values() {
        assert_eq!(
            validate_custom_header_name("").unwrap(),
            reqwest::header::AUTHORIZATION
        );
        assert_eq!(
            validate_custom_header_name("X-API-Key").unwrap().as_str(),
            "x-api-key"
        );
        assert!(validate_custom_header_name("Bad Header").is_err());
        assert!(validate_custom_header_name("中文头").is_err());

        assert!(validate_custom_header_value("Bearer tok_123").is_ok());
        assert!(validate_custom_header_value("line1\r\nline2").is_err());
    }

    #[test]
    fn joins_remote_prefix_cleanly() {
        assert_eq!(join_remote_prefix("pinshot", "videos"), "pinshot/videos");
        assert_eq!(
            join_remote_prefix("/pinshot/", "/clipboard/images/"),
            "pinshot/clipboard/images"
        );
        assert_eq!(join_remote_prefix("", "images"), "images");
        assert_eq!(join_remote_prefix("pinshot", ""), "pinshot");
        assert_eq!(join_remote_prefix("", ""), "");
    }

    #[test]
    fn normalizes_official_share_mimes_and_rejects_executables() {
        assert_eq!(normalize_official_share_mime("image/png", None), Ok("image/png"));
        assert_eq!(normalize_official_share_mime("video/mp4", None), Ok("video/mp4"));
        assert_eq!(
            normalize_official_share_mime("", Some(Path::new("report.PDF"))),
            Ok("application/pdf")
        );
        assert_eq!(
            normalize_official_share_mime("text/html", None),
            Ok("text/html; charset=utf-8")
        );
        assert_eq!(
            normalize_official_share_mime("image/svg+xml", None),
            Ok("image/svg+xml")
        );
        assert_eq!(
            normalize_official_share_mime("", Some(Path::new("blueprint.dxf"))),
            Ok("image/vnd.dxf")
        );
        assert_eq!(
            normalize_official_share_mime("", Some(Path::new("archive.7z"))),
            Ok("application/x-7z-compressed")
        );
        assert_eq!(
            normalize_official_share_mime("", Some(Path::new("track.flac"))),
            Ok("audio/flac")
        );
        assert!(normalize_official_share_mime("application/x-msdownload", None).is_err());
        assert!(normalize_official_share_mime("application/javascript", None).is_err());
        assert!(normalize_official_share_mime("", Some(Path::new("payload.exe"))).is_err());
    }
}
