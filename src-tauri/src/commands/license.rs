use crate::state::{AppState, StoredAccountSyncMeta, StoredFwptAccountSession};
use crate::windows;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use pinshot_core::{
    canonical_feature_tier_matrix, is_safe_http_url, verify_license_token,
    AccountEntitlementsSnapshot, AccountLicenseSummary, EntitlementStatus, FeatureTierSpec,
    FwptAccountProfile, InAppOrderSnapshot, InAppOrderStatusResult, LeaseHeartbeatResult,
    LocalFunnelMetrics, ProFeatureKey, APP_VERSION, DEFAULT_FWPT_AUTH_ISSUER,
    DEFAULT_FWPT_CLIENT_ID, DEFAULT_LICENSE_PUBLIC_KEY, LICENSE_PREFIX,
};
use pinshot_platform::{describe_local_device_label, now_epoch_ms};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const PKCE_CALLBACK_TIMEOUT_SECS: u64 = 180;
const ACCESS_TOKEN_REFRESH_MARGIN_MS: u64 = 60_000;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OnlineActivateRequest<'a> {
    license_code: &'a str,
    device_id: &'a str,
    device_label: String,
    platform: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    existing_license_token: Option<&'a str>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OnlineActivateResponse {
    #[serde(default)]
    ok: bool,
    #[serde(default)]
    stacked: bool,
    license_token: Option<String>,
    token: Option<String>,
    offline_token: Option<String>,
    error: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OnlineDeactivateRequest<'a> {
    device_id: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    license_code: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    license_token: Option<&'a str>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct OnlineDeactivateResponse {
    error: Option<String>,
}

#[derive(Serialize)]
struct OneIdAuthCodeTokenRequest<'a> {
    grant_type: &'a str,
    code: &'a str,
    client_id: &'a str,
    redirect_uri: &'a str,
    code_verifier: &'a str,
}

#[derive(Serialize)]
struct OneIdRefreshTokenRequest<'a> {
    grant_type: &'a str,
    client_id: &'a str,
    refresh_token: &'a str,
}

#[derive(Serialize)]
struct DirectLoginSubmitRequest<'a> {
    account: &'a str,
    password: &'a str,
    client_id: &'a str,
    redirect_uri: &'a str,
    state: &'a str,
    code_challenge: &'a str,
    scope: &'a str,
    csrf_token: &'a str,
}

#[derive(Serialize)]
struct DirectRegisterSubmitRequest<'a> {
    username: &'a str,
    password: &'a str,
    email: &'a str,
    phone: &'a str,
    client_id: &'a str,
    redirect_uri: &'a str,
    state: &'a str,
    code_challenge: &'a str,
    scope: &'a str,
    csrf_token: &'a str,
}

#[derive(Deserialize, Default)]
struct DirectAuthSubmitResponse {
    #[serde(default)]
    code: i32,
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    redirect_to: Option<String>,
}

#[derive(Deserialize, Default)]
struct OneIdTokenUser {
    #[serde(default)]
    sub: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    email: String,
    #[serde(default)]
    role: String,
}

