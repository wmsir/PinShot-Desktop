use crate::state::AppState;
use crate::windows;
use pinshot_core::{
    canonical_feature_tier_matrix, is_safe_http_url, EntitlementStatus, FeatureTierSpec,
    LocalFunnelMetrics, ProFeatureKey, APP_VERSION, LICENSE_PREFIX,
};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tauri::{AppHandle, Emitter, State};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OnlineActivateRequest<'a> {
    license_code: &'a str,
    device_id: &'a str,
    device_label: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OnlineActivateResponse {
    #[serde(default)]
    ok: bool,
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

#[tauri::command]
pub fn get_entitlement_status(state: State<'_, AppState>) -> Result<EntitlementStatus, String> {
    Ok(state.resolve_entitlement_status())
}

#[tauri::command]
pub fn get_feature_tier_matrix() -> Result<Vec<FeatureTierSpec>, String> {
    Ok(canonical_feature_tier_matrix())
}

#[tauri::command]
pub fn start_free_trial(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<EntitlementStatus, String> {
    let status = state.start_trial()?;
    let _ = app.emit("entitlement-updated", &status);
    Ok(status)
}

#[tauri::command]
pub fn activate_license_key(
    app: AppHandle,
    state: State<'_, AppState>,
    license_key: String,
) -> Result<EntitlementStatus, String> {
    let status = state.activate_license(&license_key)?;
    let _ = app.emit("entitlement-updated", &status);
    Ok(status)
}

#[tauri::command]
pub fn deactivate_license_key(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<EntitlementStatus, String> {
    let status = state.deactivate_license();
    let _ = app.emit("entitlement-updated", &status);
    Ok(status)
}

/// Activates a license code online against the configured `licenseServerUrl` (receiving a
/// device-bound Ed25519 `PINSHOT1.*` token and verifying it locally), or falls back seamlessly
/// to 100% offline Ed25519 verification when a signed `PINSHOT1.*` token is supplied directly.
#[tauri::command]
pub async fn activate_license_online(
    app: AppHandle,
    state: State<'_, AppState>,
    license_code: String,
) -> Result<EntitlementStatus, String> {
    let trimmed = license_code.trim().to_string();
    if trimmed.is_empty() {
        return Err("请输入有效的授权码或离线签名激活令牌".to_string());
    }

    let server_url = state
        .settings
        .lock()
        .map(|s| s.license_server_url.trim().to_string())
        .unwrap_or_default();

    // Direct offline Ed25519 token path (works 100% offline with zero network calls)
    let token_prefix = format!("{LICENSE_PREFIX}.");
    if trimmed.starts_with(&token_prefix) {
        let status = state.activate_license(&trimmed)?;
        let _ = app.emit("entitlement-updated", &status);
        return Ok(status);
    }

    if server_url.is_empty() {
        return Err(
            "当前未配置在线授权服务器地址；请粘贴以 PINSHOT1. 开头的离线授权令牌，或在「设置 → 授权」配置服务器地址"
                .to_string(),
        );
    }
    if !is_safe_http_url(&server_url) {
        return Err("在线授权服务器地址必须使用安全的 http:// 或 https:// 协议".to_string());
    }

    let device_id = state.get_or_init_device_id();
    let endpoint = format!("{}/api/v1/license/activate", server_url.trim_end_matches('/'));
    let device_label = format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH);

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent(format!("PinShot-Desktop/{APP_VERSION}"))
        .build()
        .map_err(|e| format!("初始化网络客户端失败: {e}"))?;

    let req_body = OnlineActivateRequest {
        license_code: &trimmed,
        device_id: &device_id,
        device_label,
    };
    let resp = client
        .post(&endpoint)
        .json(&req_body)
        .send()
        .await
        .map_err(|e| format!("无法连接在线授权服务器，请检查网络或改用离线 PINSHOT1 令牌 ({e})"))?;

    let http_status = resp.status();
    let body: OnlineActivateResponse = resp
        .json()
        .await
        .map_err(|e| format!("解析在线授权服务器响应失败 (HTTP {http_status}): {e}"))?;

    if !http_status.is_success() || !body.ok {
        return Err(body
            .error
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format!("在线激活失败 (HTTP {http_status})")));
    }

    let signed_token = body
        .license_token
        .or(body.token)
        .or(body.offline_token)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "授权服务器未返回有效签名令牌".to_string())?;

    // Always verify Ed25519 signature & device binding locally against DEFAULT_LICENSE_PUBLIC_KEY
    let status = state.activate_license(&signed_token)?;
    state.save_online_license_code(&trimmed);
    let _ = app.emit("entitlement-updated", &status);
    Ok(status)
}

/// Unbinds the current device from the optional online license server (best-effort) and clears
/// local keyring license credentials so the seat can be transferred to another machine.
#[tauri::command]
pub async fn deactivate_device_license(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<EntitlementStatus, String> {
    let server_url = state
        .settings
        .lock()
        .map(|s| s.license_server_url.trim().to_string())
        .unwrap_or_default();
    let stored_code = state.load_online_license_code();
    let stored_token = state.load_stored_license_token();

    if !server_url.is_empty()
        && is_safe_http_url(&server_url)
        && (stored_code.is_some() || stored_token.is_some())
    {
        let device_id = state.get_or_init_device_id();
        let endpoint = format!(
            "{}/api/v1/license/deactivate",
            server_url.trim_end_matches('/')
        );
        if let Ok(client) = reqwest::Client::builder()
            .timeout(Duration::from_secs(8))
            .user_agent(format!("PinShot-Desktop/{APP_VERSION}"))
            .build()
        {
            let payload = OnlineDeactivateRequest {
                device_id: &device_id,
                license_code: stored_code.as_deref(),
                license_token: stored_token.as_deref(),
            };
            let _ = client.post(&endpoint).json(&payload).send().await;
        }
    }

    let status = state.deactivate_license();
    let _ = app.emit("entitlement-updated", &status);
    Ok(status)
}

#[tauri::command]
pub fn open_paywall(
    app: AppHandle,
    state: State<'_, AppState>,
    trigger_feature: Option<ProFeatureKey>,
    preserve_capture: Option<bool>,
) -> Result<(), String> {
    state.track_paywall_view(trigger_feature);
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
pub fn close_paywall(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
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
