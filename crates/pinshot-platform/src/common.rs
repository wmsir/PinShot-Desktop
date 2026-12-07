use arboard::{Clipboard, ImageData};
use enigo::{Axis, Enigo, Mouse, Settings as EnigoSettings};
use image::{codecs::jpeg::JpegEncoder, DynamicImage, ImageFormat, RgbaImage};
use pinshot_core::types::{
    ColorSwatchItem, DisplayTargetInfo, ImageExportFormat, PixelColorSample, RectArea,
    WindowSnapRect, APP_IDENTIFIER,
};
use std::borrow::Cow;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use thiserror::Error;
use xcap::{Monitor, Window};

#[derive(Debug, Error)]
pub enum PlatformError {
    #[error("screen capture error: {0}")]
    Capture(String),
    #[error("clipboard error: {0}")]
    Clipboard(String),
    #[error("ocr error: {0}")]
    Ocr(String),
    #[error("storage error: {0}")]
    Storage(String),
    #[error("input automation error: {0}")]
    Input(String),
    #[error("image codec error: {0}")]
    Image(String),
}

pub type PlatformResult<T> = Result<T, PlatformError>;

/// In-memory RGBA8 pixel buffer owned by Rust (4 bytes per pixel, row-major).
#[derive(Debug, Clone)]
pub struct RgbaFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl RgbaFrame {
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> PlatformResult<Self> {
        let expected = (width as usize)
            .checked_mul(height as usize)
            .and_then(|px| px.checked_mul(4))
            .ok_or_else(|| PlatformError::Image("image dimensions overflow".to_string()))?;
        if width == 0 || height == 0 || rgba.len() != expected {
            return Err(PlatformError::Image(format!(
                "invalid RGBA frame {}x{} (got {} bytes, expected {})",
                width,
                height,
                rgba.len(),
                expected
            )));
        }
        Ok(Self {
            width,
            height,
            rgba,
        })
    }

    pub fn byte_len(&self) -> usize {
        self.rgba.len()
    }
}

/// Clipboard payload read from system clipboard (frictionless on Windows/macOS/Linux).
#[derive(Debug, Clone)]
pub enum ClipboardPayload {
    Image(RgbaFrame),
    Text(String),
    Empty,
}

pub fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Enumerates all connected physical displays via `xcap`.
pub fn list_displays() -> PlatformResult<Vec<DisplayTargetInfo>> {
    let monitors = Monitor::all().map_err(|e| PlatformError::Capture(e.to_string()))?;
    let mut out = Vec::with_capacity(monitors.len());
    for (idx, m) in monitors.iter().enumerate() {
        let display_id = m.id().unwrap_or(idx as u32);
        let raw_name = m.name().unwrap_or_else(|_| format!("Display {}", idx + 1));
        let x = m.x().unwrap_or(0);
        let y = m.y().unwrap_or(0);
        let width_px = m.width().unwrap_or(1920);
        let height_px = m.height().unwrap_or(1080);
        let scale_factor = f64::from(m.scale_factor().unwrap_or(1.0)).max(0.5);
        let is_default = m.is_primary().unwrap_or(idx == 0);
        let name = if is_default {
            format!("主屏幕 · {} ({}×{})", raw_name, width_px, height_px)
        } else {
            format!("显示器 #{} · {} ({}×{})", idx + 1, raw_name, width_px, height_px)
        };
        out.push(DisplayTargetInfo {
            display_id,
            name,
            x,
            y,
            width_px,
            height_px,
            scale_factor,
            is_default,
        });
    }
    Ok(out)
}

