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
