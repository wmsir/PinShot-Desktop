//! OS-native photo file association registration & default viewer settings helper.
//!
//! - Windows: HKCU-only registration under `Software\Classes\PinShot.PhotoViewer`,
//!   per-extension `OpenWithProgids`, `RegisteredApplications`, and optional Explorer
//!   right-click context menu (zero elevation / UAC required).
//! - macOS: user preference tracking + opens System Settings default/extensions pane.
//! - Linux: manages `~/.local/share/applications/pinshot-photo.desktop` + `xdg-mime`.

use crate::common::{PlatformError, PlatformResult};
use serde::{Deserialize, Serialize};

/// Curated list of supported image and design extensions exposed for system association.
pub const SUPPORTED_PHOTO_ASSOC_EXTENSIONS: &[&str] = &[
    "jpg", "jpeg", "png", "webp", "gif", "bmp", "tif", "tiff", "heic", "heif", "avif", "dng",
    "cr2", "cr3", "nef", "arw", "raf", "orf", "rw2", "psd", "svg", "ico", "dxf", "dwg",
];

/// Cascading Windows Explorer Quick-Convert & Privacy-Clean sub-commands (`PinShot.QuickConvert`).
pub const QUICK_CONVERT_SUBCOMMANDS: &[(&str, &str, &str)] = &[
    ("01_to_jpg", "转为 JPG 照片", "jpg"),
    ("02_to_png", "转为 PNG 无损图", "png"),
    ("03_to_webp", "转为 WebP 高压缩图", "webp"),
    ("04_to_pdf", "转为 PDF 单页文档", "pdf"),
    ("05_strip_privacy", "剥离隐私元数据", "strip-privacy"),
];