#[derive(Deserialize, Default)]
struct OneIdTokenResponse {
    access_token: Option<String>,
    refresh_token: Option<String>,
    expires_in: Option<u64>,
    user: Option<OneIdTokenUser>,
    error: Option<String>,
    error_description: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AccountActivateDeviceRequest<'a> {
    device_id: &'a str,
    device_label: String,
    platform: &'static str,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct AccountActivateDeviceResponse {
    ok: bool,
    activated: bool,
    has_active_license: bool,
    license_token: Option<String>,
    token: Option<String>,
    error_code: Option<String>,
    error: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct AccountEntitlementsApiResponse {
    ok: bool,
    licenses: Vec<AccountLicenseSummary>,
    synced_at: u64,
    error: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AccountClaimCodeRequest<'a> {
    license_code: &'a str,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct AccountClaimCodeResponse {
    ok: bool,
    message: Option<String>,
    error: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AccountUnbindDeviceRequest<'a> {
    license_id: &'a str,
    device_id_hash: &'a str,
    current_device_id: &'a str,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct AccountUnbindDeviceResponse {
    ok: bool,
    licenses: Vec<AccountLicenseSummary>,
    synced_at: u64,
    error: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LeaseHeartbeatRequest<'a> {
    license_token: &'a str,
    device_id: &'a str,
    device_label: String,
    platform: &'static str,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct LeaseHeartbeatApiResponse {
    ok: bool,
    action: String,
    lease_expires_at: u64,
    license_token: Option<String>,
    token: Option<String>,
    active_device_count: Option<u32>,
    max_devices: Option<u32>,
    reason: Option<String>,
    error: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CreateOrderApiRequest<'a> {
    plan_id: &'a str,
    pay_channel: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    contact_email: Option<&'a str>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct ServerOrderPayload {
    order_id: String,
    plan_id: String,
    plan_name: String,
    amount_yuan: Option<serde_json::Value>,
    pay_channel: String,
    status: String,
    guest_access_token: Option<String>,
    payment_tip: Option<String>,
    payment_instruction: Option<String>,
    license_code: Option<String>,
    created_at: u64,
    expires_at: u64,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct CreateOrderApiResponse {
    ok: bool,
    guest_access_token: Option<String>,
    order: Option<ServerOrderPayload>,
    error: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct GetOrderApiResponse {
    ok: bool,
    order: Option<ServerOrderPayload>,
    license_code: Option<String>,
    error: Option<String>,
}

fn format_amount_yuan(value: Option<&serde_json::Value>) -> String {
    match value {
        Some(serde_json::Value::String(s)) => s.trim().to_string(),
        Some(serde_json::Value::Number(n)) => {
            if let Some(i) = n.as_i64() {
                format!("{i}.00")
            } else if let Some(f) = n.as_f64() {
                format!("{f:.2}")
            } else {
                n.to_string()
            }
        }
        _ => String::new(),
    }
}

fn sha256_hex(raw: &str) -> String {
    let digest = Sha256::digest(raw.as_bytes());
    let mut out = String::with_capacity(64);
    for byte in digest {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn build_no_redirect_http_client(timeout_secs: u64) -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(format!("PinShot-Desktop/{APP_VERSION}"))
        .build()
        .map_err(|e| format!("初始化网络客户端失败: {e}"))
}

fn extract_cookie_value<'a>(
    set_cookie_headers: impl Iterator<Item = &'a str>,
    cookie_name: &str,
) -> Option<String> {
    let prefix = format!("{cookie_name}=");
    for raw in set_cookie_headers {
        let first_part = raw.split(';').next().unwrap_or("").trim();
        if let Some(val) = first_part.strip_prefix(&prefix) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

fn extract_auth_code_from_redirect_url(
    redirect_url: &str,
    expected_state: &str,
) -> Result<String, String> {
    let trimmed = redirect_url.trim();
    let query = trimmed
        .split_once('?')
        .map(|(_, q)| q.split('#').next().unwrap_or(q))
        .ok_or_else(|| "FWPT 认证中心未返回有效的回调参数".to_string())?;
    let mut params = HashMap::new();
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        if let Some((k, v)) = pair.split_once('=') {
            params.insert(
                percent_decode_query_component(k),
                percent_decode_query_component(v),
            );
        }
    }
    if let Some(err_code) = params.get("error").filter(|s| !s.trim().is_empty()) {
        let desc = params
            .get("error_description")
            .cloned()
            .unwrap_or_else(|| err_code.clone());
        return Err(format!("FWPT 账号登录失败: {desc}"));
    }
    let state = params.get("state").map(String::as_str).unwrap_or("");
    if !constant_time_eq_str(state, expected_state) {
        return Err("登录状态校验失败，请重试".to_string());
    }
    let code = params
        .get("code")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "FWPT 认证中心未返回授权码，请重试".to_string())?;
    Ok(code)
}

fn constant_time_eq_str(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in ab.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn parse_http_host_header(raw_http: &str) -> Option<String> {
    for line in raw_http.lines().skip(1) {
        if line.is_empty() {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("host") {
                return Some(v.trim().to_string());
            }
        }
    }
    None
}

fn build_http_client(timeout_secs: u64) -> Result<reqwest::Client, String> {
    let same_origin_policy = reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 5 {
            return attempt.stop();
        }
        let next = attempt.url();
        if next.scheme() != "https"
            && !(cfg!(any(debug_assertions, test))
                && next.scheme() == "http"
                && matches!(next.host_str(), Some("127.0.0.1") | Some("localhost")))
        {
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
        .map_err(|e| format!("初始化网络客户端失败: {e}"))
}

fn generate_pkce_pair() -> (String, String, String) {
    let mut verifier_bytes = Vec::with_capacity(48);
    verifier_bytes.extend_from_slice(uuid::Uuid::new_v4().as_bytes());
    verifier_bytes.extend_from_slice(uuid::Uuid::new_v4().as_bytes());
    verifier_bytes.extend_from_slice(uuid::Uuid::new_v4().as_bytes());
    let code_verifier = URL_SAFE_NO_PAD.encode(verifier_bytes);
    let challenge_digest = Sha256::digest(code_verifier.as_bytes());
    let code_challenge = URL_SAFE_NO_PAD.encode(challenge_digest);
    let state = URL_SAFE_NO_PAD.encode(uuid::Uuid::new_v4().as_bytes());
    (code_verifier, code_challenge, state)
}

fn percent_encode_query_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 16);
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

fn decode_hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn percent_decode_query_component(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                if let (Some(hi), Some(lo)) = (
                    decode_hex_nibble(bytes[i + 1]),
                    decode_hex_nibble(bytes[i + 2]),
                ) {
                    out.push((hi << 4) | lo);
                    i += 3;
                } else {
                    out.push(bytes[i]);
                    i += 1;
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn parse_http_request_target(raw_req: &str) -> Option<&str> {
    let first_line = raw_req.lines().next()?.trim();
    let mut parts = first_line.split_ascii_whitespace();
    let _method = parts.next()?;
    parts.next()
}

fn parse_callback_query(target: &str) -> Option<HashMap<String, String>> {
    let (path, query) = match target.split_once('?') {
        Some((p, q)) => (p, q),
        None => (target, ""),
    };
    if path != "/callback" {
        return None;
    }
    let mut params = HashMap::new();
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        if let Some((k, v)) = pair.split_once('=') {
            params.insert(
                percent_decode_query_component(k),
                percent_decode_query_component(v),
            );
        } else {
            params.insert(percent_decode_query_component(pair), String::new());
        }
    }
    Some(params)
}

async fn write_callback_http_response(socket: &mut TcpStream, status_line: &str, html: &str) {
    let body = html.as_bytes();
    let header = format!(
        "HTTP/1.1 {status_line}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = socket.write_all(header.as_bytes()).await;
    let _ = socket.write_all(body).await;
    let _ = socket.flush().await;
    let _ = socket.shutdown().await;
}

fn escape_html(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn callback_result_html(title: &str, message: &str, ok: bool) -> String {
    let accent = if ok { "#1D5CE0" } else { "#DC2626" };
    let icon_svg = if ok {
        "<svg width=\"24\" height=\"24\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2.6\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><polyline points=\"20 6 9 17 4 12\"/></svg>"
    } else {
        "<svg width=\"24\" height=\"24\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2.6\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><line x1=\"12\" y1=\"8\" x2=\"12\" y2=\"13\"/><circle cx=\"12\" cy=\"17\" r=\"0.8\" fill=\"currentColor\"/></svg>"
    };
    let safe_title = escape_html(title);
    let safe_message = escape_html(message);
    let auto_close = if ok {
        "<script>setTimeout(function(){try{window.close();}catch(e){}},1800);</script>"
    } else {
        ""
    };
    format!(
        "<!DOCTYPE html><html lang=\"zh-CN\"><head><meta charset=\"utf-8\"/><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"/><title>{safe_title} - 瞬贴 PinShot</title><style>body{{margin:0;min-height:100vh;display:flex;align-items:center;justify-content:center;font-family:-apple-system,BlinkMacSystemFont,'Segoe UI Variable','Segoe UI','PingFang SC','Microsoft YaHei',sans-serif;background:#F5F6F8;color:#0F172A;}}.card{{max-width:420px;width:calc(100% - 32px);padding:34px 30px;border-radius:18px;border:1px solid rgba(15,23,42,.08);background:#FFFFFF;box-shadow:0 1px 2px rgba(15,23,42,.04),0 18px 40px rgba(15,23,42,.08);text-align:center;}}.icon{{width:52px;height:52px;margin:0 auto 18px;border-radius:999px;background:{accent};color:#FFF;display:flex;align-items:center;justify-content:center;box-shadow:0 8px 20px rgba(29,92,224,.22);}}h1{{margin:0 0 10px;font-size:20px;font-weight:700;letter-spacing:-0.01em;}}p{{margin:0;font-size:14px;line-height:1.65;color:#475569;}}.foot{{margin-top:20px;font-size:12px;color:#94A3B8;}}</style></head><body><div class=\"card\"><div class=\"icon\">{icon_svg}</div><h1>{safe_title}</h1><p>{safe_message}</p><div class=\"foot\">瞬贴 PinShot · fwpt.cn</div></div>{auto_close}</body></html>"
    )
}

async fn wait_for_loopback_auth_code(
    listener: TcpListener,
    expected_state: &str,
    cancel: Arc<tokio::sync::Notify>,
) -> Result<String, String> {
    let expected_port = listener.local_addr().ok().map(|a| a.port());
    let deadline = Instant::now() + Duration::from_secs(PKCE_CALLBACK_TIMEOUT_SECS);
    loop {
        let now = Instant::now();
        if now >= deadline {
            return Err("等待浏览器完成 FWPT 账号登录超时（180 秒），请重试".to_string());
        }
        let remaining = deadline.saturating_duration_since(now);
        let (mut socket, _) = tokio::select! {
            _ = cancel.notified() => {
                return Err("已取消本次 FWPT 账号登录".to_string());
            }
            accepted = tokio::time::timeout(remaining, listener.accept()) => {
                match accepted {
                    Ok(Ok(pair)) => pair,
                    Ok(Err(e)) => return Err(format!("本地登录回调监听异常: {e}")),
                    Err(_) => {
                        return Err("等待浏览器完成 FWPT 账号登录超时（180 秒），请重试".to_string());
                    }
                }
            }
        };

        let mut buf = [0u8; 8192];
        let n = match tokio::time::timeout(Duration::from_secs(5), socket.read(&mut buf)).await {
            Ok(Ok(read_n)) if read_n > 0 => read_n,
            _ => continue,
        };

        let req_text = String::from_utf8_lossy(&buf[..n]);
        if let Some(port) = expected_port {
            let expected_ip = format!("127.0.0.1:{port}");
            let expected_local = format!("localhost:{port}");
            let host_ok = parse_http_host_header(&req_text).is_some_and(|h| {
                h.eq_ignore_ascii_case(&expected_ip) || h.eq_ignore_ascii_case(&expected_local)
            });
            if !host_ok {
                let _ = socket
                    .write_all(b"HTTP/1.1 403 Forbidden\r\nConnection: close\r\n\r\n")
                    .await;
                continue;
            }
        }
        let Some(target) = parse_http_request_target(&req_text) else {
            let _ = socket
                .write_all(b"HTTP/1.1 400 Bad Request\r\nConnection: close\r\n\r\n")
                .await;
            continue;
        };

        let Some(params) = parse_callback_query(target) else {
            let _ = socket
                .write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n")
                .await;
            continue;
        };

        if let Some(err_code) = params.get("error").filter(|s| !s.trim().is_empty()) {
            let desc = params
                .get("error_description")
                .filter(|s| !s.trim().is_empty())
                .cloned()
                .unwrap_or_else(|| err_code.clone());
            let html = callback_result_html("登录未完成", &desc, false);
            write_callback_http_response(&mut socket, "400 Bad Request", &html).await;
            return Err(format!("FWPT 账号登录被拒绝或取消: {desc}"));
        }

        let got_state = params.get("state").map(String::as_str).unwrap_or("");
        if !constant_time_eq_str(got_state, expected_state) {
            let html = callback_result_html(
                "安全校验失败",
                "登录安全校验未通过，请回到瞬贴 PinShot 重新发起登录。",
                false,
            );
            write_callback_http_response(&mut socket, "400 Bad Request", &html).await;
            return Err("登录安全校验未通过，请重新发起登录".to_string());
        }

        let code = params
            .get("code")
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let Some(auth_code) = code else {
            let html = callback_result_html(
                "缺少授权码",
                "登录回调缺少有效授权码，请回到瞬贴 PinShot 重试。",
                false,
            );
            write_callback_http_response(&mut socket, "400 Bad Request", &html).await;
            return Err("登录回调缺少授权码".to_string());
        };

        let html = callback_result_html(
            "登录成功",
            "登录成功，正在返回瞬贴 PinShot，可关闭此标签页。",
            true,
        );
        write_callback_http_response(&mut socket, "200 OK", &html).await;
        return Ok(auth_code);
    }
}

fn extract_sync_meta(licenses: &[AccountLicenseSummary]) -> StoredAccountSyncMeta {
    let target = licenses
        .iter()
        .find(|l| l.status == "active")
        .or_else(|| licenses.first());
    match target {
        Some(lic) => StoredAccountSyncMeta {
            bound_devices_count: lic.active_devices_count,
            max_devices: lic.max_devices,
        },
        None => StoredAccountSyncMeta::default(),
    }
}

fn mark_current_device(licenses: &mut [AccountLicenseSummary], local_device_hash: &str) {
    for lic in licenses {
        for dev in &mut lic.devices {
            dev.is_current_device = dev.device_id_hash.eq_ignore_ascii_case(local_device_hash);
        }
    }
}

async fn ensure_fresh_access_token(app: &AppHandle) -> Result<StoredFwptAccountSession, String> {
    let app_load = app.clone();
    let session = tauri::async_runtime::spawn_blocking(move || {
        app_load.state::<AppState>().load_fwpt_account_session()
    })
    .await
    .map_err(|e| format!("读取 FWPT 账号会话线程异常: {e}"))?
    .ok_or_else(|| "尚未登录 FWPT 账号，请先点击「使用 FWPT 账号登录」".to_string())?;

    let now = now_epoch_ms();
    if !session.access_token.trim().is_empty()
        && session.expires_at > now.saturating_add(ACCESS_TOKEN_REFRESH_MARGIN_MS)
    {
        return Ok(session);
    }

    if session.refresh_token.trim().is_empty() {
        return Err("FWPT 账号登录态已过期，请重新登录".to_string());
    }

    let client = build_http_client(10)?;
    let token_url = format!("{DEFAULT_FWPT_AUTH_ISSUER}/token");
    let req_body = OneIdRefreshTokenRequest {
        grant_type: "refresh_token",
        client_id: DEFAULT_FWPT_CLIENT_ID,
        refresh_token: &session.refresh_token,
    };

    let resp = client
        .post(token_url)
        .json(&req_body)
        .send()
        .await
        .map_err(|e| format!("刷新 FWPT 账号登录态失败，请检查网络 ({e})"))?;

    let status = resp.status();
    let parsed: OneIdTokenResponse = resp.json().await.unwrap_or_default();
    if !status.is_success() {
        if status.as_u16() == 400 || status.as_u16() == 401 {
            let app_clr = app.clone();
            let ent = tauri::async_runtime::spawn_blocking(move || {
                let st = app_clr.state::<AppState>();
                st.clear_fwpt_account_session();
                st.resolve_entitlement_status()
            })
            .await
            .ok();
            if let Some(ent_status) = ent {
                let _ = app.emit("entitlement-updated", &ent_status);
            }
            return Err("FWPT 账号登录态已失效，请重新登录".to_string());
        }
        let detail = parsed
            .error_description
            .or(parsed.error)
            .unwrap_or_else(|| format!("HTTP {status}"));
        return Err(format!("刷新 FWPT 账号登录状态失败: {detail}"));
    }

    let access_token = parsed
        .access_token
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "登录服务未返回有效凭据，请重新登录".to_string())?;
    let refresh_token = parsed
        .refresh_token
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| session.refresh_token.clone());
    let expires_at =
        now_epoch_ms().saturating_add(parsed.expires_in.unwrap_or(900).saturating_mul(1000));
    let user = parsed.user.unwrap_or_default();

    let updated = StoredFwptAccountSession {
        sub: if user.sub.trim().is_empty() {
            session.sub
        } else {
            user.sub
        },
        name: if user.name.trim().is_empty() {
            session.name
        } else {
            user.name
        },
        email: if user.email.trim().is_empty() {
            session.email
        } else {
            user.email
        },
        role: if user.role.trim().is_empty() {
            session.role
        } else {
            user.role
        },
        access_token,
        refresh_token,
        expires_at,
    };

    let app_save = app.clone();
    let updated_clone = updated.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        app_save
            .state::<AppState>()
            .save_fwpt_account_session(&updated_clone)
    })
    .await
    .map_err(|e| format!("保存 FWPT 账号会话线程异常: {e}"))??;

    Ok(updated)
}

async fn sync_account_and_auto_activate(
    app: &AppHandle,
) -> Result<AccountEntitlementsSnapshot, String> {
    let session = ensure_fresh_access_token(app).await?;
    let app_ctx = app.clone();
    let (server_url, device_id) = tauri::async_runtime::spawn_blocking(move || {
        let st = app_ctx.state::<AppState>();
        (
            st.effective_license_server_url(),
            st.get_or_init_device_id(),
        )
    })
    .await
    .map_err(|e| format!("读取本地设备标识线程异常: {e}"))?;

    if !is_safe_http_url(&server_url) {
        return Err("授权服务器地址必须使用安全的 http:// 或 https:// 协议".to_string());
    }

    let base_url = server_url.trim_end_matches('/');
    let client = build_http_client(12)?;
    let device_label = describe_local_device_label();
    let local_device_hash = sha256_hex(&device_id);

    // 1. Auto-activate or refresh this machine under the user's best active license
    let activate_url = format!("{base_url}/api/v1/account/activate-device");
    let act_req = AccountActivateDeviceRequest {
        device_id: &device_id,
        device_label,
        platform: std::env::consts::OS,
    };
    let act_resp = client
        .post(activate_url)
        .bearer_auth(&session.access_token)
        .json(&act_req)
        .send()
        .await
        .map_err(|e| format!("连接瞬贴授权服务失败，请检查网络连接 ({e})"))?;

    let act_status = act_resp.status();
    let act_body: AccountActivateDeviceResponse = act_resp.json().await.unwrap_or_default();
    let mut sync_message: Option<String> = None;

    if act_status.is_success() && act_body.ok {
        let maybe_token = act_body
            .license_token
            .or(act_body.token)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        if act_body.activated {
            if let Some(signed_token) = maybe_token {
                let app_save = app.clone();
                tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
                    let _ = app_save
                        .state::<AppState>()
                        .apply_refreshed_lease_token(&signed_token)?;
                    Ok(())
                })
                .await
                .map_err(|e| format!("保存本地授权信息异常: {e}"))??;
            }
        } else if !act_body.has_active_license {
            // If current local token belongs to this same account (revoked/expired), clear it cleanly
            let app_chk = app.clone();
            let sub_owned = session.sub.clone();
            let dev_owned = device_id.clone();
            let _ = tauri::async_runtime::spawn_blocking(move || {
                let st = app_chk.state::<AppState>();
                let belongs_to_account = st
                    .load_stored_license_token()
                    .and_then(|tok| {
                        verify_license_token(
                            &tok,
                            &DEFAULT_LICENSE_PUBLIC_KEY,
                            &dev_owned,
                            now_epoch_ms(),
                        )
                        .ok()
                    })
                    .is_some_and(|ver| {
                        ver.payload.account_id.as_deref() == Some(sub_owned.as_str())
                    });
                if belongs_to_account {
                    let _ = st.revoke_local_license_from_server();
                }
            })
            .await;
        }
    } else if act_status.as_u16() == 409
        || act_body.error_code.as_deref() == Some("DEVICE_LIMIT_REACHED")
    {
        sync_message = Some(
            act_body
                .error
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| {
                    "当前授权已达到最大绑定设备数上限，请在下方「已绑定设备」远程解绑旧设备后再点击同步授权"
                        .to_string()
                }),
        );
    } else {
        return Err(act_body
            .error
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("同步账号设备授权失败 (HTTP {act_status})")));
    }

    // 2. Fetch authoritative account entitlements & bound devices snapshot
    let ent_url = format!(
        "{base_url}/api/v1/account/entitlements?deviceId={}",
        percent_encode_query_component(&device_id)
    );
    let ent_resp = client
        .get(ent_url)
        .bearer_auth(&session.access_token)
        .send()
        .await
        .map_err(|e| format!("获取账号授权列表失败 ({e})"))?;

    let ent_status = ent_resp.status();
    let ent_body: AccountEntitlementsApiResponse = ent_resp
        .json()
        .await
        .map_err(|e| format!("解析账号授权响应失败 (HTTP {ent_status}): {e}"))?;
    if !ent_status.is_success() || !ent_body.ok {
        return Err(ent_body
            .error
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("获取账号授权列表失败 (HTTP {ent_status})")));
    }