/// Captures a full display screenshot by optional `display_id` (defaults to primary monitor).
pub fn capture_display(display_id: Option<u32>) -> PlatformResult<(DisplayTargetInfo, RgbaFrame)> {
    let monitors = Monitor::all().map_err(|e| PlatformError::Capture(e.to_string()))?;
    if monitors.is_empty() {
        return Err(PlatformError::Capture("no active display detected".to_string()));
    }

    let selected_idx = if let Some(target_id) = display_id {
        monitors
            .iter()
            .position(|m| m.id().ok() == Some(target_id))
            .unwrap_or(0)
    } else {
        monitors
            .iter()
            .position(|m| m.is_primary().unwrap_or(false))
            .unwrap_or(0)
    };

    let monitor = &monitors[selected_idx];
    let img = monitor
        .capture_image()
        .map_err(|e| PlatformError::Capture(format!("capture_image failed: {e}")))?;

    let captured_w = img.width();
    let captured_h = img.height();
    let raw_name = monitor
        .name()
        .unwrap_or_else(|_| format!("Display {}", selected_idx + 1));
    let info = DisplayTargetInfo {
        display_id: monitor.id().unwrap_or(selected_idx as u32),
        name: raw_name,
        x: monitor.x().unwrap_or(0),
        y: monitor.y().unwrap_or(0),
        width_px: captured_w,
        height_px: captured_h,
        scale_factor: f64::from(monitor.scale_factor().unwrap_or(1.0)).max(0.5),
        is_default: monitor.is_primary().unwrap_or(selected_idx == 0),
    };
    let frame = RgbaFrame::new(captured_w, captured_h, img.into_raw())?;
    Ok((info, frame))
}

/// Captures an arbitrary rectangular region on a monitor safely via bounds-clamped RGBA cropping.
pub fn capture_display_region(
    display_id: Option<u32>,
    region: RectArea,
) -> PlatformResult<RgbaFrame> {
    let (_, full) = capture_display(display_id)?;
    crop_rgba(&full, region)
}

/// Enumerates visible, non-minimized top-level OS windows for instant window boundary snapping.
pub fn list_visible_window_rects(
    display_origin_x: i32,
    display_origin_y: i32,
    display_width: u32,
    display_height: u32,
) -> Vec<WindowSnapRect> {
    let windows = match Window::all() {
        Ok(list) => list,
        Err(_) => return Vec::new(),
    };

    let mut rects = Vec::new();
    let disp_right = display_origin_x.saturating_add(display_width as i32);
    let disp_bottom = display_origin_y.saturating_add(display_height as i32);

    for (idx, win) in windows.iter().enumerate() {
        if win.is_minimized().unwrap_or(false) {
            continue;
        }
        let width = win.width().unwrap_or(0);
        let height = win.height().unwrap_or(0);
        if width < 32 || height < 32 {
            continue;
        }
        let wx = win.x().unwrap_or(0);
        let wy = win.y().unwrap_or(0);
        let w_right = wx.saturating_add(width as i32);
        let w_bottom = wy.saturating_add(height as i32);

        // Intersect against target display bounds
        let left = wx.max(display_origin_x);
        let top = wy.max(display_origin_y);
        let right = w_right.min(disp_right);
        let bottom = w_bottom.min(disp_bottom);
        if right - left < 32 || bottom - top < 32 {
            continue;
        }

        let title = win.title().unwrap_or_default();
        let app_name = win.app_name().unwrap_or_default();
        let lower_title = title.to_lowercase();
        let lower_app = app_name.to_lowercase();
        if lower_title.contains("pinshot") && lower_title.contains("overlay") {
            continue;
        }
        if lower_app == "window server" || (lower_title.is_empty() && lower_app.is_empty()) {
            continue;
        }

        rects.push(WindowSnapRect {
            window_id: win.id().unwrap_or(idx as u32),
            title,
            app_name,
            rect: RectArea {
                x: left - display_origin_x,
                y: top - display_origin_y,
                width: (right - left) as u32,
                height: (bottom - top) as u32,
            },
            z_order: idx as i32,
        });
    }

    rects
}

/// Captures a specific OS window by its `window_id`.
pub fn capture_window_by_id(window_id: u32) -> PlatformResult<RgbaFrame> {
    let windows = Window::all().map_err(|e| PlatformError::Capture(e.to_string()))?;
    let target = windows
        .into_iter()
        .find(|w| w.id().ok() == Some(window_id))
        .ok_or_else(|| PlatformError::Capture(format!("window id {window_id} not found")))?;
    let img = target
        .capture_image()
        .map_err(|e| PlatformError::Capture(format!("window capture failed: {e}")))?;
    RgbaFrame::new(img.width(), img.height(), img.into_raw())
}

