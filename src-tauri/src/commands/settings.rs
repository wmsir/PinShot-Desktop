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
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_updater::UpdaterExt;

const UPDATE_MANIFEST_URL: &str = "https://fwpt.cn/downloads/pinshot-desktop/latest.json";
const DEFAULT_RELEASE_URL: &str = "https://fwpt.cn/pinshot.html";

#[derive(Deserialize)]
struct RemotePlatformEntry {
    url: Option<String>,
}

#[derive(Deserialize)]
struct RemoteAssetEntry {
    name: String,
    #[serde(default)]
    browser_download_url: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    size: u64,
}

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
    #[serde(default)]
    platforms: std::collections::HashMap<String, RemotePlatformEntry>,
    #[serde(default)]
    assets: Vec<RemoteAssetEntry>,
}

fn is_running_portable_exe() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|p| {
            p.file_name()
                .map(|n| n.to_string_lossy().to_ascii_lowercase())
        })
        .is_some_and(|name| name.contains("portable"))
}

fn asset_arch_matches(lower: &str, arch: &str) -> bool {
    if arch == "aarch64" || arch == "arm64" {
        lower.contains("arm64") || lower.contains("aarch64")
    } else {
        lower.contains("x64") || lower.contains("x86_64") || lower.contains("amd64")
    }
}