    let mut licenses = ent_body.licenses;
    mark_current_device(&mut licenses, &local_device_hash);
    let sync_meta = extract_sync_meta(&licenses);
    let synced_at = if ent_body.synced_at > 0 {
        ent_body.synced_at
    } else {
        now_epoch_ms()
    };

    let app_fin = app.clone();
    let entitlement = tauri::async_runtime::spawn_blocking(move || {
        let st = app_fin.state::<AppState>();
        st.save_account_sync_meta(&sync_meta);
        st.resolve_entitlement_status()
    })
    .await
    .map_err(|e| format!("更新本地授权状态线程异常: {e}"))?;

    let _ = app.emit("entitlement-updated", &entitlement);

    Ok(AccountEntitlementsSnapshot {
        profile: session.to_public_profile(),
        licenses,
        entitlement,
        synced_at,
        message: sync_message,
    })
}

#[tauri::command]
pub async fn get_entitlement_status(app: AppHandle) -> Result<EntitlementStatus, String> {
    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        app_bg.state::<AppState>().resolve_entitlement_status()
    })
    .await
    .map_err(|e| format!("读取授权状态线程异常: {e}"))
}

#[tauri::command]
pub fn get_feature_tier_matrix() -> Result<Vec<FeatureTierSpec>, String> {
    Ok(canonical_feature_tier_matrix())
}

#[tauri::command]
pub async fn start_free_trial(app: AppHandle) -> Result<EntitlementStatus, String> {
    let app_bg = app.clone();
    let status =
        tauri::async_runtime::spawn_blocking(move || -> Result<EntitlementStatus, String> {
            app_bg.state::<AppState>().start_trial()
        })
        .await
        .map_err(|e| format!("开启试用线程异常: {e}"))??;
    let _ = app.emit("entitlement-updated", &status);
    Ok(status)
}

#[tauri::command]
pub async fn activate_license_key(
    app: AppHandle,
    license_key: String,
) -> Result<EntitlementStatus, String> {
    let app_bg = app.clone();
    let status =
        tauri::async_runtime::spawn_blocking(move || -> Result<EntitlementStatus, String> {
            app_bg.state::<AppState>().activate_license(&license_key)
        })
        .await
        .map_err(|e| format!("激活授权线程异常: {e}"))??;
    let _ = app.emit("entitlement-updated", &status);
    Ok(status)
}

#[tauri::command]
pub async fn deactivate_license_key(app: AppHandle) -> Result<EntitlementStatus, String> {
    let app_bg = app.clone();
    let status = tauri::async_runtime::spawn_blocking(move || {
        app_bg.state::<AppState>().deactivate_license()
    })
    .await
    .map_err(|e| format!("停用授权线程异常: {e}"))?;
    let _ = app.emit("entitlement-updated", &status);
    Ok(status)
}

async fn activate_license_online_internal(
    app: &AppHandle,
    license_code: &str,
) -> Result<EntitlementStatus, String> {
    let trimmed = license_code.trim().to_string();
    if trimmed.is_empty() {
        return Err("请输入有效的授权码或离线激活文件".to_string());
    }

    // Direct offline signed token path (works 100% offline with zero network calls)
    let token_prefix = format!("{LICENSE_PREFIX}.");
    if trimmed.starts_with(&token_prefix) {
        let app_bg = app.clone();
        let status =
            tauri::async_runtime::spawn_blocking(move || -> Result<EntitlementStatus, String> {
                app_bg.state::<AppState>().activate_license(&trimmed)
            })
            .await
            .map_err(|e| format!("离线激活校验异常: {e}"))??;
        let _ = app.emit("entitlement-updated", &status);
        return Ok(status);
    }

    let app_ctx = app.clone();
    let (server_url, device_id, existing_token) = tauri::async_runtime::spawn_blocking(move || {
        let st = app_ctx.state::<AppState>();
        (
            st.effective_license_server_url(),
            st.get_or_init_device_id(),
            st.load_stored_license_token(),
        )
    })
    .await
    .map_err(|e| format!("获取本机识别信息异常: {e}"))?;

    if !is_safe_http_url(&server_url) {
        return Err("授权服务器地址必须使用安全的 http:// 或 https:// 协议".to_string());
    }

    let endpoint = format!(
        "{}/api/v1/license/activate",
        server_url.trim_end_matches('/')
    );
    let device_label = describe_local_device_label();
    let client = build_http_client(10)?;

    let req_body = OnlineActivateRequest {
        license_code: &trimmed,
        device_id: &device_id,
        device_label,
        platform: std::env::consts::OS,
        existing_license_token: existing_token.as_deref(),
    };
    let resp = client
        .post(endpoint)
        .json(&req_body)
        .send()
        .await
        .map_err(|e| format!("无法连接授权服务，请检查网络连接后重试 ({e})"))?;

    let http_status = resp.status();
    let body: OnlineActivateResponse = resp
        .json()
        .await
        .map_err(|e| format!("解析授权服务响应失败 (HTTP {http_status}): {e}"))?;

    if !http_status.is_success() || !body.ok {
        return Err(body
            .error
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("在线激活失败 (HTTP {http_status})")));
    }

    let stacked = body.stacked;
    let signed_token = body
        .license_token
        .or(body.token)
        .or(body.offline_token)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "授权服务未返回有效的激活信息，请稍后重试".to_string())?;

    // Always verify cryptographic signature & device binding locally against DEFAULT_LICENSE_PUBLIC_KEY
    let app_bg = app.clone();
    let status =
        tauri::async_runtime::spawn_blocking(move || -> Result<EntitlementStatus, String> {
            let st = app_bg.state::<AppState>();
            let status = st.activate_license(&signed_token)?;
            // Preserve the primary license code in keyring when a guest stacks a secondary code onto it.
            if !stacked {
                st.save_online_license_code(&trimmed);
            }
            Ok(status)
        })
        .await
        .map_err(|e| format!("保存授权信息异常: {e}"))??;
    let _ = app.emit("entitlement-updated", &status);
    Ok(status)
}