/// Crops an `RgbaFrame` safely with bounds clamping.
pub fn crop_rgba(source: &RgbaFrame, rect: RectArea) -> PlatformResult<RgbaFrame> {
    if source.width == 0 || source.height == 0 {
        return Err(PlatformError::Image("source frame is empty".to_string()));
    }
    let max_x = source.width.saturating_sub(1) as i32;
    let max_y = source.height.saturating_sub(1) as i32;
    let start_x = rect.x.clamp(0, max_x) as u32;
    let start_y = rect.y.clamp(0, max_y) as u32;
    let max_w = source.width.saturating_sub(start_x);
    let max_h = source.height.saturating_sub(start_y);
    let crop_w = rect.width.clamp(1, max_w.max(1));
    let crop_h = rect.height.clamp(1, max_h.max(1));

    let mut out = vec![0u8; (crop_w as usize) * (crop_h as usize) * 4];
    let src_stride = (source.width as usize) * 4;
    let dst_stride = (crop_w as usize) * 4;
    let x_byte_off = (start_x as usize) * 4;

    for row in 0..(crop_h as usize) {
        let src_start = (start_y as usize + row) * src_stride + x_byte_off;
        let dst_start = row * dst_stride;
        out[dst_start..dst_start + dst_stride]
            .copy_from_slice(&source.rgba[src_start..src_start + dst_stride]);
    }
    RgbaFrame::new(crop_w, crop_h, out)
}

/// Encodes an `RgbaFrame` into PNG, JPEG (with configurable quality), or WebP bytes.
pub fn encode_rgba_image(
    frame: &RgbaFrame,
    format: ImageExportFormat,
    jpeg_quality: u8,
) -> PlatformResult<Vec<u8>> {
    let rgba_img = RgbaImage::from_raw(frame.width, frame.height, frame.rgba.clone())
        .ok_or_else(|| PlatformError::Image("invalid RGBA dimensions for encode".to_string()))?;

    match format {
        ImageExportFormat::Png => {
            let mut out = Cursor::new(Vec::new());
            DynamicImage::ImageRgba8(rgba_img)
                .write_to(&mut out, ImageFormat::Png)
                .map_err(|e| PlatformError::Image(format!("PNG encode failed: {e}")))?;
            Ok(out.into_inner())
        }
        ImageExportFormat::Jpeg => {
            let rgb = DynamicImage::ImageRgba8(rgba_img).to_rgb8();
            let mut out = Vec::new();
            let quality = jpeg_quality.clamp(50, 100);
            let mut encoder = JpegEncoder::new_with_quality(&mut out, quality);
            encoder
                .encode_image(&rgb)
                .map_err(|e| PlatformError::Image(format!("JPEG encode failed: {e}")))?;
            Ok(out)
        }
        ImageExportFormat::Webp => {
            let mut out = Cursor::new(Vec::new());
            DynamicImage::ImageRgba8(rgba_img)
                .write_to(&mut out, ImageFormat::WebP)
                .map_err(|e| PlatformError::Image(format!("WebP encode failed: {e}")))?;
            Ok(out.into_inner())
        }
    }
}

/// Decodes a local PNG/JPEG/WebP image file into an `RgbaFrame`.
pub fn decode_image_file(path: &Path) -> PlatformResult<RgbaFrame> {
    let img = image::open(path)
        .map_err(|e| PlatformError::Image(format!("failed to decode image '{}': {e}", path.display())))?;
    let rgba = img.to_rgba8();
    RgbaFrame::new(rgba.width(), rgba.height(), rgba.into_raw())
}

/// Decodes in-memory encoded image bytes (PNG/JPEG/WebP) into an `RgbaFrame`.
pub fn decode_image_bytes(bytes: &[u8]) -> PlatformResult<RgbaFrame> {
    let img = image::load_from_memory(bytes)
        .map_err(|e| PlatformError::Image(format!("failed to decode image bytes: {e}")))?;
    let rgba = img.to_rgba8();
    RgbaFrame::new(rgba.width(), rgba.height(), rgba.into_raw())
}