fn pick_pinshot_update_asset(manifest: &RemoteLatestManifest) -> (String, String, u64) {
    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;
    let prefer_portable = is_running_portable_exe();

    let find_asset = |pred: &dyn Fn(&str) -> bool| {
        manifest
            .assets
            .iter()
            .find(|a| pred(&a.name.to_ascii_lowercase()))
    };

    let picked = match os {
        "windows" => {
            if prefer_portable {
                find_asset(&|n| n.ends_with("-portable.exe") && asset_arch_matches(n, arch))
                    .or_else(|| {
                        find_asset(&|n| n.ends_with("-setup.exe") && asset_arch_matches(n, arch))
                    })
                    .or_else(|| find_asset(&|n| n.ends_with("-portable.exe")))
                    .or_else(|| find_asset(&|n| n.ends_with("-setup.exe")))
            } else {
                find_asset(&|n| n.ends_with("-setup.exe") && asset_arch_matches(n, arch))
                    .or_else(|| find_asset(&|n| n.ends_with(".msi") && asset_arch_matches(n, arch)))
                    .or_else(|| {
                        find_asset(&|n| n.ends_with("-portable.exe") && asset_arch_matches(n, arch))
                    })
                    .or_else(|| find_asset(&|n| n.ends_with("-setup.exe")))
            }
        }
        "macos" => find_asset(&|n| n.ends_with(".dmg") && asset_arch_matches(n, arch))
            .or_else(|| find_asset(&|n| n.ends_with(".dmg"))),
        _ => find_asset(&|n| n.ends_with(".deb") && asset_arch_matches(n, arch))
            .or_else(|| find_asset(&|n| n.ends_with(".appimage") && asset_arch_matches(n, arch)))
            .or_else(|| find_asset(&|n| n.ends_with(".rpm") && asset_arch_matches(n, arch))),
    };

    if let Some(a) = picked {
        let raw_url = if !a.browser_download_url.trim().is_empty() {
            a.browser_download_url.trim()
        } else {
            a.url.trim()
        };
        if is_safe_http_url(raw_url) {
            return (raw_url.to_string(), a.name.clone(), a.size);
        }
    }

    let platform_key = match (os, arch) {
        ("windows", "aarch64") => "windows-aarch64",
        ("windows", _) => "windows-x86_64",
        ("macos", "aarch64") => "darwin-aarch64",
        ("macos", _) => "darwin-x86_64",
        (_, "aarch64") => "linux-aarch64",
        _ => "linux-x86_64",
    };
    // The Tauri updater manifest only lists the NSIS installer for Windows. A portable build must
    // never be pointed at that installer (it would install a second copy beside the portable exe
    // and leave the portable one outdated), so portable users fall back to the official download page.
    if os == "windows" && prefer_portable {
        return (String::new(), String::new(), 0);
    }
    if let Some(entry) = manifest.platforms.get(platform_key) {
        if let Some(raw_url) = entry.url.as_deref().map(str::trim) {
            if is_safe_http_url(raw_url) {
                let name = raw_url.rsplit('/').next().unwrap_or_default().to_string();
                return (raw_url.to_string(), name, 0);
            }
        }
    }
    (String::new(), String::new(), 0)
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
pub async fn save_app_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    mut settings: AppSettings,
) -> Result<AppSettings, String> {
    settings.record_countdown_explicit = true;
    settings.tray_left_click_explicit = true;
    let trimmed_license_url = settings.license_server_url.trim().to_string();
    if !trimmed_license_url.is_empty()
        && !crate::state::is_trusted_fwpt_license_origin(&trimmed_license_url)
    {
        return Err("授权与账号服务地址仅允许指向官方 HTTPS 域名 (fwpt.cn)".to_string());
    }
    settings.license_server_url = trimmed_license_url;
    let app_bg = app.clone();
    let settings_to_save = settings.clone();
    let (hotkeys_changed, split_dock_changed, has_secret, has_tr_secret) =
        tauri::async_runtime::spawn_blocking(move || {
            let st = app_bg.state::<AppState>();
            let has_secret = st.has_upload_secret();
            let has_tr_secret = st.has_translation_secret();
            let mut next = settings_to_save;
            next.image_upload.has_secret = has_secret;
            next.translation_config.has_secret = has_tr_secret;
            next.split_dock_config.width_logical = next.split_dock_config.width_logical.clamp(
                pinshot_core::MIN_SPLIT_DOCK_LOGICAL_WIDTH,
                pinshot_core::MAX_SPLIT_DOCK_LOGICAL_WIDTH,
            );
            let (changed, dock_changed, snap) = {
                let mut guard = st
                    .settings
                    .lock()
                    .map_err(|_| "settings lock poisoned".to_string())?;
                let changed = guard.hotkeys != next.hotkeys;
                let dock_changed = guard.split_dock_config != next.split_dock_config;
                *guard = next;
                (changed, dock_changed, guard.clone())
            };
            st.persist_settings(&snap);
            Ok::<(bool, bool, bool, bool), String>((
                changed,
                dock_changed,
                has_secret,
                has_tr_secret,
            ))
        })
        .await
        .map_err(|e| format!("保存设置线程异常: {e}"))??;
    settings.image_upload.has_secret = has_secret;
    settings.translation_config.has_secret = has_tr_secret;
    settings.split_dock_config.width_logical = settings.split_dock_config.width_logical.clamp(
        pinshot_core::MIN_SPLIT_DOCK_LOGICAL_WIDTH,
        pinshot_core::MAX_SPLIT_DOCK_LOGICAL_WIDTH,
    );

    if split_dock_changed {
        let dock_is_open = if let Ok(mut dock) = state.split_dock.lock() {
            dock.edge = settings.split_dock_config.edge;
            dock.width_logical = settings.split_dock_config.width_logical;
            dock.reserve_work_area = settings.split_dock_config.reserve_work_area;
            dock.exclude_from_capture = settings.split_dock_config.exclude_from_capture;
            dock.open
        } else {
            false
        };
        if dock_is_open {
            let _ =
                crate::commands::split::apply_split_dock_window_and_work_area(&app, &state, false);
        }
    }

    if hotkeys_changed {
        let updated_hotkeys = crate::apply_registered_hotkeys(&app, &state);
        settings.hotkeys = updated_hotkeys.clone();
        let _ = app.emit("hotkeys-updated", &updated_hotkeys);
    }
    windows::sync_main_window_theme(&app);
    let _ = app.emit("settings-updated", &settings);
    if settings.history_retention_days > 0 {
        // Apply a newly chosen auto-cleanup period right away, off the UI thread.
        let app_retention = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            crate::apply_history_retention(&app_retention);
        });
    }
    Ok(settings)
}

