use crate::state::AppState;
use crate::windows;
use pinshot_core::{
    default_hotkeys, is_safe_http_url, AppSettings, CornerToastPayload, HotkeyAction,
    HotkeyBinding, HotkeyRegistrationReport, PrivacyConsentState, UpdateCheckResult,
    APP_DISPLAY_NAME, APP_IDENTIFIER, APP_VERSION, PRIVACY_POLICY_VERSION,
};
use pinshot_platform::{
    check_permissions, copy_text_to_clipboard, list_displays, now_epoch_ms,
    request_screen_capture_permission as platform_req_screen_perm, PlatformPermissions,
};
use serde::Deserialize;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_autostart::ManagerExt;

const UPDATE_MANIFEST_URL: &str = "https://fwpt.cn/portal/downloads/pinshot-desktop/latest.json";
const DEFAULT_RELEASE_URL: &str = "https://fwpt.cn/pinshot.html";

#[derive(Deserialize)]
struct RemoteLatestManifest {
    version: Option<String>,
    notes: Option<String>,
    #[serde(
        alias = "releaseUrl",
        alias = "release_url",
        alias = "url",
        alias = "downloadUrl",
        alias = "download_url"
    )]
    release_url: Option<String>,
}

/// Parses a semantic version string (`v1.0.3`, `1.2.0-beta.1`, `1.2`) into `(major, minor, patch)`.
pub fn parse_semver_triplet(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim();
    let without_v = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    let core = without_v.split(['-', '+']).next()?.trim();
    if core.is_empty() {
        return None;
    }
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

/// Returns `true` strictly when `latest` represents a higher `(major, minor, patch)` than `current`.
pub fn is_newer_semver(current: &str, latest: &str) -> bool {
    match (parse_semver_triplet(current), parse_semver_triplet(latest)) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => false,
    }
}

#[tauri::command]
pub fn get_app_settings(state: State<'_, AppState>) -> Result<AppSettings, String> {
    let guard = state
        .settings
        .lock()
        .map_err(|_| "settings lock poisoned".to_string())?;
    Ok(guard.clone())
}

#[tauri::command]
pub fn save_app_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    mut settings: AppSettings,
) -> Result<AppSettings, String> {
    let hotkeys_changed = {
        let mut guard = state
            .settings
            .lock()
            .map_err(|_| "settings lock poisoned".to_string())?;
        let changed = guard.hotkeys != settings.hotkeys;
        *guard = settings.clone();
        state.persist_settings(&guard);
        changed
    };
    if hotkeys_changed {
        let updated_hotkeys = crate::apply_registered_hotkeys(&app, &state);
        settings.hotkeys = updated_hotkeys.clone();
        let _ = app.emit("hotkeys-updated", &updated_hotkeys);
    }
    let _ = app.emit("settings-updated", &settings);
    Ok(settings)
}

#[tauri::command]
pub fn update_hotkey_binding(
    app: AppHandle,
    state: State<'_, AppState>,
    action: HotkeyAction,
    shortcut: String,
    enabled: bool,
) -> Result<Vec<HotkeyBinding>, String> {
    {
        let mut guard = state
            .settings
            .lock()
            .map_err(|_| "settings lock poisoned".to_string())?;
        if let Some(binding) = guard.hotkeys.iter_mut().find(|h| h.action == action) {
            binding.shortcut = shortcut.trim().to_string();
            binding.enabled = enabled;
            binding.conflict_message.clear();
        }
        state.persist_settings(&guard);
    }
    let updated = crate::apply_registered_hotkeys(&app, &state);
    let _ = app.emit("hotkeys-updated", &updated);
    Ok(updated)
}