/// Samples a single pixel from an `RgbaFrame` and computes HEX, RGB, and HSL strings.
pub fn sample_rgba_color(frame: &RgbaFrame, x: u32, y: u32) -> PixelColorSample {
    let cx = x.min(frame.width.saturating_sub(1));
    let cy = y.min(frame.height.saturating_sub(1));
    let idx = ((cy as usize) * (frame.width as usize) + (cx as usize)) * 4;
    let (r, g, b, a) = if idx + 3 < frame.rgba.len() {
        (
            frame.rgba[idx],
            frame.rgba[idx + 1],
            frame.rgba[idx + 2],
            frame.rgba[idx + 3],
        )
    } else {
        (0, 0, 0, 255)
    };
    build_pixel_color_sample(r, g, b, a)
}

pub fn build_pixel_color_sample(r: u8, g: u8, b: u8, a: u8) -> PixelColorSample {
    let hex = format!("#{r:02X}{g:02X}{b:02X}");
    let rgb_text = format!("RGB({r}, {g}, {b})");
    let hsl_text = rgb_to_hsl_string(r, g, b);
    PixelColorSample {
        r,
        g,
        b,
        a,
        hex,
        rgb_text,
        hsl_text,
    }
}

pub fn create_color_swatch(sample: &PixelColorSample) -> ColorSwatchItem {
    ColorSwatchItem {
        id: format!("swatch_{}", uuid::Uuid::new_v4().simple()),
        hex: sample.hex.clone(),
        rgb: sample.rgb_text.clone(),
        hsl: sample.hsl_text.clone(),
        created_at: now_epoch_ms(),
    }
}

pub fn rgb_to_hsl_string(r: u8, g: u8, b: u8) -> String {
    let rf = f64::from(r) / 255.0;
    let gf = f64::from(g) / 255.0;
    let bf = f64::from(b) / 255.0;

    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let l = (max + min) / 2.0;
    let d = max - min;

    let (h, s) = if d.abs() < f64::EPSILON {
        (0.0, 0.0)
    } else {
        let s = if l > 0.5 {
            d / (2.0 - max - min)
        } else {
            d / (max + min)
        };
        let mut h = if (max - rf).abs() < f64::EPSILON {
            (gf - bf) / d + if gf < bf { 6.0 } else { 0.0 }
        } else if (max - gf).abs() < f64::EPSILON {
            (bf - rf) / d + 2.0
        } else {
            (rf - gf) / d + 4.0
        };
        h /= 6.0;
        (h, s)
    };

    let h_deg = (h * 360.0).round() as i32;
    let s_pct = (s * 100.0).round() as i32;
    let l_pct = (l * 100.0).round() as i32;
    format!("HSL({h_deg}°, {s_pct}%, {l_pct}%)")
}

/// Copies an `RgbaFrame` directly to the OS clipboard via `arboard`.
pub fn copy_rgba_to_clipboard(frame: &RgbaFrame) -> PlatformResult<()> {
    let mut clipboard = Clipboard::new().map_err(|e| PlatformError::Clipboard(e.to_string()))?;
    let img_data = ImageData {
        width: frame.width as usize,
        height: frame.height as usize,
        bytes: Cow::Borrowed(&frame.rgba),
    };
    clipboard
        .set_image(img_data)
        .map_err(|e| PlatformError::Clipboard(e.to_string()))
}

/// Copies UTF-8 text to the OS clipboard via `arboard`.
pub fn copy_text_to_clipboard(text: &str) -> PlatformResult<()> {
    let mut clipboard = Clipboard::new().map_err(|e| PlatformError::Clipboard(e.to_string()))?;
    clipboard
        .set_text(text.to_string())
        .map_err(|e| PlatformError::Clipboard(e.to_string()))
}