/// Activates a license code online against the configured `licenseServerUrl` (receiving a
/// device-bound signed token and verifying it locally), or falls back seamlessly
/// to 100% offline verification when a signed offline credential is supplied directly.
#[tauri::command]
pub async fn activate_license_online(
    app: AppHandle,
    license_code: String,
) -> Result<EntitlementStatus, String> {
    activate_license_online_internal(&app, &license_code).await
}

/// Creates a WeChat/Alipay checkout order in-app. Uses the logged-in FWPT account when
/// signed in, or creates a zero-login guest order with a single-session access token.
#[tauri::command]
pub async fn create_in_app_order(
    app: AppHandle,
    plan_id: String,
    pay_channel: String,
    contact_email: Option<String>,
) -> Result<InAppOrderSnapshot, String> {
    let clean_plan = plan_id.trim().to_string();
    let clean_channel = pay_channel.trim().to_ascii_lowercase();
    if clean_plan.is_empty() {
        return Err("请选择需要购买的方案".to_string());
    }
    if clean_channel != "wechat" && clean_channel != "alipay" {
        return Err("请选择微信或支付宝支付方式".to_string());
    }

    let app_url = app.clone();
    let server_url = tauri::async_runtime::spawn_blocking(move || {
        app_url.state::<AppState>().effective_license_server_url()
    })
    .await
    .map_err(|e| format!("读取授权服务地址异常: {e}"))?;

    if !is_safe_http_url(&server_url) {
        return Err("授权服务器地址必须使用安全的 http:// 或 https:// 协议".to_string());
    }

    let maybe_session = ensure_fresh_access_token(&app).await.ok();
    let clean_email = contact_email
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let endpoint = format!("{}/api/v1/orders/create", server_url.trim_end_matches('/'));
    let client = build_http_client(12)?;
    let req_body = CreateOrderApiRequest {
        plan_id: &clean_plan,
        pay_channel: &clean_channel,
        contact_email: clean_email.as_deref(),
    };
    let mut req = client.post(endpoint).json(&req_body);
    if let Some(ref session) = maybe_session {
        req = req.bearer_auth(&session.access_token);
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("无法连接订单服务，请检查网络连接后重试 ({e})"))?;

    let status = resp.status();
    let body: CreateOrderApiResponse = resp
        .json()
        .await
        .map_err(|e| format!("解析订单响应失败 (HTTP {status}): {e}"))?;
    if !status.is_success() || !body.ok {
        return Err(body
            .error
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("创建订单失败 (HTTP {status})")));
    }

    let order = body
        .order
        .ok_or_else(|| "服务器未返回订单信息，请稍后重试".to_string())?;
    let guest_access_token = body
        .guest_access_token
        .or(order.guest_access_token)
        .unwrap_or_default();
    let payment_tip = order
        .payment_tip
        .or(order.payment_instruction)
        .unwrap_or_default();

    Ok(InAppOrderSnapshot {
        order_id: order.order_id,
        plan_id: order.plan_id,
        plan_name: order.plan_name,
        amount_yuan: format_amount_yuan(order.amount_yuan.as_ref()),
        pay_channel: order.pay_channel,
        status: order.status,
        guest_access_token,
        payment_tip,
        created_at: order.created_at,
        expires_at: order.expires_at,
    })
}

/// Polls an in-app checkout order status (supporting both logged-in FWPT accounts and
/// guest `X-Order-Token` orders) and automatically activates Pro once confirmed paid.
#[tauri::command]
pub async fn poll_in_app_order_status(
    app: AppHandle,
    order_id: String,
    guest_token: Option<String>,
) -> Result<InAppOrderStatusResult, String> {
    let clean_order_id = order_id.trim().to_string();
    if clean_order_id.is_empty() {
        return Err("缺少有效的订单号".to_string());
    }
    let clean_guest_token = guest_token
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let app_url = app.clone();
    let server_url = tauri::async_runtime::spawn_blocking(move || {
        app_url.state::<AppState>().effective_license_server_url()
    })
    .await
    .map_err(|e| format!("读取授权服务地址异常: {e}"))?;

    if !is_safe_http_url(&server_url) {
        return Err("授权服务器地址必须使用安全的 http:// 或 https:// 协议".to_string());
    }

    let maybe_session = ensure_fresh_access_token(&app).await.ok();
    if maybe_session.is_none() && clean_guest_token.is_none() {
        return Err("请先登录 FWPT 账号或重新发起订单后再查询状态".to_string());
    }

    let endpoint = format!(
        "{}/api/v1/orders/{}",
        server_url.trim_end_matches('/'),
        percent_encode_query_component(&clean_order_id)
    );
    let client = build_http_client(10)?;
    let mut req = client.get(endpoint);
    if let Some(ref session) = maybe_session {
        req = req.bearer_auth(&session.access_token);
    }
    if let Some(ref token) = clean_guest_token {
        req = req.header("X-Order-Token", token.as_str());
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("查询订单状态失败，请检查网络连接 ({e})"))?;

    let http_status = resp.status();
    let body: GetOrderApiResponse = resp
        .json()
        .await
        .map_err(|e| format!("解析订单状态响应失败 (HTTP {http_status}): {e}"))?;
    if !http_status.is_success() || !body.ok {
        return Err(body
            .error
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("查询订单状态失败 (HTTP {http_status})")));
    }

    let order = body
        .order
        .ok_or_else(|| "未查询到对应的订单记录".to_string())?;
    let resolved_order_id = if order.order_id.is_empty() {
        clean_order_id
    } else {
        order.order_id
    };
    let order_status = order.status;
    let paid = order_status == "paid";
    let license_code = body.license_code.or(order.license_code).unwrap_or_default();

    if paid {
        if maybe_session.is_some() {
            match sync_account_and_auto_activate(&app).await {
                Ok(snap) if snap.entitlement.is_pro => {
                    let msg = if snap.entitlement.auto_upgraded_to_lifetime {
                        "🎉 支付已确认，累计满 3 年已自动升级为永久专业版！".to_string()
                    } else {
                        "支付已确认，已自动为您解锁专业版！".to_string()
                    };
                    return Ok(InAppOrderStatusResult {
                        order_id: resolved_order_id,
                        status: order_status,
                        paid: true,
                        auto_activated: true,
                        license_code,
                        message: msg,
                        entitlement: snap.entitlement,
                    });
                }
                _ => {}
            }
        }

        if !license_code.trim().is_empty() {
            match activate_license_online_internal(&app, &license_code).await {
                Ok(ent) if ent.is_pro => {
                    let msg = if ent.auto_upgraded_to_lifetime {
                        "🎉 支付已确认，累计满 3 年已自动升级为永久专业版！".to_string()
                    } else {
                        "支付已确认，本机已自动解锁专业版！请妥善保存授权码。".to_string()
                    };
                    return Ok(InAppOrderStatusResult {
                        order_id: resolved_order_id,
                        status: order_status,
                        paid: true,
                        auto_activated: true,
                        license_code,
                        message: msg,
                        entitlement: ent,
                    });
                }
                Ok(ent) => {
                    return Ok(InAppOrderStatusResult {
                        order_id: resolved_order_id,
                        status: order_status,
                        paid: true,
                        auto_activated: false,
                        license_code,
                        message: "支付已确认，请使用授权码完成激活".to_string(),
                        entitlement: ent,
                    });
                }
                Err(err) => {
                    let app_ent = app.clone();
                    let ent = tauri::async_runtime::spawn_blocking(move || {
                        app_ent.state::<AppState>().resolve_entitlement_status()
                    })
                    .await
                    .unwrap_or_default();
                    return Ok(InAppOrderStatusResult {
                        order_id: resolved_order_id,
                        status: order_status,
                        paid: true,
                        auto_activated: false,
                        license_code,
                        message: format!(
                            "支付已确认，自动激活暂未完成（{err}），您可复制授权码手动激活"
                        ),
                        entitlement: ent,
                    });
                }
            }
        }

        let app_ent = app.clone();
        let ent = tauri::async_runtime::spawn_blocking(move || {
            app_ent.state::<AppState>().resolve_entitlement_status()
        })
        .await
        .unwrap_or_default();
        return Ok(InAppOrderStatusResult {
            order_id: resolved_order_id,
            status: order_status,
            paid: true,
            auto_activated: ent.is_pro,
            license_code,
            message: "支付已确认，请点击「同步账号授权」完成本机激活".to_string(),
            entitlement: ent,
        });
    }

    let app_ent = app.clone();
    let entitlement = tauri::async_runtime::spawn_blocking(move || {
        app_ent.state::<AppState>().resolve_entitlement_status()
    })
    .await
    .unwrap_or_default();

    let message = match order_status.as_str() {
        "refunded" => "该订单已办理退款".to_string(),
        "cancelled" => "该订单已取消".to_string(),
        _ => "等待支付核验中，确认后将自动为您解锁专业版…".to_string(),
    };

    Ok(InAppOrderStatusResult {
        order_id: resolved_order_id,
        status: order_status,
        paid: false,
        auto_activated: false,
        license_code: String::new(),
        message,
        entitlement,
    })
}

/// Returns the local hardware-derived device request code used for offline/enterprise
/// device-bound license issuance.
#[tauri::command]
pub async fn get_device_request_code(app: AppHandle) -> Result<String, String> {
    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        if !st.is_privacy_consent_accepted() {
            return Err("请先同意隐私声明后再获取本机设备识别码".to_string());
        }
        Ok(st.get_or_init_device_id())
    })
    .await
    .map_err(|e| format!("获取本机识别码异常: {e}"))?
}