/// Formats the CLI command line invoked by Explorer's cascading `PinShot.QuickConvert` menu.
pub fn build_quick_convert_command_line(exe_str: &str, target_op: &str) -> String {
    format!("\"{exe_str}\" --quick-convert {target_op} \"%1\"")
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FileAssociationStatus {
    pub registered_extensions: Vec<String>,
    pub context_menu_installed: bool,
    pub supported_extensions: Vec<String>,
    pub platform_hint: String,
}

/// Normalizes and validates a single file extension (rejects path traversal, dots,
/// control chars, non-ASCII-alphanumeric symbols, and overly long strings).
pub fn normalize_and_validate_extension(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let stripped = trimmed.strip_prefix('.').unwrap_or(trimmed);
    if stripped.is_empty() || stripped.len() > 10 {
        return None;
    }
    if !stripped.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    Some(stripped.to_ascii_lowercase())
}

/// Filters and deduplicates requested extensions against the allowlist of supported photo formats.
pub fn sanitize_photo_extensions(extensions: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for raw in extensions {
        let Some(norm) = normalize_and_validate_extension(raw) else {
            continue;
        };
        if !SUPPORTED_PHOTO_ASSOC_EXTENSIONS.contains(&norm.as_str()) {
            continue;
        }
        if !out.contains(&norm) {
            out.push(norm);
        }
    }
    out
}

fn supported_extensions_vec() -> Vec<String> {
    SUPPORTED_PHOTO_ASSOC_EXTENSIONS
        .iter()
        .map(|s| (*s).to_string())
        .collect()
}

/// Queries the current user-level photo file association and context menu status.
pub fn get_photo_file_association_status() -> FileAssociationStatus {
    #[cfg(target_os = "windows")]
    {
        win_impl::get_status()
    }
    #[cfg(target_os = "macos")]
    {
        macos_impl::get_status()
    }
    #[cfg(target_os = "linux")]
    {
        linux_impl::get_status()
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        FileAssociationStatus {
            registered_extensions: Vec::new(),
            context_menu_installed: false,
            supported_extensions: supported_extensions_vec(),
            platform_hint: "当前系统暂不支持自动写入文件关联。".to_string(),
        }
    }
}

/// Registers user-level photo file associations and optional Explorer right-click menu.
pub fn register_photo_file_associations(
    extensions: &[String],
    register_context_menu: bool,
) -> PlatformResult<FileAssociationStatus> {
    let valid = sanitize_photo_extensions(extensions);
    if valid.is_empty() {
        return Err(PlatformError::Storage(
            "请至少选择 1 种有效的图片格式后再设为默认看图软件".to_string(),
        ));
    }

    #[cfg(target_os = "windows")]
    {
        win_impl::register(&valid, register_context_menu)
    }
    #[cfg(target_os = "macos")]
    {
        macos_impl::register(&valid, register_context_menu)
    }
    #[cfg(target_os = "linux")]
    {
        linux_impl::register(&valid, register_context_menu)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = (valid, register_context_menu);
        Err(PlatformError::Storage("当前系统暂不支持自动关联默认看图软件".to_string()))
    }
}

/// Safely removes only PinShot's own user-level photo viewer registrations.
pub fn unregister_photo_file_associations() -> PlatformResult<FileAssociationStatus> {
    #[cfg(target_os = "windows")]
    {
        win_impl::unregister()
    }
    #[cfg(target_os = "macos")]
    {
        macos_impl::unregister()
    }
    #[cfg(target_os = "linux")]
    {
        linux_impl::unregister()
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        Ok(get_photo_file_association_status())
    }
}

/// Opens the OS default applications settings page so the user can confirm default viewer takeover.
pub fn open_os_default_apps_settings() -> PlatformResult<()> {
    #[cfg(target_os = "windows")]
    {
        win_impl::open_default_apps()
    }
    #[cfg(target_os = "macos")]
    {
        macos_impl::open_default_apps()
    }
    #[cfg(target_os = "linux")]
    {
        linux_impl::open_default_apps()
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        Err(PlatformError::Storage("当前系统暂不支持自动打开默认应用设置".to_string()))
    }
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::{
        build_quick_convert_command_line, supported_extensions_vec, FileAssociationStatus,
        PlatformError, PlatformResult, QUICK_CONVERT_SUBCOMMANDS, SUPPORTED_PHOTO_ASSOC_EXTENSIONS,
    };
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    use std::ptr;
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyW, RegDeleteKeyValueW, RegDeleteTreeW, RegGetValueW,
        RegSetValueExW, HKEY, HKEY_CURRENT_USER, REG_NONE, REG_SZ, RRF_RT_ANY,
    };

    const PROG_ID: &str = "PinShot.PhotoViewer";
    const QUICK_CONVERT_PROG_ID: &str = "PinShot.QuickConvert";
    const REGISTERED_APP_NAME: &str = "PinShotPhotoViewer";
    const CAPABILITIES_PATH: &str = "Software\\PinShot\\PhotoViewer\\Capabilities";
    const FILE_ASSOC_PATH: &str = "Software\\PinShot\\PhotoViewer\\Capabilities\\FileAssociations";
    const CONTEXT_MENU_PATH: &str =
        "Software\\Classes\\SystemFileAssociations\\image\\shell\\PinShotPhotoViewer";
    const QUICK_CONVERT_MENU_PATH: &str =
        "Software\\Classes\\SystemFileAssociations\\image\\shell\\PinShot.QuickConvert";
    const QUICK_CONVERT_STORE_PATH: &str = "Software\\Classes\\PinShot.QuickConvert";
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    #[link(name = "shell32")]
    extern "system" {
        fn SHChangeNotify(
            w_event_id: i32,
            u_flags: u32,
            dw_item1: *const std::ffi::c_void,
            dw_item2: *const std::ffi::c_void,
        );
    }

    struct RegKeyGuard(HKEY);

    impl Drop for RegKeyGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }

    fn to_wide_nul(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn utf16_nul_bytes(s: &str) -> Vec<u8> {
        let wide = to_wide_nul(s);
        let mut bytes = Vec::with_capacity(wide.len() * 2);
        for unit in wide {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        bytes
    }

    fn create_hkcu_key(subkey: &str) -> PlatformResult<RegKeyGuard> {
        let subkey_w = to_wide_nul(subkey);
        let mut hkey = HKEY::default();
        let status =
            unsafe { RegCreateKeyW(HKEY_CURRENT_USER, PCWSTR(subkey_w.as_ptr()), &mut hkey) };
        if !status.is_ok() {
            return Err(PlatformError::Storage(format!(
                "写入用户注册项失败 ({subkey}): 错误码 {}",
                status.0
            )));
        }
        Ok(RegKeyGuard(hkey))
    }

    fn set_sz_value(subkey: &str, name: Option<&str>, value: &str) -> PlatformResult<()> {
        let key = create_hkcu_key(subkey)?;
        let name_w = name.map(to_wide_nul);
        let name_ptr = match &name_w {
            Some(buf) => PCWSTR(buf.as_ptr()),
            None => PCWSTR::null(),
        };
        let data = utf16_nul_bytes(value);
        let status = unsafe { RegSetValueExW(key.0, name_ptr, 0, REG_SZ, Some(&data)) };
        if !status.is_ok() {
            return Err(PlatformError::Storage(format!(
                "写入默认看图配置失败 ({subkey}): 错误码 {}",
                status.0
            )));
        }
        Ok(())
    }

    fn set_none_value(subkey: &str, name: &str) -> PlatformResult<()> {
        let key = create_hkcu_key(subkey)?;
        let name_w = to_wide_nul(name);
        let status =
            unsafe { RegSetValueExW(key.0, PCWSTR(name_w.as_ptr()), 0, REG_NONE, Some(&[])) };
        if !status.is_ok() {
            return Err(PlatformError::Storage(format!(
                "写入格式候选列表失败 ({subkey}): 错误码 {}",
                status.0
            )));
        }
        Ok(())
    }

    fn hkcu_value_exists(subkey: &str, name: Option<&str>) -> bool {
        let subkey_w = to_wide_nul(subkey);
        let name_w = name.map(to_wide_nul);
        let name_ptr = match &name_w {
            Some(buf) => PCWSTR(buf.as_ptr()),
            None => PCWSTR::null(),
        };
        let mut cb: u32 = 0;
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey_w.as_ptr()),
                name_ptr,
                RRF_RT_ANY,
                None,
                None,
                Some(ptr::from_mut(&mut cb)),
            )
        };
        status.is_ok()
    }

    fn delete_hkcu_tree_ignore_missing(subkey: &str) {
        let subkey_w = to_wide_nul(subkey);
        unsafe {
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(subkey_w.as_ptr()));
        }
    }

    fn delete_hkcu_value_ignore_missing(subkey: &str, name: &str) {
        let subkey_w = to_wide_nul(subkey);
        let name_w = to_wide_nul(name);
        unsafe {
            let _ = RegDeleteKeyValueW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey_w.as_ptr()),
                PCWSTR(name_w.as_ptr()),
            );
        }
    }

    fn notify_shell_associations_changed() {
        const SHCNE_ASSOCCHANGED: i32 = 0x0800_0000;
        const SHCNF_IDLIST: u32 = 0x0000;
        unsafe {
            SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, ptr::null(), ptr::null());
        }
    }

    pub fn get_status() -> FileAssociationStatus {
        let mut registered = Vec::new();
        for ext in SUPPORTED_PHOTO_ASSOC_EXTENSIONS {
            let open_with_key = format!("Software\\Classes\\.{ext}\\OpenWithProgids");
            let dot_ext = format!(".{ext}");
            if hkcu_value_exists(&open_with_key, Some(PROG_ID))
                || hkcu_value_exists(FILE_ASSOC_PATH, Some(&dot_ext))
            {
                registered.push((*ext).to_string());
            }
        }
        let context_menu_installed =
            hkcu_value_exists(&format!("{CONTEXT_MENU_PATH}\\command"), None)
                || hkcu_value_exists(QUICK_CONVERT_MENU_PATH, Some("MUIVerb"));

        let platform_hint = if registered.is_empty() {
            "勾选常用图片格式后点击「设为默认看图软件」，无需管理员权限即可完成用户级关联。".to_string()
        } else {
            "已完成系统看图程序注册；若需立即接管双击打开，可点击「打开系统默认应用设置」将默认照片应用设为「瞬贴极速看图」。".to_string()
        };

        FileAssociationStatus {
            registered_extensions: registered,
            context_menu_installed,
            supported_extensions: supported_extensions_vec(),
            platform_hint,
        }
    }

    pub fn register(
        extensions: &[String],
        register_context_menu: bool,
    ) -> PlatformResult<FileAssociationStatus> {
        let exe = std::env::current_exe()
            .map_err(|e| PlatformError::Storage(format!("无法获取当前程序路径: {e}")))?;
        let exe_str = exe.to_string_lossy().into_owned();
        let open_cmd = format!("\"{exe_str}\" --photo-viewer \"%1\"");
        let icon_ref = format!("\"{exe_str}\",0");

        // 1. Register ProgID handler under HKCU\Software\Classes\PinShot.PhotoViewer
        let prog_root = format!("Software\\Classes\\{PROG_ID}");
        set_sz_value(&prog_root, None, "瞬贴极速看图 (PinShot)")?;
        set_sz_value(&format!("{prog_root}\\DefaultIcon"), None, &icon_ref)?;
        set_sz_value(
            &format!("{prog_root}\\shell\\open"),
            None,
            "用瞬贴极速看图打开",
        )?;
        set_sz_value(&format!("{prog_root}\\shell\\open\\command"), None, &open_cmd)?;

        // 2. Register Capabilities & RegisteredApplications so Windows Default Apps lists PinShot cleanly
        set_sz_value(CAPABILITIES_PATH, Some("ApplicationName"), "瞬贴极速看图")?;
        set_sz_value(
            CAPABILITIES_PATH,
            Some("ApplicationDescription"),
            "瞬贴 PinShot 高速全格式看图与图片处理工具",
        )?;
        set_sz_value(
            "Software\\RegisteredApplications",
            Some(REGISTERED_APP_NAME),
            CAPABILITIES_PATH,
        )?;

        // 3. Synchronize extension entries cleanly (add selected, remove deselected PinShot entries)
        delete_hkcu_tree_ignore_missing(FILE_ASSOC_PATH);
        for ext in SUPPORTED_PHOTO_ASSOC_EXTENSIONS {
            let open_with_key = format!("Software\\Classes\\.{ext}\\OpenWithProgids");
            if extensions.iter().any(|e| e == ext) {
                set_none_value(&open_with_key, PROG_ID)?;
                set_sz_value(FILE_ASSOC_PATH, Some(&format!(".{ext}")), PROG_ID)?;
            } else {
                delete_hkcu_value_ignore_missing(&open_with_key, PROG_ID);
            }
        }

        // 4. Optional Explorer right-click menu + zero-UAC cascading Quick-Convert menu (`PinShot.QuickConvert`)
        if register_context_menu {
            set_sz_value(CONTEXT_MENU_PATH, None, "用瞬贴极速看图打开")?;
            set_sz_value(CONTEXT_MENU_PATH, Some("Icon"), &icon_ref)?;
            set_sz_value(&format!("{CONTEXT_MENU_PATH}\\command"), None, &open_cmd)?;

            // Zero-UAC HKCU cascading menu (`MUIVerb = "瞬贴快捷转换与清理"`, `SubCommands = ""`,
            // `ExtendedSubCommandsKey = "PinShot.QuickConvert"`)
            for menu_root in [
                QUICK_CONVERT_MENU_PATH.to_string(),
                format!("{prog_root}\\shell\\{QUICK_CONVERT_PROG_ID}"),
            ] {
                set_sz_value(&menu_root, Some("MUIVerb"), "瞬贴快捷转换与清理")?;
                set_sz_value(&menu_root, Some("Icon"), &icon_ref)?;
                set_sz_value(&menu_root, Some("SubCommands"), "")?;
                set_sz_value(
                    &menu_root,
                    Some("ExtendedSubCommandsKey"),
                    QUICK_CONVERT_PROG_ID,
                )?;
                for &(verb_key, label, target_op) in QUICK_CONVERT_SUBCOMMANDS {
                    let sub_path = format!("{menu_root}\\shell\\{verb_key}");
                    let sub_cmd = build_quick_convert_command_line(&exe_str, target_op);
                    set_sz_value(&sub_path, None, label)?;
                    set_sz_value(&sub_path, Some("MUIVerb"), label)?;
                    set_sz_value(&sub_path, Some("Icon"), &icon_ref)?;
                    set_sz_value(&format!("{sub_path}\\command"), None, &sub_cmd)?;
                }
            }

            // Populate HKCU\Software\Classes\PinShot.QuickConvert\shell\<verb> for ExtendedSubCommandsKey
            for &(verb_key, label, target_op) in QUICK_CONVERT_SUBCOMMANDS {
                let sub_path = format!("{QUICK_CONVERT_STORE_PATH}\\shell\\{verb_key}");
                let sub_cmd = build_quick_convert_command_line(&exe_str, target_op);
                set_sz_value(&sub_path, None, label)?;
                set_sz_value(&sub_path, Some("MUIVerb"), label)?;
                set_sz_value(&sub_path, Some("Icon"), &icon_ref)?;
                set_sz_value(&format!("{sub_path}\\command"), None, &sub_cmd)?;
            }
        } else {
            delete_hkcu_tree_ignore_missing(CONTEXT_MENU_PATH);
            delete_hkcu_tree_ignore_missing(QUICK_CONVERT_MENU_PATH);
            delete_hkcu_tree_ignore_missing(QUICK_CONVERT_STORE_PATH);
        }

        notify_shell_associations_changed();
        Ok(get_status())
    }

    pub fn unregister() -> PlatformResult<FileAssociationStatus> {
        delete_hkcu_tree_ignore_missing(&format!("Software\\Classes\\{PROG_ID}"));
        delete_hkcu_tree_ignore_missing(QUICK_CONVERT_STORE_PATH);
        delete_hkcu_tree_ignore_missing("Software\\PinShot\\PhotoViewer");
        delete_hkcu_value_ignore_missing("Software\\RegisteredApplications", REGISTERED_APP_NAME);
        delete_hkcu_tree_ignore_missing(CONTEXT_MENU_PATH);
        delete_hkcu_tree_ignore_missing(QUICK_CONVERT_MENU_PATH);
        for ext in SUPPORTED_PHOTO_ASSOC_EXTENSIONS {
            let open_with_key = format!("Software\\Classes\\.{ext}\\OpenWithProgids");
            delete_hkcu_value_ignore_missing(&open_with_key, PROG_ID);
        }
        notify_shell_associations_changed();
        Ok(get_status())
    }

    pub fn open_default_apps() -> PlatformResult<()> {
        Command::new("cmd")
            .args(["/C", "start", "", "ms-settings:defaultapps"])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| PlatformError::Storage(format!("无法打开系统默认应用设置: {e}")))?;
        Ok(())
    }
}