/// Reads an image (preferred) or plain text from the OS clipboard.
pub fn read_clipboard_payload() -> PlatformResult<ClipboardPayload> {
    let mut clipboard = Clipboard::new().map_err(|e| PlatformError::Clipboard(e.to_string()))?;
    if let Ok(img) = clipboard.get_image() {
        if img.width > 0 && img.height > 0 {
            let frame = RgbaFrame::new(
                img.width as u32,
                img.height as u32,
                img.bytes.into_owned(),
            )?;
            return Ok(ClipboardPayload::Image(frame));
        }
    }
    if let Ok(text) = clipboard.get_text() {
        if !text.trim().is_empty() {
            return Ok(ClipboardPayload::Text(text));
        }
    }
    Ok(ClipboardPayload::Empty)
}

/// Returns `<UserDownloadDir>/PinShot` (creating the directory if needed).
pub fn pinshot_download_dir() -> PlatformResult<PathBuf> {
    let base = dirs::download_dir()
        .or_else(dirs::picture_dir)
        .or_else(dirs::home_dir)
        .ok_or_else(|| PlatformError::Storage("unable to resolve user download directory".to_string()))?;
    let target = base.join("PinShot");
    fs::create_dir_all(&target)
        .map_err(|e| PlatformError::Storage(format!("mkdir '{}' failed: {e}", target.display())))?;
    Ok(target)
}

/// Resolves a collision-free file path inside `dir` (appending `_1`, `_2`, ... if needed).
pub fn resolve_unique_file_path(dir: &Path, file_name: &str) -> PathBuf {
    let clean = if file_name.trim().is_empty() {
        "PinShot_Export.png"
    } else {
        file_name.trim()
    };
    let candidate = dir.join(clean);
    if !candidate.exists() {
        return candidate;
    }

    let path_obj = Path::new(clean);
    let stem = path_obj
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("PinShot_Export");
    let ext = path_obj.extension().and_then(|s| s.to_str());

    for idx in 1..=999 {
        let next_name = match ext {
            Some(e) if !e.is_empty() => format!("{stem}_{idx}.{e}"),
            _ => format!("{stem}_{idx}"),
        };
        let next_path = dir.join(next_name);
        if !next_path.exists() {
            return next_path;
        }
    }

    let ts = now_epoch_ms();
    let fallback = match ext {
        Some(e) if !e.is_empty() => format!("{stem}_{ts}.{e}"),
        _ => format!("{stem}_{ts}"),
    };
    dir.join(fallback)
}

/// Saves raw bytes directly into `<Download>/PinShot/<file_name>` without overwriting existing files.
pub fn save_bytes_to_download_dir(bytes: &[u8], file_name: &str) -> PlatformResult<PathBuf> {
    let dir = pinshot_download_dir()?;
    let target = resolve_unique_file_path(&dir, file_name);
    fs::write(&target, bytes)
        .map_err(|e| PlatformError::Storage(format!("write '{}' failed: {e}", target.display())))?;
    Ok(target)
}

/// Saves an `RgbaFrame` into `<Download>/PinShot/` with the given base name and format.
pub fn save_rgba_to_download_dir(
    frame: &RgbaFrame,
    base_name: &str,
    format: ImageExportFormat,
    jpeg_quality: u8,
) -> PlatformResult<PathBuf> {
    let bytes = encode_rgba_image(frame, format, jpeg_quality)?;
    let ext = format.extension();
    let file_name = if base_name.to_lowercase().ends_with(&format!(".{ext}")) {
        base_name.to_string()
    } else {
        format!("{base_name}.{ext}")
    };
    save_bytes_to_download_dir(&bytes, &file_name)
}

/// Copies an existing file into `<Download>/PinShot/<file_name>` with unique naming.
pub fn copy_file_to_download_dir(src_path: &Path, file_name: &str) -> PlatformResult<PathBuf> {
    let dir = pinshot_download_dir()?;
    let target = resolve_unique_file_path(&dir, file_name);
    fs::copy(src_path, &target)
        .map_err(|e| PlatformError::Storage(format!("copy to '{}' failed: {e}", target.display())))?;
    Ok(target)
}