/// Unbinds the current device from the online license server (best-effort) and clears
/// local keyring license credentials so the seat can be transferred to another machine.
#[tauri::command]
pub async fn deactivate_device_license(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<EntitlementStatus, String> {
    let server_url = state.effective_license_server_url();

    let app_load = app.clone();
    let (stored_code, stored_token, device_id) = tauri::async_runtime::spawn_blocking(move || {
        let st = app_load.state::<AppState>();
        let code = st.load_online_license_code();
        let token = st.load_stored_license_token();
        let dev = if code.is_some() || token.is_some() {
            Some(st.get_or_init_device_id())
        } else {
            None
        };
        (code, token, dev)
    })
    .await
    .map_err(|e| format!("读取本地授权凭据线程异常: {e}"))?;

    if !server_url.is_empty() && is_safe_http_url(&server_url) {
        if let Some(dev_id) = device_id {
            let endpoint = format!(
                "{}/api/v1/license/deactivate",
                server_url.trim_end_matches('/')
            );
            if let Ok(client) = build_http_client(8) {
                let payload = OnlineDeactivateRequest {
                    device_id: &dev_id,
                    license_code: stored_code.as_deref(),
                    license_token: stored_token.as_deref(),
                };
                if let Ok(resp) = client.post(endpoint).json(&payload).send().await {
                    let http_status = resp.status();
                    if matches!(http_status.as_u16(), 401 | 403 | 429) {
                        let body: OnlineDeactivateResponse = resp.json().await.unwrap_or_default();
                        let fallback = if http_status.as_u16() == 429 {
                            "换机解绑次数已达近 30 天上限，暂无法解绑当前设备（本地授权已保留）"
                                .to_string()
                        } else {
                            format!("服务端拒绝解绑请求 (HTTP {http_status})，本地授权已保留")
                        };
                        let msg = body
                            .error
                            .filter(|s| !s.trim().is_empty())
                            .unwrap_or(fallback);
                        return Err(msg);
                    }
                }
            }
        }
    }

    let app_bg = app.clone();
    let status = tauri::async_runtime::spawn_blocking(move || {
        app_bg.state::<AppState>().deactivate_license()
    })
    .await
    .map_err(|e| format!("解绑设备线程异常: {e}"))?;
    let _ = app.emit("entitlement-updated", &status);
    Ok(status)
}

const DIRECT_AUTH_REDIRECT_URI: &str = "http://127.0.0.1:18492/callback";
const DEFAULT_FWPT_SCOPE: &str = "openid profile email offline_access";
const AUTH_CSRF_COOKIE_NAME: &str = "fwpt_auth_csrf";

async fn ensure_login_privacy_consented(app: &AppHandle) -> Result<(), String> {
    let app_chk = app.clone();
    let consented = tauri::async_runtime::spawn_blocking(move || {
        app_chk
            .state::<AppState>()
            .privacy_consent
            .lock()
            .map(|c| c.accepted)
            .unwrap_or(false)
    })
    .await
    .unwrap_or(false);
    if !consented {
        return Err("请先同意隐私声明后再登录 FWPT 账号".to_string());
    }
    Ok(())
}

async fn exchange_auth_code_and_activate(
    app: &AppHandle,
    auth_code: &str,
    redirect_uri: &str,
    code_verifier: &str,
    focus_main: bool,
) -> Result<AccountEntitlementsSnapshot, String> {
    let client = build_http_client(12)?;
    let token_url = format!("{DEFAULT_FWPT_AUTH_ISSUER}/token");
    let token_req = OneIdAuthCodeTokenRequest {
        grant_type: "authorization_code",
        code: auth_code,
        client_id: DEFAULT_FWPT_CLIENT_ID,
        redirect_uri,
        code_verifier,
    };

    let resp = client
        .post(token_url)
        .json(&token_req)
        .send()
        .await
        .map_err(|e| format!("连接 FWPT 登录服务失败，请检查网络 ({e})"))?;

    let status = resp.status();
    let body: OneIdTokenResponse = resp
        .json()
        .await
        .map_err(|e| format!("解析 FWPT 登录响应失败 (HTTP {status}): {e}"))?;
    if !status.is_success() {
        let msg = body
            .error_description
            .or(body.error)
            .unwrap_or_else(|| format!("HTTP {status}"));
        return Err(format!("FWPT 账号登录失败: {msg}"));
    }

    let access_token = body
        .access_token
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "FWPT 登录服务未返回有效凭据，请重试".to_string())?;
    let refresh_token = body
        .refresh_token
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    let expires_at =
        now_epoch_ms().saturating_add(body.expires_in.unwrap_or(900).saturating_mul(1000));
    let user = body.user.unwrap_or_default();
    if user.sub.trim().is_empty() {
        return Err("FWPT 认证中心未返回有效账号标识".to_string());
    }

    let session = StoredFwptAccountSession {
        sub: user.sub,
        name: user.name,
        email: user.email,
        role: user.role,
        access_token,
        refresh_token,
        expires_at,
    };
    let public_profile = session.to_public_profile();

    let app_save = app.clone();
    let saved_entitlement =
        tauri::async_runtime::spawn_blocking(move || -> Result<EntitlementStatus, String> {
            let st = app_save.state::<AppState>();
            st.save_fwpt_account_session(&session)?;
            Ok(st.resolve_entitlement_status())
        })
        .await
        .map_err(|e| format!("保存 FWPT 账号会话线程异常: {e}"))??;

    let _ = app.emit("entitlement-updated", &saved_entitlement);
    if focus_main {
        windows::show_main_window(app);
    }

    match sync_account_and_auto_activate(app).await {
        Ok(snap) => Ok(snap),
        Err(sync_err) => Ok(AccountEntitlementsSnapshot {
            profile: public_profile,
            licenses: Vec::new(),
            entitlement: saved_entitlement,
            synced_at: now_epoch_ms(),
            message: Some(format!(
                "已登录 FWPT 账号，云端授权同步暂未完成（{sync_err}），可稍后点击「同步云端授权」"
            )),
        }),
    }
}

async fn fetch_direct_auth_csrf_token(
    client: &reqwest::Client,
    code_challenge: &str,
    state_nonce: &str,
) -> Result<String, String> {
    let auth_url = format!(
        "{DEFAULT_FWPT_AUTH_ISSUER}/authorize?client_id={}&redirect_uri={}&response_type=code&scope={}&code_challenge={}&code_challenge_method=S256&state={}&prompt=login",
        percent_encode_query_component(DEFAULT_FWPT_CLIENT_ID),
        percent_encode_query_component(DIRECT_AUTH_REDIRECT_URI),
        percent_encode_query_component(DEFAULT_FWPT_SCOPE),
        percent_encode_query_component(code_challenge),
        percent_encode_query_component(state_nonce),
    );
    let resp = client
        .get(auth_url)
        .send()
        .await
        .map_err(|e| format!("连接 FWPT 认证中心失败，请检查网络连接 ({e})"))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("FWPT 认证中心暂不可用 (HTTP {status})"));
    }
    let csrf = extract_cookie_value(
        resp.headers()
            .get_all(reqwest::header::SET_COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok()),
        AUTH_CSRF_COOKIE_NAME,
    )
    .ok_or_else(|| "获取登录安全会话令牌失败，请重试".to_string())?;
    Ok(csrf)
}

/// Direct native in-app FWPT OneID 2.0 PKCE login (zero external browser launch or loopback server).
#[tauri::command]
pub async fn login_fwpt_account_direct(
    app: AppHandle,
    account: String,
    password: String,
) -> Result<AccountEntitlementsSnapshot, String> {
    ensure_login_privacy_consented(&app).await?;
    let account_trimmed = account.trim();
    if account_trimmed.is_empty() {
        return Err("请输入用户名、邮箱或手机号".to_string());
    }
    if password.is_empty() {
        return Err("请输入登录密码".to_string());
    }

    let (code_verifier, code_challenge, state_nonce) = generate_pkce_pair();
    let client = build_no_redirect_http_client(12)?;
    let csrf_token = fetch_direct_auth_csrf_token(&client, &code_challenge, &state_nonce).await?;

    let submit_body = DirectLoginSubmitRequest {
        account: account_trimmed,
        password: &password,
        client_id: DEFAULT_FWPT_CLIENT_ID,
        redirect_uri: DIRECT_AUTH_REDIRECT_URI,
        state: &state_nonce,
        code_challenge: &code_challenge,
        scope: DEFAULT_FWPT_SCOPE,
        csrf_token: &csrf_token,
    };
    let resp = client
        .post(format!("{DEFAULT_FWPT_AUTH_ISSUER}/login"))
        .header(
            reqwest::header::COOKIE,
            format!("{AUTH_CSRF_COOKIE_NAME}={csrf_token}"),
        )
        .json(&submit_body)
        .send()
        .await
        .map_err(|e| format!("提交登录请求失败，请检查网络连接 ({e})"))?;

    let status = resp.status();
    let parsed: DirectAuthSubmitResponse = resp
        .json()
        .await
        .map_err(|e| format!("解析登录响应失败 (HTTP {status}): {e}"))?;
    if !status.is_success() || parsed.code != 0 {
        let msg = parsed
            .message
            .filter(|m| !m.trim().is_empty())
            .unwrap_or_else(|| format!("账号或密码验证失败 (HTTP {status})"));
        return Err(msg);
    }
    let redirect_to = parsed
        .redirect_to
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| "FWPT 认证中心未返回授权回调地址，请重试".to_string())?;
    let auth_code = extract_auth_code_from_redirect_url(&redirect_to, &state_nonce)?;

    exchange_auth_code_and_activate(
        &app,
        &auth_code,
        DIRECT_AUTH_REDIRECT_URI,
        &code_verifier,
        false,
    )
    .await
}

