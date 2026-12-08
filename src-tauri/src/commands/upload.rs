use crate::commands::capture::{
    clamp_rect_to_bounds, decode_binary_image_payload, extract_raw_ipc_bytes,
    parse_framed_binary_payload, spawn_post_capture_housekeeping,
};
use crate::state::AppState;
use crate::windows;
use pinshot_core::{
    build_public_asset_url, build_webdav_put_url, extract_json_dot_path, format_export_file_name,
    format_uploaded_link, is_safe_http_url, normalize_object_key, render_beautified_rgba,
    sha256_hex, sign_s3_put_request, BeautifyConfig, CaptureHistoryKind, ImageExportFormat,
    ImageUploadConfig, ImageUploadProvider, ImageUploadResult, ProFeatureKey, RectArea,
    S3SigV4Input, UploadLinkFormat, APP_VERSION,
};
use pinshot_platform::{
    copy_text_to_clipboard, crop_rgba, decode_image_file, encode_rgba_image, RgbaFrame,
};
use reqwest::header::{HeaderName, HeaderValue};
use serde::Deserialize;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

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
        .map_err(|_| "图床鉴权密钥包含无效控制字符或换行，请重新输入".to_string())
}

async fn ensure_cloud_upload_pro(app: &AppHandle, preserve_capture: bool) -> Result<(), String> {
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
            if let Ok(mut preserved) = st.active_capture_preserved.lock() {
                *preserved = true;
            }
        }
    })
    .await;
    let _ = windows::open_paywall_window(app);
    Err("云端图床自动上传为专业版功能，请先升级专业版".to_string())
}

fn ensure_upload_configured_fast(state: &AppState) -> Result<(), String> {
    let cfg = state
        .settings
        .lock()
        .map(|s| s.image_upload.clone())
        .unwrap_or_default();
    if !cfg.enabled {
        return Err("尚未开启云端图床上传，请先在「设置 → 云端图床」中开启并保存配置".to_string());
    }
    if cfg.provider == ImageUploadProvider::None {
        return Err("请先在「设置 → 云端图床」中选择存储服务类型".to_string());
    }
    if !is_safe_http_url(cfg.endpoint.trim()) {
        return Err("图床服务地址必须以 https:// 或 http:// 开头".to_string());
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
    .map_err(|e| format!("读取图床配置异常: {e}"))?;

    let cfg = settings.image_upload;
    if require_enabled && !cfg.enabled {
        return Err("尚未开启云端图床上传，请先在「设置 → 云端图床」中开启并保存配置".to_string());
    }
    if cfg.provider == ImageUploadProvider::None {
        return Err("请先在「设置 → 云端图床」中选择存储服务类型".to_string());
    }
    let endpoint = cfg.endpoint.trim().to_string();
    if !is_safe_http_url(&endpoint) {
        return Err("图床服务地址必须以 https:// 或 http:// 开头".to_string());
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

    let base_stem = format_export_file_name(&settings.filename_template, file_name_hint, None, None);
    let uid = uuid::Uuid::new_v4().simple().to_string();
    let file_name = format!("{base_stem}_{}.{ext}", &uid[..6]);
    let byte_size = image_bytes.len() as u64;

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(25))
        .user_agent(format!("PinShot-Desktop/{APP_VERSION}"))
        .build()
        .map_err(|e| format!("初始化上传网络客户端失败: {e}"))?;

    let uploaded_url = match cfg.provider {
        ImageUploadProvider::Webdav => {
            let object_key = normalize_object_key(&cfg.path_prefix, &file_name);
            let put_url = build_webdav_put_url(&endpoint, &cfg.path_prefix, &file_name)?;
            let mut req = client
                .put(put_url.clone())
                .header(reqwest::header::CONTENT_TYPE, mime)
                .body(image_bytes);
            let user = cfg.access_key_or_user.trim();
            if !user.is_empty() {
                let pass = if secret.is_empty() {
                    None
                } else {
                    Some(secret.as_str())
                };
                req = req.basic_auth(user, pass);
            }
            let resp = req
                .send()
                .await
                .map_err(|e| format!("连接 WebDAV 服务失败，请检查网络与地址 ({e})"))?;
            let status = resp.status();
            if !status.is_success() {
                return Err(format!(
                    "WebDAV 上传失败（HTTP {status}），请检查目录权限与账号密码"
                ));
            }
            build_public_asset_url(&cfg.public_base_url, &put_url, &object_key)
        }
        ImageUploadProvider::S3Compatible => {
            let object_key = normalize_object_key(&cfg.path_prefix, &file_name);
            let payload_hash = sha256_hex(&image_bytes);
            let amz_date = chrono::Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
            let signed = sign_s3_put_request(&S3SigV4Input {
                method: "PUT",
                endpoint: &endpoint,
                bucket: &cfg.bucket,
                object_key: &object_key,
                region: &cfg.region,
                access_key: &cfg.access_key_or_user,
                secret_key: &secret,
                content_type: mime,
                payload_sha256_hex: &payload_hash,
                amz_date: &amz_date,
                path_style: cfg.path_style,
            })?;
            let resp = client
                .put(signed.url.clone())
                .header(reqwest::header::AUTHORIZATION, signed.authorization.as_str())
                .header("x-amz-date", signed.amz_date.as_str())
                .header("x-amz-content-sha256", signed.payload_hash.as_str())
                .header(reqwest::header::CONTENT_TYPE, mime)
                .body(image_bytes)
                .send()
                .await
                .map_err(|e| format!("连接对象存储服务失败，请检查网络与服务地址 ({e})"))?;
            let status = resp.status();
            if !status.is_success() {
                return Err(format!(
                    "对象存储上传失败（HTTP {status}），请检查存储桶、区域与访问密钥"
                ));
            }
            build_public_asset_url(&cfg.public_base_url, &signed.url, &object_key)
        }
        ImageUploadProvider::CustomHttp => {
            let form_field = if cfg.custom_form_field.trim().is_empty() {
                "file".to_string()
            } else {
                cfg.custom_form_field.trim().to_string()
            };
            let part = reqwest::multipart::Part::bytes(image_bytes)
                .file_name(file_name.clone())
                .mime_str(mime)
                .map_err(|e| format!("构建上传表单失败: {e}"))?;
            let form = reqwest::multipart::Form::new().part(form_field, part);
            let mut req = client.post(endpoint).multipart(form);
            if !secret.is_empty() {
                let header_name = validate_custom_header_name(&cfg.custom_header_name)?;
                let header_val = validate_custom_header_value(&secret)?;
                req = req.header(header_name, header_val);
            }
            let resp = req
                .send()
                .await
                .map_err(|e| format!("连接自定义图床服务失败，请检查网络与接口地址 ({e})"))?;
            let status = resp.status();
            let resp_text = resp.text().await.unwrap_or_default();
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
                    "图床已接收图片，但未能从返回内容中提取有效图片地址，请检查返回字段路径配置"
                        .to_string()
                })?
        }
        ImageUploadProvider::None => {
            return Err("请先在「设置 → 云端图床」中选择存储服务类型".to_string());
        }
    };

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
                "已上传图床并复制链接",
                &res.formatted_link,
                "success",
            );
        }
        Err(err) => {
            let st = app.state::<AppState>();
            windows::maybe_show_tray_toast(app, &st, "自动上传图床未完成", &err, "warning");
        }
    }
}

