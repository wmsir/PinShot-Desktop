use crate::common::{
    now_epoch_ms, parse_macos_ioreg_platform_uuid, PlatformError, PlatformResult, RgbaFrame,
};
use crate::PlatformPermissions;
use pinshot_core::types::{OcrResultData, OcrTextBlock, RectArea};
use serde::Deserialize;
use std::ffi::{c_char, CStr};
use std::process::Command;
use std::time::Instant;

extern "C" {
    fn pinshot_macos_has_screen_capture_permission() -> bool;
    fn pinshot_macos_request_screen_capture_permission() -> bool;
    fn pinshot_macos_has_accessibility_permission() -> bool;
    fn pinshot_macos_ocr_rgba(
        rgba_bytes: *const u8,
        width: u32,
        height: u32,
        err_buf: *mut c_char,
        err_len: usize,
    ) -> *mut c_char;
    fn pinshot_macos_free_string(ptr: *mut c_char);
}

#[derive(Debug, Deserialize)]
struct VisionObservationJson {
    text: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    confidence: f32,
}

pub fn check_permissions() -> PlatformPermissions {
    let screen_ok = unsafe { pinshot_macos_has_screen_capture_permission() };
    let access_ok = unsafe { pinshot_macos_has_accessibility_permission() };
    PlatformPermissions {
        screen_capture_granted: screen_ok,
        accessibility_granted: access_ok,
        native_ocr_available: true,
        platform_name: "macos".to_string(),
    }
}

pub fn request_screen_capture_permission() -> bool {
    unsafe { pinshot_macos_request_screen_capture_permission() }
}

/// Reads the macOS hardware `IOPlatformUUID` via `ioreg -rd1 -c IOPlatformExpertDevice`.
/// Raw machine IDs are never stored or transmitted; callers hash them via `hash_hardware_fingerprint`.
pub fn raw_os_machine_id() -> Option<String> {
    let output = Command::new("/usr/sbin/ioreg")
        .args(["-rd1", "-c", "IOPlatformExpertDevice"])
        .output()
        .or_else(|_| {
            Command::new("ioreg")
                .args(["-rd1", "-c", "IOPlatformExpertDevice"])
                .output()
        })
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    parse_macos_ioreg_platform_uuid(&stdout)
}

/// Runs 0-MB native Apple Vision OCR (`VNRecognizeTextRequest`, zh-Hans + en-US) over RGBA pixels.
pub fn recognize_rgba_offline(frame: &RgbaFrame, source_frame_id: &str) -> PlatformResult<OcrResultData> {
    let started = Instant::now();
    if frame.width == 0 || frame.height == 0 {
        return Err(PlatformError::Ocr("empty RGBA frame for Apple Vision OCR".to_string()));
    }

    let mut err_buf = vec![0 as c_char; 512];
    let raw_ptr = unsafe {
        pinshot_macos_ocr_rgba(
            frame.rgba.as_ptr(),
            frame.width,
            frame.height,
            err_buf.as_mut_ptr(),
            err_buf.len(),
        )
    };

    if raw_ptr.is_null() {
        let err_msg = unsafe { CStr::from_ptr(err_buf.as_ptr()) }
            .to_string_lossy()
            .into_owned();
        return Err(PlatformError::Ocr(if err_msg.is_empty() {
            "Apple Vision OCR failed".to_string()
        } else {
            err_msg
        }));
    }

    let json_str = unsafe {
        let text = CStr::from_ptr(raw_ptr).to_string_lossy().into_owned();
        pinshot_macos_free_string(raw_ptr);
        text
    };

    let mut observations: Vec<VisionObservationJson> = serde_json::from_str(&json_str)
        .map_err(|e| PlatformError::Ocr(format!("invalid Vision OCR JSON payload: {e}")))?;

    // Strict total order (12px row-band buckets, then X) for Rust 1.81+ driftsort safety
    observations.sort_by(|a, b| {
        let row_a = (a.y / 12.0).floor() as i64;
        let row_b = (b.y / 12.0).floor() as i64;
        row_a.cmp(&row_b).then_with(|| a.x.total_cmp(&b.x))
    });

    let mut blocks = Vec::with_capacity(observations.len());
    let mut lines = Vec::with_capacity(observations.len());
    for (idx, obs) in observations.into_iter().enumerate() {
        if obs.text.trim().is_empty() {
            continue;
        }
        lines.push(obs.text.clone());
        blocks.push(OcrTextBlock {
            id: format!("mac_ocr_{idx}"),
            text: obs.text,
            bounds: RectArea {
                x: obs.x.round().max(0.0) as i32,
                y: obs.y.round().max(0.0) as i32,
                width: obs.width.round().max(1.0) as u32,
                height: obs.height.round().max(1.0) as u32,
            },
            confidence: obs.confidence.clamp(0.0, 1.0),
        });
    }

    let full_text = lines.join("\n");
    let char_count = full_text.chars().filter(|c| !c.is_whitespace()).count();
    let line_count = blocks.len();

    Ok(OcrResultData {
        result_id: format!("ocr_{}", uuid::Uuid::new_v4().simple()),
        source_frame_id: source_frame_id.to_string(),
        source_width: frame.width,
        source_height: frame.height,
        full_text,
        blocks,
        char_count,
        line_count,
        elapsed_ms: started.elapsed().as_millis() as u64,
        engine_name: "Apple Vision (Native 0-MB)".to_string(),
        created_at: now_epoch_ms(),
    })
}