/// Direct native in-app FWPT OneID 2.0 account registration + auto login (zero external browser launch).
#[tauri::command]
pub async fn register_fwpt_account_direct(
    app: AppHandle,
    username: String,
    password: String,
    email: Option<String>,
    phone: Option<String>,
) -> Result<AccountEntitlementsSnapshot, String> {
    ensure_login_privacy_consented(&app).await?;
    let user_trimmed = username.trim();
    if user_trimmed.len() < 2 {
        return Err("用户名长度至少为 2 个字符".to_string());
    }
    if password.len() < 6 {
        return Err("登录密码长度至少为 6 位".to_string());
    }
    let email_trimmed = email.unwrap_or_default().trim().to_string();
    let phone_trimmed = phone.unwrap_or_default().trim().to_string();

    let (code_verifier, code_challenge, state_nonce) = generate_pkce_pair();
    let client = build_no_redirect_http_client(12)?;
    let csrf_token = fetch_direct_auth_csrf_token(&client, &code_challenge, &state_nonce).await?;

    let submit_body = DirectRegisterSubmitRequest {
        username: user_trimmed,
        password: &password,
        email: &email_trimmed,
        phone: &phone_trimmed,
        client_id: DEFAULT_FWPT_CLIENT_ID,
        redirect_uri: DIRECT_AUTH_REDIRECT_URI,
        state: &state_nonce,
        code_challenge: &code_challenge,
        scope: DEFAULT_FWPT_SCOPE,
        csrf_token: &csrf_token,
    };
    let resp = client
        .post(format!("{DEFAULT_FWPT_AUTH_ISSUER}/register"))
        .header(
            reqwest::header::COOKIE,
            format!("{AUTH_CSRF_COOKIE_NAME}={csrf_token}"),
        )
        .json(&submit_body)
        .send()
        .await
        .map_err(|e| format!("提交注册请求失败，请检查网络连接 ({e})"))?;

    let status = resp.status();
    let parsed: DirectAuthSubmitResponse = resp
        .json()
        .await
        .map_err(|e| format!("解析注册响应失败 (HTTP {status}): {e}"))?;
    if !status.is_success() || parsed.code != 0 {
        let msg = parsed
            .message
            .filter(|m| !m.trim().is_empty())
            .unwrap_or_else(|| format!("账号注册失败 (HTTP {status})"));
        return Err(msg);
    }
    let redirect_to = parsed
        .redirect_to
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| "FWPT 认证中心未返回授权回调地址，请重试".to_string())?;
    let auth_code = extract_auth_code_from_redirect_url(&redirect_to, &state_nonce)?;

    exchange_auth_code_and_activate(
        &app,
        &auth_code,
        DIRECT_AUTH_REDIRECT_URI,
        &code_verifier,
        false,
    )
    .await
}

/// Launches FWPT OneID 2.0 PKCE S256 login in the system browser via a loopback HTTP callback,
/// persists the resulting OAuth tokens in OS Keyring, and immediately syncs & activates this device.
#[tauri::command]
pub async fn login_fwpt_account(app: AppHandle) -> Result<AccountEntitlementsSnapshot, String> {
    ensure_login_privacy_consented(&app).await?;

    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| format!("无法绑定本机回环回调端口: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("读取本地回调端口失败: {e}"))?
        .port();
    let redirect_uri = format!("http://127.0.0.1:{port}/callback");

    let (code_verifier, code_challenge, state_nonce) = generate_pkce_pair();
    let auth_url = format!(
        "{DEFAULT_FWPT_AUTH_ISSUER}/authorize?client_id={}&redirect_uri={}&response_type=code&scope={}&code_challenge={}&code_challenge_method=S256&state={}",
        percent_encode_query_component(DEFAULT_FWPT_CLIENT_ID),
        percent_encode_query_component(&redirect_uri),
        percent_encode_query_component(DEFAULT_FWPT_SCOPE),
        percent_encode_query_component(&code_challenge),
        percent_encode_query_component(&state_nonce),
    );

    let cancel_token = app.state::<AppState>().begin_fwpt_login_cancel_token();

    if let Err(e) = app.opener().open_url(auth_url, None::<&str>) {
        app.state::<AppState>()
            .finish_fwpt_login_cancel_token(&cancel_token);
        return Err(format!("无法拉起系统浏览器完成 FWPT 账号登录: {e}"));
    }

    let auth_code_res =
        wait_for_loopback_auth_code(listener, &state_nonce, Arc::clone(&cancel_token)).await;
    app.state::<AppState>()
        .finish_fwpt_login_cancel_token(&cancel_token);
    let auth_code = auth_code_res?;

    exchange_auth_code_and_activate(&app, &auth_code, &redirect_uri, &code_verifier, true).await
}

#[tauri::command]
pub fn cancel_fwpt_account_login(app: AppHandle) -> Result<(), String> {
    app.state::<AppState>().cancel_active_fwpt_login();
    Ok(())
}

#[tauri::command]
pub async fn logout_fwpt_account(app: AppHandle) -> Result<EntitlementStatus, String> {
    let app_bg = app.clone();
    let status = tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        st.clear_fwpt_account_session();
        st.resolve_entitlement_status()
    })
    .await
    .map_err(|e| format!("退出 FWPT 账号线程异常: {e}"))?;
    let _ = app.emit("entitlement-updated", &status);
    Ok(status)
}

#[tauri::command]
pub async fn get_fwpt_account_profile(app: AppHandle) -> Result<FwptAccountProfile, String> {
    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        app_bg
            .state::<AppState>()
            .load_fwpt_account_session()
            .map(|s| s.to_public_profile())
            .unwrap_or_default()
    })
    .await
    .map_err(|e| format!("读取 FWPT 账号信息线程异常: {e}"))
}

#[tauri::command]
pub async fn sync_fwpt_account_license(
    app: AppHandle,
) -> Result<AccountEntitlementsSnapshot, String> {
    sync_account_and_auto_activate(&app).await
}

#[tauri::command]
pub async fn claim_license_code_to_account(
    app: AppHandle,
    license_code: String,
) -> Result<AccountEntitlementsSnapshot, String> {
    let trimmed = license_code.trim().to_string();
    if trimmed.is_empty() {
        return Err("请输入需要归集到账号的授权码（PS-XXXX-... 或 FWPT 全家桶通票 FWP-XXXX-...）".to_string());
    }

    let session = ensure_fresh_access_token(&app).await?;
    let app_url = app.clone();
    let server_url = tauri::async_runtime::spawn_blocking(move || {
        app_url.state::<AppState>().effective_license_server_url()
    })
    .await
    .map_err(|e| format!("读取授权服务地址线程异常: {e}"))?;

    if !is_safe_http_url(&server_url) {
        return Err("授权服务器地址必须使用安全的 http:// 或 https:// 协议".to_string());
    }

    let endpoint = format!(
        "{}/api/v1/account/claim-code",
        server_url.trim_end_matches('/')
    );
    let client = build_http_client(12)?;
    let resp = client
        .post(endpoint)
        .bearer_auth(&session.access_token)
        .json(&AccountClaimCodeRequest {
            license_code: &trimmed,
        })
        .send()
        .await
        .map_err(|e| format!("连接授权服务归集授权码失败 ({e})"))?;

    let status = resp.status();
    let body: AccountClaimCodeResponse = resp
        .json()
        .await
        .map_err(|e| format!("解析归集授权码响应失败 (HTTP {status}): {e}"))?;
    if !status.is_success() || !body.ok {
        return Err(body
            .error
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("归集授权码失败 (HTTP {status})")));
    }

    let claim_msg = body.message.filter(|s| !s.trim().is_empty());
    let mut snap = sync_account_and_auto_activate(&app).await?;
    if claim_msg.is_some() && snap.message.is_none() {
        snap.message = claim_msg;
    }
    Ok(snap)
}

#[tauri::command]
pub async fn unbind_account_device(
    app: AppHandle,
    license_id: String,
    device_id_hash: String,
) -> Result<AccountEntitlementsSnapshot, String> {
    let lic_id = license_id.trim().to_string();
    let target_hash = device_id_hash.trim().to_string();
    if lic_id.is_empty() || target_hash.is_empty() {
        return Err("缺少待解绑的授权 ID 或设备标识".to_string());
    }

    let session = ensure_fresh_access_token(&app).await?;
    let app_ctx = app.clone();
    let (server_url, device_id) = tauri::async_runtime::spawn_blocking(move || {
        let st = app_ctx.state::<AppState>();
        (
            st.effective_license_server_url(),
            st.get_or_init_device_id(),
        )
    })
    .await
    .map_err(|e| format!("读取本地设备信息线程异常: {e}"))?;

    if !is_safe_http_url(&server_url) {
        return Err("授权服务器地址必须使用安全的 http:// 或 https:// 协议".to_string());
    }

    let local_device_hash = sha256_hex(&device_id);
    let endpoint = format!(
        "{}/api/v1/account/unbind-device",
        server_url.trim_end_matches('/')
    );
    let client = build_http_client(12)?;
    let resp = client
        .post(endpoint)
        .bearer_auth(&session.access_token)
        .json(&AccountUnbindDeviceRequest {
            license_id: &lic_id,
            device_id_hash: &target_hash,
            current_device_id: &device_id,
        })
        .send()
        .await
        .map_err(|e| format!("连接授权服务解绑设备失败 ({e})"))?;

    let status = resp.status();
    let body: AccountUnbindDeviceResponse = resp
        .json()
        .await
        .map_err(|e| format!("解析远程解绑响应失败 (HTTP {status}): {e}"))?;
    if !status.is_success() || !body.ok {
        return Err(body
            .error
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("远程解绑失败 (HTTP {status})")));
    }

    let mut licenses = body.licenses;
    mark_current_device(&mut licenses, &local_device_hash);
    let sync_meta = extract_sync_meta(&licenses);
    let unbinding_self = target_hash.eq_ignore_ascii_case(&local_device_hash);
    let synced_at = if body.synced_at > 0 {
        body.synced_at
    } else {
        now_epoch_ms()
    };

    let app_fin = app.clone();
    let entitlement = tauri::async_runtime::spawn_blocking(move || {
        let st = app_fin.state::<AppState>();
        st.save_account_sync_meta(&sync_meta);
        if unbinding_self {
            st.revoke_local_license_from_server()
        } else {
            st.resolve_entitlement_status()
        }
    })
    .await
    .map_err(|e| format!("更新本地解绑状态线程异常: {e}"))?;

    let _ = app.emit("entitlement-updated", &entitlement);

    let message = if unbinding_self {
        Some("当前设备已成功解绑并释放席位".to_string())
    } else if !entitlement.is_pro {
        Some("已远程解绑旧设备，请点击「同步云端授权」立即激活当前设备".to_string())
    } else {
        Some("已远程解绑目标设备并释放席位".to_string())
    };

    Ok(AccountEntitlementsSnapshot {
        profile: session.to_public_profile(),
        licenses,
        entitlement,
        synced_at,
        message,
    })
}