/// Saves non-secret cloud image upload configuration to `settings.json` and stores/clears
/// the optional upload credential exclusively inside the OS Keyring.
#[tauri::command]
pub async fn save_image_upload_config(
    app: AppHandle,
    mut config: ImageUploadConfig,
    secret: Option<String>,
    clear_secret: Option<bool>,
) -> Result<ImageUploadConfig, String> {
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
        return Err("图床服务地址必须以 https:// 或 http:// 开头".to_string());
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
        .map_err(|e| format!("保存图床配置线程异常: {e}"))??;

    let _ = app.emit("settings-updated", &updated_settings);
    Ok(saved_cfg)
}

/// Verifies the configured cloud image uploader by uploading a tiny 16×16 verification image.
#[tauri::command]
pub async fn test_image_upload_config(app: AppHandle) -> Result<ImageUploadResult, String> {
    ensure_cloud_upload_pro(&app, false).await?;

    let mut rgba = Vec::with_capacity(16 * 16 * 4);
    for _ in 0..(16 * 16) {
        rgba.extend_from_slice(&[8u8, 80u8, 224u8, 255u8]);
    }
    let sample = RgbaFrame::new(16, 16, rgba).map_err(|e| e.to_string())?;
    upload_rgba_internal(&app, &sample, "Test", false, false).await
}

/// Uploads an existing image history item to the configured cloud image host and copies the link.
#[tauri::command]
pub async fn upload_history_item(
    app: AppHandle,
    history_id: String,
) -> Result<ImageUploadResult, String> {
    ensure_cloud_upload_pro(&app, false).await?;

    let app_load = app.clone();
    let (frame, title) = tauri::async_runtime::spawn_blocking(move || -> Result<_, String> {
        let st = app_load.state::<AppState>();
        let item = st
            .history
            .lock()
            .map_err(|_| "history lock poisoned".to_string())?
            .iter()
            .find(|h| h.id == history_id)
            .cloned()
            .ok_or_else(|| "未找到目标历史记录".to_string())?;
        if matches!(item.kind, CaptureHistoryKind::Recording | CaptureHistoryKind::Gif) {
            return Err("视频或 GIF 记录暂不支持上传图床".to_string());
        }
        let decoded = decode_image_file(Path::new(&item.file_path))
            .map_err(|e| format!("读取历史图片失败: {e}"))?;
        Ok((decoded, item.title))
    })
    .await
    .map_err(|e| format!("读取历史图片线程异常: {e}"))??;

    let result = upload_rgba_with_active_config(&app, &frame, &title).await?;
    let st = app.state::<AppState>();
    windows::maybe_show_tray_toast(
        &app,
        &st,
        "已上传图床并复制链接",
        &result.formatted_link,
        "success",
    );
    Ok(result)
}

async fn finish_overlay_upload(
    app: AppHandle,
    frame: RgbaFrame,
    history_title: &str,
) -> Result<ImageUploadResult, String> {
    {
        let st = app.state::<AppState>();
        if let Ok(mut active) = st.active_capture.lock() {
            *active = None;
        }
    }
    windows::hide_overlay_window(&app);

    let frame_arc = Arc::new(frame);
    match upload_rgba_with_active_config(&app, &frame_arc, "Shot").await {
        Ok(result) => {
            spawn_post_capture_housekeeping(
                app,
                frame_arc,
                history_title.to_string(),
                CaptureHistoryKind::Screenshot,
                String::new(),
                None,
                Some((
                    "已上传图床并复制链接".to_string(),
                    result.formatted_link.clone(),
                    "success".to_string(),
                )),
                false,
            );
            Ok(result)
        }
        Err(err) => {
            spawn_post_capture_housekeeping(
                app,
                frame_arc,
                format!("{history_title}（本地备份）"),
                CaptureHistoryKind::Screenshot,
                String::new(),
                None,
                Some((
                    "上传图床失败（截图已保存到历史记录）".to_string(),
                    err.clone(),
                    "warning".to_string(),
                )),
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

    finish_overlay_upload(app, cropped, "截图并上传图床").await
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

    finish_overlay_upload(app, frame, "标注截图并上传图床").await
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
}