#[tauri::command]
pub async fn update_hotkey_binding(
    app: AppHandle,
    state: State<'_, AppState>,
    action: HotkeyAction,
    shortcut: String,
    enabled: bool,
) -> Result<Vec<HotkeyBinding>, String> {
    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let snap = {
            let mut guard = st
                .settings
                .lock()
                .map_err(|_| "settings lock poisoned".to_string())?;
            if let Some(binding) = guard.hotkeys.iter_mut().find(|h| h.action == action) {
                binding.shortcut = shortcut.trim().to_string();
                binding.enabled = enabled;
                binding.conflict_message.clear();
            }
            guard.clone()
        };
        st.persist_settings(&snap);
        Ok::<(), String>(())
    })
    .await
    .map_err(|e| format!("更新快捷键线程异常: {e}"))??;

    let updated = crate::apply_registered_hotkeys(&app, &state);
    crate::windows::sync_recording_border_menu_state(&app, None);
    let _ = app.emit("hotkeys-updated", &updated);
    Ok(updated)
}

/// Releases (or restores) PinShot's global shortcuts while the settings page records a new one.
#[tauri::command]
pub async fn suspend_global_hotkeys(app: AppHandle, suspend: bool) -> Result<(), String> {
    crate::set_global_hotkeys_suspended(&app, suspend);
    Ok(())
}

#[tauri::command]
pub async fn rebind_hotkeys(
    app: AppHandle,
    state: State<'_, AppState>,
    bindings: Vec<HotkeyBinding>,
) -> Result<Vec<HotkeyRegistrationReport>, String> {
    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let snap = {
            let mut guard = st
                .settings
                .lock()
                .map_err(|_| "settings lock poisoned".to_string())?;
            guard.hotkeys = bindings;
            guard.clone()
        };
        st.persist_settings(&snap);
        Ok::<(), String>(())
    })
    .await
    .map_err(|e| format!("绑定快捷键线程异常: {e}"))??;

    let reports = crate::rebind_global_shortcuts(&app, &state);
    crate::windows::sync_recording_border_menu_state(&app, None);
    if let Ok(settings) = state.settings.lock() {
        let _ = app.emit("hotkeys-updated", &settings.hotkeys);
        let _ = app.emit("settings-updated", &*settings);
    }
    Ok(reports)
}

#[tauri::command]
pub async fn reset_default_hotkeys(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<HotkeyRegistrationReport>, String> {
    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let snap = {
            let mut guard = st
                .settings
                .lock()
                .map_err(|_| "settings lock poisoned".to_string())?;
            guard.hotkeys = default_hotkeys();
            guard.clone()
        };
        st.persist_settings(&snap);
        Ok::<(), String>(())
    })
    .await
    .map_err(|e| format!("重置快捷键线程异常: {e}"))??;

    let reports = crate::rebind_global_shortcuts(&app, &state);
    crate::windows::sync_recording_border_menu_state(&app, None);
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
pub async fn show_corner_toast(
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
pub async fn set_autostart_enabled(app: AppHandle, enabled: bool) -> Result<bool, String> {
    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let manager = app_bg.autolaunch();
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
        let st = app_bg.state::<AppState>();
        let updated_settings = st.settings.lock().ok().map(|mut guard| {
            guard.launch_at_startup = actual;
            guard.clone()
        });
        if let Some(updated) = updated_settings {
            st.persist_settings(&updated);
            let _ = app_bg.emit("settings-updated", &updated);
        }
        Ok::<bool, String>(actual)
    })
    .await
    .map_err(|e| format!("设置开机自启线程异常: {e}"))?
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
pub async fn accept_privacy_consent(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<PrivacyConsentState, String> {
    let app_bg = app.clone();
    let (next, ent) = tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let next = PrivacyConsentState {
            accepted: true,
            version: PRIVACY_POLICY_VERSION.to_string(),
            accepted_at: now_epoch_ms(),
        };
        {
            let mut guard = st
                .privacy_consent
                .lock()
                .map_err(|_| "privacy_consent lock poisoned".to_string())?;
            *guard = next.clone();
            st.persist_privacy_consent(&guard);
        }
        let _ = st.get_or_init_device_id();
        let has_secret = st.has_upload_secret();
        let has_tr_secret = st.has_translation_secret();
        if let Ok(mut cfg) = st.settings.lock() {
            cfg.image_upload.has_secret = has_secret;
            cfg.translation_config.has_secret = has_tr_secret;
        }
        let ent = st.ensure_auto_trial_if_eligible();
        Ok::<_, String>((next, ent))
    })
    .await
    .map_err(|e| format!("保存隐私授权线程异常: {e}"))??;

    let _ = crate::apply_registered_hotkeys(&app, &state);
    let _ = app.emit("privacy-consent-updated", &next);
    let _ = app.emit("entitlement-updated", &ent);
    Ok(next)
}