#[tauri::command]
pub fn rebind_hotkeys(
    app: AppHandle,
    state: State<'_, AppState>,
    bindings: Vec<HotkeyBinding>,
) -> Result<Vec<HotkeyRegistrationReport>, String> {
    {
        let mut guard = state
            .settings
            .lock()
            .map_err(|_| "settings lock poisoned".to_string())?;
        guard.hotkeys = bindings;
        state.persist_settings(&guard);
    }
    let reports = crate::rebind_global_shortcuts(&app, &state);
    if let Ok(settings) = state.settings.lock() {
        let _ = app.emit("hotkeys-updated", &settings.hotkeys);
        let _ = app.emit("settings-updated", &*settings);
    }
    Ok(reports)
}

#[tauri::command]
pub fn reset_default_hotkeys(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<HotkeyRegistrationReport>, String> {
    {
        let mut guard = state
            .settings
            .lock()
            .map_err(|_| "settings lock poisoned".to_string())?;
        guard.hotkeys = default_hotkeys();
        state.persist_settings(&guard);
    }
    let reports = crate::rebind_global_shortcuts(&app, &state);
    if let Ok(settings) = state.settings.lock() {
        let _ = app.emit("hotkeys-updated", &settings.hotkeys);
        let _ = app.emit("settings-updated", &*settings);
    }
    Ok(reports)
}

#[tauri::command]
pub fn get_hotkey_statuses(
    state: State<'_, AppState>,
) -> Result<Vec<HotkeyRegistrationReport>, String> {
    let existing = state
        .hotkey_reports
        .lock()
        .map_err(|_| "hotkey_reports lock poisoned".to_string())?
        .clone();
    if !existing.is_empty() {
        return Ok(existing);
    }
    let hotkeys = state
        .settings
        .lock()
        .map_err(|_| "settings lock poisoned".to_string())?
        .hotkeys
        .clone();
    Ok(hotkeys
        .into_iter()
        .map(|h| {
            let conflict = if h.conflict_message.trim().is_empty() {
                None
            } else {
                Some(h.conflict_message.clone())
            };
            HotkeyRegistrationReport {
                action: h.action,
                shortcut: h.shortcut,
                registered: h.enabled && conflict.is_none(),
                conflict_message: conflict,
            }
        })
        .collect())
}

#[tauri::command]
pub fn show_corner_toast(
    app: AppHandle,
    state: State<'_, AppState>,
    payload: CornerToastPayload,
) -> Result<(), String> {
    let enabled = state
        .settings
        .lock()
        .map(|s| s.show_corner_toast)
        .unwrap_or(true);
    if !enabled {
        return Ok(());
    }
    windows::show_corner_toast(&app, Arc::clone(&state.toast_generation), &payload)
}

#[tauri::command]
pub fn set_autostart_enabled(
    app: AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<bool, String> {
    let manager = app.autolaunch();
    if enabled {
        manager
            .enable()
            .map_err(|e| format!("启用开机自启失败: {e}"))?;
    } else {
        manager
            .disable()
            .map_err(|e| format!("关闭开机自启失败: {e}"))?;
    }
    let actual = manager.is_enabled().unwrap_or(enabled);
    if let Ok(mut guard) = state.settings.lock() {
        guard.launch_at_startup = actual;
        state.persist_settings(&guard);
    }
    Ok(actual)
}

#[tauri::command]
pub fn get_privacy_consent(state: State<'_, AppState>) -> Result<PrivacyConsentState, String> {
    let guard = state
        .privacy_consent
        .lock()
        .map_err(|_| "privacy_consent lock poisoned".to_string())?;
    Ok(guard.clone())
}

#[tauri::command]
pub fn accept_privacy_consent(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<PrivacyConsentState, String> {
    let next = PrivacyConsentState {
        accepted: true,
        version: PRIVACY_POLICY_VERSION.to_string(),
        accepted_at: now_epoch_ms(),
    };
    {
        let mut guard = state
            .privacy_consent
            .lock()
            .map_err(|_| "privacy_consent lock poisoned".to_string())?;
        *guard = next.clone();
        state.persist_privacy_consent(&guard);
    }
    let _ = state.get_or_init_device_id();
    let ent = state.resolve_entitlement_status();
    let _ = crate::apply_registered_hotkeys(&app, &state);
    let _ = app.emit("privacy-consent-updated", &next);
    let _ = app.emit("entitlement-updated", &ent);
    Ok(next)
}

#[tauri::command]
pub fn withdraw_privacy_consent(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let reset = PrivacyConsentState::default();
    if let Ok(mut guard) = state.privacy_consent.lock() {
        *guard = reset;
        state.persist_privacy_consent(&guard);
    }
    app.exit(0);
    Ok(())
}

#[tauri::command]
pub fn complete_onboarding(
    app: AppHandle,
    state: State<'_, AppState>,
    start_trial_now: bool,
) -> Result<AppSettings, String> {
    let updated = {
        let mut guard = state
            .settings
            .lock()
            .map_err(|_| "settings lock poisoned".to_string())?;
        guard.onboarding_completed = true;
        state.persist_settings(&guard);
        guard.clone()
    };
    if start_trial_now {
        if let Ok(ent) = state.start_trial() {
            let _ = app.emit("entitlement-updated", &ent);
        }
    }
    let _ = app.emit("settings-updated", &updated);
    Ok(updated)
}

#[tauri::command]
pub fn dismiss_rating_prompt(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AppSettings, String> {
    let updated = {
        let mut guard = state
            .settings
            .lock()
            .map_err(|_| "settings lock poisoned".to_string())?;
        guard.rating_prompt_dismissed = true;
        state.persist_settings(&guard);
        guard.clone()
    };
    let _ = app.emit("settings-updated", &updated);
    Ok(updated)
}

#[tauri::command]
pub fn get_platform_permissions() -> Result<PlatformPermissions, String> {
    Ok(check_permissions())
}

#[tauri::command]
pub fn request_screen_capture_permission() -> Result<bool, String> {
    Ok(platform_req_screen_perm())
}

#[tauri::command]
pub fn build_support_diagnostics(state: State<'_, AppState>) -> Result<String, String> {
    Ok(format_diagnostics_report(&state))
}

#[tauri::command]
pub fn copy_support_diagnostics(state: State<'_, AppState>) -> Result<String, String> {
    let report = format_diagnostics_report(&state);
    copy_text_to_clipboard(&report).map_err(|e| format!("复制诊断信息失败: {e}"))?;
    Ok(report)
}

#[tauri::command]
pub fn show_main_window(app: AppHandle) -> Result<(), String> {
    windows::show_main_window(&app);
    Ok(())
}

#[tauri::command]
pub fn exit_application(app: AppHandle) -> Result<(), String> {
    app.exit(0);
    Ok(())
}

/// Checks the official portal manifest (`latest.json`) for newer desktop releases without
/// tracking or sending any user/device identifier.
#[tauri::command]
pub async fn check_for_updates() -> Result<UpdateCheckResult, String> {
    let checked_at = now_epoch_ms();
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .user_agent(format!("PinShot-Desktop/{APP_VERSION}"))
        .build()
        .map_err(|e| format!("初始化更新检查客户端失败: {e}"))?;

    let resp = client
        .get(UPDATE_MANIFEST_URL)
        .send()
        .await
        .map_err(|e| format!("检查更新失败，请确认网络连接正常 ({e})"))?;

    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(UpdateCheckResult {
            current_version: APP_VERSION.to_string(),
            latest_version: APP_VERSION.to_string(),
            has_update: false,
            release_url: DEFAULT_RELEASE_URL.to_string(),
            notes: format!("当前已是最新版本 v{APP_VERSION}"),
            checked_at,
        });
    }

    if !resp.status().is_success() {
        return Err(format!("更新服务器响应异常 (HTTP {})", resp.status()));
    }

    let manifest: RemoteLatestManifest = resp
        .json()
        .await
        .map_err(|e| format!("解析远端更新清单失败: {e}"))?;

    let latest_version = manifest
        .version
        .map(|v| {
            let trimmed = v.trim();
            trimmed
                .strip_prefix('v')
                .or_else(|| trimmed.strip_prefix('V'))
                .unwrap_or(trimmed)
                .to_string()
        })
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| APP_VERSION.to_string());

    let has_update = is_newer_semver(APP_VERSION, &latest_version);
    let release_url = manifest
        .release_url
        .map(|u| u.trim().to_string())
        .filter(|u| is_safe_http_url(u))
        .unwrap_or_else(|| DEFAULT_RELEASE_URL.to_string());
    let notes = manifest
        .notes
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| {
            if has_update {
                format!("发现新版本 v{latest_version}，可前往官网下载最新安装包")
            } else {
                format!("当前已是最新版本 v{APP_VERSION}")
            }
        });

    Ok(UpdateCheckResult {
        current_version: APP_VERSION.to_string(),
        latest_version,
        has_update,
        release_url,
        notes,
        checked_at,
    })
}

fn format_diagnostics_report(state: &AppState) -> String {
    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
    let perms = check_permissions();
    let ent = state.resolve_entitlement_status();
    let displays = list_displays().unwrap_or_default();
    let pin_count = state.pins.lock().map(|p| p.len()).unwrap_or(0);
    let funnel = state
        .funnel_metrics
        .lock()
        .map(|m| {
            format!(
                "paywallViews={}, trialStarts={}, trialConv={}, attempts={}, successes={}",
                m.paywall_views,
                m.trial_starts,
                m.trial_conversions,
                m.purchase_attempts,
                m.purchase_successes
            )
        })
        .unwrap_or_default();
    let ffmpeg = state.media_manager.ffmpeg_status();
    let display_summary = if displays.is_empty() {
        "0".to_string()
    } else {
        displays
            .iter()
            .map(|d| format!("#{} {}x{}@{:.1}x", d.display_id, d.width_px, d.height_px, d.scale_factor))
            .collect::<Vec<_>>()
            .join(", ")
    };

    [
        format!("{APP_DISPLAY_NAME} Desktop Diagnostics (v{APP_VERSION})"),
        format!("Identifier: {APP_IDENTIFIER}"),
        format!("Platform: {} ({})", std::env::consts::OS, std::env::consts::ARCH),
        format!("Displays: {} ({})", displays.len(), display_summary),
        format!(
            "Permissions: screenCapture={}, accessibility={}, nativeOcr={}",
            perms.screen_capture_granted, perms.accessibility_granted, perms.native_ocr_available
        ),
        format!(
            "Settings: theme={:?}, format={:?}, autoDownloadDir={}, autostart={}",
            settings.theme_mode,
            settings.export_format,
            settings.auto_save_to_download_dir,
            settings.launch_at_startup
        ),
        format!(
            "Entitlement: tier={:?}, isPro={}, sigVerified={}, clockTampered={}, device={}",
            ent.tier,
            ent.is_pro,
            ent.verified_by_signature,
            ent.clock_tampered,
            state.masked_device_id()
        ),
        format!(
            "FFmpeg Optional Plugin: installed={}, verified={}",
            ffmpeg.installed, ffmpeg.verified
        ),
        format!("Active Pins: {pin_count}"),
        format!("Local Funnel: {funnel}"),
        format!("Recent Crashes: {}", state.read_recent_crash_summary()),
    ]
    .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_handles_v_prefix_prerelease_and_ordering() {
        assert!(is_newer_semver("1.0.3", "1.0.4"));
        assert!(is_newer_semver("1.0.3", "v1.1.0"));
        assert!(is_newer_semver("1.0.3", "V2.0.0-rc.1"));
        assert!(is_newer_semver("1.0.9", "1.0.10"));
        assert!(!is_newer_semver("1.0.3", "1.0.3"));
        assert!(!is_newer_semver("1.0.3", "v1.0.2"));
        assert!(!is_newer_semver("1.2.0", "1.1.9"));
        assert!(!is_newer_semver("1.0.3", "invalid"));
    }
}