/// Refreshes the 30-day rolling signed offline lease against the license server.
/// Offline / network failures keep the valid local 30-day lease completely intact;
/// only an explicit server `action == "revoke"` revokes the local license token.
#[tauri::command]
pub async fn heartbeat_refresh_lease(app: AppHandle) -> Result<LeaseHeartbeatResult, String> {
    let app_load = app.clone();
    let (consented, stored_token, device_id, server_url, current_ent) =
        tauri::async_runtime::spawn_blocking(move || {
            let st = app_load.state::<AppState>();
            let consented = st
                .privacy_consent
                .lock()
                .map(|c| c.accepted)
                .unwrap_or(false);
            let tok = st.load_stored_license_token();
            let dev = if consented {
                st.get_or_init_device_id()
            } else {
                String::new()
            };
            let url = st.effective_license_server_url();
            let ent = st.resolve_entitlement_status();
            (consented, tok, dev, url, ent)
        })
        .await
        .map_err(|e| format!("读取本地授权信息异常: {e}"))?;

    let Some(license_token) = stored_token else {
        return Ok(LeaseHeartbeatResult {
            refreshed: false,
            revoked: false,
            lease_expires_at: current_ent.lease_expires_at,
            message: "当前设备暂无待刷新的专业版授权".to_string(),
            entitlement: current_ent,
        });
    };

    if !consented || !is_safe_http_url(&server_url) {
        return Ok(LeaseHeartbeatResult {
            refreshed: false,
            revoked: false,
            lease_expires_at: current_ent.lease_expires_at,
            message: "已保持本地离线授权状态".to_string(),
            entitlement: current_ent,
        });
    }

    let endpoint = format!(
        "{}/api/v1/license/heartbeat",
        server_url.trim_end_matches('/')
    );
    let client = match build_http_client(10) {
        Ok(c) => c,
        Err(_) => {
            return Ok(LeaseHeartbeatResult {
                refreshed: false,
                revoked: false,
                lease_expires_at: current_ent.lease_expires_at,
                message: "当前处于离线状态，继续使用本地 30 天离线授权".to_string(),
                entitlement: current_ent,
            });
        }
    };

    let req_body = LeaseHeartbeatRequest {
        license_token: &license_token,
        device_id: &device_id,
        device_label: describe_local_device_label(),
        platform: std::env::consts::OS,
    };

    let resp = match client.post(endpoint).json(&req_body).send().await {
        Ok(r) => r,
        Err(_) => {
            return Ok(LeaseHeartbeatResult {
                refreshed: false,
                revoked: false,
                lease_expires_at: current_ent.lease_expires_at,
                message: "当前处于离线或弱网状态，继续使用本地 30 天离线授权".to_string(),
                entitlement: current_ent,
            });
        }
    };

    if !resp.status().is_success() {
        return Ok(LeaseHeartbeatResult {
            refreshed: false,
            revoked: false,
            lease_expires_at: current_ent.lease_expires_at,
            message: format!(
                "授权服务暂不可用（HTTP {}），保留当前离线授权",
                resp.status()
            ),
            entitlement: current_ent,
        });
    }

    let body: LeaseHeartbeatApiResponse = match resp.json().await {
        Ok(b) => b,
        Err(_) => {
            return Ok(LeaseHeartbeatResult {
                refreshed: false,
                revoked: false,
                lease_expires_at: current_ent.lease_expires_at,
                message: "授权同步响应异常，保留当前离线授权".to_string(),
                entitlement: current_ent,
            });
        }
    };

    if !body.ok {
        return Ok(LeaseHeartbeatResult {
            refreshed: false,
            revoked: false,
            lease_expires_at: current_ent.lease_expires_at,
            message: body
                .error
                .unwrap_or_else(|| "授权同步未完成，保留当前离线授权".to_string()),
            entitlement: current_ent,
        });
    }

    match body.action.as_str() {
        "revoke" => {
            let reason = body
                .reason
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| "该设备授权已在服务端撤销或远程解绑".to_string());
            let app_rev = app.clone();
            let entitlement = tauri::async_runtime::spawn_blocking(move || {
                app_rev
                    .state::<AppState>()
                    .revoke_local_license_from_server()
            })
            .await
            .map_err(|e| format!("更新本地撤销状态异常: {e}"))?;
            let _ = app.emit("entitlement-updated", &entitlement);
            Ok(LeaseHeartbeatResult {
                refreshed: false,
                revoked: true,
                lease_expires_at: 0,
                message: reason,
                entitlement,
            })
        }
        "refresh" => {
            if let Some(new_token) = body
                .license_token
                .or(body.token)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
            {
                let active_devices = body.active_device_count;
                let max_devices = body.max_devices;
                let app_ref = app.clone();
                let entitlement = tauri::async_runtime::spawn_blocking(
                    move || -> Result<EntitlementStatus, String> {
                        let st = app_ref.state::<AppState>();
                        if let (Some(bound), Some(max_d)) = (active_devices, max_devices) {
                            st.save_account_sync_meta(&StoredAccountSyncMeta {
                                bound_devices_count: bound,
                                max_devices: max_d,
                            });
                        }
                        st.apply_refreshed_lease_token(&new_token)
                    },
                )
                .await
                .map_err(|e| format!("保存刷新后的授权信息异常: {e}"))??;
                let _ = app.emit("entitlement-updated", &entitlement);
                return Ok(LeaseHeartbeatResult {
                    refreshed: true,
                    revoked: false,
                    lease_expires_at: entitlement.lease_expires_at.max(body.lease_expires_at),
                    message: "已联网同步授权，离线可用期已顺延 30 天".to_string(),
                    entitlement,
                });
            }
            Ok(LeaseHeartbeatResult {
                refreshed: false,
                revoked: false,
                lease_expires_at: current_ent.lease_expires_at,
                message: "授权同步响应不完整，保留当前离线授权".to_string(),
                entitlement: current_ent,
            })
        }
        _ => Ok(LeaseHeartbeatResult {
            refreshed: false,
            revoked: false,
            lease_expires_at: current_ent.lease_expires_at,
            message: body
                .reason
                .unwrap_or_else(|| "本地专业版授权当前有效".to_string()),
            entitlement: current_ent,
        }),
    }
}

#[tauri::command]
pub async fn open_paywall(
    app: AppHandle,
    state: State<'_, AppState>,
    trigger_feature: Option<ProFeatureKey>,
    preserve_capture: Option<bool>,
) -> Result<(), String> {
    let app_bg = app.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        app_bg
            .state::<AppState>()
            .track_paywall_view(trigger_feature);
    })
    .await;
    if let Ok(mut trig) = state.active_paywall_trigger.lock() {
        *trig = trigger_feature;
    }
    if preserve_capture.unwrap_or(false) {
        if let Ok(mut preserved) = state.active_capture_preserved.lock() {
            *preserved = true;
        }
    }
    windows::open_paywall_window(&app)
}

#[tauri::command]
pub async fn close_paywall(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    if let Ok(mut trig) = state.active_paywall_trigger.lock() {
        *trig = None;
    }
    windows::close_window_if_open(&app, windows::WINDOW_PAYWALL);
    Ok(())
}

#[tauri::command]
pub fn get_paywall_trigger(state: State<'_, AppState>) -> Result<Option<ProFeatureKey>, String> {
    let guard = state
        .active_paywall_trigger
        .lock()
        .map_err(|_| "active_paywall_trigger lock poisoned".to_string())?;
    Ok(*guard)
}

#[tauri::command]
pub fn get_local_funnel_metrics(state: State<'_, AppState>) -> Result<LocalFunnelMetrics, String> {
    let guard = state
        .funnel_metrics
        .lock()
        .map_err(|_| "funnel_metrics lock poisoned".to_string())?;
    Ok(guard.clone())
}

const FEEDBACK_API_BASE: &str = "https://fwpt.cn/api/v1/inquiry/feedback";
const GUEST_INQUIRY_SUBMIT_URL: &str = "https://fwpt.cn/api/v1/inquiry/submit";

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FwptFeedbackInput {
    pub category: String,
    pub rating: u8,
    pub title: String,
    pub content: String,
    pub contact: String,
    pub include_diagnostics: bool,
    pub diagnostics_summary: Option<serde_json::Value>,
}

#[tauri::command]
pub async fn submit_fwpt_feedback(
    app: AppHandle,
    input: FwptFeedbackInput,
) -> Result<serde_json::Value, String> {
    let content = input.content.trim();
    if content.chars().count() < 4 {
        return Err("反馈内容请至少填写 4 个字".to_string());
    }
    let client = build_http_client(15)?;
    let rating = input.rating.clamp(1, 5);
    let title = input.title.trim();
    let contact = input.contact.trim();

    if let Ok(session) = ensure_fresh_access_token(&app).await {
        let payload = serde_json::json!({
            "app_key": "pinshot",
            "app_name": "瞬贴 PinShot",
            "category": input.category,
            "rating": rating,
            "title": title,
            "content": content,
            "contact": contact,
            "app_version": APP_VERSION,
            "os": std::env::consts::OS,
            "arch": std::env::consts::ARCH,
            "channel": "desktop",
            "diagnostics": if input.include_diagnostics {
                input.diagnostics_summary.unwrap_or_else(|| serde_json::json!({
                    "app": "PinShot Desktop",
                    "version": APP_VERSION,
                    "os": std::env::consts::OS,
                    "arch": std::env::consts::ARCH
                }))
            } else {
                serde_json::json!("")
            }
        });
        let resp = client
            .post(format!("{FEEDBACK_API_BASE}/submit"))
            .bearer_auth(&session.access_token)
            .json(&payload)
            .send()
            .await
            .map_err(|e| format!("提交意见反馈失败，请检查网络连接 ({e})"))?;
        let status = resp.status();
        let val: serde_json::Value = resp.json().await.unwrap_or_else(|_| serde_json::json!({}));
        if !status.is_success() || val.get("code").and_then(|v| v.as_str()) != Some("00000") {
            let msg = val
                .get("message")
                .and_then(|v| v.as_str())
                .unwrap_or("提交反馈失败，请确认登录状态后重试");
            return Err(msg.to_string());
        }
        return Ok(val);
    }

    // Guest fallback: unauthenticated users can submit desktop feedback immediately without login.
    let diag_suffix = if input.include_diagnostics {
        format!(
            "\n\n[环境摘要] 瞬贴 PinShot v{APP_VERSION} / {} / {} / 评分 {}星",
            std::env::consts::OS,
            std::env::consts::ARCH,
            rating
        )
    } else {
        format!("\n\n[评分] {}星", rating)
    };
    let full_desc = if title.is_empty() {
        format!("[{}] {}{}", input.category, content, diag_suffix)
    } else {
        format!("[{}] 【{}】\n{}{}", input.category, title, content, diag_suffix)
    };
    let guest_contact = if contact.is_empty() {
        format!("瞬贴 PinShot v{APP_VERSION} 免登录反馈")
    } else {
        contact.to_string()
    };
    let guest_payload = serde_json::json!({
        "inquiry_type": "custom_dev",
        "business_type": format!("pinshot_feedback_{}", input.category),
        "company_name": format!("瞬贴 PinShot v{APP_VERSION} ({})", std::env::consts::OS),
        "contact_info": guest_contact,
        "budget": format!("{rating}星"),
        "description": full_desc,
    });
    let resp = client
        .post(GUEST_INQUIRY_SUBMIT_URL)
        .json(&guest_payload)
        .send()
        .await
        .map_err(|e| format!("提交意见反馈失败，请检查网络连接 ({e})"))?;
    let status = resp.status();
    let val: serde_json::Value = resp.json().await.unwrap_or_else(|_| serde_json::json!({}));
    let code_ok = val.get("code").and_then(|v| v.as_i64()) == Some(200)
        || val.get("code").and_then(|v| v.as_str()) == Some("00000");
    if !status.is_success() || !code_ok {
        let msg = val
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("提交反馈失败，请稍后重试");
        return Err(msg.to_string());
    }
    let ticket_no = val
        .get("data")
        .and_then(|d| d.get("id"))
        .and_then(|id| id.as_i64())
        .map(|id| format!("FB-{id}"))
        .unwrap_or_default();
    Ok(serde_json::json!({
        "code": "00000",
        "message": "感谢您的反馈！我们已收到您的建议并将尽快处理。",
        "data": {
            "guest": true,
            "ticket_no": ticket_no
        }
    }))
}