#[tauri::command]
pub async fn withdraw_privacy_consent(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let reset = PrivacyConsentState::default();
    if let Ok(mut guard) = state.privacy_consent.lock() {
        *guard = reset;
        state.persist_privacy_consent(&guard);
    }
    request_graceful_app_exit(&app);
    Ok(())
}

#[tauri::command]
pub async fn complete_onboarding(
    app: AppHandle,
    start_trial_now: bool,
) -> Result<AppSettings, String> {
    let app_bg = app.clone();
    let (updated, trial_ent) = tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let updated = {
            let mut guard = st
                .settings
                .lock()
                .map_err(|_| "settings lock poisoned".to_string())?;
            guard.onboarding_completed = true;
            guard.clone()
        };
        st.persist_settings(&updated);
        let trial_ent = if start_trial_now {
            st.start_trial().ok()
        } else {
            None
        };
        Ok::<_, String>((updated, trial_ent))
    })
    .await
    .map_err(|e| format!("完成引导线程异常: {e}"))??;

    if let Some(ent) = trial_ent {
        let _ = app.emit("entitlement-updated", &ent);
    }
    let _ = app.emit("settings-updated", &updated);
    Ok(updated)
}

#[tauri::command]
pub async fn dismiss_rating_prompt(app: AppHandle) -> Result<AppSettings, String> {
    let app_bg = app.clone();
    let updated = tauri::async_runtime::spawn_blocking(move || {
        let st = app_bg.state::<AppState>();
        let updated = {
            let mut guard = st
                .settings
                .lock()
                .map_err(|_| "settings lock poisoned".to_string())?;
            guard.rating_prompt_dismissed = true;
            guard.clone()
        };
        st.persist_settings(&updated);
        Ok::<AppSettings, String>(updated)
    })
    .await
    .map_err(|e| format!("更新引导状态线程异常: {e}"))??;
    let _ = app.emit("settings-updated", &updated);
    Ok(updated)
}

#[tauri::command]
pub async fn get_platform_permissions() -> Result<PlatformPermissions, String> {
    tauri::async_runtime::spawn_blocking(check_permissions)
        .await
        .map_err(|e| format!("检查系统权限线程异常: {e}"))
}

#[tauri::command]
pub async fn request_screen_capture_permission() -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(platform_req_screen_perm)
        .await
        .map_err(|e| format!("请求录屏权限线程异常: {e}"))
}

#[tauri::command]
pub async fn build_support_diagnostics(app: AppHandle) -> Result<String, String> {
    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        format_diagnostics_report(&app_bg.state::<AppState>())
    })
    .await
    .map_err(|e| format!("生成诊断报告线程异常: {e}"))
}

#[tauri::command]
pub async fn copy_support_diagnostics(app: AppHandle) -> Result<String, String> {
    let app_bg = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let report = format_diagnostics_report(&app_bg.state::<AppState>());
        copy_text_to_clipboard(&report).map_err(|e| format!("复制诊断信息失败: {e}"))?;
        Ok::<String, String>(report)
    })
    .await
    .map_err(|e| format!("复制诊断信息线程异常: {e}"))?
}