#[cfg(target_os = "macos")]
mod macos_impl {
    use super::{
        sanitize_photo_extensions, supported_extensions_vec, FileAssociationStatus, PlatformError,
        PlatformResult,
    };
    use serde::{Deserialize, Serialize};
    use std::fs;
    use std::path::PathBuf;
    use std::process::Command;

    #[derive(Debug, Default, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct MacAssocPrefs {
        registered_extensions: Vec<String>,
        context_menu_installed: bool,
    }

    fn prefs_path() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("cn.fwpt.pinshot")
            .join("photo_file_assoc.json")
    }

    fn load_prefs() -> MacAssocPrefs {
        fs::read_to_string(prefs_path())
            .ok()
            .and_then(|txt| serde_json::from_str::<MacAssocPrefs>(&txt).ok())
            .unwrap_or_default()
    }

    fn save_prefs(prefs: &MacAssocPrefs) -> PlatformResult<()> {
        let p = prefs_path();
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| PlatformError::Storage(format!("创建偏好目录失败: {e}")))?;
        }
        let body = serde_json::to_string_pretty(prefs)
            .map_err(|e| PlatformError::Storage(format!("序列化偏好配置失败: {e}")))?;
        fs::write(&p, body)
            .map_err(|e| PlatformError::Storage(format!("保存偏好配置失败: {e}")))?;
        Ok(())
    }

    pub fn get_status() -> FileAssociationStatus {
        let prefs = load_prefs();
        FileAssociationStatus {
            registered_extensions: sanitize_photo_extensions(&prefs.registered_extensions),
            context_menu_installed: prefs.context_menu_installed,
            supported_extensions: supported_extensions_vec(),
            platform_hint: "可在访达中右键任意图片 →「显示简介」→「打开方式」选择瞬贴并点击「全部更改」。".to_string(),
        }
    }

    pub fn register(
        extensions: &[String],
        register_context_menu: bool,
    ) -> PlatformResult<FileAssociationStatus> {
        let prefs = MacAssocPrefs {
            registered_extensions: extensions.to_vec(),
            context_menu_installed: register_context_menu,
        };
        save_prefs(&prefs)?;
        Ok(get_status())
    }

    pub fn unregister() -> PlatformResult<FileAssociationStatus> {
        let p = prefs_path();
        if p.exists() {
            let _ = fs::remove_file(p);
        }
        Ok(get_status())
    }

    pub fn open_default_apps() -> PlatformResult<()> {
        Command::new("open")
            .arg("x-apple.systempreferences:com.apple.ExtensionsPreferences")
            .spawn()
            .map_err(|e| PlatformError::Storage(format!("无法打开系统设置: {e}")))?;
        Ok(())
    }
}

