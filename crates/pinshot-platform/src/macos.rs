use crate::common::{
    now_epoch_ms, parse_macos_ioreg_platform_uuid, PlatformError, PlatformResult, RgbaFrame,
};
use crate::ocr_preprocess::prepare_frame_for_native_ocr;
use crate::PlatformPermissions;
use pinshot_core::types::{
    DisplayTargetInfo, OcrLanguageOption, OcrRecognizeOptions, OcrResultData, OcrTextBlock,
    RectArea,
};
use serde::Deserialize;
use std::ffi::{c_char, CStr, CString};
use std::process::Command;
use std::time::Instant;
use xcap::Monitor;

extern "C" {
    fn pinshot_macos_has_screen_capture_permission() -> bool;
    fn pinshot_macos_request_screen_capture_permission() -> bool;
    fn pinshot_macos_has_accessibility_permission() -> bool;
    fn pinshot_macos_get_cursor_location(out_x: *mut f64, out_y: *mut f64) -> bool;
    fn pinshot_macos_is_primary_mouse_down() -> bool;
    fn pinshot_macos_activate_app() -> bool;
    fn pinshot_macos_clipboard_change_count() -> i64;
    fn pinshot_macos_clipboard_is_concealed() -> bool;
    fn pinshot_macos_frontmost_app_name() -> *mut c_char;
    fn pinshot_macos_ocr_rgba_lang(
        rgba_bytes: *const u8,
        width: u32,
        height: u32,
        preferred_lang: *const c_char,
        err_buf: *mut c_char,
        err_len: usize,
    ) -> *mut c_char;
    fn pinshot_macos_free_string(ptr: *mut c_char);
    fn pinshot_macos_get_screen_visible_rect(
        display_id: u32,
        disp_x_px: i32,
        disp_y_px: i32,
        out_x: *mut i32,
        out_y: *mut i32,
        out_w: *mut u32,
        out_h: *mut u32,
    ) -> bool;
    fn pinshot_macos_record_external_front_app();
    fn pinshot_macos_fit_external_window(x_pt: f64, y_pt: f64, w_pt: f64, h_pt: f64) -> bool;
    fn pinshot_macos_restore_external_window() -> bool;
    fn pinshot_macos_decode_image_bytes(
        bytes: *const u8,
        len: usize,
        max_dim: u32,
        out_w: *mut u32,
        out_h: *mut u32,
        out_orig_w: *mut u32,
        out_orig_h: *mut u32,
        out_len: *mut usize,
        err_buf: *mut c_char,
        err_len: usize,
    ) -> *mut u8;
    fn pinshot_macos_free_bytes(ptr: *mut u8);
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

/// Brings the macOS app to the foreground so borderless overlay / popup windows receive keyboard & IME input.
pub fn activate_app_foreground() -> bool {
    unsafe { pinshot_macos_activate_app() }
}

/// Returns NSPasteboard's monotonic changeCount without copying clipboard contents.
pub fn clipboard_change_token() -> Option<u64> {
    let count = unsafe { pinshot_macos_clipboard_change_count() };
    u64::try_from(count).ok()
}

/// Returns `true` when the general pasteboard carries a concealed / transient marker type
/// (nspasteboard.org conventions used by password managers and OTP tools).
pub fn clipboard_content_is_concealed() -> bool {
    unsafe { pinshot_macos_clipboard_is_concealed() }
}

/// Polls whether the primary mouse button is currently depressed via CoreGraphics without an event tap.
pub fn is_primary_mouse_button_down() -> bool {
    unsafe { pinshot_macos_is_primary_mouse_down() }
}

/// Returns `(app_name, "")` of the current macOS frontmost application for clipboard provenance
/// and password-manager auto-exemption.
pub fn active_foreground_app_info() -> Option<(String, String)> {
    let ptr = unsafe { pinshot_macos_frontmost_app_name() };
    if ptr.is_null() {
        return None;
    }
    let name = unsafe { CStr::from_ptr(ptr).to_string_lossy().trim().to_string() };
    unsafe { pinshot_macos_free_string(ptr) };
    if name.is_empty() {
        None
    } else {
        Some((name, String::new()))
    }
}

/// Returns the current macOS cursor coordinates in CoreGraphics global logical point space.
pub fn get_cursor_position_logical() -> Option<(f64, f64)> {
    let mut x = 0.0_f64;
    let mut y = 0.0_f64;
    let ok = unsafe { pinshot_macos_get_cursor_location(&mut x, &mut y) };
    if ok && x.is_finite() && y.is_finite() {
        Some((x, y))
    } else {
        None
    }
}

/// Returns the current macOS cursor coordinates scaled by the containing monitor's DPI scale factor,
/// matching `DisplayTargetInfo` / `compute_global_region_bounds` on both single- and multi-monitor Macs.
pub fn get_cursor_position_physical() -> Option<(i32, i32)> {
    let (lx, ly) = get_cursor_position_logical()?;
    let scale = Monitor::all()
        .ok()
        .and_then(|monitors| {
            monitors
                .iter()
                .find(|m| {
                    let mx = f64::from(m.x().unwrap_or(0));
                    let my = f64::from(m.y().unwrap_or(0));
                    let mw = f64::from(m.width().unwrap_or(0));
                    let mh = f64::from(m.height().unwrap_or(0));
                    lx >= mx && lx < mx + mw && ly >= my && ly < my + mh
                })
                .or_else(|| monitors.iter().find(|m| m.is_primary().unwrap_or(false)))
                .or_else(|| monitors.first())
                .map(|m| f64::from(m.scale_factor().unwrap_or(1.0)).max(0.5))
        })
        .unwrap_or(1.0);
    Some(((lx * scale).round() as i32, (ly * scale).round() as i32))
}

/// Reads the macOS hardware `IOPlatformUUID` via `ioreg -rd1 -c IOPlatformExpertDevice`.
/// Raw machine IDs are never stored or transmitted; callers hash them via `hash_hardware_fingerprint`.
pub fn raw_os_machine_id() -> Option<String> {
    let output = Command::new("/usr/sbin/ioreg")
        .args(["-rd1", "-c", "IOPlatformExpertDevice"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    parse_macos_ioreg_platform_uuid(&stdout)
}

pub fn list_native_ocr_languages() -> Vec<OcrLanguageOption> {
    vec![
        OcrLanguageOption {
            code: "auto".to_string(),
            label: "自动（中英日繁混排）".to_string(),
        },
        OcrLanguageOption {
            code: "zh-Hans".to_string(),
            label: "简体中文 (zh-Hans)".to_string(),
        },
        OcrLanguageOption {
            code: "zh-Hant".to_string(),
            label: "繁體中文 (zh-Hant)".to_string(),
        },
        OcrLanguageOption {
            code: "en-US".to_string(),
            label: "English (en-US) · 纯代码推荐".to_string(),
        },
        OcrLanguageOption {
            code: "ja-JP".to_string(),
            label: "日本語 (ja-JP)".to_string(),
        },
        OcrLanguageOption {
            code: "ko-KR".to_string(),
            label: "한국어 (ko-KR)".to_string(),
        },
    ]
}

/// Runs 0-MB native Apple Vision OCR (`VNRecognizeTextRequest`) over RGBA pixels with optional
/// small-crop padding/upscaling and language selection.
pub fn recognize_rgba_offline_with_options(
    frame: &RgbaFrame,
    source_frame_id: &str,
    opts: &OcrRecognizeOptions,
) -> PlatformResult<OcrResultData> {
    let started = Instant::now();
    if frame.width == 0 || frame.height == 0 {
        return Err(PlatformError::Ocr(
            "empty RGBA frame for Apple Vision OCR".to_string(),
        ));
    }

    let prep = prepare_frame_for_native_ocr(frame, 4096, opts.enhance_preprocessing);
    let lang_code = if opts.language.trim().is_empty() {
        "auto".to_string()
    } else {
        opts.language.trim().to_string()
    };
    let c_lang = CString::new(lang_code.as_str()).unwrap_or_else(|_| CString::new("auto").unwrap());

    let mut err_buf = vec![0 as c_char; 512];
    let raw_ptr = unsafe {
        pinshot_macos_ocr_rgba_lang(
            prep.frame.rgba.as_ptr(),
            prep.frame.width,
            prep.frame.height,
            c_lang.as_ptr(),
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
        let raw_rect = RectArea {
            x: obs.x.round().max(0.0) as i32,
            y: obs.y.round().max(0.0) as i32,
            width: obs.width.round().max(1.0) as u32,
            height: obs.height.round().max(1.0) as u32,
        };
        let bounds = prep.unmap_bounds(raw_rect, frame.width, frame.height);
        lines.push(obs.text.clone());
        blocks.push(OcrTextBlock {
            id: format!("mac_ocr_{idx}"),
            text: obs.text,
            bounds,
            confidence: obs.confidence.clamp(0.0, 1.0),
        });
    }

    let full_text = lines.join("\n");
    let char_count = full_text.chars().filter(|c| !c.is_whitespace()).count();
    let line_count = blocks.len();
    let enhanced_applied = opts.enhance_preprocessing && (prep.was_upscaled || prep.pad_px > 0);
    let engine_name = if enhanced_applied {
        format!("Apple Vision 离线 OCR · 图像增强 ({lang_code})")
    } else {
        format!("Apple Vision 离线 OCR ({lang_code})")
    };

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
        engine_name,
        language_used: lang_code,
        enhanced_applied,
        created_at: now_epoch_ms(),
    })
}

/// Returns the screen's usable visible frame (excluding the macOS Menu Bar & Dock) in physical pixels.
pub fn query_display_work_area(display: &DisplayTargetInfo) -> RectArea {
    let mut x = 0_i32;
    let mut y = 0_i32;
    let mut w = 0_u32;
    let mut h = 0_u32;
    let ok = unsafe {
        pinshot_macos_get_screen_visible_rect(
            display.display_id,
            display.x,
            display.y,
            &mut x,
            &mut y,
            &mut w,
            &mut h,
        )
    };
    if ok && w > 0 && h > 0 {
        RectArea {
            x,
            y,
            width: w,
            height: h,
        }
    } else {
        RectArea {
            x: display.x,
            y: display.y,
            width: display.width_px,
            height: display.height_px,
        }
    }
}

pub fn record_active_external_window() {
    unsafe {
        pinshot_macos_record_external_front_app();
    }
}

pub fn fit_external_window_to_rect(target: RectArea, scale_factor: f64) -> bool {
    let scale = if scale_factor.is_finite() {
        scale_factor.clamp(0.5, 4.0)
    } else {
        1.0
    };
    let x_pt = f64::from(target.x) / scale;
    let y_pt = f64::from(target.y) / scale;
    let w_pt = f64::from(target.width) / scale;
    let h_pt = f64::from(target.height) / scale;
    unsafe { pinshot_macos_fit_external_window(x_pt, y_pt, w_pt, h_pt) }
}

pub fn restore_fitted_external_window() -> bool {
    unsafe { pinshot_macos_restore_external_window() }
}

/// Decodes any macOS ImageIO-supported photo format (HEIC/HEIF/AVIF/RAW/PSD/TIFF/BMP/GIF/ICO/JP2/EXR)
/// into straight sRGB RGBA8 with automatic EXIF orientation applied.
pub fn decode_image_bytes_native(
    bytes: &[u8],
    max_dim: u32,
) -> PlatformResult<(RgbaFrame, u32, u32)> {
    if bytes.is_empty() {
        return Err(PlatformError::Image("empty image buffer".to_string()));
    }
    let mut out_w = 0_u32;
    let mut out_h = 0_u32;
    let mut orig_w = 0_u32;
    let mut orig_h = 0_u32;
    let mut out_len = 0_usize;
    let mut err_buf = vec![0 as c_char; 512];

    let ptr = unsafe {
        pinshot_macos_decode_image_bytes(
            bytes.as_ptr(),
            bytes.len(),
            max_dim.max(256),
            &mut out_w,
            &mut out_h,
            &mut orig_w,
            &mut orig_h,
            &mut out_len,
            err_buf.as_mut_ptr(),
            err_buf.len(),
        )
    };
    if ptr.is_null() {
        let msg = unsafe { CStr::from_ptr(err_buf.as_ptr()).to_string_lossy().trim().to_string() };
        return Err(PlatformError::Image(if msg.is_empty() {
            "macOS ImageIO 解码失败".to_string()
        } else {
            msg
        }));
    }
    let rgba = unsafe {
        let slice = std::slice::from_raw_parts(ptr, out_len);
        let owned = slice.to_vec();
        pinshot_macos_free_bytes(ptr);
        owned
    };
    let frame = RgbaFrame::new(out_w, out_h, rgba)?;
    Ok((
        frame,
        if orig_w > 0 { orig_w } else { out_w },
        if orig_h > 0 { orig_h } else { out_h },
    ))
}

/// Sets the macOS desktop wallpaper across all displays via AppleScript.
pub fn set_desktop_wallpaper(path: &std::path::Path) -> PlatformResult<()> {
    let canonical = std::fs::canonicalize(path)
        .map_err(|e| PlatformError::Image(format!("壁纸图片路径无效: {e}")))?;
    let escaped = canonical
        .to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"");
    let script = format!(
        "tell application \"System Events\" to tell every desktop to set picture to POSIX file \"{escaped}\""
    );
    let out = Command::new("osascript")
        .args(["-e", &script])
        .output()
        .map_err(|e| PlatformError::Image(format!("调用系统壁纸服务失败: {e}")))?;
    if !out.status.success() {
        return Err(PlatformError::Image("设置桌面壁纸失败，请检查系统自动化权限".to_string()));
    }
    Ok(())
}

/// Moves a local file safely into macOS Trash (`~/.Trash`) with collision-safe naming.
pub fn move_file_to_trash(path: &std::path::Path) -> PlatformResult<()> {
    let canonical = std::fs::canonicalize(path)
        .map_err(|e| PlatformError::Image(format!("目标文件不存在或无法访问: {e}")))?;
    let home = dirs::home_dir()
        .ok_or_else(|| PlatformError::Image("无法定位用户主目录".to_string()))?;
    let trash_dir = home.join(".Trash");
    let _ = std::fs::create_dir_all(&trash_dir);
    let file_name = canonical
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("photo");
    let dest = crate::common::resolve_unique_file_path(&trash_dir, file_name);
    if std::fs::rename(&canonical, &dest).is_err() {
        std::fs::copy(&canonical, &dest)
            .map_err(|e| PlatformError::Image(format!("移入废纸篓失败: {e}")))?;
        let _ = std::fs::remove_file(&canonical);
    }
    Ok(())
}

/// Queries whether macOS Finder desktop icons are hidden (`CreateDesktop == false`).
pub fn are_desktop_icons_hidden() -> bool {
    Command::new("defaults")
        .args(["read", "com.apple.finder", "CreateDesktop"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| {
            let s = String::from_utf8_lossy(&o.stdout).trim().to_ascii_lowercase();
            s == "0" || s == "false"
        })
        .unwrap_or(false)
}

/// Hides or restores macOS Finder desktop icons cleanly.
pub fn set_desktop_icons_hidden(hidden: bool) -> PlatformResult<bool> {
    let val = if hidden { "false" } else { "true" };
    let out = Command::new("defaults")
        .args(["write", "com.apple.finder", "CreateDesktop", "-bool", val])
        .output()
        .map_err(|e| PlatformError::Image(format!("切换桌面图标状态失败: {e}")))?;
    if !out.status.success() {
        return Err(PlatformError::Image("无法更新系统桌面图标显示设置".to_string()));
    }
    let _ = Command::new("killall").arg("Finder").status();
    Ok(hidden)
}

// ============================================================================
// Native macOS CoreGraphics 2-Axis Scroll Wheel Injection & Cross-Monitor Capture
// ============================================================================

#[cfg(target_os = "macos")]
#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventCreateScrollWheelEvent(
        source: *const std::ffi::c_void,
        units: u32,
        wheel_count: u32,
        wheel1: i32,
        ...
    ) -> *mut std::ffi::c_void;
    fn CGEventPost(tap: u32, event: *mut std::ffi::c_void);
}