#[tauri::command]
pub async fn show_main_window(app: AppHandle) -> Result<(), String> {
    windows::show_main_window(&app);
    Ok(())
}

/// Signals Rust that a hidden-at-boot window has completed its first Svelte frame paint and
/// can now be revealed with zero white-screen flash (ignored for `main` under `--minimized`).
#[tauri::command]
pub async fn notify_window_ready(
    app: AppHandle,
    window: tauri::WebviewWindow,
) -> Result<(), String> {
    windows::notify_window_ready(&app, window.label());
    Ok(())
}

#[tauri::command]
pub async fn exit_application(app: AppHandle) -> Result<(), String> {
    request_graceful_app_exit(&app);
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

    let request_url = format!("{UPDATE_MANIFEST_URL}?t={}", checked_at / 1000);
    let resp = client
        .get(&request_url)
        .header("Cache-Control", "no-cache")
        .header("Pragma", "no-cache")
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
            asset_url: String::new(),
            asset_name: String::new(),
            asset_size: 0,
        });
    }

    if !resp.status().is_success() {
        return Err(format!("更新服务器响应异常 (HTTP {})", resp.status()));
    }

    let manifest: RemoteLatestManifest = resp
        .json()
        .await
        .map_err(|e| format!("解析远端更新清单失败: {e}"))?;

    let (asset_url, asset_name, asset_size) = pick_pinshot_update_asset(&manifest);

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
        asset_url,
        asset_name,
        asset_size,
    })
}

/// Downloads, cryptographically verifies (Minisign), installs the latest release via
/// `tauri-plugin-updater`, and restarts the application into the new version.
#[tauri::command]
pub async fn install_app_update(app: AppHandle) -> Result<String, String> {
    if cfg!(target_os = "windows") && is_running_portable_exe() {
        return Err(
            "便携版不支持一键自动更新，请下载最新便携版后替换当前程序（截图历史与设置会自动保留）"
                .to_string(),
        );
    }
    {
        let st = app.state::<AppState>();
        let recording = st.video_recorder.lock().is_ok_and(|g| g.is_some())
            || st.gif_recorder.lock().is_ok_and(|g| g.is_some());
        if recording {
            return Err("正在录屏或录制 GIF，请先结束录制再更新，以免录制文件损坏".to_string());
        }
    }
    let updater = app
        .updater()
        .map_err(|e| format!("初始化自动更新组件失败: {e}"))?;
    let maybe_update = updater
        .check()
        .await
        .map_err(|e| format!("检查远端更新失败，请确认网络畅通后重试 ({e})"))?;
    if let Some(update) = maybe_update {
        let bytes = update
            .download(|_, _| {}, || {})
            .await
            .map_err(|e| format!("下载更新包失败: {e}"))?;
        // On Windows the updater launches the installer and terminates this process right away,
        // so `RunEvent::Exit` never fires. Release the split-dock work area, restore fitted windows,
        // finalize media and flush debounced history/clipboard writes BEFORE installing.
        prepare_for_process_exit(&app);
        if let Err(e) = update.install(bytes) {
            EXIT_CLEANUP_DONE.store(false, std::sync::atomic::Ordering::SeqCst);
            return Err(format!("安装更新失败: {e}"));
        }
        app.restart();
    }
    Ok(format!("当前已是最新版本 v{APP_VERSION}"))
}

static EXIT_CLEANUP_DONE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static EXIT_IN_PROGRESS: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Runs every shutdown side effect that must happen before the process goes away (idempotent):
/// restores the desktop work area reserved by the split dock, restores any fitted external window,
/// removes the native recording border, finalizes active recordings and flushes pending persistence.
pub(crate) fn prepare_for_process_exit(app: &AppHandle) {
    if EXIT_CLEANUP_DONE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    pinshot_platform::destroy_native_recording_border();
    let _ = pinshot_platform::release_split_dock_work_area();
    let _ = pinshot_platform::restore_fitted_external_window();
    if let Some(st) = app.try_state::<AppState>() {
        st.finalize_active_media_on_exit();
        st.flush_pending_persistence();
    }
}

