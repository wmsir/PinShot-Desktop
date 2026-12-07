use crate::common::{PlatformError, PlatformResult, RgbaFrame};
use crate::PlatformPermissions;
use pinshot_core::types::OcrResultData;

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

pub fn recognize_rgba_offline(_frame: &RgbaFrame, _source_frame_id: &str) -> PlatformResult<OcrResultData> {
    Err(PlatformError::Ocr(
        "Linux 离线 OCR 将在 Phase 2 通过可选 ONNX 插件提供；当前 Windows (WinRT) 与 macOS (Vision) 已原生支持 0-MB 离线识字".to_string(),
    ))
}