#[tauri::command]
pub async fn list_fwpt_feedbacks(app: AppHandle) -> Result<serde_json::Value, String> {
    let session = ensure_fresh_access_token(&app).await?;
    let client = build_http_client(12)?;
    let resp = client
        .get(format!("{FEEDBACK_API_BASE}/mine?app_key=pinshot"))
        .bearer_auth(&session.access_token)
        .send()
        .await
        .map_err(|e| format!("查询反馈记录失败 ({e})"))?;
    let status = resp.status();
    let val: serde_json::Value = resp.json().await.unwrap_or_else(|_| serde_json::json!({}));
    if !status.is_success() || val.get("code").and_then(|v| v.as_str()) != Some("00000") {
        let msg = val
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("查询反馈列表失败");
        return Err(msg.to_string());
    }
    Ok(val
        .get("data")
        .cloned()
        .unwrap_or_else(|| serde_json::json!({ "items": [], "unread_count": 0 })))
}

#[tauri::command]
pub async fn mark_fwpt_feedback_read(
    app: AppHandle,
    feedback_id: Option<i64>,
    all: Option<bool>,
) -> Result<(), String> {
    let session = ensure_fresh_access_token(&app).await?;
    let client = build_http_client(12)?;
    let resp = client
        .post(format!("{FEEDBACK_API_BASE}/mark-read"))
        .bearer_auth(&session.access_token)
        .json(&serde_json::json!({
            "id": feedback_id,
            "all": all.unwrap_or(false),
        }))
        .send()
        .await
        .map_err(|e| format!("标记已读失败 ({e})"))?;
    let status = resp.status();
    let val: serde_json::Value = resp.json().await.unwrap_or_else(|_| serde_json::json!({}));
    // Only report success when the server actually recorded it; otherwise the UI would clear the
    // unread badge locally while the official replies stay unread on the server.
    let code_ok = val
        .get("code")
        .and_then(|v| v.as_str())
        .is_none_or(|code| code == "00000");
    if !status.is_success() || !code_ok {
        let msg = val
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("标记已读失败，请确认登录状态后重试");
        return Err(msg.to_string());
    }
    Ok(())
}

#[tauri::command]
pub async fn delete_fwpt_account_direct(
    app: AppHandle,
    password: String,
) -> Result<String, String> {
    if password.is_empty() {
        return Err("请输入当前登录密码以确认注销".to_string());
    }
    let session = ensure_fresh_access_token(&app).await?;
    let client = build_http_client(15)?;
    let resp = client
        .post(format!("{DEFAULT_FWPT_AUTH_ISSUER}/delete-account"))
        .bearer_auth(&session.access_token)
        .json(&serde_json::json!({ "password": password, "confirm": "DELETE" }))
        .send()
        .await
        .map_err(|e| format!("连接账号服务失败 ({e})"))?;
    let status = resp.status();
    let val: serde_json::Value = resp.json().await.unwrap_or_else(|_| serde_json::json!({}));
    if !status.is_success() || val.get("code").and_then(|v| v.as_i64()).unwrap_or(-1) != 0 {
        let msg = val
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("注销账号失败，请核对当前密码");
        return Err(msg.to_string());
    }
    let app_clr = app.clone();
    let ent = tauri::async_runtime::spawn_blocking(move || {
        let st = app_clr.state::<AppState>();
        st.clear_fwpt_account_session();
        st.resolve_entitlement_status()
    })
    .await
    .ok();
    if let Some(ent_status) = ent {
        let _ = app.emit("entitlement-updated", &ent_status);
    }
    Ok(val
        .get("message")
        .and_then(|v| v.as_str())
        .unwrap_or("账号已永久注销")
        .to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_s256_pair_matches_rfc7636_and_auth_center_requirements() {
        let (verifier, challenge, state) = generate_pkce_pair();
        assert!(verifier.len() >= 43 && verifier.len() <= 128);
        assert!(!verifier.contains('='));
        assert!(!challenge.contains('='));
        assert!(!state.is_empty());

        let expected = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        assert_eq!(challenge, expected);
    }

    #[test]
    fn callback_query_parser_handles_code_state_and_ignores_favicon() {
        let target = parse_http_request_target(
            "GET /callback?code=abc%2B123&state=xyz_99 HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
        )
        .expect("target");
        let params = parse_callback_query(target).expect("callback params");
        assert_eq!(params.get("code").map(String::as_str), Some("abc+123"));
        assert_eq!(params.get("state").map(String::as_str), Some("xyz_99"));

        assert!(parse_callback_query("/favicon.ico").is_none());
        assert_eq!(
            percent_encode_query_component("http://127.0.0.1:54321/callback"),
            "http%3A%2F%2F127.0.0.1%3A54321%2Fcallback"
        );
    }

    #[test]
    fn callback_result_html_escapes_xss_payloads() {
        let html = callback_result_html(
            "Error <script>alert(1)</script>",
            "bad & \"quoted\" 'single' <img src=x onerror=alert(1)>",
            false,
        );
        assert!(!html.contains("<script>"));
        assert!(!html.contains("<img src=x"));
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(html.contains("&amp; &quot;quoted&quot; &#39;single&#39;"));
    }

    #[test]
    fn format_amount_yuan_handles_numbers_and_strings() {
        assert_eq!(format_amount_yuan(Some(&serde_json::json!(30))), "30.00");
        assert_eq!(format_amount_yuan(Some(&serde_json::json!(11.5))), "11.50");
        assert_eq!(
            format_amount_yuan(Some(&serde_json::json!(" 30.00 "))),
            "30.00"
        );
        assert_eq!(format_amount_yuan(None), "");
    }

    #[test]
    fn online_activate_request_serializes_optional_existing_token_in_camel_case() {
        let fresh = OnlineActivateRequest {
            license_code: "PS-AAAA-BBBB-CCCC-DDDD",
            device_id: "hw2-test",
            device_label: "Windows x64 (PC)".to_string(),
            platform: "windows",
            existing_license_token: None,
        };
        let fresh_json = serde_json::to_string(&fresh).expect("serialize fresh req");
        assert!(!fresh_json.contains("existingLicenseToken"));

        let stacked = OnlineActivateRequest {
            existing_license_token: Some("PINSHOT1.abc.def"),
            ..fresh
        };
        let stacked_json = serde_json::to_string(&stacked).expect("serialize stacked req");
        assert!(stacked_json.contains("\"existingLicenseToken\":\"PINSHOT1.abc.def\""));

        let legacy_resp: OnlineActivateResponse =
            serde_json::from_str("{\"ok\":true,\"licenseToken\":\"PINSHOT1.a.b\"}")
                .expect("legacy OnlineActivateResponse");
        assert!(legacy_resp.ok);
        assert!(!legacy_resp.stacked);

        let stacked_resp: OnlineActivateResponse = serde_json::from_str(
            "{\"ok\":true,\"stacked\":true,\"licenseToken\":\"PINSHOT1.a.b\"}",
        )
        .expect("stacked OnlineActivateResponse");
        assert!(stacked_resp.ok);
        assert!(stacked_resp.stacked);
    }

    #[test]
    fn direct_auth_cookie_and_redirect_code_parsers_work_strictly() {
        let headers = [
            "other=1; Path=/",
            "fwpt_auth_csrf=tok_ABC-123_xyz; Path=/auth; HttpOnly; SameSite=Lax",
        ];
        assert_eq!(
            extract_cookie_value(headers.into_iter(), "fwpt_auth_csrf").as_deref(),
            Some("tok_ABC-123_xyz")
        );
        assert_eq!(extract_cookie_value(headers.into_iter(), "missing"), None);

        let code = extract_auth_code_from_redirect_url(
            "http://127.0.0.1:18492/callback?code=auth_9988&state=st_ok",
            "st_ok",
        )
        .expect("valid redirect code");
        assert_eq!(code, "auth_9988");

        assert!(extract_auth_code_from_redirect_url(
            "http://127.0.0.1:18492/callback?code=auth_9988&state=wrong",
            "st_ok",
        )
        .is_err());
        assert!(extract_auth_code_from_redirect_url(
            "http://127.0.0.1:18492/callback?error=access_denied&error_description=denied",
            "st_ok",
        )
        .is_err());
    }
}
