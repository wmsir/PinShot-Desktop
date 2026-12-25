use crate::common::{PlatformError, PlatformResult, RgbaFrame};
use crate::PlatformPermissions;
use pinshot_core::types::{OcrLanguageOption, OcrRecognizeOptions, OcrResultData};

pub fn check_permissions() -> PlatformPermissions {
    PlatformPermissions {
        screen_capture_granted: true,
        accessibility_granted: true,
        native_ocr_available: false,
        platform_name: "linux".to_string(),
    }
}

pub fn request_screen_capture_permission() -> bool {
    true
}

pub fn is_primary_mouse_button_down() -> bool {
    false
}

/// Reads the Linux machine identifier from `/etc/machine-id` (fallback `/var/lib/dbus/machine-id`).
/// Raw machine IDs are never stored or transmitted; callers hash them via `hash_hardware_fingerprint`.
pub fn raw_os_machine_id() -> Option<String> {
    for path in ["/etc/machine-id", "/var/lib/dbus/machine-id"] {
        if let Ok(contents) = std::fs::read_to_string(path) {
            let trimmed = contents.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

pub fn list_native_ocr_languages() -> Vec<OcrLanguageOption> {
    vec![OcrLanguageOption {
        code: "auto".to_string(),
        label: "自动".to_string(),
    }]
}

pub fn recognize_rgba_offline_with_options(
    _frame: &RgbaFrame,
    _source_frame_id: &str,
    _opts: &OcrRecognizeOptions,
) -> PlatformResult<OcrResultData> {
    Err(PlatformError::Ocr(
        "Linux 离线 OCR 可通过可选高精度 PP-OCRv5 引擎包启用；Windows 与 macOS 同时支持原生 0-MB 离线识字".to_string(),
    ))
}

pub fn query_display_work_area(display: &pinshot_core::types::DisplayTargetInfo) -> pinshot_core::types::RectArea {
    pinshot_core::types::RectArea {
        x: display.x,
        y: display.y,
        width: display.width_px,
        height: display.height_px,
    }
}

pub fn record_active_external_window() {}

pub fn apply_split_dock_work_area(
    _hwnd_raw: isize,
    _display: &pinshot_core::types::DisplayTargetInfo,
    _edge: pinshot_core::SplitDockEdge,
    _dock_width_px: u32,
) -> Option<(pinshot_core::types::RectArea, pinshot_core::types::RectArea)> {
    None
}

pub fn release_split_dock_work_area() -> bool {
    false
}

pub fn fit_external_window_to_rect(_target: pinshot_core::types::RectArea, _scale_factor: f64) -> bool {
    false
}

pub fn restore_fitted_external_window() -> bool {
    false
}

/// Sets desktop wallpaper on GNOME-compatible Linux sessions via `gsettings`.
pub fn set_desktop_wallpaper(path: &std::path::Path) -> PlatformResult<()> {
    let canonical = std::fs::canonicalize(path)
        .map_err(|e| PlatformError::Image(format!("壁纸图片路径无效: {e}")))?;
    let uri = format!("file://{}", canonical.to_string_lossy());
    let mut ok = false;
    for key in ["picture-uri", "picture-uri-dark"] {
        if let Ok(st) = std::process::Command::new("gsettings")
            .args(["set", "org.gnome.desktop.background", key, &uri])
            .status()
        {
            if st.success() {
                ok = true;
            }
        }
    }
    if ok {
        Ok(())
    } else {
        Err(PlatformError::Image("当前桌面环境暂不支持自动切换壁纸".to_string()))
    }
}

/// Moves a local file into the FreeDesktop Trash (`~/.local/share/Trash/files`).
pub fn move_file_to_trash(path: &std::path::Path) -> PlatformResult<()> {
    let canonical = std::fs::canonicalize(path)
        .map_err(|e| PlatformError::Image(format!("目标文件不存在或无法访问: {e}")))?;
    let data_home = dirs::data_local_dir()
        .ok_or_else(|| PlatformError::Image("无法定位本地数据目录".to_string()))?;
    let files_dir = data_home.join("Trash").join("files");
    std::fs::create_dir_all(&files_dir)
        .map_err(|e| PlatformError::Image(format!("创建回收站目录失败: {e}")))?;
    let file_name = canonical
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("photo");
    let dest = crate::common::resolve_unique_file_path(&files_dir, file_name);
    if std::fs::rename(&canonical, &dest).is_err() {
        std::fs::copy(&canonical, &dest)
            .map_err(|e| PlatformError::Image(format!("移入回收站失败: {e}")))?;
        let _ = std::fs::remove_file(&canonical);
    }
    Ok(())
}

/// Queries whether desktop icons are hidden on GNOME-compatible Linux desktops.
pub fn are_desktop_icons_hidden() -> bool {
    std::process::Command::new("gsettings")
        .args(["get", "org.gnome.desktop.background", "show-desktop-icons"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().eq_ignore_ascii_case("false"))
        .unwrap_or(false)
}

/// Hides or reveals desktop icons on GNOME-compatible Linux desktops.
pub fn set_desktop_icons_hidden(hidden: bool) -> PlatformResult<bool> {
    let val = if hidden { "false" } else { "true" };
    let st = std::process::Command::new("gsettings")
        .args(["set", "org.gnome.desktop.background", "show-desktop-icons", val])
        .status()
        .map_err(|e| PlatformError::Image(format!("切换桌面图标状态失败: {e}")))?;
    if !st.success() {
        return Err(PlatformError::Image("当前桌面环境暂不支持切换桌面图标显示".to_string()));
    }
    Ok(hidden)
}