#[cfg(target_os = "macos")]
#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(cf: *const std::ffi::c_void);
}

/// Injects a native macOS CoreGraphics 2-axis scroll wheel event (`wheelCount = 2`):
/// - `vertical_down_notches`: positive scrolls downward (sent as negative `wheel1` line units)
/// - `horizontal_right_notches`: positive scrolls rightward to reveal right columns (sent as negative `wheel2` line units)
///
/// Matches Windows `MOUSEEVENTF_WHEEL` / `MOUSEEVENTF_HWHEEL` semantics for hands-free wide-table scrolling.
#[cfg(target_os = "macos")]
pub fn scroll_wheel_2axis(
    vertical_down_notches: i32,
    horizontal_right_notches: i32,
) -> PlatformResult<()> {
    const K_CG_SCROLL_EVENT_UNIT_LINE: u32 = 1;
    const K_CG_HID_EVENT_TAP: u32 = 0;

    if !unsafe { pinshot_macos_has_accessibility_permission() } {
        return Err(PlatformError::Input(
            "未授予 macOS 辅助功能权限，无法注入双轴自动滚轮事件".to_string(),
        ));
    }
    let v_step = vertical_down_notches.clamp(-24, 24);
    let h_step = horizontal_right_notches.clamp(-24, 24);
    if v_step == 0 && h_step == 0 {
        return Ok(());
    }
    let wheel1 = -v_step;
    let wheel2 = -h_step;
    unsafe {
        let evt = CGEventCreateScrollWheelEvent(
            std::ptr::null(),
            K_CG_SCROLL_EVENT_UNIT_LINE,
            2,
            wheel1,
            wheel2,
        );
        if evt.is_null() {
            return Err(PlatformError::Input(
                "CGEventCreateScrollWheelEvent 返回空事件，无法注入横向滚轮".to_string(),
            ));
        }
        CGEventPost(K_CG_HID_EVENT_TAP, evt);
        CFRelease(evt.cast());
    }
    Ok(())
}