#[cfg(target_os = "linux")]
mod linux_impl {
    use super::{
        supported_extensions_vec, FileAssociationStatus, PlatformError, PlatformResult,
        QUICK_CONVERT_SUBCOMMANDS, SUPPORTED_PHOTO_ASSOC_EXTENSIONS,
    };
    use std::fs;
    use std::path::PathBuf;
    use std::process::Command;

    const DESKTOP_ENTRY_NAME: &str = "pinshot-photo.desktop";
    const LEGACY_DESKTOP_ENTRY_NAME: &str = "pinshot-photo-viewer.desktop";

    fn applications_dir() -> PathBuf {
        dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("applications")
    }

    fn desktop_entry_path() -> PathBuf {
        applications_dir().join(DESKTOP_ENTRY_NAME)
    }

    fn legacy_desktop_entry_path() -> PathBuf {
        applications_dir().join(LEGACY_DESKTOP_ENTRY_NAME)
    }

    fn ext_to_mime(ext: &str) -> &'static str {
        match ext {
            "jpg" | "jpeg" => "image/jpeg",
            "png" => "image/png",
            "webp" => "image/webp",
            "gif" => "image/gif",
            "bmp" => "image/bmp",
            "tif" | "tiff" => "image/tiff",
            "heic" | "heif" => "image/heif",
            "avif" => "image/avif",
            "psd" => "image/vnd.adobe.photoshop",
            "svg" => "image/svg+xml",
            "ico" => "image/vnd.microsoft.icon",
            "dxf" => "image/vnd.dxf",
            "dwg" => "image/vnd.dwg",
            _ => "image/x-dcraw",
        }
    }

    fn refresh_desktop_database() {
        let app_dir = applications_dir();
        let _ = Command::new("update-desktop-database")
            .arg(&app_dir)
            .status();
    }

    pub fn get_status() -> FileAssociationStatus {
        let primary = desktop_entry_path();
        let fallback = legacy_desktop_entry_path();
        let active_path = if primary.exists() { primary } else { fallback };
        let mut registered = Vec::new();
        let mut installed = false;
        if let Ok(content) = fs::read_to_string(&active_path) {
            installed = true;
            if let Some(line) = content.lines().find(|l| l.starts_with("X-PinShot-Exts=")) {
                let raw = line.trim_start_matches("X-PinShot-Exts=");
                for token in raw.split(',') {
                    let t = token.trim().to_ascii_lowercase();
                    if SUPPORTED_PHOTO_ASSOC_EXTENSIONS.contains(&t.as_str())
                        && !registered.contains(&t)
                    {
                        registered.push(t);
                    }
                }
            }
        }
        let platform_hint = if registered.is_empty() {
            "勾选常用图片格式后点击「设为默认看图软件」，将自动写入用户级桌面启动器并注册默认打开方式。".to_string()
        } else {
            "已通过桌面环境应用清单注册默认看图软件（pinshot-photo.desktop）。".to_string()
        };
        FileAssociationStatus {
            registered_extensions: registered,
            context_menu_installed: installed,
            supported_extensions: supported_extensions_vec(),
            platform_hint,
        }
    }

    pub fn register(
        extensions: &[String],
        register_context_menu: bool,
    ) -> PlatformResult<FileAssociationStatus> {
        let exe = std::env::current_exe()
            .map_err(|e| PlatformError::Storage(format!("无法获取当前程序路径: {e}")))?;
        let exe_str = exe.to_string_lossy().into_owned();
        let mut mimes = Vec::new();
        for ext in extensions {
            let m = ext_to_mime(ext);
            if !mimes.contains(&m) {
                mimes.push(m);
            }
        }
        let path = desktop_entry_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| PlatformError::Storage(format!("创建桌面应用目录失败: {e}")))?;
        }
        let mut body = format!(
            "[Desktop Entry]\nVersion=1.0\nType=Application\nName=瞬贴极速看图\nGenericName=Image Viewer\nComment=瞬贴全格式高速看图与图片处理工具\nExec=\"{exe_str}\" --photo-viewer %F\nIcon=pinshot\nTerminal=false\nStartupNotify=true\nCategories=Graphics;2DGraphics;Viewer;\nMimeType={};\nX-PinShot-Exts={}\n",
            mimes.join(";"),
            extensions.join(",")
        );
        if register_context_menu {
            let action_ids: Vec<&str> = QUICK_CONVERT_SUBCOMMANDS
                .iter()
                .map(|&(k, _, _)| k)
                .collect();
            body.push_str(&format!("Actions={};\n", action_ids.join(";")));
            for &(verb_key, label, target_op) in QUICK_CONVERT_SUBCOMMANDS {
                body.push_str(&format!(
                    "\n[Desktop Action {verb_key}]\nName={label}\nExec=\"{exe_str}\" --quick-convert {target_op} %F\n"
                ));
            }
        }
        fs::write(&path, body)
            .map_err(|e| PlatformError::Storage(format!("写入桌面启动器文件失败: {e}")))?;
        let legacy = legacy_desktop_entry_path();
        if legacy.exists() {
            let _ = fs::remove_file(legacy);
        }
        for mime in &mimes {
            let _ = Command::new("xdg-mime")
                .args(["default", DESKTOP_ENTRY_NAME, mime])
                .status();
        }
        refresh_desktop_database();
        Ok(get_status())
    }

    pub fn unregister() -> PlatformResult<FileAssociationStatus> {
        for p in [desktop_entry_path(), legacy_desktop_entry_path()] {
            if p.exists() {
                let _ = fs::remove_file(p);
            }
        }
        refresh_desktop_database();
        Ok(get_status())
    }

    pub fn open_default_apps() -> PlatformResult<()> {
        let de = format!(
            "{}:{}",
            std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default(),
            std::env::var("DESKTOP_SESSION").unwrap_or_default()
        )
        .to_ascii_lowercase();

        let mut candidates: Vec<(&str, &[&str])> = Vec::new();
        if de.contains("kde") || de.contains("plasma") {
            candidates.push(("systemsettings", &["kcm_componentchooser"]));
            candidates.push(("systemsettings5", &["kcm_componentchooser"]));
        } else if de.contains("xfce") {
            candidates.push(("xfce4-mime-settings", &[]));
        } else if de.contains("cinnamon") {
            candidates.push(("cinnamon-settings", &["default"]));
        } else if de.contains("mate") {
            candidates.push(("mate-default-applications-properties", &[]));
        }
        candidates.push(("gnome-control-center", &["default-apps"]));
        candidates.push(("systemsettings", &["kcm_componentchooser"]));
        candidates.push(("systemsettings5", &["kcm_componentchooser"]));
        candidates.push(("xfce4-mime-settings", &[]));

        for (bin, args) in candidates {
            if Command::new(bin).args(args).spawn().is_ok() {
                return Ok(());
            }
        }

        let app_dir = applications_dir();
        let _ = fs::create_dir_all(&app_dir);
        Command::new("xdg-open")
            .arg(&app_dir)
            .spawn()
            .map_err(|e| PlatformError::Storage(format!("无法打开系统默认应用设置: {e}")))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_and_validates_safe_extensions() {
        assert_eq!(
            normalize_and_validate_extension(".JPG"),
            Some("jpg".to_string())
        );
        assert_eq!(
            normalize_and_validate_extension("  png "),
            Some("png".to_string())
        );
        assert_eq!(
            normalize_and_validate_extension("WebP"),
            Some("webp".to_string())
        );
    }

    #[test]
    fn rejects_path_traversal_and_malformed_extensions() {
        for bad in [
            "",
            ".",
            "..",
            "../exe",
            "jpg\\foo",
            "jpg/bar",
            "a..b",
            "jpg.bak",
            "jpg\0",
            "jpg;calc",
            "verylongextensionname",
            "png!",
        ] {
            assert_eq!(
                normalize_and_validate_extension(bad),
                None,
                "should reject `{bad}`"
            );
        }
    }

    #[test]
    fn sanitize_filters_unsupported_and_deduplicates() {
        let input = vec![
            ".JPG".to_string(),
            "jpg".to_string(),
            "exe".to_string(),
            "bat".to_string(),
            "../png".to_string(),
            "PNG".to_string(),
            "dxf".to_string(),
            ".DWG".to_string(),
        ];
        assert_eq!(
            sanitize_photo_extensions(&input),
            vec![
                "jpg".to_string(),
                "png".to_string(),
                "dxf".to_string(),
                "dwg".to_string(),
            ]
        );
    }

    #[test]
    fn quick_convert_cascading_subcommands_cover_all_five_operations() {
        assert_eq!(QUICK_CONVERT_SUBCOMMANDS.len(), 5);
        let ops: Vec<&str> = QUICK_CONVERT_SUBCOMMANDS.iter().map(|i| i.2).collect();
        assert_eq!(ops, vec!["jpg", "png", "webp", "pdf", "strip-privacy"]);
        let cmd = build_quick_convert_command_line(r"C:\App\PinShot.exe", "webp");
        assert_eq!(cmd, r#""C:\App\PinShot.exe" --quick-convert webp "%1""#);
    }
}