/// Initiates a non-blocking, idempotent graceful shutdown from window close events, system tray,
/// or frontend IPC commands. Hides every visible window immediately (0ms feedback), arms a hard
/// 1.2s failsafe process-exit watchdog BEFORE acquiring any cleanup locks (so a wedged recorder
/// thread or mutex can never prevent exit), runs cleanup off the UI/IPC thread, invokes
/// `app.exit(0)`, and enforces a 350ms post-exit fallback termination.
pub(crate) fn request_graceful_app_exit(app: &AppHandle) {
    pinshot_platform::restore_desktop_icons_if_hidden_by_app();
    windows::hide_all_windows_for_exit(app);
    if EXIT_IN_PROGRESS.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    // Arm hard termination watchdog FIRST, strictly BEFORE prepare_for_process_exit(), so no lock
    // contention or stuck WebView2 message pump can ever turn "退出软件" into a zombie process.
    let _ = std::thread::Builder::new()
        .name("pinshot-exit-watchdog".to_string())
        .spawn(|| {
            std::thread::sleep(Duration::from_millis(1200));
            std::process::exit(0);
        });
    let app_exit = app.clone();
    let _ = std::thread::Builder::new()
        .name("pinshot-exit-cleanup".to_string())
        .spawn(move || {
            prepare_for_process_exit(&app_exit);
            app_exit.exit(0);
            std::thread::sleep(Duration::from_millis(350));
            std::process::exit(0);
        });
}

/// Returns whether OS desktop icons are currently hidden.
#[tauri::command]
pub fn get_desktop_icons_hidden() -> bool {
    pinshot_platform::are_desktop_icons_hidden()
}

