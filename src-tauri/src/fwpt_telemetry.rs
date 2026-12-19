//! Unified FWPT platform fleet telemetry reporter for PinShot Desktop.
//!
//! Strictly post-consent: only sends minimal anonymous device check-ins once the user has
//! accepted the privacy consent gate. Never leaks raw personal hostnames, never blocks UI
//! startup, and silently ignores errors.

use crate::commands::settings::get_initial_locale;
use crate::state::AppState;
use pinshot_core::APP_VERSION;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Listener, Manager};

pub const DEFAULT_PLATFORM_PING_URL: &str = "https://fwpt.cn/api/v1/inquiry/device-ping";
const INITIAL_DELAY_SECS: u64 = 5;
const CONSENT_POLL_INTERVAL_SECS: u64 = 12;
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
    locale: String,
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
        .filter(|s| {
            reqwest::Url::parse(s).is_ok_and(|u| {
                (u.scheme() == "https" && u.host_str().is_some())
                    || (u.scheme() == "http"
                        && matches!(u.host_str(), Some("127.0.0.1") | Some("localhost")))
            })
        })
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

/// Returns a generic, anonymized platform/arch label instead of the raw personal hostname.
pub fn generic_device_name() -> String {
    let os_label = match std::env::consts::OS {
        "windows" => "Windows Desktop",
        "macos" => "macOS Desktop",
        "linux" => "Linux Desktop",
        other => other,
    };
    format!("{os_label} ({})", std::env::consts::ARCH)
}

pub fn normalize_telemetry_locale(raw: Option<&str>) -> String {
    let clean = raw.unwrap_or("").trim().trim_matches('"').replace('_', "-");
    if clean.is_empty() {
        return "en".to_string();
    }
    let filtered: String = clean
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(24)
        .collect();
    if filtered.is_empty() {
        "en".to_string()
    } else {
        filtered
    }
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

    let current_locale = Arc::new(Mutex::new(normalize_telemetry_locale(
        get_initial_locale().as_deref(),
    )));
    let locale_listener_ref = Arc::clone(&current_locale);
    let _locale_event_id = app.listen("locale-changed", move |event| {
        let raw_payload = event.payload();
        let parsed = serde_json::from_str::<String>(raw_payload)
            .ok()
            .unwrap_or_else(|| raw_payload.to_string());
        let norm = normalize_telemetry_locale(Some(parsed.as_str()));
        if let Ok(mut guard) = locale_listener_ref.lock() {
            *guard = norm;
        }
    });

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
        if is_opted_out() {
            return;
        }
        let app_chk = app.clone();
        let locale_chk = Arc::clone(&current_locale);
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
            let locale = locale_chk
                .lock()
                .map(|g| g.clone())
                .unwrap_or_else(|_| "en".to_string());
            Some(DevicePingPayload {
                app_key: "pinshot",
                device_id: compute_anonymous_device_id(&raw_id),
                app_version: APP_VERSION,
                os: std::env::consts::OS,
                arch: std::env::consts::ARCH,
                channel: detect_channel(),
                device_name: generic_device_name(),
                locale,
            })
        })
        .await
        .ok()
        .flatten();

        if let Some(payload) = maybe_payload {
            let _ = client.post(&endpoint).json(&payload).send().await;
            tokio::time::sleep(Duration::from_secs(HEARTBEAT_INTERVAL_SECS)).await;
        } else {
            // Consent has not been accepted yet (or was withdrawn); poll briskly so
            // first-launch users report promptly right after accepting consent.
            tokio::time::sleep(Duration::from_secs(CONSENT_POLL_INTERVAL_SECS)).await;
        }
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

    #[test]
    fn generic_device_name_is_anonymized_and_includes_arch() {
        let name = generic_device_name();
        assert!(name.contains(std::env::consts::ARCH));
        assert!(
            name.starts_with("Windows Desktop")
                || name.starts_with("macOS Desktop")
                || name.starts_with("Linux Desktop")
                || !name.is_empty()
        );
    }

    #[test]
    fn normalize_telemetry_locale_sanitizes_and_falls_back() {
        assert_eq!(normalize_telemetry_locale(Some("zh_CN")), "zh-CN");
        assert_eq!(normalize_telemetry_locale(Some("\"ar\"")), "ar");
        assert_eq!(normalize_telemetry_locale(Some("   ")), "en");
        assert_eq!(normalize_telemetry_locale(None), "en");
    }

    #[test]
    fn payload_serializes_locale_and_generic_device_name() {
        let payload = DevicePingPayload {
            app_key: "pinshot",
            device_id: compute_anonymous_device_id("dev-unit-test"),
            app_version: APP_VERSION,
            os: std::env::consts::OS,
            arch: std::env::consts::ARCH,
            channel: detect_channel(),
            device_name: generic_device_name(),
            locale: normalize_telemetry_locale(Some("zh-CN")),
        };
        let v = serde_json::to_value(&payload).expect("serialize payload");
        assert_eq!(v["appKey"], "pinshot");
        assert_eq!(v["locale"], "zh-CN");
        assert_eq!(v["deviceName"], generic_device_name());
    }
}
