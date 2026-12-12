//! Unified FWPT platform fleet telemetry reporter for PinShot Desktop.
//!
//! Strictly post-consent: only sends minimal anonymous device check-ins once the user has
//! accepted the privacy consent gate. Never blocks UI startup and silently ignores errors.

use crate::state::AppState;
use pinshot_core::APP_VERSION;
use pinshot_platform::describe_local_device_label;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::time::Duration;
use tauri::{AppHandle, Manager};

pub const DEFAULT_PLATFORM_PING_URL: &str = "https://fwpt.cn/api/v1/inquiry/device-ping";
const INITIAL_DELAY_SECS: u64 = 5;
const HEARTBEAT_INTERVAL_SECS: u64 = 30 * 60;
const REQUEST_TIMEOUT_SECS: u64 = 6;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DevicePingPayload {
    app_key: &'static str,
    device_id: String,
    app_version: &'static str,
    os: &'static str,
    arch: &'static str,
    channel: &'static str,
    device_name: String,
}

fn is_opted_out() -> bool {
    for key in ["PINSHOT_TELEMETRY_OPT_OUT", "FWPT_TELEMETRY_OPT_OUT"] {
        if let Ok(val) = std::env::var(key) {
            let v = val.trim().to_ascii_lowercase();
            if matches!(v.as_str(), "1" | "true" | "yes" | "on") {
                return true;
            }
        }
    }
    false
}

fn resolve_endpoint() -> String {
    std::env::var("FWPT_PLATFORM_PING_URL")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| s.starts_with("https://") || s.starts_with("http://127.0.0.1"))
        .unwrap_or_else(|| DEFAULT_PLATFORM_PING_URL.to_string())
}

pub fn compute_anonymous_device_id(raw_device_id: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"pinshot-fleet-v1|");
    hasher.update(raw_device_id.trim().as_bytes());
    let digest = hasher.finalize();
    let mut out = String::with_capacity(32);
    for b in &digest[..16] {
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn detect_channel() -> &'static str {
    match std::env::consts::OS {
        "windows" => "desktop-windows",
        "macos" => "desktop-macos",
        "linux" => "desktop-linux",
        _ => "desktop",
    }
}

pub async fn run_background_reporter(app: AppHandle) {
    if is_opted_out() {
        return;
    }
    tokio::time::sleep(Duration::from_secs(INITIAL_DELAY_SECS)).await;

    let Ok(client) = reqwest::Client::builder()
        .timeout(Duration::from_secs(REQUEST_TIMEOUT_SECS))
        .connect_timeout(Duration::from_secs(4))
        .user_agent(format!("PinShot-Desktop/{APP_VERSION}"))
        .build()
    else {
        return;
    };
    let endpoint = resolve_endpoint();

    loop {
        if !is_opted_out() {
            let app_chk = app.clone();
            let maybe_payload = tauri::async_runtime::spawn_blocking(move || {
                let st = app_chk.state::<AppState>();
                let consented = st
                    .privacy_consent
                    .lock()
                    .map(|c| c.accepted)
                    .unwrap_or(false);
                if !consented {
                    return None;
                }
                let raw_id = st.get_or_init_device_id();
                let label = describe_local_device_label()
                    .trim()
                    .chars()
                    .take(64)
                    .collect();
                Some(DevicePingPayload {
                    app_key: "pinshot",
                    device_id: compute_anonymous_device_id(&raw_id),
                    app_version: APP_VERSION,
                    os: std::env::consts::OS,
                    arch: std::env::consts::ARCH,
                    channel: detect_channel(),
                    device_name: label,
                })
            })
            .await
            .ok()
            .flatten();

            if let Some(payload) = maybe_payload {
                let _ = client.post(&endpoint).json(&payload).send().await;
            }
        }
        tokio::time::sleep(Duration::from_secs(HEARTBEAT_INTERVAL_SECS)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anonymous_device_id_is_deterministic_32_hex() {
        let a = compute_anonymous_device_id("dev-abc-123");
        let b = compute_anonymous_device_id("dev-abc-123");
        let c = compute_anonymous_device_id("dev-xyz-999");
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_eq!(a.len(), 32);
        assert!(a.chars().all(|ch| ch.is_ascii_hexdigit()));
    }
}