/// Persists a sensitive secret in the OS Keyring (Credential Manager / macOS Keychain / Secret Service)
/// with an optional fallback file inside the app data directory when running headless.
pub fn keyring_set_secret(key: &str, value: &str, fallback_dir: Option<&Path>) -> PlatformResult<()> {
    let entry_res = keyring::Entry::new(APP_IDENTIFIER, key)
        .and_then(|entry| entry.set_password(value));
    if entry_res.is_ok() {
        return Ok(());
    }
    if let Some(dir) = fallback_dir {
        fs::create_dir_all(dir)
            .map_err(|e| PlatformError::Storage(format!("fallback dir error: {e}")))?;
        let path = dir.join(format!(".ks_{key}"));
        fs::write(&path, value)
            .map_err(|e| PlatformError::Storage(format!("fallback write error: {e}")))?;
        return Ok(());
    }
    Err(PlatformError::Storage(
        entry_res
            .err()
            .map(|e| e.to_string())
            .unwrap_or_else(|| "keyring write failed".to_string()),
    ))
}

/// Reads a persisted secret from OS Keyring (falling back to app data fallback file if unavailable).
pub fn keyring_get_secret(key: &str, fallback_dir: Option<&Path>) -> Option<String> {
    if let Ok(entry) = keyring::Entry::new(APP_IDENTIFIER, key) {
        if let Ok(val) = entry.get_password() {
            if !val.is_empty() {
                return Some(val);
            }
        }
    }
    if let Some(dir) = fallback_dir {
        let path = dir.join(format!(".ks_{key}"));
        if let Ok(val) = fs::read_to_string(path) {
            if !val.is_empty() {
                return Some(val);
            }
        }
    }
    None
}

/// Removes a persisted secret from OS Keyring and optional fallback file.
pub fn keyring_delete_secret(key: &str, fallback_dir: Option<&Path>) {
    if let Ok(entry) = keyring::Entry::new(APP_IDENTIFIER, key) {
        let _ = entry.delete_credential();
    }
    if let Some(dir) = fallback_dir {
        let _ = fs::remove_file(dir.join(format!(".ks_{key}")));
    }
}

/// Returns or creates a stable per-device identifier anchored in OS Keyring.
pub fn get_or_create_device_id(fallback_dir: Option<&Path>) -> String {
    const DEVICE_ID_KEY: &str = "device_anchor_id_v1";
    if let Some(existing) = keyring_get_secret(DEVICE_ID_KEY, fallback_dir) {
        return existing;
    }
    let generated = format!("ps-{}", uuid::Uuid::new_v4());
    let _ = keyring_set_secret(DEVICE_ID_KEY, &generated, fallback_dir);
    generated
}

/// Sends a vertical mouse-wheel scroll step downward for automatic long-screenshot mode.
/// Returns `Err` cleanly if OS accessibility/input permission is not granted so callers
/// fall back gracefully to manual guided scrolling.
pub fn scroll_wheel_down(notches: i32) -> PlatformResult<()> {
    let mut enigo = Enigo::new(&EnigoSettings::default())
        .map_err(|e| PlatformError::Input(format!("failed to initialize Enigo: {e}")))?;
    let step = notches.clamp(1, 20);
    enigo
        .scroll(step, Axis::Vertical)
        .map_err(|e| PlatformError::Input(format!("mouse wheel scroll failed: {e}")))
}

/// Renders a crisp multi-line text card RGBA image for clipboard text pinning (pure Rust fallback).
pub fn render_text_card_rgba(text: &str) -> RgbaFrame {
    let width: u32 = 460;
    let line_count = text.lines().count().clamp(1, 18) as u32;
    let height: u32 = (72 + line_count * 26).clamp(132, 560);
    let mut rgba = vec![0u8; (width as usize) * (height as usize) * 4];
    for y in 0..height {
        for x in 0..width {
            let idx = ((y as usize) * (width as usize) + (x as usize)) * 4;
            let is_border = x < 2 || y < 2 || x + 2 >= width || y + 2 >= height;
            let is_header = y < 34;
            if is_border {
                rgba[idx..idx + 4].copy_from_slice(&[59, 130, 246, 255]);
            } else if is_header {
                rgba[idx..idx + 4].copy_from_slice(&[30, 41, 59, 255]);
            } else {
                rgba[idx..idx + 4].copy_from_slice(&[248, 250, 252, 255]);
            }
        }
    }
    RgbaFrame {
        width,
        height,
        rgba,
    }
}