/// Hides or reveals OS desktop icons cleanly for clutter-free screenshots and presentations.
#[tauri::command]
pub async fn set_desktop_icons_hidden(app: AppHandle, hidden: bool) -> Result<bool, String> {
    let actual = tauri::async_runtime::spawn_blocking(move || {
        pinshot_platform::set_desktop_icons_hidden(hidden).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("切换桌面图标状态线程异常: {e}"))??;
    let _ = app.emit("desktop-icons-updated", actual);
    let st = app.state::<AppState>();
    windows::show_action_result_toast(
        &app,
        &st,
        if actual { "桌面图标已隐藏" } else { "桌面图标已恢复显示" },
        if actual {
            "截图与演示更清爽，随时可在托盘或工作台恢复"
        } else {
            "系统桌面图标已重新显示"
        },
        "info",
    );
    Ok(actual)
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
            .map(|d| {
                format!(
                    "#{} {}x{}@{:.1}x",
                    d.display_id, d.width_px, d.height_px, d.scale_factor
                )
            })
            .collect::<Vec<_>>()
            .join(", ")
    };

    [
        format!("{APP_DISPLAY_NAME} Desktop Diagnostics (v{APP_VERSION})"),
        format!("Identifier: {APP_IDENTIFIER}"),
        format!(
            "Platform: {} ({})",
            std::env::consts::OS,
            std::env::consts::ARCH
        ),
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

/// Resolves the initial UI locale for first-launch handoff:
/// 1. Windows NSIS installer registry (`HKCU\Software\FWPT\PinShot\InstallLocale`)
/// 2. OS display language (`GetUserDefaultUILanguage` / `GetUserDefaultLocaleName` on Windows,
///    `AppleLanguages` / `LANG` on macOS, `LC_ALL`/`LC_MESSAGES`/`LANG` on Linux)
/// Returns `None` if unavailable so frontend falls back to `navigator.languages` -> `"en"`.
#[tauri::command]
pub fn get_initial_locale() -> Option<String> {
    static CACHED_INITIAL_LOCALE: std::sync::OnceLock<Option<String>> =
        std::sync::OnceLock::new();
    CACHED_INITIAL_LOCALE
        .get_or_init(detect_initial_locale_uncached)
        .clone()
}

/// Keeps native OS tray menus, tray tooltip, and pin right-click context menus aligned with
/// the user's selected UI locale.
#[tauri::command]
pub fn sync_app_locale(app: AppHandle, locale: String) {
    let trimmed = locale.trim();
    if trimmed.is_empty() || trimmed.len() > 32 {
        return;
    }
    crate::native_l10n::set_active_locale(trimmed);
    crate::refresh_tray_locale(&app);
    crate::windows::sync_recording_border_menu_state(&app, None);
}

fn detect_initial_locale_uncached() -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        #[link(name = "advapi32")]
        extern "system" {
            fn RegGetValueW(
                hkey: isize,
                lp_sub_key: *const u16,
                lp_value: *const u16,
                dw_flags: u32,
                pdw_type: *mut u32,
                pv_data: *mut u8,
                pcb_data: *mut u32,
            ) -> i32;
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn GetUserDefaultUILanguage() -> u16;
            fn GetUserDefaultLocaleName(lp_locale_name: *mut u16, cch_locale_name: i32) -> i32;
        }

        const HKEY_CURRENT_USER: isize = 0x8000_0001u32 as i32 as isize;
        const RRF_RT_REG_SZ: u32 = 0x0000_0002;

        let subkey: Vec<u16> = "Software\\FWPT\\PinShot\0".encode_utf16().collect();
        let value: Vec<u16> = "InstallLocale\0".encode_utf16().collect();
        let mut reg_buf = [0u16; 64];
        let mut byte_len: u32 = (reg_buf.len() * 2) as u32;
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                value.as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                reg_buf.as_mut_ptr() as *mut u8,
                &mut byte_len,
            )
        };
        if status == 0 && byte_len >= 2 {
            let units = (byte_len as usize / 2).min(reg_buf.len());
            let raw = String::from_utf16_lossy(&reg_buf[..units]);
            let trimmed = raw.trim_matches('\0').trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }

        let lang_id = unsafe { GetUserDefaultUILanguage() };
        let primary = lang_id & 0x03FF;
        let mapped = match primary {
            0x04 => match lang_id {
                0x0404 | 0x0C04 | 0x1404 => Some("zh-TW"),
                _ => Some("zh-CN"),
            },
            0x09 => Some("en"),
            0x07 => Some("de"),
            0x11 => Some("ja"),
            0x39 => Some("hi"),
            0x0C => Some("fr"),
            0x19 => Some("ru"),
            0x10 => Some("it"),
            0x16 => Some("pt"),
            0x12 => Some("ko"),
            0x0A => Some("es"),
            0x1F => Some("tr"),
            0x21 => Some("id"),
            0x13 => Some("nl"),
            0x01 => Some("ar"),
            0x2A => Some("vi"),
            _ => None,
        };
        if let Some(code) = mapped {
            return Some(code.to_string());
        }

        let mut loc_buf = [0u16; 85];
        let len = unsafe { GetUserDefaultLocaleName(loc_buf.as_mut_ptr(), loc_buf.len() as i32) };
        if len > 1 {
            let s = String::from_utf16_lossy(&loc_buf[..(len as usize - 1)]);
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        if let Ok(output) = std::process::Command::new("/usr/bin/defaults")
            .args(["read", "-g", "AppleLocale"])
            .output()
        {
            if output.status.success() {
                let s = String::from_utf8_lossy(&output.stdout);
                let trimmed = s.trim().replace('_', "-");
                if !trimmed.is_empty() {
                    return Some(trimmed);
                }
            }
        }
    }

    for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(val) = std::env::var(key) {
            let clean = val
                .split('.')
                .next()
                .unwrap_or("")
                .split('@')
                .next()
                .unwrap_or("")
                .trim()
                .replace('_', "-");
            if !clean.is_empty()
                && !clean.eq_ignore_ascii_case("C")
                && !clean.eq_ignore_ascii_case("POSIX")
            {
                return Some(clean);
            }
        }
    }

    None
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