/// Injects a native macOS horizontal scroll wheel step (`wheelCount = 2`, `wheel1 = 0`, `wheel2 = -right_notches`).
#[cfg(target_os = "macos")]
pub fn scroll_wheel_horizontal(right_notches: i32) -> PlatformResult<()> {
    scroll_wheel_2axis(0, right_notches)
}

/// Captures every connected macOS monitor and composites them at exact physical pixel coordinates
/// into a single union bounding rectangle `(min_x, min_y, total_w, total_h)` for cross-monitor capture.
pub fn capture_virtual_desktop_all_monitors() -> PlatformResult<(DisplayTargetInfo, RgbaFrame)> {
    let monitors = Monitor::all().map_err(|e| PlatformError::Capture(e.to_string()))?;
    if monitors.is_empty() {
        return Err(PlatformError::Capture("未检测到任何活动显示器".to_string()));
    }

    let mut captured_tiles: Vec<(i32, i32, f64, bool, RgbaFrame)> = Vec::with_capacity(monitors.len());
    for m in &monitors {
        let scale = f64::from(m.scale_factor().unwrap_or(1.0)).max(0.5);
        let img = m
            .capture_image()
            .map_err(|e| PlatformError::Capture(format!("跨屏捕获显示器失败: {e}")))?;
        let cw = img.width();
        let ch = img.height();
        let (phys_x, phys_y, _, _) = crate::common::scale_monitor_origin_and_size_to_physical(
            m.x().unwrap_or(0),
            m.y().unwrap_or(0),
            m.width().unwrap_or(cw),
            m.height().unwrap_or(ch),
            scale,
            true,
        );
        let frame = RgbaFrame::new(cw, ch, img.into_raw())?;
        captured_tiles.push((phys_x, phys_y, scale, m.is_primary().unwrap_or(false), frame));
    }

    let min_x = captured_tiles.iter().map(|t| t.0).min().unwrap_or(0);
    let min_y = captured_tiles.iter().map(|t| t.1).min().unwrap_or(0);
    let max_x = captured_tiles
        .iter()
        .map(|t| t.0.saturating_add(t.4.width as i32))
        .max()
        .unwrap_or(1);
    let max_y = captured_tiles
        .iter()
        .map(|t| t.1.saturating_add(t.4.height as i32))
        .max()
        .unwrap_or(1);

    let total_w = (max_x - min_x).clamp(1, 16_384) as u32;
    let total_h = (max_y - min_y).clamp(1, 16_384) as u32;
    if u64::from(total_w) * u64::from(total_h) > 134_217_728 {
        return Err(PlatformError::Capture(
            "多显示器联合画布像素超出安全内存上限".to_string(),
        ));
    }

    let mut canvas = vec![0u8; (total_w as usize) * (total_h as usize) * 4];
    for px in canvas.chunks_mut(4) {
        px.copy_from_slice(&[15, 23, 42, 255]);
    }
    let dst_stride = (total_w as usize) * 4;

    for (ox, oy, _, _, tile) in &captured_tiles {
        let base_x = (*ox - min_x).max(0) as usize;
        let base_y = (*oy - min_y).max(0) as usize;
        let copy_w = (tile.width as usize).min((total_w as usize).saturating_sub(base_x));
        let copy_h = (tile.height as usize).min((total_h as usize).saturating_sub(base_y));
        let src_stride = (tile.width as usize) * 4;
        let copy_bytes = copy_w * 4;
        for row in 0..copy_h {
            let s_off = row * src_stride;
            let d_off = (base_y + row) * dst_stride + base_x * 4;
            canvas[d_off..d_off + copy_bytes]
                .copy_from_slice(&tile.rgba[s_off..s_off + copy_bytes]);
        }
    }

    let primary_scale = captured_tiles
        .iter()
        .find(|t| t.3)
        .or_else(|| captured_tiles.first())
        .map(|t| t.2)
        .unwrap_or(1.0);
    let info = DisplayTargetInfo {
        display_id: u32::MAX,
        name: format!(
            "跨显示器联合桌面 ({} 屏 · {}×{})",
            captured_tiles.len(),
            total_w,
            total_h
        ),
        x: min_x,
        y: min_y,
        width_px: total_w,
        height_px: total_h,
        scale_factor: primary_scale,
        is_default: true,
    };
    let unified = RgbaFrame::new(total_w, total_h, canvas)?;
    Ok((info, unified))
}
